//! Widget Sites branché dans le hub : grille des sites favoris, icône prise sur le site lui-même (favicon.ico, aucun
//! service tiers), lue une fois puis gardée ; clic : ouvre le site dans le navigateur choisi.

use crate::live::{Ctx, Effect, Live, Payload, Post};
use crate::spotify::{fetch_image, Picture};
use crate::view::CardView;
use hub_core::primitives::{Point, Rect};
use hub_core::sites::{self as logic, SiteEntry};
use hub_core::WidgetInstance;
use hub_render::image::Image;
use hub_render::Gpu;
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::Result;

#[derive(Default)]
pub struct Sites {
    sites: Vec<SiteEntry>,
    /// icône par site (hôte), `None` dedans : pas d'icône
    icons: HashMap<String, Picture>,
    scroll: f64,
    drawn: RefCell<hub_render::sites::Drawn>,
}

fn host(url: &str) -> Option<(String, String)> {
    let n = logic::normalize_url(url)?;
    let (scheme, rest) = n.split_once("://")?;
    Some((scheme.to_owned(), rest.split('/').next()?.to_owned()))
}

impl Live for Sites {
    fn apply(&mut self, w: &WidgetInstance, post: &Post) {
        self.sites = logic::parse(w.options.get("sites").map(String::as_str));
        self.scroll = 0.0;
        for s in &self.sites {
            let Some((scheme, h)) = host(&s.url) else { continue };
            if self.icons.contains_key(&h) {
                continue;
            }
            self.icons.insert(h.clone(), Picture::default());
            let (post, card) = (post.clone(), w.id.clone());
            std::thread::spawn(move || {
                let img = fetch_image(&format!("{scheme}://{h}/favicon.ico"), 64);
                post(card, Box::new((h, img)));
            });
        }
    }

    fn message(&mut self, m: Payload, _: f64, _: bool) -> Effect {
        match m.downcast::<(String, Option<Image>)>() {
            Ok(b) => {
                let (h, img) = *b;
                self.icons.insert(h, Picture::new(img));
                Effect::redraw()
            }
            Err(_) => Effect::none(),
        }
    }

    fn upload(&mut self, gpu: &Gpu) -> Result<()> {
        self.icons.values_mut().try_for_each(|p| p.upload(gpu))
    }

    fn release(&mut self) {
        for p in self.icons.values_mut() {
            p.bitmap = None;
        }
    }

    fn draw(&self, gpu: &Gpu, c: &CardView, content: Rect, _: f64) -> Result<()> {
        let list: Vec<hub_render::sites::Site> = self
            .sites
            .iter()
            .map(|s| hub_render::sites::Site {
                name: &s.name,
                icon: host(&s.url).and_then(|(_, h)| self.icons.get(&h)).and_then(|p| p.bitmap.as_ref()),
            })
            .collect();
        let v = hub_render::sites::View { styles: &c.text_styles, sites: &list, scroll: self.scroll };
        *self.drawn.borrow_mut() = hub_render::sites::draw(gpu, content, &v)?;
        Ok(())
    }

    fn hit(&self, p: Point) -> Option<u32> {
        self.drawn.borrow().hits.iter().find(|(r, _)| r.contains(p)).map(|(_, i)| *i as u32)
    }

    fn tip(&self, h: u32) -> Option<String> {
        logic::normalize_url(&self.sites.get(h as usize)?.url)
    }

    fn release_press(&mut self, h: u32, inside: bool, _: Point, _: &Ctx) -> Effect {
        let url = self.sites.get(h as usize).and_then(|s| logic::normalize_url(&s.url)).filter(|_| inside);
        Effect { open_url: url, ..Default::default() }
    }

    fn wheel(&mut self, _: Point, delta: i32, _: &Ctx) -> Effect {
        let max = self.drawn.borrow().max_scroll;
        let to = (self.scroll - delta as f64 / 120.0 * 48.0).clamp(0.0, max);
        if to == self.scroll {
            return Effect::none();
        }
        self.scroll = to;
        Effect::redraw()
    }
}
