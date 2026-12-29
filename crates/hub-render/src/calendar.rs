//! Widget Calendrier (`CalendarWidget.cs`) : flèches en verre et mois en tête, puis 7 × 7 cases (jours de la semaine
//! et 42 jours) dans un Viewbox ; aujourd'hui sur une pastille bleue, les jours hors du mois pâlis.

use crate::gpu::Gpu;
use crate::icons::draw_icon;
use crate::spotify::{glass_button, with_opacity};
use crate::widgets::{viewbox, Part, Run};
use hub_core::layout::TextStyle as UserStyle;
use hub_core::primitives::{rect, Rect};
use hub_core::text_style::{weight, TextDefaults};
use std::collections::BTreeMap;
use windows::core::Result;

pub const PARTS: [Part; 3] = [
    Part { id: "month", label: "Mois", defaults: TextDefaults { size: 15.0, weight: weight::NORMAL, opacity: 1.0, upper: false } },
    Part {
        id: "weekdays",
        label: "Jours de la semaine",
        defaults: TextDefaults { size: 12.0, weight: weight::NORMAL, opacity: 0.5, upper: false },
    },
    Part { id: "days", label: "Jours", defaults: TextDefaults { size: 12.0, weight: weight::NORMAL, opacity: 1.0, upper: false } },
];

pub const PREV: u32 = 0;
pub const NEXT: u32 = 1;
pub const TODAY: u32 = 2;

pub struct View<'a> {
    pub styles: &'a BTreeMap<String, UserStyle>,
    pub month: &'a str,
    /// 42 jours : numéro, dans le mois, aujourd'hui
    pub days: &'a [(u32, bool, bool)],
    pub hover: Option<u32>,
    pub scale: [f64; 2],
}

const ACCENT: [u8; 3] = [0x3F, 0xA9, 0xF5];

pub fn draw(gpu: &Gpu, content: Rect, v: &View) -> Result<Vec<(Rect, u32)>> {
    let month = Run::new(&PARTS[0], v.styles, v.month);
    let (mw, mh) = month.size()?;
    let row = mh.max(32.0);
    let mut hits = Vec::new();
    let smoked = crate::smoked::active();
    // verre fumé (planche 09) : icône et mois à gauche, flèches rondes à droite, jours abrégés, filet, pastille claire
    let arrows = if smoked {
        [(PREV, "chevronLeft", content.right() - 74.0), (NEXT, "chevronRight", content.right() - 34.0)]
    } else {
        [(PREV, "chevronLeft", content.x), (NEXT, "chevronRight", content.right() - 32.0)]
    };
    let size = if smoked { 34.0 } else { 32.0 };
    for (id, icon, x) in arrows {
        let b = rect(x, content.y + (row - size) / 2.0, size, size);
        glass_button(gpu, b, false, v.hover == Some(id), 1.0, v.scale[id as usize], || {
            draw_icon(gpu, icon, b.x + (size - 14.0) / 2.0, b.y + (size - 14.0) / 2.0, 14.0, None)
        })?;
        hits.push((b, id));
    }
    if smoked {
        let home = rect(content.x, content.y + (row - 32.) / 2., (content.width - 80.).max(0.), 32.);
        if home.width > 24. {
            hits.push((home, TODAY));
            if v.hover == Some(TODAY) {
                crate::smoked::inner_panel(gpu, home, 9.)?;
            }
        }
        draw_icon(gpu, "calendar", content.x + 1., content.y + (row - 20.0) / 2.0, 20.0, None)?;
        let mut m = Run::new(&PARTS[0], v.styles, v.month);
        if v.styles.get("month").and_then(|s| s.bold).is_none() {
            m.r.weight = weight::SEMI_BOLD; // titre de la carte, comme les en-têtes
        }
        m.draw_in(gpu, content.x + 30.0, content.y + (row - mh) / 2.0, Some((content.width - 30.0 - 80.0).max(0.0)))?;
    } else {
        let mid = rect(content.x + 32.0, content.y, (content.width - 64.0).max(0.0), row);
        month.draw_in(gpu, mid.x + ((mid.width - mw) / 2.0).max(0.0), mid.y + (row - mh) / 2.0, Some(mid.width))?;
    }
    // grille uniforme : toutes les cases prennent la taille de la plus grande (26 au moins, rembourrage 3, marge 1)
    let heads = if smoked { ["Lun", "Mar", "Mer", "Jeu", "Ven", "Sam", "Dim"] } else { ["L", "M", "M", "J", "V", "S", "D"] };
    let runs: Vec<Run> = heads
        .iter()
        .map(|h| Run::new(&PARTS[1], v.styles, h))
        .chain(v.days.iter().map(|(d, _, _)| Run::new(&PARTS[2], v.styles, &d.to_string())))
        .collect();
    let (mut cw, mut ch) = (0.0f64, 0.0f64);
    for r in &runs {
        let (w, h) = r.size()?;
        cw = cw.max((w + 6.0).max(26.0) + 2.0);
        ch = ch.max((h + 6.0).max(26.0) + 2.0);
    }
    let area = rect(content.x, content.y + row + 6.0, content.width, (content.height - row - 6.0).max(0.0));
    viewbox(gpu, area, (7.0 * cw, 7.0 * ch), || {
        if smoked {
            // filet sous les jours de la semaine
            // SAFETY: dessin pendant BeginDraw de l'appelant.
            unsafe {
                gpu.dc.FillRectangle(
                    &crate::glass::rf(rect(4.0, ch - 0.5, 7.0 * cw - 8.0, 0.8)),
                    &crate::glass::solid(&gpu.dc, crate::glass::rgba(0x24, 255, 255, 255))?,
                )
            };
        }
        for (i, r) in runs.iter().enumerate() {
            let (col, line) = ((i % 7) as f64, (i / 7) as f64);
            let cell = rect(col * cw + 1.0, line * ch + 1.0, cw - 2.0, ch - 2.0);
            let (opacity, today) = if i < 7 { (1.0, false) } else { (if v.days[i - 7].1 { 1.0 } else { 0.35 }, v.days[i - 7].2) };
            with_opacity(gpu, opacity, || {
                if today && smoked {
                    let d = (cell.width.min(cell.height) - 1.0).max(0.0);
                    let c = rect(cell.x + (cell.width - d) / 2.0, cell.y + (cell.height - d) / 2.0, d, d);
                    // pastille claire, chiffre sombre (planche 09)
                    // SAFETY: dessin pendant BeginDraw de l'appelant.
                    unsafe {
                        let e = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                            point: crate::glass::v2(c.x + d / 2.0, c.y + d / 2.0),
                            radiusX: (d / 2.0) as f32,
                            radiusY: (d / 2.0) as f32,
                        };
                        gpu.dc.FillEllipse(&e, &crate::glass::solid(&gpu.dc, crate::glass::rgba(0xDC, 0xE4, 0xE7, 0xEB))?);
                    }
                    let mut dark = Run::new(&PARTS[2], v.styles, &r.text);
                    dark.r.color = hub_core::color::Color::rgb(0x1B, 0x1D, 0x20);
                    dark.r.weight = dark.r.weight.max(weight::SEMI_BOLD);
                    let (w, h) = dark.size()?;
                    return dark.draw(gpu, cell.x + (cell.width - w) / 2.0, cell.y + (cell.height - h) / 2.0);
                }
                if today {
                    // SAFETY: dessin pendant BeginDraw de l'appelant.
                    unsafe {
                        gpu.dc.FillRoundedRectangle(
                            &crate::glass::rounded(cell, 13.0),
                            &crate::glass::solid(&gpu.dc, crate::glass::rgba(255, ACCENT[0], ACCENT[1], ACCENT[2]))?,
                        )
                    };
                }
                let (w, h) = r.size()?;
                r.draw(gpu, cell.x + (cell.width - w) / 2.0, cell.y + (cell.height - h) / 2.0)
            })?;
        }
        Ok(())
    })?;
    Ok(hits)
}
