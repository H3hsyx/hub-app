//! Commandes locales du ruban L900.
use crate::{compact::text, dialog::style, navigation::fill, text::draw_text, Gpu};
use hub_core::{
    color::Color,
    primitives::{rect, Rect},
};
use windows::core::Result;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    pub on: bool,
    pub level: u8,
    pub hue: u16,
    pub saturation: u8,
}
pub const COLORS: [(&str, u16, u8, [u8; 3]); 8] = [
    ("Rouge", 0, 100, [255, 68, 76]),
    ("Ambre", 32, 100, [255, 160, 52]),
    ("Citron", 55, 96, [255, 226, 76]),
    ("Menthe", 152, 90, [46, 231, 154]),
    ("Cyan", 188, 96, [39, 211, 239]),
    ("Bleu", 226, 95, [73, 113, 255]),
    ("Violet", 273, 93, [180, 84, 255]),
    ("Rose", 327, 88, [255, 88, 176]),
];
pub type Scenes = [(&'static str, u16, u8, u8); 3];
pub const SCENES: Scenes = [("Détente", 31, 57, 43), ("Gaming", 266, 94, 85), ("Nuit", 16, 98, 6)];
pub const POWER: u32 = 1;
pub const LEVEL: u32 = 2;
pub const WHITE: u32 = 3;
pub const RETRY: u32 = 4;
pub const COLOR: u32 = 10;
pub const SCENE: u32 = 20;
pub const EDIT: u32 = 5;
pub const SAVE: u32 = 6;
pub const RESET: u32 = 7;
pub const HUE: u32 = 8;
pub const SAT: u32 = 9;

#[derive(Clone, Copy, Default)]
pub enum Mode {
    #[default]
    Normal,
    Choose,
    Edit(usize, State),
}

fn rgb(h: u16, s: u8, v: u8) -> [u8; 4] {
    let val = v as f32 * 2.55;
    let channel = |offset: f32| {
        let k = (offset + h as f32 / 60.) % 6.;
        (val * (1. - s as f32 / 100. * k.min(4. - k).clamp(0., 1.))).round() as u8
    };
    [255, channel(5.), channel(3.), channel(1.)]
}

fn editor(g: &Gpu, r: Rect, index: usize, s: State) -> Result<Vec<(Rect, u32)>> {
    let mut hits = vec![];
    let (x, y, w, h) = (r.x, r.y, r.width, r.height);
    let fs = (w / 22.).min(h / 10.).clamp(9., 15.);
    let top = (h * 0.19).min(35.);
    let bottom = (h * 0.21).min(39.);
    let row = (h - top - bottom) / 3.;
    let d = top * 0.78;
    fill(g, rect(x, y + top * 0.11, d, d), d / 2., rgb(s.hue, s.saturation, s.level))?;
    draw_text(g, SCENES[index].0, &style(fs + 2., 650, Color::WHITE), x + d + 6., y + (top - fs - 3.) / 2., Some(w - d - 8.))?;
    for (i, (id, label, value, max, unit)) in [
        (HUE, "Teinte", s.hue, 359, "°"),
        (SAT, "Saturation", s.saturation as u16, 100, "%"),
        (LEVEL, "Luminosité", s.level as u16, 100, "%"),
    ]
    .into_iter()
    .enumerate()
    {
        let cy = y + top + (i as f64 + 0.5) * row;
        let left = fs * 5.7;
        let right = fs * 3.1;
        let len = w - left - right;
        let start = x + left;
        draw_text(g, label, &style(fs, 500, Color::WHITE), x, cy - fs * 0.6, Some(left))?;
        text(g, &format!("{value}{unit}"), rect(start + len, cy - row / 2., right, row), fs, 550, Color::WHITE)?;
        let radius = (row * 0.26).min(8.);
        let steps = (len / 2.).clamp(12., 128.) as usize;
        let step = len / steps as f64;
        for j in 0..steps {
            let f = j as f64 / (steps - 1) as f64;
            let col = match id {
                HUE => rgb((359. * f) as u16, 90, 100),
                SAT => rgb(s.hue, (100. * f) as u8, 100),
                _ => rgb(s.hue, s.saturation, (100. * f) as u8),
            };
            fill(g, rect(start + j as f64 * step, cy - radius * 0.55, step + 0.6, radius * 1.1), 0., col)?;
        }
        let cx = start + len * value as f64 / max as f64;
        fill(g, rect(cx - radius, cy - radius, 2. * radius, 2. * radius), radius, [255, 255, 255, 255])?;
        hits.push((rect(start - radius, cy - row / 2., len + 2. * radius, row), id));
    }
    let bw = (w - 8.) / 3.;
    for (i, (id, label)) in [(RESET, "Origine"), (EDIT, "Annuler"), (SAVE, "Enregistrer")].into_iter().enumerate() {
        let b = rect(x + i as f64 * (bw + 4.), r.bottom() - bottom, bw, bottom);
        fill(g, b, bottom * 0.44, if id == SAVE { [220, 115, 77, 187] } else { [30, 255, 255, 255] })?;
        text(g, label, b, fs.min(bw / 5.6), 600, Color::WHITE)?;
        hits.push((b, id));
    }
    Ok(hits)
}
pub fn draw(g: &Gpu, r: Rect, state: Option<State>, status: &str, busy: bool, scenes: &Scenes, mode: Mode) -> Result<Vec<(Rect, u32)>> {
    let mut hits = vec![];
    if r.width < 135. || r.height < 95. {
        text(g, "Tapo LED", r, 14., 600, Color::WHITE)?;
        return Ok(hits);
    }
    if let Mode::Edit(i, s) = mode {
        return editor(g, r, i, s);
    }

    let (x, y, w, h) = (r.x, r.y, r.width, r.height);
    if matches!(mode, Mode::Choose) {
        let cancel = rect(r.right() - 64., y, 64., 27.);
        fill(g, cancel, 13., [34, 255, 255, 255])?;
        text(g, "Annuler", cancel, 12., 600, Color::WHITE)?;
        hits.push((cancel, EDIT));
        text(
            g,
            if w < 230. { "Modifier" } else { "Modifier une ambiance" },
            rect(x, y, w - 65., 27.),
            if w < 230. { 12. } else { 15. },
            600,
            Color::WHITE,
        )?;
        let bw = (w - 10.) / 3.;
        let bh = h - 34.;
        let fs = (bw / 4.7).min(bh / 5.).min(16.);
        for (i, (name, hue, sat, v)) in scenes.iter().copied().enumerate() {
            let b = rect(x + (bw + 5.) * i as f64, y + 34., bw, bh);
            fill(g, b, 14., [28, 255, 255, 255])?;
            let d = (bh * 0.32).min(46.);
            fill(g, rect(b.x + (bw - d) / 2., b.y + bh * 0.08, d, d), d / 2., rgb(hue, sat, 100))?;
            text(g, name, rect(b.x, b.y + bh * 0.43, bw, bh * 0.25), fs, 600, Color::WHITE)?;
            text(g, &format!("{v} %"), rect(b.x, b.y + bh * 0.68, bw, bh * 0.25), fs * 0.94, 500, Color::rgb(205, 200, 222))?;
            hits.push((b, SCENE + i as u32));
        }
        return Ok(hits);
    }
    let size = (h * 0.1).clamp(16., 23.).min(if w < 230. { (w - 88.) / 4.8 } else { (w - 136.) / 4.8 });
    draw_text(g, "Ruban LED", &style(size, 650, Color::WHITE), x, y, Some(w - 68.))?;
    let sub = if busy {
        "Connexion…"
    } else if let Some(s) = state {
        if s.on {
            "Tapo  ·  Allumé"
        } else {
            "Tapo  ·  Éteint"
        }
    } else {
        "Tapo L900-10"
    };
    draw_text(g, sub, &style(12., 500, Color::rgb(202, 199, 217)), x, y + size + 4., Some(w - 60.))?;
    let Some(s) = state else {
        text(g, status, rect(x, y + h * 0.35, w, h * 0.29), 14., 500, Color::WHITE)?;
        if !busy {
            let b = rect(x, y + h * 0.70, w, 32_f64.min(h * 0.29));
            fill(g, b, 14., [33, 255, 255, 255])?;
            text(g, "Réessayer", b, 13., 600, Color::WHITE)?;
            hits.push((b, RETRY));
        }
        return Ok(hits);
    };
    let switch = rect(r.right() - 52., y + 4., 52., 30.);
    fill(g, switch, 15., if s.on { [255, 52, 198, 103] } else { [68, 255, 255, 255] })?;
    fill(g, rect(switch.x + if s.on { 25. } else { 3. }, switch.y + 3., 24., 24.), 12., [255, 255, 255, 255])?;
    hits.push((switch, POWER));
    let edit = rect(switch.x - if w >= 230. { 80. } else { 32. }, switch.y, if w >= 230. { 74. } else { 28. }, 30.);
    fill(g, edit, 15., [34, 255, 255, 255])?;
    text(g, if w < 230. { "…" } else { "Modifier" }, edit, 13., 600, Color::WHITE)?;
    hits.push((edit, EDIT));
    let wide = w >= 450.;
    let level = rect(x, y + h * 0.315, w - 53., 30.);
    let frac = s.level as f64 / 100.;
    fill(g, rect(x, level.y + 11., level.width, 8.), 4., [42, 255, 255, 255])?;
    fill(g, rect(x, level.y + 11., level.width * frac, 8.), 4., [235, 252, 238, 216])?;
    fill(g, rect(x + (level.width - 16.) * frac, level.y + 7., 16., 16.), 8., [255, 255, 255, 255])?;
    text(g, &format!("{} %", s.level), rect(level.right() + 2., level.y, 51., 30.), 14., 600, Color::WHITE)?;
    hits.push((level, LEVEL));
    let cell = w / 9.;
    let d = (cell - 5.).min(h * 0.16).clamp(10., 46.);
    for (i, (_, hue, sat, c)) in COLORS.into_iter().chain([("Blanc", 0, 0, [255, 252, 241])]).enumerate() {
        let id = if i == COLORS.len() { WHITE } else { COLOR + i as u32 };
        let b = rect(x + cell * i as f64, y + h * 0.62 - d / 2. - 3., cell, d + 6.);
        let z = rect(b.x + (cell - d) / 2., b.y + 3., d, d);
        if s.saturation == sat && (sat == 0 || s.hue == hue) {
            fill(g, rect(z.x - 2., z.y - 2., d + 4., d + 4.), d / 2. + 2., [255, 255, 255, 255])?;
            fill(g, z, d / 2., [255, 32, 28, 47])?;
            fill(g, rect(z.x + 2., z.y + 2., d - 4., d - 4.), d / 2. - 2., [255, c[0], c[1], c[2]])?;
        } else {
            fill(g, z, d / 2., [255, c[0], c[1], c[2]])?;
        }
        hits.push((b, id));
    }
    let gap = if wide { 12. } else { 6. };
    let width = (w - 2. * gap) / 3.;
    for (i, (name, hue, sat, brightness)) in scenes.iter().enumerate() {
        let ht = (h * 0.19).min(48.);
        let b = rect(x + (width + gap) * i as f64, r.bottom() - ht, width, ht);
        let active = s.on && (*sat == 0 || s.hue == *hue) && s.saturation == *sat && s.level == *brightness;
        fill(g, b, ht * 0.4, if active { [124, 162, 100, 254] } else { [28, 255, 255, 255] })?;
        text(g, name, b, if wide { 16. } else { 13. }, 600, Color::WHITE)?;
        hits.push((b, SCENE + i as u32));
    }
    if busy {
        hits.clear();
    }
    Ok(hits)
}
