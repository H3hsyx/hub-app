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

// ---------------------------------------------------------------------------------------------
// Courbes et chorégraphies d'animation (HubMotion.cs, GlassMotion.cs) : mêmes durées, mêmes courbes que WPF.
// Le moteur de rendu évalue ces fonctions à chaque image tant qu'une animation est en cours, puis s'arrête.
// ---------------------------------------------------------------------------------------------

/// Courbes de WPF, en mode `EaseOut` (le mode par défaut de WPF).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Easing {
    Linear,
    /// `QuadraticEase`
    Quadratic,
    /// `CubicEase`
    Cubic,
    /// `ElasticEase { Oscillations, Springiness }`
    Elastic {
        oscillations: f64,
        springiness: f64,
    },
}

impl Easing {
    /// Courbe « EaseIn » de base, comme `EaseInCore` de WPF.
    fn ease_in(self, t: f64) -> f64 {
        match self {
            Easing::Linear => t,
            Easing::Quadratic => t * t,
            Easing::Cubic => t * t * t,
            Easing::Elastic { oscillations, springiness } => {
                let (o, s) = (oscillations.max(0.0), springiness.max(0.0));
                let expo = if s == 0.0 { t } else { ((s * t).exp() - 1.0) / (s.exp() - 1.0) };
                expo * ((std::f64::consts::PI * 2.0 * o + std::f64::consts::PI * 0.5) * t).sin()
            }
        }
    }

    /// Valeur en mode `EaseOut` pour t ∈ [0, 1].
    pub fn ease_out(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Easing::Linear => t,
            _ => 1.0 - self.ease_in(1.0 - t),
        }
    }
}

/// Une valeur animée de `from` à `to`, démarrée à `start_ms`, après `delay_ms`, pendant `duration_ms`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tween {
    pub from: f64,
    pub to: f64,
    pub start_ms: f64,
    pub delay_ms: f64,
    pub duration_ms: f64,
    pub easing: Easing,
}

impl Tween {
    pub fn new(from: f64, to: f64, start_ms: f64, duration_ms: f64, easing: Easing) -> Self {
        Tween { from, to, start_ms, delay_ms: 0.0, duration_ms, easing }
    }

    pub fn delayed(self, delay_ms: f64) -> Self {
        Tween { delay_ms, ..self }
    }

    pub fn value(&self, now_ms: f64) -> f64 {
        let t = if self.duration_ms <= 0.0 { 1.0 } else { (now_ms - self.start_ms - self.delay_ms) / self.duration_ms };
        self.from + (self.to - self.from) * self.easing.ease_out(t)
    }

    pub fn finished(&self, now_ms: f64) -> bool {
        now_ms >= self.start_ms + self.delay_ms + self.duration_ms
    }
}

/// Durées et courbes du hub (HubMotion.cs / GlassMotion.cs / LiquidGlassSurface / GlassProgressBar).
pub mod timing {
    use super::Easing;
    pub const OUT: Easing = Easing::Cubic;
    /// apparition d'une carte : fondu 300 ms, montée de 14 px et zoom 0,96 -> 1 en 380 ms, après son délai
    pub const APPEAR_FADE_MS: f64 = 300.0;
    pub const APPEAR_MOVE_MS: f64 = 380.0;
    pub const APPEAR_OFFSET: f64 = 14.0;
    pub const APPEAR_SCALE: f64 = 0.96;
    /// sortie : zoom 0,92 et fondu en 170 ms, puis retrait
    pub const DISAPPEAR_MS: f64 = 170.0;
    pub const DISAPPEAR_SCALE: f64 = 0.92;
    /// glissement depuis l'ancienne place (annuler, modèle)
    pub const GLIDE_MS: f64 = 420.0;
    /// mode édition : les cartes reculent à 0,975
    pub const EDIT_MS: f64 = 240.0;
    pub const EDIT_SCALE: f64 = 0.975;
    /// bouton pressé : 85 ms (quadratique), relâché : 390 ms (élastique)
    pub const PRESS_MS: f64 = 85.0;
    pub const RELEASE_MS: f64 = 390.0;
    pub const RELEASE: Easing = Easing::Elastic { oscillations: 1.0, springiness: 5.0 };
    pub const BUTTON_PRESSED: f64 = 0.94;
    pub const SURFACE_PRESSED: (f64, f64) = (0.987, 0.965);
    /// fondu des poignées et commandes
    pub const FADE_MS: f64 = 210.0;
    /// reflet sous la souris : entrée 135 ms, sortie 220 ms
    pub const HIGHLIGHT_IN_MS: f64 = 135.0;
    pub const HIGHLIGHT_OUT_MS: f64 = 220.0;
    /// barre de progression : 920 ms linéaire (seulement pour un petit saut)
    pub const PROGRESS_MS: f64 = 920.0;
}

/// État visuel d'une carte pendant son apparition (opacité, décalage vertical, zoom), `t` en ms depuis le début.
/// Transparente pendant son délai puis fondu : la carte ne peut jamais rester invisible.
pub fn appear(t: f64, delay_ms: f64, base_scale: f64) -> (f64, f64, f64) {
    use timing::*;
    let opacity = if t < delay_ms { 0.0 } else { Tween::new(0.0, 1.0, 0.0, APPEAR_FADE_MS, OUT).delayed(delay_ms).value(t) };
    let offset = Tween::new(APPEAR_OFFSET, 0.0, 0.0, APPEAR_MOVE_MS, OUT).delayed(delay_ms).value(t);
    let scale = Tween::new(APPEAR_SCALE, base_scale, 0.0, APPEAR_MOVE_MS, OUT).delayed(delay_ms).value(t);
    (opacity, offset, scale)
}
