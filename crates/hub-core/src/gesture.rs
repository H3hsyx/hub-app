//! Geste de la souris qui ouvre le hub (`GestureRecognizer.cs`, `GestureSurface.cs`) :
//! un glissé horizontal mesuré depuis le point d'appui, décidé au relâchement.

use crate::primitives::Point;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GestureResult {
    Gesture,
    Replay,
}

pub const MIN_DISTANCE: f64 = 120.0; // px à 100 % de zoom
pub const MAX_DRIFT_RATIO: f64 = 0.5; // écart vertical max = 50 % de l'horizontal
pub const MAX_DURATION_MS: i32 = 600; // « glissé rapide »
const DEAD_ZONE: f64 = 8.0; // laisse passer les petits mouvements d'un clic normal

pub struct GestureRecognizer {
    scale: f64,
    start: Option<(Point, i32)>,
}

impl GestureRecognizer {
    pub fn new(scale: f64) -> Self {
        GestureRecognizer { scale, start: None }
    }

    pub fn press(&mut self, p: Point, time_ms: i32) {
        self.start = Some((p, time_ms));
    }

    pub fn release(&mut self, p: Point, time_ms: i32, require_quick: bool) -> GestureResult {
        let Some((s, t0)) = self.start.take() else { return GestureResult::Replay };
        let duration = time_ms.wrapping_sub(t0); // juste même quand GetTickCount repasse en négatif
        if (!require_quick || duration <= MAX_DURATION_MS) && preview_progress(s, p, self.scale) >= 1.0 {
            GestureResult::Gesture
        } else {
            GestureResult::Replay
        }
    }
}

pub fn preview_progress(start: Point, cursor: Point, scale: f64) -> f64 {
    let dx = (cursor.x - start.x).abs();
    let dy = (cursor.y - start.y).abs();
    if dy > dx * MAX_DRIFT_RATIO {
        return 0.0;
    }
    ((dx - DEAD_ZONE * scale) / ((MIN_DISTANCE - DEAD_ZONE) * scale)).clamp(0.0, 1.0)
}

/// Bureau (fond d'écran) et barres des tâches : les seuls endroits où le geste est actif.
pub fn is_surface(root_class_name: &str) -> bool {
    matches!(root_class_name, "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}
