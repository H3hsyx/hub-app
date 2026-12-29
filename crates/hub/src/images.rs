//! Images téléchargées par les widgets (miniatures, photos) : gardées en mémoire, envoyées sur la carte graphique hub
//! ouvert seulement, téléchargées par quatre fils au plus, cache vidé au-delà d'une limite (comme le C#).

use crate::spotify::{fetch_image, Picture};
use hub_render::image::Image;
use hub_render::Gpu;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

pub type Arrived = Arc<dyn Fn(String, Option<Image>) + Send + Sync>;

pub struct Images {
    arrived: Arrived,
    map: HashMap<String, Picture>,
    pending: HashSet<String>,
    limit: usize,
}

impl Images {
    pub fn new(arrived: Arrived, limit: usize) -> Self {
        Images { arrived, map: HashMap::new(), pending: HashSet::new(), limit }
    }

    pub fn get(&self, url: &str) -> Option<&ID2D1Bitmap1> {
        self.map.get(url).and_then(|p| p.bitmap.as_ref())
    }

    /// Image arrivée d'un fil de travail.
    pub fn arrived(&mut self, url: String, image: Option<Image>) {
        self.pending.remove(&url);
        if self.map.len() > self.limit {
            self.map.clear(); // les vieilles images ne s'accumulent pas
        }
        self.map.insert(url, Picture::new(image));
    }

    /// Télécharge ce qui manque (adresse, largeur de décodage).
    pub fn request(&mut self, wanted: Vec<(String, u32)>) {
        let mut missing: Vec<(String, u32)> = Vec::new();
        for (u, w) in wanted {
            if !self.map.contains_key(&u) && self.pending.insert(u.clone()) {
                missing.push((u, w));
            }
        }
        if missing.is_empty() {
            return;
        }
        let per = missing.len().div_ceil(4);
        for part in missing.chunks(per) {
            let (part, arrived) = (part.to_vec(), self.arrived.clone());
            std::thread::spawn(move || {
                for (url, width) in part {
                    let image = fetch_image(&url, width);
                    arrived(url, image);
                }
            });
        }
    }

    pub fn upload(&mut self, gpu: &Gpu) -> Result<()> {
        self.map.values_mut().try_for_each(|p| p.upload(gpu))
    }

    pub fn release(&mut self) {
        for p in self.map.values_mut() {
            p.bitmap = None;
        }
    }
}
