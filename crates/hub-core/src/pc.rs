//! Calculs des widgets Mon PC (`PcMath`) et Volume et système (`SystemMath`), sans accès au système.

use crate::color::Color;

/// Mesures dans l'ordre d'affichage, et leur nom.
pub const ALL_STATS: [&str; 6] = ["cpu", "ram", "gpu", "temp", "disk", "net"];
pub const LABELS: [&str; 6] = ["Processeur", "Mémoire", "Carte graphique", "Température", "Disque", "Réseau"];
/// 2 minutes à un relevé toutes les 2 s
pub const HISTORY: usize = 60;
pub const REFRESH_MS: f64 = 2000.0;

/// Couleurs des seuils (`WidgetUi.Ok / Warn / Crit`).
pub const OK: Color = Color::rgb(0x2E, 0xCC, 0x71);
pub const WARN: Color = Color::rgb(0xF3, 0x9C, 0x12);
pub const CRIT: Color = Color::rgb(0xE7, 0x4C, 0x3C);

pub fn label(key: &str) -> &'static str {
    ALL_STATS.iter().position(|k| *k == key).map_or("", |i| LABELS[i])
}

/// % processeur entre deux relevés `GetSystemTimes` (le temps noyau inclut le temps inactif).
pub fn cpu_percent(idle1: u64, kernel1: u64, user1: u64, idle2: u64, kernel2: u64, user2: u64) -> f64 {
    let idle = idle2 as f64 - idle1 as f64;
    let total = (kernel2 as f64 - kernel1 as f64) + (user2 as f64 - user1 as f64);
    if total <= 0.0 {
        return 0.0;
    }
    ((total - idle) * 100.0 / total).clamp(0.0, 100.0)
}

pub fn kelvin_to_celsius(k: f64) -> f64 {
    k - 273.15
}

/// Mesures cochées (option « shown »), dans l'ordre d'affichage ; aucune valide -> toutes.
pub fn parse_shown(s: Option<&str>) -> Vec<&'static str> {
    let asked: Vec<String> = s.unwrap_or("").split(',').map(|x| x.trim().to_lowercase()).collect();
    let set: Vec<&'static str> = ALL_STATS.iter().copied().filter(|k| asked.iter().any(|a| a == k)).collect();
    if set.is_empty() {
        ALL_STATS.to_vec()
    } else {
        set
    }
}

/// Tendance : +1 en hausse, -1 en baisse, 0 stable. Moyenne des 3 derniers contre celle des 10 précédents ; il en faut
/// au moins 6 (pas de tendance inventée).
pub fn trend(samples: &[f64], threshold: f64) -> i32 {
    let n = samples.len();
    if n < 6 {
        return 0;
    }
    let recent = samples[n - 3..].iter().sum::<f64>() / 3.0;
    let before = &samples[(n - 3).saturating_sub(10)..n - 3];
    let before = before.iter().sum::<f64>() / before.len() as f64;
    if recent - before > threshold {
        1
    } else if before - recent > threshold {
        -1
    } else {
        0
    }
}

/// Arrondi « loin de zéro » comme .NET, `decimals` chiffres, virgule française ; `trim` retire « ,0 » (format « 0.# »).
fn fr(x: f64, decimals: i32, trim: bool) -> String {
    let p = 10f64.powi(decimals);
    let v = (x * p).round() / p;
    let mut s = format!("{v:.*}", decimals as usize);
    if trim && decimals > 0 && s.ends_with(&format!(".{}", "0".repeat(decimals as usize))) {
        s.truncate(s.len() - decimals as usize - 1);
    }
    s.replace('.', ",")
}

/// Débit de Mon PC (octets/s) -> (« 1,2 », « Mo/s »).
pub fn rate(bytes_per_second: f64) -> (String, &'static str) {
    let b = bytes_per_second;
    if b >= 1_000_000.0 {
        (fr(b / 1_000_000.0, if b >= 10_000_000.0 { 0 } else { 1 }, false), "Mo/s")
    } else if b >= 1_000.0 {
        (fr(b / 1_000.0, 0, false), "ko/s")
    } else {
        (fr(b.max(0.0), 0, false), "o/s")
    }
}

/// Débit de Volume et système (`SystemMath.Rate`).
pub fn system_rate(bytes_per_second: f64) -> String {
    let b = bytes_per_second;
    if b >= 1024.0 * 1024.0 {
        format!("{} Mo/s", fr(b / 1024.0 / 1024.0, 1, true))
    } else if b >= 1024.0 {
        format!("{} Ko/s", fr(b / 1024.0, 0, false))
    } else if b > 0.0 {
        format!("{} o/s", fr(b, 0, false))
    } else {
        "0 o/s".into()
    }
}

/// Octets par seconde entre deux relevés ; 0 si le compteur est reparti à zéro (carte reconnectée).
pub fn per_second(before: u64, after: u64, seconds: f64) -> f64 {
    if seconds <= 0.0 || after < before {
        0.0
    } else {
        (after - before) as f64 / seconds
    }
}

pub fn level(v: f64, warn: f64, crit: f64) -> Color {
    if v >= crit {
        CRIT
    } else if v >= warn {
        WARN
    } else {
        OK
    }
}

/// Présentation : « auto » -> compacte sur une petite carte, sinon détaillée.
pub fn mode(option: Option<&str>, compact: bool) -> &'static str {
    match option {
        Some("compact") => "compact",
        Some("detailed") => "detailed",
        Some("graphs") => "graphs",
        _ if compact => "compact",
        _ => "detailed",
    }
}

pub const MODES: [(&str, &str); 4] =
    [("auto", "Automatique (selon la taille)"), ("compact", "Compacte"), ("detailed", "Détaillée (tuiles)"), ("graphs", "Graphiques")];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processeur() {
        assert!((cpu_percent(1000, 2000, 500, 1050, 2100, 500) - 50.0).abs() < 1e-6);
        assert_eq!(cpu_percent(1000, 2000, 500, 1000, 2000, 500), 0.0);
        assert!((0.0..=100.0).contains(&cpu_percent(1000, 2000, 500, 900, 2100, 600)));
        assert!((0.0..=100.0).contains(&cpu_percent(1000, 2000, 500, 1200, 2100, 500)));
        assert!((kelvin_to_celsius(321.15) - 48.0).abs() < 1e-6);
    }

    #[test]
    fn mesures_choisies() {
        assert_eq!(parse_shown(None), ALL_STATS.to_vec());
        assert_eq!(parse_shown(Some("truc")), ALL_STATS.to_vec());
        assert_eq!(parse_shown(Some("cpu,temp")), vec!["cpu", "temp"]);
        assert_eq!(parse_shown(Some(" RAM , disk ")), vec!["ram", "disk"]);
    }

    #[test]
    fn tendance() {
        assert_eq!(trend(&[10.0, 90.0, 90.0], 3.0), 0);
        assert_eq!(trend(&[10.0, 10.0, 10.0, 10.0, 40.0, 45.0, 50.0], 3.0), 1);
        assert_eq!(trend(&[60.0, 60.0, 60.0, 60.0, 20.0, 20.0, 20.0], 3.0), -1);
        assert_eq!(trend(&[30.0, 31.0, 30.0, 29.0, 30.0, 31.0, 30.0], 3.0), 0);
    }

    #[test]
    fn debits() {
        assert_eq!(rate(500.0), ("500".into(), "o/s"));
        assert_eq!(rate(2_500.0), ("3".into(), "ko/s"));
        assert_eq!(rate(1_250_000.0), ("1,3".into(), "Mo/s"));
        assert_eq!(rate(25_000_000.0), ("25".into(), "Mo/s"));
        for (b, s) in [(0.0, "0 o/s"), (512.0, "512 o/s"), (358_400.0, "350 Ko/s"), (1_258_291.0, "1,2 Mo/s"), (-5.0, "0 o/s")] {
            assert_eq!(system_rate(b), s);
        }
        assert_eq!(per_second(5000, 7000, 2.0), 1000.0);
        assert_eq!(per_second(7000, 100, 1.0), 0.0);
        assert_eq!(per_second(0, 100, 0.0), 0.0);
    }
}
