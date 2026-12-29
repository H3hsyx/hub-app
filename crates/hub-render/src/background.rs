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
        // DrawImage lit une bitmap en DIP, mais un effet sans compensation DPI
        // traite ses pixels au DPI de la cible (notamment la scène à mi-résolution).
        let size = if blur_radius > 0. {
            let pixels = capture.GetPixelSize();
            let (mut dx, mut dy) = (0., 0.);
            dc.GetDpi(&mut dx, &mut dy);
            D2D_SIZE_F { width: pixels.width as f32 * 96. / dx, height: pixels.height as f32 * 96. / dy }
        } else {
            capture.GetSize()
        };
        let scale = D2D_SIZE_F { width: width / size.width, height: height / size.height };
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{image::Image, smoked::scene_backdrop};

    #[test]
    fn blur_preserves_desktop_and_glass_coordinates() -> Result<()> {
        let gpu = Gpu::new(true)?;
        // Rouge et vert codent les coordonnées d'origine sur les deux axes.
        let mut image = Image::new(720, 480);
        for (i, p) in image.pixels.chunks_exact_mut(4).enumerate() {
            p.copy_from_slice(&[0, (i / 720 / 2) as u8, (i % 720 / 3) as u8, 255]);
        }
        let src = gpu.bitmap(&image)?;
        for scale in [1.0, 1.25, 1.5] {
            let (w, h) = (720. / scale, 480. / scale);
            for blur in [0., 40.] {
                let desktop = gpu.render_bitmap(720, 480, scale as f32, |_| draw_background(&gpu, &src, w as f32, h as f32, blur, 0.))?;
                let glass = scene_backdrop(&gpu, &src, (w, h), blur, 0.)?;
                for target in [desktop, glass] {
                    let out = gpu.read(&target)?;
                    for (x, y) in [(1, 3), (2, 2), (3, 1)] {
                        let [_, green, red, _] = out.pixel(out.width * x / 4, out.height * y / 4);
                        assert!(
                            red.abs_diff((60 * x) as u8) <= 3 && green.abs_diff((60 * y) as u8) <= 3,
                            "DPI x{scale}, flou {blur}, point {x},{y} : {red},{green}"
                        );
                    }
                }
            }
        }
        Ok(())
    }
}
