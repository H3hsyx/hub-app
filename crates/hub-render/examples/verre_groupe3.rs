//! Rendus hors écran du groupe 3, avec des données de démonstration.
use hub_core::primitives::{rect, Point, Rect};
use hub_core::shape::WidgetShape;
use hub_core::theme::GlassTheme;
use hub_core::WidgetStyle;
use hub_render::glass::{create_backdrop, rf, Card};
use hub_render::image::{save_png, Image};
use hub_render::smoked::{draw_smoked, draw_smoked_highlight, scene_backdrop, scope};
use hub_render::widgets::content_rect;
use hub_render::Gpu;
use hub_render::{collection as co, spotify as sp, twitch as tw, youtube as yt};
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
    let (w, h) = (1312u32, 912u32);
    let bg = backdrop(w, h);
    let mut bd = create_backdrop(&gpu, &bg, 1.0)?;
    let src = gpu.bitmap(&bg)?;
    bd.scene = Some(scene_backdrop(&gpu, &src, (w as f64, h as f64), 0.0, 0.0)?);

    let mut image = Image::new(480, 270);
    for (i, p) in image.pixels.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i % 480) as f64, (i / 480) as f64);
        let t = (y / 184.).min(1.);
        let mut rgb = [(69. + 176. * t) as u8, (105. + 90. * t) as u8, (136. + 15. * t) as u8];
        if (x - 290.).hypot(y - 103.) < 27. {
            rgb = [255, 240, 201]
        }
        for j in 0..3 {
            let f = j as f64;
            if y > 100. + 26. * f + ((x * 0.026 + f).sin() * 23. + (x * 0.077).cos() * 6.) + 50. * (1. - (x - 240.).abs() / 240.) {
                rgb = [[102, 107, 125], [55, 76, 88], [24, 46, 57]][j]
            }
        }
        if y > 189. && (x - 245.).abs() < (y - 185.) * 3. + 38. {
            rgb = [47, 79, 93];
            if (x - 290.).abs() < 16. + 10. * (y * 1.1).sin() && i / 480 % 5 == 0 {
                rgb = [220, 178, 143]
            }
        }
        p.copy_from_slice(&[rgb[2], rgb[1], rgb[0], 255]);
    }
    let thumb = gpu.bitmap(&image)?;
    let cover = gpu.bitmap(&backdrop(200, 200))?;
    let lines =
        ["La ville s’éveille", "Un dernier train traverse le matin", "La lumière sur les vitres", "Au loin la mer"].map(str::to_string);
    let player = |mode| sp::View {
        mode,
        lyrics: mode == "lyrics",
        queue: false,
        styles: &styles,
        title: "Ligne de crête",
        artist: "Atlas",
        elapsed: "1:24",
        remaining: "−2:39",
        cover: Some(&cover),
        reserve_lyrics: false,
        cover_in: 1.,
        progress: 0.35,
        playing: true,
        enabled: true,
        spin: 0.,
        slide: 0.,
        back_left: None,
        back_right: None,
        lines: &lines,
        lyric: sp::LyricMotion::still(1),
        has_track: true,
        upcoming: &[],
        connected: false,
        chrome: 1.,
        logo: None,
        advanced: true,
        hover: None,
        press: None,
        smoked: hub_render::smoked::active(),
        glow: 0.,
        glow_out: None,
    };
    // Icônes système facultatives, sans lire les notifications ou le profil de l'utilisateur.
    let apps = hub_sys::shell_apps::installed();
    let mut icons = std::collections::HashMap::new();
    let mut packages = std::collections::HashMap::new();
    for (name, package) in [
        ("Calculatrice", "microsoft.windowscalculator_"),
        ("Horloge", "microsoft.windowsalarms_"),
        ("Photos", "microsoft.windows.photos_"),
        ("Notes", "microsoft.windowsnotepad_"),
        ("Capture", "microsoft.screensketch_"),
        ("Sécurité Windows  ·  2  ⌄", ""),
    ] {
        packages.insert(name, package);
        if package.is_empty() {
            continue;
        }
        if let Some(app) = apps.iter().find(|app| app.id.to_ascii_lowercase().starts_with(package)) {
            if let Some(image) = hub_sys::shell_apps::display_logo(&app.id, 96)
                .or_else(|| hub_sys::shell_apps::packaged_logo(&app.id, 96))
                .and_then(|bytes| hub_render::image::decode(&bytes, 96).ok())
            {
                let image = image.fitted_icon();
                icons.insert(name, gpu.bitmap(&image)?);
            }
        }
    }
    let collection = |g: &Gpu, c: Rect, notices| {
        let tabs = if notices {
            vec!["Toutes", "Horloge", "Capture", "Sécurité Windows"]
        } else {
            vec!["Tout", "Applications", "Sites", "Favoris", "Récents"]
        };
        let data = if notices {
            vec![
                ("Horloge", "Le minuteur est terminé", "2 min"),
                ("Capture", "Image enregistrée", "18 min"),
                ("Sécurité Windows  ·  2  ⌄", "Résultats de l’analyse de Microsoft Defender", "2 j"),
            ]
        } else {
            vec![("Calculatrice", "", ""), ("Horloge", "", ""), ("Photos", "", ""), ("Notes", "", ""), ("Capture", "", "")]
        };
        let items: Vec<_> = data
            .iter()
            .map(|&(name, detail, age)| co::Item {
                name,
                app_id: packages[name],
                detail,
                age,
                icon: icons.get(name),
                marked: name == "Horloge",
            })
            .collect();
        co::draw(
            g,
            c,
            &co::View {
                styles: &styles,
                notices,
                tabs: &tabs.into_iter().map(str::to_string).collect::<Vec<_>>(),
                active: 0,
                items: &items,
                hover: None,
                scroll: 0.,
                status: "",
                allow: false,
                search: None,
            },
        )
        .map(|_| ())
    };
    type Painter<'a> = Box<dyn Fn(&Gpu, Rect, WidgetShape) -> windows::core::Result<()> + 'a>;
    let scenes: Vec<(&str, &str, Rect, Painter)> = vec![
        (
            "youtube",
            "",
            rect(24., 24., 456., 438.),
            Box::new(|g, c, _| {
                let chips = ["Toutes", "Altitude", "Escales"].map(|name| yt::Chip { name, avatar: None, selected: name == "Toutes" });
                yt::draw(
                    g,
                    c,
                    &yt::View {
                        styles: &styles,
                        new_count: 1,
                        chips: &chips,
                        body: yt::Body::Videos {
                            mode: "featured",
                            items: vec![yt::Item {
                                title: "Le lac à l’aube",
                                meta: "Altitude · 23 k vues · il y a 2 h",
                                row_meta: "Altitude",
                                thumb: Some(&thumb),
                                avatar: Some(&cover),
                                is_new: true,
                                zoom: 1.05,
                            }],
                        },
                        scroll: 0.,
                        opacity: 1.,
                    },
                )
                .map(|_| ())
            }),
        ),
        (
            "twitch",
            "",
            rect(500., 24., 396., 456.),
            Box::new(|g, c, _| {
                let live = [tw::Live {
                    login: "atlas",
                    name: "Atlas",
                    game: "Exploration",
                    title: "Traversée des fjords",
                    viewers: "1,9 k",
                    avatar: Some(&cover),
                }];
                let offline = ["Eido", "Mika", "Nova", "Yuki"].map(|login| tw::Offline { login, avatar: Some(&cover) });
                tw::draw(
                    g,
                    c,
                    &tw::View {
                        styles: &styles,
                        body: tw::Body::Lives {
                            layout: "center",
                            live: &live,
                            featured: 0,
                            thumb: Some(&thumb),
                            offline: &offline,
                            zoom: 1.,
                        },
                        scroll: 0.,
                        opacity: 1.,
                    },
                )
                .map(|_| ())
            }),
        ),
        ("spotify-lyrics", "", rect(916., 24., 372., 456.), Box::new(|g, c, _| sp::draw(g, c, &player("lyrics")).map(|_| ()))),
        ("music", "", rect(24., 482., 456., 164.), Box::new(|g, c, _| sp::draw_music(g, c, &player("mini")).map(|_| ()))),
        ("launcher", "", rect(24., 666., 474., 210.), Box::new(|g, c, _| collection(g, c, false))),
        ("notifications", "", rect(520., 510., 474., 328.), Box::new(|g, c, _| collection(g, c, true))),
    ];

    for (kind, name, _, paint) in &scenes {
        if !matches!(*kind, "calendar" | "weather") && !matches!(*name, "pc-tuiles" | "pc-graphiques") {
            common::board(&gpu, kind, paint)?;
        }
    }
    if std::env::var_os("HUB_EXTRAS").is_some() {
        use hub_render::{compact, extras};
        let sheet = gpu.render(1168, 512, |dc| {
            // SAFETY: fond de la cible ouverte.
            unsafe {
                dc.Clear(Some(&windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F { r: 0.077, g: 0.071, b: 0.106, a: 1. }));
            }
            for (i, kind) in ["photos", "world", "battery", "reminders", "files", "spotify"].iter().enumerate() {
                let b = rect(16. + (i % 3) as f64 * 384., 16. + (i / 3) as f64 * 248., 368., 232.);
                let r = content_rect(b, kind, true);
                compact::surface(&gpu, b, kind, 2, None, b)?;
                match *kind {
                    "photos" => extras::photo(&gpu, b, &thumb)?,
                    "battery" => extras::battery(&gpu, r, Some(76), false)?,
                    "world" => extras::clocks(
                        &gpu,
                        r,
                        &[("Paris".into(), 17, 36), ("Londres".into(), 16, 36), ("New York".into(), 11, 36), ("Tokyo".into(), 1, 36)],
                    )?,
                    "spotify" => {
                        compact::album(&gpu, b, compact::album_color(&image).unwrap(), true)?;
                        scope(true, || {
                            let mut p = player("vinyl");
                            p.cover = Some(&thumb);
                            sp::draw(&gpu, r, &p).map(|_| ())
                        })?;
                    }
                    _ => {
                        let files = *kind == "files";
                        let names = if files {
                            ["Montage.mp4", "Vacances.jpg", "Planning.pdf", "Budget.xlsx"]
                        } else {
                            ["Préparer la réunion", "Envoyer les photos", "Réserver le studio", "Appeler Jules"]
                        };
                        extras::list(&gpu, r, files, true, &names.map(|name| (name.into(), name == "Envoyer les photos")), 0)?;
                    }
                }
            }
            Ok(())
        })?;
        return save_png(&sheet, &out.join("Hub-Nouveautes.png"));
    }
    common::board(&gpu, "spotify", |g, c, _| sp::draw(g, c, &player("vinyl")).map(|_| ()))?;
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
        save_png(&gpu.read(&img)?, &out.join(if smoked { "groupe3-verre-fume.png" } else { "groupe3-ancien-verre.png" }))?;
    }
    println!("rendus dans target/verre");
    Ok(())
}
