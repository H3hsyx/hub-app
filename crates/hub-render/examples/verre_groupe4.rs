//! Aperçu hors écran de la navigation.
use hub_core::{catalog, Size};
use hub_render::{
    dialog::Picker,
    image::save_png,
    navigation::{toolbar, Menu},
    Gpu,
};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows_numerics::Matrix3x2;
fn main() -> windows::core::Result<()> {
    let gpu = Gpu::new(true)?;
    let mut entries: Vec<_> = catalog::addable().collect();
    entries.sort_by_key(|w| hub_render::navigation::category(w.id).0);
    let rows: Vec<_> = entries.into_iter().map(|t| (t.icon, t.name)).collect();
    let out = std::path::Path::new("target/verre");
    std::fs::create_dir_all(out).ok();
    let sample = gpu.render_bitmap(708, 585, 1., |dc| {
        // SAFETY: dessin dans la cible hors écran.
        unsafe {
            dc.Clear(Some(&D2D1_COLOR_F { r: 0.065, g: 0.056, b: 0.105, a: 1. }));
            dc.SetTransform(&Matrix3x2::translation(28., 28.));
        }
        let i = rows.iter().position(|(_, n)| *n == "Spotify").unwrap();
        Picker { query: "", caret: None, rows: &rows, hover: Some(i), scroll: 0, close_hover: false }.draw_glass(&gpu, (0., 0.))?;
        hub_render::navigation::preview(
            &gpu,
            catalog::find("spotify").unwrap(),
            &hub_core::clock::LocalTime { year: 2026, month: 12, day: 27, weekday: 0, hour: 15, minute: 24, second: 0 },
        )
    })?;
    save_png(&gpu.read(&sample)?, &out.join("Hub-Profils.png"))?;
    let img = gpu.render_bitmap(1040, 590, 1., |dc| {
        // SAFETY: dessin de chaque fenêtre à son origine locale pendant BeginDraw.
        unsafe {
            dc.Clear(Some(&D2D1_COLOR_F { r: 0.1, g: 0.11, b: 0.126, a: 1. }));
        }
        let place = |x, y| unsafe { dc.SetTransform(&Matrix3x2::translation(x, y)) };
        place(30., 28.);
        let picker = Picker { query: "", caret: None, rows: &rows, hover: Some(6), scroll: 0, close_hover: false };
        picker.draw_glass(&gpu, (0., 0.))?;
        place(385., 24.);
        toolbar(&gpu, Size { width: 216., height: 52. }, false, None)?;
        place(400., 107.);
        Menu { items: &[("Réglages", false), ("Dupliquer", false), ("Mettre devant", false), ("Retirer", true)], hover: Some(1) }
            .draw(&gpu)?;
        place(400., 315.);
        Menu { items: &[("Réglages du hub…", false), ("Quitter", false)], hover: None }.draw(&gpu)?;
        place(665., 28.);
        let filtered: Vec<_> = rows.iter().copied().filter(|(_, name)| hub_core::search::matches(name, "meteo")).collect();
        Picker { query: "meteo", caret: Some(5), rows: &filtered, hover: Some(0), ..picker }.draw_glass(&gpu, (0., 0.))?;
        place(665., 237.);
        Picker { query: "Bourse", caret: None, rows: &[], hover: None, ..picker }.draw_glass(&gpu, (0., 0.))?;
        place(0., 0.);
        Ok(())
    })?;
    save_png(&gpu.read(&img)?, &out.join("Hub-groupe4.png"))
}
