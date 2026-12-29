//! Tracés SVG convertis en coordonnées absolues (24 × 24), couleurs séparées.
//! https://github.com/simple-icons/simple-icons/tree/14.15.0/icons
//! twitch.svg, youtube.svg, spotify.svg (Simple Icons, CC0). Marques de leurs propriétaires.
use crate::{
    glass::{rgba, solid},
    icons::geometry,
    spotify::with_transform,
    Gpu,
};
use windows::core::Result;
use windows_numerics::Matrix3x2;

type Layer = (&'static str, [u8; 3]);
const PURPLE: [u8; 3] = [145, 70, 255];
const WHITE: [u8; 3] = [255; 3];
const TWITCH: &[Layer] = &[
    ("M6 0 L1.714 4.286 L1.714 19.714 L6.857 19.714 L6.857 24 L11.143 19.714 L14.571 19.714 L22.286 12 L22.286 0 Z", PURPLE),
    ("M20.571 11.143 L17.143 14.571 L13.714 14.571 L10.714 17.571 L10.714 14.571 L6.857 14.571 L6.857 1.714 L20.571 1.714 Z", WHITE),
    ("M11.571 4.714 L13.286 4.714 L13.286 9.857 L11.57 9.857 Z M16.286 4.714 L18 4.714 L18 9.857 L16.286 9.857 Z", PURPLE),
];
const YOUTUBE:&[Layer]=&[
    ("M23.498 6.186 A3.016 3.016 0 0 0 21.376 4.05 C19.505 3.545 12 3.545 12 3.545 C12 3.545 4.495 3.545 2.623 4.05 A3.017 3.017 0 0 0 0.502 6.186 C0 8.07 0 12 0 12 C0 12 0 15.93 0.502 17.814 A3.016 3.016 0 0 0 2.624 19.95 C4.495 20.455 12 20.455 12 20.455 C12 20.455 19.505 20.455 21.377 19.95 A3.015 3.015 0 0 0 23.499 17.814 C24 15.93 24 12 24 12 C24 12 24 8.07 23.498 6.186 Z",[255,0,51]),
    ("M9.545 15.568 L9.545 8.432 L15.818 12 L9.545 15.568 Z",WHITE),
];
const SPOTIFY:&[Layer]=&[
    ("M12 0 C5.4 0 0 5.4 0 12 C0 18.6 5.4 24 12 24 C18.6 24 24 18.6 24 12 C24 5.4 18.66 0 12 0 Z",[30,215,96]),
    ("M17.521 17.34 C17.281 17.699 16.861 17.82 16.5 17.58 C13.68 15.84 10.14 15.479 5.939 16.439 C5.521 16.561 5.16 16.26 5.04 15.9 C4.92 15.479 5.22 15.12 5.58 15 C10.14 13.979 14.1 14.4 17.22 16.32 C17.64 16.5 17.699 16.979 17.521 17.34 Z M18.961 14.04 C18.66 14.46 18.12 14.64 17.699 14.34 C14.46 12.36 9.54 11.76 5.76 12.96 C5.281 13.08 4.74 12.84 4.62 12.36 C4.5 11.88 4.74 11.339 5.22 11.219 C9.6 9.9 15 10.561 18.72 12.84 C19.081 13.021 19.26 13.62 18.961 14.04 Z M19.081 10.68 C15.24 8.4 8.82 8.16 5.16 9.301 C4.56 9.48 3.96 9.12 3.78 8.58 C3.6 7.979 3.96 7.38 4.5 7.199 C8.76 5.939 15.78 6.179 20.221 8.82 C20.76 9.12 20.94 9.84 20.64 10.38 C20.341 10.801 19.62 10.979 19.081 10.68 Z",[0;3]),
];

fn layers(name: &str) -> Option<&'static [Layer]> {
    match name {
        "Discord" => Some(&[("M20.32 4.37 C18.77 3.64 17.12 3.12 15.4 2.82 L14.8 4.06 C12.94 3.78 11.08 3.78 9.25 4.06 L8.6 2.82 C6.86 3.12 5.2 3.65 3.66 4.38 C0.54 9.06 -0.3 13.62 0.12 18.11 C2.19 19.65 4.2 20.58 6.18 21.18 L7.45 19.11 C6.75 18.84 6.09 18.52 5.46 18.14 L5.95 17.76 C9.8 19.56 14.19 19.56 18.04 17.76 L18.54 18.14 C17.9 18.51 17.23 18.84 16.54 19.11 L17.82 21.18 C19.8 20.58 21.82 19.65 23.88 18.11 C24.4 12.91 23.02 8.4 20.32 4.37 Z M10.16 12.98 A2.16 2.45 0 1 1 5.84 12.98 A2.16 2.45 0 1 1 10.16 12.98 Z M18.16 12.98 A2.16 2.45 0 1 1 13.84 12.98 A2.16 2.45 0 1 1 18.16 12.98 Z",[88,101,242])]),
        "Twitch" => Some(TWITCH),
        "YouTube" => Some(YOUTUBE),
        "Spotify" | "Paroles (Spotify)" => Some(SPOTIFY),
        _ => None,
    }
}

/// Indique si le widget possède un logo de marque.
pub fn draw(g: &Gpu, name: &str, x: f64, y: f64, size: f64) -> Result<bool> {
    let Some(parts) = layers(name) else { return Ok(false) };
    let scale = (size / 24.) as f32;
    with_transform(g, Matrix3x2::scale(scale, scale) * Matrix3x2::translation(x as f32, y as f32), || {
        for &(path, [r, green, b]) in parts {
            let Some(shape) = geometry(g, path)? else { return Err(windows::core::Error::from(windows::Win32::Foundation::E_INVALIDARG)) };
            let brush = solid(&g.dc, rgba(255, r, green, b))?;
            // SAFETY: dessin vectoriel pendant BeginDraw du contexte appelant.
            unsafe {
                g.dc.FillGeometry(&shape, &brush, None);
            }
        }
        Ok(())
    })?;
    Ok(true)
}

pub fn widget_icon(g: &Gpu, name: &str, icon: &str, x: f64, y: f64, size: f64, color: hub_core::color::Color) -> Result<()> {
    if draw(g, name, x, y, size)? {
        return Ok(());
    }
    let side = (size * 0.82).round();
    let pad = (size - side) / 2.;
    let (x, y) = (x + pad, y + pad);
    let path = match name {
        "Lanceur (applis et sites)" | "Lanceur" => "M3 3 H10 V10 H3 Z M3 14 H10 V21 H3 Z M14 14 H21 V21 H14 Z M14 10 L21 3 M15 3 H21 V9",
        "Horloge et météo" => "M10 19 A8 8 0 1 1 18 10 M10 6 V11 L13 12 M13 21 A3 3 0 0 1 13 15 A4 4 0 0 1 21 16 A2.5 2.5 0 0 1 21 21 Z",
        "Météo" => hub_core::icons::get("cloud"),
        _ => hub_core::icons::get(icon),
    };
    crate::icons::draw_path(g, path, x, y, side, Some(color))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn brand_paths_are_valid() {
        for name in ["Discord", "Twitch", "YouTube", "Spotify", "Paroles (Spotify)"] {
            for &(path, _) in layers(name).unwrap() {
                assert!(hub_core::icons::parse(path).is_some(), "{name}");
            }
        }
        assert!(layers("Notes rapides").is_none());
    }
}
