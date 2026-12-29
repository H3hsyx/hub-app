//! Widget Twitch branché dans le hub (`TwitchWidget.cs`) : qui est en live parmi les chaînes choisies, via l'API officielle
//! (jeton « client credentials » du Client ID et du Secret de l'utilisateur, Secret chiffré DPAPI dans les options).
//! Relu à chaque ouverture puis toutes les 2 min hub ouvert ; rien ne tourne hub fermé.

use crate::images::Images;
use crate::spotify::{HTTP_TIMEOUT_MS, USER_AGENT};
use crate::view::{Anim, CardView};
use hub_core::motion::Easing;
use hub_core::primitives::{Point, Rect};
use hub_core::twitch::{self as tw, Stream};
use hub_core::WidgetInstance;
use hub_render::image::Image;
use hub_render::twitch::{Body, Drawn, Hit, Live, Offline, View};
use hub_render::Gpu;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::Result;

const ZOOM_MS: f64 = 180.0;
const RECOMPOSE_MS: f64 = 200.0;
/// les vieilles miniatures ne s'accumulent pas (comme le C#)
const IMAGE_CACHE: usize = 60;
pub const REFRESH_MS: u32 = 2 * 60 * 1000;

pub enum Msg {
    Loaded(String, u32, Box<Loaded>),
    Image(String, Option<Image>),
}

pub type Post = Arc<dyn Fn(Msg) + Send + Sync>;

pub struct Loaded {
    token: Option<(String, Instant)>,
    outcome: std::result::Result<(Vec<Stream>, Vec<String>), &'static str>,
    avatars: Vec<(String, String)>,
}

enum State {
    Empty,
    Message(&'static str),
    Loaded,
}

pub struct Feed {
    state: State,
    live: Vec<Stream>,
    logins: Vec<String>,
    featured: Option<String>,
    token: Option<(String, Instant)>,
    avatars: HashMap<String, String>,
    loading: bool,
    generation: u32,
    scroll: f64,
    zoom: Anim,
    hover_thumb: bool,
    fade: Anim,
    layout: &'static str,
    drawn: RefCell<Drawn>,
}

pub fn is_twitch(kind: &str) -> bool {
    kind == "twitch"
}

fn client_id(o: &BTreeMap<String, String>) -> String {
    o.get("clientId").map_or(String::new(), |c| c.trim().to_owned())
}

fn ready(o: &BTreeMap<String, String>) -> bool {
    !tw::logins(o.get("channels").map_or("", String::as_str)).is_empty()
        && !client_id(o).is_empty()
        && !hub_core::secret::unprotect(o.get("secret").map(String::as_str)).is_empty()
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn query(key: &str, logins: &[String]) -> String {
    logins.iter().take(100).map(|l| format!("{key}={}", hub_core::spotify::escape(l))).collect::<Vec<_>>().join("&")
}

/// Lives en cours ; `Ok(None)` si le jeton n'est plus valable (401).
fn streams(client: &str, token: &str, logins: &[String]) -> std::result::Result<Option<Vec<Stream>>, &'static str> {
    let url = format!("https://api.twitch.tv/helix/streams?first=100&{}", query("user_login", logins));
    let auth = format!("Bearer {token}");
    let r = hub_sys::http::request("GET", &url, &[USER_AGENT, ("Client-Id", client), ("Authorization", &auth)], &[], HTTP_TIMEOUT_MS)
        .map_err(|_| NETWORK)?;
    match r.status {
        401 => Ok(None),
        _ if r.ok() => Ok(Some(tw::parse_streams(&String::from_utf8_lossy(&r.body)))),
        code => Err(status_message(code)),
    }
}

fn users(client: &str, token: &str, logins: &[String]) -> Vec<(String, String)> {
    let url = format!("https://api.twitch.tv/helix/users?{}", query("login", logins));
    let auth = format!("Bearer {token}");
    match hub_sys::http::request("GET", &url, &[USER_AGENT, ("Client-Id", client), ("Authorization", &auth)], &[], HTTP_TIMEOUT_MS) {
        Ok(r) if r.ok() => tw::parse_users(&String::from_utf8_lossy(&r.body)),
        _ => Vec::new(), // sans photos, l'affichage marche quand même
    }
}

const NETWORK: &str = "Twitch inaccessible. Vérifie ta connexion Internet.";
fn status_message(code: u32) -> &'static str {
    match code {
        400 => "Requête Twitch invalide. Vérifie la configuration.",
        401 => "Authentification Twitch refusée. Vérifie les identifiants.",
        403 => "Accès refusé par Twitch.",
        429 => "Trop de requêtes. Réessaie plus tard.",
        500..=599 => "Service Twitch temporairement indisponible.",
        _ => "Réponse Twitch inattendue.",
    }
}

fn token(client: &str, secret: &str) -> std::result::Result<(String, Instant), &'static str> {
    let body = hub_core::spotify::form(&[("client_id", client), ("client_secret", secret), ("grant_type", "client_credentials")]);
    let r = hub_sys::http::request(
        "POST",
        "https://id.twitch.tv/oauth2/token",
        &[USER_AGENT, ("Content-Type", "application/x-www-form-urlencoded")],
        body.as_bytes(),
        HTTP_TIMEOUT_MS,
    )
    .map_err(|_| NETWORK)?;
    if !r.ok() {
        return Err(status_message(r.status));
    }
    let (t, expires) = tw::parse_token(&String::from_utf8_lossy(&r.body)).ok_or("Réponse de connexion Twitch illisible.")?;
    Ok((t, Instant::now() + Duration::from_secs((expires - 60).max(0) as u64)))
}

/// `LoadAsync` du C#, sur un fil de travail.
fn load(client: String, secret: String, logins: Vec<String>, mut tok: Option<(String, Instant)>, missing: Vec<String>) -> Loaded {
    let mut live = None;
    for _ in 0..2 {
        if tok.as_ref().is_none_or(|(_, until)| Instant::now() >= *until) {
            tok = match token(&client, &secret) {
                Ok(pair) => Some(pair),
                Err(message) => return Loaded { token: None, outcome: Err(message), avatars: vec![] },
            };
        }
        let t = tok.as_ref().map(|t| t.0.clone()).unwrap_or_default();
        match streams(&client, &t, &logins) {
            Ok(Some(l)) => {
                live = Some(l);
                break;
            }
            Ok(None) => tok = None, // jeton expiré : on en redemande un, une fois
            Err(message) => return Loaded { token: tok, outcome: Err(message), avatars: Vec::new() },
        }
    }
    // photos : lues une fois par chaîne, puis gardées
    let avatars = match (&tok, missing.is_empty()) {
        (Some((t, _)), false) => users(&client, t, &missing),
        _ => Vec::new(),
    };
    let Some(mut live) = live else {
        return Loaded { token: None, outcome: Err(status_message(401)), avatars };
    };
    live.sort_by_key(|s| std::cmp::Reverse(s.viewers)); // tri stable, comme OrderByDescending
    Loaded { token: tok, outcome: Ok((live, logins)), avatars }
}

pub struct Twitch {
    post: Post,
    feeds: HashMap<String, Feed>,
    images: Images,
}

impl Twitch {
    pub fn new(post: Post) -> Self {
        let p = post.clone();
        Twitch { post, feeds: HashMap::new(), images: Images::new(Arc::new(move |u, i| p(Msg::Image(u, i))), IMAGE_CACHE) }
    }

    pub fn sync(&mut self, widgets: &[WidgetInstance]) {
        self.feeds.retain(|id, _| widgets.iter().any(|w| w.id == *id && is_twitch(&w.kind)));
        for w in widgets.iter().filter(|w| is_twitch(&w.kind)) {
            self.ensure_feed(w);
        }
    }

    fn ensure_feed(&mut self, w: &WidgetInstance) {
        self.feeds.entry(w.id.clone()).or_insert_with(|| Feed {
            state: if ready(&w.options) { State::Message("Chargement…") } else { State::Empty },
            live: Vec::new(),
            logins: Vec::new(),
            featured: None,
            token: None,
            avatars: HashMap::new(),
            loading: false,
            generation: 0,
            scroll: 0.0,
            zoom: Anim::new(1.0),
            hover_thumb: false,
            fade: Anim::new(1.0),
            layout: "",
            drawn: RefCell::new(Drawn::default()),
        });
    }

    /// Hub ouvert, puis toutes les 2 min : qui est en direct.
    pub fn refresh(&mut self, widgets: &[WidgetInstance]) {
        self.sync(widgets);
        for w in widgets.iter().filter(|w| is_twitch(&w.kind)) {
            self.load(w);
        }
    }

    pub fn pause(&mut self) {
        for f in self.feeds.values_mut() {
            (f.hover_thumb, f.zoom) = (false, Anim::new(1.0));
        }
    }

    /// Options enregistrées : les codes ont pu changer.
    pub fn apply_options(&mut self, w: &WidgetInstance) {
        self.ensure_feed(w);
        if let Some(f) = self.feeds.get_mut(&w.id) {
            f.token = None;
            f.avatars.clear();
            f.loading = false;
        }
        self.load(w);
    }

    fn load(&mut self, w: &WidgetInstance) {
        let Some(f) = self.feeds.get_mut(&w.id) else { return };
        if f.loading {
            return;
        }
        if !ready(&w.options) {
            f.state = State::Empty;
            return;
        }
        let logins = tw::logins(w.options.get("channels").map_or("", String::as_str));
        let missing: Vec<String> = logins.iter().filter(|l| !f.avatars.keys().any(|k| same(k, l))).cloned().collect();
        let (client, secret) = (client_id(&w.options), hub_core::secret::unprotect(w.options.get("secret").map(String::as_str)));
        f.loading = true;
        f.generation += 1;
        let (card, generation, post, tok) = (w.id.clone(), f.generation, self.post.clone(), f.token.clone());
        std::thread::spawn(move || {
            let loaded = std::panic::catch_unwind(|| load(client, secret, logins, tok, missing)).unwrap_or(Loaded {
                token: None,
                outcome: Err("Twitch indisponible"),
                avatars: Vec::new(),
            });
            post(Msg::Loaded(card, generation, Box::new(loaded)));
        });
    }

    /// Vrai s'il faut redessiner.
    pub fn on_message(&mut self, m: Msg, now: f64, animate: bool) -> bool {
        match m {
            Msg::Image(url, image) => {
                self.images.arrived(url, image);
                true
            }
            Msg::Loaded(card, generation, loaded) => {
                let Some(f) = self.feeds.get_mut(&card).filter(|f| f.generation == generation) else { return false };
                f.loading = false;
                f.token = loaded.token;
                for (login, url) in loaded.avatars {
                    f.avatars.insert(login, url);
                }
                match loaded.outcome {
                    Err(m) => f.state = State::Message(m),
                    Ok((live, logins)) => {
                        if f.featured.as_ref().is_none_or(|x| !live.iter().any(|s| same(&s.login, x))) {
                            f.featured = live.first().map(|s| s.login.clone());
                        }
                        (f.live, f.logins, f.state) = (live, logins, State::Loaded);
                        f.render(now, animate);
                    }
                }
                true
            }
        }
    }

    fn thumb_url(s: &Stream) -> String {
        // la miniature d'un live change : nouvelle adresse à chaque minute
        let t = crate::widgets::now();
        format!("{}?t={:02}{:02}", s.thumbnail.replace("320x180", "640x360"), t.hour, t.minute)
    }

    pub fn prepare(&mut self, cards: &[CardView], gpu: Option<&Gpu>) -> Result<()> {
        let mut wanted = Vec::new();
        for c in cards.iter().filter(|c| is_twitch(&c.kind)) {
            let Some(f) = self.feeds.get(&c.id) else { continue };
            if !matches!(f.state, State::Loaded) {
                continue;
            }
            if let Some(s) = f.featured_stream() {
                wanted.push((Self::thumb_url(s), 640));
            }
            for l in &f.logins {
                if let Some(u) = f.avatar(l) {
                    wanted.push((u.to_owned(), 88));
                }
            }
        }
        self.images.request(wanted);
        if let Some(gpu) = gpu {
            self.images.upload(gpu)?;
        }
        Ok(())
    }

    pub fn release(&mut self) {
        self.images.release();
    }

    pub fn animating(&mut self, now: f64) -> bool {
        self.feeds.values_mut().fold(false, |any, f| f.zoom.active(now) | f.fade.active(now) | any)
    }

    pub fn draw(&self, gpu: &Gpu, c: &CardView, content: Rect, now: f64) -> Result<()> {
        let Some(f) = self.feeds.get(&c.id) else { return Ok(()) };
        let viewers: Vec<String> = f.live.iter().map(|s| tw::viewers(s.viewers)).collect();
        let live: Vec<Live> = f
            .live
            .iter()
            .zip(&viewers)
            .map(|(s, v)| Live {
                login: &s.login,
                name: &s.name,
                game: &s.game,
                title: &s.title,
                viewers: v,
                avatar: f.avatar(&s.login).and_then(|u| self.images.get(u)),
            })
            .collect();
        let offline_logins = f.offline();
        let offline: Vec<Offline> =
            offline_logins.iter().map(|l| Offline { login: l, avatar: f.avatar(l).and_then(|u| self.images.get(u)) }).collect();
        let featured = f.featured_index();
        let thumb = f.featured_stream().and_then(|s| self.images.get(&Self::thumb_url(s)));
        let view = View {
            styles: &c.text_styles,
            body: match f.state {
                State::Empty => Body::Empty,
                State::Message(m) => Body::Message(m),
                State::Loaded => Body::Lives {
                    layout: tw::resolve_layout(Some(c.shape)),
                    live: &live,
                    featured,
                    thumb,
                    offline: &offline,
                    zoom: f.zoom.value(now),
                },
            },
            scroll: f.scroll,
            opacity: f.fade.value(now),
        };
        *f.drawn.borrow_mut() = hub_render::twitch::draw(gpu, content, &view)?;
        Ok(())
    }

    pub fn hit(&self, card: &str, p: Point) -> Option<Hit> {
        let f = self.feeds.get(card)?;
        let d = f.drawn.borrow();
        d.hits.iter().rev().find(|(r, _)| r.contains(p)).map(|(_, h)| *h)
    }

    /// Infobulle de l'élément survolé.
    pub fn tip(&self, card: &str, h: Hit) -> Option<String> {
        let f = self.feeds.get(card)?;
        Some(match h {
            Hit::Thumb => f.featured_stream()?.title.clone(),
            Hit::Arrow(d) => if d < 0 { "Live précédent" } else { "Live suivant" }.to_owned(),
            Hit::LiveAvatar(k) => {
                let s = f.live.get(k)?;
                format!("{} · {}\n{}", s.name, s.game, s.title)
            }
            Hit::OfflineAvatar(_) => "Hors ligne · ouvrir la chaîne".to_owned(),
            Hit::Row(k) => f.live.get(k)?.title.clone(),
        })
    }

    /// Adresse de la chaîne ouverte par un clic (miniature, ligne, chaîne hors ligne).
    pub fn link(&self, card: &str, h: Hit) -> Option<String> {
        let f = self.feeds.get(card)?;
        let login = match h {
            Hit::Thumb => f.featured_stream()?.login.clone(),
            Hit::Row(k) => f.live.get(k)?.login.clone(),
            Hit::OfflineAvatar(k) => f.offline().get(k)?.clone(),
            _ => return None,
        };
        Some(format!("https://www.twitch.tv/{login}"))
    }

    /// Flèche ou autre live : change le live en grand (dès l'appui).
    pub fn press(&mut self, card: &str, h: Hit, now: f64, animate: bool) -> bool {
        let Some(f) = self.feeds.get_mut(card) else { return false };
        match h {
            Hit::Arrow(d) => f.step(d as i64),
            Hit::LiveAvatar(k) => match f.live.get(k) {
                Some(s) => f.featured = Some(s.login.clone()),
                None => return false,
            },
            _ => return false,
        }
        f.render(now, animate);
        true
    }

    pub fn hover(&mut self, card: &str, h: Option<Hit>, now: f64, animate: bool) {
        let Some(f) = self.feeds.get_mut(card) else { return };
        let on = h == Some(Hit::Thumb);
        if on != f.hover_thumb {
            f.hover_thumb = on;
            if animate {
                f.zoom.to(if on { 1.04 } else { 1.0 }, ZOOM_MS, Easing::Quadratic, now, true);
            }
        }
    }

    /// Molette : sur le carrousel, live suivant ou précédent ; ailleurs, défilement (48 px par cran).
    pub fn wheel(&mut self, card: &str, p: Point, delta: i32, now: f64, animate: bool) -> bool {
        let Some(f) = self.feeds.get_mut(card) else { return false };
        let (carousel, max, viewport) = {
            let d = f.drawn.borrow();
            (d.carousel, d.max_scroll, d.viewport)
        };
        if carousel.is_some_and(|r| r.contains(p)) {
            f.step(if delta > 0 { -1 } else { 1 });
            f.render(now, animate);
            return true;
        }
        if !viewport.contains(p) || max <= 0.0 {
            return false;
        }
        let to = (f.scroll - delta as f64 / 120.0 * 48.0).clamp(0.0, max);
        let moved = to != f.scroll;
        f.scroll = to;
        moved
    }

    /// Présentation qui change avec la taille de la carte (le bandeau suit aussi sa hauteur).
    pub fn reshape(&mut self, c: &CardView, now: f64, animate: bool) {
        if let Some(f) = self.feeds.get_mut(&c.id) {
            let layout = tw::resolve_layout(Some(c.shape));
            if !f.layout.is_empty() && f.layout != layout && matches!(f.state, State::Loaded) {
                f.render(now, animate);
            }
            f.layout = layout;
        }
    }
}

impl Feed {
    fn avatar(&self, login: &str) -> Option<&str> {
        self.avatars.iter().find(|(k, _)| same(k, login)).map(|(_, v)| v.as_str())
    }

    fn featured_index(&self) -> usize {
        self.featured.as_ref().and_then(|x| self.live.iter().position(|s| same(&s.login, x))).unwrap_or(0)
    }

    fn featured_stream(&self) -> Option<&Stream> {
        self.live.get(self.featured_index())
    }

    fn offline(&self) -> Vec<String> {
        self.logins.iter().filter(|l| !self.live.iter().any(|s| same(&s.login, l))).cloned().collect()
    }

    fn step(&mut self, delta: i64) {
        if self.live.is_empty() {
            return;
        }
        let i = tw::cycle(self.featured_index() as i64, delta, self.live.len() as i64) as usize;
        self.featured = Some(self.live[i].login.clone());
    }

    /// Nouveau contenu : retour en haut, fondu 0,55 → 1 en 200 ms (`WidgetUi.Recompose`).
    fn render(&mut self, now: f64, animate: bool) {
        self.scroll = 0.0;
        (self.hover_thumb, self.zoom, self.layout) = (false, Anim::new(1.0), "");
        self.fade = Anim::new(1.0);
        if animate {
            self.fade.from(0.55, RECOMPOSE_MS, Easing::Quadratic, now, true);
        }
    }
}

#[test]
fn twitch_distinguishes_errors() {
    let messages =
        std::collections::HashSet::from([NETWORK, status_message(401), status_message(429), status_message(503), status_message(403)]);
    assert_eq!(messages.len(), 5);
}
