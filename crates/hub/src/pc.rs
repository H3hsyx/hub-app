//! Widget Mon PC branché dans le hub : relevé toutes les 2 s, hub ouvert seulement (capteurs libérés hub fermé).

use crate::live::{Live, Post};
use crate::view::CardView;
use hub_core::pc::{self as logic, level, OK};
use hub_core::primitives::Rect;
use hub_core::WidgetInstance;
use hub_render::Gpu;
use hub_sys::pc::Sensors;
use std::collections::BTreeMap;
use windows::core::Result;

/// Dernière valeur affichée d'une mesure.
#[derive(Default)]
struct Shown {
    value: String,
    unit: &'static str,
    sub: String,
    color: Option<hub_core::color::Color>,
    max: f64,
    threshold: f64,
    gauge: Option<f64>,
}

#[derive(Default)]
pub struct Pc {
    mode: Option<String>,
    shown: Vec<&'static str>,
    drive: String,
    sensors: Option<Sensors>,
    times: (u64, u64, u64),
    history: BTreeMap<&'static str, Vec<f64>>,
    values: BTreeMap<&'static str, Shown>,
    last: f64,
}

impl Pc {
    fn push(&mut self, key: &'static str, sample: f64) {
        let h = self.history.entry(key).or_default();
        h.push(sample);
        if h.len() > logic::HISTORY {
            h.remove(0);
        }
    }

    /// `limits` : (alerte, critique, seuil de tendance)
    fn show(&mut self, key: &'static str, sample: f64, unit: &'static str, sub: String, limits: (f64, f64, f64)) {
        let (warn, crit, threshold) = limits;
        self.push(key, sample);
        let color = Some(level(sample, warn, crit));
        let gauge = (unit == "%" || unit == "°C").then_some(sample / 100.0);
        self.values.insert(key, Shown { value: format!("{sample:.0}"), unit, sub, color, max: 100.0, threshold, gauge });
    }

    fn unavailable(&mut self, key: &'static str) {
        self.values.insert(key, Shown { value: "—".into(), sub: "Indisponible sur ce PC".into(), max: 1.0, ..Default::default() });
        self.history.remove(key);
    }

    fn refresh(&mut self) {
        let Some(s) = self.sensors.as_ref() else { return };
        s.collect();
        let (gpu, temp, net) = (s.gpu_percent(), s.temperature_c(), s.network());
        for key in self.shown.clone() {
            match key {
                "cpu" => {
                    let now = hub_sys::pc::system_times();
                    let (a, b) = (self.times, now);
                    let pct = logic::cpu_percent(a.0, a.1, a.2, b.0, b.1, b.2);
                    self.times = now;
                    self.show("cpu", pct, "%", String::new(), (60.0, 85.0, 4.0));
                }
                "ram" => {
                    let (pct, used, total) = hub_sys::pc::memory();
                    let sub =
                        if total > 0.0 { format!("{} / {:.0} Go", format!("{used:.1}").replace('.', ","), total) } else { String::new() };
                    self.show("ram", pct, "%", sub, (70.0, 88.0, 3.0));
                }
                "gpu" => match gpu {
                    Some(g) => self.show("gpu", g, "%", "Utilisation 3D".into(), (70.0, 90.0, 4.0)),
                    None => self.unavailable("gpu"),
                },
                "temp" => match temp {
                    Some(c) => self.show("temp", c, "°C", "Zones thermiques".into(), (70.0, 85.0, 2.0)),
                    None => self.unavailable("temp"),
                },
                "disk" => {
                    let (pct, free) = hub_sys::pc::disk(&self.drive);
                    let sub = format!("{} · {free:.0} Go libres", self.drive.trim_end_matches('\\'));
                    self.show("disk", pct, "%", sub, (80.0, 92.0, 1.0));
                }
                _ => match net {
                    Some((down, up)) => {
                        self.push("net", down);
                        let (v, u) = logic::rate(down);
                        let (uv, uu) = logic::rate(up);
                        let max = self.history.get("net").map_or(0.0, |h| h.iter().fold(0.0, |m: f64, x| m.max(*x))) * 1.15;
                        self.values.insert(
                            "net",
                            Shown {
                                value: v,
                                unit: u,
                                sub: format!("↓ réception · ↑ {uv} {uu}"),
                                color: Some(OK),
                                max: max.max(100_000.0),
                                threshold: 0.0,
                                gauge: None,
                            },
                        );
                    }
                    None => self.unavailable("net"),
                },
            }
        }
    }
}

impl Live for Pc {
    fn apply(&mut self, w: &WidgetInstance, _: &Post) {
        let get = |k: &str| w.options.get(k).map(String::as_str);
        self.mode = get("mode").map(String::from);
        self.shown = logic::parse_shown(get("shown"));
        self.drive = get("drive").map(str::trim).filter(|d| !d.is_empty()).unwrap_or(r"C:\").to_owned();
        self.values.clear();
        self.refresh();
    }

    fn resume(&mut self, _: &WidgetInstance, _: &Post) {
        self.sensors = Some(Sensors::new());
        self.times = hub_sys::pc::system_times();
        self.last = f64::MIN;
        self.refresh();
    }

    fn pause(&mut self) -> Option<BTreeMap<String, String>> {
        self.sensors = None; // aucun travail hub fermé
        None
    }

    fn ticks(&self) -> bool {
        true
    }

    fn tick(&mut self, _: &WidgetInstance, _: &Post, now: f64) -> crate::live::Effect {
        if now - self.last < logic::REFRESH_MS - 100.0 {
            return crate::live::Effect::none();
        }
        self.last = now;
        self.refresh();
        crate::live::Effect::redraw()
    }

    fn draw(&self, gpu: &Gpu, c: &CardView, content: Rect, _: f64) -> Result<()> {
        let empty: Vec<f64> = Vec::new();
        let stats: Vec<hub_render::pc::Stat> = self
            .shown
            .iter()
            .map(|k| {
                let s = self.values.get(k);
                let history = self.history.get(k).unwrap_or(&empty);
                hub_render::pc::Stat {
                    key: k,
                    value: s.map_or("—", |s| s.value.as_str()),
                    unit: s.map_or("", |s| s.unit),
                    sub: s.map_or("", |s| s.sub.as_str()),
                    trend: s.filter(|s| s.threshold > 0.0).map_or(0, |s| logic::trend(history, s.threshold)),
                    history,
                    max: s.map_or(1.0, |s| s.max),
                    color: s.and_then(|s| s.color).unwrap_or(OK),
                    gauge: s.and_then(|s| s.gauge),
                }
            })
            .collect();
        let compact = c.shape.size == hub_core::shape::WidgetSizeClass::Compact;
        let v = hub_render::pc::View {
            styles: &c.text_styles,
            shape: c.shape,
            mode: logic::mode(self.mode.as_deref(), compact),
            stats: &stats,
        };
        hub_render::pc::draw(gpu, content, &v)
    }
}
