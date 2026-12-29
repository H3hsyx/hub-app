//! Calendrier (`CalendarMath`) : 42 jours affichés pour un mois, semaine commençant le lundi ; titre « Décembre 2026 ».

/// Jours depuis le 1er janvier 1970 (calendrier grégorien).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// 42 jours (6 semaines) affichés pour ce mois : (année, mois, jour).
pub fn month_grid(year: i64, month: i64) -> Vec<(i64, i64, i64)> {
    let first = days_from_civil(year, month, 1);
    let offset = (first + 3).rem_euclid(7); // 1970-01-01 était un jeudi ; lundi = 0
    (0..42).map(|i| civil_from_days(first - offset + i)).collect()
}

/// Mois décalé de `delta` (année suivante ou précédente au besoin).
pub fn add_months(year: i64, month: i64, delta: i64) -> (i64, i64) {
    let i = year * 12 + month - 1 + delta;
    (i.div_euclid(12), i.rem_euclid(12) + 1)
}

/// « Décembre 2026 ».
pub fn title(year: i64, month: i64) -> String {
    let name = crate::clock::MONTHS[(month.clamp(1, 12) - 1) as usize];
    let mut c = name.chars();
    let first = c.next().map(|f| f.to_uppercase().collect::<String>()).unwrap_or_default();
    format!("{first}{} {year}", c.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grille_du_mois() {
        let g = month_grid(2026, 12);
        assert_eq!((g[0], g[1]), ((2026, 11, 30), (2026, 12, 1)));
        let g = month_grid(2027, 2); // février 2027 commence un lundi
        assert_eq!((g.len(), g[0]), (42, (2027, 2, 1)));
        let g = month_grid(2026, 3);
        for w in g.windows(2) {
            assert_eq!(days_from_civil(w[0].0, w[0].1, w[0].2) + 1, days_from_civil(w[1].0, w[1].1, w[1].2));
        }
        assert_eq!((add_months(2026, 12, 1), add_months(2026, 1, -1)), ((2027, 1), (2025, 12)));
        assert_eq!(title(2026, 8), "Août 2026");
    }
}
