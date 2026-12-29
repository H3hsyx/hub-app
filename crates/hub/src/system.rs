//! Widget Volume et système branché dans le hub : volume et débits relus chaque seconde hub ouvert ; la sortie par défaut
//! est relue à chaque ouverture (casque branché). Rien ne tourne hub fermé.

use crate::buttons::Buttons;
use crate::live::{Ctx, Effect, Live, Post};
use crate::view::CardView;
use hub_core::primitives::{Point, Rect};
use hub_core::WidgetInstance;
use hub_render::system::{DEVICE, LOCK, MUTE, SHOT, SLEEP, SLIDER, TIPS};
use hub_render::Gpu;
use hub_sys::pc::{Audio, Sensors};
use std::cell::RefCell;
use std::collections::BTreeMap;
use windows::core::Result;

#[derive(Default)]
pub struct System {
    audio: Option<Audio>,
    net: Option<Sensors>,
    volume: Option<f64>,
    muted: bool,
    rates: (String, String),
    buttons: Buttons,
    hits: RefCell<Vec<(Rect, u32)>>,
}

impl System {
    fn refresh(&mut self) {
        if let Some(a) = &self.audio {
            self.volume = a.volume();
            self.muted = a.muted();
        }
        if let Some(n) = &self.net {
            n.collect();
            if let Some((down, up)) = n.network() {
                self.rates = (hub_core::pc::system_rate(down), hub_core::pc::system_rate(up));
            }
        }
    }

    fn slide(&mut self, p: Point) -> Effect {
        let Some(bar) = self.hits.borrow().iter().find(|(_, h)| *h == SLIDER).map(|(r, _)| *r) else { return Effect::none() };
        let f = crate::spotify::bar_fraction(bar, p.x);
        if let Some(a) = &self.audio {
            a.set_volume(f);
        }
        self.volume = Some(f);
        Effect::redraw()
    }
}

/// Ferme le hub puis lance l'action (la capture d'écran ne doit pas montrer le hub, la veille le trouver ouvert).
fn after_close(f: impl FnOnce() + 'static) -> Effect {
    Effect { close_hub: true, then: Some(Box::new(f)), ..Default::default() }
}

impl Live for System {
    fn resume(&mut self, _: &WidgetInstance, _: &Post) {
        self.audio = Some(Audio::new());
        self.net = Some(Sensors::new());
        self.rates = ("0 o/s".into(), "0 o/s".into());
        self.refresh();
    }

    fn pause(&mut self) -> Option<BTreeMap<String, String>> {
        (self.audio, self.net) = (None, None);
        None
    }

    fn ticks(&self) -> bool {
        true
    }

    fn tick(&mut self, _: &WidgetInstance, _: &Post, _: f64) -> Effect {
        self.refresh();
        Effect::redraw()
    }

    fn animating(&mut self, now: f64) -> bool {
        self.buttons.animating(now)
    }

    fn draw(&self, gpu: &Gpu, c: &CardView, content: Rect, now: f64) -> Result<()> {
        let device = self.audio.as_ref().map_or("", |a| a.device.as_str());
        let v = hub_render::system::View {
            styles: &c.text_styles,
            volume: self.volume,
            muted: self.muted,
            device,
            down: &self.rates.0,
            up: &self.rates.1,
            hover: self.buttons.hover,
            scale: [0, 1, 2, 3, 4, 5].map(|i| self.buttons.scale(i, now)),
            advanced: true,
        };
        *self.hits.borrow_mut() = hub_render::system::draw(gpu, content, &v)?;
        Ok(())
    }

    fn hit(&self, p: Point) -> Option<u32> {
        self.hits.borrow().iter().find(|(r, _)| r.contains(p)).map(|(_, h)| *h)
    }

    fn tip(&self, h: u32) -> Option<String> {
        TIPS.get(h as usize).map(|t| t.to_string())
    }

    fn hover(&mut self, h: Option<u32>, _: Point, _: &Ctx) -> bool {
        std::mem::replace(&mut self.buttons.hover, h) != h
    }

    fn press(&mut self, h: u32, p: Point, x: &Ctx) -> Effect {
        if h == SLIDER {
            return self.slide(p);
        }
        self.buttons.press(h, true, x.now, x.animate);
        Effect::redraw()
    }

    fn drag(&mut self, h: u32, p: Point, _: &Ctx) -> Effect {
        if h == SLIDER {
            self.slide(p)
        } else {
            Effect::none()
        }
    }

    fn release_press(&mut self, h: u32, inside: bool, _: Point, x: &Ctx) -> Effect {
        self.buttons.press(h, false, x.now, x.animate);
        if !inside {
            return Effect::redraw();
        }
        match h {
            MUTE => {
                if let Some(a) = &self.audio {
                    a.set_muted(!a.muted());
                }
                self.refresh();
                Effect::redraw()
            }
            // basculer directement de sortie demande une API non officielle : on ouvre la liste de Windows
            DEVICE => after_close(|| hub_sys::browsers::open("ms-settings:sound", None)),
            LOCK => after_close(hub_sys::pc::lock),
            SLEEP => after_close(hub_sys::pc::sleep),
            SHOT => after_close(|| hub_sys::browsers::open("ms-screenclip:", None)),
            _ => Effect::redraw(),
        }
    }
}
