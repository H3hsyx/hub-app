//! Widget Minuteur (`TimerWidget.cs`) : en-tête, temps en grand (Viewbox de 80 au plus), barre du temps restant,
//! trois boutons en verre (démarrer / pause, remettre à zéro, +1).

use crate::gpu::Gpu;
use crate::icons::draw_icon;
use crate::progress::{draw_progress, Progress};
use crate::spotify::{glass_button, ui};
use crate::text::{draw_text, measure};
use crate::widgets::{draw_header, header_height, Part, Run, HEADER_PART};
use hub_core::color::Color;
use hub_core::layout::TextStyle as UserStyle;
use hub_core::primitives::{rect, Rect};
use hub_core::text_style::{weight, TextDefaults};
use std::collections::BTreeMap;
use windows::core::Result;

pub const PARTS: [Part; 2] = [
    HEADER_PART,
    Part { id: "time", label: "Temps", defaults: TextDefaults { size: 48.0, weight: weight::LIGHT, opacity: 1.0, upper: false } },
];

pub struct View<'a> {
    pub styles: &'a BTreeMap<String, UserStyle>,
    pub time: &'a str,
    pub fraction: f64,
    pub running: bool,
    /// durée réglée (« sur 25 min » sous le temps, en verre fumé)
    pub minutes: u64,
    pub hover: Option<u32>,
    pub scale: [f64; 3],
    pub advanced: bool,
}

pub fn draw(gpu: &Gpu, content: Rect, v: &View) -> Result<Vec<(Rect, u32)>> {
    if content.height >= 195. || !crate::smoked::active() {
        draw_header(gpu, content.x, content.y, v.styles, "Minuteur", "timer", Color::rgb(0xE8, 0x4A, 0x3C), None)?;
    }
    if crate::smoked::active() {
        return smoked(gpu, content, v);
    }
    let mut y = content.y + header_height(v.styles);
    let time = Run::new(&PARTS[1], v.styles, v.time);
    let (tw, th) = time.size()?;
    if tw > 0.0 && th > 0.0 {
        let s = (content.width / tw).min(80.0 / th);
        let (w, h) = (tw * s, th * s);
        crate::widgets::viewbox(gpu, rect(content.x + (content.width - w) / 2.0, y, w, h), (tw, th), || time.draw(gpu, 0.0, 0.0))?;
        y += h;
    }
    let bar = rect(content.x + 8.0, y + 2.0, (content.width - 16.0).max(0.0), 10.0);
    draw_progress(
        gpu,
        bar,
        &Progress { progress: v.fraction, accent: Some(Color::rgb(0xF0, 0x5A, 0x4A)), advanced: v.advanced, seek_hover: false },
    )?;
    y = bar.bottom() + 10.0;
    let mut hits = Vec::new();
    let x0 = content.x + (content.width - 96.0) / 2.0;
    for id in 0..3u32 {
        let b = rect(x0 + id as f64 * 32.0, y, 32.0, 32.0);
        glass_button(gpu, b, false, v.hover == Some(id), 1.0, v.scale[id as usize], || match id {
            0 => draw_icon(gpu, if v.running { "pause" } else { "play" }, b.x + 9.0, b.y + 9.0, 14.0, None),
            1 => draw_icon(gpu, "reset", b.x + 9.0, b.y + 9.0, 14.0, None),
            _ => {
                let s = ui(13.0, weight::NORMAL, 1.0);
                let (w, h) = measure("+1", &s)?;
                draw_text(gpu, "+1", &s, b.x + (32.0 - w) / 2.0, b.y + (32.0 - h) / 2.0, None)
            }
        })?;
        hits.push((b, id));
    }
    Ok(hits)
}

/// Trois boutons ronds centrés sous le temps (démarrer / pause, remettre à zéro, +1).
fn buttons(gpu: &Gpu, x0: f64, y: f64, size: f64, gap: f64, v: &View, hits: &mut Vec<(Rect, u32)>) -> Result<()> {
    let icon = size * 0.44;
    for id in 0..3u32 {
        let b = rect(x0 + id as f64 * (size + gap), y, size, size);
        let pad = (size - icon) / 2.0;
        glass_button(gpu, b, id == 0, v.hover == Some(id), 1.0, v.scale[id as usize], || match id {
            0 => draw_icon(gpu, if v.running { "pause" } else { "play" }, b.x + pad, b.y + pad, icon, None),
            1 => draw_icon(gpu, "reset", b.x + pad, b.y + pad, icon, None),
            _ => {
                let s = ui(13.0, weight::NORMAL, 1.0);
                let (w, h) = measure("+1", &s)?;
                draw_text(gpu, "+1", &s, b.x + (size - w) / 2.0, b.y + (size - h) / 2.0, None)
            }
        })?;
        hits.push((b, id));
    }
    Ok(())
}

/// Verre fumé (planche 09) : temps au centre d'un anneau du temps restant, « sur N min » dessous, boutons ronds en bas.
fn smoked(gpu: &Gpu, content: Rect, v: &View) -> Result<Vec<(Rect, u32)>> {
    use crate::glass::{rgba, solid, v2};
    use windows::Win32::Graphics::Direct2D::Common::*;
    use windows::Win32::Graphics::Direct2D::*;
    let side = content.width >= content.height * 1.6 && content.width > 285.;
    let top = content.y + if content.height >= 195. { header_height(v.styles) } else { 0. };
    let (size, gap) = (38.0, 14.0);
    let avail = (content.bottom() - top - size - 12.0).max(0.0);
    let d = if side { (content.bottom() - top).min(content.width * 0.46) } else { avail.min(content.width).min(240.) };
    let (cx, cy, r) = (content.x + content.width * if side { 0.24 } else { 0.5 }, top + d / 2.0, (d / 2.0 - 3.0).max(0.0));
    let dc = &gpu.dc;
    if r > 8.0 {
        // SAFETY: géométrie et dessin pendant BeginDraw de l'appelant.
        unsafe {
            let e = D2D1_ELLIPSE { point: v2(cx, cy), radiusX: r as f32, radiusY: r as f32 };
            dc.DrawEllipse(&e, &solid(dc, rgba(0x2E, 0xF5, 0xF8, 0xFF))?, 3.0, None);
            let f = v.fraction.clamp(0.0, 1.0);
            if f >= 0.999 {
                dc.DrawEllipse(&e, &solid(dc, rgba(255, 255, 162, 28))?, 3.0, None);
            } else if f > 0.001 {
                // arc depuis midi, dans le sens des aiguilles
                let a = f * std::f64::consts::TAU;
                let end = v2(cx + r * a.sin(), cy - r * a.cos());
                let g = gpu.factory.CreatePathGeometry()?;
                let sink = g.Open()?;
                sink.BeginFigure(v2(cx, cy - r), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: end,
                    size: D2D_SIZE_F { width: r as f32, height: r as f32 },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: if f > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                let style = gpu.factory.CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES1 { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, ..Default::default() },
                    None,
                )?;
                dc.DrawGeometry(&g, &solid(dc, rgba(255, 255, 162, 28))?, 3.0, &style);
            }
        }
    }
    // temps (au plus 60 % du diamètre) et durée réglée
    let time = Run::new(&PARTS[1], v.styles, v.time);
    let (tw, th) = time.size()?;
    let sub = format!("sur {} min", v.minutes);
    let ss = ui(12.0, weight::NORMAL, 0.75);
    let (sw, sh) = measure(&sub, &ss)?;
    if tw > 0.0 && th > 0.0 && r > 8.0 {
        let k = (r * 1.2 / tw).min(r * 0.62 / th);
        let (w, h) = (tw * k, th * k);
        let y = cy - (h + sh) / 2.0;
        crate::widgets::viewbox(gpu, rect(cx - w / 2.0, y, w, h), (tw, th), || time.draw(gpu, 0.0, 0.0))?;
        draw_text(gpu, &sub, &ss, cx - sw / 2.0, y + h, None)?;
    }
    let mut hits = Vec::new();
    let total = 3.0 * size + 2.0 * gap;
    buttons(
        gpu,
        if side { content.x + content.width * 0.74 - total / 2. } else { cx - total / 2. },
        if side { cy - size / 2. } else { top + d + 12. },
        size,
        gap,
        v,
        &mut hits,
    )?;
    Ok(hits)
}
