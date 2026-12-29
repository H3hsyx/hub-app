//! Comparatif des cartes du catalogue. HUB_BOARDS=before capture la base.
//! HUB_BOARDS=Planche reprend ces PNG de target/verre sur la première ligne.
use hub_core::{
    color::Color,
    primitives::{rect, Point},
    shape::WidgetShape,
    theme::GlassTheme,
    WidgetStyle,
};
use hub_render::{
    compact as ui,
    dialog::style,
    glass::{create_backdrop, rf, Card},
    image::{save_png, Image},
    smoked::{draw_smoked, scene_backdrop, scope},
    text::draw_text,
    widgets, Gpu,
};
use windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_LINEAR;
pub fn board(
    g: &Gpu,
    k: &str,
    paint: impl Fn(&Gpu, hub_core::primitives::Rect, WidgetShape) -> windows::core::Result<()>,
) -> windows::core::Result<()> {
    let mode = match std::env::var("HUB_BOARDS").as_deref() {
        Ok("before") => "before",
        Ok("Planche") => "Planche",
        _ => return Ok(()),
    };
    let out = std::path::Path::new("target/verre");
    std::fs::create_dir_all(out).unwrap();
    let (w, h) = (1942, if mode == "before" { 484 } else { 1696 });
    let mut bg = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let u = x as f64 / w as f64;
            let v = ((y + 324) % 404) as f64 / 404.;
            let bump = |x: f64, y: f64| (-((u - x) * 4.).powi(2) - ((v - y) * 1.8).powi(2)).exp();
            let pink = bump(0.26, 0.65) + bump(0.88, 0.25);
            let blue = bump(0.6, 0.5);
            let c = if x < 158 || y < 80 {
                [31, 24, 24, 255]
            } else {
                [(55. + blue * 82. + pink * 13.) as u8, (37. + pink * 46. + blue * 24.) as u8, (41. + pink * 111. + blue * 19.) as u8, 255]
            };
            let i = ((y * w + x) * 4) as usize;
            bg.pixels[i..i + 4].copy_from_slice(&c);
        }
    }
    let source = g.bitmap(&bg)?;
    let mut bd = create_backdrop(g, &bg, 1.)?;
    bd.scene = Some(scene_backdrop(g, &source, (w as f64, h as f64), 0., 0.)?);
    let img = g.render_bitmap(w, h, 1., |dc| {
        // SAFETY: fond opaque dans la cible active.
        unsafe {
            dc.DrawBitmap(&source, Some(&rf(rect(0., 0., w as f64, h as f64))), 1., D2D1_INTERPOLATION_MODE_LINEAR, None, None);
        }
        let label = |s: &str, x, y, pt| draw_text(g, s, &style(pt, 600, Color::WHITE), x, y, None);
        let name = match k {
            "clockweather" => "Horloge + météo",
            "spotify-lyrics" => "Paroles",
            _ => hub_core::catalog::find(k).map_or(k, |t| t.name),
        };
        label(name, 16., 24., 17.)?;
        let mut x = 182.;
        for (i, (width, height)) in ui::SIZES.into_iter().enumerate() {
            label(["Petit   1 × 1", "Moyen   2 × 1", "Grand   2 × 2", "Très grand   4 × 2"][i], x, 28., 17.)?;
            for j in (if mode == "before" { 0 } else { 1 })..(if mode == "before" { 1 } else { 4 }) {
                let a = if j == 0 { 0 } else { j - 1 };
                let y = 80. + 404. * j as f64;
                if i == 0 {
                    label(["Avant", "Liquid Glass", "Tinté", "Natif"][j], 20., y + 187., 18.)?;
                }
                let b = rect(x, y + (404. - height) / 2., width, height);
                let sample = rect(x / w as f64, b.y / h as f64, width / w as f64, height / h as f64);
                if a == 0 {
                    draw_smoked(
                        g,
                        &Card {
                            bounds: b,
                            style: &WidgetStyle::default(),
                            theme: &GlassTheme::default(),
                            backdrop: Some(&bd),
                            sample,
                            advanced: true,
                            pointer: Point::default(),
                            highlight: 0.,
                        },
                    )?;
                } else if k == "clockweather" && a == 2 {
                    ui::weather_surface(g, b, Some((2, false)))?;
                } else {
                    ui::surface(g, b, k, a, Some(&bd), sample)?;
                }
                let r = widgets::content_rect(b, k, true);
                let s = ui::adaptive_scale(k, r, 1.);
                let shape = WidgetShape::of(r.width / s, r.height / s, None);

                use windows_numerics::Matrix3x2;
                // SAFETY: restore the DC and paired clip even on paint failure.
                unsafe {
                    let mut old = Matrix3x2::default();
                    dc.GetTransform(&mut old);
                    dc.PushAxisAlignedClip(&rf(b), windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED);
                    dc.SetTransform(&(Matrix3x2::scale(s as f32, s as f32) * Matrix3x2::translation(r.x as f32, r.y as f32) * old));
                    let res = ui::foreground(g, a, || scope(true, || paint(g, rect(0., 0., r.width / s, r.height / s), shape)));
                    dc.SetTransform(&old);
                    dc.PopAxisAlignedClip();
                    res?;
                }
            }
            x += width + 24.;
        }
        if mode != "before" {
            let prev = hub_render::image::load_png(&out.join(format!("before-{k}.png")))?;
            let bitmap = g.bitmap(&prev)?;
            // SAFETY: same device and target dimensions.
            unsafe {
                let row = rf(rect(0., 80., w as f64, 404.));
                dc.DrawBitmap(&bitmap, Some(&row), 1., D2D1_INTERPOLATION_MODE_LINEAR, Some(&row), None);
            }
        }
        Ok(())
    })?;
    save_png(&g.read(&img)?, &out.join(format!("{mode}-{k}.png")))
}
