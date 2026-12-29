//! Parité visuelle avec la version C# : mêmes scènes que `tests/Hub.Tests/RenderReferenceTests.cs`,
//! comparées pixel par pixel aux images de référence rendues par WPF (`tests/reference/*.png`).
//! Les rendus Rust et les cartes des écarts (×8) sont écrits dans `target/parity/` pour inspection.
use hub_core::color::Color;
use hub_core::primitives::{pt, rect, size};
use hub_core::theme::GlassTheme;
use hub_core::{HubSettings, Point, Rect, WidgetInstance, WidgetStyle};
use hub_render::compare::{diff, diff_image, diff_smoothed, Diff};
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

/// Traits fins et texte : écart brut affiché, validation sur l'écart après lissage 3×3 (voir `diff_smoothed`).
/// Critère propre à ces éléments, faits uniquement de bords : écart moyen lissé < 2/255 et moins de 5 % des pixels
/// au-delà de 8/255 après lissage. Les planches `*.comparaison.png` (exemple `comparer`) servent au contrôle à l'œil.
fn report_fine(name: &str, actual: &Image, expected: &Image) -> Diff {
    report(name, actual, expected);
    let d = diff_smoothed(actual, expected).unwrap();
    println!("{:<24} après lissage : écart max {:>3}, moyen {:>6.3}, pixels visibles {:>6.3} %", "", d.max, d.mean, d.visible * 100.0);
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

const ICONS: [&str; 30] = [
    "clock",
    "music",
    "apps",
    "bell",
    "pc",
    "sun",
    "timer",
    "calendar",
    "note",
    "globe",
    "video",
    "live",
    "volume",
    "mute",
    "lock",
    "moon",
    "camera",
    "layout",
    "move",
    "search",
    "plus",
    "gear",
    "close",
    "prev",
    "next",
    "play",
    "pause",
    "reset",
    "chevronLeft",
    "chevronRight",
];

#[test]
fn icones_comme_wpf() {
    let gpu = Gpu::new(true).unwrap();
    for (name, size, cell) in [("icones-24", 24.0, 32.0), ("icones-16", 16.0, 24.0)] {
        let expected = reference(name);
        let actual = gpu
            .render(expected.width, expected.height, |_| {
                for (i, icon) in ICONS.iter().enumerate() {
                    let (x, y) = ((i % 10) as f64 * cell + (cell - size) / 2.0, (i / 10) as f64 * cell + (cell - size) / 2.0);
                    hub_render::icons::draw_icon(&gpu, icon, x, y, size, None)?;
                }
                Ok(())
            })
            .unwrap();
        let d = report_fine(name, &actual, &expected);
        assert!(d.mean < 2.0 && d.visible < 0.05, "{name} : rendu trop différent de WPF : {d:?}");
    }
}

/// nom, texte, polices, taille, épaisseur, italique, souligné, couleur, opacité, largeur maximale
type TextScene = (&'static str, &'static str, &'static [&'static str], f64, u16, bool, bool, Color, f64, Option<f64>);

#[test]
fn texte_comme_wpf() {
    use hub_render::text::{draw_text, TextStyle};
    const UI: &[&str] = &["Segoe UI Variable Text", "Segoe UI"];
    let gpu = Gpu::new(true).unwrap();
    #[rustfmt::skip]
    let scenes: [TextScene; 7] = [
        ("texte-corps", "Météo à Brest — 14 °C, nuageux", UI, 14.0, 400, false, false, Color::WHITE, 1.0, None),
        ("texte-titre", "SPOTIFY", UI, 13.0, 600, false, false, Color::WHITE, 1.0, None),
        ("texte-heure", "14:37", UI, 64.0, 300, false, false, Color::WHITE, 1.0, None),
        ("texte-petit", "Mis à jour il y a 5 min", UI, 11.0, 400, false, false, Color::WHITE, 0.7, None),
        ("texte-style", "Notes importantes", UI, 18.0, 700, true, true, Color::rgb(0xFF, 0xD5, 0x4F), 1.0, None),
        ("texte-coupe", "Un titre de vidéo beaucoup trop long pour la carte", UI, 13.0, 400, false, false, Color::WHITE, 1.0, Some(180.0)),
        ("texte-consolas", "Consolas 0123 {}[]", &["Consolas"], 14.0, 400, false, false, Color::rgb(0x3F, 0xA9, 0xF5), 1.0, None),
    ];
    let mut results = Vec::new();
    for (name, text, fonts, size, weight, italic, underline, color, opacity, width) in scenes {
        let expected = reference(name);
        let style = TextStyle { fonts, size, weight, italic, underline, color, opacity };
        let actual = gpu.render(expected.width, expected.height, |_| draw_text(&gpu, text, &style, 8.0, 8.0, width)).unwrap();
        results.push((name, report_fine(name, &actual, &expected)));
    }
    for (name, d) in results {
        assert!(d.mean < 2.0 && d.visible < 0.05, "{name} : rendu trop différent de WPF : {d:?}");
    }
}

#[test]
fn cartes_sans_verre_comme_wpf() {
    let gpu = Gpu::new(true).unwrap();
    let scenes = [
        ("carte-simple", WidgetStyle { liquid_glass: Some(false), ..Default::default() }),
        (
            "carte-simple-ombre",
            WidgetStyle {
                liquid_glass: Some(false),
                background: "#3FA9F5".into(),
                opacity: 0.6,
                corner_radius: 12.0,
                border: false,
                shadow: true,
            },
        ),
        (
            "carte-simple-carree",
            WidgetStyle {
                liquid_glass: Some(false),
                background: "#80FF5A5A".into(),
                opacity: 1.0,
                corner_radius: 0.0,
                border: true,
                shadow: true,
            },
        ),
    ];
    for (name, style) in scenes {
        let expected = reference(name);
        let actual = gpu
            .render(expected.width, expected.height, |_| hub_render::glass::draw_plain_card(&gpu, rect(32.0, 32.0, 360.0, 220.0), &style))
            .unwrap();
        let d = report(name, &actual, &expected);
        assert!(d.mean < 2.0 && d.visible < 0.02, "{name} : rendu trop différent de WPF : {d:?}");
    }
}

#[test]
fn mode_edition_comme_wpf() {
    use hub_render::chrome::{draw_edit_bar, draw_grip, draw_outline, draw_remove_button};
    let gpu = Gpu::new(true).unwrap();
    let mut results = Vec::new();
    for (name, overlap) in [("edition-carte", false), ("edition-carte-chevauche", true)] {
        let expected = reference(name);
        let card = rect(24.0, 24.0, 300.0, 180.0);
        let actual = gpu
            .render(expected.width, expected.height, |_| {
                draw_outline(&gpu, card, 22.0, overlap, 1.0)?;
                draw_grip(&gpu, card, 0.66)?;
                draw_remove_button(&gpu, card, 1.0)
            })
            .unwrap();
        results.push((name, report_fine(name, &actual, &expected)));
    }
    for (name, can_undo) in [("edition-barre", false), ("edition-barre-annuler", true)] {
        let expected = reference(name);
        let actual =
            gpu.render(expected.width, expected.height, |_| draw_edit_bar(&gpu, size(900.0, 70.0), 1.0, [can_undo, false], None)).unwrap();
        results.push((name, report_fine(name, &actual, &expected)));
    }
    for (name, d) in results {
        assert!(d.mean < 2.0 && d.visible < 0.05, "{name} : rendu trop différent de WPF : {d:?}");
    }
}

#[test]
fn dialogue_ajouter_comme_wpf() {
    use hub_core::catalog::ALL;
    use hub_core::search::matches;
    use hub_render::dialog::Picker;
    let gpu = Gpu::new(true).unwrap();
    let mut results = Vec::new();
    for (name, query) in [("dialogue-ajouter", ""), ("dialogue-ajouter-recherche", "me")] {
        let rows: Vec<(&str, &str)> = ALL.iter().filter(|t| matches(t.name, query)).map(|t| (t.icon, t.name)).collect();
        // texte posé par le code dans la référence C# : WPF laisse la barre de saisie au début
        let picker = Picker { query, caret: Some(0), rows: &rows, hover: None, scroll: 0, close_hover: false };
        let expected = reference(name);
        let size = picker.size();
        assert_eq!((size.width as u32, size.height as u32), (expected.width, expected.height), "{name} : taille de la fenêtre");
        let actual = gpu.render(expected.width, expected.height, |_| picker.draw(&gpu)).unwrap();
        results.push((name, report_fine(name, &actual, &expected)));
    }
    for (name, d) in results {
        assert!(d.mean < 2.0 && d.visible < 0.05, "{name} : rendu trop différent de WPF : {d:?}");
    }
}

#[test]
fn menu_carte_comme_wpf() {
    use hub_render::dialog::Menu;
    let gpu = Gpu::new(true).unwrap();
    let items = [("Réglages", false), ("Dupliquer", false), ("Mettre devant", false), ("Retirer", true)];
    let mut results = Vec::new();
    for (name, hover) in [("menu-carte", None), ("menu-carte-survol", Some(1))] {
        let menu = Menu { items: &items, hover };
        let expected = reference(name);
        let s = menu.size();
        assert_eq!((s.width as u32, s.height as u32), (expected.width, expected.height), "{name} : taille");
        let actual = gpu.render(expected.width, expected.height, |_| menu.draw(&gpu)).unwrap();
        results.push((name, report_fine(name, &actual, &expected)));
    }
    for (name, d) in results {
        assert!(d.mean < 2.0 && d.visible < 0.05, "{name} : rendu trop différent de WPF : {d:?}");
    }
}

fn form_matches(
    gpu: &Gpu,
    name: &str,
    form: &hub_render::forms::Form,
    paint: &mut dyn FnMut(&str, usize, Rect) -> windows::core::Result<()>,
) -> Diff {
    let expected = reference(name);
    let (size, _) = form.layout().unwrap();
    assert_eq!((size.width.ceil() as u32, size.height as u32), (expected.width, expected.height), "{name} : taille de la fenêtre");
    let actual = gpu.render(expected.width, expected.height, |_| form.draw(gpu, &Default::default(), false, paint).map(|_| ())).unwrap();
    report_fine(name, &actual, &expected)
}

#[test]
fn dialogues_comme_wpf() {
    use hub_render::forms;
    let gpu = Gpu::new(true).unwrap();
    let mut none = |_: &str, _: usize, _: Rect| Ok(());
    let mut results = vec![
        (
            "dialogue-reglages-hub",
            form_matches(&gpu, "dialogue-reglages-hub", &forms::hub_settings(&HubSettings::default(), false, "1.0.3"), &mut none),
        ),
        ("dialogue-desinstaller", form_matches(&gpu, "dialogue-desinstaller", &forms::uninstall(true), &mut none)),
        (
            "dialogue-mise-a-jour",
            form_matches(
                &gpu,
                "dialogue-mise-a-jour",
                &forms::update(
                    "1.0.4",
                    "1.0.3",
                    "Le hub vérifie aussi les mises à jour à chaque ouverture.",
                    None,
                    true,
                    true,
                    "Non, plus tard",
                ),
                &mut none,
            ),
        ),
    ];
    let widgets: Vec<WidgetInstance> = ["clock", "notes", "pc", "notifications", "youtube", "sites", "apps", "twitch", "weather", "music"]
        .iter()
        .map(|t| WidgetInstance { kind: (*t).into(), ..Default::default() })
        .collect();
    let mut cards = |id: &str, _: usize, r: Rect| {
        let i: usize = id.trim_start_matches("modele").parse().unwrap();
        forms::draw_template_card(&gpu, r, &hub_core::templates::ALL[i], &widgets, size(1920.0, 1080.0), false)
    };
    results.push(("dialogue-modeles", form_matches(&gpu, "dialogue-modeles", &forms::templates().unwrap(), &mut cards)));
    for (name, d) in results {
        assert!(d.mean < 2.0 && d.visible < 0.05, "{name} : rendu trop différent de WPF : {d:?}");
    }
}

#[test]
fn reglages_carte_comme_wpf() {
    use hub_render::forms;
    let gpu = Gpu::new(true).unwrap();
    let mut none = |_: &str, _: usize, _: Rect| Ok(());
    let perso = WidgetStyle {
        liquid_glass: Some(false),
        background: "#64B5F6".into(),
        opacity: 0.3,
        corner_radius: 12.0,
        border: false,
        shadow: true,
    };
    let results = [
        (
            "dialogue-carte",
            form_matches(&gpu, "dialogue-carte", &forms::widget_settings("Horloge", &WidgetStyle::default(), None, None, 0), &mut none),
        ),
        (
            "dialogue-carte-perso",
            form_matches(&gpu, "dialogue-carte-perso", &forms::widget_settings("Horloge", &perso, None, None, 0), &mut none),
        ),
    ];
    for (name, d) in results {
        assert!(d.mean < 2.0 && d.visible < 0.05, "{name} : rendu trop différent de WPF : {d:?}");
    }
}

#[test]
fn bouton_barre_des_taches_comme_wpf() {
    let gpu = Gpu::new(true).unwrap();
    let expected = reference("bouton-barre");
    let actual = gpu.render(32, 32, |_| hub_render::chrome::draw_taskbar_button(&gpu)).unwrap();
    let d = report_fine("bouton-barre", &actual, &expected);
    // image de 32 × 32 : le contour arrondi y fait un pixel sur huit, la part de pixels qui diffèrent n'a plus de sens ;
    // on exige un écart moyen faible et aucun écart lissé visible (planche agrandie ×8 identique à l'œil)
    assert!(d.mean < 2.0 && d.max < 32, "bouton de la barre des tâches trop différent de WPF : {d:?}");
}

#[test]
fn horloge_comme_wpf() {
    use hub_core::shape::WidgetShape;
    use hub_render::widgets::{content_rect, draw_clock};
    let gpu = Gpu::new(true).unwrap();
    let theme = GlassTheme::default();
    let mut results = Vec::new();
    for (name, w, h, styled) in [
        ("horloge", 300.0, 180.0, false),
        ("horloge-compacte", 170.0, 110.0, false),
        ("horloge-bandeau", 560.0, 100.0, false),
        ("horloge-texte-perso", 300.0, 180.0, true),
    ] {
        let mut inst = WidgetInstance { kind: "clock".into(), ..Default::default() };
        if styled {
            inst.text_styles
                .insert("time".into(), hub_core::TextStyle { bold: Some(true), color: Some("#FFD54F".into()), ..Default::default() });
            inst.text_styles.insert(
                "date".into(),
                hub_core::TextStyle { upper: Some(true), italic: Some(true), opacity: Some(0.5), ..Default::default() },
            );
        }
        let expected = reference(name);
        let card = rect(32.0, 32.0, w, h);
        let content = content_rect(card, "clock", true);
        let shape = WidgetShape::of(content.width, content.height, None);
        let actual = gpu
            .render(expected.width, expected.height, |_| {
                draw_card(
                    &gpu,
                    &Card {
                        bounds: card,
                        style: &inst.style,
                        theme: &theme,
                        backdrop: None,
                        sample: Rect::default(),
                        advanced: false,
                        pointer: Default::default(),
                        highlight: 0.0,
                    },
                )?;
                draw_clock(&gpu, content, shape, &inst.text_styles, "14:07", "mardi 15 décembre", false)
            })
            .unwrap();
        results.push((name, report_fine(name, &actual, &expected)));
    }
    for (name, d) in results {
        assert!(d.mean < 2.0 && d.visible < 0.05, "{name} : rendu trop différent de WPF : {d:?}");
    }
}

#[test]
fn reglages_horloge_texte_et_options_comme_wpf() {
    use hub_core::text_style::resolve;
    use hub_render::forms::{self, TextTab};
    use hub_render::widgets::CLOCK_PARTS;
    let gpu = Gpu::new(true).unwrap();
    let mut none = |_: &str, _: usize, _: Rect| Ok(());
    let labels = ["Heure", "Date"];
    let fonts = ["(Par défaut)"];
    let plain = resolve(&CLOCK_PARTS[0].defaults, None);
    let user = hub_core::TextStyle {
        bold: Some(true),
        italic: Some(true),
        color: Some("#FFD54F".into()),
        opacity: Some(0.6),
        ..Default::default()
    };
    let styled = resolve(&CLOCK_PARTS[0].defaults, Some(&user));
    let tab = |r| TextTab { parts: &labels, part: 0, relative: true, fonts: &fonts, font: 0, r };
    let options = || Some(forms::clock_options(false, false));
    let d = WidgetStyle::default();
    let results = [
        (
            "dialogue-horloge-texte",
            form_matches(
                &gpu,
                "dialogue-horloge-texte",
                &forms::widget_settings("Horloge", &d, Some(tab(&plain)), options(), 1),
                &mut none,
            ),
        ),
        (
            "dialogue-horloge-texte-perso",
            form_matches(
                &gpu,
                "dialogue-horloge-texte-perso",
                &forms::widget_settings("Horloge", &d, Some(tab(&styled)), options(), 1),
                &mut none,
            ),
        ),
        (
            "dialogue-horloge-options",
            form_matches(
                &gpu,
                "dialogue-horloge-options",
                &forms::widget_settings("Horloge", &d, Some(tab(&plain)), options(), 2),
                &mut none,
            ),
        ),
    ];
    for (name, d) in results {
        assert!(d.mean < 2.0 && d.visible < 0.05, "{name} : rendu trop différent de WPF : {d:?}");
    }
}

#[test]
fn spotify_comme_wpf() {
    use hub_core::{shape::WidgetShape, spotify::composition};
    use hub_render::spotify::{draw, LyricMotion, QueueRow, Scene, View};
    use hub_render::widgets::content_rect;

    let gpu = Gpu::new(true).unwrap();
    let theme = GlassTheme::default();
    let inst = WidgetInstance { kind: "spotify".into(), ..Default::default() };
    let cover = gpu.bitmap(&reference("pochette-essai")).unwrap();
    let lines = ["Waiting in a car", "Waiting for a ride in the dark", "", "The night city grows", "Look and see her eyes, they glow"]
        .map(String::from);
    let queue =
        [("Wait", "M83"), ("Outro", "M83"), ("Reunion", "M83, Mai Lan")].map(|(title, artist)| QueueRow { title, artist, cover: None });
    let mut results = Vec::new();
    for (name, mode, w, h, playing, has_track) in [
        ("spotify-vide", None, 360.0, 560.0, false, false),
        ("spotify-vinyle", None, 360.0, 560.0, false, true),
        ("spotify-vinyle-lecture", None, 360.0, 560.0, true, true),
        ("spotify-mini", None, 420.0, 150.0, true, true),
        ("spotify-anneau", Some("ring"), 360.0, 520.0, false, true),
        ("spotify-pile", Some("stack"), 360.0, 520.0, false, true),
        ("spotify-paroles", Some("lyrics"), 360.0, 420.0, true, true),
        ("spotify-file", Some("queue"), 360.0, 420.0, false, true),
        ("spotify-file-vide", Some("queue"), 360.0, 420.0, false, false),
    ] {
        let expected = reference(name);
        let card = rect(32.0, 32.0, w, h);
        let content = content_rect(card, &inst.kind, true);
        let shape = WidgetShape::of(content.width, content.height, None);
        let layout = composition(mode, Some(shape), false);
        let view = View {
            mode: layout.mode,
            lyrics: layout.lyrics,
            queue: layout.queue,
            styles: &inst.text_styles,
            title: if has_track { "Midnight City" } else { "Spotify n'est pas ouvert" },
            artist: if has_track { "M83" } else { "Lance une musique dans Spotify" },
            elapsed: if has_track { "1:24" } else { "" },
            remaining: if has_track { "-2:39" } else { "" },
            cover: has_track.then_some(&cover),
            reserve_lyrics: false,
            cover_in: 1.0,
            progress: if has_track { 0.35 } else { 0.0 },
            playing,
            enabled: has_track,
            spin: 0.0,
            slide: if playing { 34.0 } else { 0.0 },
            back_left: None,
            back_right: None,
            lines: if mode == Some("lyrics") { &lines } else { &[] },
            lyric: LyricMotion::still(if mode == Some("lyrics") { 1 } else { -1 }),
            has_track,
            upcoming: if layout.queue && has_track { &queue } else { &[] },
            connected: false,
            chrome: 1.0,
            logo: None,
            // ConfigureGraphics : le rendu de référence se fait avec active = false.
            advanced: false,
            hover: None,
            press: None,
            smoked: false,
            glow: 1.0,
            glow_out: None,
        };
        let render = |recorded: bool| {
            gpu.render(expected.width, expected.height, |_| {
                draw_card(
                    &gpu,
                    &Card {
                        bounds: card,
                        style: &inst.style,
                        theme: &theme,
                        backdrop: None,
                        sample: Rect::default(),
                        advanced: false,
                        pointer: Default::default(),
                        highlight: 0.0,
                    },
                )?;
                if recorded {
                    Scene::record(&gpu, content, &view)?.draw(&gpu, view.spin, view.slide)
                } else {
                    draw(&gpu, content, &view).map(|_| ())
                }
            })
            .unwrap()
        };
        let actual = render(false);
        // enregistré puis rejoué (ce que fait le hub) : la même image, aux arrondis près
        let d = report(&format!("{name}-rejoue"), &render(true), &actual);
        assert!(d.max <= 2, "{name} : l'enregistrement change l'image : {d:?}");
        results.push((name, report_fine(name, &actual, &expected)));
    }
    for (name, d) in results {
        assert!(d.mean < 2.0 && d.visible < 0.05, "{name} : rendu trop différent de WPF : {d:?}");
    }
}

#[test]
fn reglages_spotify_options_comme_wpf() {
    use hub_core::text_style::resolve;
    use hub_render::forms::{self, TextTab};
    use hub_render::spotify::PARTS;
    let gpu = Gpu::new(true).unwrap();
    let mut none = |_: &str, _: usize, _: Rect| Ok(());
    let labels: Vec<&str> = PARTS.iter().map(|p| p.label).collect();
    let fonts = ["(Par défaut)"];
    let plain = resolve(&PARTS[0].defaults, None);
    let tab = TextTab { parts: &labels, part: 0, relative: false, fonts: &fonts, font: 0, r: &plain };
    let d = WidgetStyle::default();
    let vinyl = hub_core::spotify::MODES.iter().position(|m| m.0 == "vinyl").unwrap();
    let scenes = [
        ("dialogue-spotify-options", forms::spotify_options(0, false, "", "Compte non connecté.", true)),
        (
            "dialogue-spotify-options-connecte",
            forms::spotify_options(vinyl, true, "0123456789abcdef0123456789abcdef", "Compte connecté.", true),
        ),
    ];
    for (name, options) in scenes {
        let tab = TextTab { ..tab };
        let d = form_matches(&gpu, name, &forms::widget_settings("Spotify", &d, Some(tab), Some(options), 2), &mut none);
        assert!(d.mean < 2.0 && d.visible < 0.05, "{name} : rendu trop différent de WPF : {d:?}");
    }
}

#[test]
fn meteo_et_horloge_meteo_comme_wpf() {
    use hub_core::shape::WidgetShape;
    use hub_render::weather::*;
    use hub_render::widgets::content_rect;
    let gpu = Gpu::new(true).unwrap();
    let theme = GlassTheme::default();
    let styles = Default::default();
    let mut results = Vec::new();
    let cells = [
        ("18 h", "🌧", "13°", Some("70 %")),
        ("19 h", "🌧", "12°", None),
        ("20 h", "⛅", "11°", Some("30 %")),
        ("21 h", "☁", "10°", None),
        ("22 h", "☀", "10°", None),
    ];
    let hours: Vec<HourCell> = cells.iter().map(|(l, g, t, r)| HourCell { label: l, glyph: g, temp: t, rain: *r }).collect();
    let scenes: [(&str, &str, f64, f64); 5] = [
        ("horloge-meteo", "clockweather", 420.0, 300.0),
        ("horloge-meteo-compacte", "clockweather", 220.0, 130.0),
        ("meteo", "weather", 300.0, 200.0),
        ("meteo-compacte", "weather", 170.0, 120.0),
        ("meteo-haute", "weather", 180.0, 320.0),
    ];
    for (name, kind, w, h) in scenes {
        let inst = WidgetInstance { kind: kind.into(), ..Default::default() };
        let expected = reference(name);
        let card = rect(32.0, 32.0, w, h);
        let content = content_rect(card, kind, true);
        let shape = WidgetShape::of(content.width, content.height, None);
        let actual = gpu
            .render(expected.width, expected.height, |_| {
                draw_card(
                    &gpu,
                    &Card {
                        bounds: card,
                        style: &inst.style,
                        theme: &theme,
                        backdrop: None,
                        sample: Rect::default(),
                        advanced: false,
                        pointer: Default::default(),
                        highlight: 0.0,
                    },
                )?;
                if kind == "weather" {
                    draw_weather(
                        &gpu,
                        content,
                        &WeatherView { styles: &styles, shape, glyph: "🌧", temp: "13°", label: "Pluie", place: "Brest" },
                    )
                } else {
                    let v = ClockWeatherView {
                        styles: &styles,
                        compact: shape.size == hub_core::shape::WidgetSizeClass::Compact,
                        time: "14:07",
                        date: "mardi 15 décembre",
                        glyph: "🌧",
                        temp: "13°",
                        desc: "Pluie · 9° / 15°",
                        place: "Brest · pluie 80 %",
                        loaded: true,
                        hours: &hours,
                    };
                    draw_clock_weather(&gpu, content, &v)
                }
            })
            .unwrap();
        results.push((name, report_fine(name, &actual, &expected)));
    }
    for (name, d) in &results {
        println!("{name} : {d:?}");
    }
    for (name, d) in results {
        assert!(d.mean < 2.0 && d.visible < 0.05, "{name} : rendu trop différent de WPF : {d:?}");
    }
}
