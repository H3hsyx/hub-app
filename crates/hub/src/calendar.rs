//! Widget Calendrier branché dans le hub : mois du jour à chaque ouverture, flèches pour changer de mois.

use crate::buttons::Buttons;
use crate::live::{Ctx, Effect, Live, Post};
use crate::view::CardView;
use hub_core::calendar as cal;
use hub_core::primitives::{Point, Rect};
use hub_core::WidgetInstance;
use hub_render::calendar::{NEXT, PREV, TODAY};
use hub_render::Gpu;
use std::cell::RefCell;
use windows::core::Result;

#[derive(Default)]
pub struct Calendar {
    shown: (i64, i64),
    buttons: Buttons,
    hits: RefCell<Vec<(Rect, u32)>>,
}

fn today() -> (i64, i64, i64) {
    let t = crate::widgets::now();
    (t.year as i64, t.month as i64, t.day as i64)
}

impl Live for Calendar {
    fn apply(&mut self, _: &WidgetInstance, _: &Post) {
        if self.shown.0 == 0 {
            let (y, m, _) = today();
            self.shown = (y, m);
        }
    }

    /// Le jour change rarement : on recalcule à l'ouverture du hub, sans minuterie.
    fn resume(&mut self, _: &WidgetInstance, _: &Post) {
        let (y, m, _) = today();
        self.shown = (y, m);
    }

    fn key(&mut self, vk: u16, ctrl: bool, _: bool, _: &Ctx) -> Option<Effect> {
        if ctrl {
            return None;
        }
        self.shown = match vk {
            37 | 39 => cal::add_months(self.shown.0, self.shown.1, if vk == 37 { -1 } else { 1 }),
            36 => {
                let (y, m, _) = today();
                (y, m)
            }
            _ => return None,
        };
        Some(Effect::redraw())
    }
    fn animating(&mut self, now: f64) -> bool {
        self.buttons.animating(now)
    }

    fn draw(&self, gpu: &Gpu, c: &CardView, content: Rect, now: f64) -> Result<()> {
        let (y, m) = self.shown;
        let t = today();
        let days: Vec<(u32, bool, bool)> = cal::month_grid(y, m).into_iter().map(|d| (d.2 as u32, d.1 == m, d == t)).collect();
        let title = cal::title(y, m);
        let v = hub_render::calendar::View {
            styles: &c.text_styles,
            month: &title,
            days: &days,
            hover: self.buttons.hover,
            scale: [self.buttons.scale(PREV, now), self.buttons.scale(NEXT, now)],
        };
        *self.hits.borrow_mut() = hub_render::compact::calendar(gpu, content, &v, self.shown, t, hub_render::compact::look(&c.options))?;
        Ok(())
    }

    fn hit(&self, p: Point) -> Option<u32> {
        self.hits.borrow().iter().find(|(r, _)| r.contains(p)).map(|(_, h)| *h)
    }

    fn tip(&self, h: u32) -> Option<String> {
        Some(
            match h {
                PREV => "Mois précédent (←)",
                NEXT => "Mois suivant (→)",
                _ => "Revenir au mois actuel (Début)",
            }
            .into(),
        )
    }

    fn hover(&mut self, h: Option<u32>, _: Point, _: &Ctx) -> bool {
        let changed = self.buttons.hover != h;
        self.buttons.hover = h;
        changed
    }

    fn press(&mut self, h: u32, _: Point, x: &Ctx) -> Effect {
        self.buttons.press(h, true, x.now, x.animate);
        Effect::redraw()
    }

    fn release_press(&mut self, h: u32, inside: bool, _: Point, x: &Ctx) -> Effect {
        self.buttons.press(h, false, x.now, x.animate);
        if inside && h == TODAY {
            let (y, m, _) = today();
            self.shown = (y, m);
        } else if inside {
            self.shown = cal::add_months(self.shown.0, self.shown.1, if h == PREV { -1 } else { 1 });
        }
        Effect::redraw()
    }
}
