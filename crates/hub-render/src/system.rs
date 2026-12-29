//! Widget Volume et système (`SystemWidget.cs`) : volume de la sortie par défaut, nom de la sortie (clic : sorties de
//! Windows), débit Internet, boutons verrouiller / veille / capture d'écran.
//! En verre fumé, disposition de la planche 09 : débits dans l'en-tête, boutons ronds à droite de la sortie.

use crate::gpu::Gpu;
use crate::icons::draw_icon;
use crate::progress::{draw_progress, Progress};
use crate::spotify::glass_button;
use crate::widgets::{draw_header, header_height, Part, Run, HEADER_PART};
use hub_core::color::Color;
use hub_core::layout::TextStyle as UserStyle;
use hub_core::primitives::{rect, Rect};
use hub_core::text_style::{weight, TextDefaults};
use std::collections::BTreeMap;
use windows::core::Result;

pub const PARTS: [Part; 3] = [
    HEADER_PART,
    Part { id: "labels", label: "Libellés", defaults: TextDefaults { size: 12.0, weight: weight::NORMAL, opacity: 0.8, upper: false } },
    Part { id: "values", label: "Valeurs", defaults: TextDefaults { size: 12.0, weight: weight::SEMI_BOLD, opacity: 1.0, upper: false } },
];

pub const MUTE: u32 = 0;
pub const SLIDER: u32 = 1;
pub const DEVICE: u32 = 2;
pub const LOCK: u32 = 3;
pub const SLEEP: u32 = 4;
pub const SHOT: u32 = 5;
pub const TIPS: [&str; 6] =
    ["Couper / remettre le son", "Volume", "Changer de sortie audio", "Verrouiller", "Mettre en veille", "Capture d'écran"];

pub struct View<'a> {
    pub styles: &'a BTreeMap<String, UserStyle>,
    /// 0-1 ; `None` sans sortie audio (commandes grisées)
    pub volume: Option<f64>,
    pub muted: bool,
    pub device: &'a str,
    pub down: &'a str,
    pub up: &'a str,
    pub hover: Option<u32>,
    pub scale: [f64; 6],
    pub advanced: bool,
}

/// « ↓ 10 Ko/s » : flèche en libellé, débit en valeur ; renvoie la largeur.
fn stat(gpu: &Gpu, styles: &BTreeMap<String, UserStyle>, arrow: &str, value: &str, x: f64, y: f64, draw: bool) -> Result<f64> {
    let a = Run::new(&PARTS[1], styles, &format!("{arrow} "));
    let v = Run::new(&PARTS[2], styles, value);
    let (aw, _) = a.size()?;
    let (vw, _) = v.size()?;
    if draw {
        a.draw(gpu, x, y)?;
        v.draw(gpu, x + aw, y)?;
    }
    Ok(aw + vw)
}

pub fn draw(gpu: &Gpu, content: Rect, v: &View) -> Result<Vec<(Rect, u32)>> {
    let smoked = crate::smoked::active();
    let mut hits = Vec::new();
    let (x, w) = (content.x, content.width);
    draw_header(gpu, x, content.y, v.styles, "Système", "volume", Color::rgb(0x6B, 0x5B, 0xE6), None)?;
    let hh = header_height(v.styles);
    let vh = Run::new(&PARTS[2], v.styles, "0").size()?.1;
    if smoked {
        // débits alignés à droite de l'en-tête
        let y = content.y + (hh - 10.0 - vh) / 2.0;
        let uw = stat(gpu, v.styles, "↑", v.up, 0.0, 0.0, false)?;
        let dw = stat(gpu, v.styles, "↓", v.down, 0.0, 0.0, false)?;
        stat(gpu, v.styles, "↑", v.up, content.right() - uw, y, true)?;
        stat(gpu, v.styles, "↓", v.down, content.right() - uw - 16.0 - dw, y, true)?;
    }
    let enabled = v.volume.is_some();
    let dim = if enabled { 1.0 } else { 0.45 };

    // volume : bouton muet, curseur, valeur (38 de large, à droite)
    let extra = if smoked { (content.height - hh - 80.).clamp(0., 36.) } else { 0. };
    let mut y = content.y + hh + 2.0 + extra * 0.32 + if smoked { ((content.height - hh - 118.) * 0.42).max(0.) } else { 0. };
    let mute = rect(x, y, 32.0, 32.0);
    let icon = if v.muted { "mute" } else { "volume" };
    if smoked {
        // icône seule, sans bouton (planche 09) ; le survol l'éclaire
        let o = if v.hover == Some(MUTE) { 1.0 } else { 0.85 } * dim;
        crate::spotify::with_opacity(gpu, o, || draw_icon(gpu, icon, mute.x + 4.0, mute.y + 6.0, 20.0, None))?;
    } else {
        glass_button(gpu, mute, false, v.hover == Some(MUTE), dim, v.scale[MUTE as usize], || {
            draw_icon(gpu, icon, mute.x + 9.0, mute.y + 9.0, 14.0, None)
        })?;
    }
    let value = Run::new(&PARTS[2], v.styles, &v.volume.map_or("—".into(), |f| format!("{:.0} %", f * 100.0)));
    let (tw, th) = value.size()?;
    value.draw(gpu, content.right() - tw, y + (32.0 - th) / 2.0)?;
    let bar = rect(mute.right() + 4.0, y + 9.0, (w - 32.0 - 38.0 - 8.0).max(0.0), 14.0);
    crate::spotify::with_opacity(gpu, dim, || {
        draw_progress(
            gpu,
            bar,
            &Progress { progress: v.volume.unwrap_or(0.0), accent: None, advanced: v.advanced, seek_hover: v.hover == Some(SLIDER) },
        )
    })?;
    if enabled {
        hits.push((mute, MUTE));
        hits.push((rect(bar.x, y, bar.width, 32.0), SLIDER));
    }
    y += 32.0 + 4.0 + extra * 0.42;

    // sortie audio (clic : sorties de Windows) ; en verre fumé, boutons ronds à sa droite
    let device = Run::glass(&PARTS[1], v.styles, if v.device.is_empty() { "Aucune sortie audio" } else { v.device }, 13.5);
    let diameter = ((w - 100.) / 3.).clamp(28., 36. + extra.min(6.));
    let gap = if w < 240. { 6. } else { 10. };
    let buttons_w = if smoked { 3.0 * diameter + 2.0 * gap } else { 0.0 };
    let row_h = if smoked { diameter + 4. } else { device.size()?.1.max(16.0) };
    let stack = smoked && content.bottom() - y > 100.;
    let name_w = if stack { w - 22. } else { (w - buttons_w - (if smoked { 16.0 } else { 0.0 }) - 18.0).max(0.0) };
    let (dw, dh) = device.size()?;
    let shown_w = dw.min(name_w);
    device.draw_in(gpu, x, y + (row_h - dh) / 2.0, Some(name_w))?;
    let chevron_x = if smoked { x + shown_w + 8.0 } else { x + w - 12.0 };
    draw_icon(
        gpu,
        "chevronRight",
        chevron_x,
        y + (row_h - 12.0) / 2.0,
        12.0,
        Some(if smoked { Color::WHITE } else { Color::rgb(0x80, 0x80, 0x80) }),
    )?;
    hits.push((rect(x, y, if smoked { shown_w + 22.0 } else { w }, row_h), DEVICE));
    let actions = [(LOCK, "lock"), (SLEEP, "moon"), (SHOT, "camera")];
    if smoked {
        let mut bx = if stack {
            y += row_h + 6.;
            x + (w - buttons_w) / 2.
        } else {
            content.right() - buttons_w
        };
        for (id, icon) in actions {
            let b = rect(bx, y + (row_h - diameter) / 2.0, diameter, diameter);
            glass_button(gpu, b, false, v.hover == Some(id), 1.0, v.scale[id as usize], || {
                draw_icon(gpu, icon, b.x + diameter * 0.25, b.y + diameter * 0.25, diameter * 0.5, None)
            })?;
            hits.push((b, id));
            bx += diameter + gap;
        }
        return Ok(hits);
    }
    y += row_h + 8.0;

    // disposition d'origine : débits sur deux colonnes, puis les trois boutons centrés
    stat(gpu, v.styles, "↓", v.down, x, y, true)?;
    stat(gpu, v.styles, "↑", v.up, x + w / 2.0, y, true)?;
    y += vh + 8.0;
    let mut bx = x + (w - 3.0 * 32.0) / 2.0;
    for (id, icon) in actions {
        let b = rect(bx, y, 32.0, 32.0);
        glass_button(gpu, b, false, v.hover == Some(id), 1.0, v.scale[id as usize], || {
            draw_icon(gpu, icon, b.x + 9.0, b.y + 9.0, 14.0, None)
        })?;
        hits.push((b, id));
        bx += 32.0;
    }
    Ok(hits)
}
