//! Boutons en verre des widgets (`GlassMotion.Button`) : survol, appui qui tasse (0,94 en 85 ms), relâché élastique.

use crate::view::Anim;
use hub_core::motion::{timing, Easing};

#[derive(Default)]
pub struct Buttons {
    pub hover: Option<u32>,
    press: Vec<(u32, Anim)>,
}

impl Buttons {
    /// Échelle d'un bouton (1 au repos).
    pub fn scale(&self, id: u32, now: f64) -> f64 {
        self.press.iter().find(|(b, _)| *b == id).map_or(1.0, |(_, a)| a.value(now))
    }

    pub fn press(&mut self, id: u32, down: bool, now: f64, animate: bool) {
        let i = match self.press.iter().position(|(b, _)| *b == id) {
            Some(i) => i,
            None => {
                self.press.push((id, Anim::new(1.0)));
                self.press.len() - 1
            }
        };
        let a = &mut self.press[i].1;
        if down {
            a.to(timing::BUTTON_PRESSED, timing::PRESS_MS, Easing::Quadratic, now, animate);
        } else {
            a.to(1.0, timing::RELEASE_MS, timing::RELEASE, now, animate);
        }
    }

    pub fn animating(&mut self, now: f64) -> bool {
        self.press.iter_mut().fold(false, |any, (_, a)| a.active(now) | any)
    }
}
