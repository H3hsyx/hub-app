//! Lecture d'une couleur comme le `ColorConverter` de WPF : `#RGB`, `#ARGB`, `#RRGGBB`, `#AARRGGBB`,
//! `sc#a,r,g,b` / `sc#r,g,b` (scRGB linéaire) et les 141 noms de couleurs WPF (sans casse).
//! Une couleur illisible donne `None`, jamais d'erreur.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub a: u8,
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const WHITE: Color = Color::argb(0xFF, 0xFF, 0xFF, 0xFF);
    pub const fn argb(a: u8, r: u8, g: u8, b: u8) -> Self {
        Color { a, r, g, b }
    }
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Color::argb(0xFF, r, g, b)
    }
    const fn from_u32(v: u32) -> Self {
        Color::argb((v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8, v as u8)
    }
}

pub fn parse_color(s: &str) -> Option<Color> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(hex) = s.strip_prefix('#') {
        return parse_hex(hex);
    }
    if let Some(body) = s.get(..3).filter(|p| p.eq_ignore_ascii_case("sc#")).and(s.get(3..)) {
        return parse_sc(body);
    }
    NAMED.iter().find(|(n, _)| n.eq_ignore_ascii_case(s)).map(|&(_, v)| Color::from_u32(v))
}

fn parse_hex(hex: &str) -> Option<Color> {
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let d = |i: usize| u8::from_str_radix(&hex[i..i + 1], 16).ok().map(|v| v * 17);
    let p = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some(match hex.len() {
        3 => Color::rgb(d(0)?, d(1)?, d(2)?),
        4 => Color::argb(d(0)?, d(1)?, d(2)?, d(3)?),
        6 => Color::rgb(p(0)?, p(2)?, p(4)?),
        8 => Color::argb(p(0)?, p(2)?, p(4)?, p(6)?),
        _ => return None,
    })
}

fn parse_sc(body: &str) -> Option<Color> {
    let v: Vec<f32> =
        body.split(|c: char| c == ',' || c.is_whitespace()).filter(|t| !t.is_empty()).map(|t| t.parse().ok()).collect::<Option<_>>()?;
    let (a, r, g, b) = match v[..] {
        [a, r, g, b] => (a, r, g, b),
        [r, g, b] => (1.0, r, g, b),
        _ => return None,
    };
    let alpha = (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    Some(Color::argb(alpha, sc_to_srgb(r), sc_to_srgb(g), sc_to_srgb(b)))
}

/// Même conversion que `Color.FromScRgb` de WPF.
fn sc_to_srgb(v: f32) -> u8 {
    if v <= 0.0 {
        0
    } else if v <= 0.003_130_8 {
        (v * 12.92 * 255.0 + 0.5) as u8
    } else if v < 1.0 {
        ((1.055 * v.powf(1.0 / 2.4) - 0.055) * 255.0 + 0.5) as u8
    } else {
        255
    }
}

#[rustfmt::skip]
const NAMED: [(&str, u32); 141] = [
    ("AliceBlue", 0xFFF0F8FF), ("AntiqueWhite", 0xFFFAEBD7), ("Aqua", 0xFF00FFFF), ("Aquamarine", 0xFF7FFFD4),
    ("Azure", 0xFFF0FFFF), ("Beige", 0xFFF5F5DC), ("Bisque", 0xFFFFE4C4), ("Black", 0xFF000000),
    ("BlanchedAlmond", 0xFFFFEBCD), ("Blue", 0xFF0000FF), ("BlueViolet", 0xFF8A2BE2), ("Brown", 0xFFA52A2A),
    ("BurlyWood", 0xFFDEB887), ("CadetBlue", 0xFF5F9EA0), ("Chartreuse", 0xFF7FFF00), ("Chocolate", 0xFFD2691E),
    ("Coral", 0xFFFF7F50), ("CornflowerBlue", 0xFF6495ED), ("Cornsilk", 0xFFFFF8DC), ("Crimson", 0xFFDC143C),
    ("Cyan", 0xFF00FFFF), ("DarkBlue", 0xFF00008B), ("DarkCyan", 0xFF008B8B), ("DarkGoldenrod", 0xFFB8860B),
    ("DarkGray", 0xFFA9A9A9), ("DarkGreen", 0xFF006400), ("DarkKhaki", 0xFFBDB76B), ("DarkMagenta", 0xFF8B008B),
    ("DarkOliveGreen", 0xFF556B2F), ("DarkOrange", 0xFFFF8C00), ("DarkOrchid", 0xFF9932CC), ("DarkRed", 0xFF8B0000),
    ("DarkSalmon", 0xFFE9967A), ("DarkSeaGreen", 0xFF8FBC8F), ("DarkSlateBlue", 0xFF483D8B), ("DarkSlateGray", 0xFF2F4F4F),
    ("DarkTurquoise", 0xFF00CED1), ("DarkViolet", 0xFF9400D3), ("DeepPink", 0xFFFF1493), ("DeepSkyBlue", 0xFF00BFFF),
    ("DimGray", 0xFF696969), ("DodgerBlue", 0xFF1E90FF), ("Firebrick", 0xFFB22222), ("FloralWhite", 0xFFFFFAF0),
    ("ForestGreen", 0xFF228B22), ("Fuchsia", 0xFFFF00FF), ("Gainsboro", 0xFFDCDCDC), ("GhostWhite", 0xFFF8F8FF),
    ("Gold", 0xFFFFD700), ("Goldenrod", 0xFFDAA520), ("Gray", 0xFF808080), ("Green", 0xFF008000),
    ("GreenYellow", 0xFFADFF2F), ("Honeydew", 0xFFF0FFF0), ("HotPink", 0xFFFF69B4), ("IndianRed", 0xFFCD5C5C),
    ("Indigo", 0xFF4B0082), ("Ivory", 0xFFFFFFF0), ("Khaki", 0xFFF0E68C), ("Lavender", 0xFFE6E6FA),
    ("LavenderBlush", 0xFFFFF0F5), ("LawnGreen", 0xFF7CFC00), ("LemonChiffon", 0xFFFFFACD), ("LightBlue", 0xFFADD8E6),
    ("LightCoral", 0xFFF08080), ("LightCyan", 0xFFE0FFFF), ("LightGoldenrodYellow", 0xFFFAFAD2), ("LightGray", 0xFFD3D3D3),
    ("LightGreen", 0xFF90EE90), ("LightPink", 0xFFFFB6C1), ("LightSalmon", 0xFFFFA07A), ("LightSeaGreen", 0xFF20B2AA),
    ("LightSkyBlue", 0xFF87CEFA), ("LightSlateGray", 0xFF778899), ("LightSteelBlue", 0xFFB0C4DE), ("LightYellow", 0xFFFFFFE0),
    ("Lime", 0xFF00FF00), ("LimeGreen", 0xFF32CD32), ("Linen", 0xFFFAF0E6), ("Magenta", 0xFFFF00FF),
    ("Maroon", 0xFF800000), ("MediumAquamarine", 0xFF66CDAA), ("MediumBlue", 0xFF0000CD), ("MediumOrchid", 0xFFBA55D3),
    ("MediumPurple", 0xFF9370DB), ("MediumSeaGreen", 0xFF3CB371), ("MediumSlateBlue", 0xFF7B68EE), ("MediumSpringGreen", 0xFF00FA9A),
    ("MediumTurquoise", 0xFF48D1CC), ("MediumVioletRed", 0xFFC71585), ("MidnightBlue", 0xFF191970), ("MintCream", 0xFFF5FFFA),
    ("MistyRose", 0xFFFFE4E1), ("Moccasin", 0xFFFFE4B5), ("NavajoWhite", 0xFFFFDEAD), ("Navy", 0xFF000080),
    ("OldLace", 0xFFFDF5E6), ("Olive", 0xFF808000), ("OliveDrab", 0xFF6B8E23), ("Orange", 0xFFFFA500),
    ("OrangeRed", 0xFFFF4500), ("Orchid", 0xFFDA70D6), ("PaleGoldenrod", 0xFFEEE8AA), ("PaleGreen", 0xFF98FB98),
    ("PaleTurquoise", 0xFFAFEEEE), ("PaleVioletRed", 0xFFDB7093), ("PapayaWhip", 0xFFFFEFD5), ("PeachPuff", 0xFFFFDAB9),
    ("Peru", 0xFFCD853F), ("Pink", 0xFFFFC0CB), ("Plum", 0xFFDDA0DD), ("PowderBlue", 0xFFB0E0E6),
    ("Purple", 0xFF800080), ("Red", 0xFFFF0000), ("RosyBrown", 0xFFBC8F8F), ("RoyalBlue", 0xFF4169E1),
    ("SaddleBrown", 0xFF8B4513), ("Salmon", 0xFFFA8072), ("SandyBrown", 0xFFF4A460), ("SeaGreen", 0xFF2E8B57),
    ("SeaShell", 0xFFFFF5EE), ("Sienna", 0xFFA0522D), ("Silver", 0xFFC0C0C0), ("SkyBlue", 0xFF87CEEB),
    ("SlateBlue", 0xFF6A5ACD), ("SlateGray", 0xFF708090), ("Snow", 0xFFFFFAFA), ("SpringGreen", 0xFF00FF7F),
    ("SteelBlue", 0xFF4682B4), ("Tan", 0xFFD2B48C), ("Teal", 0xFF008080), ("Thistle", 0xFFD8BFD8),
    ("Tomato", 0xFFFF6347), ("Transparent", 0x00FFFFFF), ("Turquoise", 0xFF40E0D0), ("Violet", 0xFFEE82EE),
    ("Wheat", 0xFFF5DEB3), ("White", 0xFFFFFFFF), ("WhiteSmoke", 0xFFF5F5F5), ("Yellow", 0xFFFFFF00),
    ("YellowGreen", 0xFF9ACD32),
];
