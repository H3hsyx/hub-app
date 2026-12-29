//! Widget Sites (`SitesWidget.cs`) : en-tête, puis une grille qui passe à la ligne (colonnes de 64) : tuile 40 × 40
//! avec l'icône du site (26) ou sa première lettre, nom dessous ; défilement avec barre fine si ça dépasse.

use crate::glass::{rf, rgba, rounded, solid};
use crate::gpu::Gpu;
use crate::spotify::{empty_state, empty_state_height, ui};
use crate::text::{draw_text, measure};
use crate::widgets::{draw_header, header_height, Part, Run, HEADER_PART};
use hub_core::color::Color;
use hub_core::layout::TextStyle as UserStyle;
use hub_core::primitives::{rect, Rect};
use hub_core::text_style::{weight, TextDefaults};
use std::collections::BTreeMap;
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::*;

pub const PARTS: [Part; 2] = [
    HEADER_PART,
    Part {
        id: "names",
        label: "Noms des sites",
        defaults: TextDefaults { size: 11.0, weight: weight::NORMAL, opacity: 0.8, upper: false },
    },
];

pub struct Site<'a> {
    pub name: &'a str,
    pub icon: Option<&'a ID2D1Bitmap1>,
}

pub struct View<'a> {
    pub styles: &'a BTreeMap<String, UserStyle>,
    pub sites: &'a [Site<'a>],
    pub scroll: f64,
}

#[derive(Default)]
pub struct Drawn {
    pub hits: Vec<(Rect, usize)>,
    pub max_scroll: f64,
}

pub fn draw(gpu: &Gpu, content: Rect, v: &View) -> Result<Drawn> {
    draw_header(gpu, content.x, content.y, v.styles, "Sites", "globe", Color::rgb(0x14, 0x9C, 0xB8), None)?;
    let top = header_height(v.styles);
    let area = rect(content.x, content.y + top, content.width, (content.height - top).max(0.0));
    let mut d = Drawn::default();
    if v.sites.is_empty() {
        // dans la grille : en haut à gauche, à sa taille
        let (title, hint) = ("Aucun site", "Clic droit › Réglages pour en ajouter");
        let natural =
            measure(title, &ui(14.0, weight::SEMI_BOLD, 1.0))?.0.max(measure(hint, &ui(12.0, weight::NORMAL, 1.0))?.0).max(26.0) + 16.0;
        let w = natural.min(area.width);
        return empty_state(gpu, rect(area.x, area.y, w, empty_state_height(w, title, Some(hint))?), "globe", title, Some(hint), true)
            .map(|_| d);
    }
    let name_h = Run::new(&PARTS[1], v.styles, "Ag").size()?.1;
    if crate::smoked::active() {
        return pills(gpu, area, v, d);
    }
    let (cell_w, cell_h) = (68.0, 2.0 + 40.0 + 4.0 + name_h + 6.0);
    let fit = |w: f64| ((w + 0.01) / cell_w).floor().max(1.0) as usize;
    let rows = |w: f64| v.sites.len().div_ceil(fit(w));
    let mut width = area.width;
    let scrolls = rows(width) as f64 * cell_h > area.height + 0.5;
    if scrolls {
        width -= 6.0; // la barre prend sa place
    }
    let per = fit(width);
    let total = rows(width) as f64 * cell_h;
    d.max_scroll = (total - area.height).max(0.0);
    let scroll = v.scroll.clamp(0.0, d.max_scroll);
    let dc = &gpu.dc;
    // SAFETY: découpe retirée à la fin.
    unsafe { dc.PushAxisAlignedClip(&rf(area), D2D1_ANTIALIAS_MODE_ALIASED) };
    let drawn = (|| -> Result<()> {
        for (i, s) in v.sites.iter().enumerate() {
            let (x, y) = (area.x + (i % per) as f64 * cell_w + 2.0, area.y + (i / per) as f64 * cell_h + 2.0 - scroll);
            if y > area.bottom() || y + cell_h < area.y {
                continue;
            }
            let tile = rect(x + 12.0, y, 40.0, 40.0);
            // SAFETY: dessin pendant BeginDraw de l'appelant.
            unsafe { dc.FillRoundedRectangle(&rounded(tile, 10.0), &solid(dc, rgba(0x1A, 255, 255, 255))?) };
            match s.icon {
                // SAFETY: dessin pendant BeginDraw de l'appelant.
                Some(img) => unsafe {
                    dc.DrawBitmap(
                        img,
                        Some(&rf(rect(tile.x + 7.0, tile.y + 7.0, 26.0, 26.0))),
                        1.0,
                        D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                        None,
                        None,
                    )
                },
                None => {
                    let letter: String = s.name.chars().next().map_or("?".into(), |c| c.to_uppercase().collect());
                    let st = ui(18.0, weight::NORMAL, 1.0);
                    let (w, h) = measure(&letter, &st)?;
                    draw_text(gpu, &letter, &st, tile.x + (40.0 - w) / 2.0, tile.y + (40.0 - h) / 2.0, None)?;
                }
            }
            let name = Run::new(&PARTS[1], v.styles, s.name);
            let nw = name.size()?.0;
            // plus large que la colonne : coupé, collé à gauche (comme un TextBlock centré trop grand)
            let nx = if nw <= 64.0 { x + (64.0 - nw) / 2.0 } else { x };
            // SAFETY: découpe de la colonne retirée juste après.
            unsafe { dc.PushAxisAlignedClip(&rf(rect(x, y, 64.0, cell_h)), D2D1_ANTIALIAS_MODE_ALIASED) };
            let r = name.draw(gpu, nx, tile.bottom() + 4.0);
            // SAFETY: découpe posée ci-dessus.
            unsafe { dc.PopAxisAlignedClip() };
            r?;
            d.hits.push((rect(x, y, 64.0, cell_h - 8.0), i));
        }
        if scrolls {
            let track = rect(area.right() - 6.0 + 1.0, area.y + 2.0, 4.0, area.height - 4.0);
            let thumb_h = (track.height * area.height / total).max(4.0);
            let thumb_y = track.y + (track.height - thumb_h) * scroll / d.max_scroll.max(1.0);
            // SAFETY: dessin pendant BeginDraw de l'appelant.
            unsafe {
                dc.FillRoundedRectangle(&rounded(rect(track.x, thumb_y, 4.0, thumb_h), 2.0), &solid(dc, rgba(255, 0x3A, 0x3A, 0x42))?)
            };
        }
        Ok(())
    })();
    // SAFETY: découpe posée ci-dessus.
    unsafe { dc.PopAxisAlignedClip() };
    drawn?;
    d.hits.retain_mut(|(r, _)| {
        let (y0, y1) = (r.y.max(area.y), r.bottom().min(area.bottom()));
        *r = rect(r.x, y0, r.width, y1 - y0);
        y1 > y0
    });
    Ok(d)
}

/// Verre fumé (planche 09) : une pastille de verre par site (icône à gauche, nom à droite), en colonnes de 140 au moins.
fn pills(gpu: &Gpu, area: Rect, v: &View, mut d: Drawn) -> Result<Drawn> {
    let (gap, pill_h) = (
        8.0,
        if area.height < 140. {
            39.
        } else if area.height >= 205. {
            56.
        } else {
            48.
        },
    );
    let per = (if area.height >= 205. && area.width < 340. { 1 } else { ((area.width + gap) / (125.0 + gap)).floor().max(1.0) as usize })
        .min(v.sites.len().max(1));
    let rows = v.sites.len().div_ceil(per);
    let total = rows as f64 * (pill_h + gap) - gap;
    d.max_scroll = (total - area.height).max(0.0);
    let scroll = v.scroll.clamp(0.0, d.max_scroll);
    let w = (area.width - (per - 1) as f64 * gap) / per as f64;
    let dc = &gpu.dc;
    // SAFETY: découpe retirée à la fin.
    unsafe { dc.PushAxisAlignedClip(&rf(area), D2D1_ANTIALIAS_MODE_ALIASED) };
    let drawn = (|| -> Result<()> {
        for (i, s) in v.sites.iter().enumerate() {
            let p = rect(
                area.x + (i % per) as f64 * (w + gap),
                area.y + ((area.height - total) * 0.5).max(0.) + (i / per) as f64 * (pill_h + gap) - scroll,
                w,
                pill_h,
            );
            if p.y > area.bottom() || p.bottom() < area.y {
                continue;
            }
            crate::smoked::control_panel(gpu, p, 14.0)?;
            let tile = rect(p.x + 10.0, p.y + (pill_h - 28.0) / 2.0, 28.0, 28.0);
            match s.icon {
                // SAFETY: dessin pendant BeginDraw de l'appelant.
                Some(img) => unsafe {
                    dc.DrawBitmap(
                        img,
                        Some(&rf(rect(tile.x + 1.0, tile.y + 1.0, 26.0, 26.0))),
                        1.0,
                        D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                        None,
                        None,
                    )
                },
                None => {
                    // SAFETY: dessin pendant BeginDraw de l'appelant.
                    unsafe { dc.FillRoundedRectangle(&rounded(tile, 7.0), &solid(dc, rgba(0x1A, 255, 255, 255))?) };
                    let letter: String = s.name.chars().next().map_or("?".into(), |c| c.to_uppercase().collect());
                    let st = ui(14.0, weight::NORMAL, 1.0);
                    let (lw, lh) = measure(&letter, &st)?;
                    draw_text(gpu, &letter, &st, tile.x + (28.0 - lw) / 2.0, tile.y + (28.0 - lh) / 2.0, None)?;
                }
            }
            let name = Run::glass(&PARTS[1], v.styles, s.name, 13.);
            let (_, nh) = name.size()?;
            name.draw_in(gpu, tile.right() + 10.0, p.y + (pill_h - nh) / 2.0, Some((p.right() - tile.right() - 20.0).max(0.0)))?;
            d.hits.push((p, i));
        }
        Ok(())
    })();
    // SAFETY: découpe posée ci-dessus.
    unsafe { dc.PopAxisAlignedClip() };
    drawn?;
    d.hits.retain_mut(|(r, _)| {
        let (y0, y1) = (r.y.max(area.y), r.bottom().min(area.bottom()));
        *r = rect(r.x, y0, r.width, y1 - y0);
        y1 > y0
    });
    Ok(d)
}
