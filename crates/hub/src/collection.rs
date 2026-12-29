//! Lanceur et notifications : même surface de sélection, sources indépendantes.
use crate::{
    live::{Ctx, Effect, Live, Payload, Post},
    spotify::{fetch_image, Picture},
    view::CardView,
};
use hub_core::{
    launcher,
    primitives::{Point, Rect},
    WidgetInstance,
};
use hub_render::{
    collection::{self, Hit, Item, View},
    image::Image,
    Gpu,
};
use hub_sys::{
    notifications::{self, Notice},
    shell_apps,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    time::{SystemTime, UNIX_EPOCH},
};
use windows::core::Result;

enum Reply {
    Installed(u64, Vec<(String, String)>),
    Icons(u64, HashMap<String, PictureData>),
    Feed(u64, std::result::Result<Option<Vec<Notice>>, String>),
}
type PictureData = Option<Image>;
#[derive(Default)]
pub struct Collection {
    notices: bool,
    source: Option<(String, Post)>,
    generation: u64,
    pending: bool,
    pressed: Option<Hit>,
    next: f64,
    feed: Vec<Notice>,
    expanded: Vec<String>,
    configured: usize,
    enumerated: bool,
    filter: String,
    important: Vec<String>,
    limit: usize,
    allow: bool,
    status: String,
    entries: Vec<(String, String)>,
    icons: HashMap<String, Picture>,
    favorites: Vec<String>,
    recents: Vec<String>,
    query: Option<String>,
    tab: usize,
    scroll: f64,
    hover: Option<Hit>,
    drawn: RefCell<collection::Drawn>,
}
fn age(time: i64) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    match now - time {
        ..60 => "À l’instant".into(),
        s @ 60..3600 => format!("{} min", s / 60),
        s @ 3600..86400 => format!("{} h", s / 3600),
        s => format!("{} j", s / 86400),
    }
}
fn launcher_icon(id: &str) -> Option<Image> {
    // Pour les applications empaquetées, le shell peut renvoyer une feuille blanche générique.
    if id.contains('!') {
        return shell_apps::packaged_logo(id, 96)
            .or_else(|| shell_apps::display_logo(id, 96))
            .and_then(|bytes| hub_render::image::decode(&bytes, 96).ok())
            .map(Image::fitted_icon);
    }
    shell_apps::logo_for(id, 64).map(|p| Image { width: p.width, height: p.height, pixels: p.data }.fitted_icon())
}
fn app_icon(id: &str) -> Option<Image> {
    shell_apps::icon(id, 64).map(|p| Image { width: p.width, height: p.height, pixels: p.data })
}
impl Collection {
    pub fn notifications() -> Self {
        Self { notices: true, ..Default::default() }
    }
    fn refresh(&mut self, remove: Vec<(u32, i64)>) {
        let Some((id, post)) = self.source.clone() else { return };
        self.generation += 1;
        let generation = self.generation;
        self.pending = true;
        let known: std::collections::HashSet<_> = self.icons.keys().cloned().collect();
        std::thread::spawn(move || {
            let result = notifications::read(&remove).map_err(|_| "Notifications Windows indisponibles".to_string());
            let mut icons = HashMap::new();
            if let Ok(Some(list)) = &result {
                for n in list {
                    if n.app_id.is_empty() || known.contains(&n.app_id) || icons.contains_key(&n.app_id) {
                        continue;
                    }
                    let icon = notifications::logo(n)
                        .and_then(|bytes| hub_render::image::decode(&bytes, 96).ok())
                        .map(Image::fitted_icon)
                        .or_else(|| launcher_icon(&n.app_id));
                    icons.insert(n.app_id.clone(), icon);
                }
            }
            if !icons.is_empty() {
                post(id.clone(), Box::new(Reply::Icons(generation, icons)));
            }
            post(id, Box::new(Reply::Feed(generation, result)));
        });
    }
    fn tabs(&self) -> Vec<String> {
        if !self.notices {
            return ["Tout", "Applications", "Sites", "Favoris", "Récents"].map(str::to_owned).to_vec();
        }
        if !self.filter.is_empty() {
            return vec![];
        }
        let mut names = vec!["Toutes".to_string()];
        for n in &self.feed {
            if !names.contains(&n.app) {
                names.push(n.app.clone())
            }
            if names.len() == 4 {
                break;
            }
        }
        if names.len() < 3 {
            vec![]
        } else {
            names
        }
    }
    fn groups(&self) -> Vec<(usize, usize)> {
        let matching = self.visible();
        if !self.notices {
            return matching.into_iter().map(|i| (i, 1)).collect();
        }
        let mut rows = Vec::new();
        for (pos, &i) in matching.iter().enumerate() {
            let app = &self.feed[i].app;
            if matching[..pos].iter().any(|&j| self.feed[j].app == *app) {
                continue;
            }
            let indices: Vec<_> = matching.iter().copied().filter(|&j| self.feed[j].app == *app).collect();
            rows.push((i, indices.len()));
            if self.expanded.contains(app) {
                rows.extend(indices.into_iter().skip(1).map(|j| (j, 1)));
            }
        }
        rows
    }
    fn visible(&self) -> Vec<usize> {
        if self.notices {
            let tabs = self.tabs();
            let filter = if self.tab == 0 { &self.filter } else { tabs.get(self.tab).unwrap_or(&self.filter) };
            return self
                .feed
                .iter()
                .enumerate()
                .filter(|(_, n)| filter.is_empty() || n.app.to_lowercase() == filter.to_lowercase())
                .map(|(i, _)| i)
                .take(self.limit)
                .collect();
        }
        if self.tab >= 3 {
            let keys = if self.tab == 3 { &self.favorites } else { &self.recents };
            return keys.iter().filter_map(|k| self.entries.iter().position(|(id, _)| id == k)).collect();
        }
        let q = self.query.as_deref().unwrap_or("").trim().to_lowercase();
        let mut ids: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(i, (k, n))| {
                (*i < self.configured || !q.is_empty())
                    && (self.tab == 0 || k.starts_with(if self.tab == 1 { "app:" } else { "site:" }))
                    && n.to_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect();
        if !q.is_empty() {
            ids.sort_by_key(|i| {
                let s = &self.entries[*i].1;
                (!s.to_lowercase().starts_with(&q), s.len())
            });
        }
        ids
    }
    fn action(&self, h: u32) -> Option<Hit> {
        self.drawn.borrow().hits.get(h as usize).map(|v| v.1)
    }
    fn activate(&mut self, hit: Hit) -> Effect {
        match hit {
            Hit::Tab(i) => {
                self.tab = i;
                self.scroll = 0.;
                self.query = None;
            }
            Hit::Search => {
                self.tab = 0;
                self.scroll = 0.;
                if !self.enumerated {
                    if let Some((id, post)) = self.source.clone() {
                        self.enumerated = true;
                        let generation = self.generation;
                        std::thread::spawn(move || {
                            let apps = shell_apps::installed().into_iter().map(|a| (format!("app:{}", a.id), a.name)).collect();
                            post(id, Box::new(Reply::Installed(generation, apps)));
                        });
                    }
                }
                self.query = if self.query.is_some() { None } else { Some(String::new()) };
            }
            Hit::Allow => {
                if notifications::request().is_err() {
                    return Effect { tip_now: Some("Vérifie les autorisations de notifications Windows.".into()), ..Effect::none() };
                }
            }
            Hit::Clear | Hit::Action(_) if self.notices => {
                let targets = match hit {
                    Hit::Clear => self.visible(),
                    Hit::Action(i) => self.groups().get(i).map(|&(idx, _)| vec![idx]).unwrap_or_default(),
                    _ => vec![],
                };
                if targets.is_empty() {
                    return Effect::none();
                }
                if hit == Hit::Clear {
                    use windows::{
                        core::{w, HSTRING},
                        Win32::UI::WindowsAndMessaging::*,
                    };
                    let question=format!("Retirer {} notification(s) du centre de notifications Windows ?\nLe filtre et la limite de cette carte s’appliquent, y compris aux groupes repliés.",targets.len());
                    // SAFETY: confirmation sur le fil de la fenêtre avant toute suppression Windows.
                    let answer = unsafe {
                        MessageBoxW(
                            None,
                            &HSTRING::from(question),
                            w!("Hub • Notifications Windows"),
                            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING | MB_TOPMOST,
                        )
                    };
                    if answer != IDYES {
                        return Effect::none();
                    }
                }
                let ids = targets.into_iter().map(|i| (self.feed[i].id, self.feed[i].time)).collect();
                self.refresh(ids);
            }
            Hit::Item(i) | Hit::Action(i) => {
                let Some(&(index, count)) = self.groups().get(i) else { return Effect::none() };
                if self.notices {
                    let n = &self.feed[index];
                    if count > 1 {
                        if self.expanded.contains(&n.app) {
                            self.expanded.retain(|app| *app != n.app)
                        } else {
                            self.expanded.push(n.app.clone())
                        }
                        return Effect::redraw();
                    }
                    return Effect { tip_now: Some(format!("{} — {}", n.title, n.body)), ..Effect::none() };
                }
                let key = &self.entries[index].0;
                let mut e = Effect::redraw();
                let (option, json) = if hit == Hit::Action(i) {
                    ("favorites", launcher::update(&mut self.favorites, key, false))
                } else {
                    if let Some(id) = key.strip_prefix("app:") {
                        if !shell_apps::launch(id) {
                            return Effect { tip_now: Some("Impossible de lancer cette application".into()), ..Effect::none() };
                        }
                        e.close_hub = true;
                    } else {
                        e.open_url = key.strip_prefix("site:").and_then(hub_core::sites::normalize_url);
                    }
                    ("recents", launcher::update(&mut self.recents, key, true))
                };
                e.save = Some(BTreeMap::from([(option.to_owned(), json)]));
                return e;
            }
            _ => {}
        }
        Effect::redraw()
    }
}
impl Live for Collection {
    fn apply(&mut self, w: &WidgetInstance, post: &Post) {
        let get = |k: &str| w.options.get(k).map(String::as_str);
        self.source = Some((w.id.clone(), post.clone()));
        self.tab = 0;
        self.scroll = 0.;
        if self.notices {
            self.filter = get("app").unwrap_or("").trim().into();
            self.limit = get("count").and_then(|s| s.trim().parse::<usize>().ok()).filter(|n| *n > 0).unwrap_or(5).min(20);
            self.important = get("important").unwrap_or("").split(',').map(|s| s.trim().to_lowercase()).collect();
            self.next = 0.;
            return;
        }
        self.favorites = launcher::keys(get("favorites"));
        self.recents = launcher::keys(get("recents"));
        self.entries = hub_core::apps::parse(get("apps")).into_iter().map(|a| (format!("app:{}", a.id), a.name)).collect();
        self.entries.extend(
            hub_core::sites::parse(get("sites"))
                .into_iter()
                .filter_map(|s| Some((format!("site:{}", hub_core::sites::normalize_url(&s.url)?), s.name))),
        );
        self.generation += 1;
        let generation = self.generation;
        self.configured = self.entries.len();
        self.enumerated = false;
        let entries = self.entries.clone();
        let (id, post) = (w.id.clone(), post.clone());
        std::thread::spawn(move || {
            let mut icons = HashMap::new();
            for (k, _) in entries {
                let image = if let Some(app) = k.strip_prefix("app:") {
                    launcher_icon(app).or_else(|| app_icon(app))
                } else {
                    k.strip_prefix("site:")
                        .and_then(|url| url.split_once("://"))
                        .and_then(|(scheme, rest)| fetch_image(&format!("{scheme}://{}/favicon.ico", rest.split('/').next()?), 64))
                };
                icons.insert(k, image.map(Image::fitted_icon));
            }
            post(id, Box::new(Reply::Icons(generation, icons)));
        });
    }
    fn resume(&mut self, _: &WidgetInstance, _: &Post) {
        if self.notices && !self.pending {
            self.refresh(vec![])
        }
    }
    fn pause(&mut self) -> Option<BTreeMap<String, String>> {
        if self.notices {
            self.generation += 1;
            self.feed.clear();
            self.expanded.clear();
            self.pressed = None;
            self.next = 0.;
            self.pending = false;
            self.tab = 0;
        }
        self.query = None;
        self.scroll = 0.;
        None
    }
    fn ticks(&self) -> bool {
        self.notices
    }
    fn tick(&mut self, _: &WidgetInstance, _: &Post, now: f64) -> Effect {
        if self.notices && self.pressed.is_none() && !self.pending && now >= self.next {
            self.next = now + 5000.;
            self.refresh(vec![])
        }
        Effect::none()
    }
    fn message(&mut self, m: Payload, _: f64, _: bool) -> Effect {
        let Ok(b) = m.downcast::<Reply>() else { return Effect::none() };
        match *b {
            Reply::Installed(g, apps) if g == self.generation => {
                let mut known: std::collections::HashSet<_> = self.entries.iter().map(|(key, _)| key.clone()).collect();
                self.entries.extend(apps.into_iter().filter(|(key, _)| known.insert(key.clone())));
                self.pressed = None;
            }
            Reply::Icons(g, icons) if g == self.generation => {
                if !self.notices {
                    self.icons.clear();
                }
                self.icons.extend(icons.into_iter().map(|(k, img)| (k, Picture::new(img))));
            }
            Reply::Feed(g, result) if g == self.generation => {
                self.pending = false;
                self.pressed = None;
                let selected = self.tabs().get(self.tab).cloned();
                self.allow = matches!(result, Ok(None));
                self.feed.clear();
                self.status = match result {
                    Ok(Some(list)) => {
                        self.feed = list;
                        self.icons.retain(|id, _| self.feed.iter().any(|n| n.app_id == *id));
                        self.feed.sort_by_key(|n| !self.important.contains(&n.app.to_lowercase()));
                        "Aucune notification".into()
                    }
                    Ok(None) => "Autorise l’accès aux notifications".into(),
                    Err(e) => e,
                };
                self.tab = self.tabs().iter().position(|name| Some(name) == selected.as_ref()).unwrap_or(0);
            }
            _ => return Effect::none(),
        }
        Effect::redraw()
    }
    fn upload(&mut self, g: &Gpu) -> Result<()> {
        self.icons.values_mut().try_for_each(|i| i.upload(g))
    }
    fn release(&mut self) {
        for p in self.icons.values_mut() {
            p.bitmap = None
        }
    }
    fn draw(&self, g: &Gpu, c: &CardView, r: Rect, _: f64) -> Result<()> {
        let groups = self.groups();
        let indices: Vec<_> = groups.iter().map(|&(i, _)| i).collect();
        let labels: Vec<_> = if self.notices {
            groups
                .iter()
                .map(|&(i, count)| {
                    let app = &self.feed[i].app;
                    if count > 1 {
                        format!("{}  ·  {}  {}", app, count, if self.expanded.contains(app) { "⌃" } else { "⌄" })
                    } else {
                        app.clone()
                    }
                })
                .collect()
        } else {
            vec![]
        };
        let ages: Vec<_> = if self.notices { indices.iter().map(|i| age(self.feed[*i].time)).collect() } else { vec![] };
        let items: Vec<_> = indices
            .iter()
            .enumerate()
            .map(|(j, &i)| {
                if self.notices {
                    let n = &self.feed[i];
                    Item {
                        name: &labels[j],
                        app_id: &n.app_id,
                        detail: &n.title,
                        age: &ages[j],
                        icon: self.icons.get(&n.app_id).and_then(|p| p.bitmap.as_ref()),
                        marked: false,
                    }
                } else {
                    let (k, name) = &self.entries[i];
                    Item {
                        name,
                        app_id: k,
                        detail: "",
                        age: "",
                        icon: self.icons.get(k).and_then(|p| p.bitmap.as_ref()),
                        marked: self.favorites.contains(k),
                    }
                }
            })
            .collect();
        let status = if self.notices {
            if self.status.is_empty() {
                "Chargement…"
            } else {
                &self.status
            }
        } else if self.entries.is_empty() {
            "Ajoute des éléments dans Réglages"
        } else {
            "Aucun élément"
        };
        *self.drawn.borrow_mut() = collection::draw(
            g,
            r,
            &View {
                styles: &c.text_styles,
                notices: self.notices,
                tabs: &self.tabs(),
                active: self.tab,
                items: &items,
                hover: self.hover,
                scroll: self.scroll,
                status,
                allow: self.allow,
                search: self.query.as_deref(),
            },
        )?;
        Ok(())
    }
    fn hit(&self, p: Point) -> Option<u32> {
        self.drawn.borrow().hits.iter().position(|(r, _)| r.contains(p)).map(|i| i as u32)
    }
    fn hover(&mut self, h: Option<u32>, _: Point, _: &Ctx) -> bool {
        let prev = self.hover;
        self.hover = h.and_then(|i| self.action(i));
        prev != self.hover
    }
    fn press(&mut self, h: u32, _: Point, _: &Ctx) -> Effect {
        self.pressed = self.action(h);
        Effect::none()
    }
    fn release_press(&mut self, h: u32, inside: bool, _: Point, _: &Ctx) -> Effect {
        let pressed = self.pressed.take();
        if let Some(hit) = self.action(h).filter(|hit| inside && pressed == Some(*hit)) {
            self.activate(hit)
        } else {
            Effect::none()
        }
    }
    fn wheel(&mut self, _: Point, delta: i32, _: &Ctx) -> Effect {
        self.scroll = (self.scroll - delta as f64 * 0.4).clamp(0., self.drawn.borrow().max_scroll);
        Effect::redraw()
    }
    fn has_focus(&self) -> bool {
        self.query.is_some()
    }
    fn blur(&mut self) -> Effect {
        self.query = None;
        Effect::redraw()
    }
    fn char(&mut self, c: char, _: &Ctx) -> Effect {
        if let Some(q) = &mut self.query {
            if !c.is_control() && q.len() < 128 {
                q.push(c);
                self.scroll = 0.;
            }
        }
        Effect::redraw()
    }
    fn key(&mut self, vk: u16, ctrl: bool, _: bool, _: &Ctx) -> Option<Effect> {
        if ctrl && vk == 70 && self.query.is_none() {
            return Some(self.activate(Hit::Search));
        }
        let q = self.query.as_mut()?;
        match vk {
            8 => {
                q.pop();
            }
            13 => return Some(self.activate(Hit::Item(0))),
            27 => self.query = None,
            _ => return None,
        }
        Some(Effect::redraw())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn launcher_filters() {
        let mut c = Collection {
            configured: 3,
            entries: vec![("site:a".into(), "Atlas".into()), ("app:b".into(), "Lac".into()), ("app:c".into(), "Atelier".into())],
            ..Default::default()
        };
        c.activate(Hit::Tab(1));
        assert_eq!(c.visible(), [1, 2]);
        c.activate(Hit::Action(1));
        c.activate(Hit::Tab(3));
        assert_eq!(c.visible(), [2]);
        c.activate(Hit::Search);
        c.query = Some("LA".into());
        assert_eq!(c.visible(), [1, 0]);
        assert!(c.has_focus());
        c.blur();
        assert!(!c.has_focus());
    }
    #[test]
    fn notifications_filtered() {
        let mut c = Collection::notifications();
        c.limit = 2;
        c.feed = ["Atlas", "Lac", "Atlas"]
            .into_iter()
            .enumerate()
            .map(|(i, a)| Notice { id: i as u32, app: a.into(), app_id: String::new(), title: String::new(), body: String::new(), time: 0 })
            .collect();
        assert_eq!(c.visible(), [0, 1]);
        c.activate(Hit::Tab(1));
        assert_eq!(c.visible(), [0, 2]);
        assert_eq!(c.groups(), [(0, 2)]);
        c.activate(Hit::Item(0));
        assert_eq!(c.groups(), [(0, 2), (2, 1)]);
        c.filter = "lac".into();
        c.tab = 0;
        assert_eq!(c.visible(), [1]);
        assert!(c.tabs().is_empty());
    }
    #[test]
    fn stale_feed_ignored() {
        let mut c = Collection::notifications();
        c.pause();
        c.message(Box::new(Reply::Feed(0, Ok(None))), 0., false);
        assert!(!c.allow);
    }
}
