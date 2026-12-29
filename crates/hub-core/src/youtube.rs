//! Logique du widget YouTube (`YouTubeApi`, `YouTubeModes`) : flux publics des chaînes, sans compte ni clé.
//! Sans accès au réseau : testé seul.

use crate::shape::{WidgetShape, WidgetSizeClass};

#[derive(Debug, Clone, PartialEq)]
pub struct Video {
    pub id: String,
    pub title: String,
    pub channel: String,
    /// secondes depuis 1970 (UTC)
    pub published: i64,
    pub channel_id: String,
    pub views: i64,
    pub is_short: bool,
}

impl Video {
    pub fn url(&self) -> String {
        format!("https://www.youtube.com/watch?v={}", self.id)
    }
    /// 320 × 180 ; `big` : 480 × 360 (`hqdefault`).
    pub fn thumbnail(&self, big: bool) -> String {
        format!("https://i.ytimg.com/vi/{}/{}.jpg", self.id, if big { "hqdefault" } else { "mqdefault" })
    }
}

pub const MODES: [(&str, &str); 6] = [
    ("auto", "Automatique (selon la taille)"),
    ("grid", "Grille"),
    ("list", "Liste compacte"),
    ("featured", "Vidéo à la une"),
    ("bento", "Bento"),
    ("carousel", "Carrousel horizontal"),
];

pub fn resolve_mode(chosen: Option<&str>, shape: Option<WidgetShape>) -> &'static str {
    if let Some(m) = MODES.iter().find(|m| Some(m.0) == chosen && m.0 != "auto") {
        return m.0;
    }
    match shape {
        None => "grid",
        Some(s) if s.banner => "carousel",
        Some(s) if s.size == WidgetSizeClass::Compact => "list",
        Some(s) if s.size == WidgetSizeClass::Large => {
            if s.horizontal {
                "bento"
            } else {
                "featured"
            }
        }
        _ => "grid",
    }
}

/// Publiée depuis la dernière visite (et il y a moins d'une semaine) : badge « Nouveau ».
pub fn is_new(published: i64, last_seen: Option<i64>, now: i64) -> bool {
    last_seen.is_some_and(|seen| published > seen && now - published < 7 * 86_400)
}

/// Filtre par chaîne puis tri chronologique, limité au nombre choisi.
pub fn select(videos: &[Video], channel: Option<&str>, oldest_first: bool, count: usize) -> Vec<Video> {
    let mut v: Vec<Video> = videos.iter().filter(|v| channel.is_none_or(|c| v.channel_id == c)).cloned().collect();
    if oldest_first {
        v.sort_by_key(|v| v.published);
    } else {
        v.sort_by_key(|v| std::cmp::Reverse(v.published));
    }
    v.truncate(count);
    v
}

/// Vidéos de toutes les chaînes, sans les Shorts ni les doublons, les plus récentes d'abord.
pub fn merge(feeds: Vec<Vec<Video>>, count: usize) -> Vec<Video> {
    let mut out: Vec<Video> = Vec::new();
    for v in feeds.into_iter().flatten().filter(|v| !v.is_short) {
        if !out.iter().any(|o| o.id == v.id) {
            out.push(v);
        }
    }
    out.sort_by_key(|v| std::cmp::Reverse(v.published)); // tri stable, comme OrderByDescending
    out.truncate(count);
    out
}

fn short(v: f64) -> String {
    // « 5,2 k » mais « 91 k » : une décimale seulement sous 10
    if v < 10.0 {
        let r = (v * 10.0).round() / 10.0;
        if r.fract() == 0.0 {
            format!("{r:.0}")
        } else {
            format!("{r:.1}").replace('.', ",")
        }
    } else {
        format!("{:.0}", v.round_ties_even())
    }
}

pub fn format_views(n: i64) -> String {
    match n {
        n if n >= 1_000_000 => format!("{} M vues", short(n as f64 / 1_000_000.0)),
        n if n >= 1_000 => format!("{} k vues", short(n as f64 / 1_000.0)),
        1 => "1 vue".into(),
        n => format!("{n} vues"),
    }
}

/// Nombre de colonnes de la grille selon la largeur du widget (cartes d'environ 210 px).
pub fn columns(width: f64) -> usize {
    ((width / 210.0) as i64).clamp(1, 4) as usize
}

/// « à l'instant », « il y a 5 min », « il y a 3 h », « hier », « il y a 4 j » (`NotificationFormat.Ago`).
pub fn ago(now: i64, t: i64) -> String {
    let d = now - t;
    match d {
        d if d < 60 => "à l'instant".into(),
        d if d < 3600 => format!("il y a {} min", d / 60),
        d if d < 86_400 => format!("il y a {} h", d / 3600),
        d if d < 2 * 86_400 => "hier".into(),
        d => format!("il y a {} j", d / 86_400),
    }
}

fn is_channel_id(s: &str) -> bool {
    s.len() == 24 && s.starts_with("UC") && s[2..].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Saisie de l'utilisateur → (identifiant direct, ou page de la chaîne à lire) ; (None, None) si refusée.
pub fn classify(input: &str) -> (Option<String>, Option<String>) {
    let s = input.trim();
    if s.is_empty() || s.contains(' ') {
        return (None, None);
    }
    if is_channel_id(s) {
        return (Some(s.into()), None);
    }
    if s.starts_with('@') {
        return (None, Some(format!("https://www.youtube.com/{s}")));
    }
    if let Some((_, rest)) = s.split_once("://") {
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let host = host.rsplit('@').next().unwrap_or("").split(':').next().unwrap_or("");
        // seulement youtube.com : l'adresse saisie ne doit pas faire contacter un autre site
        if !host.to_ascii_lowercase().ends_with("youtube.com") {
            return (None, None);
        }
        let path = path.split(['?', '#']).next().unwrap_or("");
        let seg: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        if seg.len() >= 2 && seg[0] == "channel" && is_channel_id(seg[1]) {
            return (Some(seg[1].into()), None);
        }
        if seg.first().is_some_and(|p| p.starts_with('@')) {
            return (None, Some(format!("https://www.youtube.com/{}", seg[0])));
        }
        return (None, None);
    }
    if s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) {
        (None, Some(format!("https://www.youtube.com/@{s}")))
    } else {
        (None, None)
    }
}

/// Identifiant de la chaîne dans sa page : lien canonique, sinon « externalId ».
pub fn channel_id_from_page(html: &str) -> Option<String> {
    let after = |marker: &str| {
        html.match_indices(marker).find_map(|(i, _)| {
            let id = html.get(i + marker.len()..i + marker.len() + 24)?;
            (is_channel_id(id) && html[i + marker.len() + 24..].starts_with('"')).then(|| id.to_owned())
        })
    };
    after("rel=\"canonical\" href=\"https://www.youtube.com/channel/").or_else(|| after("\"externalId\":\""))
}

/// Photo de la chaîne, seulement si YouTube la sert (la page ne doit pas faire charger une image d'un autre site).
pub fn avatar_from_page(html: &str) -> Option<String> {
    const MARK: &str = "<meta property=\"og:image\" content=\"";
    html.match_indices(MARK).find_map(|(i, _)| {
        let rest = &html[i + MARK.len()..];
        let url = &rest[..rest.find('"')?];
        let ok = ["https://yt3.googleusercontent.com/", "https://yt3.ggpht.com/"].iter().any(|p| url.len() > p.len() && url.starts_with(p));
        ok.then(|| url.to_owned())
    })
}

/// Entités XML (&amp; &lt; &gt; &quot; &apos; &#n; &#xh;).
pub fn xml_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|&e| e <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if name.starts_with("#x") => u32::from_str_radix(&name[2..], 16).ok().and_then(char::from_u32),
            _ if name.starts_with('#') => name[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Texte du premier élément `<tag …>texte</tag>` (sans CDATA : les flux YouTube n'en ont pas).
fn element<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}");
    let mut from = 0;
    while let Some(i) = xml[from..].find(&open).map(|i| i + from) {
        let after = &xml[i + open.len()..];
        if after.starts_with(['>', ' ', '/']) {
            let gt = after.find('>')?;
            if after[..gt].ends_with('/') {
                return Some("");
            }
            let body = &after[gt + 1..];
            return Some(&body[..body.find(&format!("</{tag}>"))?]);
        }
        from = i + open.len();
    }
    None
}

/// Valeur d'un attribut dans la première balise `<tag …>`.
fn attribute<'a>(xml: &'a str, tag: &str, name: &str) -> Option<&'a str> {
    let i = xml.find(&format!("<{tag} "))?;
    let head = &xml[i..i + xml[i..].find('>')?];
    let key = format!(" {name}=\"");
    let v = &head[head.find(&key)? + key.len()..];
    Some(&v[..v.find('"')?])
}

/// Flux Atom d'une chaîne ; vide si illisible.
pub fn parse_feed(xml: &str) -> Vec<Video> {
    let mut out = Vec::new();
    for chunk in xml.split("<entry>").skip(1) {
        let entry = chunk.split("</entry>").next().unwrap_or("");
        let text = |tag| element(entry, tag).map(xml_unescape).unwrap_or_default();
        let id = text("yt:videoId");
        if id.is_empty() {
            continue;
        }
        let author = element(entry, "author").unwrap_or("");
        let mut is_short = false;
        let mut rest = entry;
        while let Some(i) = rest.find("<link ") {
            let tag = &rest[i..i + rest[i..].find('>').unwrap_or(rest.len() - i)];
            is_short |= tag.contains("/shorts/");
            rest = &rest[i + 6..];
        }
        out.push(Video {
            id,
            title: text("title"),
            channel: element(author, "name").map(xml_unescape).unwrap_or_default(),
            published: element(entry, "published").and_then(parse_iso).unwrap_or(i64::MIN),
            channel_id: text("yt:channelId"),
            views: attribute(entry, "media:statistics", "views").and_then(|v| v.parse().ok()).unwrap_or(0),
            is_short,
        });
    }
    out
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// « 2024-05-01T10:20:30+02:00 », « …Z », « ….1234567+01:00 » → secondes UTC.
pub fn parse_iso(s: &str) -> Option<i64> {
    let s = s.trim();
    let b = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b't' | b' ') || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?, n(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return None;
    }
    let mut rest = &s[19..];
    if let Some(r) = rest.strip_prefix('.') {
        rest = r.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    let offset = match rest {
        "" | "Z" | "z" => 0,
        r if r.len() == 6 && (r.starts_with('+') || r.starts_with('-')) && &r[3..4] == ":" => {
            let v = r[1..3].parse::<i64>().ok()? * 3600 + r[4..6].parse::<i64>().ok()? * 60;
            if r.starts_with('-') {
                -v
            } else {
                v
            }
        }
        _ => return None,
    };
    Some(days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + se - offset)
}

/// Date au format « o » de .NET, en UTC (`2026-12-22T16:06:17.0000000+00:00`) : relue telle quelle par le C#.
pub fn format_iso(t: i64) -> String {
    let (days, secs) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    // civil_from_days
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.0000000+00:00", secs / 3600, secs % 3600 / 60, secs % 60)
}

/// Table « saisie → identifiant » ou « identifiant → photo » gardée en JSON dans les options ; vide si illisible.
pub fn read_map(json: Option<&str>) -> std::collections::BTreeMap<String, String> {
    json.and_then(|j| serde_json::from_str(j).ok()).unwrap_or_default()
}

pub fn write_map(map: &std::collections::BTreeMap<String, String>) -> String {
    serde_json::to_string(map).unwrap_or_else(|_| "{}".into())
}
