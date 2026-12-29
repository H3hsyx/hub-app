//! Compositions partagées du catalogue. Coordonnées en DIP.
use crate::{
    calendar::{View, NEXT, PREV, TODAY},
    glass::{rgba, solid, v2, Backdrop},
    navigation::fill,
    weather::{WeatherView, WEATHER_PARTS},
    widgets::{Part, Run, CLOCK_PARTS},
    Gpu,
};
use hub_core::{
    calendar as cal,
    clock::{self, LocalTime},
    color::Color,
    primitives::{rect, Rect},
    weather::{format_temp, Forecast},
    TextStyle,
};
use std::collections::BTreeMap;
use windows::core::Result;
type Styles = BTreeMap<String, TextStyle>;
pub const SIZES: [(f64, f64); 4] = [(176., 176.), (368., 176.), (368., 368.), (752., 368.)];
pub fn menu(r: Rect, a: usize) -> Vec<(&'static str, bool)> {
    let mut items = Vec::new();
    for (i, (label, checked)) in
        [("Petit", "✓ Petit"), ("Moyen", "✓ Moyen"), ("Grand", "✓ Grand"), ("Très grand", "✓ Très grand")].into_iter().enumerate()
    {
        let (w, h) = SIZES[i];
        items.push((if (r.width - w).abs() < 0.6 && (r.height - h).abs() < 0.6 { checked } else { label }, false));
    }
    for (i, (label, checked)) in [("Liquid Glass", "✓ Liquid Glass"), ("Tinté", "✓ Tinté"), ("Natif", "✓ Natif")].into_iter().enumerate()
    {
        items.push((if a == i { checked } else { label }, false));
    }
    items.extend([
        ("Personnaliser", false),
        ("Réglages", false),
        ("Dupliquer", false),
        ("Mettre devant", false),
        ("Modifier les widgets", false),
        ("Supprimer", true),
    ]);
    items
}
pub const LOOKS: [&str; 3] = ["glass", "tint", "native"];
pub fn pilot(k: &str) -> bool {
    hub_core::catalog::find(k).is_some()
}
pub fn look(o: &BTreeMap<String, String>) -> usize {
    LOOKS.iter().position(|k| o.get("surface").is_some_and(|s| s == k)).unwrap_or(0)
}
pub fn custom(k: &str, o: &BTreeMap<String, String>) -> Option<usize> {
    let a = look(o);
    (pilot(k) && a != 0).then_some(a)
}
fn palette(a: usize) -> (Color, Color) {
    match a {
        2 => (Color::rgb(31, 32, 37), Color::rgb(222, 50, 59)),
        1 => (Color::rgb(255, 244, 227), Color::rgb(255, 244, 227)),
        _ => (Color::WHITE, Color::WHITE),
    }
}
pub fn surface(g: &Gpu, r: Rect, k: &str, a: usize, bd: Option<&Backdrop>, sample: Rect) -> Result<()> {
    let (top, bottom, alpha) = if a == 1 {
        let mut sum = [0u32; 3];
        if let Some(source) = bd {
            for u in [0.2, 0.5, 0.8] {
                for v in [0.2, 0.5, 0.8] {
                    let mut p = [0; 4];
                    source.pixels.sample(sample.x + u * sample.width, sample.y + v * sample.height, &mut p, 255);
                    for i in 0..3 {
                        sum[i] += p[2 - i] as u32;
                    }
                }
            }
        }
        (sum.map(|x| (41 + x / 32) as u8), sum.map(|x| (26 + x / 37) as u8), 0.79)
    } else if matches!(k, "weather" | "clockweather") {
        return weather_surface(g, r, None);
    } else if k == "clock" {
        ([250, 249, 245], [233, 233, 231], 1.)
    } else {
        let (light, shade) = match k {
            "reminders" | "files" | "calendar" => ([255, 255, 255], [249, 249, 250]),
            "notes" => ([51, 48, 42], [28, 27, 26]),
            "timer" => ([44, 38, 33], [14, 14, 16]),
            "music" => ([178, 47, 83], [56, 19, 44]),
            "spotify" => ([23, 93, 67], [15, 20, 20]),
            "spotify-lyrics" => ([130, 51, 80], [62, 29, 66]),
            "twitch" => ([73, 41, 131], [23, 18, 40]),
            "youtube" => ([79, 34, 41], [22, 21, 24]),
            "tapo" => ([56, 42, 76], [25, 23, 36]),
            "discord" => ([68, 77, 164], [32, 35, 61]),
            "sites" => ([32, 93, 146], [18, 41, 79]),
            "apps" => ([63, 60, 118], [26, 30, 61]),
            "launcher" => ([43, 80, 116], [25, 32, 55]),
            "system" => ([60, 70, 94], [27, 33, 49]),
            "notifications" => ([69, 65, 84], [34, 33, 44]),
            _ => ([36, 39, 45], [11, 12, 16]),
        };
        (light, shade, 1.)
    };
    panel(g, r, top, bottom, alpha, a == 2 && k == "notes")
}
/// Filtre uniquement le premier plan. La teinte du bureau reste dans la surface.
pub fn foreground(g: &Gpu, look: usize, paint: impl FnOnce() -> Result<()>) -> Result<()> {
    if look != 1 {
        return paint();
    }
    use windows::Win32::Graphics::Direct2D::*;
    let list = crate::spotify::record(g, paint)?;
    // SAFETY: liste fermée sur le même périphérique et cible d'origine restaurée.
    unsafe {
        let gray = g.dc.CreateEffect(&CLSID_D2D1Saturation)?;
        gray.SetInput(0, &list, true);
        gray.SetValue(D2D1_SATURATION_PROP_SATURATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &0f32.to_le_bytes())?;
        g.dc.DrawImage(
            &gray.GetOutput()?,
            None,
            None,
            D2D1_INTERPOLATION_MODE_LINEAR,
            windows::Win32::Graphics::Direct2D::Common::D2D1_COMPOSITE_MODE_SOURCE_OVER,
        );
    }
    Ok(())
}
pub fn weather_surface(g: &Gpu, r: Rect, conditions: Option<(i64, bool)>) -> Result<()> {
    let (top, bottom) = match conditions {
        Some((0..=2, true)) => ([10, 18, 45], [40, 52, 87]),
        Some((_, true)) => ([23, 26, 39], [55, 64, 78]),
        Some((0..=1, false)) => ([12, 94, 174], [64, 153, 213]),
        Some((2, false)) => ([46, 99, 154], [106, 150, 185]),
        Some((45 | 48 | 71..=77 | 85 | 86, false)) => ([90, 111, 131], [128, 149, 164]),
        Some((95..=99, false)) => ([46, 44, 68], [80, 86, 111]),
        Some((51..=67 | 80..=82, false)) => ([48, 65, 84], [93, 117, 138]),
        _ => ([78, 96, 116], [117, 138, 155]),
    };
    panel(g, r, top, bottom, 1., false)
}
// Moyenne pondérée des tons visibles, en privilégiant les couleurs saturées.
pub fn album_color(img: &crate::image::Image) -> Option<[u8; 3]> {
    let mut sums = [0u64; 3];
    let mut weights = 0;
    for p in img.pixels.chunks_exact(4).step_by((img.pixels.len() / 4096).max(1)) {
        if p[3] < 180 {
            continue;
        }
        let rgb = [p[2], p[1], p[0]];
        let chroma = p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]);
        let weight = 16 + (chroma as u64).pow(2);
        for i in 0..3 {
            sums[i] += weight * rgb[i] as u64;
        }
        weights += weight;
    }
    (weights > 0).then(|| sums.map(|s| (s / weights) as u8))
}

pub fn album(g: &Gpu, r: Rect, rgb: [u8; 3], native: bool) -> Result<()> {
    let top = rgb.map(|c| (c as f64 * 0.52 + 12.) as u8);
    let bottom = rgb.map(|c| (c as f64 * 0.15 + 10.) as u8);
    panel(g, r, top, bottom, if native { 1. } else { 0.42 }, false)
}

pub(crate) fn outline(r: Rect, y: f64) -> String {
    let d = (r.width.min(r.height) * 0.245).min(55.);
    let path = |y: f64| {
        let (x, z, b) = (r.x, r.right(), y + r.height);
        let t = d * 0.215;
        format!(
            "M{} {y} H{} C{} {y} {z} {} {z} {} V{} C{z} {} {} {b} {} {b} H{} C{} {b} {x} {} {x} {} V{} C{x} {} {} {y} {} {y} Z",
            x + d,
            z - d,
            z - t,
            y + t,
            y + d,
            b - d,
            b - t,
            z - t,
            z - d,
            x + d,
            x + t,
            b - t,
            b - d,
            y + d,
            y + t,
            x + t,
            x + d
        )
    };
    path(y)
}
fn panel(g: &Gpu, r: Rect, top: [u8; 3], bottom: [u8; 3], alpha: f64, note: bool) -> Result<()> {
    let band = (41. / r.height.max(1.)).min(0.35) as f32;
    let brush = if note {
        crate::smoked::linear(
            &g.dc,
            r,
            "v",
            &[(0., [174, 116, 7], 1.), (band, [148, 94, 5], 1.), (band + 0.002, top, 1.), (1., bottom, 1.)],
        )?
    } else {
        crate::smoked::linear(&g.dc, r, "v", &[(0., top, alpha), (1., bottom, alpha)])?
    };
    for off in [4., 2., 0.] {
        if alpha < 0.5 && off > 0. {
            continue;
        }
        if let Some(shape) = crate::icons::geometry(g, &outline(r, r.y + off))? {
            // SAFETY: géométrie fermée et pinceau du contexte courant.
            unsafe {
                if off == 0. {
                    g.dc.FillGeometry(&shape, &brush, None)
                } else {
                    g.dc.FillGeometry(&shape, &solid(&g.dc, rgba(13, 0, 0, 0))?, None)
                }
            }
        }
    }
    Ok(())
}
fn format(r: Rect) -> usize {
    match (r.width >= r.height * 1.52, r.height >= 228., r.width >= 520.) {
        (true, true, true) => 3,
        (true, _, _) => 1,
        (_, true, _) if r.width >= 210. => 2,
        _ => 0,
    }
}
pub fn text(g: &Gpu, s: &str, r: Rect, pt: f64, weight: u16, c: Color) -> Result<()> {
    let mut st = crate::dialog::style(pt, weight, c);
    let w = crate::text::measure(s, &st)?.0;
    if w > r.width {
        st.size *= (r.width / w).max(0.7);
    }
    let (w, h) = crate::text::measure(s, &st)?;
    crate::text::draw_text(g, s, &st, r.x + (r.width - w).max(0.) / 2., r.y + (r.height - h) / 2., Some(r.width))
}
struct Ink<'a> {
    g: &'a Gpu,
    styles: &'a Styles,
}
impl Ink<'_> {
    fn put(&self, mut part: Part, s: &str, r: Rect, pt: f64, c: Color, left: bool) -> Result<()> {
        part.defaults.size = pt;
        let mut run = Run::new(&part, self.styles, s);
        if !self.styles.get(part.id).is_some_and(|s| s.color.is_some()) {
            run.r.color = c;
        }
        let (w, h) = run.size()?;
        if w <= 0. || h <= 0. || r.width <= 0. || r.height <= 0. {
            return Ok(());
        }
        run.r.size *= (r.width / w).min(r.height / h).clamp(0.01, 1.);
        let (w, h) = run.size()?;
        run.draw_in(self.g, if left { r.x } else { r.x + (r.width - w) / 2. }, r.y + (r.height - h) / 2., Some(r.width))
    }
}
fn circle(g: &Gpu, x: f64, y: f64, d: f64, c: Color, a: u8) -> Result<()> {
    fill(g, rect(x - d / 2., y - d / 2., d, d), d / 2., [a, c.r, c.g, c.b])
}
fn dial(g: &Gpu, x: f64, y: f64, d: f64, t: &LocalTime, a: usize, seconds: bool) -> Result<()> {
    let (c, _) = palette(a);
    circle(g, x, y, d, Color::WHITE, if a == 2 { 255 } else { 24 })?;
    let p = |i: f64, l: f64| {
        let v = i * std::f64::consts::TAU;
        (x + d * l * v.sin(), y - d * l * v.cos())
    };
    let ticks = solid(&g.dc, rgba(165, c.r, c.g, c.b))?;
    for i in 1..=60 {
        let (u, v) = p(i as f64 / 60., 0.46);
        let major = i % 5 == 0;
        let (sx, sy) = p(i as f64 / 60., if major { 0.426 } else { 0.442 });
        // SAFETY: graduations dans le contexte actif.
        unsafe {
            g.dc.DrawLine(v2(sx, sy), v2(u, v), &ticks, if major { (d * 0.010) as f32 } else { (d * 0.005).max(0.85) as f32 }, None);
        }
        if i % 5 == 0 {
            let (u, v) = p(i as f64 / 60., 0.37);
            text(g, &(i / 5).to_string(), rect(u - d * 0.071, v - d * 0.055, d * 0.142, d * 0.11), d * 0.106, 600, c)?;
        }
    }
    let minute = t.minute as f64 / 60.;
    for (angle, len, weight, color) in [
        ((t.hour as f64 + minute) / 12., 0.24, 0.031, c),
        (minute, 0.304, 0.023, c),
        (t.second as f64 / 60., 0.43, 0.009, if a == 2 { Color::rgb(251, 132, 27) } else { c }),
    ]
    .into_iter()
    .take(if seconds { 3 } else { 2 })
    {
        let (u, v) = p(angle, len);
        // SAFETY: segment dans la cible active.
        unsafe {
            g.dc.DrawLine(v2(x, y), v2(u, v), &solid(&g.dc, rgba(255, color.r, color.g, color.b))?, (weight * d) as f32, None);
        }
        circle(g, u, v, d * weight, color, 255)?;
    }
    circle(g, x, y, d * 0.055, c, 255)?;
    if a == 2 {
        circle(g, x, y, d * 0.023, Color::rgb(251, 132, 27), 255)?;
    }
    Ok(())
}
pub fn clock_card(g: &Gpu, r: Rect, t: &LocalTime, styles: &Styles, options: &BTreeMap<String, String>) -> Result<()> {
    let a = look(options);
    let (c, accent) = palette(a);
    let ink = Ink { g, styles };
    let f = format(r);
    let sec = options.get("seconds").is_some_and(|s| s == "true");
    let twelve = options.get("format").is_some_and(|s| s == "12h");
    let time = clock::time_text(t, twelve, sec);
    let date = clock::date_text(t);
    let (w, h) = (r.width, r.height);
    if w < 30. || h < 25. {
        return Ok(());
    }
    if f == 0 && !twelve && !options.get("digital").is_some_and(|s| s == "true") && styles.is_empty() && w.min(h) >= 90. && h < w * 1.45 {
        return dial(g, r.x + w / 2., r.y + h / 2., w.min(h), t, a, sec);
    }
    let mut b = r;
    if f != 0 {
        let size = match f {
            1 => h.min(w * 0.42),
            2 => w.min(h) * 0.64,
            _ => h.min(w * 0.44) * 0.95,
        };
        let vertical = f == 2;
        dial(g, if vertical { r.x + w / 2. } else { r.x + size / 2. }, r.y + if vertical { size / 2. } else { h / 2. }, size, t, a, sec)?;
        if vertical {
            b.y += size;
            b.height -= size;
        } else {
            b.x += size + 12.;
            b.width -= size + 12.;
        }
    }
    if f == 3 {
        text(g, &clock::DAYS[t.weekday as usize].to_uppercase(), rect(b.x, b.y + h * 0.1, b.width, h * 0.12), 18., 600, accent)?;
        b.y += h * 0.2;
        b.height *= 0.64;
    }
    let dt = if f == 3 { format!("{} {} {}", t.day, clock::MONTHS[t.month as usize - 1], t.year) } else { date };
    ink.put(CLOCK_PARTS[0], &time, rect(b.x, b.y + b.height * 0.08, b.width, b.height * 0.56), b.height * 0.51, c, false)?;
    ink.put(CLOCK_PARTS[1], &dt, rect(b.x, b.y + b.height * 0.64, b.width, b.height * 0.22), (b.width * 0.081).min(25.), c, false)
}

type Date = (i64, i64, i64);
pub fn calendar(g: &Gpu, r: Rect, v: &View, month: (i64, i64), today: Date, a: usize) -> Result<Vec<(Rect, u32)>> {
    let mut hits = Vec::new();
    let (c, accent) = palette(a);
    let ink = Ink { g, styles: v.styles };
    let mut parts = crate::calendar::PARTS;
    parts[0].defaults.weight = 650;
    parts[1].defaults.weight = 600;
    parts[1].defaults.opacity = 0.72;
    parts[2].defaults.weight = 500;
    let f = format(r);
    let (w, h) = (r.width, r.height);
    if w < 30. || h < 25. {
        return Ok(hits);
    }
    let mut b = r;
    if f == 1 {
        let side = w * 0.39;
        let weekday = clock::DAYS[(cal::days_from_civil(today.0, today.1, today.2) + 4).rem_euclid(7) as usize];
        text(g, &weekday.to_uppercase(), rect(r.x, r.y + h * 0.1, side, h * 0.19), 14., 600, accent)?;
        text(g, &today.2.to_string(), rect(r.x, r.y + h * 0.24, side, h * 0.56), h * 0.5, 300, c)?;
        text(g, clock::MONTHS[today.1 as usize - 1], rect(r.x, r.y + h * 0.77, side, h * 0.15), 14., 500, c)?;
        hits.push((rect(r.x, r.y, side, h), TODAY));
        b.x += side + 8.;
        b.width -= side + 8.;
    }
    let panels = if f == 3 { 2 } else { 1 };
    for index in 0..panels {
        let (y, m) = cal::add_months(month.0, month.1, index);
        let width = (b.width - 20. * (panels - 1) as f64) / panels as f64;
        let x = b.x + (width + 20.) * index as f64;
        let step = width / 7.;
        let header = (h * 0.15).min(42.);
        let button = header.min(width * 0.18);
        let title =
            if width < 185. && y == today.0 { clock::MONTHS[m as usize - 1].to_uppercase() } else { cal::title(y, m).to_uppercase() };
        let tag = rect(x, b.y, width - 2. * button, header);
        ink.put(parts[0], &title, tag, (header * 0.57).min(21.), accent, true)?;
        hits.push((tag, TODAY));
        if index == 0 {
            for (j, id) in [PREV, NEXT].into_iter().enumerate() {
                let btn = rect(x + width - button * (2 - j) as f64, b.y, button, header);
                if v.hover == Some(id) {
                    circle(g, btn.x + button / 2., btn.y + header / 2., button, c, 30)?;
                }
                text(g, if j == 0 { "‹" } else { "›" }, btn, button * 0.82 * v.scale[j], 500, c)?;
                hits.push((btn, id));
            }
        }
        let days = cal::month_grid(y, m);
        let rows = days.iter().rposition(|d| d.1 == m).unwrap_or(41) / 7 + 1;
        let row = (h - header) / (rows + 1) as f64;
        let pt = (row * 0.67).min(step * 0.60).min(21.);
        let names =
            if f == 2 && width >= 280. { ["Lun", "Mar", "Mer", "Jeu", "Ven", "Sam", "Dim"] } else { ["L", "M", "M", "J", "V", "S", "D"] };
        for (i, name) in names.into_iter().enumerate() {
            ink.put(parts[1], name, rect(x + i as f64 * step, b.y + header, step, row), pt * 0.85, c, false)?;
        }
        for (i, d) in days.into_iter().enumerate().filter(|(_, d)| d.1 == m) {
            let cell = rect(x + (i % 7) as f64 * step, b.y + header + (i / 7 + 1) as f64 * row, step, row);
            let mut col = if a == 2 && i % 7 >= 5 { Color::rgb(115, 115, 123) } else { c };
            if d == today {
                circle(g, cell.x + step / 2., cell.y + row / 2., row.min(step) * 0.98, accent, 255)?;
                col = if a == 2 { Color::WHITE } else { Color::rgb(40, 34, 32) };
            }
            ink.put(parts[2], &d.2.to_string(), cell, pt, col, false)?;
        }
    }
    Ok(hits)
}
fn sky(g: &Gpu, x: f64, y: f64, d: f64, code: i64, a: usize, night: bool) -> Result<()> {
    let sun = if a == 2 { Color::rgb(255, 215, 56) } else { Color::WHITE };
    if night && code <= 2 {
        let (mx, my, size) = if code == 0 { (x, y, d * 0.88) } else { (x + d * 0.2, y - d * 0.19, d * 0.58) };
        crate::icons::draw_path(g, "M20 15 A9 9 0 0 1 9 3 A10 10 0 1 0 20 15 Z", mx - size / 2., my - size / 2., size, Some(Color::WHITE))?;
        if code == 0 {
            return Ok(());
        }
    }
    if code == 0 {
        let rays = solid(&g.dc, rgba(255, sun.r, sun.g, sun.b))?;
        for i in 0..8 {
            let (s, c) = (std::f64::consts::TAU * i as f64 / 8.).sin_cos();
            let at = |r: f64| v2(x + d * r * s, y + d * r * c);
            // SAFETY: rayons du soleil dans la cible active.
            unsafe {
                g.dc.DrawLine(at(0.33), at(0.47), &rays, (d * 0.07) as f32, None);
            }
        }
        return circle(g, x, y, d * 0.5, sun, 255);
    }
    if matches!(code,45|48|71..=77|85|86|95..=99) {
        return text(g, hub_core::weather::describe(code).1, rect(x - d / 2., y - d / 2., d, d), d * 0.8, 400, sun);
    }
    if code <= 2 && !night {
        circle(g, x + d * 0.19, y - d * 0.21, d * 0.54, sun, 255)?;
    }

    let cy = y - if code > 50 { d * 0.12 } else { 0. };
    for (dx, dy, size) in [(-0.23, 0.07, 0.40), (-0.04, -0.04, 0.56), (0.2, 0.055, 0.43)] {
        circle(g, x + d * dx, cy + d * dy, d * size, Color::WHITE, 255)?;
    }
    fill(g, rect(x - d * 0.22, cy, d * 0.44, d * 0.27), d * 0.04, [255; 4])?;
    if code > 50 {
        for i in [-1., 0., 1.] {
            let xx = x + i * d * 0.205;
            let drop = if a == 2 { rgba(255, 123, 217, 255) } else { rgba(246, 255, 255, 255) };
            // SAFETY: trait court sous le nuage sur la cible courante.
            unsafe {
                g.dc.DrawLine(
                    v2(xx + d * 0.04, y + d * 0.23),
                    v2(xx - d * 0.04, y + d * 0.43),
                    &solid(&g.dc, drop)?,
                    (d * 0.077) as f32,
                    None,
                );
            }
        }
    }
    Ok(())
}
pub fn weather(g: &Gpu, r: Rect, v: &WeatherView, forecast: Option<&Forecast>, a: usize) -> Result<()> {
    let (w, h) = (r.width, r.height);
    if w < 4. || h < 4. {
        return Ok(());
    }
    let f = match format(r) {
        2 | 3 if forecast.is_none_or(|fc| fc.days.is_empty()) => {
            if w > h * 1.52 {
                1
            } else {
                0
            }
        }
        f => f,
    };
    let ink = Ink { g, styles: v.styles };
    let c = Color::WHITE;
    let mut top = r;
    let large = f >= 2;
    if f == 3 {
        top.width = w * 0.48;
    }
    let split = f != 0 && forecast.is_some_and(|fc| !fc.hours.is_empty());
    let head = if split {
        if f == 2 {
            h * 0.30
        } else {
            h * 0.53
        }
    } else {
        h
    };
    let x = r.x;
    let y = r.y;
    let width = top.width;
    let mut city = WEATHER_PARTS[4];
    city.defaults.opacity = 1.;
    city.defaults.weight = 600;
    ink.put(
        city,
        if v.place.is_empty() { "Météo" } else { v.place },
        rect(x, y, width * 0.78, head * 0.25),
        if large { 19. } else { 15. },
        c,
        true,
    )?;
    if v.temp.is_empty() {
        return ink.put(WEATHER_PARTS[3], v.label, rect(x, y + h * 0.34, w, h * 0.4), 16., c, true);
    }
    let tempbox = if f == 0 { rect(x, y + head * 0.2, width, head * 0.44) } else { rect(x, y + head * 0.22, width * 0.48, head * 0.7) };
    ink.put(WEATHER_PARTS[2], v.temp, tempbox, (head * 0.60).min(90.), c, true)?;
    if forecast.is_none() || v.styles.contains_key("glyph") {
        ink.put(WEATHER_PARTS[1], v.glyph, rect(x + width * 0.80, y, width * 0.20, head * 0.34), 36., c, false)?;
    } else if let Some(fc) = forecast {
        sky(g, x + width - 19., y + head * 0.17, (head * 0.34).min(36.), fc.now.code, a, fc.night)?;
    }
    let info = if f == 0 {
        rect(x, y + head * 0.63, width, head * 0.18)
    } else {
        rect(x + width * 0.47, y + head * 0.37, width * 0.53, head * 0.27)
    };
    ink.put(WEATHER_PARTS[3], v.label, info, if large { 17. } else { 14. }, c, f == 0)?;
    let Some(fc) = forecast else { return Ok(()) };
    if let (Some(lo), Some(hi)) = (fc.min, fc.max) {
        let s = format!("↑ {}   ↓ {}", format_temp(hi), format_temp(lo));
        let mut b = info;
        b.y += info.height;
        ink.put(WEATHER_PARTS[3], &s, b, if large { 15. } else { 12. }, c, f == 0)?;
    }
    if !split {
        return Ok(());
    }
    let hourly = if f == 2 { h * 0.245 } else { h - head };
    let sep = |b| fill(g, b, 0., [48, 255, 255, 255]);
    sep(rect(x, y + head, width, 1.))?;
    let n = fc.hours.len().min(6);
    for (i, hour) in fc.hours.iter().take(n).enumerate() {
        let col = width / n as f64;
        let xx = x + col * i as f64;
        let yy = y + head;
        let pt = (hourly * 0.19).min(16.);
        text(g, &format!("{} h", hour.time.3), rect(xx, yy + hourly * 0.04, col, hourly * 0.29), pt, 500, c)?;
        sky(g, xx + col / 2., yy + hourly * 0.49, (hourly * 0.31).min(29.), hour.code, a, hour.night)?;
        text(g, &format_temp(hour.temperature), rect(xx, yy + hourly * 0.66, col, hourly * 0.3), pt + 1., 600, c)?;
    }
    if large {
        let days = if f == 3 { rect(x + w * 0.53, y, w * 0.47, h) } else { rect(x, y + head + hourly, w, h - head - hourly) };
        if f == 3 {
            sep(rect(x + w * 0.505, y, 1., h))?;
        }
        let low = fc.days.iter().map(|d| d.min).fold(f64::INFINITY, f64::min);
        let high = fc.days.iter().map(|d| d.max).fold(f64::NEG_INFINITY, f64::max);
        let hh = days.height / fc.days.len().clamp(1, 5) as f64;
        for (i, d) in fc.days.iter().take(5).enumerate() {
            let l = days.x;
            let yy = days.y + hh * i as f64;
            let ww = days.width;
            let pt = if f == 2 { 14. } else { 18. };
            let day = clock::DAYS[d.weekday];
            let title = day[0..1].to_uppercase() + &day[1..];
            if i > 0 || f == 2 {
                sep(rect(l, yy, ww, 1.))?;
            }
            crate::text::draw_text(
                g,
                &title,
                &crate::dialog::style(pt, 500, c),
                l,
                yy + (hh - crate::dialog::line_height(pt)) / 2.,
                Some(ww * if a == 2 && ww >= 275. { 0.289 } else { 0.39 }),
            )?;
            if a == 2 && ww >= 275. {
                let cy = yy + hh * 0.5;
                sky(g, l + ww * 0.337, cy, (hh * 0.72).min(29.), d.code, a, false)?;
                text(g, &format_temp(d.min), rect(l + ww * 0.40, yy, ww * 0.14, hh), pt, 400, Color::rgb(223, 234, 244))?;
                let start = l + ww * 0.55;
                let width = ww * 0.29;
                let pos = |t: f64| start + (width - 5.) * (t - low) / (high - low).max(1.);
                fill(g, rect(start, cy - 2.5, width, 5.), 2.5, [50, 12, 24, 46])?;
                let color = if d.max < 10. {
                    [255, 135, 222, 255]
                } else if d.max < 18. {
                    [255, 119, 233, 206]
                } else if d.max < 26. {
                    [255, 255, 214, 99]
                } else {
                    [255, 255, 157, 79]
                };
                fill(g, rect(pos(d.min), cy - 2.5, (pos(d.max) - pos(d.min)).max(0.) + 5., 5.), 2.5, color)?;
                text(g, &format_temp(d.max), rect(l + ww * 0.86, yy, ww * 0.14, hh), pt, 600, c)?;
                continue;
            }
            sky(g, l + ww * 0.50, yy + hh / 2., (hh * 0.72).min(34.), d.code, a, false)?;
            for (j, t) in [d.max, d.min].iter().enumerate() {
                text(
                    g,
                    &format_temp(*t),
                    rect(l + ww * (0.66 + j as f64 * 0.17), yy, ww * 0.17, hh),
                    pt,
                    if j == 0 { 600 } else { 400 },
                    c,
                )?;
            }
        }
    }
    Ok(())
}

pub fn adaptive_scale(kind: &str, area: Rect, base: f64) -> f64 {
    let (w, h) = match kind {
        "tapo" => (214., 174.),
        "system" => (260., 130.),
        "pc" => (235., 92.),
        "clockweather" => (144., 144.),
        "apps" => (215., 108.),
        "spotify" if area.width > area.height * 1.6 => (340., 170.),
        "spotify" => (221., 221.),
        "music" => (220., 135.),
        "discord" => (286., 206.),
        "youtube" => (255., 210.),
        "twitch" => (225., 205.),
        "notifications" | "launcher" => (255., 166.),
        "spotify-lyrics" => (210., 218.),
        "sites" | "notes" => (160., 120.),
        _ => return base,
    };
    let limit = match (kind, format(area)) {
        ("clockweather", _) => 1.,
        ("spotify", 3) => 1.1,
        ("apps" | "system" | "music", 2) => 1.35,
        ("apps" | "system" | "music", 3) => 1.6,
        ("pc" | "notes" | "launcher" | "notifications" | "sites" | "discord" | "spotify-lyrics", 2) => 1.13,
        ("pc" | "notes" | "launcher" | "notifications" | "sites" | "discord" | "spotify-lyrics" | "twitch" | "youtube", 3) => 1.25,
        _ => 1.,
    };
    (base * limit).min((area.width / w).min(area.height / h).max(0.55))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::Menu;
    use hub_core::primitives::Point;
    #[test]
    fn presets_match_layout_and_checks() {
        for (i, (w, h)) in SIZES.into_iter().enumerate() {
            let bounds = rect(30., 45., w, h);
            for k in hub_core::catalog::ALL.iter().map(|w| w.id) {
                assert!(pilot(k));
                assert_eq!(format(crate::widgets::content_rect(bounds, k, true)), i);
            }
            for a in 0..3 {
                let items = menu(bounds, a);
                assert!(items[i].0.starts_with('✓'));
                assert!(items[a + 4].0.starts_with('✓'));
                assert_eq!(items.iter().filter(|item| item.0.starts_with('✓')).count(), 2);
            }
        }
    }
    #[test]
    fn catalog_surfaces_and_resize() {
        assert!(!pilot("unknown"));
        for k in hub_core::catalog::ALL.iter().map(|w| w.id) {
            assert_eq!(custom(k, &BTreeMap::new()), None);
            for (i, key) in LOOKS.iter().enumerate() {
                assert_eq!(custom(k, &[("surface".into(), key.to_string())].into()), (i != 0).then_some(i));
            }
            for (w, h) in SIZES.into_iter().chain([(40., 40.), (292., 111.)]) {
                let area = crate::widgets::content_rect(rect(0., 0., w, h), k, true);
                let scale = adaptive_scale(k, area, 1.);
                assert!(scale.is_finite() && scale > 0.);
            }
        }
    }
    #[test]
    fn free_resize_and_menu_targets() {
        let items = menu(rect(0., 0., 250., 170.), 0);
        assert!(items[..4].iter().all(|i| !i.0.starts_with('✓')));
        let m = Menu { items: &items, hover: None };
        let at = |y| m.item_at(Point { x: 50., y });
        assert_eq!(at(17.), None);
        assert_eq!(at(166.), None);
        let mut rows: Vec<_> = (0..m.size().height as usize).filter_map(|y| at(y as f64)).collect();
        rows.dedup();
        assert_eq!(rows, (0..items.len()).collect::<Vec<_>>());
        assert_eq!(custom("clockweather", &[("surface".into(), "native".into())].into()), Some(2));
    }
}
