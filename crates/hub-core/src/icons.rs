//! Icônes au trait (`Icons.cs`, 24 × 24) et lecture de leur tracé, écrit dans la syntaxe des chemins WPF
//! (`M x,y`, `L`, `H`, `V`, `A rx,ry rot grand,sens x,y`, `C`, `Q`, `Z`, coordonnées absolues).

pub const STROKE_THICKNESS: f64 = 1.6;

#[rustfmt::skip]
const PATHS: &[(&str, &str)] = &[
    ("clock", "M12,3 A9,9 0 1 1 11.99,3 Z M12,7 V12 L15,14"),
    ("music", "M9,18 V5 L20,3 V16 M9,18 A3,3 0 1 1 8.99,18 Z M20,16 A3,3 0 1 1 19.99,16 Z"),
    ("apps", "M3,3 H10 V10 H3 Z M14,3 H21 V10 H14 Z M3,14 H10 V21 H3 Z M14,14 H21 V21 H14 Z"),
    ("bell", "M6,16 V10 A6,6 0 0 1 18,10 V16 L20,18 H4 Z M10,21 H14"),
    ("pc", "M3,4 H21 V16 H3 Z M8,20 H16 M12,16 V20"),
    ("sun", "M12,8 A4,4 0 1 1 11.99,8 Z M12,2 V4 M12,20 V22 M4.9,4.9 L6.3,6.3 M17.7,17.7 L19.1,19.1 M2,12 H4 M20,12 H22 M4.9,19.1 L6.3,17.7 M17.7,6.3 L19.1,4.9"),
    ("timer", "M12,5 A8,8 0 1 1 11.99,5 Z M12,9 V13 M9,2 H15"),
    ("calendar", "M3,5 H21 V21 H3 Z M3,10 H21 M8,3 V7 M16,3 V7"),
    ("note", "M4,20 H8 L19,9 L15,5 L4,16 Z"),
    ("globe", "M12,3 A9,9 0 1 1 11.99,3 Z M3,12 H21 M12,3 C15,6 15,18 12,21 M12,3 C9,6 9,18 12,21"),
    ("video", "M3,6 H21 V18 H3 Z M10,9 L15,12 L10,15 Z"),
    ("live", "M4,4 H20 V16 H13 L9,20 V16 H4 Z M10,8 V12 M14,8 V12"),
    ("volume", "M4,9 H8 L13,5 V19 L8,15 H4 Z M16,9 A4,4 0 0 1 16,15 M18.5,6.5 A8,8 0 0 1 18.5,17.5"),
    ("mute", "M4,9 H8 L13,5 V19 L8,15 H4 Z M16,9 L22,15 M22,9 L16,15"),
    ("lock", "M6,11 H18 V21 H6 Z M8,11 V7 A4,4 0 0 1 16,7 V11"),
    ("moon", "M20,14 A8,8 0 1 1 10,4 A6,6 0 0 0 20,14 Z"),
    ("camera", "M3,8 H7 L9,5 H15 L17,8 H21 V19 H3 Z M12,10 A3.5,3.5 0 1 1 11.99,10 Z"),
    ("layout", "M3,4 H21 V20 H3 Z M9,4 V20 M9,11 H21"),
    ("move", "M12,3 V21 M3,12 H21 M12,3 L9.5,5.5 M12,3 L14.5,5.5 M12,21 L9.5,18.5 M12,21 L14.5,18.5 M3,12 L5.5,9.5 M3,12 L5.5,14.5 M21,12 L18.5,9.5 M21,12 L18.5,14.5"),
    ("search", "M10.5,4 A6.5,6.5 0 1 1 10.49,4 Z M15.3,15.3 L20,20"),
    ("plus", "M12,5 V19 M5,12 H19"),
    ("gear", "M4,6 H20 M4,12 H20 M4,18 H20 M9,3.5 V8.5 M15,9.5 V14.5 M7,15.5 V20.5"), // curseurs de réglage
    ("close", "M6,6 L18,18 M18,6 L6,18"),
    ("prev", "M18,6 L10,12 L18,18 Z M6,6 V18"),
    ("next", "M6,6 L14,12 L6,18 Z M18,6 V18"),
    ("play", "M7,5 L19,12 L7,19 Z"),
    ("pause", "M8,5 V19 M16,5 V19"),
    ("reset", "M4,12 A8,8 0 1 0 6.3,6.3 M4,4 V9 H9"),
    ("chevronLeft", "M15,6 L9,12 L15,18"),
    ("chevronRight", "M9,6 L15,12 L9,18"),
    ("cloud", "M7,18 H17 A4,4 0 0 0 17,10 A5.5,5.5 0 0 0 6.6,11.5 A3.3,3.3 0 0 0 7,18 Z"),
];

/// Lecture / pause des boutons de lecture (`GlassMotion.PlaybackIcon`), remplis et non étirés.
pub const PLAYING: &str =
    "M6,5 Q6,4 7,4 H9 Q10,4 10,5 V19 Q10,20 9,20 H7 Q6,20 6,19 Z M14,5 Q14,4 15,4 H17 Q18,4 18,5 V19 Q18,20 17,20 H15 Q14,20 14,19 Z";
pub const PAUSED: &str = "M8,4 Q7,3.5 7,5 V19 Q7,20.5 8,20 L20,13 Q21.5,12 20,11 Z";

/// Tracé d'une icône ; nom inconnu -> tracé vide.
pub fn get(name: &str) -> &'static str {
    PATHS.iter().find(|(n, _)| *n == name).map_or("M0,0", |(_, p)| p)
}

pub fn names() -> impl Iterator<Item = &'static str> {
    PATHS.iter().map(|(n, _)| *n)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Move(f64, f64),
    Line(f64, f64),
    Arc { rx: f64, ry: f64, rotation: f64, large: bool, clockwise: bool, x: f64, y: f64 },
    Cubic(f64, f64, f64, f64, f64, f64),
    Quad(f64, f64, f64, f64),
    Close,
}

/// Lit un tracé ; `None` s'il est mal formé.
// shortcut: seulement les commandes absolues (majuscules) utilisées par le hub ; ajouter les relatives si un tracé en a besoin.
pub fn parse(path: &str) -> Option<Vec<Segment>> {
    let mut out = Vec::new();
    // la lettre de commande est collée au nombre (« M12,3 ») : on l'en sépare
    let spaced: String = path.chars().flat_map(|c| if "MLHVACQZ".contains(c) { vec![' ', c, ' '] } else { vec![c] }).collect();
    let tokens: Vec<&str> = spaced.split(|c: char| c == ',' || c.is_whitespace()).filter(|t| !t.is_empty()).collect();
    let mut i = 0;
    let mut cur = (0.0, 0.0);
    let mut cmd = ' ';
    let num = |i: &mut usize| -> Option<f64> {
        let v = tokens.get(*i)?.parse().ok()?;
        *i += 1;
        Some(v)
    };
    while i < tokens.len() {
        let t = tokens[i];
        let first = t.chars().next()?;
        if first.is_ascii_alphabetic() {
            if t.len() > 1 {
                return None; // lettre inconnue
            }
            cmd = first;
            i += 1;
            if cmd == 'Z' {
                out.push(Segment::Close);
                continue;
            }
        }
        match cmd {
            'M' => {
                cur = (num(&mut i)?, num(&mut i)?);
                out.push(Segment::Move(cur.0, cur.1));
                cmd = 'L'; // coordonnées suivantes : des lignes, comme en WPF
            }
            'L' => {
                cur = (num(&mut i)?, num(&mut i)?);
                out.push(Segment::Line(cur.0, cur.1));
            }
            'H' => {
                cur.0 = num(&mut i)?;
                out.push(Segment::Line(cur.0, cur.1));
            }
            'V' => {
                cur.1 = num(&mut i)?;
                out.push(Segment::Line(cur.0, cur.1));
            }
            'A' => {
                let (rx, ry, rotation) = (num(&mut i)?, num(&mut i)?, num(&mut i)?);
                let (large, clockwise) = (num(&mut i)? != 0.0, num(&mut i)? != 0.0);
                cur = (num(&mut i)?, num(&mut i)?);
                out.push(Segment::Arc { rx, ry, rotation, large, clockwise, x: cur.0, y: cur.1 });
            }
            'C' => {
                let (a, b, c, d) = (num(&mut i)?, num(&mut i)?, num(&mut i)?, num(&mut i)?);
                cur = (num(&mut i)?, num(&mut i)?);
                out.push(Segment::Cubic(a, b, c, d, cur.0, cur.1));
            }
            'Q' => {
                let (a, b) = (num(&mut i)?, num(&mut i)?);
                cur = (num(&mut i)?, num(&mut i)?);
                out.push(Segment::Quad(a, b, cur.0, cur.1));
            }
            _ => return None,
        }
    }
    Some(out)
}
