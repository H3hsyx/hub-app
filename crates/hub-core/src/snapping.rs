//! Grille magnétique du mode édition (`Snapping.cs`) : les bords d'une carte s'accrochent aux bords
//! des autres cartes (alignés ou séparés de l'écart standard), à leur centre et aux marges de l'écran.

use crate::primitives::{rect, Rect, Size};

#[derive(Clone, Debug, PartialEq)]
pub struct SnapResult {
    pub rect: Rect,
    pub vertical_guides: Vec<f64>,
    pub horizontal_guides: Vec<f64>,
}

pub const GAP: f64 = 16.0;
pub const MARGIN: f64 = 16.0;
pub const THRESHOLD: f64 = 10.0;

pub fn snap(moving: Rect, others: &[Rect], viewport: Size, resize: bool) -> SnapResult {
    snap_with(moving, others, viewport, resize, GAP, MARGIN, THRESHOLD)
}

pub fn snap_with(moving: Rect, others: &[Rect], viewport: Size, resize: bool, gap: f64, margin: f64, threshold: f64) -> SnapResult {
    let (xs_start, xs_end) = targets(others.iter().map(|o| (o.left(), o.right())), viewport.width, gap, margin);
    let (ys_start, ys_end) = targets(others.iter().map(|o| (o.top(), o.bottom())), viewport.height, gap, margin);
    let mut cx: Vec<f64> = others.iter().map(|o| o.left() + o.width / 2.0).collect();
    cx.push(viewport.width / 2.0);
    let mut cy: Vec<f64> = others.iter().map(|o| o.top() + o.height / 2.0).collect();

    if (moving.y + moving.height / 2. - viewport.height / 2.).abs() < threshold.min(7.) {
        cy.push(viewport.height / 2.);
    }
    let mut xs_end = xs_end;
    let mut ys_end = ys_end;
    if resize {
        xs_end.extend(others.iter().map(|o| moving.x + o.width));
        ys_end.extend(others.iter().map(|o| moving.y + o.height));
    }
    let (dx, gx) = if resize {
        best(&[(moving.right(), &xs_end)], threshold)
    } else {
        best(&[(moving.left(), &xs_start), (moving.right(), &xs_end), (moving.left() + moving.width / 2.0, &cx)], threshold)
    };
    let (dy, gy) = if resize {
        best(&[(moving.bottom(), &ys_end)], threshold)
    } else {
        best(&[(moving.top(), &ys_start), (moving.bottom(), &ys_end), (moving.top() + moving.height / 2.0, &cy)], threshold)
    };

    let r = if resize {
        rect(moving.x, moving.y, (moving.width + dx).max(1.0), (moving.height + dy).max(1.0))
    } else {
        rect(moving.x + dx, moving.y + dy, moving.width, moving.height)
    };
    SnapResult { rect: r, vertical_guides: gx.into_iter().collect(), horizontal_guides: gy.into_iter().collect() }
}

fn targets(edges: impl Iterator<Item = (f64, f64)>, size: f64, gap: f64, margin: f64) -> (Vec<f64>, Vec<f64>) {
    let mut starts = vec![margin];
    let mut ends = vec![size - margin];
    for (start, end) in edges {
        starts.push(start); // aligné sur le bord gauche/haut de l'autre
        starts.push(end + gap); // juste après l'autre, avec l'écart standard
        ends.push(end); // aligné sur le bord droit/bas de l'autre
        ends.push(start - gap); // juste avant l'autre
    }
    (starts, ends)
}

/// Plus petit décalage sous le seuil parmi tous les couples (position, cibles) ; guide = cible retenue.
fn best(pairs: &[(f64, &Vec<f64>)], threshold: f64) -> (f64, Option<f64>) {
    let mut best = f64::MAX;
    let mut guide = None;
    for &(value, targets) in pairs {
        for &t in targets {
            let d = t - value;
            if d.abs() <= threshold && d.abs() < best.abs() {
                best = d;
                guide = Some(t);
            }
        }
    }
    if guide.is_none() {
        (0.0, None)
    } else {
        (best, guide)
    }
}

#[test]
fn matching_dimensions_and_center() {
    let v = Size { width: 1200., height: 800. };
    let other = rect(30., 40., 315., 190.);
    assert_eq!(snap_with(rect(450., 200., 312., 193.), &[other], v, true, GAP, MARGIN, 10.).rect, rect(450., 200., 315., 190.));
    assert_eq!(snap_with(rect(100., 303., 200., 200.), &[], v, false, GAP, MARGIN, 10.).rect.y, 300.);
}
/// Deux cartes qui se recouvrent (plus qu'un pixel) : signalé en mode édition.
pub fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.intersect(b).is_some_and(|i| i.width > 1.0 && i.height > 1.0)
}
