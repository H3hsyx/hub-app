//! Widget Minuteur branché dans le hub : temps rafraîchi chaque seconde hub ouvert ; la fin est programmée pour son
//! heure (aucun travail avant), même hub fermé : notification Windows, et son + petite fenêtre si elle ne se verrait pas.

use crate::buttons::Buttons;
use crate::live::{Ctx, Effect, Live, Post};
use crate::view::{Anim, CardView};
use hub_core::motion::Easing;
use hub_core::primitives::{Point, Rect};
use hub_core::timer::{self as logic, TimerState};
use hub_core::WidgetInstance;
use hub_render::Gpu;
use std::cell::RefCell;
use windows::core::Result;

#[derive(Default)]
pub struct Timer {
    state: TimerState,
    minutes: Option<String>,
    bar: Option<Anim>,
    buttons: Buttons,
    hits: RefCell<Vec<(Rect, u32)>>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

impl Timer {
    /// Barre : glisse en 920 ms vers le temps restant pendant que le minuteur tourne (comme `SetProgress`).
    fn refresh(&mut self, now: f64, animate: bool) {
        let f = self.state.fraction(now_ms());
        let bar = self.bar.get_or_insert(Anim::new(f));
        bar.to(f, 920.0, Easing::Linear, now, animate && self.state.ends_at.is_some());
    }
}

impl Live for Timer {
    fn apply(&mut self, w: &WidgetInstance, _: &Post) {
        self.minutes = w.options.get("minutes").cloned();
        self.state.duration_ms = logic::parse_minutes(self.minutes.as_deref());
        self.refresh(0.0, false);
    }

    fn resume(&mut self, _: &WidgetInstance, _: &Post) {
        self.refresh(0.0, false);
    }

    fn ticks(&self) -> bool {
        true
    }

    fn tick(&mut self, _: &WidgetInstance, _: &Post, now: f64) -> Effect {
        self.refresh(now, true);
        Effect::redraw()
    }

    fn animating(&mut self, now: f64) -> bool {
        self.buttons.animating(now) | self.bar.as_mut().is_some_and(|b| b.active(now))
    }

    fn due(&self) -> Option<i64> {
        self.state.ends_at
    }

    fn finish(&mut self, _: &WidgetInstance, hub_open: bool) -> Effect {
        self.state.stop();
        self.state.duration_ms = logic::parse_minutes(self.minutes.as_deref());
        self.refresh(0.0, false);
        let minutes = self.state.duration_ms / 60_000;
        let shown = hub_sys::toast::show("Minuteur terminé", &format!("Ton minuteur de {minutes} min est fini."));
        if logic::extra_alert(shown, hub_sys::native::notification_state(), hub_open) {
            // SAFETY: son système « Exclamation » (SystemSounds.Exclamation).
            unsafe {
                let _ =
                    windows::Win32::System::Diagnostics::Debug::MessageBeep(windows::Win32::UI::WindowsAndMessaging::MB_ICONEXCLAMATION);
            }
            let _ = crate::popup::show();
        }
        Effect::redraw()
    }

    fn draw(&self, gpu: &Gpu, c: &CardView, content: Rect, now: f64) -> Result<()> {
        let time = logic::format(self.state.remaining(now_ms()));
        let v = hub_render::timer::View {
            styles: &c.text_styles,
            time: &time,
            fraction: self.bar.as_ref().map_or(1.0, |b| b.value(now)),
            running: self.state.ends_at.is_some(),
            minutes: (self.state.duration_ms / 60_000) as u64,
            hover: self.buttons.hover,
            scale: [0, 1, 2].map(|i| self.buttons.scale(i, now)),
            advanced: true,
        };
        *self.hits.borrow_mut() = hub_render::timer::draw(gpu, content, &v)?;
        Ok(())
    }

    fn hit(&self, p: Point) -> Option<u32> {
        self.hits.borrow().iter().find(|(r, _)| r.contains(p)).map(|(_, h)| *h)
    }

    fn tip(&self, h: u32) -> Option<String> {
        Some(["Démarrer / pause", "Remettre à zéro", "Ajouter une minute"].get(h as usize)?.to_string())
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
        if inside {
            let t = now_ms();
            match h {
                0 if self.state.ends_at.is_none() => self.state.start(t),
                0 => self.state.pause(t),
                1 => {
                    self.state.stop();
                    self.state.duration_ms = logic::parse_minutes(self.minutes.as_deref());
                }
                _ => self.state.add_minute(),
            }
            self.refresh(x.now, x.animate);
        }
        Effect::redraw()
    }
}
