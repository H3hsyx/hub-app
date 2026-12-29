//! Logique du widget Spotify (`SpotifyWidget.cs`, `SpotifyApi.cs`) : présentation selon la taille, paroles LRC,
//! file d'attente, connexion PKCE. Sans accès au réseau ni à Windows : testé seul.

use crate::shape::{WidgetShape, WidgetSizeClass};

/// Présentations proposées (identifiant, libellé dans les réglages).
pub const MODES: [(&str, &str); 7] = [
    ("auto", "Automatique (selon la taille)"),
    ("mini", "Mini lecteur"),
    ("vinyl", "Vinyle"),
    ("lyrics", "Paroles"),
    ("stack", "Pochettes empilées"),
    ("ring", "Anneau de temps"),
    ("queue", "File d'attente"),
];

/// Présentation réelle : le choix de l'utilisateur, ou en automatique celle qui convient à la forme de la carte.
pub fn resolve_mode(chosen: Option<&str>, shape: Option<WidgetShape>) -> &'static str {
    if let Some(c) = chosen {
        if c != "auto" {
            if let Some((id, _)) = MODES.iter().find(|(id, _)| *id == c) {
                return id;
            }
        }
    }
    let Some(s) = shape else { return "vinyl" };
    if s.size == WidgetSizeClass::Compact || s.banner || (s.horizontal && s.size != WidgetSizeClass::Large) {
        return "mini";
    }
    "vinyl"
}

/// Composition d'une présentation (`Rebuild`) : paroles et file d'attente affichées ou non.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Composition {
    pub mode: &'static str,
    pub lyrics: bool,
    pub queue: bool,
}

pub fn composition(chosen: Option<&str>, shape: Option<WidgetShape>, connected: bool) -> Composition {
    let mode = resolve_mode(chosen, shape);
    let large = shape.is_some_and(|s| s.size == WidgetSizeClass::Large);
    let tall = large || shape.is_some_and(|s| s.vertical);
    let horizontal = shape.is_some_and(|s| s.horizontal);
    Composition {
        mode,
        lyrics: mode == "lyrics" || (mode == "vinyl" && tall && !horizontal),
        queue: mode == "queue" || (mode == "vinyl" && tall && connected),
    }
}

/// Ligne de paroles synchronisées : instant (millisecondes) et texte.
#[derive(Clone, Debug, PartialEq)]
pub struct LyricLine {
    pub at_ms: i64,
    pub text: String,
}

/// Texte LRC (« [01:02.50] paroles ») → lignes triées ; les lignes vides restent (pauses instrumentales).
pub fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for raw in lrc.split('\n') {
        // balises « [mm:ss.xx] » au début de la ligne (plusieurs possibles), le texte suit la dernière
        let mut tags = Vec::new();
        let mut rest = raw;
        let mut last_end = None;
        let mut offset = 0;
        while let Some(open) = rest.find('[') {
            let Some(close) = rest[open..].find(']') else { break };
            let inner = &rest[open + 1..open + close];
            if let Some(ms) = tag_ms(inner) {
                tags.push(ms);
                last_end = Some(offset + open + close + 1);
            }
            offset += open + close + 1;
            rest = &rest[open + close + 1..];
        }
        let Some(end) = last_end else { continue };
        let text = raw[end..].trim().to_owned();
        for ms in tags {
            lines.push(LyricLine { at_ms: ms, text: text.clone() });
        }
    }
    lines.sort_by_key(|l| l.at_ms); // tri stable, comme OrderBy
    lines
}

/// « 01:02.50 » → 62 500 ms ; None si ce n'est pas une balise de temps (« [ar:M83] »).
fn tag_ms(inner: &str) -> Option<i64> {
    let (m, s) = inner.split_once(':')?;
    if m.is_empty() || !m.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let s = s.replace(',', ".");
    let (whole, frac) = s.split_once('.').map_or((s.as_str(), None), |(a, b)| (a, Some(b)));
    if whole.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || frac.is_some_and(|f| f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let seconds: f64 = s.parse().ok()?;
    Some(m.parse::<i64>().ok()? * 60_000 + (seconds * 1000.0).round() as i64)
}

/// Ligne en cours à cette position ; -1 avant la première.
pub fn index_at(lines: &[LyricLine], position_ms: i64) -> i32 {
    lines.partition_point(|l| l.at_ms <= position_ms) as i32 - 1
}

/// « Hot (Remix) [feat. Gunna] » → « Hot (Remix) » : les invités gênent la recherche.
pub fn clean_title(title: &str) -> String {
    let mut out = String::new();
    let mut rest = title;
    loop {
        let Some(open) = rest.find(['(', '[']) else {
            out.push_str(rest);
            break;
        };
        let after = &rest[open + 1..];
        let lower = after.to_lowercase();
        let guest = ["feat. ", "feat ", "ft. ", "ft ", "with "].iter().any(|p| lower.starts_with(p));
        match (guest, after.find([')', ']'])) {
            (true, Some(close)) => {
                out.push_str(rest[..open].trim_end());
                rest = &after[close + 1..];
            }
            _ => {
                out.push_str(&rest[..open + 1]);
                rest = after;
            }
        }
    }
    out.trim().to_owned()
}

/// Morceau de la file « À suivre ».
#[derive(Clone, Debug, PartialEq)]
pub struct QueueItem {
    pub title: String,
    pub artist: String,
    pub cover: Option<String>,
}

/// Réponse de `/me/player/queue` → morceaux (titre, artistes ou émission, plus petite pochette d'au moins 64 px
/// hébergée par Spotify).
pub fn parse_queue(json: &str) -> Vec<QueueItem> {
    let mut items = Vec::new();
    let Ok(doc) = serde_json::from_str::<serde_json::Value>(json) else { return items };
    let Some(queue) = doc.get("queue").and_then(|q| q.as_array()) else { return items };
    for e in queue {
        let title = e.get("name").and_then(|n| n.as_str()).unwrap_or("").to_owned();
        let artist = match e.get("artists").and_then(|a| a.as_array()) {
            Some(a) => a.iter().filter_map(|x| x.get("name").and_then(|n| n.as_str())).collect::<Vec<_>>().join(", "),
            None => e.get("show").and_then(|s| s.get("name")).and_then(|n| n.as_str()).unwrap_or("").to_owned(),
        };
        let images = e.get("album").and_then(|a| a.get("images")).or_else(|| e.get("images")).and_then(|i| i.as_array());
        let cover = images.and_then(|images| {
            images
                .iter()
                .filter_map(|i| {
                    let url = i.get("url")?.as_str()?;
                    let w = i.get("width").and_then(|w| w.as_i64()).unwrap_or(0);
                    url.starts_with("https://i.scdn.co/").then(|| (if w >= 64 { w } else { i64::MAX }, url.to_owned()))
                })
                .min_by_key(|(w, _)| *w) // premier des plus petits, comme OrderBy().First()
                .map(|(_, u)| u)
        });
        if !title.is_empty() {
            items.push(QueueItem { title, artist, cover });
        }
    }
    items
}

pub const PORT: u16 = 43821;
pub const REDIRECT_URI: &str = "http://127.0.0.1:43821/callback";
pub const SCOPES: &str = "user-read-playback-state user-read-currently-playing";

pub fn base64_url(data: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(data)
}

/// « GET /callback?code=abc&state=xyz HTTP/1.1 » → paramètres ; None si ce n'est pas le retour de Spotify.
pub fn parse_callback(request_line: &str) -> Option<Vec<(String, String)>> {
    let target = request_line.split(' ').nth(1)?;
    if !target.starts_with("/callback") {
        return None;
    }
    let Some((_, query)) = target.split_once('?') else { return Some(Vec::new()) };
    let mut out: Vec<(String, String)> = Vec::new();
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        if let Some(eq) = pair.find('=').filter(|&e| e > 0) {
            let key = unescape(&pair[..eq]);
            let value = unescape(&pair[eq + 1..].replace('+', " "));
            out.retain(|(k, _)| *k != key); // la dernière valeur gagne, comme le dictionnaire du C#
            out.push((key, value));
        }
    }
    Some(out)
}

/// Décodage « %xx » (Uri.UnescapeDataString) ; une séquence invalide reste telle quelle.
pub fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            // octets et non tranche de texte : « %aé » ne doit pas couper un caractère (panique)
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

/// Encodage d'une valeur d'URL (Uri.EscapeDataString : tout sauf les caractères non réservés).
pub fn escape(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Page d'autorisation Spotify (PKCE S256), comme `SpotifyApi.LoginAsync`.
pub fn authorize_url(client_id: &str, challenge: &str, state: &str) -> String {
    format!(
        "https://accounts.spotify.com/authorize?response_type=code&client_id={}&redirect_uri={}&scope={}&code_challenge_method=S256&code_challenge={challenge}&state={state}",
        escape(client_id),
        escape(REDIRECT_URI),
        escape(SCOPES)
    )
}

/// Corps « application/x-www-form-urlencoded ».
pub fn form(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(k, v)| format!("{}={}", escape(k), escape(v))).collect::<Vec<_>>().join("&")
}

/// Jetons rendus par `accounts.spotify.com/api/token`.
#[derive(Debug, Clone, PartialEq)]
pub struct Tokens {
    pub access: String,
    pub refresh: Option<String>,
    /// Durée de validité gardée, une minute de marge déjà retirée (3000 s si absente, comme le C#).
    pub valid_s: i64,
}

pub fn parse_tokens(json: &str) -> Option<Tokens> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let access = v.get("access_token")?.as_str()?.to_owned();
    let refresh = v.get("refresh_token").and_then(|r| r.as_str()).map(str::to_owned);
    let valid_s = v.get("expires_in").and_then(serde_json::Value::as_i64).map_or(3000, |e| e - 60);
    Some(Tokens { access, refresh, valid_s })
}

/// Page affichée dans le navigateur au retour (même texte que le C#).
pub fn callback_page(ok: bool) -> String {
    let page = if ok {
        "C'est bon, tu peux fermer cet onglet et revenir au hub."
    } else {
        "Connexion refusée ou expirée. Réessaie depuis les réglages du widget."
    };
    format!(
        "<!doctype html><meta charset=utf-8><body style=\"font-family:Segoe UI;background:#18171d;color:#eee;display:grid;place-items:center;height:90vh\"><h2>{page}</h2>"
    )
}

/// « 1:05 », « 1:02:03 » (MusicFormat.Time).
pub fn format_time(ms: i64) -> String {
    let s = (ms / 1000).max(0);
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Fraction jouée (MusicFormat.Progress).
pub fn progress(pos_ms: i64, end_ms: i64) -> f64 {
    if end_ms <= 0 {
        0.0
    } else {
        (pos_ms as f64 / end_ms as f64).clamp(0.0, 1.0)
    }
}

/// Le lecteur est-il Spotify (identifiant d'appli de la session multimédia) ?
pub fn is_spotify(app_id: &str) -> bool {
    app_id.to_lowercase().contains("spotify")
}

// ---------------------------------------------------------------------------------------------
// Paroles en ligne (LRCLIB) : seuls le titre, l'artiste et la durée sont envoyés
// ---------------------------------------------------------------------------------------------

/// Adresses à essayer : morceau exact (avec sa durée), puis recherche.
pub fn lyrics_urls(title: &str, artist: &str, duration_ms: i64) -> (String, String) {
    let track = escape(&clean_title(title));
    let who = escape(artist.split(',').next().unwrap_or("").trim());
    let d = (duration_ms as f64 / 1000.0).round_ties_even() as i64;
    let query = format!("track_name={track}&artist_name={who}");
    let duration = if d > 0 { format!("&duration={d}") } else { String::new() };
    (format!("https://lrclib.net/api/get?{query}{duration}"), format!("https://lrclib.net/api/search?{query}"))
}

/// Paroles d'un morceau exact ; vide s'il n'a pas de paroles synchronisées.
pub fn exact_lyrics(json: &str) -> Vec<LyricLine> {
    let doc: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    parse_lrc(doc.get("syncedLyrics").and_then(|s| s.as_str()).unwrap_or(""))
}

/// Paroles du résultat de recherche dont la durée est la plus proche.
pub fn best_lyrics(json: &str, duration_ms: i64) -> Vec<LyricLine> {
    let doc: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let gap = |e: &serde_json::Value| e.get("duration").and_then(|d| d.as_f64()).map_or(999.0, |d| (d - duration_ms as f64 / 1000.0).abs());
    let best = doc
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| Some((gap(e), e.get("syncedLyrics")?.as_str()?)))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    best.map_or(Vec::new(), |(_, lrc)| parse_lrc(lrc))
}

// ---------------------------------------------------------------------------------------------
// Disque
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum SpinPhase {
    Still,
    Turning,
    Slowing,
}

/// Rotation du disque : il accélère en démarrant (1,1 s), tourne en 3,4 s par tour, et ralentit à la pause (1,5 s).
#[derive(Clone, Copy, Debug)]
pub struct Spin {
    phase: SpinPhase,
    from: f64,
    start: f64,
}

impl Default for Spin {
    fn default() -> Self {
        Spin { phase: SpinPhase::Still, from: 0.0, start: 0.0 }
    }
}

impl Spin {
    pub fn angle(&self, now: f64) -> f64 {
        let t = (now - self.start).max(0.0);
        match self.phase {
            SpinPhase::Still => self.from,
            SpinPhase::Turning if t < 1100.0 => self.from + 140.0 * (t / 1100.0).powi(2),
            SpinPhase::Turning => self.from + 140.0 + (t - 1100.0) / 3400.0 * 360.0,
            SpinPhase::Slowing => self.from + 100.0 * (1.0 - (1.0 - (t / 1500.0).min(1.0)).powi(3)),
        }
    }

    pub fn turning(&self) -> bool {
        self.phase == SpinPhase::Turning
    }

    pub fn set(&mut self, on: bool, now: f64) {
        if on != self.turning() {
            *self = Spin { phase: if on { SpinPhase::Turning } else { SpinPhase::Slowing }, from: self.angle(now) % 360.0, start: now };
        }
    }

    /// Arrêt immédiat, à l'angle affiché (hub fermé ou animations coupées).
    pub fn freeze(&mut self, now: f64) {
        *self = Spin { phase: SpinPhase::Still, from: self.angle(now) % 360.0, start: now };
    }

    pub fn active(&self, now: f64) -> bool {
        self.turning() || (self.phase == SpinPhase::Slowing && now < self.start + 1500.0)
    }
}
