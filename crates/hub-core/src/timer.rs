//! Minuteur (`TimerState`, `TimerAlert`) : durée, fin prévue, pause ; temps en millisecondes depuis 1970.

#[derive(Debug, Clone, PartialEq)]
pub struct TimerState {
    pub duration_ms: i64,
    pub ends_at: Option<i64>,
    /// temps restant gelé par une pause
    pub paused_left: Option<i64>,
}

impl Default for TimerState {
    fn default() -> Self {
        TimerState { duration_ms: 5 * 60_000, ends_at: None, paused_left: None }
    }
}

impl TimerState {
    /// Démarre, ou reprend après une pause avec le temps qui restait.
    pub fn start(&mut self, now: i64) {
        self.ends_at = Some(now + self.paused_left.unwrap_or(self.duration_ms));
        self.paused_left = None;
    }

    pub fn pause(&mut self, now: i64) {
        if self.ends_at.is_some() {
            self.paused_left = Some(self.remaining(now));
            self.ends_at = None;
        }
    }

    /// Arrêt complet : la prochaine fois repart de la durée entière.
    pub fn stop(&mut self) {
        (self.ends_at, self.paused_left) = (None, None);
    }

    pub fn add_minute(&mut self) {
        if let Some(e) = &mut self.ends_at {
            *e += 60_000;
        } else if let Some(l) = &mut self.paused_left {
            *l += 60_000;
        } else {
            self.duration_ms += 60_000;
        }
    }

    pub fn remaining(&self, now: i64) -> i64 {
        match self.ends_at {
            Some(end) => (end - now).max(0),
            None => self.paused_left.unwrap_or(self.duration_ms),
        }
    }

    pub fn is_done(&self, now: i64) -> bool {
        self.ends_at.is_some_and(|e| e <= now)
    }

    /// Part du temps restant sur la durée réglée (0-1), pour la barre de progression.
    pub fn fraction(&self, now: i64) -> f64 {
        if self.duration_ms <= 0 {
            0.0
        } else {
            (self.remaining(now) as f64 / self.duration_ms as f64).clamp(0.0, 1.0)
        }
    }
}

/// « 04:56 », « 1:02:03 » ; arrondi à la seconde supérieure : jamais « 00:00 » avant la fin.
pub fn format(ms: i64) -> String {
    let s = (ms.max(0) + 999) / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

/// Durée réglée en minutes (1 à 1440), 5 par défaut.
pub fn parse_minutes(s: Option<&str>) -> i64 {
    s.and_then(|s| s.trim().parse::<i64>().ok()).filter(|m| *m > 0).map_or(5, |m| m.min(24 * 60)) * 60_000
}

/// Faut-il ajouter un son et la petite fenêtre à la notification Windows ? Oui si elle n'a pas pu partir, si
/// Windows ne l'affichera pas (ne pas déranger, plein écran, jeu), ou si le hub (plein écran) est ouvert.
pub fn extra_alert(toast_shown: bool, notification_state: i32, hub_open: bool) -> bool {
    !toast_shown || notification_state != 5 || hub_open
}

#[cfg(test)]
mod tests {
    use super::*;
    const M: i64 = 60_000;

    #[test]
    fn minuteur() {
        let mut s = TimerState::default();
        s.start(0);
        assert_eq!((s.remaining(M), s.is_done(M)), (4 * M, false));
        assert_eq!((s.remaining(10 * M), s.is_done(10 * M)), (0, true));
        let mut s = TimerState::default();
        assert_eq!((s.remaining(0), s.is_done(0)), (5 * M, false));
        s.start(0);
        s.pause(2 * M);
        assert_eq!((s.ends_at, s.remaining(10 * M)), (None, 3 * M));
        s.start(10 * M);
        assert_eq!(s.ends_at, Some(13 * M));
        let mut s = TimerState::default();
        s.add_minute();
        s.start(M);
        assert_eq!((s.duration_ms, s.ends_at), (6 * M, Some(7 * M)));
        s.stop();
        assert_eq!(s.remaining(3 * M), 6 * M);
        assert_eq!((format(296_000), format(3_723_000), format(1)), ("04:56".into(), "1:02:03".into(), "00:01".into()));
        for (i, e) in [(Some("abc"), 5), (Some("-3"), 5), (Some("0"), 5), (None, 5), (Some("25"), 25), (Some("100000"), 1440)] {
            assert_eq!(parse_minutes(i), e * M);
        }
        assert!(!extra_alert(true, 5, false));
        assert!(extra_alert(true, 2, false) && extra_alert(false, 5, false) && extra_alert(true, 5, true));
    }
}
