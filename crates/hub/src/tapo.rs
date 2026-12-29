//! Pont local L900. Une session hors du fil graphique, limitée à l'ouverture du hub.
use crate::{
    live::{Ctx, Effect, Live, Payload, Post},
    view::CardView,
};
use hub_core::{
    primitives::{Point, Rect},
    WidgetInstance,
};
use hub_render::{
    tapo::{self as ui, State},
    Gpu,
};
use std::{
    cell::RefCell,
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
};
type Reply = Result<State, &'static str>;
const SETUP: &str = "Lance Configurer-Tapo.ps1";
const OFFLINE: &str = "Ruban inaccessible";
static NEXT: AtomicU64 = AtomicU64::new(1);

fn parse(line: &str) -> Reply {
    let fields: Vec<_> = line.split_whitespace().collect();
    match fields.as_slice() {
        ["ok", on, b, h, s] if matches!(*on, "0" | "1") => {
            let state = State {
                on: *on == "1",
                level: b.parse().map_err(|_| OFFLINE)?,
                hue: h.parse().map_err(|_| OFFLINE)?,
                saturation: s.parse().map_err(|_| OFFLINE)?,
            };
            if state.level > 100 || state.hue > 360 || state.saturation > 100 {
                return Err(OFFLINE);
            }
            Ok(state)
        }
        ["offline", _, "UnsupportedEncryptionError"] => Err("Chiffrement Tapo incompatible"),
        ["auth"] => Err("Compte TP-Link refusé"),
        ["model"] => Err("Modèle incompatible"),
        ["setup"] => Err(SETUP),
        _ => Err(OFFLINE),
    }
}

fn session(rx: mpsc::Receiver<String>, reply: impl Fn(Reply)) -> Result<(), &'static str> {
    let root = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(SETUP)?).join("Hub-Tapo");
    let data = std::fs::read_to_string(root.join("chambre.dat")).map_err(|_| SETUP)?;
    let login = hub_core::secret::unprotect(Some(data.trim()));
    if login.lines().count() != 3 {
        return Err(SETUP);
    }
    let mut child = Command::new(root.join("venv/Scripts/python.exe"))
        .args(["-I", "-u", "-c", include_str!("tapo.py")])
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| SETUP)?;
    let run = (|| {
        let mut input = child.stdin.take().ok_or(SETUP)?;
        let mut out = BufReader::new(child.stdout.take().ok_or(SETUP)?);
        writeln!(input, "{login}").map_err(|_| SETUP)?;
        drop(login);
        for cmd in rx {
            writeln!(input, "{cmd}").map_err(|_| OFFLINE)?;
            let mut line = String::new();
            out.read_line(&mut line).map_err(|_| OFFLINE)?;
            let state = parse(&line)?;
            reply(Ok(state));
        }
        Ok(())
    })();
    let _ = child.kill();
    let _ = child.wait();
    run
}
fn load_scenes(options: &std::collections::BTreeMap<String, String>) -> ui::Scenes {
    let mut scenes = ui::SCENES;
    for (i, scene) in scenes.iter_mut().enumerate() {
        if let Some(value) = options.get(&format!("tapoScene{i}")) {
            let mut fields = value.split_whitespace();
            if let (Some(h @ 0..=359), Some(s @ 0..=100), Some(v @ 1..=100), None) = (
                fields.next().and_then(|v| v.parse().ok()),
                fields.next().and_then(|v| v.parse().ok()),
                fields.next().and_then(|v| v.parse().ok()),
                fields.next(),
            ) {
                *scene = (scene.0, h, s, v);
            }
        }
    }
    scenes
}
fn draft(scenes: &ui::Scenes, i: usize) -> ui::Mode {
    let (_, hue, saturation, level) = scenes[i];
    ui::Mode::Edit(i, State { on: true, hue, saturation, level })
}
fn action(id: u32, state: State, scenes: &ui::Scenes) -> Option<String> {
    match id {
        ui::POWER => Some(if state.on { "off" } else { "on" }.into()),
        ui::WHITE => Some(format!("hsv 0 0 {}", state.level.max(1))),
        n if n >= ui::SCENE => scenes.get((n - ui::SCENE) as usize).map(|(_, h, s, b)| format!("hsv {h} {s} {b}")),
        n if n >= ui::COLOR => ui::COLORS.get((n - ui::COLOR) as usize).map(|(_, h, s, _)| format!("hsv {h} {s} {}", state.level.max(1))),
        _ => None,
    }
}
#[derive(Default)]
pub struct Strip {
    id: String,
    post: Option<Post>,
    generation: u64,
    tx: Option<mpsc::Sender<String>>,
    state: Option<State>,
    status: &'static str,
    busy: bool,
    age: u8,
    preview: Option<u8>,
    scenes: ui::Scenes,
    mode: ui::Mode,
    hits: RefCell<Vec<(Rect, u32)>>,
}
impl Strip {
    fn edit_action(&mut self, h: u32) -> Effect {
        match (self.mode, h) {
            (ui::Mode::Normal, ui::EDIT) => self.mode = ui::Mode::Choose,
            (_, ui::EDIT) => self.mode = ui::Mode::Normal,
            (ui::Mode::Choose, n) if (ui::SCENE..ui::SCENE + 3).contains(&n) => self.mode = draft(&self.scenes, (n - ui::SCENE) as usize),
            (ui::Mode::Edit(i, _), ui::RESET) => self.mode = draft(&ui::SCENES, i),
            (ui::Mode::Edit(i, s), ui::SAVE) => {
                self.scenes[i] = (ui::SCENES[i].0, s.hue, s.saturation, s.level);
                self.mode = ui::Mode::Normal;
                let entry = (format!("tapoScene{i}"), format!("{} {} {}", s.hue, s.saturation, s.level));
                return Effect {
                    save: Some([entry].into()),
                    tip_now: Some(format!("{} : ambiance enregistrée", ui::SCENES[i].0)),
                    ..Effect::redraw()
                };
            }
            _ => {}
        }
        Effect::redraw()
    }
    fn connect(&mut self) {
        let Some(post) = self.post.clone() else { return };
        let id = self.id.clone();
        let generation = NEXT.fetch_add(1, Ordering::Relaxed);
        self.generation = generation;
        self.state = None;
        self.preview = None;
        let (tx, rx) = mpsc::channel();
        self.tx = Some(tx);
        self.send("read".into());
        std::thread::spawn(move || {
            let reply = |r: Reply| post(id.clone(), Box::new((generation, r)));
            if let Err(err) = session(rx, reply) {
                reply(Err(err));
            }
        });
    }
    fn send(&mut self, cmd: String) {
        self.age = 0;
        self.busy = self.tx.as_ref().is_some_and(|tx| tx.send(cmd).is_ok());
        if !self.busy {
            self.status = OFFLINE;
            self.state = None;
        }
    }
    fn level(&self, p: Point) -> Option<u8> {
        let b = self.hits.borrow().iter().find(|(_, id)| *id == ui::LEVEL)?.0;
        Some((((p.x - b.x) / b.width) * 100.).round().clamp(1., 100.) as u8)
    }
}
impl Live for Strip {
    fn resume(&mut self, w: &WidgetInstance, post: &Post) {
        self.scenes = load_scenes(&w.options);
        self.id = w.id.clone();
        self.post = Some(post.clone());
        self.connect();
    }
    fn pause(&mut self) -> Option<std::collections::BTreeMap<String, String>> {
        self.mode = ui::Mode::Normal;
        self.tx = None;
        self.generation = 0;
        self.busy = false;
        self.state = None;
        self.preview = None;
        None
    }
    fn ticks(&self) -> bool {
        self.tx.is_some()
    }
    fn tick(&mut self, _: &WidgetInstance, _: &Post, _: f64) -> Effect {
        self.age = self.age.saturating_add(1);
        if self.busy && self.age >= 20 {
            self.pause();
            self.status = OFFLINE;
            return Effect::redraw();
        }
        if matches!(self.mode, ui::Mode::Normal) && self.age >= 15 && !self.busy && self.preview.is_none() {
            self.send("read".into());
        }
        Effect::none()
    }
    fn message(&mut self, m: Payload, _: f64, _: bool) -> Effect {
        let Ok(data) = m.downcast::<(u64, Reply)>() else { return Effect::none() };
        let (generation, result) = *data;
        if generation != self.generation {
            return Effect::none();
        }
        self.busy = false;
        self.age = 0;
        match result {
            Ok(s) => self.state = Some(s),
            Err(msg) => {
                self.state = None;
                self.status = msg;
                self.tx = None;
            }
        }
        Effect::redraw()
    }
    fn draw(&self, g: &Gpu, _: &CardView, r: Rect, _: f64) -> windows::core::Result<()> {
        let state = self.state.map(|mut s| {
            s.level = self.preview.unwrap_or(s.level);
            s
        });
        *self.hits.borrow_mut() = ui::draw(g, r, state, self.status, self.busy, &self.scenes, self.mode)?;
        Ok(())
    }
    fn hit(&self, p: Point) -> Option<u32> {
        if self.busy {
            return None;
        }
        self.hits.borrow().iter().find(|(b, _)| b.contains(p)).map(|(_, id)| *id)
    }
    fn tip(&self, h: u32) -> Option<String> {
        match h {
            ui::EDIT if matches!(self.mode, ui::Mode::Normal) => Some("Modifier les ambiances".into()),
            ui::RESET => Some("Restaurer les valeurs d’origine".into()),
            ui::SAVE => Some("Enregistrer sans changer la lumière".into()),
            ui::WHITE => Some("Blanc".into()),
            ui::LEVEL => Some("Luminosité".into()),
            ui::POWER => Some("Allumer ou éteindre".into()),
            n if n >= ui::COLOR => ui::COLORS.get((n - ui::COLOR) as usize).map(|v| v.0.to_owned()),
            _ => None,
        }
    }
    fn press(&mut self, h: u32, p: Point, _: &Ctx) -> Effect {
        if let ui::Mode::Edit(_, s) = &mut self.mode {
            if let Some((b, _)) = self.hits.borrow().iter().find(|(_, id)| *id == h) {
                let radius = (b.height * 0.26).min(8.);
                let f = ((p.x - b.x - radius) / (b.width - 2. * radius)).clamp(0., 1.);
                match h {
                    ui::HUE => s.hue = (359. * f).round() as u16,
                    ui::SAT => s.saturation = (100. * f).round() as u8,
                    ui::LEVEL => s.level = (100. * f).round().max(1.) as u8,
                    _ => return Effect::none(),
                }
                return Effect::redraw();
            }
        } else if h == ui::LEVEL {
            self.preview = self.level(p);
            return Effect::redraw();
        }
        Effect::none()
    }
    fn drag(&mut self, h: u32, p: Point, x: &Ctx) -> Effect {
        self.press(h, p, x)
    }
    fn release_press(&mut self, h: u32, inside: bool, p: Point, _: &Ctx) -> Effect {
        self.preview = None;
        if !inside || self.busy {
            return Effect::redraw();
        }
        if h == ui::EDIT || !matches!(self.mode, ui::Mode::Normal) {
            return self.edit_action(h);
        }
        if h == ui::RETRY {
            self.connect()
        } else if let Some(state) = self.state {
            if h == ui::LEVEL {
                if let Some(b) = self.level(p) {
                    self.send(format!("level {b}"));
                }
            } else if let Some(cmd) = action(h, state, &self.scenes) {
                self.send(cmd)
            }
        }
        Effect::redraw()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commands() {
        let state = parse("ok 1 36 221 82").unwrap();
        assert_eq!(action(ui::POWER, state, &ui::SCENES).unwrap(), "off");
        assert_eq!(action(ui::COLOR, state, &ui::SCENES).unwrap(), "hsv 0 100 36");
        assert_eq!(action(ui::SCENE + 2, state, &ui::SCENES).unwrap(), "hsv 16 98 6");
        assert!(parse("ok 1 101 0 0").is_err());
        assert!(parse("auth").is_err());
    }
    #[test]
    fn custom_scene_roundtrip() {
        let mut strip = Strip { scenes: ui::SCENES, ..Default::default() };
        let state = parse("ok 1 36 221 82").unwrap();
        for i in 0..3 {
            strip.edit_action(ui::EDIT);
            strip.edit_action(ui::SCENE + i);
            assert!(matches!(strip.mode, ui::Mode::Edit(..)));
            strip.mode = ui::Mode::Edit(i as usize, state);
            let options = strip.edit_action(ui::SAVE).save.unwrap();
            let scenes = load_scenes(&options);
            assert_eq!(action(ui::SCENE + i, state, &scenes).unwrap(), "hsv 221 82 36");
            strip.mode = draft(&scenes, i as usize);
            strip.edit_action(ui::RESET);
            assert!(strip.edit_action(ui::EDIT).save.is_none());
            assert_eq!(strip.scenes[i as usize], scenes[i as usize]);
        }
        for bad in ["360 100 1", "10 101 10", "0 0 0", "0 0 101", "1 2 3 4"] {
            assert_eq!(load_scenes(&[("tapoScene1".into(), bad.into())].into()), ui::SCENES);
        }
    }
    #[test]
    fn old_session_ignored() {
        let mut w = Strip { generation: 7, ..Default::default() };
        assert!(!w.message(Box::new((6u64, parse("ok 1 98 0 0"))), 0., false).redraw);
        assert!(w.state.is_none());
    }
}
