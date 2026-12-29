//! Contenu vivant des widgets : ce qui change pendant que le hub est ouvert (l'heure…), dessiné par-dessus la carte
//! gardée en cache. Les widgets pas encore portés gardent leur nom en attendant (version d'essai seulement).

use crate::view::{CardView, Painter};
use hub_core::clock::LocalTime;
use hub_render::widgets::{content_rect, Part, CLOCK_PARTS};
use windows::core::Result;
use windows::Win32::System::SystemInformation::GetLocalTime;

/// Widgets déjà portés en Rust.
pub fn ported(kind: &str) -> bool {
    kind == "clock"
        || crate::spotify::is_spotify_card(kind)
        || crate::youtube::is_youtube(kind)
        || crate::twitch::is_twitch(kind)
        || crate::apps::is_apps(kind)
        || crate::live::is_live(kind)
}

/// Parties de texte réglables (onglet « Texte » des réglages).
pub fn parts(kind: &str) -> &'static [Part] {
    match kind {
        "clock" => &CLOCK_PARTS,
        "spotify" | "spotify-lyrics" => &hub_render::spotify::PARTS,
        "youtube" => &hub_render::youtube::PARTS,
        "twitch" => &hub_render::twitch::PARTS,
        "apps" => &hub_render::apps::PARTS,
        "calendar" => &hub_render::calendar::PARTS,
        "notes" => &hub_render::notes::PARTS,
        "launcher" | "notifications" => &[hub_render::widgets::HEADER_PART],
        "music" => &hub_render::spotify::PARTS[..4],
        "sites" => &hub_render::sites::PARTS,
        "timer" => &hub_render::timer::PARTS,
        "weather" => &hub_render::weather::WEATHER_PARTS,
        "clockweather" => &hub_render::weather::CLOCK_WEATHER_PARTS,
        "pc" => &hub_render::pc::PARTS,
        "system" => &hub_render::system::PARTS,
        _ => &[],
    }
}

/// Heure locale de Windows.
pub fn now() -> LocalTime {
    // SAFETY: lecture de l'heure locale.
    let t = unsafe { GetLocalTime() };
    LocalTime {
        year: t.wYear,
        month: t.wMonth as u8,
        day: t.wDay as u8,
        weekday: t.wDayOfWeek as u8,
        hour: t.wHour as u8,
        minute: t.wMinute as u8,
        second: t.wSecond as u8,
    }
}

/// Ce qui doit déclencher un nouveau dessin : l'heure affichée (à la seconde si une horloge montre les secondes).
pub fn tick_key(cards: &[CardView], t: &LocalTime) -> Option<(u8, u8)> {
    let clocks: Vec<&CardView> = cards.iter().filter(|c| c.kind == "clock").collect();
    if clocks.is_empty() {
        return None;
    }
    let seconds = clocks.iter().any(|c| c.options.get("seconds").is_some_and(|v| v == "true"));
    Some((t.minute, if seconds { t.second } else { 0 }))
}

/// Contenu d'une carte dans la zone de contenu (rembourrage de la carte), à l'échelle du contenu (petit écran).
pub fn draw(p: &Painter, c: &CardView, t: &LocalTime, now: f64) -> Result<()> {
    let gpu = p.gpu;
    if !ported(&c.kind) {
        return Ok(());
    }
    let area = content_rect(c.rect, &c.kind, c.glass);
    // contenu réduit du même facteur que la carte sur un écran plus petit que celui du rangement (LayoutTransform)
    let s = c.content_scale;
    let logical = hub_core::primitives::rect(0.0, 0.0, area.width / s, area.height / s);
    // SAFETY: transformation remise ensuite.
    unsafe {
        let mut old = windows_numerics::Matrix3x2::default();
        gpu.dc.GetTransform(&mut old);
        gpu.dc.SetTransform(
            &(windows_numerics::Matrix3x2::scale(s as f32, s as f32)
                * windows_numerics::Matrix3x2::translation(area.x as f32, area.y as f32)
                * old),
        );
        let r =
            hub_render::compact::foreground(gpu, hub_render::compact::custom(&c.kind, &c.options).unwrap_or(0), || match c.kind.as_str() {
                "clock" => hub_render::compact::clock_card(gpu, logical, t, &c.text_styles, &c.options),
                "youtube" => hub_render::smoked::scope(c.glass && crate::view::smoked(&c.kind), || {
                    p.youtube.map_or(Ok(()), |y| y.draw(gpu, c, logical, now))
                }),
                "twitch" => hub_render::smoked::scope(c.glass && crate::view::smoked(&c.kind), || {
                    p.twitch.map_or(Ok(()), |t| t.draw(gpu, c, logical, now))
                }),
                "apps" => hub_render::smoked::scope(c.glass && crate::view::smoked(&c.kind), || {
                    p.apps.map_or(Ok(()), |a| a.draw(gpu, c, logical, now))
                }),
                _ if p.live.is_some_and(|l| l.contains_key(&c.id)) => {
                    // verre fumé : en-têtes, boutons ronds, barres et tuiles prennent leur variante (Spotify la choisit lui-même)
                    hub_render::smoked::scope(c.glass && crate::view::smoked(&c.kind), || {
                        p.live.and_then(|l| l.get(&c.id)).map_or(Ok(()), |l| l.draw(gpu, c, logical, now))
                    })
                }
                _ => match (p.music, &c.spotify) {
                    (Some(m), Some(state)) => m.draw(gpu, c, state, logical, p.advanced, now),
                    _ => Ok(()),
                },
            });
        gpu.dc.SetTransform(&old);
        r
    }
}

/// Point de l'écran (déjà ramené dans la carte) dans le repère du contenu.
pub fn content_point(c: &CardView, local: hub_core::Point) -> hub_core::Point {
    let area = content_rect(c.rect, &c.kind, c.glass);
    let s = c.content_scale.max(0.01);
    hub_core::Point { x: (local.x - area.x) / s, y: (local.y - area.y) / s }
}

/// Le texte suit la taille de la carte (Viewbox) : les tailles sont relatives (« Taille (relative) »).
pub fn relative(kind: &str) -> bool {
    matches!(kind, "clock" | "calendar" | "timer")
}

/// Onglet « Options » du widget (`CreateSettingsView`), avec les options en attente d'« Enregistrer ».
/// `login` : état de la connexion Spotify en cours (message affiché, bouton grisé pendant l'attente).
pub fn options_view(
    kind: &str,
    options: &std::collections::BTreeMap<String, String>,
    login: &SpotifyLogin,
) -> Option<hub_render::ui::Node> {
    match kind {
        "photos" | "files" | "reminders" | "world" => Some(hub_render::forms::extra_options(kind, options)),
        "discord" => Some(hub_render::forms::discord_options(
            options.get("guild").map_or("", String::as_str),
            options.get("favorites").map_or("", String::as_str),
        )),
        "clock" => Some(hub_render::ui::vstack(vec![
            hub_render::forms::clock_options(
                options.get("format").is_some_and(|v| v == "12h"),
                options.get("seconds").is_some_and(|v| v == "true"),
            ),
            hub_render::ui::check("digital", "Petit format numérique", options.get("digital").is_some_and(|s| s == "true")),
        ])),
        "youtube" => {
            let get = |k: &str| options.get(k).map(String::as_str);
            let mode = hub_core::youtube::MODES.iter().position(|m| Some(m.0) == get("mode")).unwrap_or(0);
            let count = get("count").and_then(|c| c.trim().parse::<i64>().ok()).filter(|n| *n > 0).map_or(8, |n| n.min(20));
            let (names, selected) = browsers(get(hub_sys::browsers::OPTION));
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            Some(hub_render::forms::youtube_options(
                &get("channels").unwrap_or("").split('\n').map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n"),
                mode,
                get("sort") == Some("oldest"),
                // le champ montre ce qui a été tapé (même invalide), sinon le nombre retenu
                get("count").filter(|c| !c.trim().is_empty() && c.trim().parse::<i64>().is_err()).map_or(count.to_string(), String::from),
                &names,
                selected,
            ))
        }
        "weather" => Some(hub_render::forms::weather_options(options.get("city").map_or("", |c| c.trim()))),
        "clockweather" => Some(hub_render::ui::vstack(vec![
            hub_render::forms::weather_options(options.get("city").map_or("", |c| c.trim())),
            hub_render::forms::clock_options(
                options.get("format").is_some_and(|v| v == "12h"),
                options.get("seconds").is_some_and(|v| v == "true"),
            )
            .margin(hub_render::ui::th(0.0, 12.0, 0.0, 0.0)),
        ])),
        "timer" => {
            let m = options.get("minutes").map_or(String::new(), |m| m.trim().to_owned());
            let shown = if m.is_empty() { (hub_core::timer::parse_minutes(None) / 60_000).to_string() } else { m };
            Some(hub_render::forms::timer_options(&shown))
        }
        "notifications" => Some(hub_render::forms::notification_options(
            options.get("app").map_or("", String::as_str),
            options.get("important").map_or("", String::as_str),
            options.get("count").map_or("5", String::as_str),
        )),
        "sites" | "launcher" => {
            let rows = login.rows.clone().unwrap_or_else(|| {
                hub_core::sites::parse(options.get("sites").map(String::as_str)).into_iter().map(|s| (s.name, s.url)).collect()
            });
            let (names, selected) = browsers(options.get(hub_sys::browsers::OPTION).map(String::as_str));
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let sites = hub_render::forms::sites_options(&rows, &names, selected);
            Some(if kind == "launcher" {
                hub_render::forms::launcher_options(hub_core::apps::parse(options.get("apps").map(String::as_str)).len(), sites)
            } else {
                sites
            })
        }
        "pc" => {
            let get = |k: &str| options.get(k).map(String::as_str);
            let mode = hub_core::pc::MODES.iter().position(|m| Some(m.0) == get("mode")).unwrap_or(0);
            let shown = hub_core::pc::parse_shown(get("shown"));
            let checks = hub_core::pc::ALL_STATS.map(|k| shown.contains(&k));
            Some(hub_render::forms::pc_options(mode, &checks, get("drive").map(str::trim).filter(|d| !d.is_empty()).unwrap_or(r"C:\")))
        }
        "apps" => Some(hub_render::forms::apps_options(hub_core::apps::parse(options.get("apps").map(String::as_str)).len())),
        "twitch" => {
            let get = |k: &str| options.get(k).map(String::as_str);
            let (names, selected) = browsers(get(hub_sys::browsers::OPTION));
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let channels =
                get("channels").unwrap_or("").split('\n').map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
            Some(hub_render::forms::twitch_options(
                &channels,
                get("clientId").unwrap_or("").trim(),
                &hub_core::secret::unprotect(get("secret")),
                &names,
                selected,
            ))
        }
        "spotify" | "spotify-lyrics" => {
            let current = options.get("mode").map_or(if kind == "spotify-lyrics" { "lyrics" } else { "auto" }, String::as_str);
            let mode = hub_core::spotify::MODES.iter().position(|m| m.0 == current).unwrap_or(0);
            let connected = !hub_core::secret::unprotect(options.get("refresh").map(String::as_str)).is_empty();
            let status = login.note.unwrap_or(if connected { "Compte connecté." } else { "Compte non connecté." });
            Some(hub_render::forms::spotify_account_options(
                mode,
                options.get("immersive").is_some_and(|v| v == "true"),
                options.get("clientId").map_or("", String::as_str),
                status,
                !login.busy,
                connected,
            ))
        }
        _ => None,
    }
}

/// Connexion au compte Spotify depuis l'onglet « Options » (`SpotifyWidget.CreateSettingsView`).
#[derive(Debug, Clone, Default)]
pub struct SpotifyLogin {
    pub request: usize,
    /// message remplaçant « Compte connecté. » / « Compte non connecté. »
    pub note: Option<&'static str>,
    /// page Spotify ouverte, retour attendu
    pub busy: bool,
    /// lignes en cours d'édition (Sites, Lanceur), adresses invalides comprises
    pub rows: Option<Vec<(String, String)>>,
}

/// Liste « Ouvrir les liens avec » (`Browsers.Picker`) : « Navigateur par défaut » puis les navigateurs installés ;
/// rang du choix actuel (0 si absent ou désinstallé).
pub fn browsers(current: Option<&str>) -> (Vec<String>, usize) {
    let list = hub_sys::browsers::installed();
    let selected = current.and_then(|k| list.iter().position(|b| b.key.eq_ignore_ascii_case(k))).map_or(0, |i| i + 1);
    (std::iter::once("Navigateur par défaut".to_owned()).chain(list.into_iter().map(|b| b.name)).collect(), selected)
}

/// Clé du navigateur choisi dans la liste (vide : navigateur par défaut).
pub fn browser_key(index: usize) -> String {
    index.checked_sub(1).and_then(|i| hub_sys::browsers::installed().into_iter().nth(i)).map_or(String::new(), |b| b.key)
}
