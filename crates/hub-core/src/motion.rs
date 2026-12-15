//! Calculs des animations du hub (`MotionMath.cs`) : ordre d'apparition et parallaxe.

use crate::primitives::{Point, Rect, Size, Vector};

pub const STAGGER_STEP_MS: f64 = 35.0;
pub const STAGGER_MAX_MS: f64 = 280.0;

/// Délai d'apparition de chaque carte (ms) dans l'ordre de lecture : de haut en bas, puis de gauche à droite.
/// Les cartes dont le haut est à moins de 40 unités sont sur la même « ligne ». Plafonné.
pub fn stagger(cards: &[Rect]) -> Vec<f64> {
    stagger_with(cards, STAGGER_STEP_MS, STAGGER_MAX_MS)
}

pub fn stagger_with(cards: &[Rect], step_ms: f64, max_ms: f64) -> Vec<f64> {
    let mut by_top: Vec<usize> = (0..cards.len()).collect();
    by_top.sort_by(|&a, &b| cards[a].top().partial_cmp(&cards[b].top()).unwrap_or(std::cmp::Ordering::Equal));
    let mut order = Vec::with_capacity(cards.len());
    let mut start = 0;
    while start < by_top.len() {
        let mut end = start;
        while end < by_top.len() && cards[by_top[end]].top() - cards[by_top[start]].top() < 40.0 {
            end += 1;
        }
        let mut line = by_top[start..end].to_vec();
        line.sort_by(|&a, &b| cards[a].left().partial_cmp(&cards[b].left()).unwrap_or(std::cmp::Ordering::Equal));
        order.extend(line);
        start = end;
    }
    let mut delays = vec![0.0; cards.len()];
    for (rank, i) in order.into_iter().enumerate() {
        delays[i] = (rank as f64 * step_ms).min(max_ms);
    }
    delays
}

/// Décalage de parallaxe : les cartes glissent très légèrement à l'opposé de la souris (au plus `depth`).
pub fn parallax(mouse: Point, screen: Size, depth: f64) -> Vector {
    if screen.width <= 0.0 || screen.height <= 0.0 {
        return Vector::default();
    }
    let nx = (mouse.x / screen.width * 2.0 - 1.0).clamp(-1.0, 1.0);
    let ny = (mouse.y / screen.height * 2.0 - 1.0).clamp(-1.0, 1.0);
    Vector { x: -nx * depth, y: -ny * depth }
}
