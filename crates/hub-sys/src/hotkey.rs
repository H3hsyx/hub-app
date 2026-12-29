//! Raccourci global d'ouverture (`TaskbarButton.ParseHotkey`) : « Win+Alt+H » -> modificateurs + touche virtuelle.
//! Les noms de touches sont ceux de l'énumération `Key` de WPF (c'est ce qu'enregistrent les réglages).

pub const MOD_ALT: u32 = 0x1;
pub const MOD_CONTROL: u32 = 0x2;
pub const MOD_SHIFT: u32 = 0x4;
pub const MOD_WIN: u32 = 0x8;
pub const MOD_NOREPEAT: u32 = 0x4000;

/// `None` si illisible, sans modificateur, sans touche ou avec deux touches.
pub fn parse(text: &str) -> Option<(u32, u32)> {
    let mut mods = 0;
    let mut key = None;
    for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "win" => mods |= MOD_WIN,
            "alt" => mods |= MOD_ALT,
            "ctrl" => mods |= MOD_CONTROL,
            "shift" | "maj" => mods |= MOD_SHIFT,
            name => {
                if key.is_some() {
                    return None;
                }
                key = Some(virtual_key(name)?);
            }
        }
    }
    (mods != 0).then_some(())?;
    key.map(|k| (mods, k))
}

/// Nom de touche WPF (sans casse) -> code de touche virtuelle Windows. « 1 » vise la touche 1 (D1).
pub fn virtual_key(name: &str) -> Option<u32> {
    let n = name.to_ascii_lowercase();
    let b = n.as_bytes();
    if b.len() == 1 && b[0].is_ascii_lowercase() {
        return Some(b[0].to_ascii_uppercase() as u32); // A-Z
    }
    if b.len() == 1 && b[0].is_ascii_digit() {
        return Some(b[0] as u32); // 0-9 = D0-D9
    }
    if b.len() == 2 && b[0] == b'd' && b[1].is_ascii_digit() {
        return Some(b[1] as u32);
    }
    if let Some(num) = n.strip_prefix("numpad").and_then(|d| d.parse::<u32>().ok()).filter(|d| *d <= 9) {
        return Some(0x60 + num);
    }
    if let Some(f) = n.strip_prefix('f').and_then(|d| d.parse::<u32>().ok()).filter(|f| (1..=24).contains(f)) {
        return Some(0x6F + f);
    }
    NAMED.iter().find(|(k, _)| *k == n).map(|&(_, v)| v)
}

#[rustfmt::skip]
const NAMED: &[(&str, u32)] = &[
    ("back", 0x08), ("tab", 0x09), ("clear", 0x0C), ("return", 0x0D), ("enter", 0x0D), ("pause", 0x13),
    ("capital", 0x14), ("capslock", 0x14), ("escape", 0x1B), ("space", 0x20), ("pageup", 0x21), ("prior", 0x21),
    ("pagedown", 0x22), ("next", 0x22), ("end", 0x23), ("home", 0x24), ("left", 0x25), ("up", 0x26),
    ("right", 0x27), ("down", 0x28), ("select", 0x29), ("print", 0x2A), ("execute", 0x2B), ("snapshot", 0x2C),
    ("printscreen", 0x2C), ("insert", 0x2D), ("delete", 0x2E), ("help", 0x2F), ("lwin", 0x5B), ("rwin", 0x5C),
    ("apps", 0x5D), ("sleep", 0x5F), ("multiply", 0x6A), ("add", 0x6B), ("separator", 0x6C), ("subtract", 0x6D),
    ("decimal", 0x6E), ("divide", 0x6F), ("numlock", 0x90), ("scroll", 0x91), ("browserback", 0xA6),
    ("browserforward", 0xA7), ("browserrefresh", 0xA8), ("browserstop", 0xA9), ("browsersearch", 0xAA),
    ("browserfavorites", 0xAB), ("browserhome", 0xAC), ("volumemute", 0xAD), ("volumedown", 0xAE),
    ("volumeup", 0xAF), ("medianexttrack", 0xB0), ("mediaprevioustrack", 0xB1), ("mediastop", 0xB2),
    ("mediaplaypause", 0xB3), ("launchmail", 0xB4), ("selectmedia", 0xB5), ("launchapplication1", 0xB6),
    ("launchapplication2", 0xB7), ("oem1", 0xBA), ("oemsemicolon", 0xBA), ("oemplus", 0xBB), ("oemcomma", 0xBC),
    ("oemminus", 0xBD), ("oemperiod", 0xBE), ("oem2", 0xBF), ("oemquestion", 0xBF), ("oem3", 0xC0),
    ("oemtilde", 0xC0), ("oem4", 0xDB), ("oemopenbrackets", 0xDB), ("oem5", 0xDC), ("oempipe", 0xDC),
    ("oem6", 0xDD), ("oemclosebrackets", 0xDD), ("oem7", 0xDE), ("oemquotes", 0xDE), ("oem8", 0xDF),
    ("oem102", 0xE2), ("oembackslash", 0xE2),
];
