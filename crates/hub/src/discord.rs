use crate::{
    live::{Ctx, Effect, Live, Payload, Post},
    view::CardView,
};
use hub_core::{
    discord::{guild_id, parse, Guild},
    primitives::{Point, Rect},
    WidgetInstance,
};
use hub_render::{
    discord::{self as ui, CHANNEL, MIC, OPEN},
    Gpu,
};
use hub_sys::pc::communications_mic;
use std::{
    cell::RefCell,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
use windows::core::Result;

type Reply = (u64, std::result::Result<Guild, &'static str>);
#[derive(Default)]
pub struct Discord {
    server: String,
    favorites: String,
    active: bool,
    request: Option<u64>,
    next: Option<Instant>,
    data: Option<Guild>,
    status: &'static str,
    muted: Option<bool>,
    offset: usize,
    hover: Option<u32>,
    hits: RefCell<Vec<(u32, Rect)>>,
}

impl Discord {
    fn refresh(&mut self, w: &WidgetInstance, post: &Post) {
        if !self.active || self.request.is_some() || self.next.is_some_and(|t| Instant::now() < t) {
            return;
        }
        let Some(id) = guild_id(&self.server).map(str::to_owned) else {
            self.status = if self.server.is_empty() { "Connecte un serveur" } else { "Identifiant de serveur invalide" };
            return;
        };
        static SEQ: AtomicU64 = AtomicU64::new(1);
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        self.request = Some(seq);
        self.status = "Chargement du serveur…";
        let card = w.id.clone();
        let favorites = self.favorites.clone();
        let post = post.clone();
        std::thread::spawn(move || {
            let url = format!("https://discord.com/api/v10/guilds/{id}/widget.json");
            let result = match hub_sys::http::request("GET", &url, &[], &[], 8000) {
                Ok(r) if r.ok() => parse(&r.body, &id, &favorites).ok_or("Réponse Discord invalide"),
                Ok(r) if r.status == 403 => Err("Widget public désactivé"),
                Ok(r) if r.status == 404 => Err("Serveur introuvable"),
                Ok(r) if r.status == 429 => Err("Discord demande une pause"),
                _ => Err("Discord indisponible"),
            };
            post(card, Box::new((seq, result)));
        });
    }
}
impl Live for Discord {
    fn apply(&mut self, w: &WidgetInstance, post: &Post) {
        let opt = |k: &str| w.options.get(k).map_or("", |s| s.trim());
        if self.server != opt("guild") || self.favorites != opt("favorites") {
            self.server = opt("guild").into();
            self.favorites = opt("favorites").into();
            self.offset = 0;
            self.data = None;
            self.request = None;
            self.next = None;
        }
        self.refresh(w, post);
    }
    fn resume(&mut self, w: &WidgetInstance, post: &Post) {
        self.active = true;
        self.muted = communications_mic(None).ok();
        self.refresh(w, post);
    }
    fn pause(&mut self) -> Option<std::collections::BTreeMap<String, String>> {
        self.active = false;
        self.hover = None;
        None
    }
    fn ticks(&self) -> bool {
        true
    }
    fn tick(&mut self, w: &WidgetInstance, post: &Post, _: f64) -> Effect {
        self.refresh(w, post);
        let m = communications_mic(None).ok();
        let changed = m != self.muted;
        self.muted = m;
        Effect { redraw: changed, ..Effect::none() }
    }
    fn message(&mut self, p: Payload, _: f64, _: bool) -> Effect {
        let Ok(reply) = p.downcast::<Reply>() else { return Effect::none() };
        let (seq, result) = *reply;
        if self.request != Some(seq) {
            return Effect::none();
        }
        self.request = None;
        self.next = Some(Instant::now() + Duration::from_secs(if result.is_ok() { 60 } else { 120 }));
        match result {
            Ok(data) => self.data = Some(data),
            Err(msg) => {
                self.data = None;
                self.status = msg;
            }
        }
        Effect::redraw()
    }
    fn draw(&self, g: &Gpu, _: &CardView, r: Rect, _: f64) -> Result<()> {
        *self.hits.borrow_mut() = ui::draw(
            g,
            r,
            ui::View { guild: self.data.as_ref(), status: self.status, muted: self.muted, hover: self.hover, offset: self.offset },
        )?;
        Ok(())
    }
    fn hit(&self, p: Point) -> Option<u32> {
        self.hits.borrow().iter().find(|(_, r)| r.contains(p)).map(|(h, _)| *h)
    }
    fn hover(&mut self, h: Option<u32>, _: Point, _: &Ctx) -> bool {
        let changed = self.hover != h;
        self.hover = h;
        changed
    }
    fn tip(&self, h: u32) -> Option<String> {
        match h {
            MIC => Some("Micro de communication Windows · toutes les applications qui l’utilisent".into()),
            OPEN => Some("Ouvrir Discord dans le navigateur".into()),
            n if n >= CHANNEL => {
                let g = self.data.as_ref()?;
                let ch = g.channels.get((n - CHANNEL) as usize)?;
                let people = g
                    .members
                    .iter()
                    .filter(|m| m.channel_id.as_ref() == Some(&ch.id))
                    .take(8)
                    .map(|m| m.username.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                Some(if people.is_empty() { ch.name.clone() } else { format!("{} · {people}", ch.name) })
            }
            _ => None,
        }
    }
    fn wheel(&mut self, _: Point, delta: i32, _: &Ctx) -> Effect {
        let shown = self.hits.borrow().iter().filter(|(id, _)| *id >= CHANNEL).count();
        let total = self.data.as_ref().map_or(0, |g| g.channels.len());
        let max = total.saturating_sub(shown);
        self.offset = self.offset.min(max).saturating_add_signed(-delta.signum() as isize).min(max);
        Effect::redraw()
    }
    fn release_press(&mut self, h: u32, inside: bool, _: Point, _: &Ctx) -> Effect {
        if !inside {
            return Effect::none();
        }
        if h == MIC {
            let Some(old) = self.muted else { return Effect::none() };
            return match communications_mic(Some(!old)) {
                Ok(m) => {
                    self.muted = Some(m);
                    Effect::redraw()
                }
                Err(_) => Effect { tip_now: Some("Impossible de modifier le micro Windows".into()), ..Effect::redraw() },
            };
        }
        let path = if h == OPEN {
            guild_id(&self.server).unwrap_or("@me").to_owned()
        } else if let Some((g, c)) = self.data.as_ref().and_then(|g| g.channels.get(h.checked_sub(CHANNEL)? as usize).map(|c| (g, c))) {
            format!("{}/{}", g.id, c.id)
        } else {
            return Effect::none();
        };
        Effect { open_url: Some(format!("https://discord.com/channels/{path}")), ..Effect::none() }
    }
}

#[test]
fn obsolete_replies_are_ignored() {
    let mut d = Discord { request: Some(2), ..Default::default() };
    let r: Reply = (1, Err("ancien serveur"));
    assert!(!d.message(Box::new(r), 0., false).redraw);
    assert_eq!(d.request, Some(2));
}
