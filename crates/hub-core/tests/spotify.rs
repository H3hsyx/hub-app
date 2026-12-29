//! Logique du widget Spotify, mêmes cas que les tests C# (`SpotifyTests`, `LyricsTests`).

use hub_core::shape::{WidgetShape, WidgetSizeClass};
use hub_core::spotify::*;

fn shape(size: WidgetSizeClass, horizontal: bool, vertical: bool, banner: bool) -> Option<WidgetShape> {
    Some(WidgetShape { size, horizontal, vertical, banner })
}

#[test]
fn presentation_selon_la_taille() {
    use WidgetSizeClass::*;
    assert_eq!(resolve_mode(None, None), "vinyl");
    assert_eq!(resolve_mode(Some("ring"), shape(Compact, false, false, false)), "ring");
    assert_eq!(resolve_mode(Some("inconnu"), shape(Compact, false, false, false)), "mini");
    assert_eq!(resolve_mode(Some("auto"), shape(Medium, true, false, false)), "mini");
    assert_eq!(resolve_mode(None, shape(Large, true, false, false)), "vinyl");
    assert_eq!(resolve_mode(None, shape(Large, true, false, true)), "mini");
    let c = composition(None, shape(Medium, false, true, false), false);
    assert_eq!((c.mode, c.lyrics, c.queue), ("vinyl", true, false));
    let c = composition(None, shape(Large, false, false, false), true);
    assert_eq!((c.mode, c.lyrics, c.queue), ("vinyl", true, true));
    let c = composition(Some("queue"), shape(Medium, false, false, false), false);
    assert_eq!((c.mode, c.lyrics, c.queue), ("queue", false, true));
}

#[test]
fn paroles_lrc() {
    let lines = parse_lrc("[ar:M83]\n[00:12.50] Waiting in a car\n[00:05,1][01:00]Refrain\n[00:20.00]\nsans balise\n");
    let got: Vec<(i64, &str)> = lines.iter().map(|l| (l.at_ms, l.text.as_str())).collect();
    assert_eq!(got, vec![(5100, "Refrain"), (12500, "Waiting in a car"), (20000, ""), (60000, "Refrain")]);
    assert_eq!(index_at(&lines, 0), -1);
    assert_eq!(index_at(&lines, 5100), 0);
    assert_eq!(index_at(&lines, 15000), 1);
    assert_eq!(index_at(&lines, 999_999), 3);
    assert!(parse_lrc("").is_empty());
}

#[test]
fn titre_sans_invites() {
    assert_eq!(clean_title("Hot (Remix) [feat. Gunna]"), "Hot (Remix)");
    assert_eq!(clean_title("Song (with Someone)"), "Song");
    assert_eq!(clean_title("Song (FT. X) Live"), "Song Live");
    assert_eq!(clean_title("Featuring (Featherweight)"), "Featuring (Featherweight)");
}

#[test]
fn file_d_attente() {
    let json = r#"{"queue":[
        {"name":"Wait","artists":[{"name":"M83"},{"name":"X"}],"album":{"images":[
            {"url":"https://i.scdn.co/big","width":640},{"url":"https://i.scdn.co/small","width":64},{"url":"https://i.scdn.co/tiny","width":32}]}},
        {"name":"Episode","show":{"name":"Podcast"},"images":[{"url":"https://ailleurs.com/x","width":300}]},
        {"name":"","artists":[]}
    ]}"#;
    let q = parse_queue(json);
    assert_eq!(q.len(), 2);
    assert_eq!((q[0].artist.as_str(), q[0].cover.as_deref()), ("M83, X", Some("https://i.scdn.co/small")));
    assert_eq!((q[1].artist.as_str(), q[1].cover.as_deref()), ("Podcast", None));
    assert!(parse_queue("pas du json").is_empty());
}

#[test]
fn retour_de_connexion() {
    let p = parse_callback("GET /callback?code=a%2Fb&state=x+y HTTP/1.1").unwrap();
    assert_eq!(p, vec![("code".into(), "a/b".into()), ("state".into(), "x y".into())]);
    assert_eq!(parse_callback("GET /favicon.ico HTTP/1.1"), None);
    assert_eq!(parse_callback("GET /callback HTTP/1.1"), Some(vec![]));
    assert_eq!(base64_url(&[0xfb, 0xff]), "-_8");
    assert_eq!(escape("a b/é"), "a%20b%2F%C3%A9");
}

#[test]
fn temps() {
    assert_eq!(format_time(65_000), "1:05");
    assert_eq!(format_time(3_723_000), "1:02:03");
    assert_eq!(format_time(-5), "0:00");
    assert_eq!(progress(30_000, 0), 0.0);
    assert_eq!(progress(30_000, 120_000), 0.25);
    assert!(is_spotify("Spotify.exe") && is_spotify("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify") && !is_spotify("chrome"));
}

#[test]
fn paroles_en_ligne() {
    let (exact, search) = lyrics_urls("Hot (Remix) [feat. Gunna]", "Young Thug, Gunna", 192_500);
    assert_eq!(exact, "https://lrclib.net/api/get?track_name=Hot%20%28Remix%29&artist_name=Young%20Thug&duration=192");
    assert_eq!(search, "https://lrclib.net/api/search?track_name=Hot%20%28Remix%29&artist_name=Young%20Thug");
    assert!(!lyrics_urls("A", "B", 0).0.contains("duration"));
    assert_eq!(exact_lyrics(r#"{"syncedLyrics":"[00:01.00]a"}"#).len(), 1);
    assert!(exact_lyrics(r#"{"syncedLyrics":null}"#).is_empty() && exact_lyrics("panne").is_empty());
    let json = r#"[{"duration":300,"syncedLyrics":"[00:01]loin"},{"syncedLyrics":"[00:01]inconnu"},
                   {"duration":200,"syncedLyrics":null},{"duration":191,"syncedLyrics":"[00:01]proche"}]"#;
    assert_eq!(best_lyrics(json, 192_500)[0].text, "proche");
    assert!(best_lyrics("{}", 0).is_empty());
}

#[test]
fn disque() {
    let mut s = Spin::default();
    assert!(!s.active(0.0));
    s.set(true, 1000.0);
    assert_eq!(s.angle(1000.0), 0.0);
    assert!((s.angle(1550.0) - 35.0).abs() < 1e-9); // accélère : un quart du chemin à la moitié du temps
    assert!((s.angle(2100.0) - 140.0).abs() < 1e-9);
    assert!((s.angle(2100.0 + 3400.0) - 500.0).abs() < 1e-9);
    s.set(true, 3000.0); // déjà lancé : ne repart pas
    assert!((s.angle(2100.0) - 140.0).abs() < 1e-9);
    s.set(false, 2100.0);
    assert!((s.angle(2100.0) - 140.0).abs() < 1e-9 && (s.angle(9000.0) - 240.0).abs() < 1e-9);
    assert!(s.active(3000.0) && !s.active(3600.0));
    s.set(true, 2100.0);
    s.freeze(2100.0 + 1100.0);
    assert!(!s.active(3200.0) && (s.angle(9999.0) - 280.0).abs() < 1e-9);
}

#[test]
fn connexion_pkce_textes() {
    let url = authorize_url("abc 1", "CH", "ST");
    assert!(url.starts_with("https://accounts.spotify.com/authorize?response_type=code&client_id=abc%201&"));
    assert!(url.contains("&redirect_uri=http%3A%2F%2F127.0.0.1%3A43821%2Fcallback&"));
    assert!(url.contains("&scope=user-read-playback-state%20user-read-currently-playing&"));
    assert!(url.ends_with("&code_challenge_method=S256&code_challenge=CH&state=ST"));
    assert_eq!(
        form(&[("grant_type", "refresh_token"), ("refresh_token", "a+b/c=")]),
        "grant_type=refresh_token&refresh_token=a%2Bb%2Fc%3D"
    );

    let t = parse_tokens(r#"{"access_token":"A","refresh_token":"R","expires_in":3600}"#).unwrap();
    assert_eq!(t, Tokens { access: "A".into(), refresh: Some("R".into()), valid_s: 3540 });
    let t = parse_tokens(r#"{"access_token":"A"}"#).unwrap();
    assert_eq!((t.refresh, t.valid_s), (None, 3000));
    assert!(parse_tokens(r#"{"error":"invalid_grant"}"#).is_none());
    assert!(parse_tokens("pas du json").is_none());
    assert!(callback_page(true).contains("tu peux fermer cet onglet"));
    assert!(callback_page(false).contains("Connexion refusée"));
}

#[test]
fn retour_mal_forme_sans_panique() {
    // « %aé » coupait un caractère UTF-8 avant la correction
    assert_eq!(unescape("%aé"), "%aé");
    assert_eq!(unescape("%4"), "%4");
    assert_eq!(parse_callback("GET /callback?code=%aé&state=x HTTP/1.1").unwrap()[0].1, "%aé");
}
