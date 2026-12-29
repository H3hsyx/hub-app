//! Rendu hors écran du widget Spotify en verre fumé (modes, tailles, survol) : `target/verre/spotify-*.png`.
//! `cargo run --release -p hub-render --example verre_spotify`

use hub_core::primitives::{rect, Point};
use hub_core::shape::WidgetShape;
use hub_core::spotify::composition;
use hub_core::theme::GlassTheme;
use hub_core::WidgetStyle;
use hub_render::glass::{create_backdrop, rf, Card};
use hub_render::image::{save_png, Image};
use hub_render::smoked::{draw_smoked_highlight, draw_smoked_with, scene_backdrop};
use hub_render::spotify::{draw, Hit, LyricMotion, View};
use hub_render::widgets::content_rect;
use hub_render::Gpu;
use windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_LINEAR;

fn put(img: &mut Image, x: u32, y: u32, c: [f64; 3]) {
    let i = ((y * img.width + x) * 4) as usize;
    img.pixels[i] = c[2].clamp(0.0, 255.0) as u8;
    img.pixels[i + 1] = c[1].clamp(0.0, 255.0) as u8;
    img.pixels[i + 2] = c[0].clamp(0.0, 255.0) as u8;
    img.pixels[i + 3] = 255;
}

/// Fond sombre de la planche 06 avec des lignes obliques claires (pour juger la réfraction).
fn backdrop_image(w: u32, h: u32, lines: bool) -> Image {
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f64 / w as f64, y as f64 / h as f64);
            let t = (u * 0.4 + v * 0.7).min(1.0);
            let mut c = [26.0 + 70.0 * t, 28.0 + 45.0 * t, 32.0 + 30.0 * t];
            if lines && (x as f64 + y as f64 * 0.32) % 52.0 < 4.0 {
                c = [125.0, 145.0, 152.0];
            }
            put(&mut img, x, y, c);
        }
    }
    img
}

/// Pochette d'essai : dégradé gris clair, soleil pâle, bandes sombres.
fn cover() -> Image {
    let n = 300;
    let mut img = Image::new(n, n);
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f64 / n as f64, y as f64 / n as f64);
            let g = 200.0 - 70.0 * v;
            let mut c = [g, g, g + 4.0];
            if ((u - 0.5).powi(2) + (v - 0.45).powi(2)).sqrt() < 0.27 && v < 0.45 {
                c = [232.0, 230.0, 222.0];
            }
            if v > 0.43 && v < 0.93 && (0.14..0.86).contains(&u) && ((v * 60.0) as i32 % 3 != 0 || v > 0.62) {
                c = if (u - 0.5).abs() < 0.02 { [200.0, 170.0, 120.0] } else { [30.0, 30.0, 34.0] };
            }
            put(&mut img, x, y, c);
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
    let art = gpu.bitmap(&cover())?;
    let lines: Vec<String> = [
        "Les lumières défilent au bord de la ville",
        "Et le silence revient doucement",
        "On traverse la nuit sans faire de bruit",
        "Le jour attendra",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let (w, h) = (760u32, 760u32);
    for (bgname, bg) in [("sombre", backdrop_image(w, h, false)), ("lignes", backdrop_image(w, h, true))] {
        let mut backdrop = create_backdrop(&gpu, &bg, 1.0)?;
        let src = gpu.bitmap(&bg)?;
        backdrop.scene = Some(scene_backdrop(&gpu, &src, (w as f64, h as f64), 0.0, 0.0)?);
        for (name, mode, cw, ch, hover, scale) in [
            ("sans-paroles", "vinyl", 492., 534., None, 1.),
            ("vinyle", "vinyl", 492.0, 534.0, Some(Hit::Play), 1.0),
            ("vinyle-150", "vinyl", 492.0, 534.0, None, 1.5),
            ("anneau", "ring", 360.0, 450.0, None, 1.0),
            ("pile", "stack", 360.0, 450.0, Some(Hit::Next), 1.0),
            ("mini", "mini", 420.0, 150.0, None, 1.0),
            ("paroles", "lyrics", 492.0, 330.0, None, 1.0),
            ("petite", "vinyl", 240.0, 260.0, None, 1.0),
        ] {
            let card = rect((w as f64 - cw) / 2.0, (h as f64 - ch) / 2.0, cw, ch);
            let content = content_rect(card, "spotify", true);
            let shape = WidgetShape::of(content.width, content.height, None);
            let layout = composition(Some(mode), Some(shape), false);
            let (pw, ph) = ((w as f64 * scale) as u32, (h as f64 * scale) as u32);
            let img = gpu.render_bitmap(pw, ph, scale as f32, |dc| {
                // SAFETY: fond net dessiné pendant BeginDraw.
                unsafe {
                    dc.DrawBitmap(&src, Some(&rf(rect(0.0, 0.0, w as f64, h as f64))), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None)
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
                draw_smoked_with(&gpu, &c, 1.2)?;
                draw_smoked_highlight(&gpu, card, &c, Point { x: cw * 0.7, y: ch * 0.1 }, 1.0)?;
                let v = View {
                    mode: layout.mode,
                    lyrics: layout.lyrics,
                    queue: layout.queue,
                    styles: &Default::default(),
                    title: "Already",
                    artist: "Kodak Black",
                    elapsed: "3:55",
                    remaining: "-0:06",
                    cover: Some(&art),
                    reserve_lyrics: false,
                    cover_in: 1.0,
                    progress: 0.62,
                    playing: true,
                    enabled: true,
                    spin: 30.0,
                    slide: 34.0,
                    back_left: Some(None),
                    back_right: Some(None),
                    lines: if name == "sans-paroles" { &[] } else { &lines },
                    lyric: LyricMotion::still(1),
                    has_track: true,
                    upcoming: &[],
                    connected: false,
                    chrome: 1.0,
                    logo: None,
                    advanced: true,
                    hover,
                    press: None,
                    smoked: true,
                    glow: 1.0,
                    glow_out: None,
                };
                draw(&gpu, content, &v).map(|_| ())
            })?;
            save_png(&gpu.read(&img)?, &out.join(format!("spotify-{bgname}-{name}.png")))?;
        }
    }
    println!("rendus dans target/verre");
    Ok(())
}
