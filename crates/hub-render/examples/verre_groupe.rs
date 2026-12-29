//! Rendu hors écran du premier groupe en verre fumé (Météo, Horloge et météo, Mon PC, Système) : `target/verre/groupe-*.png`.
//! `cargo run --release -p hub-render --example verre_groupe`

use hub_core::primitives::{rect, Point, Rect};
use hub_core::shape::WidgetShape;
use hub_core::theme::GlassTheme;
use hub_core::WidgetStyle;
use hub_render::glass::{create_backdrop, rf, Card};
use hub_render::image::{save_png, Image};
use hub_render::smoked::{draw_smoked, draw_smoked_highlight, scene_backdrop, scope};
use hub_render::weather::{draw_clock_weather, draw_weather, ClockWeatherView, HourCell, WeatherView};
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
    let cells = [
        ("Maint.", "☁", "9°", None),
        ("18 h", "☁", "8°", None),
        ("19 h", "☁", "8°", Some("25 %")),
        ("20 h", "☁", "8°", None),
        ("21 h", "☁", "8°", None),
        ("22 h", "☁", "8°", None),
    ];
    let hours: Vec<HourCell> = cells.iter().map(|(l, g, t, r)| HourCell { label: l, glyph: g, temp: t, rain: *r }).collect();
    let hist: Vec<f64> = (0..40).map(|i| 30.0 + 18.0 * ((i as f64) / 4.0).sin() + i as f64 * 0.4).collect();
    let net: Vec<f64> = (0..40).map(|i| 200_000.0 + 150_000.0 * ((i as f64) / 3.0).cos().abs()).collect();
    let stats = |gauge: bool| {
        let s = |key, value, unit, sub, trend, color, g: f64, history| hub_render::pc::Stat {
            key,
            value,
            unit,
            sub,
            trend,
            history,
            max: 100.0,
            color,
            gauge: gauge.then_some(g),
        };
        vec![
            s("cpu", "24", "%", "", 1, hub_core::pc::OK, 0.24, &hist[..]),
            s("ram", "92", "%", "14,7 / 16 Go", 0, hub_core::pc::CRIT, 0.92, &hist[..]),
            s("gpu", "30", "%", "Utilisation 3D", -1, hub_core::pc::OK, 0.30, &hist[..]),
            s("temp", "63", "°C", "Zones thermiques", 0, hub_core::pc::OK, 0.63, &hist[..]),
            s("disk", "70", "%", "C: · 120 Go libres", 0, hub_core::pc::OK, 0.70, &hist[..]),
            hub_render::pc::Stat {
                gauge: None,
                max: 400_000.0,
                ..s("net", "350", "ko/s", "↓ réception · ↑ 35 ko/s", 0, hub_core::pc::OK, 0.0, &net[..])
            },
        ]
    };
    let compact_stats = stats(true);
    let full_stats = stats(false);
    type Painter<'a> = Box<dyn Fn(&Gpu, Rect, WidgetShape) -> windows::core::Result<()> + 'a>;
    let scenes: Vec<(&str, &str, Rect, Painter)> = vec![
        (
            "clockweather",
            "clockweather",
            rect(24.0, 24.0, 492.0, 218.0),
            Box::new(|g, c, _| {
                let v = ClockWeatherView {
                    styles: &styles,
                    compact: false,
                    time: "17:36",
                    date: "Mardi 22 décembre",
                    glyph: "☁",
                    temp: "8°",
                    desc: "Couvert · 6° / 10°",
                    place: "Paris · Pluie 25 %",
                    loaded: true,
                    hours: &hours,
                };
                draw_clock_weather(g, c, &v)
            }),
        ),
        (
            "weather",
            "weather",
            rect(560.0, 24.0, 492.0, 218.0),
            Box::new(|g, c, s| {
                draw_weather(g, c, &WeatherView { styles: &styles, shape: s, glyph: "☁", temp: "8°", label: "Couvert", place: "Paris" })
            }),
        ),
        (
            "pc",
            "pc-compact",
            rect(24.0, 270.0, 492.0, 130.0),
            Box::new(|g, c, s| {
                hub_render::pc::draw(g, c, &hub_render::pc::View { styles: &styles, shape: s, mode: "compact", stats: &compact_stats })
            }),
        ),
        (
            "system",
            "system",
            rect(24.0, 424.0, 492.0, 150.0),
            Box::new(|g, c, _| {
                let v = hub_render::system::View {
                    styles: &styles,
                    volume: Some(0.28),
                    muted: false,
                    device: "Casque · Realtek Audio",
                    down: "10 Ko/s",
                    up: "35 Ko/s",
                    hover: Some(hub_render::system::SLEEP),
                    scale: [1.0; 6],
                    advanced: true,
                };
                hub_render::system::draw(g, c, &v).map(|_| ())
            }),
        ),
        (
            "pc",
            "pc-tuiles",
            rect(560.0, 270.0, 492.0, 330.0),
            Box::new(|g, c, s| {
                hub_render::pc::draw(g, c, &hub_render::pc::View { styles: &styles, shape: s, mode: "detailed", stats: &full_stats[..4] })
            }),
        ),
        (
            "pc",
            "pc-graphiques",
            rect(24.0, 600.0, 300.0, 140.0),
            Box::new(|g, c, s| {
                hub_render::pc::draw(g, c, &hub_render::pc::View { styles: &styles, shape: s, mode: "graphs", stats: &full_stats[..2] })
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
        save_png(&gpu.read(&img)?, &out.join(if smoked { "groupe-verre-fume.png" } else { "groupe-ancien-verre.png" }))?;
    }
    println!("rendus dans target/verre");
    Ok(())
}
