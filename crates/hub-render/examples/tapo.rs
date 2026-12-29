//! Aperçu sans connexion au ruban.
use hub_core::primitives::rect;
use hub_render::{compact, image::save_png, tapo, Gpu};
fn main() -> windows::core::Result<()> {
    let gpu = Gpu::new(true)?;
    let image = gpu.render(448, 290, |dc| {
        // SAFETY: contexte ouvert pour la planche.
        unsafe {
            dc.Clear(Some(&windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F { r: 0.07, g: 0.06, b: 0.10, a: 1. }));
        }
        let b = rect(16., 16., 416., 258.);
        compact::surface(&gpu, b, "tapo", 2, None, b)?;
        let s = tapo::State { on: true, level: 85, hue: 266, saturation: 94 };
        let hits = tapo::draw(&gpu, rect(38., 36., 372., 218.), Some(s), "", false, &tapo::SCENES, tapo::Mode::Normal)?;
        assert_eq!(hits.len(), 15);
        Ok(())
    })?;
    save_png(&image, std::path::Path::new("target/Hub-Tapo.png"))?;
    let edit = gpu.render(530, 175, |_| {
        let b = rect(1., 1., 528., 173.);
        compact::surface(&gpu, b, "tapo", 2, None, b)?;
        let s = tapo::State { on: true, level: 85, hue: 266, saturation: 94 };
        let hits = tapo::draw(&gpu, rect(16., 12., 498., 151.), Some(s), "", false, &tapo::SCENES, tapo::Mode::Edit(1, s))?;
        assert_eq!(hits.len(), 6);
        Ok(())
    })?;
    save_png(&edit, std::path::Path::new("target/Tapo-Edit.png"))
}
