//! Cartes locales. Les rectangles retournés servent aussi aux clics.
use crate::{compact::text, dialog::style, navigation::fill, text::draw_text, Gpu};
use hub_core::{
    color::Color,
    primitives::{rect, Rect},
};
use windows::{core::Result, Win32::Graphics::Direct2D::ID2D1Bitmap1};

pub fn photo(g: &Gpu, r: Rect, img: &ID2D1Bitmap1) -> Result<()> {
    let brush = crate::spotify::image_brush(g, img, r)?;
    if let Some(shape) = crate::icons::geometry(g, &crate::compact::outline(r, r.y))? {
        // SAFETY: forme et pinceau du même contexte.
        unsafe {
            g.dc.FillGeometry(&shape, &brush, None);
        }
    }
    Ok(())
}
pub fn battery(g: &Gpu, r: Rect, percent: Option<u8>, plugged: bool) -> Result<()> {
    let side = r.width > r.height * 1.65;
    let d = if side { r.height * 0.86 } else { r.width.min(r.height) * 0.66 };
    let cx = if side { r.x + r.width * 0.245 } else { r.x + r.width / 2. };
    let cy = r.y + r.height * if side { 0.5 } else { 0.36 };
    let color = match percent {
        None => [120, 177, 177, 185],
        Some(0..=19) if !plugged => [255, 255, 86, 76],
        _ => [255, 59, 224, 116],
    };
    use crate::glass::{rgba, solid, v2};
    let active = solid(&g.dc, rgba(color[0], color[1], color[2], color[3]))?;
    let track = solid(&g.dc, rgba(36, 255, 255, 255))?;
    use windows::Win32::Graphics::Direct2D::{Common::*, *};
    {
        let r = d * 0.45;
        let f = percent.unwrap_or(0) as f64 / 100.;
        let width = (0.078 * d) as f32;
        // SAFETY: géométrie et pinceaux créés sur le contexte actif.
        unsafe {
            let e = D2D1_ELLIPSE { point: v2(cx, cy), radiusX: r as f32, radiusY: r as f32 };
            g.dc.DrawEllipse(&e, &track, width, None);
            if f >= 1. {
                g.dc.DrawEllipse(&e, &active, width, None);
            } else if f > 0. {
                let a = f * std::f64::consts::TAU;
                let end = v2(cx + r * a.sin(), cy - r * a.cos());
                let path = g.factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(v2(cx, cy - r), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: end,
                    size: D2D_SIZE_F { width: r as f32, height: r as f32 },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: if f > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                let style = g.factory.CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES1 { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, ..Default::default() },
                    None,
                )?;

                g.dc.DrawGeometry(&path, &active, width, &style);
            }
        }
    }
    text(
        g,
        &percent.map_or("PC".to_owned(), |p| format!("{p} %")),
        rect(cx - d * 0.4, cy - d * 0.2, d * 0.8, d * 0.4),
        d * 0.22,
        600,
        Color::WHITE,
    )?;
    let label = if percent.is_none() {
        "Batterie absente"
    } else if plugged {
        "Sur secteur"
    } else {
        "Sur batterie"
    };
    let b = if side {
        rect(r.x + r.width * 0.5, r.y, r.width * 0.5, r.height)
    } else {
        rect(r.x, r.y + r.height * 0.74, r.width, r.height * 0.22)
    };
    text(g, label, b, (d * 0.15).clamp(12., 22.), 500, Color::WHITE)
}
pub fn clocks(g: &Gpu, r: Rect, cities: &[(String, u16, u16)]) -> Result<()> {
    if cities.is_empty() {
        return text(g, "Vérifie les villes", r, 15., 500, Color::WHITE);
    }
    let cols = if r.width > r.height * 1.5 {
        cities.len().min(4)
    } else if cities.len() == 1 {
        1
    } else {
        2
    };
    let rows = cities.len().div_ceil(cols);
    let (w, h) = (r.width / cols as f64, r.height / rows as f64);
    for (i, (name, hour, min)) in cities.iter().enumerate() {
        let x = r.x + (i % cols) as f64 * w;
        let y = r.y + (i / cols) as f64 * h;
        let d = (w * 0.89).min(h * 0.61);
        let (cx, cy) = (x + w / 2., y + h * 0.34);
        let day = (6..19).contains(hour);
        let ink = if day { [255, 31, 33, 38] } else { [255, 250, 250, 250] };
        fill(g, rect(cx - d / 2., cy - d / 2., d, d), d / 2., if day { [255, 251, 250, 248] } else { [255, 58, 60, 67] })?;
        for j in 0..12 {
            let a = j as f64 * std::f64::consts::TAU / 12.;
            let z = (d * 0.024).max(1.);
            fill(g, rect(cx + a.sin() * d * 0.425 - z / 2., cy - a.cos() * d * 0.425 - z / 2., z, z), z / 2., ink)?;
        }
        for (turn, len) in [((*hour as f64 + *min as f64 / 60.) / 12., 0.26), (*min as f64 / 60., 0.36)] {
            let a = turn * std::f64::consts::TAU;
            let line = crate::glass::solid(&g.dc, crate::glass::rgba(255, ink[1], ink[2], ink[3]))?;
            // SAFETY: dessin dans le contexte actif.
            unsafe {
                g.dc.DrawLine(
                    crate::glass::v2(cx, cy),
                    crate::glass::v2(cx + a.sin() * d * len, cy - a.cos() * d * len),
                    &line,
                    (d * 0.035).max(1.) as f32,
                    None,
                );
            }
        }
        let pt = (h * 0.13).min(w * 0.185).clamp(9., 19.);
        text(g, name, rect(x, y + h * 0.67, w, h * 0.16), pt, 600, Color::WHITE)?;
        text(g, &format!("{hour:02}:{min:02}"), rect(x, y + h * 0.83, w, h * 0.16), pt, 400, Color::rgb(208, 209, 221))?;
    }
    Ok(())
}
pub fn list(g: &Gpu, r: Rect, files: bool, native: bool, items: &[(String, bool)], offset: usize) -> Result<Vec<(Rect, u32)>> {
    let ink = if native { Color::rgb(31, 32, 36) } else { Color::WHITE };
    let blue = if native { Color::rgb(0, 105, 219) } else { Color::rgb(123, 195, 255) };
    let n = if files { items.len() } else { items.iter().filter(|t| !t.1).count() };
    let title = if files { "Fichiers" } else { "Rappels" };
    draw_text(g, title, &style(19., 650, blue), r.x, r.y, Some((r.width - 32.).max(1.)))?;
    text(g, &n.to_string(), rect(r.right() - 30., r.y, 30., 25.), 20., 650, blue)?;
    let mut hits = vec![];
    if items.is_empty() {
        text(g, "Clic droit · Réglages", rect(r.x, r.y + 28., r.width, (r.height - 28.).max(1.)), 14., 500, ink)?;
        return Ok(hits);
    }
    let cols = if r.width >= 470. { 2 } else { 1 };
    let rows = ((r.height - 32.) / 36.).floor().max(1.) as usize;
    let w = r.width / cols as f64;
    let h = ((r.height - 32.) / rows as f64).min(55.);
    let start = offset.min(items.len().saturating_sub(rows * cols));
    for (j, (s, done)) in items.iter().skip(start).take(rows * cols).enumerate() {
        let x = r.x + (j % cols) as f64 * w;
        let y = r.y + 32. + (j / cols) as f64 * h;
        let b = rect(x, y, w, h);
        let mark = if files {
            "▤"
        } else if *done {
            "●"
        } else {
            "○"
        };
        text(g, mark, rect(x, y, 23., h), 22., 500, blue)?;
        draw_text(
            g,
            s,
            &style(14., 500, if *done { Color::rgb(139, 142, 151) } else { ink }),
            x + 29.,
            y + (h - 19.) / 2.,
            Some((w - 34.).max(1.)),
        )?;
        fill(g, rect(x + 29., y + h - 1., (w - 36.).max(1.), 1.), 0., if native { [24, 0, 0, 0] } else { [30, 255, 255, 255] })?;
        hits.push((b, (j + start) as u32));
    }
    Ok(hits)
}
