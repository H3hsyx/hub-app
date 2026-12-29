//! Widget Spotify dans le hub (`SpotifyWidget.cs`) : la musique en cours, partagée par toutes les cartes Spotify,
//! et l'état propre à chaque carte (survol, bouton pressé, mode immersif).
//! Hub fermé : plus d'observateur, plus d'animation, plus d'image sur la carte graphique.

use crate::view::{Anim, CardView};
use hub_core::motion::{timing, Easing};
use hub_core::primitives::{Point, Rect};
use hub_core::spotify::{self as logic, LyricLine, Spin};
use hub_render::image::{decode, Image};
use hub_render::spotify::{Hit, LyricMotion, QueueRow, Scene, View};
use hub_render::Gpu;
use hub_sys::media::{MediaCommand, MediaEvent, MediaWatcher, Timeline};
use std::cell::RefCell;
use std::sync::Arc;
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

const COVER_MS: f64 = 220.0;
const LYRIC_FADE_MS: f64 = 360.0;
const LYRIC_SHIFT_MS: f64 = 420.0;
const IDLE_MS: f64 = 2500.0;
const GLOW_MS: f64 = 160.0;
pub(crate) const HTTP_TIMEOUT_MS: i32 = 10_000;
pub(crate) const USER_AGENT: (&str, &str) = ("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Hub/1.0");

pub fn is_spotify_card(kind: &str) -> bool {
    matches!(kind, "spotify" | "spotify-lyrics")
}

/// Ne jamais attribuer la file d'un compte à une autre carte.
pub fn queue_owner(widgets: &[hub_core::WidgetInstance]) -> std::result::Result<Option<&hub_core::WidgetInstance>, ()> {
    let mut connected = widgets.iter().filter(|w| {
        is_spotify_card(&w.kind)
            && w.options.get("clientId").is_some_and(|s| !s.trim().is_empty())
            && w.options.get("refresh").is_some_and(|s| !s.is_empty())
    });
    let first = connected.next();
    if connected.next().is_some() {
        Err(())
    } else {
        Ok(first)
    }
}

/// Ce que les fils de travail envoient au fil principal.
pub enum Msg {
    Media(u32, MediaEvent),
    Cover(u32, Option<Image>),
    Logo(String, Option<Image>),
    Lyrics(u32, Vec<LyricLine>),
    Queue(u32, Box<QueueResult>),
}

/// File « À suivre » lue sur un fil de travail.
pub struct QueueResult {
    /// jetons rafraîchis (le jeton d'accès valide a pu être réutilisé : `None`)
    tokens: Option<logic::Tokens>,
    /// `None` : refusé, pas de réseau (la file est vidée, comme en C#)
    items: Option<Vec<logic::QueueItem>>,
    next: Option<Image>,
    arts: Vec<(String, Option<Image>)>,
}

/// Compte Spotify d'une carte connectée : identifiant de la carte, Client ID, jeton de rafraîchissement en clair.
#[derive(Clone, PartialEq)]
pub struct Account {
    pub card: String,
    pub client: String,
    pub refresh: String,
}

const QUEUE_EVERY_MS: f64 = 20_000.0;
const IMAGE_LIMIT: usize = 2 * 1024 * 1024;

pub(crate) fn fetch_image(url: &str, width: u32) -> Option<Image> {
    let data = hub_sys::http::request("GET", url, &[USER_AGENT], &[], HTTP_TIMEOUT_MS)
        .ok()
        .filter(|r| r.ok())
        .map(|r| r.body)
        .filter(|d| d.len() <= IMAGE_LIMIT)?;
    decode(&data, width).ok()
}

pub type Post = Arc<dyn Fn(Msg) + Send + Sync>;

/// Image gardée en mémoire centrale, et sur la carte graphique seulement hub ouvert.
#[derive(Default)]
pub(crate) struct Picture {
    pub(crate) image: Option<Image>,
    pub(crate) bitmap: Option<ID2D1Bitmap1>,
}

impl Picture {
    pub(crate) fn new(image: Option<Image>) -> Self {
        Picture { image, bitmap: None }
    }

    pub(crate) fn upload(&mut self, gpu: &Gpu) -> Result<()> {
        if let (Some(i), None) = (&self.image, &self.bitmap) {
            self.bitmap = Some(gpu.bitmap(i)?);
        }
        Ok(())
    }
}

/// Musique en cours dans Spotify.
pub struct Music {
    palette: Option<[u8; 3]>,
    previous_palette: Option<[u8; 3]>,
    post: Post,
    watcher: Option<MediaWatcher>,
    /// numéro de l'observateur : les messages d'un précédent sont ignorés
    generation: u32,
    /// numéro du morceau : les paroles d'un précédent sont ignorées
    version: u32,
    online_lyrics: bool,
    lyric_cancel: Arc<std::sync::atomic::AtomicBool>,
    duration_ms: i64,
    track: Option<(String, String)>,
    cover: Picture,
    previous: Option<Picture>,
    logo: Picture,
    logo_id: String,
    timeline: Option<Timeline>,
    lines: Vec<LyricLine>,
    texts: Vec<String>,
    lyric: LyricMotion,
    reserve_lyrics: bool,
    lyric_start: f64,
    cover_start: f64,
    spin: Spin,
    slide: Anim,
    /// barre tenue par la souris : position visée
    drag: Option<f64>,
    /// ce que montre la dernière image : on ne redessine que si ça change
    shown: (i64, i64, i32, bool),
    /// change avec le morceau, la pochette, les paroles, le logo ou la file
    revision: u32,
    account: Option<Account>,
    /// numéro du compte : la file d'un précédent est ignorée
    account_version: u32,
    access: Option<(String, std::time::Instant)>,
    queue: Vec<logic::QueueItem>,
    arts: std::collections::HashMap<String, Picture>,
    next_cover: Picture,
    queue_at: f64,
    queue_busy: bool,
    /// jeton de rafraîchissement changé par Spotify : à chiffrer dans les options de la carte
    pub rotated: Option<(String, String)>,
}

/// Tout ce dont dépend l'image d'une carte au repos, disque à part : tant que rien ne change, elle est rejouée.
#[derive(Clone, Copy, PartialEq)]
struct SceneKey {
    revision: u32,
    shown: (i64, i64, i32, bool),
    drag: Option<f64>,
    line: i32,
    hover: Option<Hit>,
    size: (f64, f64),
    layout: logic::Composition,
    advanced: bool,
    smoked: bool,
}

impl Music {
    pub fn new(post: Post) -> Self {
        Music {
            post,
            palette: None,
            previous_palette: None,
            watcher: None,
            generation: 0,
            version: 0,
            online_lyrics: true,
            lyric_cancel: Default::default(),
            duration_ms: 0,
            track: None,
            cover: Picture::default(),
            previous: None,
            logo: Picture::default(),
            logo_id: String::new(),
            timeline: None,
            lines: Vec::new(),
            texts: Vec::new(),
            lyric: LyricMotion::still(-1),
            reserve_lyrics: false,
            lyric_start: f64::MIN,
            cover_start: f64::MIN,
            spin: Spin::default(),
            slide: Anim::new(0.0),
            drag: None,
            shown: (0, 0, 0, false),
            revision: 0,
            account: None,
            account_version: 0,
            access: None,
            queue: Vec::new(),
            arts: Default::default(),
            next_cover: Picture::default(),
            queue_at: f64::MIN,
            queue_busy: false,
            rotated: None,
        }
    }

    /// Hub ouvert : on observe Spotify.
    pub fn resume(&mut self) {
        if self.watcher.is_some() {
            return;
        }
        self.generation += 1;
        let (generation, post) = (self.generation, self.post.clone());
        self.watcher = Some(MediaWatcher::new(logic::is_spotify, self.track.clone(), move |e| {
            post(match e {
                // l'image est décodée ici, pas sur le fil de la fenêtre
                MediaEvent::Cover(data) => Msg::Cover(generation, data.and_then(|d| decode(&d, 400).ok())),
                e => Msg::Media(generation, e),
            })
        }));
    }

    /// Hub fermé : tout s'arrête ; le dernier morceau affiché est gardé pour la prochaine ouverture.
    pub fn pause(&mut self, now: f64) {
        self.watcher = None;
        self.generation += 1;
        self.drag = None;
        self.spin.freeze(now);
        self.slide = Anim::new(self.slide.value(now));
        self.lyric = LyricMotion::still(self.lyric.to);
        self.cover_start = f64::MIN;
        if let Some(t) = &mut self.timeline {
            (t.position_ms, t.running) = (t.position(), false);
        }
        self.release();
    }

    /// Rend les images de la carte graphique (l'appareil est libéré peu après la fermeture du hub).
    pub fn release(&mut self) {
        let pictures = [&mut self.cover, &mut self.logo, &mut self.next_cover].into_iter().chain(self.previous.as_mut());
        for p in pictures.chain(self.arts.values_mut()) {
            p.bitmap = None;
        }
    }

    pub fn upload(&mut self, gpu: &Gpu) -> Result<()> {
        self.cover.upload(gpu)?;
        self.logo.upload(gpu)?;
        self.next_cover.upload(gpu)?;
        for p in self.arts.values_mut() {
            p.upload(gpu)?;
        }
        self.previous.as_mut().map_or(Ok(()), |p| p.upload(gpu))
    }

    pub fn command(&self, c: MediaCommand) {
        if let Some(w) = &self.watcher {
            w.send(c);
        }
    }

    pub fn drag(&mut self, f: Option<f64>) {
        self.drag = f;
    }

    pub fn dragging(&self) -> Option<f64> {
        self.drag
    }

    /// Message d'un fil de travail ; vrai s'il faut redessiner.
    pub fn on_message(&mut self, m: Msg, now: f64, animate: bool) -> bool {
        match m {
            Msg::Media(g, _) | Msg::Cover(g, _) if g != self.generation => return false,
            Msg::Media(_, MediaEvent::Closed) => self.show_nothing(now, animate),
            Msg::Media(_, MediaEvent::Track { app_id, title, artist, duration_ms }) => {
                self.find_logo(app_id);
                if self.track.as_ref().is_some_and(|(t, a)| *t == title && *a == artist) {
                    return false;
                }
                if self.track.is_some() {
                    self.cover_start = f64::MIN;
                    self.previous = Some(Picture { image: self.cover.image.clone(), bitmap: self.cover.bitmap.clone() });
                }
                self.duration_ms = duration_ms;
                if self.online_lyrics {
                    self.find_lyrics(title.clone(), artist.clone(), duration_ms);
                }
                self.track = Some((title, artist));
                self.queue_at = f64::MIN; // la file avance avec le morceau
                self.await_lyrics();
            }
            Msg::Media(_, MediaEvent::Timeline(t)) => {
                self.timeline = Some(t);
                self.tick(now, animate);
            }
            Msg::Media(_, MediaEvent::Cover(_)) => return false, // décodée sur son fil : `Msg::Cover`
            Msg::Cover(_, image) => self.set_cover(image, now, animate),
            Msg::Logo(id, image) if id == self.logo_id => self.logo = Picture::new(image),
            Msg::Lyrics(v, lines) if self.online_lyrics && v == self.version => {
                self.set_lines(lines);
                self.tick(now, false);
            }
            Msg::Queue(v, r) if v == self.account_version => {
                self.queue_busy = false;
                let r = *r;
                if let Some(t) = r.tokens {
                    let expires = std::time::Instant::now() + std::time::Duration::from_secs(t.valid_s.max(0) as u64);
                    self.access = Some((t.access, expires));
                    if let (Some(new), Some(a)) = (t.refresh.filter(|r| !r.is_empty()), self.account.as_mut()) {
                        if new != a.refresh {
                            a.refresh = new.clone(); // Spotify peut changer le jeton : on garde le nouveau
                            self.rotated = Some((a.card.clone(), new));
                        }
                    }
                }
                if r.items.is_none() {
                    self.access = None;
                }
                self.queue = r.items.unwrap_or_default();
                let urls: Vec<&str> = self.queue.iter().filter_map(|q| q.cover.as_deref()).collect();
                self.arts.retain(|u, _| urls.contains(&u.as_str()));
                for (url, image) in r.arts {
                    self.arts.insert(url, Picture::new(image));
                }
                self.next_cover = Picture::new(r.next);
            }
            Msg::Logo(..) | Msg::Lyrics(..) | Msg::Queue(..) => return false,
        }
        self.revision += 1;
        true
    }

    fn show_nothing(&mut self, now: f64, animate: bool) {
        self.version += 1;
        (self.track, self.timeline, self.previous, self.drag) = (None, None, None, None);
        self.set_lines(Vec::new());
        self.set_cover(None, now, animate);
        self.tick(now, animate);
    }

    fn set_cover(&mut self, image: Option<Image>, now: f64, animate: bool) {
        self.previous_palette = self.palette;
        self.palette = image.as_ref().and_then(hub_render::compact::album_color);
        self.cover = Picture::new(image);
        self.cover_start =
            if animate && self.cover.image.is_some() && self.previous.as_ref().is_some_and(|p| p.image.is_some()) { now } else { f64::MIN };
    }

    fn await_lyrics(&mut self) {
        let keep = self.online_lyrics && (self.reserve_lyrics || self.texts.iter().any(|s| !s.trim().is_empty()));
        self.set_lines(Vec::new());
        self.reserve_lyrics = keep;
    }

    fn set_lines(&mut self, lines: Vec<LyricLine>) {
        self.reserve_lyrics = false;
        self.texts = lines.iter().map(|l| l.text.clone()).collect();
        self.lines = lines;
        self.lyric = LyricMotion::still(-1);
        self.lyric_start = f64::MIN;
    }

    /// Vrai logo de Spotify à la place de la tuile verte ; cherché une seule fois par appli.
    fn find_logo(&mut self, id: String) {
        if id == self.logo_id {
            return;
        }
        self.logo_id = id.clone();
        let post = self.post.clone();
        std::thread::spawn(move || {
            let logo = hub_sys::shell_apps::logo_for(&id, 96).map(|p| Image { width: p.width, height: p.height, pixels: p.data });
            post(Msg::Logo(id, logo));
        });
    }

    pub fn set_online_lyrics(&mut self, enabled: bool) {
        if self.online_lyrics == enabled {
            return;
        }
        self.online_lyrics = enabled;
        self.version += 1;
        self.revision += 1;
        self.lyric_cancel.store(true, std::sync::atomic::Ordering::Release);
        self.set_lines(Vec::new());
        if enabled {
            if let Some((title, artist)) = self.track.clone() {
                self.find_lyrics(title, artist, self.duration_ms);
            }
        }
    }

    fn find_lyrics(&mut self, title: String, artist: String, duration_ms: i64) {
        self.lyric_cancel.store(true, std::sync::atomic::Ordering::Release);
        self.lyric_cancel = Default::default();
        let cancel = self.lyric_cancel.clone();
        self.version += 1;
        let (version, post) = (self.version, self.post.clone());
        std::thread::spawn(move || {
            let (exact, search) = logic::lyrics_urls(&title, &artist, duration_ms);
            let get = |url: &str| {
                if cancel.load(std::sync::atomic::Ordering::Acquire) {
                    return None;
                }
                let r = hub_sys::http::request("GET", url, &[USER_AGENT], &[], HTTP_TIMEOUT_MS).ok()?;
                Some((r.ok(), String::from_utf8(r.body).unwrap_or_default()))
            };
            // pas de réseau, service en panne : simplement pas de paroles
            let lines = match get(&exact) {
                None => Vec::new(),
                Some((ok, json)) => {
                    let lines = if ok { logic::exact_lyrics(&json) } else { Vec::new() };
                    if lines.is_empty() {
                        get(&search).filter(|(ok, _)| *ok).map_or(Vec::new(), |(_, json)| logic::best_lyrics(&json, duration_ms))
                    } else {
                        lines
                    }
                }
            };
            post(Msg::Lyrics(version, lines));
        });
    }

    /// Carte connectée dont la file est affichée ; un autre compte repart de zéro.
    pub fn set_account(&mut self, account: Option<Account>) {
        if account == self.account {
            return;
        }
        self.account_version += 1;
        (self.account, self.access, self.queue_busy, self.queue_at) = (account, None, false, f64::MIN);
        self.queue.clear();
        self.arts.clear();
        self.next_cover = Picture::default();
        self.revision += 1;
    }

    /// File relue toutes les 20 s, et après chaque changement de morceau.
    fn load_queue(&mut self, now: f64) {
        if self.watcher.is_none() || self.queue_busy || now < self.queue_at + QUEUE_EVERY_MS {
            return;
        }
        let Some(a) = self.account.clone() else { return };
        (self.queue_busy, self.queue_at) = (true, now);
        let access = self.access.clone().filter(|(_, until)| *until > std::time::Instant::now()).map(|(a, _)| a);
        let known: Vec<String> = self.arts.keys().cloned().collect();
        let (version, post) = (self.account_version, self.post.clone());
        std::thread::spawn(move || {
            let tokens = if access.is_some() { None } else { hub_sys::spotify_api::refresh(&a.client, &a.refresh) };
            let items = access.as_deref().or(tokens.as_ref().map(|t| t.access.as_str())).and_then(hub_sys::spotify_api::queue);
            let list = items.as_deref().unwrap_or_default();
            let next = list.first().and_then(|q| q.cover.as_deref()).and_then(|u| fetch_image(u, 240));
            let mut arts: Vec<(String, Option<Image>)> = Vec::new();
            for url in list.iter().filter_map(|q| q.cover.as_deref()) {
                if !known.iter().any(|k| k == url) && !arts.iter().any(|(k, _)| k == url) {
                    arts.push((url.to_owned(), fetch_image(url, 76)));
                }
            }
            post(Msg::Queue(version, Box::new(QueueResult { tokens, items, next, arts })));
        });
    }

    fn playing(&self) -> bool {
        self.timeline.is_some_and(|t| t.playing)
    }

    /// Temps, disque et ligne chantée ; vrai si l'image affichée doit changer.
    pub fn tick(&mut self, now: f64, animate: bool) -> bool {
        self.load_queue(now);
        let on = self.playing() && self.watcher.is_some();
        if animate {
            if on != self.spin.turning() {
                self.spin.set(on, now);
                let (x, ms) = if on { (34.0, 600.0) } else { (0.0, 700.0) };
                self.slide.to(x, ms, Easing::Cubic, now, true);
            }
        } else {
            self.spin.freeze(now);
            self.slide = Anim::new(if on { 34.0 } else { 0.0 });
        }
        let (pos, end) = self.position();
        let index = logic::index_at(&self.lines, pos);
        let moved = index != self.lyric.to;
        if moved {
            self.lyric = LyricMotion { from: self.lyric.to, to: index, fade: 0.0, shift: 0.0 };
            self.lyric_start = if animate { now } else { f64::MIN };
        }
        // la barre fait ~230 unités de large : 700 pas, c'est moins d'un demi-pixel
        let shown = (pos / 1000, (end - pos) / 1000, (logic::progress(pos, end) * 700.0) as i32, self.playing());
        let changed = moved || shown != self.shown;
        self.shown = shown;
        changed
    }

    fn position(&self) -> (i64, i64) {
        self.timeline.map_or((0, 0), |t| (t.position(), t.end_ms))
    }

    /// Une animation demande une image par rafraîchissement ; `vinyl` : un disque est affiché.
    pub fn animating(&mut self, now: f64, vinyl: bool) -> bool {
        (vinyl && (self.spin.active(now) | self.slide.active(now)))
            || now < self.cover_start + COVER_MS
            || (!self.lines.is_empty() && now < self.lyric_start + LYRIC_SHIFT_MS)
    }

    /// Dessine une carte Spotify dans `content` et retient ses zones cliquables.
    pub fn draw(&self, gpu: &Gpu, c: &CardView, state: &CardState, content: Rect, advanced: bool, now: f64) -> Result<()> {
        let layout = state.layout(c);
        let (pos, end) = self.position();
        let (title, artist) =
            self.track.as_ref().map_or(("Spotify n'est pas ouvert", "Lance une musique dans Spotify"), |(t, a)| (t.as_str(), a.as_str()));
        let timed = self.track.is_some() && end > 0;
        let elapsed = if timed { logic::format_time(self.drag.map_or(pos, |f| (end as f64 * f) as i64)) } else { String::new() };
        let remaining = if timed { format!("-{}", logic::format_time(end - pos)) } else { String::new() };
        let lyric_t = now - self.lyric_start;
        let lyric =
            LyricMotion { fade: (lyric_t / LYRIC_FADE_MS).min(1.0), shift: Easing::Cubic.ease_out(lyric_t / LYRIC_SHIFT_MS), ..self.lyric };
        let owner = state.connected && self.account.as_ref().is_some_and(|a| a.card == c.id);
        let queue = if owner { self.queue.as_slice() } else { &[] };
        let upcoming: Vec<QueueRow> = queue
            .iter()
            .map(|q| QueueRow {
                title: &q.title,
                artist: &q.artist,
                cover: q.cover.as_ref().and_then(|u| self.arts.get(u)).and_then(|p| p.bitmap.as_ref()),
            })
            .collect();
        let view = View {
            mode: layout.mode,
            lyrics: layout.lyrics,
            queue: layout.queue,
            styles: &c.text_styles,
            title,
            artist,
            elapsed: &elapsed,
            remaining: &remaining,
            cover: self.cover.bitmap.as_ref(),
            reserve_lyrics: self.reserve_lyrics,
            cover_in: ((now - self.cover_start) / COVER_MS).min(1.0),
            progress: self.drag.unwrap_or_else(|| logic::progress(pos, end)),
            playing: self.playing(),
            enabled: self.track.is_some(),
            spin: self.spin.angle(now),
            slide: self.slide.value(now),
            back_left: self.previous.as_ref().map(|p| p.bitmap.as_ref()),
            back_right: (!queue.is_empty()).then_some(self.next_cover.bitmap.as_ref()),
            lines: &self.texts,
            lyric,
            has_track: self.track.is_some(),
            upcoming: &upcoming,
            connected: owner,
            chrome: state.chrome.value(now),
            logo: self.logo.bitmap.as_ref(),
            advanced,
            hover: state.hover,
            press: state.press.map(|(h, a)| (h, a.value(now))),
            smoked: c.glass && crate::view::smoked(&c.kind),
            glow: state.glow.value(now),
            glow_out: state.glow_out.map(|h| (h, 1.0 - state.glow.value(now))),
        };
        let (cover_in, at_rest) = (view.cover_in, state.at_rest(now));
        let look = hub_render::compact::look(&c.options);
        if let Some(color) = self.palette.filter(|_| look != 1 && (look == 2 || c.glass)) {
            let t = cover_in.clamp(0., 1.);
            let t = t * t * (3. - 2. * t);
            let old = self.previous_palette.unwrap_or(color);
            let tone = std::array::from_fn(|i| (old[i] as f64 * (1. - t) + color[i] as f64 * t).round() as u8);
            let area = hub_render::widgets::content_rect(c.rect, &c.kind, c.glass);
            let s = c.content_scale;
            let pad = if look == 2 { 0. } else { 3. };
            let bounds = hub_core::primitives::rect(
                (c.rect.x - area.x + pad) / s,
                (c.rect.y - area.y + pad) / s,
                (c.rect.width - pad * 2.) / s,
                (c.rect.height - pad * 2.) / s,
            );
            hub_render::compact::album(gpu, bounds, tone, look == 2)?;
        }
        if cover_in < 1.0 || lyric.shift < 1.0 || !at_rest {
            // fondu ou bouton en mouvement : tout change à chaque image
            *state.hits.borrow_mut() = hub_render::spotify::draw(gpu, content, &view)?;
            return Ok(());
        }
        let key = SceneKey {
            revision: self.revision,
            shown: self.shown,
            drag: self.drag,
            line: self.lyric.to,
            hover: state.hover,
            size: (content.width, content.height),
            layout,
            advanced,
            smoked: view.smoked,
        };
        let mut scene = state.scene.borrow_mut();
        if scene.as_ref().is_none_or(|(k, _)| *k != key) {
            let new = Scene::record(gpu, content, &view)?;
            *state.hits.borrow_mut() = new.hits.clone();
            *scene = Some((key, new));
        }
        scene.as_ref().map_or(Ok(()), |(_, s)| s.draw(gpu, view.spin, view.slide))
    }
}

/// État propre à une carte Spotify.
pub struct CardState {
    pub hover: Option<Hit>,
    hits: RefCell<Vec<(Rect, Hit)>>,
    scene: RefCell<Option<(SceneKey, Scene)>>,
    press: Option<(Hit, Anim)>,
    /// survol animé des boutons (verre fumé) : allumage du survolé, extinction de `glow_out`
    glow: Anim,
    glow_out: Option<Hit>,
    chrome: Anim,
    idle_at: Option<f64>,
    inside: bool,
    immersive: bool,
    connected: bool,
}

impl CardState {
    /// `None` si la carte n'est pas un widget Spotify.
    pub fn new(kind: &str, options: &std::collections::BTreeMap<String, String>, now: f64) -> Option<Self> {
        if !is_spotify_card(kind) {
            return None;
        }
        let get = |k: &str| options.get(k).map(String::as_str);
        let immersive = get("immersive") == Some("true");
        Some(CardState {
            hover: None,
            hits: RefCell::default(),
            scene: RefCell::default(),
            press: None,
            glow: Anim::new(1.0),
            glow_out: None,
            chrome: Anim::new(1.0),
            idle_at: immersive.then_some(now + IDLE_MS),
            inside: false,
            immersive,
            connected: get("clientId").is_some_and(|c| !c.trim().is_empty()) && !hub_core::secret::unprotect(get("refresh")).is_empty(),
        })
    }

    pub fn layout(&self, c: &CardView) -> logic::Composition {
        // comme la fabrique C# : « Paroles (Spotify) » s'ouvre sur les paroles
        let mode = c.options.get("mode").map(String::as_str).or((c.kind == "spotify-lyrics").then_some("lyrics"));
        logic::composition(mode, Some(c.shape), self.connected)
    }

    /// Élément cliquable sous ce point du contenu.
    pub fn invalidate(&self) {
        self.scene.borrow_mut().take();
    }
    pub fn hit(&self, p: Point) -> Option<(Hit, Rect)> {
        self.hits.borrow().iter().find(|(r, _)| r.contains(p)).map(|(r, h)| (*h, *r))
    }

    pub fn bar(&self) -> Option<Rect> {
        self.hits.borrow().iter().find(|(_, h)| *h == Hit::Bar).map(|(r, _)| *r)
    }

    pub fn press(&mut self, h: Hit, down: bool, now: f64, animate: bool) {
        let mut a = self.press.filter(|(p, _)| *p == h).map_or(Anim::new(1.0), |(_, a)| a);
        if down {
            a.to(timing::BUTTON_PRESSED, timing::PRESS_MS, Easing::Quadratic, now, animate);
        } else {
            a.to(1.0, timing::RELEASE_MS, timing::RELEASE, now, animate);
        }
        self.press = Some((h, a));
    }

    /// Nouveau bouton survolé : il s'allume pendant que le précédent s'éteint (160 ms).
    pub fn set_hover(&mut self, h: Option<Hit>, now: f64, animate: bool) {
        if h == self.hover {
            return;
        }
        self.glow_out = std::mem::replace(&mut self.hover, h);
        self.glow = Anim::new(0.0);
        self.glow.to(1.0, GLOW_MS, Easing::Quadratic, now, animate);
    }

    /// Mode immersif : les commandes reviennent sous la souris et s'effacent 2,5 s après son départ.
    pub fn pointer_inside(&mut self, inside: bool, now: f64, animate: bool) {
        let was = std::mem::replace(&mut self.inside, inside);
        if inside && !was {
            self.idle_at = None;
            self.fade_chrome(true, now, animate);
        } else if !inside && was && self.immersive {
            self.idle_at = Some(now + IDLE_MS);
        }
    }

    fn fade_chrome(&mut self, visible: bool, now: f64, animate: bool) {
        self.chrome.to(if visible || !self.immersive { 1.0 } else { 0.0 }, timing::FADE_MS, Easing::Quadratic, now, animate);
    }

    /// Vrai si les commandes commencent à s'effacer.
    pub fn tick(&mut self, now: f64, animate: bool) -> bool {
        let due = self.idle_at.is_some_and(|t| now >= t);
        if due {
            self.idle_at = None;
            self.fade_chrome(false, now, animate);
        }
        due
    }

    /// Commandes ni en fondu, ni cachées, ni enfoncées.
    fn at_rest(&self, now: f64) -> bool {
        self.chrome.value(now) == 1.0 && self.press.is_none() && self.glow.value(now) == 1.0
    }

    pub fn animating(&mut self, now: f64) -> bool {
        if self.press.is_some_and(|(_, mut a)| !a.active(now) && a.target() == 1.0) {
            self.press = None; // rebond terminé
        }
        self.chrome.active(now) | self.glow.active(now) | self.press.as_mut().is_some_and(|(_, a)| a.active(now))
    }
}

/// Fraction visée sur la barre (`GlassProgressBar.FractionAt`).
pub fn bar_fraction(bar: Rect, x: f64) -> f64 {
    if bar.width > 5.0 {
        ((x - bar.x - 2.5) / (bar.width - 5.0)).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn music() -> Music {
        Music::new(Arc::new(|_| {}))
    }

    fn timeline(position_ms: i64) -> MediaEvent {
        MediaEvent::Timeline(Timeline { position_ms, end_ms: 100_000, playing: true, running: false, at: Instant::now() })
    }

    #[test]
    fn lyrics_off_clears_text_and_rejects_late_answers() {
        let mut m = music();
        let line = vec![LyricLine { at_ms: 0, text: "test".into() }];
        m.set_lines(line.clone());
        let cancel = m.lyric_cancel.clone();
        let v = m.version;
        m.set_online_lyrics(false);
        assert!(cancel.load(std::sync::atomic::Ordering::Acquire));
        assert!(!m.on_message(Msg::Lyrics(v, line), 0., false));
        assert!(m.lines.is_empty() && m.texts.is_empty());
    }

    #[test]
    fn skip_rapide_conserve_la_place_sans_montrer_les_anciennes_paroles() {
        let mut m = music();
        m.set_lines(vec![LyricLine { at_ms: 0, text: "test".into() }]);
        m.await_lyrics();
        m.await_lyrics();
        assert!(m.reserve_lyrics && m.texts.is_empty());
        m.version = 2;
        assert!(!m.on_message(Msg::Lyrics(1, vec![]), 0., true));
        assert!(m.reserve_lyrics);
        assert!(m.on_message(Msg::Lyrics(2, vec![]), 0., true));
        assert!(!m.reserve_lyrics);
    }
    #[test]
    fn messages_perimes_ignores() {
        let mut m = music();
        m.generation = 2;
        assert!(!m.on_message(Msg::Media(1, timeline(5000)), 0.0, false));
        assert!(m.on_message(Msg::Media(2, timeline(5000)), 0.0, false) && m.position().0 == 5000);
        m.version = 3;
        let line = vec![LyricLine { at_ms: 0, text: "a".into() }];
        assert!(!m.on_message(Msg::Lyrics(2, line.clone()), 0.0, false) && m.lines.is_empty());
        assert!(m.on_message(Msg::Lyrics(3, line), 0.0, false));
        assert_eq!(m.lyric.to, 0);
        assert!(m.on_message(Msg::Media(2, MediaEvent::Closed), 0.0, false));
        assert!(m.lines.is_empty() && !m.playing() && m.track.is_none());
    }

    #[test]
    fn redessine_seulement_si_ca_change() {
        let mut m = music();
        m.on_message(Msg::Media(0, timeline(5000)), 0.0, false);
        assert!(!m.tick(0.0, false));
        m.on_message(Msg::Media(0, timeline(6000)), 0.0, false);
        assert!(!m.tick(0.0, false));
        m.timeline.as_mut().unwrap().position_ms = 7000;
        assert!(m.tick(0.0, false));
    }

    /// Le vrai chemin du hub : carte, dessin dans la carte, zones cliquables ramenées dans le contenu.
    #[test]
    fn carte_dans_le_hub() {
        use crate::view::Painter;
        use hub_core::primitives::{rect, Size, Vector};
        let gpu = Gpu::new(true).unwrap();
        let theme = Default::default();
        let mut m = music();
        let paint = |m: &Music, c: &CardView, now: f64| {
            let p = Painter {
                gpu: &gpu,
                viewport: Size { width: 700.0, height: 700.0 },
                scale: 1.0,
                backdrop: None,
                theme: &theme,
                advanced: true,
                music: Some(m),
                youtube: None,
                twitch: None,
                apps: None,
                live: None,
                now,
            };
            gpu.render(700, 700, |_| p.draw(c, now, (1.0, 0.0, 1.0), Vector { x: 0.0, y: 0.0 }, false, &crate::widgets::now())).unwrap()
        };
        let w = hub_core::WidgetInstance { kind: "spotify".into(), w: 0.6, h: 0.8, ..Default::default() };
        let r = rect(100.0, 80.0, 460.0, 560.0);
        let mut c = Painter {
            gpu: &gpu,
            viewport: Size { width: 700.0, height: 700.0 },
            scale: 1.0,
            backdrop: None,
            theme: &theme,
            advanced: true,
            music: None,
            youtube: None,
            twitch: None,
            apps: None,
            live: None,
            now: 0.0,
        }
        .card(&w, r, 0.0)
        .unwrap();

        // sans musique : boutons grisés, rien de cliquable
        paint(&m, &c, 10_000.0);
        assert!(c.spotify.as_ref().unwrap().hits.borrow().is_empty());

        m.track = Some(("Titre".into(), "Artiste".into()));
        m.on_message(Msg::Media(0, timeline(25_000)), 0.0, false);
        let mut cover = Image::new(40, 40);
        cover.pixels.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[40, 90, 220, 255]));
        m.on_message(Msg::Cover(0, Some(cover)), 0.0, false);
        m.upload(&gpu).unwrap();
        let drawn = paint(&m, &c, 10_000.0);
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/parity");
        std::fs::create_dir_all(&out).unwrap();
        hub_render::image::save_png(&drawn, &out.join("hub-spotify.png")).unwrap();
        let state = c.spotify.as_ref().unwrap();
        for wanted in [Hit::Prev, Hit::Play, Hit::Next, Hit::Bar] {
            let (zone, _) = *state.hits.borrow().iter().find(|(_, h)| *h == wanted).unwrap();
            let area = hub_render::widgets::content_rect(r, "spotify", true);
            let s = c.content_scale;
            let on_screen = Point { x: area.x + (zone.x + zone.width / 2.0) * s, y: area.y + (zone.y + zone.height / 2.0) * s };
            assert!(r.contains(on_screen));
            assert_eq!(state.hit(crate::widgets::content_point(&c, on_screen)).unwrap().0, wanted);
        }
        assert!(state.scene.borrow().is_some());
        assert_eq!(paint(&m, &c, 10_000.0).pixels, drawn.pixels); // rejoué à l'identique

        // bouton enfoncé puis relâché : l'image change, puis revient
        c.spotify.as_mut().unwrap().press(Hit::Play, true, 0.0, false);
        assert_ne!(paint(&m, &c, 10_000.0).pixels, drawn.pixels);
        c.spotify.as_mut().unwrap().press(Hit::Play, false, 0.0, false);
        assert!(!c.spotify.as_mut().unwrap().animating(10_000.0));
        assert_eq!(paint(&m, &c, 10_000.0).pixels, drawn.pixels);

        // Deux pochettes unies. Le centre doit traverser une couleur intermédiaire,
        // sans déplacement des commandes pendant la recherche des paroles.
        m.on_message(Msg::Lyrics(m.version, vec![LyricLine { at_ms: 0, text: "test".into() }]), 10000., false);
        let before = paint(&m, &c, 10000.);
        let buttons = c.spotify.as_ref().unwrap().hits.borrow().clone();
        let sample = before.pixels.chunks_exact(4).position(|p| p == [40, 90, 220, 255]).unwrap() * 4;
        m.await_lyrics();
        m.previous = Some(std::mem::take(&mut m.cover));
        let mut next = Image::new(40, 40);
        next.pixels.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[220, 90, 40, 255]));
        m.on_message(Msg::Cover(0, Some(next)), 10000., true);
        m.upload(&gpu).unwrap();
        let mid = paint(&m, &c, 10000. + COVER_MS / 2.);
        assert!((120..=140).contains(&mid.pixels[sample]));
        assert_eq!(*c.spotify.as_ref().unwrap().hits.borrow(), buttons);
        let end = paint(&m, &c, 10000. + COVER_MS);
        assert_eq!(end.pixels[sample], 220);
        assert_eq!(*c.spotify.as_ref().unwrap().hits.borrow(), buttons);
        for i in 0..10 {
            let mut art = Image::new(12, 12);
            art.pixels.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[42, i * 20, 190, 255]));
            let time = 11000. + i as f64 * 30.;
            m.previous = Some(std::mem::take(&mut m.cover));
            m.on_message(Msg::Cover(0, Some(art)), time, true);
            m.upload(&gpu).unwrap();
            assert_eq!(m.palette, Some([190, i * 20, 42]));
            paint(&m, &c, time + 15.);
            assert_eq!(*c.spotify.as_ref().unwrap().hits.borrow(), buttons);
        }
        m.pause(12_000.0);
        assert!(m.cover.bitmap.is_none() && m.cover.image.is_some());
    }

    #[test]
    fn immersif_et_barre() {
        let options = [("immersive".to_owned(), "true".to_owned())].into();
        let mut c = CardState::new("spotify", &options, 0.0).unwrap();
        assert!(!c.tick(2000.0, false) && c.tick(2500.0, false) && c.chrome.target() == 0.0);
        c.pointer_inside(true, 3000.0, false);
        assert_eq!(c.chrome.target(), 1.0);
        c.pointer_inside(false, 4000.0, false);
        assert!(!c.tick(6000.0, false) && c.tick(6500.0, false));
        assert!(CardState::new("clock", &options, 0.0).is_none());
        let bar = hub_core::primitives::rect(10.0, 0.0, 105.0, 14.0);
        assert_eq!((bar_fraction(bar, 0.0), bar_fraction(bar, 62.5), bar_fraction(bar, 500.0)), (0.0, 0.5, 1.0));
    }

    #[test]
    fn onglet_options_etat_du_compte() {
        use crate::widgets::{options_view, SpotifyLogin};
        use hub_render::ui::{find, Kind};
        let status = |options: &std::collections::BTreeMap<String, String>, login: &SpotifyLogin| {
            let view = options_view("spotify", options, login).unwrap();
            let Kind::Stack { children, .. } = &view.kind else { panic!() };
            let Kind::Text { text, .. } = &children.last().unwrap().kind else { panic!() };
            text.clone()
        };
        let mut options = std::collections::BTreeMap::new();
        assert_eq!(status(&options, &SpotifyLogin::default()), "Compte non connecté.");
        options.insert("refresh".into(), hub_core::secret::protect("jeton"));
        assert_eq!(status(&options, &SpotifyLogin::default()), "Compte connecté.");
        let busy = SpotifyLogin { request: 0, note: Some("Autorise le hub dans la page qui vient de s'ouvrir…"), busy: true, rows: None };
        assert_eq!(status(&options, &busy), busy.note.unwrap());
        let view = options_view("spotify", &options, &busy).unwrap();
        assert!(matches!(find(&view, "login").unwrap().kind, Kind::Button { enabled: false, .. }));
        // le widget Paroles s'ouvre sur sa présentation
        let lyrics = options_view("spotify-lyrics", &Default::default(), &SpotifyLogin::default()).unwrap();
        let lyrics_index = hub_core::spotify::MODES.iter().position(|m| m.0 == "lyrics").unwrap();
        assert!(matches!(find(&lyrics, "mode").unwrap().kind, Kind::Combo { selected, .. } if selected == lyrics_index));
    }
}

#[cfg(test)]
mod account_tests {
    use super::*;
    #[test]
    fn ambiguous_queue_never_depends_on_widget_order() {
        let mut a = hub_core::WidgetInstance { kind: "spotify".into(), ..Default::default() };
        a.options.insert("clientId".into(), "client".into());
        a.options.insert("refresh".into(), "one".into());
        let mut b = hub_core::WidgetInstance { kind: "spotify-lyrics".into(), ..Default::default() };
        b.options = a.options.clone();
        let mut cards = vec![a, b];
        assert!(queue_owner(&cards).is_err());
        cards.reverse();
        assert!(queue_owner(&cards).is_err());
        cards[0].options.remove("refresh");
        assert_eq!(queue_owner(&cards).unwrap().unwrap().id, cards[1].id);
    }
}
