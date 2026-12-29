//! Widget Applications (`AppsWidget.cs`) : carrousel, l'appli du centre en grand dans un halo, deux de chaque côté plus
//! petites et plus pâles, son nom dessous, des points pour la place dans la liste.

use crate::glass::{rf, rgba, rounded, solid};
use crate::gpu::Gpu;
use crate::spotify::{empty_state, ui, with_opacity, with_transform};
use crate::text::{draw_text, measure};
use crate::widgets::{draw_header, header_height, Part, Run, HEADER_PART};
use hub_core::color::Color;
use hub_core::layout::TextStyle as UserStyle;
use hub_core::primitives::{rect, Rect};
use hub_core::text_style::{weight, TextDefaults};
use std::collections::BTreeMap;
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::*;
use windows_numerics::Matrix3x2;

pub const PARTS: [Part; 2] = [
    HEADER_PART,
    Part {
        id: "name",
        label: "Nom de l'appli",
        defaults: TextDefaults { size: 13.0, weight: weight::SEMI_BOLD, opacity: 1.0, upper: false },
    },
];

const TILE: f64 = 64.0;
const STAGE: f64 = 92.0;

/// Une appli placée : décalage au centre, échelle, opacité (déjà animés), rang (0 au centre).
pub struct Tile<'a> {
    pub icon: Option<&'a ID2D1Bitmap1>,
    /// première lettre du nom, si Windows ne donne pas d'icône
    pub letter: &'a str,
    pub x: f64,
    pub scale: f64,
    pub opacity: f64,
    pub rank: usize,
}

pub struct View<'a> {
    pub styles: &'a BTreeMap<String, UserStyle>,
    pub tiles: &'a [Tile<'a>],
    pub name: &'a str,
    pub current: usize,
}

/// Largeur de la scène pour une zone de contenu (elle prend toute la largeur).
pub fn stage_width(content: Rect) -> f64 {
    content.width
}

/// Dessine le widget ; renvoie la zone cliquable de chaque appli visible (la plus en avant d'abord).
pub fn draw(gpu: &Gpu, content: Rect, v: &View) -> Result<Vec<(Rect, usize)>> {
    let show = content.height >= 180. || v.tiles.is_empty();
    if show {
        draw_header(gpu, content.x, content.y, v.styles, "Applications", "apps", Color::rgb(0x3F, 0x7B, 0xF5), None)?;
    }
    let top = if show { header_height(v.styles) } else { 0. };
    let area = rect(content.x, content.y + top, content.width, (content.height - top).max(0.0));
    if v.tiles.is_empty() {
        empty_state(gpu, area, "apps", "Aucune application", Some("Clic droit › Réglages pour en choisir"), false)?;
        return Ok(Vec::new());
    }
    let name = Run::glass(&PARTS[1], v.styles, v.name, 14.);
    let (nw, nh) = name.size()?;
    let dots = v.tiles.len() >= 2;
    let body = STAGE + nh + 6.0 + if dots { 6.0 } else { 0.0 };
    let y = area.y + (area.height - body) / 2.0;
    let stage = rect(area.x, y, area.width, STAGE);
    let (cx, cy) = (stage.x + stage.width / 2.0, stage.y + STAGE / 2.0);
    let dc = &gpu.dc;
    let mut hits = Vec::new();
    // SAFETY: découpe de la scène (ClipToBounds) retirée ensuite.
    unsafe { dc.PushAxisAlignedClip(&rf(stage), D2D1_ANTIALIAS_MODE_ALIASED) };
    let drawn = (|| -> Result<()> {
        let halo = rect(cx - (TILE + 20.0) / 2.0, cy - (TILE + 20.0) / 2.0, TILE + 20.0, TILE + 20.0);
        if crate::smoked::active() {
            // verre fumé : halo en verre clair (tuile intérieure commune)
            crate::smoked::control_panel(gpu, halo, 24.0)?;
        } else {
            // SAFETY: dessin pendant BeginDraw de l'appelant.
            unsafe { dc.FillRoundedRectangle(&rounded(halo, 24.0), &solid(dc, rgba(0x26, 0, 0, 0))?) };
        }
        // SAFETY: dessin pendant BeginDraw de l'appelant.
        unsafe {
            if !crate::smoked::active() {
                dc.DrawRoundedRectangle(
                    &rounded(rect(halo.x + 0.5, halo.y + 0.5, halo.width - 1.0, halo.height - 1.0), 23.5),
                    &solid(dc, rgba(0x1F, 255, 255, 255))?,
                    1.0,
                    None,
                );
            }
        }
        // les plus éloignées d'abord : celle du centre passe devant (ZIndex 10 - rang)
        let mut order: Vec<usize> = (0..v.tiles.len()).collect();
        order.sort_by_key(|i| std::cmp::Reverse(v.tiles[*i].rank));
        for i in order {
            let t = &v.tiles[i];
            if t.opacity <= 0.0 {
                continue;
            }
            let size = if crate::smoked::active() {
                if t.rank == 0 {
                    68.
                } else {
                    72.
                }
            } else {
                TILE
            };
            let r = rect(cx - size / 2., cy - size / 2., size, size);
            let m = Matrix3x2::translation(-cx as f32, -cy as f32)
                * Matrix3x2::scale(t.scale as f32, t.scale as f32)
                * Matrix3x2::translation((cx + t.x) as f32, cy as f32);
            with_opacity(gpu, t.opacity, || {
                with_transform(gpu, m, || match t.icon {
                    // SAFETY: dessin pendant BeginDraw de l'appelant ; icône carrée mise à 64 × 64 (haute qualité).
                    Some(img) => unsafe {
                        dc.DrawBitmap(img, Some(&rf(r)), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None);
                        Ok(())
                    },
                    None => {
                        let s = ui(28.0, weight::NORMAL, 1.0);
                        let (w, h) = measure(t.letter, &s)?;
                        draw_text(gpu, t.letter, &s, r.x + (size - w) / 2.0, r.y + (size - h) / 2.0, None)
                    }
                })
            })?;
            if t.rank <= 2 {
                let size = size * t.scale;
                hits.push((rect(cx + t.x - size / 2.0, cy - size / 2.0, size, size), i));
            }
        }
        Ok(())
    })();
    // SAFETY: découpe posée ci-dessus.
    unsafe { dc.PopAxisAlignedClip() };
    drawn?;
    hits.sort_by_key(|(_, i)| v.tiles[*i].rank);
    let nx = area.x + ((area.width - nw) / 2.0).max(0.0);
    name.draw_in(gpu, nx, stage.bottom(), Some(area.width))?;
    if dots {
        let n = v.tiles.len();
        let width: f64 = (0..n).map(|i| if i == v.current { 18.0 } else { 10.0 }).sum();
        let mut x = area.x + (area.width - width) / 2.0;
        let dy = stage.bottom() + nh + 6.0;
        for i in 0..n {
            let (w, a) = if i == v.current { (14.0, 0xE6) } else { (6.0, 0x59) };
            // SAFETY: dessin pendant BeginDraw de l'appelant.
            unsafe { dc.FillRoundedRectangle(&rounded(rect(x + 2.0, dy, w, 6.0), 3.0), &solid(dc, rgba(a, 255, 255, 255))?) };
            x += w + 4.0;
        }
    }
    Ok(hits)
}
