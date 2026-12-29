//! Météo (`WeatherApi`, `WeatherAmbience.KindOf`) : Open-Meteo, gratuit et sans clé ; seule la ville choisie est envoyée.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Now {
    pub temperature: f64,
    pub code: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hour {
    pub night: bool,
    /// (année, mois, jour, heure) dans le fuseau du lieu
    pub time: (i64, i64, i64, i64),
    pub temperature: f64,
    pub code: i64,
    pub rain: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub weekday: usize,
    pub code: i64,
    pub min: f64,
    pub max: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Forecast {
    pub night: bool,
    pub days: Vec<Day>,
    pub now: Now,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub rain: Option<i64>,
    pub hours: Vec<Hour>,
}

pub fn parse_place(json: &str) -> Option<Place> {
    let v: Value = serde_json::from_str(json).ok()?;
    let r = v.get("results")?.as_array()?.first()?;
    Some(Place {
        name: r.get("name")?.as_str().unwrap_or("").to_owned(),
        latitude: r.get("latitude")?.as_f64()?,
        longitude: r.get("longitude")?.as_f64()?,
    })
}

fn now_of(v: &Value) -> Option<Now> {
    let c = v.get("current")?;
    Some(Now { temperature: c.get("temperature_2m")?.as_f64()?, code: c.get("weather_code")?.as_i64()? })
}

pub fn parse_now(json: &str) -> Option<Now> {
    now_of(&serde_json::from_str(json).ok()?)
}

/// « 2026-12-03T17:00 » → (2026, 12, 3, 17).
fn hour_of(s: &str) -> Option<(i64, i64, i64, i64)> {
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    Some((n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?))
}

/// Prévisions : maintenant, min/max et pluie du jour, et les prochaines heures à partir de l'heure en cours
/// (`now` : année, mois, jour, heure locales). `None` si la réponse est inutilisable.
pub fn parse_forecast(json: &str, now: (i64, i64, i64, i64), hours: usize) -> Option<Forecast> {
    let v: Value = serde_json::from_str(json).ok()?;
    forecast_data(&v, now, hours)
}
fn forecast_data(v: &Value, now: (i64, i64, i64, i64), hours: usize) -> Option<Forecast> {
    let current = now_of(v)?;
    let first = |d: &Value, k: &str| d.get(k)?.as_array()?.first()?.as_f64();
    let (mut min, mut max, mut rain) = (None, None, None);
    if let Some(d) = v.get("daily") {
        (min, max) = (first(d, "temperature_2m_min"), first(d, "temperature_2m_max"));
        rain = first(d, "precipitation_probability_max").map(|p| p.round() as i64);
    }
    let mut list = Vec::new();
    if let Some(h) = v.get("hourly") {
        if let Some(times) = h.get("time").and_then(Value::as_array) {
            let (temps, codes) = (h.get("temperature_2m")?.as_array()?, h.get("weather_code")?.as_array()?);
            let probs = h.get("precipitation_probability").and_then(Value::as_array);
            for (i, t) in times.iter().enumerate() {
                if list.len() >= hours {
                    break;
                }
                let Some(t) = t.as_str().and_then(hour_of).filter(|t| *t >= now) else { continue };
                let (Some(temp), Some(code)) = (temps.get(i)?.as_f64(), codes.get(i)?.as_i64()) else { continue };
                let rain = probs.and_then(|p| p.get(i)).and_then(Value::as_i64);
                let night = h.get("is_day").and_then(|v| v.get(i)).and_then(Value::as_i64).map_or(!(6..20).contains(&t.3), |v| v == 0);
                list.push(Hour { night, time: t, temperature: temp, code, rain });
            }
        }
    }
    let days = (1..=5)
        .filter_map(|i| {
            let d = v.get("daily")?;
            let date = d.get("time")?.get(i)?.as_str()?;
            let (year, month, day, _) = hour_of(&format!("{date}T00"))?;
            Some(Day {
                weekday: (crate::calendar::days_from_civil(year, month, day) + 4).rem_euclid(7) as usize,
                code: d.get("weather_code")?.get(i)?.as_i64()?,
                min: d.get("temperature_2m_min")?.get(i)?.as_f64()?,
                max: d.get("temperature_2m_max")?.get(i)?.as_f64()?,
            })
        })
        .collect();
    let night = v["current"]["is_day"].as_i64().map_or_else(|| list.first().map_or(!(6..20).contains(&now.3), |h| h.night), |v| v == 0);
    Some(Forecast { night, days, now: current, min, max, rain, hours: list })
}

pub fn extended(p: &Place) -> String {
    format!("https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current=temperature_2m,weather_code,is_day&hourly=temperature_2m,weather_code,precipitation_probability,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=6",p.latitude,p.longitude)
}
pub fn parse_extended(json: &str, fallback: (i64, i64, i64, i64)) -> Option<Forecast> {
    let v: Value = serde_json::from_str(json).ok()?;
    let now = v.get("current").and_then(|c| c.get("time")).and_then(Value::as_str).and_then(hour_of).unwrap_or(fallback);
    forecast_data(&v, now, 6)
}
pub fn forecast_url(p: &Place) -> String {
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current=temperature_2m,weather_code,is_day&hourly=temperature_2m,weather_code,precipitation_probability,is_day&daily=temperature_2m_max,temperature_2m_min,precipitation_probability_max&timezone=auto&forecast_days=2",
        p.latitude, p.longitude
    )
}

pub fn now_url(p: &Place) -> String {
    format!("https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current=temperature_2m,weather_code", p.latitude, p.longitude)
}

pub fn place_url(city: &str) -> String {
    format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=fr", crate::spotify::escape(city))
}

/// Code météo WMO → libellé et symbole.
pub fn describe(code: i64) -> (&'static str, &'static str) {
    match code {
        0 => ("Ensoleillé", "☀"),
        1 | 2 => ("Peu nuageux", "⛅"),
        3 => ("Couvert", "☁"),
        45 | 48 => ("Brouillard", "🌫"),
        51..=57 => ("Bruine", "🌦"),
        61..=67 => ("Pluie", "🌧"),
        71..=77 => ("Neige", "❄"),
        80..=82 => ("Averses", "🌦"),
        85 | 86 => ("Averses de neige", "🌨"),
        95..=99 => ("Orage", "⛈"),
        _ => ("—", "·"),
    }
}

/// « 7° », « 0° » pour -0,3 (jamais « -0 »), arrondi loin de zéro.
pub fn format_temp(c: f64) -> String {
    format!("{}°", c.round() as i64)
}

/// Famille d'animation du fond ; la nuit, pas de soleil ; un orage reste de la pluie (jamais de flash).
pub fn ambience(code: i64, night: bool) -> &'static str {
    match code {
        0 if night => "",
        0 => "sun",
        1..=3 => "clouds",
        45 | 48 => "fog",
        51..=67 | 80..=82 | 95.. => "rain",
        71..=77 | 85 | 86 => "snow",
        _ => "",
    }
}

/// Lieu gardé dans les options (latitude, longitude, nom) : pas de nouveau géocodage au prochain lancement.
pub fn cached_place(o: &std::collections::BTreeMap<String, String>, city: &str) -> Option<Place> {
    let (lat, lon) = (o.get("lat")?.parse().ok()?, o.get("lon")?.parse().ok()?);
    Some(Place { name: o.get("place").cloned().unwrap_or_else(|| city.to_owned()), latitude: lat, longitude: lon })
}

#[cfg(test)]
mod tests {
    #[test]
    fn city_time_and_tomorrow() {
        let json = r#"{"current":{"time":"2026-04-04T23:15","is_day":0,"temperature_2m":14,"weather_code":1},
    "hourly":{"time":["2026-04-04T22:00","2026-04-04T23:00","2026-04-05T00:00"],"temperature_2m":[15,14,13],"weather_code":[1,1,1],"is_day":[1,0,1]},
    "daily":{"time":["2026-04-04","2026-04-05"],"temperature_2m_max":[21,20],"temperature_2m_min":[11,10],"weather_code":[1,3]}}"#;
        let fc = super::parse_extended(json, (2026, 4, 4, 12)).unwrap();
        assert_eq!(fc.hours.len(), 2);
        assert!(fc.night && fc.hours[0].night && !fc.hours[1].night);
        assert_eq!(fc.days, vec![super::Day { weekday: 0, min: 10., max: 20., code: 3 }]);
    }
    use super::*;

    #[test]
    fn api() {
        assert_eq!(
            parse_place(r#"{"results":[{"name":"Brest","latitude":48.39,"longitude":-4.49}]}"#),
            Some(Place { name: "Brest".into(), latitude: 48.39, longitude: -4.49 })
        );
        for bad in ["{}", r#"{"results":[]}"#, "pas du json", r#"{"results":[{"name":"X"}]}"#] {
            assert!(parse_place(bad).is_none());
        }
        assert_eq!(parse_now(r#"{"current":{"temperature_2m":7.3,"weather_code":3}}"#), Some(Now { temperature: 7.3, code: 3 }));
        for bad in [r#"{"current":{}}"#, r#"{"current":{"temperature_2m":"chaud","weather_code":3}}"#, "[]", ""] {
            assert!(parse_now(bad).is_none());
        }
        assert_eq!(
            (describe(0), describe(3), describe(61), describe(71), describe(95), describe(1234)),
            (("Ensoleillé", "☀"), ("Couvert", "☁"), ("Pluie", "🌧"), ("Neige", "❄"), ("Orage", "⛈"), ("—", "·"))
        );
        for (c, e) in [(-0.3, "0°"), (-0.6, "-1°"), (6.8, "7°"), (0.0, "0°")] {
            assert_eq!(format_temp(c), e);
        }
        let json = r#"{"current":{"temperature_2m":13.4,"weather_code":61},
     "hourly":{"time":["2026-12-03T16:00","2026-12-03T17:00","2026-12-03T18:00","2026-12-03T19:00"],
               "temperature_2m":[14.0,13.5,12.1,11.0],"weather_code":[3,61,61,2],"precipitation_probability":[20,70,null,5]},
     "daily":{"time":["2026-12-03"],"temperature_2m_max":[15.2],"temperature_2m_min":[8.9],"precipitation_probability_max":[80]}}"#;
        let f = parse_forecast(json, (2026, 12, 3, 17), 3).unwrap();
        assert_eq!((f.now.temperature, f.min, f.max, f.rain), (13.4, Some(8.9), Some(15.2), Some(80)));
        assert_eq!(f.hours.iter().map(|h| h.time.3).collect::<Vec<_>>(), [17, 18, 19]);
        assert_eq!((f.hours[0].rain, f.hours[1].rain), (Some(70), None));
        assert!(parse_forecast("{}", (2026, 1, 1, 0), 6).is_none());
        for (code, night, e) in [
            (0, false, "sun"),
            (0, true, ""),
            (3, false, "clouds"),
            (61, false, "rain"),
            (95, false, "rain"),
            (73, false, "snow"),
            (45, false, "fog"),
        ] {
            assert_eq!(ambience(code, night), e);
        }
    }
}
