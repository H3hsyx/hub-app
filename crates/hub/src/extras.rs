use crate::{
    live::{Ctx, Effect, Live, Payload, Post},
    spotify::Picture,
    view::CardView,
};
use hub_core::{
    primitives::{rect, Point, Rect},
    WidgetInstance,
};
use hub_render::{extras as ui, image::Image, Gpu};
use std::{
    cell::RefCell,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};
use windows::{
    core::{Result, PCWSTR, PWSTR},
    Win32::{
        Foundation::HWND,
        System::{Power::*, SystemInformation::GetSystemTime, Time::*},
        UI::Controls::Dialogs::*,
    },
};

pub fn choose(owner: HWND, photos: bool) -> Option<String> {
    let mut buf = vec![0u16; 32768];
    let filter: Vec<u16> =
        if photos { "Photos\0*.jpg;*.jpeg;*.png;*.bmp;*.webp;*.gif;*.heic\0\0" } else { "Fichiers\0*.*\0\0" }.encode_utf16().collect();
    let mut dlg = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        Flags: OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_ALLOWMULTISELECT | OFN_FILEMUSTEXIST,
        ..Default::default()
    };
    // SAFETY: propriétaire existant, buffers UTF-16 conservés jusqu'au retour.
    if !unsafe { GetOpenFileNameW(&mut dlg) }.as_bool() {
        return None;
    }
    let mut iter = buf.split(|u| *u == 0).take_while(|s| !s.is_empty()).map(String::from_utf16_lossy);
    let base = iter.next()?;
    let names: Vec<_> = iter.map(|n| Path::new(&base).join(n).to_string_lossy().into_owned()).collect();
    Some(if names.is_empty() { base } else { names.join("|") })
}

const ZONES: &[(&str, &str)] = &[
    ("Paris", "Romance"),
    ("Londres", "GMT"),
    ("Montréal", "Eastern"),
    ("New York", "Eastern"),
    ("Los Angeles", "Pacific"),
    ("Tokyo", "Tokyo"),
    ("Sydney", "AUS Eastern"),
    ("Dubaï", "Arabian"),
    ("Berlin", "W. Europe"),
    ("Rome", "W. Europe"),
    ("Madrid", "Romance"),
    ("Pékin", "China"),
    ("Séoul", "Korea"),
    ("UTC", "UTC"),
];
fn zones(query: &str) -> Vec<(String, DYNAMIC_TIME_ZONE_INFORMATION)> {
    let mut zones = std::collections::BTreeMap::new();
    for i in 0..512 {
        let mut tz = DYNAMIC_TIME_ZONE_INFORMATION::default();
        // SAFETY: structure de sortie initialisée.
        if unsafe { EnumDynamicTimeZoneInformation(i, &mut tz) } != 0 {
            break;
        }
        let key = String::from_utf16_lossy(&tz.TimeZoneKeyName);
        zones.insert(key.trim_end_matches('\0').trim_end_matches(" Standard Time").to_owned(), tz);
    }
    query
        .split(',')
        .filter_map(|s| {
            let (name, id) = ZONES.iter().find(|(name, _)| name.to_lowercase() == s.trim().to_lowercase())?;
            Some((name.to_string(), *zones.get(*id)?))
        })
        .take(4)
        .collect()
}
fn load(path: &str) -> Option<Image> {
    use std::io::Read;
    let p = Path::new(path);
    if !p.is_absolute() || !p.is_file() {
        return None;
    }
    let mut data = vec![];
    const LIMIT: u64 = 48 * 1024 * 1024;
    std::fs::File::open(p).ok()?.take(LIMIT + 1).read_to_end(&mut data).ok()?;
    if data.len() as u64 > LIMIT {
        return None;
    }
    hub_render::image::photo(&data).ok()
}
static REQUEST: AtomicU64 = AtomicU64::new(1);
#[derive(Default)]
pub struct Extra {
    kind: String,
    id: String,
    post: Option<Post>,
    paths: Vec<String>,
    index: usize,
    seconds: u32,
    elapsed: u32,
    request: u64,
    photo: Picture,
    loading: bool,
    cities: Vec<(String, DYNAMIC_TIME_ZONE_INFORMATION)>,
    times: Vec<(String, u16, u16)>,
    power: (Option<u8>, bool),
    items: Vec<(String, bool)>,
    offset: usize,
    hits: RefCell<Vec<(Rect, u32)>>,
}
impl Extra {
    fn fetch(&mut self) {
        self.elapsed = 0;
        let Some(path) = self.paths.get(self.index).cloned() else { return };
        let Some(post) = self.post.clone() else { return };
        self.request = REQUEST.fetch_add(1, Ordering::Relaxed);
        let (id, seq) = (self.id.clone(), self.request);
        self.loading = true;
        std::thread::spawn(move || post(id, Box::new((seq, load(&path)))));
    }
    fn next(&mut self) {
        if !self.loading && !self.paths.is_empty() {
            self.index = (self.index + 1) % self.paths.len();
            self.fetch();
        }
    }
    fn refresh(&mut self) {
        // SAFETY: lectures système synchrones, références valides pendant les appels.
        unsafe {
            if self.kind == "world" {
                let utc = GetSystemTime();
                self.times = self
                    .cities
                    .iter()
                    .filter_map(|(name, tz)| {
                        let mut t = Default::default();
                        SystemTimeToTzSpecificLocalTimeEx(Some(tz), &utc, &mut t).ok()?;
                        Some((name.clone(), t.wHour, t.wMinute))
                    })
                    .collect();
            } else if self.kind == "battery" {
                let mut info = SYSTEM_POWER_STATUS::default();
                if GetSystemPowerStatus(&mut info).is_ok() {
                    self.power = (
                        (info.BatteryLifePercent <= 100 && info.BatteryFlag & 128 == 0).then_some(info.BatteryLifePercent),
                        info.ACLineStatus == 1,
                    );
                }
            }
        }
    }
}
impl Live for Extra {
    fn apply(&mut self, w: &WidgetInstance, post: &Post) {
        *self = Self { kind: w.kind.clone(), id: w.id.clone(), post: Some(post.clone()), ..Default::default() };
        let get = |key: &str| w.options.get(key).map(String::as_str);
        match self.kind.as_str() {
            "photos" | "files" => {
                self.paths = get("paths")
                    .unwrap_or("")
                    .split('|')
                    .map(|s| s.trim().trim_matches('"'))
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect();
                if self.kind == "photos" {
                    self.seconds = get("secondsPhoto").and_then(|s| s.trim().parse::<u32>().ok()).unwrap_or(30);
                    self.fetch();
                } else {
                    self.items = self
                        .paths
                        .iter()
                        .map(|p| (Path::new(p).file_name().unwrap_or_default().to_string_lossy().into_owned(), false))
                        .collect();
                }
            }
            "reminders" => {
                self.items = get("tasks")
                    .unwrap_or("")
                    .split(';')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .enumerate()
                    .map(|(i, s)| (s.to_owned(), get("completed").unwrap_or("").split(';').any(|v| v == format!("{i}:{s}"))))
                    .collect();
            }
            "world" => self.cities = zones(get("cities").unwrap_or("Paris, Londres, New York, Tokyo")),
            _ => {}
        }
        self.refresh();
    }
    fn resume(&mut self, _: &WidgetInstance, _: &Post) {
        self.refresh();
    }
    fn ticks(&self) -> bool {
        matches!(self.kind.as_str(), "battery" | "world") || (self.kind == "photos" && self.paths.len() > 1 && self.seconds > 0)
    }
    fn tick(&mut self, _: &WidgetInstance, _: &Post, _: f64) -> Effect {
        if self.kind == "photos" {
            self.elapsed = self.elapsed.saturating_add(1);
            if self.elapsed >= self.seconds {
                self.next();
            }
            return Effect::none();
        }
        let old = (self.times.clone(), self.power);
        self.refresh();
        if old.0 != self.times || old.1 != self.power {
            Effect::redraw()
        } else {
            Effect::none()
        }
    }
    fn message(&mut self, p: Payload, _: f64, _: bool) -> Effect {
        if let Ok(data) = p.downcast::<(u64, Option<Image>)>() {
            let (seq, img) = *data;
            if seq == self.request {
                self.loading = false;
                self.photo = Picture::new(img);
                return Effect::redraw();
            }
        }
        Effect::none()
    }
    fn upload(&mut self, g: &Gpu) -> Result<()> {
        self.photo.upload(g)
    }
    fn release(&mut self) {
        self.photo.bitmap = None;
    }
    fn draw(&self, g: &Gpu, c: &CardView, r: Rect, _: f64) -> Result<()> {
        let a = hub_render::compact::look(&c.options);
        match self.kind.as_str() {
            "battery" => ui::battery(g, r, self.power.0, self.power.1),
            "world" => ui::clocks(g, r, &self.times),
            "photos" => {
                *self.hits.borrow_mut() = if self.paths.is_empty() { vec![] } else { vec![(r, 0)] };
                if let Some(img) = &self.photo.bitmap {
                    let area = hub_render::widgets::content_rect(c.rect, &c.kind, c.glass);
                    let s = c.content_scale;
                    let full = rect((c.rect.x - area.x) / s, (c.rect.y - area.y) / s, c.rect.width / s, c.rect.height / s);
                    ui::photo(g, if a == 0 { r } else { full }, img)
                } else {
                    let msg = if self.loading {
                        "Chargement…"
                    } else if self.paths.is_empty() {
                        "Clic droit · Réglages"
                    } else {
                        "Photo indisponible"
                    };
                    hub_render::compact::text(g, msg, r, 16., 500, hub_core::color::Color::WHITE)
                }
            }
            _ => {
                *self.hits.borrow_mut() = ui::list(g, r, self.kind == "files", a == 2, &self.items, self.offset)?;
                Ok(())
            }
        }
    }
    fn hit(&self, p: Point) -> Option<u32> {
        self.hits.borrow().iter().find(|(b, _)| b.contains(p)).map(|(_, i)| *i)
    }
    fn tip(&self, h: u32) -> Option<String> {
        self.items.get(h as usize).map(|t| t.0.clone())
    }
    fn wheel(&mut self, _: Point, d: i32, _: &Ctx) -> Effect {
        self.offset =
            self.offset.saturating_add_signed(-d.signum() as isize).min(self.items.len().saturating_sub(self.hits.borrow().len()));
        Effect::redraw()
    }
    fn release_press(&mut self, h: u32, inside: bool, _: Point, _: &Ctx) -> Effect {
        if !inside {
            return Effect::none();
        }
        match self.kind.as_str() {
            "photos" => self.next(),
            "reminders" => {
                if let Some(row) = self.items.get_mut(h as usize) {
                    row.1 = !row.1;
                }
                let done =
                    self.items.iter().enumerate().filter(|(_, v)| v.1).map(|(i, v)| format!("{i}:{}", v.0)).collect::<Vec<_>>().join(";");
                return Effect { save: Some([("completed".into(), done)].into()), ..Effect::redraw() };
            }
            "files" => {
                if let Some(path) = self.paths.get(h as usize) {
                    let p = Path::new(path);
                    if p.is_absolute() && p.is_file() {
                        if let Some(dir) = std::env::var_os("SystemRoot") {
                            let _ = std::process::Command::new(Path::new(&dir).join("explorer.exe")).arg(format!("/select,{path}")).spawn();
                        }
                    } else {
                        return Effect { tip_now: Some("Fichier indisponible".into()), ..Effect::none() };
                    }
                }
            }
            _ => {}
        }
        Effect::redraw()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn make(kind: &str, key: &str, value: &str) -> Extra {
        let w = WidgetInstance { kind: kind.into(), options: [(key.to_owned(), value.to_owned())].into(), ..Default::default() };
        let post: Post = std::sync::Arc::new(|_, _| {});
        let mut x = Extra::default();
        x.apply(&w, &post);
        x
    }
    #[test]
    fn world_time() {
        let x = make("world", "cities", "Paris, Londres, New York, Tokyo");
        assert_eq!(x.times.len(), 4);
        assert_eq!(x.times[0].2, x.times[3].2);
    }
    #[test]
    fn photos_ignore_obsolete() {
        let mut x = make("photos", "secondsPhoto", "0");
        assert!(!x.ticks());
        let old = x.request.wrapping_add(1);
        x.message(Box::new((old, Some(Image::new(1, 1)))), 0., false);
        assert!(x.photo.image.is_none());
    }
    #[test]
    fn local_lists() {
        assert_eq!(make("reminders", "tasks", " Appeler ; ; acheter du pain ").items.len(), 2);
        assert_eq!(make("files", "paths", "a.txt|b.pdf").items.len(), 2);
        for k in ["photos", "files", "reminders", "world", "battery"] {
            assert!(crate::live::is_live(k));
            assert!(crate::live::create(k).is_some());
            assert!(hub_core::catalog::addable().any(|t| t.id == k));
        }
    }
}
