//! Interface commune des widgets vivants (contenu dessiné à chaque image, au-dessus de la carte gardée en cache) :
//! un module par widget, branché une seule fois dans le hub. Les fils de travail renvoient leurs résultats par `Post`.

use crate::view::CardView;
use hub_core::primitives::{Point, Rect};
use hub_core::WidgetInstance;
use hub_render::Gpu;
use std::any::Any;
use std::collections::BTreeMap;
use std::sync::Arc;
use windows::core::Result;

/// Résultat d'un fil de travail pour une carte.
pub type Payload = Box<dyn Any + Send>;
pub type Post = Arc<dyn Fn(String, Payload) + Send + Sync>;

/// Ce que le hub doit faire après une action sur un widget.
#[derive(Default)]
pub struct Effect {
    pub redraw: bool,
    /// options à écrire dans la disposition (puis enregistrer)
    pub save: Option<BTreeMap<String, String>>,
    /// adresse à ouvrir dans le navigateur choisi, puis fermer le hub
    pub open_url: Option<String>,
    /// le widget a lancé quelque chose : le hub se ferme
    pub close_hub: bool,
    /// infobulle à montrer tout de suite (erreur)
    pub tip_now: Option<String>,
    /// action à lancer une fois le hub fermé (verrouiller, veille, capture d'écran)
    pub then: Option<Box<dyn FnOnce()>>,
}

impl Effect {
    pub fn redraw() -> Self {
        Effect { redraw: true, ..Default::default() }
    }
    pub fn none() -> Self {
        Effect::default()
    }
}

/// Contexte commun : temps du hub (ms), animations permises, carte (options, styles, forme).
#[allow(dead_code)] // `card` : pour les widgets qui lisent leurs options au clic
pub struct Ctx<'a> {
    pub now: f64,
    pub animate: bool,
    pub card: &'a CardView,
    /// double-clic (sélection d'un mot)
    pub double: bool,
}

#[allow(unused_variables)]
pub trait Live {
    /// Options de la carte (à la création et après « Enregistrer »).
    fn apply(&mut self, w: &WidgetInstance, post: &Post) {}
    /// Hub ouvert.
    fn resume(&mut self, w: &WidgetInstance, post: &Post) {}
    /// Animations permises (effets avancés et animations du hub), donné à chaque image.
    fn motion(&mut self, allowed: bool) {}
    /// La version de la carte passée ici a été écrite sur disque.
    fn saved(&mut self, _: &WidgetInstance) {}
    /// Hub fermé : options à garder éventuellement.
    fn pause(&mut self) -> Option<BTreeMap<String, String>> {
        None
    }
    /// Une fois par seconde, hub ouvert.
    fn tick(&mut self, w: &WidgetInstance, post: &Post, now: f64) -> Effect {
        Effect::none()
    }
    /// Veut la minuterie d'une seconde.
    fn ticks(&self) -> bool {
        false
    }
    fn animating(&mut self, now: f64) -> bool {
        false
    }
    fn message(&mut self, m: Payload, now: f64, animate: bool) -> Effect {
        Effect::none()
    }
    fn draw(&self, gpu: &Gpu, c: &CardView, content: Rect, now: f64) -> Result<()>;
    fn upload(&mut self, gpu: &Gpu) -> Result<()> {
        Ok(())
    }
    fn release(&mut self) {}
    /// Élément cliquable sous un point du contenu.
    fn hit(&self, p: Point) -> Option<u32> {
        None
    }
    fn tip(&self, h: u32) -> Option<String> {
        None
    }
    fn hover(&mut self, h: Option<u32>, p: Point, x: &Ctx) -> bool {
        false
    }
    /// Appui (bouton tenu jusqu'au relâchement).
    fn press(&mut self, h: u32, p: Point, x: &Ctx) -> Effect {
        Effect::none()
    }
    /// Glisser pendant l'appui.
    fn drag(&mut self, h: u32, p: Point, x: &Ctx) -> Effect {
        Effect::none()
    }
    /// Relâché ; `inside` : toujours sur l'élément appuyé.
    fn release_press(&mut self, h: u32, inside: bool, p: Point, x: &Ctx) -> Effect {
        Effect::none()
    }
    fn wheel(&mut self, p: Point, delta: i32, x: &Ctx) -> Effect {
        Effect::none()
    }
    /// Le widget a le clavier (champ de texte des notes).
    fn has_focus(&self) -> bool {
        false
    }
    fn blur(&mut self) -> Effect {
        Effect::none()
    }
    fn key(&mut self, vk: u16, ctrl: bool, shift: bool, x: &Ctx) -> Option<Effect> {
        None
    }
    fn char(&mut self, c: char, x: &Ctx) -> Effect {
        Effect::none()
    }
    /// Heure (ms depuis 1970) où le widget doit agir, même hub fermé (fin du minuteur).
    fn due(&self) -> Option<i64> {
        None
    }
    fn finish(&mut self, w: &WidgetInstance, hub_open: bool) -> Effect {
        Effect::none()
    }
    /// Barre de saisie qui clignote ; vrai s'il faut redessiner.
    fn blink(&mut self) -> bool {
        false
    }
    /// Curseur de la souris sur un élément : main (défaut) ou barre de texte.
    fn text_cursor(&self, h: u32) -> bool {
        false
    }
}

/// Widget vivant d'un type, s'il est porté par ce module.
pub fn create(kind: &str) -> Option<Box<dyn Live>> {
    Some(match kind {
        "photos" | "reminders" | "world" | "battery" | "files" => Box::new(crate::extras::Extra::default()),
        "tapo" => Box::new(crate::tapo::Strip::default()),
        "discord" => Box::new(crate::discord::Discord::default()),
        "calendar" => Box::new(crate::calendar::Calendar::default()),
        "notes" => Box::new(crate::notes::Notes::default()),
        "sites" => Box::new(crate::sites::Sites::default()),
        "timer" => Box::new(crate::timer::Timer::default()),
        "weather" => Box::new(crate::weather::Weather::default()),
        "clockweather" => Box::new(crate::weather::ClockWeather::default()),
        "launcher" => Box::new(crate::collection::Collection::default()),
        "notifications" => Box::new(crate::collection::Collection::notifications()),
        "music" => Box::new(crate::music::Player::default()),
        "pc" => Box::new(crate::pc::Pc::default()),
        "system" => Box::new(crate::system::System::default()),
        _ => return None,
    })
}

pub fn is_live(kind: &str) -> bool {
    matches!(
        kind,
        "photos"
            | "world"
            | "reminders"
            | "battery"
            | "files"
            | "tapo"
            | "discord"
            | "calendar"
            | "notes"
            | "sites"
            | "timer"
            | "weather"
            | "clockweather"
            | "pc"
            | "system"
            | "launcher"
            | "notifications"
            | "music"
    )
}
