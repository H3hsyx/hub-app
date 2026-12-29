//! Lecteur Windows indépendant du filtre Spotify, pour les anciennes cartes Musique.
use crate::{
    live::{Ctx, Effect, Live, Payload, Post},
    spotify::Picture,
    view::CardView,
};
use hub_core::{
    primitives::{Point, Rect},
    WidgetInstance,
};
use hub_render::{
    image::decode,
    spotify::{self, Hit},
    Gpu,
};
use hub_sys::media::{MediaCommand, MediaEvent, MediaWatcher, Timeline};
use std::cell::RefCell;
use windows::core::Result;

#[derive(Default)]
pub struct Player {
    watch: Option<MediaWatcher>,
    generation: u64,
    track: Option<(String, String)>,
    time: Option<Timeline>,
    cover: Picture,
    hits: RefCell<Vec<(Rect, Hit)>>,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    advanced: bool,
}
fn stamp(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}
impl Player {
    fn button(&self, h: u32) -> Option<Hit> {
        self.hits.borrow().get(h as usize).map(|p| p.1)
    }
    fn seek(&self, p: Point) {
        if let Some((r, _)) = self.hits.borrow().iter().find(|(_, b)| *b == Hit::Bar) {
            if let Some(w) = &self.watch {
                w.send(MediaCommand::Seek(((p.x - r.x) / r.width.max(1.)).clamp(0., 1.)))
            }
        }
    }
}
impl Live for Player {
    fn resume(&mut self, w: &WidgetInstance, post: &Post) {
        let (post, id) = (post.clone(), w.id.clone());
        self.generation += 1;
        let gen = self.generation;
        self.watch = Some(MediaWatcher::new(
            |_| true,
            None,
            move |e| {
                let image = if let MediaEvent::Cover(Some(data)) = &e { decode(data, 200).ok() } else { None };
                post(id.clone(), Box::new((gen, e, image)))
            },
        ));
    }
    fn pause(&mut self) -> Option<std::collections::BTreeMap<String, String>> {
        *self = Self { generation: self.generation + 1, ..Default::default() };
        None
    }
    fn motion(&mut self, allowed: bool) {
        self.advanced = allowed;
    }
    fn message(&mut self, m: Payload, _: f64, _: bool) -> Effect {
        let Ok(b) = m.downcast::<(u64, MediaEvent, Option<hub_render::image::Image>)>() else { return Effect::none() };
        let (generation, event, image) = *b;
        if generation != self.generation {
            return Effect::none();
        }
        match event {
            MediaEvent::Closed => {
                self.track = None;
                self.time = None;
                self.cover = Picture::default();
            }
            MediaEvent::Track { title, artist, .. } => {
                self.track = Some((title, artist));
                self.cover = Picture::default();
            }
            MediaEvent::Cover(_) => self.cover = Picture::new(image),
            MediaEvent::Timeline(t) => self.time = Some(t),
        }
        Effect::redraw()
    }
    fn ticks(&self) -> bool {
        true
    }
    fn tick(&mut self, _: &WidgetInstance, _: &Post, _: f64) -> Effect {
        if self.time.is_some_and(|t| t.running) {
            Effect::redraw()
        } else {
            Effect::none()
        }
    }
    fn upload(&mut self, g: &Gpu) -> Result<()> {
        self.cover.upload(g)
    }
    fn release(&mut self) {
        self.cover.bitmap = None;
    }
    fn draw(&self, g: &Gpu, c: &CardView, r: Rect, _: f64) -> Result<()> {
        let (title, artist) = self.track.as_ref().map_or(("Aucune lecture", "Lance une musique"), |(t, a)| (t.as_str(), a.as_str()));
        let (pos, end) = self.time.map_or((0, 0), |t| (t.position(), t.end_ms));
        let (elapsed, remaining, progress) = if end > 0 {
            (stamp(pos), format!("−{}", stamp(end - pos)), (pos as f64 / end as f64).clamp(0., 1.))
        } else {
            Default::default()
        };
        let enabled = self.track.is_some();
        let v = spotify::View {
            mode: "mini",
            lyrics: false,
            queue: false,
            styles: &c.text_styles,
            title,
            artist,
            elapsed: &elapsed,
            remaining: &remaining,
            cover: self.cover.bitmap.as_ref(),
            reserve_lyrics: false,
            cover_in: 1.,
            progress,
            playing: self.time.is_some_and(|t| t.playing),
            enabled,
            spin: 0.,
            slide: 0.,
            back_left: None,
            back_right: None,
            lines: &[],
            lyric: spotify::LyricMotion::still(-1),
            has_track: enabled,
            upcoming: &[],
            connected: false,
            chrome: 1.,
            logo: None,
            advanced: self.advanced,
            hover: self.hover,
            press: self.pressed.map(|b| (b, 0.94)),
            smoked: c.glass,
            glow: 1.,
            glow_out: None,
        };
        *self.hits.borrow_mut() = spotify::draw_music(g, r, &v)?;
        Ok(())
    }
    fn hit(&self, p: Point) -> Option<u32> {
        self.track.as_ref()?;
        self.hits.borrow().iter().position(|(r, _)| r.contains(p)).map(|i| i as u32)
    }
    fn hover(&mut self, h: Option<u32>, _: Point, _: &Ctx) -> bool {
        let prev = self.hover;
        self.hover = h.and_then(|i| self.button(i));
        prev != self.hover
    }
    fn press(&mut self, h: u32, p: Point, _: &Ctx) -> Effect {
        self.pressed = self.button(h);
        if self.pressed == Some(Hit::Bar) {
            self.seek(p)
        }
        Effect::redraw()
    }
    fn drag(&mut self, _: u32, p: Point, _: &Ctx) -> Effect {
        if self.pressed == Some(Hit::Bar) {
            self.seek(p)
        }
        Effect::none()
    }
    fn release_press(&mut self, _: u32, inside: bool, _: Point, _: &Ctx) -> Effect {
        if let (Some(w), Some(b), true) = (&self.watch, self.pressed.take(), inside) {
            match b {
                Hit::Bar => (),
                Hit::Prev => w.send(MediaCommand::Previous),
                Hit::Play => w.send(MediaCommand::Toggle),
                Hit::Next => w.send(MediaCommand::Next),
            }
        }
        Effect::redraw()
    }
}
#[test]
fn durations() {
    assert_eq!(stamp(65000), "1:05");
    assert_eq!(stamp(-20), "0:00");
}
