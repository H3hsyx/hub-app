//! Widget YouTube branché dans le hub (`YouTubeWidget.cs`) : lecture des flux sur des fils de travail, images partagées,
//! filtre par chaîne, défilement, grossissement au survol, badge « Nouveau » depuis la dernière visite.
//! Les flux sont relus toutes les 30 min hub ouvert ; rien ne tourne hub fermé.

use crate::images::Images;
use crate::spotify::{HTTP_TIMEOUT_MS, USER_AGENT};
use crate::view::{Anim, CardView};
use hub_core::motion::Easing;
use hub_core::primitives::{Point, Rect};
use hub_core::youtube::{self as yt, Video};
use hub_core::WidgetInstance;
use hub_render::image::Image;
use hub_render::youtube::{Body, Chip, Drawn, Hit, Item, View};
use hub_render::Gpu;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::Result;

const MAX_AGE: Duration = Duration::from_secs(30 * 60);
const ZOOM_MS: f64 = 180.0;
const RECOMPOSE_MS: f64 = 200.0;
/// les vieilles images ne s'accumulent pas (comme le C#)
const IMAGE_CACHE: usize = 120;

pub enum Msg {
    Loaded(String, u32, Box<Loaded>),
    Image(String, Option<Image>),
}

pub type Post = Arc<dyn Fn(Msg) + Send + Sync>;

pub struct Loaded {
    outcome: Outcome,
    /// identifiants et photos des chaînes, à garder dans les options (JSON) s'ils ont changé
    save: Option<(String, String)>,
}

enum Outcome {
    Message(&'static str),
    Videos(Vec<Video>, BTreeMap<String, String>),
}

enum State {
    Empty,
    Message(&'static str),
    Videos,
}

/// Données d'une carte YouTube (gardées tant que la carte existe, hub fermé compris).
pub struct Feed {
    videos: Vec<Video>,
    avatars: BTreeMap<String, String>,
    state: State,
    filter: Option<String>,
    loaded_at: Option<Instant>,
    loading: bool,
    generation: u32,
    last_seen: Option<i64>,
    opened: Vec<String>,
    scroll: f64,
    hover: Option<usize>,
    zoom: HashMap<String, Anim>,
    fade: Anim,
    mode: &'static str,
    drawn: RefCell<Drawn>,
}

pub fn is_youtube(kind: &str) -> bool {
    kind == "youtube"
}

fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn inputs(options: &BTreeMap<String, String>) -> Vec<String> {
    options.get("channels").map_or(Vec::new(), |c| c.split('\n').map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect())
}

fn count(options: &BTreeMap<String, String>) -> usize {
    options.get("count").and_then(|c| c.trim().parse::<i64>().ok()).filter(|n| *n > 0).map_or(8, |n| n.min(20) as usize)
}

fn read_map(options: &BTreeMap<String, String>, key: &str) -> BTreeMap<String, String> {
    yt::read_map(options.get(key).map(String::as_str))
}

/// Page d'une chaîne (cookie de consentement européen) : (identifiant, photo).
fn read_page(page: &str) -> (Option<String>, Option<String>) {
    let headers = [USER_AGENT, ("Cookie", "SOCS=CAI")];
    match hub_sys::http::request("GET", page, &headers, &[], HTTP_TIMEOUT_MS) {
        Ok(r) if r.ok() => {
            let html = String::from_utf8_lossy(&r.body);
            (yt::channel_id_from_page(&html), yt::avatar_from_page(&html))
        }
        _ => (None, None),
    }
}

fn fetch_feed(id: &str) -> Vec<Video> {
    let url = format!("https://www.youtube.com/feeds/videos.xml?channel_id={id}");
    match hub_sys::http::request("GET", &url, &[USER_AGENT], &[], HTTP_TIMEOUT_MS) {
        Ok(r) if r.ok() => yt::parse_feed(&String::from_utf8_lossy(&r.body)),
        _ => Vec::new(), // une chaîne en erreur n'empêche pas les autres
    }
}

/// `LoadAsync` du C#, sur un fil de travail.
fn load(inputs: Vec<String>, mut ids: BTreeMap<String, String>, mut avatars: BTreeMap<String, String>) -> Loaded {
    let mut changed = false;
    let mut channels: Vec<String> = Vec::new();
    for input in &inputs {
        let (mut id, page) = yt::classify(input);
        if id.is_none() {
            if let Some(page) = page {
                id = ids.get(input).cloned();
                if id.is_none() {
                    // une seule lecture de la page : identifiant et photo de la chaîne
                    let (found, avatar) = read_page(&page);
                    if let Some(f) = &found {
                        ids.insert(input.clone(), f.clone());
                        changed = true;
                        if let Some(a) = avatar {
                            avatars.insert(f.clone(), a);
                        }
                    }
                    id = found;
                }
            }
        }
        let Some(id) = id else { continue };
        if !avatars.contains_key(&id) {
            if let (_, Some(a)) = read_page(&format!("https://www.youtube.com/channel/{id}")) {
                avatars.insert(id.clone(), a);
                changed = true;
            }
        }
        channels.push(id);
    }
    let save = changed.then(|| (yt::write_map(&ids), yt::write_map(&avatars)));
    if channels.is_empty() {
        return Loaded { outcome: Outcome::Message("Chaîne introuvable"), save };
    }
    let mut unique: Vec<String> = Vec::new();
    for c in channels {
        if !unique.contains(&c) {
            unique.push(c);
        }
    }
    let feeds: Vec<Vec<Video>> = std::thread::scope(|s| {
        let handles: Vec<_> = unique.iter().map(|id| s.spawn(move || fetch_feed(id))).collect();
        handles.into_iter().map(|h| h.join().unwrap_or_default()).collect()
    });
    let videos = yt::merge(feeds, 60); // tout garder : le filtre par chaîne choisit ensuite
    let outcome = if videos.is_empty() { Outcome::Message("YouTube indisponible") } else { Outcome::Videos(videos, avatars) };
    Loaded { outcome, save }
}

pub struct YouTube {
    post: Post,
    feeds: HashMap<String, Feed>,
    images: Images,
}

/// Ce que le hub doit faire après un message : redessiner, garder des options.
#[derive(Default)]
pub struct Effect {
    pub redraw: bool,
    pub save: Option<(String, String, String)>,
}

impl YouTube {
    pub fn new(post: Post) -> Self {
        let p = post.clone();
        YouTube { post, feeds: HashMap::new(), images: Images::new(Arc::new(move |u, i| p(Msg::Image(u, i))), IMAGE_CACHE) }
    }

    /// Une donnée par carte YouTube ; celles des cartes retirées sont oubliées.
    pub fn sync(&mut self, widgets: &[WidgetInstance]) {
        self.feeds.retain(|id, _| widgets.iter().any(|w| w.id == *id && is_youtube(&w.kind)));
        for w in widgets.iter().filter(|w| is_youtube(&w.kind)) {
            self.ensure_feed(w);
        }
    }

    fn ensure_feed(&mut self, w: &WidgetInstance) {
        self.feeds.entry(w.id.clone()).or_insert_with(|| Feed {
            videos: Vec::new(),
            avatars: BTreeMap::new(),
            state: if inputs(&w.options).is_empty() { State::Empty } else { State::Message("Chargement…") },
            filter: None,
            loaded_at: None,
            loading: false,
            generation: 0,
            opened: w.options.get("openedVideos").into_iter().flat_map(|ids| ids.split_whitespace()).take(256).map(String::from).collect(),
            last_seen: w.options.get("lastSeen").and_then(|s| yt::parse_iso(s)),
            scroll: 0.0,
            hover: None,
            zoom: HashMap::new(),
            fade: Anim::new(1.0),
            mode: "",
            drawn: RefCell::new(Drawn::default()),
        });
    }

    /// Hub ouvert (et toutes les minutes) : relit ce qui a plus de 30 min.
    pub fn resume(&mut self, widgets: &[WidgetInstance]) {
        self.sync(widgets);
        for w in widgets.iter().filter(|w| is_youtube(&w.kind)) {
            if self.feeds.get(&w.id).is_some_and(|f| f.loaded_at.is_none_or(|t| t.elapsed() > MAX_AGE)) {
                self.load(w);
            }
        }
    }

    /// Fermer le Hub ne marque aucune vidéo comme consultée.
    pub fn pause(&mut self) {
        for f in self.feeds.values_mut() {
            f.hover = None;
            f.zoom.clear();
        }
    }

    /// Options enregistrées (`ApplyOptions`) : tout est relu.
    pub fn apply_options(&mut self, w: &WidgetInstance) {
        self.ensure_feed(w);
        if let Some(f) = self.feeds.get_mut(&w.id) {
            (f.loaded_at, f.mode, f.loading) = (None, "", false);
        }
        self.load(w);
    }

    fn load(&mut self, w: &WidgetInstance) {
        let Some(f) = self.feeds.get_mut(&w.id) else { return };
        if f.loading {
            return;
        }
        let list = inputs(&w.options);
        if list.is_empty() {
            f.state = State::Empty;
            return;
        }
        f.loading = true;
        f.generation += 1;
        let (card, generation, post) = (w.id.clone(), f.generation, self.post.clone());
        let (ids, avatars) = (read_map(&w.options, "ids"), read_map(&w.options, "avatars"));
        std::thread::spawn(move || {
            let loaded = std::panic::catch_unwind(|| load(list, ids, avatars))
                .unwrap_or(Loaded { outcome: Outcome::Message("YouTube indisponible"), save: None });
            post(Msg::Loaded(card, generation, Box::new(loaded)));
        });
    }

    pub fn on_message(&mut self, m: Msg, now: f64, animate: bool) -> Effect {
        match m {
            Msg::Image(url, image) => {
                self.images.arrived(url, image);
                Effect { redraw: true, save: None }
            }
            Msg::Loaded(card, generation, loaded) => {
                let Some(f) = self.feeds.get_mut(&card).filter(|f| f.generation == generation) else { return Effect::default() };
                f.loading = false;
                let save = loaded.save.map(|(ids, avatars)| (card.clone(), ids, avatars));
                match loaded.outcome {
                    Outcome::Message(m) => f.state = State::Message(m),
                    Outcome::Videos(videos, avatars) => {
                        f.loaded_at = Some(Instant::now());
                        if f.filter.as_ref().is_some_and(|c| !videos.iter().any(|v| v.channel_id == *c)) {
                            f.filter = None;
                        }
                        (f.videos, f.avatars, f.state) = (videos, avatars, State::Videos);
                        f.render(now, animate);
                    }
                }
                Effect { redraw: true, save }
            }
        }
    }

    /// Images sur la carte graphique, et demandes de celles qui manquent pour ce qui est affiché.
    pub fn prepare(&mut self, cards: &[CardView], gpu: Option<&Gpu>) -> Result<()> {
        let mut wanted: Vec<(String, u32)> = Vec::new();
        for c in cards.iter().filter(|c| is_youtube(&c.kind)) {
            let Some(f) = self.feeds.get(&c.id) else { continue };
            if !matches!(f.state, State::Videos) {
                continue;
            }
            let mode = yt::resolve_mode(c.options.get("mode").map(String::as_str), Some(c.shape));
            for (k, v) in f.list(&c.options).iter().enumerate() {
                let big = k == 0 && matches!(mode, "featured" | "bento");
                wanted.push((v.thumbnail(big), if big { 480 } else { 320 }));
            }
            for id in f.channels().iter().map(|(id, _)| id).chain(f.list(&c.options).iter().map(|v| &v.channel_id)) {
                if let Some(url) = f.avatars.get(id) {
                    wanted.push((url.clone(), 60));
                }
            }
        }
        self.images.request(wanted);
        if let Some(gpu) = gpu {
            self.images.upload(gpu)?;
        }
        Ok(())
    }

    /// Rend les images de la carte graphique (l'appareil est libéré peu après la fermeture du hub).
    pub fn release(&mut self) {
        self.images.release();
    }

    pub fn animating(&mut self, now: f64) -> bool {
        self.feeds.values_mut().fold(false, |any, f| f.zoom.values_mut().fold(f.fade.active(now), |a, z| z.active(now) | a) | any)
    }

    pub fn draw(&self, gpu: &Gpu, c: &CardView, content: Rect, now: f64) -> Result<()> {
        let Some(f) = self.feeds.get(&c.id) else { return Ok(()) };
        let t = unix_now();
        let list = f.list(&c.options);
        let metas: Vec<(String, String)> = list
            .iter()
            .map(|v| {
                let ago = yt::ago(t, v.published);
                let meta = if v.views > 0 {
                    format!("{} · {} · {ago}", v.channel, yt::format_views(v.views))
                } else {
                    format!("{} · {ago}", v.channel)
                };
                (meta, format!("{} · {ago}", v.channel))
            })
            .collect();
        let bitmap = |url: &str| self.images.get(url);
        let mode = yt::resolve_mode(c.options.get("mode").map(String::as_str), Some(c.shape));
        let items: Vec<Item> = list
            .iter()
            .zip(&metas)
            .enumerate()
            .map(|(k, (v, (meta, row)))| {
                let big = k == 0 && matches!(mode, "featured" | "bento");
                Item {
                    title: &v.title,
                    meta,
                    row_meta: row,
                    thumb: bitmap(&v.thumbnail(big)),
                    avatar: f.avatars.get(&v.channel_id).and_then(|u| bitmap(u)),
                    is_new: f.is_new(v, t),
                    zoom: f.zoom.get(&v.id).map_or(1.0, |z| z.value(now)),
                }
            })
            .collect();
        let channels = f.channels();
        let chips: Vec<Chip> = if channels.len() > 1 {
            std::iter::once(Chip { name: "Toutes", avatar: None, selected: f.filter.is_none() })
                .chain(channels.iter().map(|(id, name)| Chip {
                    name,
                    avatar: f.avatars.get(id).map(|u| bitmap(u)),
                    selected: f.filter.as_deref() == Some(id.as_str()),
                }))
                .collect()
        } else {
            Vec::new()
        };
        let new_count = if matches!(f.state, State::Videos) { items.iter().filter(|v| v.is_new).count() } else { 0 };
        let view = View {
            styles: &c.text_styles,
            new_count,
            chips: &chips,
            body: match f.state {
                State::Empty => Body::Empty,
                State::Message(m) => Body::Message(m),
                State::Videos => Body::Videos { mode, items },
            },
            scroll: f.scroll,
            opacity: f.fade.value(now),
        };
        *f.drawn.borrow_mut() = hub_render::youtube::draw(gpu, content, &view)?;
        Ok(())
    }

    pub fn hit(&self, card: &str, p: Point) -> Option<Hit> {
        let f = self.feeds.get(card)?;
        let d = f.drawn.borrow();
        d.hits.iter().rev().find(|(r, _)| r.contains(p)).map(|(_, h)| *h)
    }

    /// Survol : la miniature de la vidéo sous la souris grossit un peu (180 ms), les autres reviennent.
    pub fn hover(&mut self, card: &str, video: Option<usize>, options: &BTreeMap<String, String>, now: f64, animate: bool) -> bool {
        let Some(f) = self.feeds.get_mut(card) else { return false };
        if f.hover == video {
            return false;
        }
        let list = f.list(options);
        let id = |i: Option<usize>| i.and_then(|i| list.get(i)).map(|v| v.id.clone());
        if animate {
            if let Some(old) = id(f.hover) {
                f.zoom.entry(old).or_insert_with(|| Anim::new(1.0)).to(1.0, ZOOM_MS, Easing::Quadratic, now, true);
            }
            if let Some(new) = id(video) {
                f.zoom.entry(new).or_insert_with(|| Anim::new(1.0)).to(1.05, ZOOM_MS, Easing::Quadratic, now, true);
            }
        }
        f.hover = video;
        animate
    }

    /// Puce choisie : filtre par chaîne (dès l'appui).
    pub fn choose_chip(&mut self, card: &str, chip: usize, now: f64, animate: bool) -> bool {
        let Some(f) = self.feeds.get_mut(card) else { return false };
        let filter = if chip == 0 { None } else { f.channels().get(chip - 1).map(|(id, _)| id.clone()) };
        if filter == f.filter {
            return false;
        }
        f.filter = filter;
        f.render(now, animate);
        true
    }

    /// Infobulle d'une vidéo : son titre.
    pub fn video_title(&self, card: &str, i: usize, options: &BTreeMap<String, String>) -> Option<String> {
        self.feeds.get(card)?.list(options).get(i).map(|v| v.title.clone())
    }

    pub fn open_video(&mut self, card: &str, i: usize, options: &BTreeMap<String, String>) -> Option<(String, String)> {
        let f = self.feeds.get_mut(card)?;
        let list = f.list(options);
        let v = list.get(i)?;
        f.opened.retain(|id| *id != v.id);
        f.opened.insert(0, v.id.clone());
        f.opened.truncate(256);
        Some((v.url(), f.opened.join(" ")))
    }

    /// Molette sur la zone des vidéos : 48 px par cran (3 lignes de 16), 120 px de côté pour le carrousel.
    pub fn wheel(&mut self, card: &str, p: Point, delta: i32) -> bool {
        let Some(f) = self.feeds.get_mut(card) else { return false };
        let (max, viewport, horizontal) = {
            let d = f.drawn.borrow();
            (d.max_scroll, d.viewport, d.horizontal)
        };
        if !viewport.contains(p) || max <= 0.0 {
            return false;
        }
        let step = if horizontal { delta as f64 } else { delta as f64 / 120.0 * 48.0 };
        let to = (f.scroll - step).clamp(0.0, max);
        let moved = to != f.scroll;
        f.scroll = to;
        moved
    }

    /// Présentation qui change avec la taille de la carte : fondu de recomposition.
    pub fn reshape(&mut self, c: &CardView, now: f64, animate: bool) {
        if let Some(f) = self.feeds.get_mut(&c.id) {
            let mode = yt::resolve_mode(c.options.get("mode").map(String::as_str), Some(c.shape));
            if !f.mode.is_empty() && f.mode != mode && matches!(f.state, State::Videos) {
                f.render(now, animate);
            }
            f.mode = mode;
        }
    }
}

impl Feed {
    fn is_new(&self, v: &Video, now: i64) -> bool {
        v.published <= now && yt::is_new(v.published, self.last_seen.or(Some(now - 7 * 86400)), now) && !self.opened.contains(&v.id)
    }
    fn list(&self, options: &BTreeMap<String, String>) -> Vec<Video> {
        yt::select(&self.videos, self.filter.as_deref(), options.get("sort").is_some_and(|s| s == "oldest"), count(options))
    }

    /// Chaînes des vidéos (ordre d'apparition) : (identifiant, nom).
    fn channels(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for v in &self.videos {
            if !out.iter().any(|(id, _)| *id == v.channel_id) {
                out.push((v.channel_id.clone(), v.channel.clone()));
            }
        }
        out
    }

    /// Nouveau contenu (`Render` + `WidgetUi.Recompose`) : retour en haut, fondu 0,55 → 1 en 200 ms.
    fn render(&mut self, now: f64, animate: bool) {
        self.scroll = 0.0;
        (self.hover, self.mode) = (None, "");
        self.zoom.clear();
        self.fade = Anim::new(1.0);
        if animate {
            self.fade.from(0.55, RECOMPOSE_MS, Easing::Quadratic, now, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opened_video_survives_reopen_without_marking_other_channels() {
        let mut youtube = YouTube::new(Arc::new(|_| {}));
        let mut w = WidgetInstance { kind: "youtube".into(), ..Default::default() };
        let second = WidgetInstance { kind: "youtube".into(), ..Default::default() };
        youtube.sync(&[w.clone(), second.clone()]);
        youtube.ensure_feed(&w);
        assert!(youtube.feeds.contains_key(&second.id));
        let f = youtube.feeds.get_mut(&w.id).unwrap();
        let now = unix_now();
        let video = |id: &str| Video {
            id: id.into(),
            title: id.into(),
            channel: id.into(),
            published: now - 50,
            channel_id: id.into(),
            views: 0,
            is_short: false,
        };
        f.videos = vec![video("a"), video("b")];
        f.filter = Some("b".into());
        youtube.pause();
        let f = &youtube.feeds[&w.id];
        assert!(f.is_new(&video("a"), now) && f.is_new(&video("b"), now));
        let (_, seen) = youtube.open_video(&w.id, 0, &w.options).unwrap();
        assert_eq!(seen, "b");
        w.options.insert("openedVideos".into(), seen);
        youtube.feeds.clear();
        youtube.ensure_feed(&w);
        let f = &youtube.feeds[&w.id];
        assert!(!f.is_new(&video("b"), now));
        assert!(f.is_new(&video("a"), now));
        assert!(!f.is_new(&video("a"), now + 8 * 86400));
    }
}
