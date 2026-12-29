//! Widget Applications branché dans le hub (`AppsWidget.cs`) : carrousel des applis choisies, icônes lues une fois
//! (vrai logo pour les applis du Store), molette pour tourner, clic sur une appli de côté pour la centrer, clic au
//! centre pour la lancer. Rien ne tourne hub fermé.

use crate::spotify::Picture;
use crate::view::{Anim, CardView};
use hub_core::apps::{self as logic, AppEntry};
use hub_core::motion::Easing;
use hub_core::primitives::{Point, Rect};
use hub_core::WidgetInstance;
use hub_render::image::Image;
use hub_render::Gpu;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use windows::core::Result;

const SLIDE_MS: f64 = 260.0;

pub enum Msg {
    /// icônes du shell (carte, génération, une par appli)
    Icons(String, u32, Vec<Option<Image>>),
    /// vrai logo d'une appli du Store, arrivé ensuite (carte, génération, rang)
    Sharp(String, u32, usize, Image),
}

pub type Post = Arc<dyn Fn(Msg) + Send + Sync>;

struct Deck {
    smoked: bool,
    json: String,
    apps: Vec<AppEntry>,
    icons: Vec<Picture>,
    generation: u32,
    current: usize,
    offsets: Vec<i64>,
    x: Vec<Anim>,
    scale: Vec<Anim>,
    fade: Vec<Anim>,
    wheel: i32,
    hits: RefCell<Vec<(Rect, usize)>>,
}

pub fn is_apps(kind: &str) -> bool {
    kind == "apps"
}

/// Icônes d'une liste : celles du shell (96), puis le logo net des applis du Store (128).
fn load_icons(card: String, generation: u32, apps: Vec<AppEntry>, post: Post, smoked: bool) {
    std::thread::spawn(move || {
        let fit = |img: Image| if smoked { img.fitted_icon() } else { img };
        let pixels = |p: hub_sys::shell_apps::Pixels| Image { width: p.width, height: p.height, pixels: p.data };
        let icons = apps.iter().map(|a| hub_sys::shell_apps::icon(&a.id, 96).map(pixels).map(fit)).collect();
        post(Msg::Icons(card.clone(), generation, icons));
        for (i, a) in apps.iter().enumerate().filter(|(_, a)| a.id.contains('!')) {
            // le shell ne donne que 44 px aux applis du Store (floues en grand)
            if let Some(img) = hub_sys::shell_apps::packaged_logo(&a.id, 128).and_then(|d| hub_render::image::decode(&d, 128).ok()) {
                post(Msg::Sharp(card.clone(), generation, i, fit(img)));
            }
        }
    });
}

pub struct Apps {
    post: Post,
    decks: HashMap<String, Deck>,
}

impl Apps {
    pub fn new(post: Post) -> Self {
        Apps { post, decks: HashMap::new() }
    }

    /// Une liste par carte ; relue si les options ont changé (`ApplyOptions` → `Build`).
    pub fn sync(&mut self, widgets: &[WidgetInstance]) {
        self.decks.retain(|id, _| widgets.iter().any(|w| w.id == *id && is_apps(&w.kind)));
        for w in widgets.iter().filter(|w| is_apps(&w.kind)) {
            let json = w.options.get("apps").cloned().unwrap_or_default();
            let smoked = w.style.liquid_glass.unwrap_or(true);
            if self.decks.get(&w.id).is_some_and(|d| d.json == json && d.smoked == smoked) {
                continue;
            }
            let apps = logic::parse(Some(&json));
            let n = apps.len();
            let (current, generation) = self.decks.get(&w.id).map_or((0, 1), |d| (d.current, d.generation + 1));
            let mut deck = Deck {
                smoked,
                json,
                icons: (0..n).map(|_| Picture::default()).collect(),
                generation,
                current: current.min(n.saturating_sub(1)),
                offsets: vec![1000; n], // première pose : pas d'animation
                x: vec![Anim::new(0.0); n],
                scale: vec![Anim::new(1.0); n],
                fade: vec![Anim::new(1.0); n],
                wheel: 0,
                hits: RefCell::new(Vec::new()),
                apps: apps.clone(),
            };
            deck.layout(0.0, false);
            self.decks.insert(w.id.clone(), deck);
            if n > 0 {
                load_icons(w.id.clone(), generation, apps, self.post.clone(), smoked);
            }
        }
    }

    pub fn on_message(&mut self, m: Msg) -> bool {
        match m {
            Msg::Icons(card, g, icons) => match self.decks.get_mut(&card).filter(|d| d.generation == g) {
                Some(d) => {
                    d.icons = icons.into_iter().map(Picture::new).collect();
                    true
                }
                None => false,
            },
            Msg::Sharp(card, g, i, img) => match self.decks.get_mut(&card).filter(|d| d.generation == g && i < d.icons.len()) {
                Some(d) => {
                    d.icons[i] = Picture::new(Some(img));
                    true
                }
                None => false,
            },
        }
    }

    pub fn upload(&mut self, gpu: &Gpu) -> Result<()> {
        self.decks.values_mut().flat_map(|d| d.icons.iter_mut()).try_for_each(|p| p.upload(gpu))
    }

    pub fn release(&mut self) {
        for p in self.decks.values_mut().flat_map(|d| d.icons.iter_mut()) {
            p.bitmap = None;
        }
    }

    pub fn animating(&mut self, now: f64) -> bool {
        let mut any = false;
        for d in self.decks.values_mut() {
            for a in d.x.iter_mut().chain(d.scale.iter_mut()).chain(d.fade.iter_mut()) {
                any |= a.active(now);
            }
        }
        any
    }

    pub fn draw(&self, gpu: &Gpu, c: &CardView, content: Rect, now: f64) -> Result<()> {
        let Some(d) = self.decks.get(&c.id) else { return Ok(()) };
        let k = if content.width > 0.0 { (content.width / 290.0).clamp(0.6, 1.25) } else { 1.0 };
        let letters: Vec<String> = d.apps.iter().map(|a| a.name.chars().next().map_or("?".into(), |c| c.to_string())).collect();
        let tiles: Vec<hub_render::apps::Tile> = (0..d.apps.len())
            .map(|i| hub_render::apps::Tile {
                icon: d.icons.get(i).and_then(|p| p.bitmap.as_ref()),
                letter: &letters[i],
                x: d.x[i].value(now) * k,
                scale: d.scale[i].value(now),
                opacity: d.fade[i].value(now),
                rank: d.offsets[i].unsigned_abs() as usize,
            })
            .collect();
        let name = d.apps.get(d.current).map_or("", |a| a.name.as_str());
        let view = hub_render::apps::View { styles: &c.text_styles, tiles: &tiles, name, current: d.current };
        *d.hits.borrow_mut() = hub_render::apps::draw(gpu, content, &view)?;
        Ok(())
    }

    pub fn selected_app(&self, card: &str) -> Option<&str> {
        let deck = self.decks.get(card)?;
        Some(deck.apps.get(deck.current)?.id.as_str())
    }
    pub fn hit(&self, card: &str, p: Point) -> Option<usize> {
        self.decks.get(card)?.hits.borrow().iter().find(|(r, _)| r.contains(p)).map(|(_, i)| *i)
    }

    pub fn name(&self, card: &str, i: usize) -> Option<String> {
        Some(self.decks.get(card)?.apps.get(i)?.name.clone())
    }

    /// Clic sur une appli : celle de côté passe au centre (vrai), celle du centre est à lancer (son identifiant).
    pub fn click(&mut self, card: &str, i: usize, now: f64, animate: bool) -> Option<String> {
        let d = self.decks.get_mut(card)?;
        if i != d.current {
            d.current = i;
            d.layout(now, animate);
            return None;
        }
        Some(d.apps.get(i)?.id.clone())
    }

    /// Molette n'importe où sur la carte : petits pas cumulés jusqu'à un cran (pavé tactile) ; vers soi = appli de droite.
    pub fn wheel(&mut self, card: &str, delta: i32, now: f64, animate: bool) -> bool {
        let Some(d) = self.decks.get_mut(card) else { return false };
        if d.apps.len() < 2 {
            return false;
        }
        d.wheel += delta;
        let steps = d.wheel / 120;
        if steps == 0 {
            return true;
        }
        d.wheel -= steps * 120;
        d.current = logic::wrap(d.current as i64 - steps as i64, d.apps.len() as i64) as usize;
        d.layout(now, animate);
        true
    }
}

impl Deck {
    /// Place de chaque appli ; une appli qui passe d'un bout à l'autre (liste qui boucle) apparaît sur place.
    fn layout(&mut self, now: f64, animate: bool) {
        let n = self.apps.len() as i64;
        for i in 0..self.apps.len() {
            let d = logic::offset(i as i64, self.current as i64, n);
            let (x, scale, fade) = logic::place(d, 290.0); // en unités de 290 : la largeur réelle s'applique au dessin
            let moved = animate && (self.offsets[i] - d).abs() <= 1;
            self.offsets[i] = d;
            self.x[i].to(x, SLIDE_MS, Easing::Cubic, now, moved);
            self.scale[i].to(scale, SLIDE_MS, Easing::Cubic, now, moved);
            self.fade[i].to(fade, SLIDE_MS, Easing::Cubic, now, animate);
        }
    }
}

/// Fenêtre « Choisir les applications » : toutes les applis installées, recherche, cases ; ordre = ordre de sélection.
pub struct Chooser {
    pub card: String,
    pub all: Vec<AppEntry>,
    pub chosen: Vec<AppEntry>,
    pub query: String,
    /// icônes des lignes déjà affichées (32 px)
    pub icons: RefCell<HashMap<String, Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap1>>>,
}

impl Chooser {
    pub fn new(card: String, chosen: Vec<AppEntry>) -> Self {
        let all = hub_sys::shell_apps::installed().into_iter().map(|a| AppEntry { name: a.name, id: a.id }).collect();
        Chooser { card, all, chosen, query: String::new(), icons: RefCell::new(HashMap::new()) }
    }

    pub fn rows(&self) -> Vec<&AppEntry> {
        let q = self.query.trim().to_lowercase();
        self.all.iter().filter(|a| a.name.to_lowercase().contains(&q)).collect()
    }

    pub fn form(&self) -> hub_render::forms::Form {
        let rows = self.rows();
        let names = rows.iter().map(|a| a.name.clone()).collect();
        let checked = rows.iter().map(|a| self.chosen.iter().any(|c| c.id == a.id)).collect();
        hub_render::forms::app_chooser(&self.query, names, checked)
    }

    pub fn toggle(&mut self, k: usize) {
        let Some(a) = self.rows().get(k).map(|a| (*a).clone()) else { return };
        let was = self.chosen.iter().any(|c| c.id == a.id);
        self.chosen.retain(|c| c.id != a.id);
        if !was {
            self.chosen.push(a);
        }
    }

    /// Icône d'une ligne, lue seulement quand la ligne s'affiche.
    pub fn draw_icon(&self, gpu: &Gpu, k: usize, r: Rect) -> Result<()> {
        let Some(id) = self.rows().get(k).map(|a| a.id.clone()) else { return Ok(()) };
        let mut icons = self.icons.borrow_mut();
        if !icons.contains_key(&id) {
            let img = hub_sys::shell_apps::icon(&id, 32).map(|p| Image { width: p.width, height: p.height, pixels: p.data });
            let bmp = match img {
                Some(i) => Some(gpu.bitmap(&i)?),
                None => None,
            };
            icons.insert(id.clone(), bmp);
        }
        if let Some(Some(b)) = icons.get(&id) {
            // SAFETY: dessin pendant BeginDraw de la fenêtre.
            unsafe {
                gpu.dc.DrawBitmap(
                    b,
                    Some(&hub_render::glass::rf(r)),
                    1.0,
                    windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                    None,
                    None,
                )
            };
        }
        Ok(())
    }
}
