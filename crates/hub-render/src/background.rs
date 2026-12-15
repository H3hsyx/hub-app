//! Fond du hub (`HubWindow` : `_background` + `BlurEffect` + `_dim`) : la capture de l'écran, floutée puis assombrie,
//! sur fond noir. Le flou de WPF rend les bords transparents (ils laissent voir le noir) : même chose ici.

use crate::glass::{rgba, BLUR_SIGMA_PER_RADIUS};
use crate::gpu::Gpu;
use hub_core::HubSettings;
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;

/// Rayon du flou et opacité de l'assombrissement pour une progression (0-1 : geste en cours, 1 : hub ouvert).
pub fn levels(s: &HubSettings, progress: f64) -> (f64, f64) {
    (s.blur_radius.clamp(0.0, 100.0) * progress, s.dim.clamp(0.0, 1.0) * progress)
}

/// Dessine le fond sur toute la cible : `capture` étirée sur `width × height` (unités indépendantes du DPI).
pub fn draw_background(gpu: &Gpu, capture: &ID2D1Bitmap1, width: f32, height: f32, blur_radius: f64, dim: f64) -> Result<()> {
    let dc = &gpu.dc;
    // SAFETY: dessin pendant BeginDraw de l'appelant ; effets et pinceaux vivants pendant les appels.
    unsafe {
        dc.Clear(Some(&rgba(255, 0, 0, 0)));
        let size = capture.GetSize();
        let scale = windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_F { width: width / size.width, height: height / size.height };
        let image: windows::Win32::Graphics::Direct2D::ID2D1Image = if blur_radius > 0.0 {
            let blur = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            blur.SetInput(0, capture, true);
            let sigma = blur_radius as f32 * BLUR_SIGMA_PER_RADIUS;
            blur.SetValue(D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &sigma.to_le_bytes())?;
            let soft = D2D1_BORDER_MODE_SOFT.0.to_le_bytes();
            blur.SetValue(D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &soft)?;
            blur.GetOutput()?
        } else {
            windows::core::Interface::cast(capture)?
        };
        let mut old = windows_numerics::Matrix3x2::default();
        dc.GetTransform(&mut old);
        let mut m = old;
        m.M11 *= scale.width;
        m.M22 *= scale.height;
        dc.SetTransform(&m);
        dc.DrawImage(&image, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
        dc.SetTransform(&old);
        if dim > 0.0 {
            let black = dc.CreateSolidColorBrush(&rgba(255, 0, 0, 0), None)?;
            black.SetOpacity(dim as f32);
            dc.FillRectangle(&D2D_RECT_F { left: 0.0, top: 0.0, right: width, bottom: height }, &black);
        }
    }
    Ok(())
}
