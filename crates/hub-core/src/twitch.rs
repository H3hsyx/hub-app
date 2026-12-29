//! Logique du widget Twitch (`TwitchApi`, `TwitchLayout`) : API officielle (Client ID et Secret de l'utilisateur).
//! Sans accès au réseau : testé seul.

use crate::shape::{WidgetShape, WidgetSizeClass};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    pub login: String,
    pub name: String,
    pub game: String,
    pub title: String,
    pub viewers: i64,
    pub thumbnail: String,
}

/// (jeton, durée en secondes).
pub fn parse_token(json: &str) -> Option<(String, i64)> {
    let v: Value = serde_json::from_str(json).ok()?;
    Some((v.get("access_token")?.as_str()?.to_owned(), v.get("expires_in")?.as_i64()?))
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_owned()
}

pub fn parse_streams(json: &str) -> Vec<Stream> {
    let Ok(v) = serde_json::from_str::<Value>(json) else { return Vec::new() };
    let Some(data) = v.get("data").and_then(Value::as_array) else { return Vec::new() };
    // comme le C# : une entrée sans « user_login » ou « user_name » rend la liste illisible
    if data.iter().any(|s| s.get("user_login").and_then(Value::as_str).is_none() || s.get("user_name").and_then(Value::as_str).is_none()) {
        return Vec::new();
    }
    data.iter()
        .map(|s| Stream {
            login: text(s, "user_login"),
            name: text(s, "user_name"),
            game: text(s, "game_name"),
            title: text(s, "title"),
            viewers: s.get("viewer_count").and_then(Value::as_i64).unwrap_or(0),
            thumbnail: text(s, "thumbnail_url").replace("{width}", "320").replace("{height}", "180"),
        })
        .collect()
}

/// Photo de profil de chaque chaîne (login → adresse) ; seulement les images servies par Twitch.
pub fn parse_users(json: &str) -> Vec<(String, String)> {
    let Ok(v) = serde_json::from_str::<Value>(json) else { return Vec::new() };
    let Some(data) = v.get("data").and_then(Value::as_array) else { return Vec::new() };
    data.iter()
        .filter_map(|u| {
            let (login, url) = (u.get("login")?.as_str()?, u.get("profile_image_url")?.as_str()?);
            url.starts_with("https://static-cdn.jtvnw.net/").then(|| (login.to_owned(), url.to_owned()))
        })
        .collect()
}

/// « ZeratoR » ou « https://www.twitch.tv/zerator » → « zerator » ; `None` si ce n'est pas un nom de chaîne.
pub fn login(input: &str) -> Option<String> {
    let mut s = input.trim().to_owned();
    if s.to_ascii_lowercase().contains("twitch.tv/") {
        if !s.contains("://") {
            s = format!("https://{s}");
        }
        let rest = s.split_once("://")?.1;
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let host = host.rsplit('@').next()?.split(':').next()?;
        if !host.to_ascii_lowercase().ends_with("twitch.tv") {
            return None;
        }
        s = path.split(['?', '#']).next()?.split('/').find(|p| !p.is_empty()).unwrap_or("").to_owned();
    } else if s.contains('/') || s.contains(':') {
        return None; // une adresse d'un autre site
    }
    let s = s.to_lowercase();
    (s.len() >= 3 && s.len() <= 25 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')).then_some(s)
}

/// Logins des chaînes saisies (une par ligne), sans doublons ni saisies refusées.
pub fn logins(channels: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in channels.split('\n').map(str::trim).filter(|l| !l.is_empty()).filter_map(login) {
        if !out.contains(&l) {
            out.push(l);
        }
    }
    out
}

fn one_decimal(v: f64) -> String {
    let r = (v * 10.0).round() / 10.0;
    if r.fract() == 0.0 {
        format!("{r:.0}")
    } else {
        format!("{r:.1}").replace('.', ",")
    }
}

/// « 999 », « 1,2 k », « 1,5 M ».
pub fn viewers(n: i64) -> String {
    match n {
        n if n >= 1_000_000 => format!("{} M", one_decimal(n as f64 / 1_000_000.0)),
        n if n >= 1_000 => format!("{} k", one_decimal(n as f64 / 1_000.0)),
        n => n.to_string(),
    }
}

/// « list » si la carte est petite, « banner » si c'est un bandeau, sinon le stream principal en grand.
pub fn resolve_layout(shape: Option<WidgetShape>) -> &'static str {
    match shape {
        Some(s) if s.size == WidgetSizeClass::Compact => "list",
        Some(s) if s.banner => "banner",
        _ => "center",
    }
}

/// Stream suivant / précédent dans le carrousel, en boucle.
pub fn cycle(index: i64, delta: i64, count: i64) -> i64 {
    if count <= 0 {
        0
    } else {
        ((index + delta) % count + count) % count
    }
}
