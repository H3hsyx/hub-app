//! Comparatif hors écran des cartes du pilote avec les mêmes données à chaque ligne.
use hub_core::{
    calendar as cal,
    clock::LocalTime,
    color::Color,
    primitives::{rect, Point},
    shape::WidgetShape,
    theme::GlassTheme,
    weather::{Day, Forecast, Hour, Now},
    WidgetStyle,
};
use hub_render::{
    calendar, compact as ui,
    dialog::style,
    glass::{create_backdrop, rf, Card},
    image::{save_png, Image},
    smoked::{draw_smoked, scene_backdrop, scope},
    text::draw_text,
    weather, widgets, Gpu,
};
use windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_LINEAR;
fn main() -> windows::core::Result<()> {
    let gpu = Gpu::new(true)?;
    let g = &gpu;
    let out = std::path::Path::new("target/verre");
    std::fs::create_dir_all(out).unwrap();
    let (w, h) = (1942, 1696);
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
    let time = LocalTime { year: 2026, month: 4, day: 4, weekday: 6, hour: 16, minute: 24, second: 12 };
    let days: Vec<_> = cal::month_grid(2026, 4).into_iter().map(|d| (d.2 as u32, d.1 == 4, d == (2026, 4, 4))).collect();
    let styles = Default::default();
    let cv = calendar::View { month: "Avril 2026", styles: &styles, days: &days, hover: None, scale: [1.; 2] };
    let fc = Forecast {
        night: false,
        now: Now { temperature: 18., code: 1 },
        min: Some(9.),
        max: Some(21.),
        rain: None,
        hours: [18., 18., 17., 16., 15., 14.]
            .into_iter()
            .enumerate()
            .map(|(i, temperature)| Hour {
                night: i >= 4,
                temperature,
                code: [1, 0, 0, 1, 3, 3][i],
                rain: None,
                time: (2026, 4, 4, 16 + i as i64),
            })
            .collect(),
        days: [(0, 21., 10.), (1, 20., 11.), (61, 16., 8.), (3, 17., 10.), (0, 19., 9.)]
            .into_iter()
            .enumerate()
            .map(|(weekday, (code, max, min))| Day { weekday, code, min, max })
            .collect(),
    };
    for (k, title) in [("clock", "Horloge"), ("calendar", "Calendrier"), ("weather", "Météo")] {
        let img = g.render_bitmap(w, h, 1., |dc| {
            // SAFETY: fond opaque dans la cible active.
            unsafe {
                dc.DrawBitmap(&source, Some(&rf(rect(0., 0., w as f64, h as f64))), 1., D2D1_INTERPOLATION_MODE_LINEAR, None, None);
            }
            let label = |s: &str, x, y, pt| draw_text(g, s, &style(pt, 600, Color::WHITE), x, y, None);
            label(title, 20., 24., 22.)?;
            let mut x = 182.;
            for (i, (width, height)) in ui::SIZES.into_iter().enumerate() {
                label(["Petit   1 × 1", "Moyen   2 × 1", "Grand   2 × 2", "Très grand   4 × 2"][i], x, 28., 17.)?;
                for j in 0..4 {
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
                    } else if k == "weather" && a == 2 {
                        ui::weather_surface(g, b, Some((fc.now.code, fc.night)))?;
                    } else {
                        ui::surface(g, b, k, a, Some(&bd), sample)?;
                    }
                    let r = widgets::content_rect(b, k, true);
                    let shape = WidgetShape::of(r.width, r.height, None);
                    let wv =
                        weather::WeatherView { styles: &styles, shape, glyph: "⛅", temp: "18°", label: "Peu nuageux", place: "Paris" };
                    scope(true, || match (k, j) {
                        ("clock", 0) => widgets::draw_clock(g, r, shape, &styles, "16:24", "samedi 4 avril", true),
                        ("clock", _) => ui::clock_card(g, r, &time, &styles, &[("surface".into(), ui::LOOKS[a].into())].into()),
                        ("calendar", 0) => calendar::draw(g, r, &cv).map(|_| ()),
                        ("calendar", _) => ui::calendar(g, r, &cv, (2026, 4), (2026, 4, 4), a).map(|_| ()),
                        (_, 0) => weather::draw_weather(g, r, &wv),
                        _ => ui::weather(g, r, &wv, Some(&fc), a),
                    })?;
                }
                x += width + 24.;
            }
            Ok(())
        })?;
        save_png(&g.read(&img)?, &out.join(format!("Hub-{k}.png")))?;
    }
    let weather_img = g.render_bitmap(w, h, 1., |dc| {
        // SAFETY: fond opaque dans la cible active.
        unsafe {
            dc.DrawBitmap(&source, Some(&rf(rect(0., 0., w as f64, h as f64))), 1., D2D1_INTERPOLATION_MODE_LINEAR, None, None);
        }
        let label = |s: &str, x, y, pt| draw_text(g, s, &style(pt, 600, Color::WHITE), x, y, None);
        label("Météo", 20., 24., 22.)?;
        let mut x = 182.;
        for (i, (width, height)) in ui::SIZES.into_iter().enumerate() {
            label(["Petit   1 × 1", "Moyen   2 × 1", "Grand   2 × 2", "Très grand   4 × 2"][i], x, 28., 17.)?;
            for (j, (city, code, night, temp, hour)) in
                [("Nice", 0, false, 21., 10), ("Paris", 3, false, 16., 13), ("Brest", 61, false, 12., 15), ("Lyon", 0, true, 10., 22)]
                    .into_iter()
                    .enumerate()
            {
                let y = 80. + 404. * j as f64;
                if i == 0 {
                    label(["Soleil", "Couvert", "Pluie", "Nuit"][j], 20., y + 187., 18.)?;
                }
                let b = rect(x, y + (404. - height) / 2., width, height);
                let r = widgets::content_rect(b, "weather", true);
                let mut data = fc.clone();
                data.night = night;
                data.now = Now { temperature: temp, code };
                data.max = Some([24., 17., 14., 19.][j]);
                for (idx, item) in data.hours.iter_mut().enumerate() {
                    item.time.3 = (hour + idx as i64) % 24;
                    item.night = night || item.time.3 >= 20;
                    item.code = if idx >= 4 && code == 61 { 3 } else { code };
                    item.temperature = temp
                        + [[0., 1., 1., 2., 3., 3.], [0., 1., 1., 0., -1., -2.], [0., 0., -1., -1., 0., 0.], [0., 0., -1., -2., -2., -3.]]
                            [j][idx];
                }
                let (desc, glyph) = hub_core::weather::describe(code);
                let temp = hub_core::weather::format_temp(temp);
                let v = weather::WeatherView {
                    styles: &styles,
                    shape: WidgetShape::of(r.width, r.height, None),
                    glyph,
                    temp: &temp,
                    label: if night { "Ciel dégagé" } else { desc },
                    place: city,
                };
                ui::weather_surface(g, b, Some((code, night)))?;
                ui::weather(g, r, &v, Some(&data), 2)?;
            }
            x += width + 24.;
        }
        Ok(())
    })?;
    save_png(&g.read(&weather_img)?, &out.join("Hub-conditions.png"))?;
    let items = ui::menu(rect(0., 0., 368., 368.), 1);
    let menu = hub_render::navigation::Menu { items: &items, hover: Some(7) };
    let size = menu.size();
    let img = g.render_bitmap(size.width as u32, size.height as u32, 1., |_| menu.draw(g))?;
    save_png(&g.read(&img)?, &out.join("Hub-menu.png"))?;
    Ok(())
}
