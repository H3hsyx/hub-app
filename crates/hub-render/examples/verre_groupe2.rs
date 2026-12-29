//! Rendu hors écran du groupe 2 en verre fumé (Minuteur, Calendrier, Applications, Sites, Notes) : `target/verre/groupe2-*.png`.
//! `cargo run --release -p hub-render --example verre_groupe2`

use hub_core::primitives::{rect, Point, Rect};
use hub_core::shape::WidgetShape;
use hub_core::theme::GlassTheme;
use hub_core::WidgetStyle;
use hub_render::glass::{create_backdrop, rf, Card};
use hub_render::image::{save_png, Image};
use hub_render::smoked::{draw_smoked, draw_smoked_highlight, scene_backdrop, scope};
use hub_render::widgets::content_rect;
use hub_render::Gpu;
use windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_LINEAR;

fn backdrop(w: u32, h: u32) -> Image {
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f64 / w as f64, y as f64 / h as f64);
            let t = (u * 0.4 + v * 0.7).min(1.0);
            let mut c = [26.0 + 70.0 * t, 28.0 + 45.0 * t, 32.0 + 30.0 * t];
            if (x as f64 + y as f64 * 0.32) % 52.0 < 4.0 {
                c = [110.0, 128.0, 136.0];
            }
            let i = ((y * w + x) * 4) as usize;
            img.pixels[i..i + 4].copy_from_slice(&[c[2] as u8, c[1] as u8, c[0] as u8, 255]);
        }
    }
    img
}

mod common;
fn main() -> windows::core::Result<()> {
    let gpu = Gpu::new(true)?;
    let out = std::path::Path::new("target/verre");
    std::fs::create_dir_all(out).ok();
    let theme = GlassTheme::default();
    let style = WidgetStyle::default();
    let styles = Default::default();
    let (w, h) = (1100u32, 760u32);
    let bg = backdrop(w, h);
    let mut bd = create_backdrop(&gpu, &bg, 1.0)?;
    let src = gpu.bitmap(&bg)?;
    bd.scene = Some(scene_backdrop(&gpu, &src, (w as f64, h as f64), 0.0, 0.0)?);
    let days: Vec<(u32, bool, bool)> = (0..42)
        .map(|i| {
            let d = i - 1;
            if d < 1 {
                ((30 + d) as u32, false, false)
            } else if d > 31 {
                ((d - 31) as u32, false, false)
            } else {
                (d as u32, true, d == 22)
            }
        })
        .collect();
    let sites = [
        hub_render::sites::Site { name: "Roblox", icon: None },
        hub_render::sites::Site { name: "Tracker", icon: None },
        hub_render::sites::Site { name: "GitHub", icon: None },
    ];
    let tiles: Vec<hub_render::apps::Tile> = (0..5)
        .map(|i| {
            let k = i as f64 - 2.0;
            hub_render::apps::Tile {
                icon: None,
                letter: ["C", "T", "M", "N", "Y"][i],
                x: k * 74.0,
                scale: if k == 0.0 { 1.0 } else { 0.72 },
                opacity: if k.abs() > 1.5 { 0.6 } else { 1.0 },
                rank: k.abs() as usize,
            }
        })
        .collect();
    let note = "Pour demain\n- Finaliser la playlist\n- Préparer les photos\n- Réserver le studio";
    type Painter<'a> = Box<dyn Fn(&Gpu, Rect, WidgetShape) -> windows::core::Result<()> + 'a>;
    let scenes: Vec<(&str, &str, Rect, Painter)> = vec![
        (
            "timer",
            "timer",
            rect(24.0, 24.0, 492.0, 340.0),
            Box::new(|g, c, _| {
                let v = hub_render::timer::View {
                    styles: &styles,
                    time: "18:45",
                    fraction: 0.75,
                    running: true,
                    minutes: 25,
                    hover: Some(0),
                    scale: [1.0; 3],
                    advanced: true,
                };
                hub_render::timer::draw(g, c, &v).map(|_| ())
            }),
        ),
        (
            "calendar",
            "calendar",
            rect(560.0, 24.0, 492.0, 380.0),
            Box::new(|g, c, _| {
                let v = hub_render::calendar::View { styles: &styles, month: "Décembre 2026", days: &days, hover: None, scale: [1.0; 2] };
                hub_render::calendar::draw(g, c, &v).map(|_| ())
            }),
        ),
        (
            "apps",
            "apps",
            rect(24.0, 390.0, 492.0, 170.0),
            Box::new(|g, c, _| {
                hub_render::apps::draw(g, c, &hub_render::apps::View { styles: &styles, tiles: &tiles, name: "Messagerie", current: 2 })
                    .map(|_| ())
            }),
        ),
        (
            "sites",
            "sites",
            rect(24.0, 584.0, 492.0, 120.0),
            Box::new(|g, c, _| {
                hub_render::sites::draw(g, c, &hub_render::sites::View { styles: &styles, sites: &sites, scroll: 0.0 }).map(|_| ())
            }),
        ),
        (
            "notes",
            "notes",
            rect(560.0, 430.0, 492.0, 220.0),
            Box::new(|g, c, _| {
                hub_render::notes::draw_title(g, c, &styles)?;
                hub_render::notes::note_box(c, &styles, note)?.draw(g, &styles, 0.0, None, None)
            }),
        ),
    ];

    for (kind, name, _, paint) in &scenes {
        if !matches!(*kind, "calendar" | "weather") && !matches!(*name, "pc-tuiles" | "pc-graphiques") {
            common::board(&gpu, kind, paint)?;
        }
    }

    for smoked in [true, false] {
        let img = gpu.render_bitmap(w, h, 1.0, |dc| {
            // SAFETY: fond net dessiné pendant BeginDraw.
            unsafe { dc.DrawBitmap(&src, Some(&rf(rect(0.0, 0.0, w as f64, h as f64))), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None) };
            for (kind, _, card, paint) in &scenes {
                let c = Card {
                    bounds: *card,
                    style: &style,
                    theme: &theme,
                    backdrop: Some(&bd),
                    sample: rect(card.x / w as f64, card.y / h as f64, card.width / w as f64, card.height / h as f64),
                    advanced: true,
                    pointer: Point::default(),
                    highlight: 0.0,
                };
                if smoked {
                    draw_smoked(&gpu, &c)?;
                    draw_smoked_highlight(&gpu, *card, &c, Point { x: card.width * 0.7, y: card.height * 0.1 }, 1.0)?;
                } else {
                    hub_render::glass::draw_card(&gpu, &c)?;
                }
                let content = content_rect(*card, kind, true);
                let shape = WidgetShape::of(content.width, content.height, None);
                scope(smoked, || paint(&gpu, content, shape))?;
            }
            Ok(())
        })?;
        save_png(&gpu.read(&img)?, &out.join(if smoked { "groupe2-verre-fume.png" } else { "groupe2-ancien-verre.png" }))?;
    }
    println!("rendus dans target/verre");
    Ok(())
}
