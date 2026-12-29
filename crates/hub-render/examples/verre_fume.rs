//! Rendu hors écran de l'Horloge en verre fumé sur plusieurs fonds et tailles : `target/verre/*.png`.
//! `cargo run --release -p hub-render --example verre_fume`

use hub_core::primitives::{rect, Point};
use hub_core::shape::WidgetShape;
use hub_core::theme::GlassTheme;
use hub_core::WidgetStyle;
use hub_render::glass::{create_backdrop, Card};
use hub_render::image::{save_png, Image};
use hub_render::smoked::{draw_smoked, draw_smoked_highlight};

use hub_render::widgets::{content_rect, draw_clock};
use hub_render::Gpu;

fn put(img: &mut Image, x: u32, y: u32, c: [f64; 3]) {
    let i = ((y * img.width + x) * 4) as usize;
    img.pixels[i] = c[2].clamp(0.0, 255.0) as u8;
    img.pixels[i + 1] = c[1].clamp(0.0, 255.0) as u8;
    img.pixels[i + 2] = c[0].clamp(0.0, 255.0) as u8;
    img.pixels[i + 3] = 255;
}

/// Fond de la planche 12 : dégradé sombre vers cuivre, lignes obliques claires et une ligne orange.
fn lines(w: u32, h: u32) -> Image {
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f64 / w as f64, y as f64 / h as f64);
            let t = (u * 0.45 + v * 0.75).min(1.0);
            let mut c = [40.0 + 85.0 * t, 46.0 + 55.0 * t, 52.0 + 40.0 * t];
            let p = (x as f64 + y as f64 * 0.32) % 46.0;
            let k = ((x as f64 + y as f64 * 0.32) / 46.0) as i32;
            if p < 5.0 {
                c = if k == 7 { [222.0, 180.0, 130.0] } else { [130.0, 150.0, 158.0] };
            }
            put(&mut img, x, y, c);
        }
    }
    img
}

fn colorful(w: u32, h: u32) -> Image {
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f64 / w as f64, y as f64 / h as f64);
            put(&mut img, x, y, [60.0 + 180.0 * u, 70.0 + 120.0 * (1.0 - v), 150.0 + 90.0 * (u * v)]);
        }
    }
    img
}

fn light(w: u32, h: u32) -> Image {
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let chk = ((x / 40 + y / 40) % 2) as f64;
            put(&mut img, x, y, [215.0 + 20.0 * chk, 218.0 + 18.0 * chk, 224.0 + 10.0 * chk]);
        }
    }
    img
}

fn main() -> windows::core::Result<()> {
    let gpu = Gpu::new(true)?;
    let out = std::path::Path::new("target/verre");
    std::fs::create_dir_all(out).ok();
    let theme = GlassTheme::default();
    let style = WidgetStyle::default();
    let (w, h) = (760u32, 520u32);
    for (name, bg) in [("lignes", lines(w, h)), ("couleurs", colorful(w, h)), ("clair", light(w, h))] {
        let mut backdrop = create_backdrop(&gpu, &bg, 1.0)?;
        let src = gpu.bitmap(&bg)?;
        backdrop.scene = Some(hub_render::smoked::scene_backdrop(&gpu, &src, (w as f64, h as f64), 0.0, 0.0)?);
        for (size, cw, ch, scale) in [
            ("moyenne", 332.0, 218.0, 1.0),
            ("petite", 180.0, 120.0, 1.0),
            ("large", 600.0, 150.0, 1.0),
            ("moyenne-150", 332.0, 218.0, 1.5),
        ] {
            let (pw, ph) = ((w as f64 * scale) as u32, (h as f64 * scale) as u32);
            let card = rect((w as f64 - cw) / 2.0, (h as f64 - ch) / 2.0, cw, ch);
            let img = gpu.render_bitmap(pw, ph, scale as f32, |dc| {
                // SAFETY: fond net dessiné pendant BeginDraw.
                unsafe {
                    dc.DrawBitmap(
                        &src,
                        Some(&hub_render::glass::rf(rect(0.0, 0.0, w as f64, h as f64))),
                        1.0,
                        windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_LINEAR,
                        None,
                        None,
                    )
                };
                let c = Card {
                    bounds: card,
                    style: &style,
                    theme: &theme,
                    backdrop: Some(&backdrop),
                    sample: rect(card.x / w as f64, card.y / h as f64, cw / w as f64, ch / h as f64),
                    advanced: true,
                    pointer: Point::default(),
                    highlight: 0.0,
                };
                draw_smoked(&gpu, &c)?;
                draw_smoked_highlight(&gpu, card, &c, Point { x: cw * 0.78, y: ch * 0.15 }, 1.0)?;
                let content = content_rect(card, "clock", true);
                draw_clock(
                    &gpu,
                    content,
                    WidgetShape::of(content.width, content.height, None),
                    &Default::default(),
                    "17:36",
                    "mardi 22 décembre",
                    true,
                )
            })?;
            save_png(&gpu.read(&img)?, &out.join(format!("{name}-{size}.png")))?;
        }
    }
    println!("rendus dans target/verre");
    Ok(())
}
