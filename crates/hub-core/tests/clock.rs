use hub_core::clock::{date_text, time_text, LocalTime};

const T: LocalTime = LocalTime { year: 2026, month: 12, day: 15, weekday: 2, hour: 14, minute: 7, second: 5 };

#[test]
fn heure_comme_le_csharp() {
    assert_eq!(time_text(&T, false, false), "14:07");
    assert_eq!(time_text(&T, false, true), "14:07:05");
    assert_eq!(time_text(&T, true, false), "2:07 PM");
    assert_eq!(time_text(&T, true, true), "2:07:05 PM");
    let minuit = LocalTime { hour: 0, ..T };
    assert_eq!(time_text(&minuit, true, false), "12:07 AM");
    assert_eq!(time_text(&minuit, false, false), "00:07");
    assert_eq!(time_text(&LocalTime { hour: 12, ..T }, true, false), "12:07 PM");
}

#[test]
fn date_en_francais() {
    assert_eq!(date_text(&T), "mardi 15 décembre");
    assert_eq!(date_text(&LocalTime { weekday: 0, day: 1, month: 8, ..T }), "dimanche 1 août");
}
