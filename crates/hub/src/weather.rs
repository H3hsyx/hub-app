//! Widgets Météo et Horloge et météo branchés dans le hub : lieu cherché une fois (gardé dans les options), météo
//! relue à l'ouverture si elle a plus de 30 min et toutes les 30 min hub ouvert ; la dernière valeur connue reste en
//! cas d'erreur. Le fond animé de l'Horloge et météo ne tourne que hub ouvert, animations permises.

use crate::live::{Effect, Live, Payload, Post};
use crate::spotify::{HTTP_TIMEOUT_MS, USER_AGENT};
use crate::view::{Anim, CardView};
use hub_core::motion::Easing;
use hub_core::primitives::Rect;
use hub_core::weather::{self as logic, Forecast, Now, Place};
use hub_core::WidgetInstance;
use hub_render::Gpu;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use windows::core::Result;

const MAX_AGE: Duration = Duration::from_secs(30 * 60);

enum Data {
    Now(Now),
    Forecast(Forecast),
}

/// Résultat d'un chargement : génération, ville demandée, lieu trouvé (à garder), données ou message.
struct Loaded {
    generation: u32,
    city: String,
    found: Option<Place>,
    data: std::result::Result<Data, &'static str>,
}

fn get(url: &str) -> Option<String> {
    let r = hub_sys::http::request("GET", url, &[USER_AGENT], &[], HTTP_TIMEOUT_MS).ok().filter(|r| r.ok())?;
    String::from_utf8(r.body).ok()
}

fn local_hour() -> (i64, i64, i64, i64) {
    let t = crate::widgets::now();
    (t.year as i64, t.month as i64, t.day as i64, t.hour as i64)
}

/// Chargement sur un fil de travail (`LoadAsync`).
fn load(card: String, generation: u32, city: String, cached: Option<Place>, forecast: bool, post: Post) {
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(|| {
            let (place, found) = match cached {
                Some(p) => (p, None),
                None => match get(&logic::place_url(&city)) {
                    None => return (None, Err("Météo indisponible")), // réseau coupé, délai dépassé…
                    Some(json) => match logic::parse_place(&json) {
                        None => return (None, Err("Ville introuvable")),
                        Some(p) => (p.clone(), Some(p)),
                    },
                },
            };
            let data = if forecast {
                get(&logic::forecast_url(&place)).and_then(|j| logic::parse_forecast(&j, local_hour(), 6)).map(Data::Forecast)
            } else {
                get(&logic::extended(&place))
                    .and_then(|j| logic::parse_extended(&j, local_hour()))
                    .map(Data::Forecast)
                    .or_else(|| get(&logic::now_url(&place)).and_then(|j| logic::parse_now(&j)).map(Data::Now))
            };
            (found, data.ok_or("Météo indisponible"))
        })
        .unwrap_or((None, Err("Météo indisponible")));
        post(card, Box::new(Loaded { generation, city, found: r.0, data: r.1 }));
    });
}

/// Chargement commun aux deux widgets.
#[derive(Default)]
struct Feed {
    card: String,
    city: String,
    options: BTreeMap<String, String>,
    loaded_at: Option<Instant>,
    loading: bool,
    reload: bool,
    generation: u32,
    message: Option<&'static str>,
    created: bool,
}

impl Feed {
    fn apply(&mut self, w: &WidgetInstance) -> bool {
        self.card = w.id.clone();
        self.city = w.options.get("city").map_or(String::new(), |c| c.trim().to_owned());
        self.options = w.options.clone();
        let fresh = self.created;
        self.created = true;
        fresh
    }

    fn start(&mut self, forecast: bool, post: &Post) {
        if self.loading {
            self.reload = true; // la ville vient de changer : on relancera à la fin
            return;
        }
        if self.city.is_empty() {
            self.message = None;
            return;
        }
        self.loading = true;
        self.generation += 1;
        load(self.card.clone(), self.generation, self.city.clone(), logic::cached_place(&self.options, &self.city), forecast, post.clone());
    }

    fn stale(&self) -> bool {
        self.loaded_at.is_none_or(|t| t.elapsed() > MAX_AGE)
    }

    /// Résultat arrivé : données (ou message), lieu à garder ; `Some(data)` si elles sont à afficher.
    fn arrived(&mut self, m: Payload, forecast: bool, post: &Post) -> (Option<Data>, Effect) {
        let Ok(l) = m.downcast::<Loaded>() else { return (None, Effect::none()) };
        let l = *l;
        if l.generation != self.generation {
            return (None, Effect::none());
        }
        self.loading = false;
        let mut e = Effect::redraw();
        let current = l.city == self.city; // ville changée pendant l'attente : résultat périmé, rien n'est écrit
        if let (Some(p), true) = (&l.found, current) {
            let o: BTreeMap<String, String> = [
                ("lat".to_owned(), p.latitude.to_string()),
                ("lon".to_owned(), p.longitude.to_string()),
                ("place".to_owned(), p.name.clone()),
            ]
            .into();
            self.options.extend(o.clone());
            e.save = Some(o);
        }
        let data = match (current, l.data) {
            (false, _) => None,
            (true, Ok(d)) => {
                self.loaded_at = Some(Instant::now());
                self.message = None;
                Some(d)
            }
            (true, Err(m)) => {
                self.message = Some(m);
                None
            }
        };
        if std::mem::take(&mut self.reload) {
            self.start(forecast, post);
        }
        (data, e)
    }

    fn place(&self) -> String {
        self.options.get("place").cloned().unwrap_or_else(|| self.city.clone())
    }
}

/// Fondu 0,55 → 1 en 200 ms quand la présentation change avec la taille de la carte (`WidgetUi.Recompose`).
#[derive(Default)]
struct Recompose {
    shape: std::cell::Cell<Option<(hub_core::shape::WidgetSizeClass, bool, bool)>>,
    fade: RefCell<Option<Anim>>,
}

impl Recompose {
    fn opacity(&self, c: &CardView, now: f64, motion: bool) -> f64 {
        let key = (c.shape.size, c.shape.horizontal, c.shape.vertical);
        if self.shape.get().is_some_and(|k| k != key) && motion {
            let mut a = Anim::new(1.0);
            a.from(0.55, 200.0, Easing::Quadratic, now, true);
            *self.fade.borrow_mut() = Some(a);
        }
        self.shape.set(Some(key));
        self.fade.borrow().map_or(1.0, |a| a.value(now))
    }

    fn active(&self, now: f64) -> bool {
        self.fade.borrow_mut().as_mut().is_some_and(|a| a.active(now))
    }
}

// ---------------------------------------------------------------------------------------------

#[derive(Default)]
pub struct Weather {
    recompose: Recompose,
    motion: bool,
    feed: Feed,
    last: Option<Now>,
    forecast: Option<Forecast>,
    post: Option<Post>,
}

impl Live for Weather {
    fn motion(&mut self, allowed: bool) {
        self.motion = allowed;
    }

    fn animating(&mut self, now: f64) -> bool {
        self.recompose.active(now)
    }

    fn apply(&mut self, w: &WidgetInstance, post: &Post) {
        self.post = Some(post.clone());
        if self.feed.apply(w) {
            // options enregistrées : tout est relu
            (self.last, self.feed.loaded_at) = (None, None);
            self.forecast = None;
            self.feed.start(false, post);
        }
    }

    fn resume(&mut self, _: &WidgetInstance, post: &Post) {
        if self.feed.stale() {
            self.feed.start(false, post);
        }
    }

    fn ticks(&self) -> bool {
        true
    }

    fn tick(&mut self, _: &WidgetInstance, post: &Post, _: f64) -> Effect {
        if self.feed.stale() && self.feed.loaded_at.is_some() {
            self.feed.start(false, post);
        }
        Effect::none()
    }

    fn message(&mut self, m: Payload, _: f64, _: bool) -> Effect {
        let post = self.post.clone().unwrap_or_else(|| std::sync::Arc::new(|_, _| {}));
        let (data, e) = self.feed.arrived(m, false, &post);
        match data {
            Some(Data::Now(n)) => {
                self.last = Some(n);
                self.forecast = None;
            }
            Some(Data::Forecast(f)) => {
                self.last = Some(f.now);
                self.forecast = Some(f)
            }
            None => {}
        }
        e
    }

    fn draw(&self, gpu: &Gpu, c: &CardView, content: Rect, now: f64) -> Result<()> {
        let f = &self.feed;
        if hub_render::compact::look(&c.options) == 2 {
            let area = hub_render::widgets::content_rect(c.rect, &c.kind, c.glass);
            let s = c.content_scale;
            let bounds = hub_core::primitives::rect((c.rect.x - area.x) / s, (c.rect.y - area.y) / s, c.rect.width / s, c.rect.height / s);
            let conditions =
                self.last.map(|n| (n.code, self.forecast.as_ref().map_or_else(|| !(6..20).contains(&local_hour().3), |fc| fc.night)));
            hub_render::compact::weather_surface(gpu, bounds, conditions)?;
        }
        let opacity = self.recompose.opacity(c, now, self.motion);
        let (glyph, temp, label) = match self.last {
            Some(n) => {
                let (label, glyph) = logic::describe(n.code);
                let label = if n.code == 0 && self.forecast.as_ref().is_some_and(|fc| fc.night) { "Ciel dégagé" } else { label };
                // en cas d'erreur, on garde la dernière valeur connue
                (glyph.to_owned(), logic::format_temp(n.temperature), f.message.unwrap_or(label).to_owned())
            }
            None => (
                String::new(),
                String::new(),
                f.message.unwrap_or(if f.city.is_empty() { "Choisis une ville dans les réglages" } else { "Chargement…" }).to_owned(),
            ),
        };
        let place = f.place();
        let v = hub_render::weather::WeatherView {
            styles: &c.text_styles,
            shape: c.shape,
            glyph: &glyph,
            temp: &temp,
            label: &label,
            place: &place,
        };
        hub_render::widgets::faded(gpu, opacity, || {
            hub_render::compact::weather(gpu, content, &v, self.forecast.as_ref(), hub_render::compact::look(&c.options))
        })
    }
}

// ---------------------------------------------------------------------------------------------

#[derive(Default)]
pub struct ClockWeather {
    feed: Feed,
    forecast: Option<Forecast>,
    post: Option<Post>,
    open: bool,
    motion: bool,
    /// fond : famille, particules tirées pour une largeur
    particles: RefCell<(String, f64, Vec<hub_render::weather::Particle>)>,
    recompose: Recompose,
}

impl ClockWeather {
    fn ambience(&self) -> &'static str {
        let h = crate::widgets::now().hour;
        match &self.forecast {
            Some(f) if self.open && self.motion => logic::ambience(f.now.code, !(7..19).contains(&h)),
            _ => "",
        }
    }
}

impl Live for ClockWeather {
    fn apply(&mut self, w: &WidgetInstance, post: &Post) {
        self.post = Some(post.clone());
        if self.feed.apply(w) {
            (self.forecast, self.feed.loaded_at) = (None, None);
            self.feed.start(true, post);
        }
    }

    fn motion(&mut self, allowed: bool) {
        self.motion = allowed;
    }

    fn resume(&mut self, _: &WidgetInstance, post: &Post) {
        self.open = true;
        if self.feed.stale() {
            self.feed.start(true, post);
        }
    }

    fn pause(&mut self) -> Option<BTreeMap<String, String>> {
        self.open = false; // plus aucune animation hub fermé
        None
    }

    fn ticks(&self) -> bool {
        true
    }

    /// L'heure change chaque seconde ; la météo se relit après 30 min.
    fn tick(&mut self, _: &WidgetInstance, post: &Post, _: f64) -> Effect {
        if self.feed.stale() && self.feed.loaded_at.is_some() {
            self.feed.start(true, post);
        }
        Effect::redraw()
    }

    fn animating(&mut self, now: f64) -> bool {
        !self.ambience().is_empty() | self.recompose.active(now)
    }

    fn message(&mut self, m: Payload, _: f64, _: bool) -> Effect {
        let post = self.post.clone().unwrap_or_else(|| std::sync::Arc::new(|_, _| {}));
        let (data, e) = self.feed.arrived(m, true, &post);
        if let Some(Data::Forecast(f)) = data {
            self.forecast = Some(f);
        }
        e
    }

    fn draw(&self, gpu: &Gpu, c: &CardView, content: Rect, now: f64) -> Result<()> {
        if hub_render::compact::look(&c.options) == 2 {
            let area = hub_render::widgets::content_rect(c.rect, &c.kind, c.glass);
            let s = c.content_scale;
            let bounds = hub_core::primitives::rect((c.rect.x - area.x) / s, (c.rect.y - area.y) / s, c.rect.width / s, c.rect.height / s);
            hub_render::compact::weather_surface(gpu, bounds, self.forecast.as_ref().map(|fc| (fc.now.code, fc.night)))?;
        }
        let kind = if hub_render::compact::look(&c.options) == 1 { "" } else { self.ambience() };
        {
            let mut p = self.particles.borrow_mut();
            if p.0 != kind || (p.1 - content.width).abs() > 0.5 {
                *p = (kind.to_owned(), content.width, hub_render::weather::particles(kind, content.width));
            }
            hub_render::weather::draw_ambience(gpu, content, kind, &p.2, now / 1000.0)?;
        }
        let t = crate::widgets::now();
        let o = &c.options;
        let (twelve, seconds) = (o.get("format").is_some_and(|v| v == "12h"), o.get("seconds").is_some_and(|v| v == "true"));
        let time = hub_core::clock::time_text(&t, twelve, seconds);
        let date = hub_core::clock::date_text(&t);
        let f = &self.feed;
        let compact = c.shape.size == hub_core::shape::WidgetSizeClass::Compact && (content.width < 320. || content.height < 140.);
        let (glyph, temp, desc, place, cells) = match &self.forecast {
            Some(fc) => {
                let (label, glyph) = logic::describe(fc.now.code);
                let range = match (fc.min, fc.max) {
                    (Some(a), Some(b)) => format!(" · {} / {}", logic::format_temp(a), logic::format_temp(b)),
                    _ => String::new(),
                };
                let rain = fc.rain.filter(|r| *r >= 10).map_or(String::new(), |r| format!(" · pluie {r} %"));
                let cells: Vec<(String, &str, String, Option<String>)> = fc
                    .hours
                    .iter()
                    .map(|h| {
                        let label = if h.time.3 == t.hour as i64 { "Maint.".to_owned() } else { format!("{} h", h.time.3) };
                        // risque réel annoncé par Open-Meteo, seulement s'il compte
                        (
                            label,
                            logic::describe(h.code).1,
                            logic::format_temp(h.temperature),
                            h.rain.filter(|r| *r >= 20).map(|r| format!("{r} %")),
                        )
                    })
                    .collect();
                (
                    glyph.to_owned(),
                    logic::format_temp(fc.now.temperature),
                    format!("{}{range}", f.message.unwrap_or(label)),
                    format!("{}{rain}", f.place()),
                    cells,
                )
            }
            None => (
                String::new(),
                String::new(),
                f.message.unwrap_or(if f.city.is_empty() { "Choisis une ville dans les réglages" } else { "Chargement…" }).to_owned(),
                String::new(),
                Vec::new(),
            ),
        };
        let hours: Vec<hub_render::weather::HourCell> =
            cells.iter().map(|(l, g, tp, r)| hub_render::weather::HourCell { label: l, glyph: g, temp: tp, rain: r.as_deref() }).collect();
        let v = hub_render::weather::ClockWeatherView {
            styles: &c.text_styles,
            compact,
            time: &time,
            date: &date,
            glyph: &glyph,
            temp: &temp,
            desc: &desc,
            place: &place,
            loaded: self.forecast.is_some(),
            hours: &hours,
        };
        let opacity = self.recompose.opacity(c, now, self.motion);
        hub_render::widgets::faded(gpu, opacity, || hub_render::weather::draw_clock_weather(gpu, content, &v))
    }
}
