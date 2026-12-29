//! Carte Discord, sans accès direct au compte.
use crate::{dialog::style, icons::draw_icon, navigation::fill, smoked::control_panel, text::draw_text, Gpu};
use hub_core::{
    color::Color,
    discord::Guild,
    primitives::{rect, Rect},
};
use windows::core::Result;
pub const OPEN: u32 = 1;
pub const MIC: u32 = 2;
pub const CHANNEL: u32 = 3;

pub struct View<'a> {
    pub guild: Option<&'a Guild>,
    pub status: &'a str,
    pub muted: Option<bool>,
    pub hover: Option<u32>,
    pub offset: usize,
}

pub fn capacity(h: f64) -> usize {
    ((h - 144.) / 40.).floor().max(0.) as usize
}
pub fn draw(g: &Gpu, r: Rect, v: View) -> Result<Vec<(u32, Rect)>> {
    let mut hits = Vec::new();
    let (w, h) = (r.width, r.height);
    if w < 103. || h < 26. {
        return Ok(hits);
    }
    let soft = Color::rgb(202, 204, 217);
    let label = |s: &str, x, y, width, pt, weight, c| draw_text(g, &s.replace(['\n', '\r'], " "), &style(pt, weight, c), x, y, Some(width));
    crate::brands::draw(g, "Discord", 0., 0., 24.)?;
    label("Discord", 31., 2., w - 31., 15., 600, Color::WHITE)?;
    if let Some(server) = v.guild {
        if w >= 236. {
            fill(g, rect(w - 109., 10., 7., 7.), 3.5, [255, 87, 224, 153])?;
            label(&format!("{} en ligne", server.presence_count), w - 95., 4., 95., 12., 500, soft)?;
        }
    }
    if h < 71. {
        return Ok(hits);
    }
    let footer = h - 35.;
    if h >= 143. {
        if let Some(server) = v.guild {
            label(&server.name, 0., 34., w, 18., 600, Color::WHITE)?;
            let names = server.members.iter().take(12).map(|m| m.username.as_str()).collect::<Vec<_>>().join("   ·   ");
            label(if names.is_empty() { "Aucun membre visible" } else { &names }, 0., 60., w, 13., 400, soft)?;
            let n = capacity(h);
            if n > 0 {
                let count = server.channels.len();
                let start = v.offset.min(count.saturating_sub(n));
                let title = if count == 0 {
                    "Aucun salon vocal public".into()
                } else if count > n {
                    format!("SALONS VOCAUX    {}–{} / {}", start + 1, start + n, count)
                } else {
                    "SALONS VOCAUX".into()
                };
                label(&title, 0., 85., w, 11., 600, crate::settings::accent())?;
                for (i, ch) in server.channels.iter().enumerate().skip(start).take(n) {
                    let b = rect(0., 104. + 40. * (i - start) as f64, w, 35.);
                    let id = CHANNEL + i as u32;
                    let people = server.members.iter().filter(|m| m.channel_id.as_ref() == Some(&ch.id)).count();
                    if v.hover == Some(id) {
                        control_panel(g, b, 11.)?;
                    } else {
                        fill(g, b, 11., [14, 255, 255, 255])?;
                    }
                    draw_icon(g, "volume", 11., b.y + 10., 15., Some(soft))?;
                    label(&ch.name, 37., b.y + 8., w - 85., 13., 500, Color::WHITE)?;
                    if people > 0 {
                        label(&people.to_string(), w - 39., b.y + 9., 34., 12., 600, soft)?;
                    }
                    hits.push((id, b));
                }
            }
        } else {
            label(v.status, 0., 39., w, 15., 600, Color::WHITE)?;
            label("Clic droit → Réglages → Identifiant du serveur", 0., 67., w, 12., 400, soft)?;
            if h > 184. {
                label("Le widget public doit être activé sur Discord.", 0., 90., w, 12., 400, soft)?;
            }
        }
    }
    let split = w >= 192.;
    for (id, title, b) in [
        (OPEN, if w >= 259. { "Ouvrir Discord" } else { "Ouvrir" }, rect(0., footer, if split { w * 0.40 } else { w }, 35.)),
        (
            MIC,
            match v.muted {
                Some(true) if w < 259. => "Activer micro",
                Some(false) if w < 259. => "Couper micro",
                None if w < 259. => "Sans micro",
                Some(true) => "Activer micro Windows",
                Some(false) => "Couper micro Windows",
                None => "Micro indisponible",
            },
            rect(w * 0.40 + 8., footer, w * 0.60 - 8., 35.),
        ),
    ] {
        if id == MIC && !split {
            continue;
        }
        control_panel(g, b, 12.)?;
        if v.hover == Some(id) {
            fill(g, b, 12., [22, 255, 255, 255])?;
        }
        let enabled = id != MIC || v.muted.is_some();
        let c = if !enabled {
            soft
        } else if id == MIC && v.muted == Some(true) {
            Color::rgb(255, 172, 174)
        } else {
            Color::WHITE
        };
        let st = style(12., 600, c);
        let tw = crate::text::measure(title, &st)?.0;
        label(title, b.x + ((b.width - tw) / 2.).max(5.), footer + 9., b.width - 10., 12., 600, c)?;
        if enabled {
            hits.push((id, b));
        }
    }
    Ok(hits)
}
