//! Parité visuelle avec la version C# : mêmes scènes que `tests/Hub.Tests/RenderReferenceTests.cs`,
//! comparées pixel par pixel aux images de référence rendues par WPF (`tests/reference/*.png`).
//! Les rendus Rust et les cartes des écarts (×8) sont écrits dans `target/parity/` pour inspection.
use hub_core::color::Color;
use hub_core::primitives::{pt, rect};
use hub_core::theme::GlassTheme;
use hub_core::{HubSettings, Point, Rect, WidgetStyle};
use hub_render::compare::{diff, diff_image, Diff};
use hub_render::glass::{create_backdrop, create_backdrop_with, draw_card, Card};
use hub_render::image::{load_png, save_png};
use hub_render::progress::{draw_progress, Progress};
use hub_render::{Gpu, Image};
use std::path::{Path, PathBuf};
use windows_numerics::Matrix3x2;

const MARGIN: f64 = 24.0;
const SCREEN: (f64, f64) = (1920.0, 1080.0);

fn reference(name: &str) -> Image {
    load_png(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reference").join(format!("{name}.png"))).expect(name)
}

fn out_dir() -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/parity");
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn report(name: &str, actual: &Image, expected: &Image) -> Diff {
    let d = diff(actual, expected).unwrap_or_else(|| panic!("{name} : tailles différentes"));
    let _ = save_png(actual, &out_dir().join(format!("{name}.rust.png")));
    let _ = save_png(&diff_image(actual, expected), &out_dir().join(format!("{name}.ecart.png")));
    println!("{name:<24} écart max {:>3}, moyen {:>6.3}, pixels visibles {:>6.3} %", d.max, d.mean, d.visible * 100.0);
    d
}

fn scenes() -> Vec<(&'static str, Rect, WidgetStyle, bool, Option<Point>)> {
    vec![
        ("carte-verre", rect(200.0, 150.0, 360.0, 220.0), WidgetStyle::default(), true, None),
        ("carte-verre-fond-clair", rect(1100.0, 200.0, 420.0, 260.0), WidgetStyle::default(), true, None),
        (
            "carte-ombre-teinte",
            rect(1300.0, 650.0, 300.0, 180.0),
            WidgetStyle {
                background: "#3FA9F5".into(),
                opacity: 0.2,
                shadow: true,
                border: false,
                corner_radius: 30.0,
                ..Default::default()
            },
            true,
            None,
        ),
        ("carte-petite", rect(620.0, 560.0, 150.0, 110.0), WidgetStyle::default(), true, None),
        ("carte-sans-effets", rect(200.0, 600.0, 360.0, 220.0), WidgetStyle::default(), false, None),
        ("carte-survol", rect(200.0, 150.0, 360.0, 220.0), WidgetStyle::default(), true, Some(pt(110.0, 70.0))),
    ]
}

#[test]
fn flou_calibre_sur_wpf() {
    let gpu = Gpu::new(true).unwrap();
    let desktop = reference("bureau");
    let expected = reference("verre-depoli");
    let mut best = (f32::MAX, 0.0);
    for k in [0.25f32, 0.30, 1.0 / 3.0, 0.36, 0.40, 0.45, 0.50] {
        let b = create_backdrop_with(&gpu, &desktop, 1.0, k).unwrap();
        let d = diff(b.pixels.image(), &expected).unwrap();
        println!("sigma = rayon × {k:.3} : écart moyen {:.3}, max {}", d.mean, d.max);
        if (d.mean as f32) < best.0 {
            best = (d.mean as f32, k);
        }
    }
    println!("meilleur rapport : {:.3}", best.1);
    let d = report("verre-depoli", create_backdrop(&gpu, &desktop, 1.0).unwrap().pixels.image(), &expected);
    assert!(d.mean < 2.0, "verre dépoli trop différent : {d:?}");
}

#[test]
fn cartes_en_verre_comme_wpf() {
    cartes(true, "");
}

/// Même vérification sur la vraie carte graphique (celle qu'utilisera le hub).
#[test]
fn cartes_en_verre_comme_wpf_sur_la_carte_graphique() {
    cartes(false, ".gpu");
}

fn cartes(software: bool, suffix: &str) {
    let gpu = Gpu::new(software).unwrap();
    let backdrop = create_backdrop(&gpu, &reference("bureau"), 1.0).unwrap();
    let theme = GlassTheme::from_settings(&HubSettings { reduce_motion: true, ..Default::default() });
    let mut worst = Vec::new();
    for (name, card, style, advanced, pointer) in scenes() {
        let expected = reference(name);
        let (w, h) = ((card.width + 2.0 * MARGIN) as u32, (card.height + 2.0 * MARGIN) as u32);
        let actual = gpu
            .render(w, h, |dc| {
                // SAFETY: transformation simple pendant le dessin.
                unsafe { dc.SetTransform(&Matrix3x2::translation(MARGIN as f32, MARGIN as f32)) };
                let r = draw_card(
                    &gpu,
                    &Card {
                        bounds: rect(0.0, 0.0, card.width, card.height),
                        style: &style,
                        theme: &theme,
                        backdrop: Some(&backdrop),
                        sample: rect(card.x / SCREEN.0, card.y / SCREEN.1, card.width / SCREEN.0, card.height / SCREEN.1),
                        advanced,
                        pointer: pointer.unwrap_or_default(),
                        highlight: if pointer.is_some() { 1.0 } else { 0.0 },
                    },
                );
                // SAFETY: remise à zéro de la transformation.
                unsafe { dc.SetTransform(&Matrix3x2::identity()) };
                r
            })
            .unwrap();
        worst.push((name, report(&format!("{name}{suffix}"), &actual, &expected)));
    }
    for (name, d) in worst {
        assert!(d.mean < 2.0 && d.visible < 0.02, "{name} : rendu trop différent de WPF : {d:?}");
    }
}

#[test]
fn barre_de_progression_comme_wpf() {
    let gpu = Gpu::new(true).unwrap();
    let scenes = [
        ("progression-0", 0.0, None, true),
        ("progression-40", 0.4, None, true),
        ("progression-100-vert", 1.0, Some(Color::rgb(0x1D, 0xB9, 0x54)), true),
        ("progression-40-simple", 0.4, None, false),
    ];
    for (name, progress, accent, advanced) in scenes {
        let expected = reference(name);
        let actual = gpu
            .render(expected.width, expected.height, |_| {
                draw_progress(&gpu, rect(MARGIN, MARGIN, 300.0, 20.0), &Progress { progress, accent, advanced, seek_hover: false })
            })
            .unwrap();
        let d = report(name, &actual, &expected);
        assert!(d.mean < 2.0 && d.visible < 0.02, "{name} : rendu trop différent de WPF : {d:?}");
    }
}

#[test]
fn fond_du_hub_comme_wpf() {
    let gpu = Gpu::new(true).unwrap();
    let capture = gpu.bitmap(&reference("bureau")).unwrap();
    for (name, progress) in [("fond-hub", 1.0), ("fond-hub-geste-50", 0.5)] {
        let expected = reference(name);
        let (blur, dim) = hub_render::background::levels(&HubSettings::default(), progress);
        let actual = gpu
            .render(expected.width, expected.height, |_| {
                hub_render::background::draw_background(&gpu, &capture, SCREEN.0 as f32, SCREEN.1 as f32, blur, dim)
            })
            .unwrap();
        let d = report(name, &actual, &expected);
        assert!(d.mean < 2.0 && d.visible < 0.02, "{name} : rendu trop différent de WPF : {d:?}");
    }
}
