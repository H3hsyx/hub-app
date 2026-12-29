//! Textes de l'horloge (`ClockWidget.Refresh`) : « HH:mm » en français ou « h:mm tt » en 12 heures,
//! secondes en option, date « dddd d MMMM » en français (« lundi 15 décembre »).

pub const DAYS: [&str; 7] = ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"];
pub const MONTHS: [&str; 12] =
    ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];

/// Heure locale décomposée (comme `SYSTEMTIME`) : jour de la semaine 0 = dimanche, mois 1-12.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub weekday: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// « 14:37 », « 14:37:05 », « 2:37 PM », « 2:37:05 PM ».
pub fn time_text(t: &LocalTime, twelve_hour: bool, seconds: bool) -> String {
    let secs = if seconds { format!(":{:02}", t.second) } else { String::new() };
    if twelve_hour {
        let h = match t.hour % 12 {
            0 => 12,
            h => h,
        };
        format!("{h}:{:02}{secs} {}", t.minute, if t.hour < 12 { "AM" } else { "PM" })
    } else {
        format!("{:02}:{:02}{secs}", t.hour, t.minute)
    }
}

/// « lundi 15 décembre ».
pub fn date_text(t: &LocalTime) -> String {
    format!("{} {} {}", DAYS[t.weekday as usize % 7], t.day, MONTHS[(t.month as usize).clamp(1, 12) - 1])
}
