//! Widget Mon PC (`PcWidget.cs`) : une mesure par ligne (compacte), par tuile (détaillée) ou par courbe (graphiques) ;
//! valeur, unité, tendance, détail, mini-graphique de l'historique réel. En verre fumé, la présentation compacte
//! ajoute une jauge fine entre le nom et la valeur (planche 00) et les tuiles prennent le verre intérieur.

use crate::glass::{rgba, rounded, solid, stops, v2};
use crate::gpu::Gpu;
use crate::spotify::ui;
use crate::text::{draw_text, measure};
use crate::widgets::{draw_header, header_height, Part, Run, HEADER_PART};
use hub_core::color::Color;
use hub_core::layout::TextStyle as UserStyle;
use hub_core::primitives::{rect, Rect};
use hub_core::shape::{WidgetShape, WidgetSizeClass};
use hub_core::text_style::{weight, TextDefaults};
use hub_core::theme::{INNER_RADIUS, META_SIZE, SECONDARY_SIZE};
use std::collections::BTreeMap;
use windows::core::{Interface, Result};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;

pub const PARTS: [Part; 3] = [
    HEADER_PART,
    Part { id: "names", label: "Noms", defaults: TextDefaults { size: META_SIZE, weight: weight::SEMI_BOLD, opacity: 0.7, upper: false } },
    Part { id: "values", label: "Valeurs", defaults: TextDefaults { size: 24.0, weight: weight::LIGHT, opacity: 1.0, upper: false } },
];

/// Une mesure prête à afficher.
pub struct Stat<'a> {
    pub key: &'static str,
    /// « 24 » ou « — » si indisponible
    pub value: &'a str,
    pub unit: &'a str,
    pub sub: &'a str,
    pub trend: i32,
    pub history: &'a [f64],
    pub max: f64,
    /// couleur du seuil (vert : normal)
    pub color: Color,
    /// part de la jauge (0-1) pour les mesures en pourcentage
    pub gauge: Option<f64>,
}

pub struct View<'a> {
    pub styles: &'a BTreeMap<String, UserStyle>,
    pub shape: WidgetShape,
    pub mode: &'a str,
    pub stats: &'a [Stat<'a>],
}

/// Valeur (couleur d'alerte au-delà des seuils), unité et tendance sur une ligne ; renvoie (largeur, hauteur).
fn value_line(gpu: &Gpu, s: &Stat, styles: &BTreeMap<String, UserStyle>, scale: f64, x: f64, y: f64, draw: bool) -> Result<(f64, f64)> {
    let mut v = Run::new(&PARTS[2], styles, s.value);
    v.r.size *= scale;
    if s.color != hub_core::pc::OK {
        v.r.color = s.color;
    }
    let (vw, vh) = v.size()?;
    let unit = ui(SECONDARY_SIZE, weight::NORMAL, 0.6);
    let (uw, uh) = if s.unit.is_empty() { (0.0, 0.0) } else { measure(s.unit, &unit)? };
    let arrow = match s.trend {
        1 => "▲",
        -1 => "▼",
        _ => "",
    };
    let trend = ui(SECONDARY_SIZE, weight::NORMAL, 0.7);
    let (aw, ah) = if arrow.is_empty() { (0.0, 0.0) } else { measure(arrow, &trend)? };
    let bottom = if scale < 1.0 { 1.0 } else { 4.0 };
    if draw {
        v.draw(gpu, x, y)?;
        if uw > 0.0 {
            draw_text(gpu, s.unit, &unit, x + vw + 3.0, y + vh - uh - bottom, None)?;
        }
        if aw > 0.0 {
            draw_text(gpu, arrow, &trend, x + vw + 3.0 + uw + 6.0, y + vh - ah - bottom - 1.0, None)?;
        }
    }
    let w = vw + if uw > 0.0 { 3.0 + uw } else { 0.0 } + if aw > 0.0 { 6.0 + aw } else { 0.0 };
    Ok((w, vh))
}

/// Mini-graphique de l'historique (récents à droite ; au début la courbe s'étire sur au moins 15 relevés).
fn sparkline(gpu: &Gpu, r: Rect, values: &[f64], max: f64, color: Color) -> Result<()> {
    if values.len() < 2 || r.width < 4.0 || r.height < 4.0 {
        return Ok(());
    }
    let max = if max > 0.0 { max } else { 1.0 };
    let step = r.width / (values.len().max(15) - 1) as f64;
    let x0 = r.right() - step * (values.len() - 1) as f64;
    // verre fumé : courbes neutres tant que tout va bien (pas de dominante colorée)
    let color = if crate::smoked::active() && color == hub_core::pc::OK { Color::rgb(0xF6, 0xF7, 0xF9) } else { color };
    let p = |i: usize| v2(x0 + i as f64 * step, r.bottom() - 1.0 - (values[i] / max).clamp(0.0, 1.0) * (r.height - 2.0));
    let dc = &gpu.dc;
    // SAFETY: géométries et pinceaux créés et utilisés pendant BeginDraw de l'appelant.
    unsafe {
        let build = |closed: bool| -> Result<ID2D1PathGeometry1> {
            let g = gpu.factory.CreatePathGeometry()?;
            let sink = g.Open()?;
            if closed {
                sink.BeginFigure(v2(x0, r.bottom()), D2D1_FIGURE_BEGIN_FILLED);
                (0..values.len()).for_each(|i| sink.AddLine(p(i)));
                sink.AddLine(v2(r.right(), r.bottom()));
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            } else {
                sink.BeginFigure(p(0), D2D1_FIGURE_BEGIN_HOLLOW);
                (1..values.len()).for_each(|i| sink.AddLine(p(i)));
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close()?;
            Ok(g)
        };
        let c = [color.r, color.g, color.b];
        let area = dc.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v2(r.x, r.y), endPoint: v2(r.x, r.bottom()) },
            None,
            &stops(dc, &[(0.0, [0x55, c[0], c[1], c[2]]), (1.0, [0, c[0], c[1], c[2]])])?,
        )?;
        dc.FillGeometry(&build(true)?, &area.cast::<ID2D1Brush>()?, None);
        let style =
            gpu.factory.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES1 { lineJoin: D2D1_LINE_JOIN_ROUND, ..Default::default() }, None)?;
        dc.DrawGeometry(&build(false)?, &solid(dc, rgba(255, c[0], c[1], c[2]))?, 1.6, &style);
    }
    Ok(())
}

/// Jauge fine du verre fumé : piste discrète, remplissage clair (ambre/rouge au-delà des seuils).
fn gauge(gpu: &Gpu, r: Rect, f: f64, color: Color) -> Result<()> {
    let dc = &gpu.dc;
    let fill = if color == hub_core::pc::OK { Color::rgb(0xF6, 0xF7, 0xF9) } else { color };
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe {
        dc.FillRoundedRectangle(&rounded(r, r.height / 2.0), &solid(dc, rgba(40, 0xF5, 0xF8, 0xFF))?);
        let w = r.width * f.clamp(0.0, 1.0);
        if w > 0.5 {
            dc.FillRoundedRectangle(&rounded(rect(r.x, r.y, w, r.height), r.height / 2.0), &solid(dc, rgba(230, fill.r, fill.g, fill.b))?);
        }
    }
    Ok(())
}

pub fn draw(gpu: &Gpu, content: Rect, v: &View) -> Result<()> {
    let smoked = crate::smoked::active();
    let mut top = content.y;
    if v.shape.size != WidgetSizeClass::Compact {
        draw_header(gpu, content.x, content.y, v.styles, "Mon PC", "pc", Color::rgb(0x1F, 0xA8, 0x6B), None)?;
        top += header_height(v.styles);
    }
    let area = rect(content.x, top, content.width, (content.bottom() - top).max(0.0));
    // shortcut: pas de défilement (le C# avait un ScrollViewer sans barre) ; ce qui dépasse est coupé, à ajouter si besoin
    // SAFETY: découpe retirée à la fin.
    unsafe { gpu.dc.PushAxisAlignedClip(&crate::glass::rf(area), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
    let count = v.stats.len().max(1);
    let cols = tile_columns(area.width, count);
    let fit = match v.mode {
        "graphs" => area.height / count as f64 >= 70. && area.width >= 210.,
        "compact" => true,
        _ => area.height / count.div_ceil(cols) as f64 >= 120. && area.width >= 160.,
    };
    let r = match v.mode {
        _ if smoked && !fit => compact(gpu, area, v, true),
        "compact" => compact(gpu, area, v, smoked),
        "graphs" => graphs(gpu, area, v),
        _ => tiles(gpu, area, v, smoked),
    };
    // SAFETY: découpe posée ci-dessus.
    unsafe { gpu.dc.PopAxisAlignedClip() };
    r
}

/// Ligne par mesure : nom à gauche, valeur (×0,62) à droite ; jauge entre les deux en verre fumé. Centré en hauteur.
fn compact(gpu: &Gpu, area: Rect, v: &View, smoked: bool) -> Result<()> {
    let mut rows = Vec::new();
    let row_space = area.height / v.stats.len().max(1) as f64;
    let larger = smoked && row_space >= 19.;
    let scale = if larger && row_space >= 21. && v.styles.get("values").and_then(|s| s.size).is_none() { 0.67 } else { 0.62 };
    for s in v.stats {
        let name = Run::glass(&PARTS[1], v.styles, hub_core::pc::label(s.key), if larger { 13. } else { META_SIZE });
        let (_, nh) = name.size()?;
        let (vw, vh) = value_line(gpu, s, v.styles, scale, 0.0, 0.0, false)?;
        let text_h = vh.max(nh);
        let h = if smoked { row_space.min(44.).max(text_h) } else { text_h + 4. };
        rows.push((name, nh, vw, h));
    }
    let total: f64 = rows.iter().map(|r| r.3).sum();
    let mut y = area.y + ((area.height - total) / 2.0).max(0.0);
    let name_w = if smoked { (area.width * 0.3).clamp(70.0, 130.0) } else { 0.0 };
    let value_w = rows.iter().map(|r| r.2).fold(0.0, f64::max);
    for (s, (name, nh, vw, h)) in v.stats.iter().zip(rows) {
        if smoked && y + h > area.bottom() + 0.01 {
            break;
        }
        name.draw_in(gpu, area.x, y + (h - nh) / 2.0, Some(if smoked { name_w } else { area.width - vw - 6.0 }))?;
        let (_, vh) = value_line(gpu, s, v.styles, scale, 0.0, 0.0, false)?;
        value_line(gpu, s, v.styles, scale, area.right() - vw, y + (h - vh) / 2.0, true)?;
        if smoked {
            let gx = area.x + name_w + 8.0;
            let gw = area.right() - value_w - 18.0 - gx;
            if let (Some(f), true) = (s.gauge, gw > 20.0) {
                gauge(gpu, rect(gx, y + h / 2.0 - 2., gw, 4.), f, s.color)?;
            }
        }
        y += h;
    }
    Ok(())
}

/// Conserve au moins 170 points par tuile dès la deuxième colonne.
fn tile_columns(width: f64, count: usize) -> usize {
    (if width >= 660. {
        3
    } else if width >= 340. {
        2
    } else {
        1
    })
    .min(count.max(1))
}
fn tiles(gpu: &Gpu, area: Rect, v: &View, smoked: bool) -> Result<()> {
    let n = v.stats.len().max(1);
    let wide = v.shape.size == WidgetSizeClass::Large && !v.shape.vertical;
    let cols = if smoked { tile_columns(area.width, n) } else { (if wide { 3 } else { 2 }).min(n) };
    let cell_w = area.width / cols as f64;
    let meta = ui(META_SIZE, weight::NORMAL, 0.55);
    let (_, mh) = measure("Ag", &meta)?;
    let (_, nh) = Run::new(&PARTS[1], v.styles, "AG").size()?;
    let (_, vh) = Run::new(&PARTS[2], v.styles, "0").size()?;
    let tile_h = 10.0 + nh + 2.0 + vh + mh + 6.0 + 30.0 + 8.0;
    let tile_h = if smoked { ((area.height + 8.) / n.div_ceil(cols) as f64 - 8.).min(tile_h + 60.) } else { tile_h };
    if smoked && tile_h < 10. + nh + 2. + vh + mh + 6. + 18. + 8. {
        return compact(gpu, area, v, true);
    }
    for (i, s) in v.stats.iter().enumerate() {
        let (c, row) = (i % cols, i / cols);
        let t = rect(area.x + c as f64 * cell_w, area.y + row as f64 * (tile_h + 8.0), cell_w - 8.0, tile_h);
        if smoked {
            crate::smoked::inner_panel(gpu, t, INNER_RADIUS)?;
        } else {
            // SAFETY: dessin pendant BeginDraw de l'appelant.
            unsafe { gpu.dc.FillRoundedRectangle(&rounded(t, INNER_RADIUS), &solid(&gpu.dc, rgba(0x14, 255, 255, 255))?) };
        }
        let (x, w) = (t.x + 12.0, t.width - 24.0);
        let mut y = t.y + 10.0;
        let name = Run::new(&PARTS[1], v.styles, &hub_core::pc::label(s.key).to_uppercase());
        name.draw_in(gpu, x, y, Some(w))?;
        y += nh + 2.0;
        value_line(gpu, s, v.styles, 1.0, x, y, true)?;
        y += vh;
        if !s.sub.is_empty() {
            draw_text(gpu, s.sub, &meta, x, y, Some(w))?;
        }
        y += mh + 6.0;
        sparkline(gpu, rect(x, y, w, if smoked { (t.bottom() - y - 8.).max(1.) } else { 30. }), s.history, s.max, s.color)?;
    }
    Ok(())
}

/// Une courbe pleine largeur (46) par mesure : nom et détail à gauche, valeur (×0,85) à droite.
fn graphs(gpu: &Gpu, area: Rect, v: &View) -> Result<()> {
    let meta = ui(META_SIZE, weight::NORMAL, 0.55);
    let (_, mh) = measure("Ag", &meta)?;
    let mut y = area.y;
    for s in v.stats {
        let name = Run::new(&PARTS[1], v.styles, &hub_core::pc::label(s.key).to_uppercase());
        let (_, nh) = name.size()?;
        let (vw, vh) = value_line(gpu, s, v.styles, 0.85, 0.0, 0.0, false)?;
        let left_h = nh + if s.sub.is_empty() { 0.0 } else { mh };
        let top_h = vh.max(left_h);
        let ly = y + top_h - left_h;
        name.draw_in(gpu, area.x, ly, Some(area.width - vw - 8.0))?;
        if !s.sub.is_empty() {
            draw_text(gpu, s.sub, &meta, area.x, ly + nh, Some(area.width - vw - 8.0))?;
        }
        value_line(gpu, s, v.styles, 0.85, area.right() - vw, y + top_h - vh, true)?;
        y += top_h;
        let row = area.height / v.stats.len().max(1) as f64;
        let gap = if crate::smoked::active() { (row * 0.1).min(12.) } else { 12. };
        let height = if crate::smoked::active() { (row - top_h - gap).clamp(12., 46.) } else { 46. };
        sparkline(gpu, rect(area.x, y, area.width, height), s.history, s.max, s.color)?;
        y += height + gap;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn column_count_tracks_available_space() {
        for (w, n, k) in [(240., 4, 1), (440., 4, 2), (700., 6, 3), (700., 2, 2)] {
            assert_eq!(super::tile_columns(w, n), k);
        }
    }
}
