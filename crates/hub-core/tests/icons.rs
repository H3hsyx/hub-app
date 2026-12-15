//! Port de IconsTests.cs, plus la lecture des tracés.
use hub_core::icons::{get, names, parse, Segment, PAUSED, PLAYING};

#[test]
fn toutes_les_icones_se_lisent() {
    let mut n = 0;
    for name in names() {
        assert_ne!(get(name), "M0,0");
        assert!(parse(get(name)).is_some_and(|s| !s.is_empty()), "{name}");
        n += 1;
    }
    assert_eq!(n, 30);
    assert!(parse(PLAYING).is_some() && parse(PAUSED).is_some());
}

#[test]
fn icone_inconnue_trace_vide() {
    assert_eq!(get("nimporte"), "M0,0");
}

#[test]
fn lecture_des_commandes() {
    assert_eq!(
        parse("M12,3 A9,9 0 1 1 11.99,3 Z M12,7 V12 L15,14 H16").unwrap(),
        vec![
            Segment::Move(12.0, 3.0),
            Segment::Arc { rx: 9.0, ry: 9.0, rotation: 0.0, large: true, clockwise: true, x: 11.99, y: 3.0 },
            Segment::Close,
            Segment::Move(12.0, 7.0),
            Segment::Line(12.0, 12.0),
            Segment::Line(15.0, 14.0),
            Segment::Line(16.0, 14.0),
        ]
    );
    assert!(parse("M1,2 X3").is_none());
    assert!(parse("M1").is_none());
}
