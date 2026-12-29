//! Tests repris de `tests/Hub.Tests/Widgets/YouTubeTests.cs`.

use hub_core::shape::WidgetShape;
use hub_core::youtube::*;

const FEED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns:yt="http://www.youtube.com/xml/schemas/2015" xmlns:media="http://search.yahoo.com/mrss/" xmlns="http://www.w3.org/2005/Atom">
 <title>Le Monde</title>
 <entry>
  <yt:videoId>EP9AyuO91Qc</yt:videoId>
  <yt:channelId>UCX6OQ3DkcsbYNE6H8uQQuVA</yt:channelId>
  <title>Grève du 1er décembre &amp; &#233;t&#xE9;</title>
  <link rel="alternate" href="https://www.youtube.com/watch?v=EP9AyuO91Qc"/>
  <author><name>Le Monde</name><uri>https://x</uri></author>
  <published>2026-12-01T19:15:39+00:00</published>
  <media:group><media:community><media:statistics views="51232900"/></media:community></media:group>
 </entry>
 <entry>
  <yt:videoId>AAAAAAAAAAA</yt:videoId>
  <title>Plus ancienne</title>
  <author><name>Le Monde</name></author>
  <published>2026-11-30T09:00:00+01:00</published>
 </entry>
 <entry>
  <yt:videoId>K1hX54cdhA8</yt:videoId>
  <title>Un Short</title>
  <link rel="alternate" href="https://www.youtube.com/shorts/K1hX54cdhA8"/>
  <author><name>Le Monde</name></author>
  <published>2026-12-01T12:00:00+00:00</published>
 </entry>
</feed>"#;

#[test]
fn flux() {
    let v = parse_feed(FEED);
    assert_eq!(v.len(), 3);
    assert_eq!((v[0].id.as_str(), v[0].title.as_str(), v[0].channel.as_str()), ("EP9AyuO91Qc", "Grève du 1er décembre & été", "Le Monde"));
    assert_eq!(v[0].published, parse_iso("2026-12-01T19:15:39Z").unwrap());
    assert_eq!(v[1].published, parse_iso("2026-11-30T08:00:00.0000000+00:00").unwrap());
    assert_eq!(
        (v[0].views, v[0].channel_id.as_str(), v[0].is_short, v[2].is_short, v[1].views),
        (51232900, "UCX6OQ3DkcsbYNE6H8uQQuVA", false, true, 0)
    );
    assert_eq!(v[0].thumbnail(false), "https://i.ytimg.com/vi/EP9AyuO91Qc/mqdefault.jpg");
    assert_eq!(v[0].url(), "https://www.youtube.com/watch?v=EP9AyuO91Qc");
    for bad in ["", "pas du xml", "<feed></feed>"] {
        assert!(parse_feed(bad).is_empty());
    }
    let merged = merge(vec![v.clone(), v[..1].to_vec()], 3);
    assert_eq!(merged.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), ["EP9AyuO91Qc", "AAAAAAAAAAA"]);
    let t = parse_iso("2026-12-22T16:06:17+00:00").unwrap();
    assert_eq!(format_iso(t), "2026-12-22T16:06:17.0000000+00:00");
    assert_eq!(parse_iso(&format_iso(t)), Some(t));
}

#[test]
fn pages_et_saisie() {
    let html = r#"<a href="/channel/UCzzzzzzzzzzzzzzzzzzzzzz">autre</a><link rel="canonical" href="https://www.youtube.com/channel/UCYpRDnhk5H8h16jpS84uqsA">"#;
    assert_eq!(channel_id_from_page(html).as_deref(), Some("UCYpRDnhk5H8h16jpS84uqsA"));
    assert_eq!(channel_id_from_page(r#"x"externalId":"UCYpRDnhk5H8h16jpS84uqsA","#).as_deref(), Some("UCYpRDnhk5H8h16jpS84uqsA"));
    assert_eq!(channel_id_from_page("<html>consentement</html>"), None);
    let ok = r#"<meta property="og:image" content="https://yt3.googleusercontent.com/abc=s900">"#;
    assert_eq!(avatar_from_page(ok).as_deref(), Some("https://yt3.googleusercontent.com/abc=s900"));
    assert_eq!(avatar_from_page(r#"<meta property="og:image" content="https://evil.com/x.png">"#), None);
    let id = "UCYpRDnhk5H8h16jpS84uqsA";
    let cases: [(&str, Option<&str>, Option<&str>); 5] = [
        (id, Some(id), None),
        ("https://www.youtube.com/channel/UCYpRDnhk5H8h16jpS84uqsA", Some(id), None),
        ("@LeMondefr", None, Some("https://www.youtube.com/@LeMondefr")),
        ("https://www.youtube.com/@squeezie/videos", None, Some("https://www.youtube.com/@squeezie")),
        ("LeMondefr", None, Some("https://www.youtube.com/@LeMondefr")),
    ];
    for (input, i, p) in cases {
        assert_eq!(classify(input), (i.map(String::from), p.map(String::from)), "{input}");
    }
    for bad in ["", "https://evil.com/@x", "a b", "https://youtube.com.evil.net/@x"] {
        assert_eq!(classify(bad), (None, None), "{bad}");
    }
}

#[test]
fn affichage() {
    for (n, s) in [
        (20, "20 vues"),
        (1, "1 vue"),
        (91_400, "91 k vues"),
        (5_200, "5,2 k vues"),
        (484_000_000, "484 M vues"),
        (1_250_000, "1,3 M vues"),
    ] {
        assert_eq!(format_views(n), s);
    }
    for (w, c) in [(150.0, 1), (500.0, 2), (700.0, 3), (2000.0, 4)] {
        assert_eq!(columns(w), c);
    }
    for (s, t) in [(30, "à l'instant"), (300, "il y a 5 min"), (7200, "il y a 2 h"), (90_000, "hier"), (4 * 86_400, "il y a 4 j")] {
        assert_eq!(ago(1_000_000, 1_000_000 - s), t);
    }
    let now = 2_000_000_000;
    let seen = now - 5 * 3600;
    assert!(is_new(now - 3600, Some(seen), now));
    assert!(!is_new(now - 6 * 3600, Some(seen), now));
    assert!(!is_new(now - 8 * 86_400, Some(now - 30 * 86_400), now));
    assert!(!is_new(now - 3600, None, now));
    let v = |id: &str, ch: &str, days: i64| Video {
        id: id.into(),
        title: id.into(),
        channel: ch.into(),
        published: now - days * 86_400,
        channel_id: ch.into(),
        views: 0,
        is_short: false,
    };
    let vids = [v("a", "UC1", 1), v("b", "UC2", 2), v("c", "UC1", 3)];
    let ids = |l: Vec<Video>| l.into_iter().map(|v| v.id).collect::<Vec<_>>();
    assert_eq!(ids(select(&vids, Some("UC1"), false, 10)), ["a", "c"]);
    assert_eq!(ids(select(&vids, None, true, 10)), ["c", "b", "a"]);
    assert_eq!(select(&vids, None, false, 1).len(), 1);
    assert_eq!(resolve_mode(None, Some(WidgetShape::of(180.0, 300.0, None))), "list");
    assert_eq!(resolve_mode(Some("auto"), Some(WidgetShape::of(900.0, 250.0, None))), "carousel");
    assert_eq!(resolve_mode(Some("auto"), Some(WidgetShape::of(600.0, 900.0, None))), "featured");
    assert_eq!(resolve_mode(Some("auto"), Some(WidgetShape::of(1000.0, 600.0, None))), "bento");
    assert_eq!(resolve_mode(Some("grid"), Some(WidgetShape::of(180.0, 300.0, None))), "grid");
}
