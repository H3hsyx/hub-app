//! Tests repris de `tests/Hub.Tests/Widgets/TwitchTests.cs`.

use hub_core::shape::WidgetShape;
use hub_core::twitch::*;

#[test]
fn api() {
    assert_eq!(parse_token(r#"{"access_token":"abc123","expires_in":5000,"token_type":"bearer"}"#), Some(("abc123".into(), 5000)));
    assert_eq!(parse_token("{}"), None);
    assert_eq!(parse_token("pas du json"), None);
    let s = parse_streams(
        r#"{"data":[{"user_login":"zerator","user_name":"ZeratoR","game_name":"Minecraft","title":"ZEvent","viewer_count":12345,"thumbnail_url":"https://x/live_user_zerator-{width}x{height}.jpg"}]}"#,
    );
    assert_eq!(s.len(), 1);
    let z = &s[0];
    assert_eq!(
        (z.login.as_str(), z.name.as_str(), z.game.as_str(), z.title.as_str(), z.viewers),
        ("zerator", "ZeratoR", "Minecraft", "ZEvent", 12345)
    );
    assert_eq!(z.thumbnail, "https://x/live_user_zerator-320x180.jpg");
    for bad in ["{}", r#"{"data":null}"#, "nope"] {
        assert!(parse_streams(bad).is_empty());
    }
    let u = parse_users(
        r#"{"data":[{"login":"zerator","display_name":"ZeratoR","profile_image_url":"https://static-cdn.jtvnw.net/jtv_user_pictures/z.png"}]}"#,
    );
    assert_eq!(u, [("zerator".to_owned(), "https://static-cdn.jtvnw.net/jtv_user_pictures/z.png".to_owned())]);
    for bad in [r#"{"data":[{"login":"x","profile_image_url":"https://evil.com/a.png"}]}"#, "{}", "nope"] {
        assert!(parse_users(bad).is_empty());
    }
}

#[test]
fn saisie_et_affichage() {
    for (i, e) in [
        ("zerator", "zerator"),
        ("  ZeratoR ", "zerator"),
        ("https://www.twitch.tv/Squeezie", "squeezie"),
        ("twitch.tv/gotaga/videos", "gotaga"),
    ] {
        assert_eq!(login(i).as_deref(), Some(e), "{i}");
    }
    for bad in ["", "ab", "nom avec espace", "https://evil.com/zerator", "https://twitch.tv.evil.com/x/"] {
        assert_eq!(login(bad), None, "{bad}");
    }
    assert_eq!(logins("ZeratoR\n\nzerator\n https://evil.com/x \nsqueezie"), ["zerator", "squeezie"]);
    for (n, e) in [(999, "999"), (1234, "1,2 k"), (25400, "25,4 k"), (1500000, "1,5 M")] {
        assert_eq!(viewers(n), e);
    }
    assert_eq!(resolve_layout(Some(WidgetShape::of(180.0, 300.0, None))), "list");
    assert_eq!(resolve_layout(Some(WidgetShape::of(1000.0, 260.0, None))), "banner");
    assert_eq!(resolve_layout(Some(WidgetShape::of(480.0, 600.0, None))), "center");
    assert_eq!(resolve_layout(None), "center");
    for (i, d, c, e) in [(0, 1, 3, 1), (2, 1, 3, 0), (0, -1, 3, 2), (0, 1, 0, 0)] {
        assert_eq!(cycle(i, d, c), e);
    }
}
