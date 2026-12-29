//! Placement des cartes à l'écran (`Geometry.cs`, `ScreenMath.cs`).

use crate::layout::{WidgetInstance, WidgetPlacement};
use crate::primitives::{pt, rect, size, Rect, Size};

pub const MIN_FRACTION: f64 = 0.05;
pub const MIN_WIDGET_SIZE_DIP: f64 = 40.0;
/// Taille de référence servant à lire les dispositions créées avant le rendu natif.
pub const REFERENCE_SIZE: Size = size(1536.0, 864.0);

pub fn to_pixels(w: &WidgetInstance, screen: Size) -> Rect {
    rect(w.x * screen.width, w.y * screen.height, w.w * screen.width, w.h * screen.height)
}

pub fn from_pixels(w: &mut WidgetInstance, px: Rect, screen: Size) {
    w.x = px.x / screen.width;
    w.y = px.y / screen.height;
    w.w = px.width / screen.width;
    w.h = px.height / screen.height;
}

/// `Math.Clamp` du C# (min puis max, sans paniquer si min > max).
fn clamp(v: f64, min: f64, max: f64) -> f64 {
    v.max(min).min(max)
}

pub fn clamp_widget(w: &mut WidgetInstance) {
    w.w = clamp(w.w, MIN_FRACTION, 1.0);
    w.h = clamp(w.h, MIN_FRACTION, 1.0);
    w.x = clamp(w.x, 0.0, 1.0 - w.w);
    w.y = clamp(w.y, 0.0, 1.0 - w.h);
}

pub fn to_viewport(w: &WidgetInstance, viewport: Size) -> Rect {
    let p = preferred_placement(w);
    let scale = shrink(&p, viewport);
    let width = (p.width_dip * scale).min(viewport.width);
    let height = (p.height_dip * scale).min(viewport.height);
    rect((viewport.width - width) * p.anchor_x, (viewport.height - height) * p.anchor_y, width, height)
}

/// Écran plus petit que celui où l'agencement a été rangé : toutes les cartes rapetissent du même facteur.
/// Jamais d'agrandissement : sur un plus grand écran les cartes gardent leur taille.
pub fn shrink(p: &WidgetPlacement, viewport: Size) -> f64 {
    if p.viewport_width > 0.0 && p.viewport_height > 0.0 && viewport.width > 0.0 && viewport.height > 0.0 {
        1f64.min((viewport.width / p.viewport_width).min(viewport.height / p.viewport_height))
    } else {
        1.0
    }
}

/// Place la carte exactement sur ce rectangle ; l'écran actuel devient son écran de référence.
pub fn assign(w: &mut WidgetInstance, r: Rect, viewport: Size) {
    let width = clamp(r.width, MIN_WIDGET_SIZE_DIP.min(viewport.width), viewport.width);
    let height = clamp(r.height, MIN_WIDGET_SIZE_DIP.min(viewport.height), viewport.height);
    let (free_w, free_h) = (viewport.width - width, viewport.height - height);
    let x = clamp(r.x, 0.0, free_w);
    let y = clamp(r.y, 0.0, free_h);
    w.placement = Some(WidgetPlacement::with_viewport(
        if free_w > 0.0 { x / free_w } else { 0.5 },
        if free_h > 0.0 { y / free_h } else { 0.5 },
        width,
        height,
        viewport.width,
        viewport.height,
    ));
    from_pixels(w, rect(x, y, width, height), viewport);
    clamp_widget(w);
}

/// Facteur appliqué au contenu de la carte (le même que pour sa taille).
pub fn content_scale(w: &WidgetInstance, viewport: Size) -> f64 {
    shrink(&preferred_placement(w), viewport)
}

pub fn from_viewport(w: &mut WidgetInstance, bounds: Rect, viewport: Size) {
    let p = preferred_placement(w);
    let scale = shrink(&p, viewport);
    let width = clamp(bounds.width, MIN_WIDGET_SIZE_DIP.min(viewport.width), viewport.width);
    let height = clamp(bounds.height, MIN_WIDGET_SIZE_DIP.min(viewport.height), viewport.height);
    let (free_w, free_h) = (viewport.width - width, viewport.height - height);
    let x = clamp(bounds.x, 0.0, free_w);
    let y = clamp(bounds.y, 0.0, free_h);
    // écran de référence : celui déjà connu (la carte reste à l'échelle des autres), sinon l'écran actuel
    let known = p.viewport_width > 0.0 && p.viewport_height > 0.0;
    // déplacer une carte temporairement limitée par le petit écran conserve sa taille préférée
    w.placement = Some(WidgetPlacement::with_viewport(
        if free_w > 0.0 { x / free_w } else { p.anchor_x },
        if free_h > 0.0 { y / free_h } else { p.anchor_y },
        if width == (p.width_dip * scale).min(viewport.width) { p.width_dip } else { width / scale },
        if height == (p.height_dip * scale).min(viewport.height) { p.height_dip } else { height / scale },
        if known { p.viewport_width } else { viewport.width },
        if known { p.viewport_height } else { viewport.height },
    ));
    from_pixels(w, rect(x, y, width, height), viewport);
    clamp_widget(w);
}

pub fn preferred_placement(w: &WidgetInstance) -> WidgetPlacement {
    let width = clamp(w.w, MIN_FRACTION, 1.0);
    let height = clamp(w.h, MIN_FRACTION, 1.0);
    let legacy = WidgetPlacement::new(
        if width < 1.0 { clamp_anchor(w.x / (1.0 - width)) } else { 0.5 },
        if height < 1.0 { clamp_anchor(w.y / (1.0 - height)) } else { 0.5 },
        width * REFERENCE_SIZE.width,
        height * REFERENCE_SIZE.height,
    );
    let Some(n) = w.placement else { return legacy };
    WidgetPlacement::with_viewport(
        clamp_anchor(n.anchor_x),
        clamp_anchor(n.anchor_y),
        valid_size(n.width_dip, legacy.width_dip),
        valid_size(n.height_dip, legacy.height_dip),
        valid_viewport(n.viewport_width),
        valid_viewport(n.viewport_height),
    )
}

fn clamp_anchor(a: f64) -> f64 {
    if a.is_finite() {
        clamp(a, 0.0, 1.0)
    } else {
        0.5
    }
}

fn valid_viewport(s: f64) -> f64 {
    if s.is_finite() && s > 0.0 {
        s
    } else {
        0.0
    }
}

fn valid_size(s: f64, fallback: f64) -> f64 {
    if s.is_finite() && s > 0.0 {
        MIN_WIDGET_SIZE_DIP.max(s)
    } else {
        fallback
    }
}

/// Rectangle en pixels physiques -> coordonnées indépendantes du DPI dans le hub sur `monitor_px` ;
/// `None` s'il n'est pas sur cet écran.
pub fn to_logical(rect_px: Rect, monitor_px: Rect, dpi_x: f64, dpi_y: f64) -> Option<Rect> {
    if !monitor_px.contains(pt(rect_px.x + rect_px.width / 2.0, rect_px.y + rect_px.height / 2.0)) {
        return None;
    }
    Some(rect((rect_px.x - monitor_px.x) / dpi_x, (rect_px.y - monitor_px.y) / dpi_y, rect_px.width / dpi_x, rect_px.height / dpi_y))
}

/// Cherche près du point demandé, aux bords des cartes et de l'écran.
/// Un interstice de 12 DIP est préféré. Sur un écran plein, minimiser la surface couverte.
pub fn free_position(r: Rect, viewport: Size, occupied: &[Rect]) -> Rect {
    let max_x = (viewport.width - r.width).max(0.);
    let max_y = (viewport.height - r.height).max(0.);
    let mut best = r;
    let mut score = (f64::INFINITY, f64::INFINITY);
    for gap in [12., 0.] {
        let mut xs = vec![r.x, 0., max_x];
        let mut ys = vec![r.y, 0., max_y];
        for b in occupied {
            xs.extend([b.x - r.width - gap, b.right() + gap]);
            ys.extend([b.y - r.height - gap, b.bottom() + gap]);
        }
        let mut found = false;
        for &x in xs.iter().filter(|&&x| x >= 0. && x <= max_x) {
            for &y in ys.iter().filter(|&&y| y >= 0. && y <= max_y) {
                let distance = (x - r.x).powi(2) + (y - r.y).powi(2);
                if found && distance >= score.1 {
                    continue;
                }
                let candidate = rect(x, y, r.width, r.height);
                let padded = rect(x - gap, y - gap, r.width + gap * 2., r.height + gap * 2.);
                let mut area = 0.;
                for b in occupied {
                    if let Some(hit) = padded.intersect(b) {
                        area += hit.width * hit.height;
                        if area > score.0 {
                            break;
                        }
                    }
                }
                if (area, distance) < score {
                    best = candidate;
                    score = (area, distance);
                    found = area == 0.;
                    if found && distance == 0. {
                        return best;
                    }
                }
            }
        }
        if found {
            return best;
        }
        score = (f64::INFINITY, f64::INFINITY);
    }
    best
}

#[test]
fn placement_preserves_space_and_fits_tight_gaps() {
    let v = size(600., 300.);
    let r = rect(200., 100., 200., 100.);
    assert_eq!(free_position(r, v, &[]), r);
    let next = free_position(r, v, &[r]);
    assert!(next.intersect(&r).is_none_or(|i| i.width * i.height == 0.));
    let full = rect(0., 0., 600., 300.);
    let narrow = [rect(0., 0., 170., 300.), rect(370., 0., 230., 300.)];
    assert_eq!(free_position(r, v, &narrow).x, 170.);
    assert_eq!(free_position(r, v, &[full]), r);
}
