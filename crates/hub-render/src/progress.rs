//! Barre de progression en verre (`GlassProgressBar.cs`) : piste, remplissage lumineux, halo et pastille.

use crate::glass::{rgba, rounded, solid, stops, v2};
use crate::gpu::Gpu;
use hub_core::color::Color;
use hub_core::primitives::{rect, Rect};
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::*;

pub struct Progress {
    /// 0-1
    pub progress: f64,
    /// couleur dominante de la pochette ; blanc par défaut
    pub accent: Option<Color>,
    pub advanced: bool,
    /// la barre permet d'avancer dans le morceau, et la souris est dessus (pastille plus grosse)
    pub seek_hover: bool,
}

fn ellipse(x: f64, y: f64, rx: f64, ry: f64) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE { point: v2(x, y), radiusX: rx as f32, radiusY: ry as f32 }
}

pub fn draw_progress(gpu: &Gpu, b: Rect, p: &Progress) -> Result<()> {
    if crate::smoked::active() {
        return crate::smoked::smoked_progress(gpu, b, p.progress, p.seek_hover);
    }
    if b.width < 7.0 || b.height < 4.0 {
        return Ok(());
    }
    let dc = &gpu.dc;
    let center = b.y + b.height / 2.0;
    let mut track = rect(b.x + 2.5, center - 1.5, b.width - 5.0, 3.0);
    // SAFETY: dessin pendant BeginDraw de l'appelant, objets vivants pendant chaque appel.
    unsafe {
        dc.FillRoundedRectangle(&rounded(rect(track.x, center - 1.9, track.width, 4.0), 2.0), &solid(dc, rgba(63, 16, 20, 32))?);
        dc.FillRoundedRectangle(&rounded(track, 1.5), &solid(dc, rgba(46, 255, 255, 255))?);
        if p.progress <= 0.0 {
            return Ok(());
        }
        track.width *= p.progress.clamp(0.0, 1.0);
        let (tip_x, tip_y) = (track.right(), center);
        let a = p.accent.unwrap_or(Color::WHITE);
        let l = |c: u8| (110.0 + c as f64 * 0.57) as u8;
        let light = [l(a.r), l(a.g), l(a.b)];
        if p.advanced {
            dc.FillRoundedRectangle(
                &rounded(rect(track.x, center - 3.5, track.width, 7.0), 3.5),
                &solid(dc, rgba(27, light[0], light[1], light[2]))?,
            );
            let glow = dc.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: v2(tip_x, tip_y),
                    gradientOriginOffset: v2(0.0, 0.0),
                    radiusX: 12.0,
                    radiusY: 6.0,
                },
                None,
                &stops(dc, &[(0.0, [125, light[0], light[1], light[2]]), (1.0, [0, light[0], light[1], light[2]])])?,
            )?;
            dc.FillEllipse(&ellipse(tip_x, tip_y, 12.0, 6.0), &glow);
            let fill = dc.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v2(track.x, track.y), endPoint: v2(track.right(), track.y) },
                None,
                &stops(dc, &[(0.0, [255, light[0], light[1], light[2]]), (1.0, [255, 255, 255, 255])])?,
            )?;
            dc.FillRoundedRectangle(&rounded(track, 1.5), &fill);
        } else {
            dc.FillRoundedRectangle(&rounded(track, 1.5), &solid(dc, rgba(255, 255, 255, 255))?);
        }
        let knob = if p.advanced { 2.8 } else { 2.0 } * if p.seek_hover { 1.8 } else { 1.0 };
        dc.FillEllipse(&ellipse(tip_x, tip_y, knob, knob), &solid(dc, rgba(255, 255, 255, 255))?);
    }
    Ok(())
}
