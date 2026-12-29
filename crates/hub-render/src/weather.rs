//! Widgets Météo (`WeatherWidget.cs`) et Horloge et météo (`ClockWeatherWidget.cs`, avec `WeatherAmbience`).

use crate::glass::{rf, rgba, solid, stops, v2};
use crate::gpu::Gpu;
use crate::spotify::{ui, with_opacity, with_transform};
use crate::text::{draw_text, measure};
use crate::widgets::{draw_header, header_height, Part, Run, HEADER_PART};
use hub_core::color::Color;
use hub_core::layout::TextStyle as UserStyle;
use hub_core::primitives::{rect, Rect};
use hub_core::shape::{WidgetShape, WidgetSizeClass};
use hub_core::text_style::{weight, TextDefaults};
use hub_core::theme::{META_SIZE, SECONDARY_SIZE};
use std::collections::BTreeMap;
use windows::core::{Interface, Result};
use windows::Win32::Graphics::Direct2D::*;
use windows_numerics::Matrix3x2;

const fn part(id: &'static str, label: &'static str, size: f64, w: u16, opacity: f64) -> Part {
    Part { id, label, defaults: TextDefaults { size, weight: w, opacity, upper: false } }
}

pub const WEATHER_PARTS: [Part; 5] = [
    HEADER_PART,
    part("glyph", "Symbole", 50.0, weight::NORMAL, 1.0),
    part("temp", "Température", 52.0, weight::LIGHT, 1.0),
    part("desc", "Description", 14.0, weight::SEMI_BOLD, 0.9),
    part("city", "Ville", 12.0, weight::NORMAL, 0.65),
];

pub const CLOCK_WEATHER_PARTS: [Part; 5] = [
    part("time", "Heure", 56.0, weight::LIGHT, 1.0),
    part("date", "Date", 14.0, weight::NORMAL, 0.75),
    part("temp", "Température", 44.0, weight::LIGHT, 1.0),
    part("desc", "Temps et lieu", SECONDARY_SIZE, weight::NORMAL, 0.75),
    part("hours", "Prochaines heures", SECONDARY_SIZE, weight::SEMI_BOLD, 1.0),
];

// ---------------------------------------------------------------------------------------------
// Météo
// ---------------------------------------------------------------------------------------------

pub struct WeatherView<'a> {
    pub styles: &'a BTreeMap<String, UserStyle>,
    pub shape: WidgetShape,
    pub glyph: &'a str,
    pub temp: &'a str,
    pub label: &'a str,
    pub place: &'a str,
}

/// Grande température à gauche, symbole à droite (au-dessus sur une carte en hauteur), centrés dans la carte.
pub fn draw_weather(gpu: &Gpu, content: Rect, v: &WeatherView) -> Result<()> {
    let s = v.shape;
    let compact = s.size == WidgetSizeClass::Compact;
    let mut top = content.y;
    if !(compact && !s.horizontal) {
        let icon = if crate::smoked::active() { "cloud" } else { "sun" };
        draw_header(gpu, content.x, content.y, v.styles, "Météo", icon, Color::rgb(0x2F, 0x8F, 0xE8), None)?;
        top += header_height(v.styles);
    }
    let area = rect(content.x, top, content.width, (content.height - (top - content.y)).max(0.0));
    if crate::smoked::active() && !compact && !s.vertical && v.place.trim().len() > 1 {
        return smoked_weather(gpu, area, v);
    }
    let glyph = Run::new(&WEATHER_PARTS[1], v.styles, v.glyph);
    let temp = Run::new(&WEATHER_PARTS[2], v.styles, v.temp);
    let label = Run::new(&WEATHER_PARTS[3], v.styles, v.label);
    let place = Run::new(&WEATHER_PARTS[4], v.styles, v.place);
    let (gw, gh) = glyph.size()?;
    let (show_label, show_place) = (!(compact && !s.horizontal), !compact);
    let left_w = if s.vertical { area.width } else { (area.width - gw - 16.0).max(0.0) };
    let tl = if show_label { label.clamped(left_w.max(1.0), f64::MAX)? } else { None };
    let lh = Run::clamped_size(tl.as_ref())?.1;
    let (_, th) = temp.size()?;
    let ph = if show_place { place.size()?.1 } else { 0.0 };
    let left_h = (th - 8.0).max(0.0) + lh + ph;
    let body_h = if s.vertical { gh + 6.0 + left_h } else { gh.max(left_h) };
    let y = area.y + (area.height - body_h) / 2.0;
    let left_y = if s.vertical {
        glyph.draw(gpu, area.x, y)?;
        y + gh + 6.0
    } else {
        glyph.draw(gpu, area.right() - 4.0 - gw, y + (body_h - gh) / 2.0)?;
        y + (body_h - left_h) / 2.0
    };
    // la police fine a beaucoup d'espace au-dessus des chiffres (marge -2, -8)
    // TextTrimming des parties : coupé par « … » quand le symbole ne laisse pas la place
    temp.draw_in(gpu, area.x - 2.0, left_y - 8.0, Some(left_w + 2.0))?;
    let mut ly = left_y - 8.0 + th;
    label.draw_layout(gpu, tl.as_ref(), area.x, ly)?;
    ly += lh;
    if show_place {
        place.draw_in(gpu, area.x, ly, Some(left_w))?;
    }
    Ok(())
}

/// Verre fumé (planche 08) : la ville en grand à gauche, symbole et température en haut à droite, le temps dessous.
/// Valeurs d'origine plus grandes pour la ville et plus petites pour le symbole ; les réglages de l'utilisateur gagnent.
fn smoked_weather(gpu: &Gpu, area: Rect, v: &WeatherView) -> Result<()> {
    const CITY: Part = part("city", "Ville", 26.0, weight::SEMI_BOLD, 1.0);
    const GLYPH: Part = part("glyph", "Symbole", 32.0, weight::NORMAL, 1.0);
    const TEMP: Part = part("temp", "Température", 40.0, weight::LIGHT, 1.0);
    let glyph = Run::new(&GLYPH, v.styles, v.glyph);
    let temp = Run::new(&TEMP, v.styles, v.temp);
    let label = Run::new(&WEATHER_PARTS[3], v.styles, v.label);
    let city = Run::new(&CITY, v.styles, v.place);
    let ((gw, gh), (tw, th), (lw, lh), (_, ch)) = (glyph.size()?, temp.size()?, label.size()?, city.size()?);
    let right_w = (gw + 8.0 + tw).max(lw);
    let y = area.y + ((area.height - (th + lh)) / 2.0).max(0.0);
    let x = area.right() - gw - 8.0 - tw;
    glyph.draw(gpu, x, y + (th - gh) / 2.0)?;
    temp.draw(gpu, x + gw + 8.0, y)?;
    label.draw_in(gpu, area.right() - lw.min(right_w), y + th, Some(right_w))?;
    city.draw_in(gpu, area.x, y + (th + lh - ch) / 2.0, Some((area.width - right_w - 16.0).max(0.0)))
}

// ---------------------------------------------------------------------------------------------
// Fond météo (WeatherAmbience)
// ---------------------------------------------------------------------------------------------

/// Une particule : place horizontale, durée de la chute (s), départ décalé (s), taille.
#[derive(Clone, Copy, Debug)]
pub struct Particle {
    pub x: f64,
    pub seconds: f64,
    pub phase: f64,
    pub size: f64,
}

/// Particules tirées une fois (graine 7, comme le C#) pour une famille et une taille.
pub fn particles(kind: &str, w: f64) -> Vec<Particle> {
    let mut seed: u64 = 7;
    let mut next = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    match kind {
        "rain" => (0..16)
            .map(|_| {
                let x = next() * w;
                let s = 1.1 + next() * 0.8;
                Particle { x, seconds: s, phase: next() * s, size: 0.0 }
            })
            .collect(),
        "snow" => (0..18)
            .map(|_| {
                let size = 2.0 + next() * 2.5;
                let x = next() * w;
                let s = 6.0 + next() * 4.0;
                Particle { x, seconds: s, phase: next() * s, size }
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn radial(gpu: &Gpu, r: Rect, c: [u8; 3], alpha: u8) -> Result<ID2D1Brush> {
    let s = stops(&gpu.dc, &[(0.0, [alpha, c[0], c[1], c[2]]), (1.0, [0, c[0], c[1], c[2]])])?;
    // SAFETY: pinceau créé pendant BeginDraw de l'appelant.
    unsafe {
        gpu.dc
            .CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: v2(r.x + r.width / 2.0, r.y + r.height / 2.0),
                    gradientOriginOffset: v2(0.0, 0.0),
                    radiusX: (r.width / 2.0) as f32,
                    radiusY: (r.height / 2.0) as f32,
                },
                None,
                &s,
            )?
            .cast()
    }
}

fn ellipse(r: Rect) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE { point: v2(r.x + r.width / 2.0, r.y + r.height / 2.0), radiusX: (r.width / 2.0) as f32, radiusY: (r.height / 2.0) as f32 }
}

fn sine(t: f64) -> f64 {
    // SineEase (EaseOut par défaut) d'un aller, `t` entre 0 et 1
    (t * std::f64::consts::FRAC_PI_2).sin()
}

/// Fond très discret : gouttes, flocons, halo de soleil ou nuages lents ; `t` : secondes depuis le départ.
pub fn draw_ambience(gpu: &Gpu, area: Rect, kind: &str, parts: &[Particle], t: f64) -> Result<()> {
    let (w, h) = (area.width, area.height);
    if kind.is_empty() || w < 20.0 || h < 20.0 {
        return Ok(());
    }
    let dc = &gpu.dc;
    // SAFETY: découpe (ClipToBounds) retirée à la fin.
    unsafe { dc.PushAxisAlignedClip(&rf(area), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
    let drawn = (|| -> Result<()> {
        match kind {
            "rain" => {
                let b = solid(dc, rgba(0x40, 0xBF, 0xD8, 0xFF))?;
                for p in parts {
                    let k = ((t + p.phase) / p.seconds).fract();
                    let y = -14.0 + k * (h + 18.0);
                    // SAFETY: dessin pendant BeginDraw de l'appelant.
                    unsafe { dc.FillRectangle(&rf(rect(area.x + p.x, area.y + y, 1.2, 12.0)), &b) };
                }
            }
            "snow" => {
                let b = solid(dc, rgba(0x55, 255, 255, 255))?;
                for p in parts {
                    let k = ((t + p.phase) / p.seconds).fract();
                    let y = -14.0 + k * (h + 18.0);
                    // va-et-vient de ±14 en une demi-chute, adouci
                    let half = p.seconds / 2.0;
                    let q = ((t + p.phase) / half).rem_euclid(2.0);
                    let s = if q < 1.0 { sine(q) } else { 1.0 - sine(q - 1.0) };
                    let x = p.x - 14.0 + 28.0 * s;
                    // SAFETY: dessin pendant BeginDraw de l'appelant.
                    unsafe { dc.FillEllipse(&ellipse(rect(area.x + x, area.y + y, p.size, p.size)), &b) };
                }
            }
            "sun" => {
                let g = rect(area.x + w - h * 0.9, area.y - h * 0.6, h * 1.4, h * 1.4);
                let q = (t / 6.0).rem_euclid(2.0);
                let o = 0.55 + 0.45 * if q < 1.0 { sine(q) } else { 1.0 - sine(q - 1.0) };
                with_opacity(gpu, o, || {
                    // SAFETY: dessin pendant BeginDraw de l'appelant.
                    unsafe { dc.FillEllipse(&ellipse(g), &radial(gpu, g, [0xFF, 0xD2, 0x7A], 0x40)?) };
                    Ok(())
                })?;
            }
            "clouds" | "fog" => {
                let fog = kind == "fog";
                for i in 0..(if fog { 3 } else { 2 }) {
                    let (cw, ch) = (w * 0.7, if fog { h * 0.35 } else { h * 0.55 });
                    let top = if fog { h * (0.25 + 0.25 * i as f64) } else { h * (0.05 + 0.3 * i as f64) };
                    let dur = 38.0 + 14.0 * i as f64;
                    let k = ((t + 12.0 * i as f64 + 5.0) / dur).rem_euclid(1.0);
                    let x = -w * 0.7 + k * (w + w * 0.7);
                    let r = rect(area.x + x, area.y + top, cw, ch);
                    // SAFETY: dessin pendant BeginDraw de l'appelant.
                    unsafe { dc.FillEllipse(&ellipse(r), &radial(gpu, r, [255, 255, 255], 0x24)?) };
                }
            }
            _ => {}
        }
        Ok(())
    })();
    // SAFETY: découpe posée ci-dessus.
    unsafe { dc.PopAxisAlignedClip() };
    drawn
}

// ---------------------------------------------------------------------------------------------
// Horloge et météo
// ---------------------------------------------------------------------------------------------

pub struct HourCell<'a> {
    pub label: &'a str,
    pub glyph: &'a str,
    pub temp: &'a str,
    pub rain: Option<&'a str>,
}

pub struct ClockWeatherView<'a> {
    pub styles: &'a BTreeMap<String, UserStyle>,
    pub compact: bool,
    pub time: &'a str,
    pub date: &'a str,
    pub glyph: &'a str,
    pub temp: &'a str,
    pub desc: &'a str,
    pub place: &'a str,
    /// pas encore de prévisions : la description reste affichée même sur une petite carte
    pub loaded: bool,
    pub hours: &'a [HourCell<'a>],
}

/// Heure et date à gauche, symbole + température, temps et lieu à droite ; prochaines heures dessous (centrées
/// dans la place qui reste). Petite carte : le haut à 68 %, sans date ni détails ni heures.
pub fn draw_clock_weather(gpu: &Gpu, content: Rect, v: &ClockWeatherView) -> Result<()> {
    let mut p = CLOCK_WEATHER_PARTS;
    if content.width >= 520. && content.height >= 240. {
        p[0].defaults.size = 86.;
        p[1].defaults.size = 19.;
        p[2].defaults.size = 58.;
        p[3].defaults.size = 17.;
    } else if crate::smoked::active() && !v.compact && content.width >= 350. {
        p[0].defaults.weight = crate::widgets::SMOKED_CLOCK_TIME.defaults.weight;
        p[3].defaults.size = 13.;
    }
    if content.width < 250. && content.height >= 108. {
        let cx = content.x + content.width / 2.;
        let row = |i: usize, s: &str, y: f64, pt: f64| -> Result<()> {
            let mut item = Run::new(&p[i], v.styles, s);
            if !v.styles.contains_key(p[i].id) {
                item.r.size = pt;
            }
            let (w, h) = item.size()?;
            let scale = (content.width / w.max(1.)).min(1.);
            crate::widgets::viewbox(
                gpu,
                rect(cx - w * scale / 2., content.y + y * content.height - h * scale / 2., w * scale, h * scale),
                (w, h),
                || item.draw(gpu, 0., 0.),
            )
        };
        row(0, v.time, 0.19, 42.)?;
        row(1, v.date, 0.43, 12.)?;
        row(2, &format!("{}  {}", v.glyph, v.temp), 0.69, 26.)?;
        return row(3, if v.loaded { v.place } else { v.desc }, 0.91, 12.);
    }
    let k = if v.compact {
        0.68
    } else if content.height < 168. {
        0.78
    } else {
        1.0
    };
    let time = Run::new(&p[0], v.styles, v.time);
    let date = Run::new(&p[1], v.styles, v.date);
    let temp = Run::new(&p[2], v.styles, v.temp);
    let desc = Run::new(&p[3], v.styles, v.desc);
    let place = Run::new(&p[3], v.styles, v.place);
    let gs = ui(34.0, weight::NORMAL, 1.0);
    let (gw, gh) = measure(v.glyph, &gs)?;
    let (tw, th) = temp.size()?;
    let show_details = !v.compact;
    let show_desc = show_details || !v.loaded;
    let (dw, dh) = if show_desc { desc.size()? } else { (0.0, 0.0) };
    let (pw, ph) = if show_details { place.size()? } else { (0.0, 0.0) };
    let row_w = gw + 8.0 + tw;
    let row_h = gh.max(th - 8.0);
    // largeur logique du haut (avant le zoom de la petite carte)
    let width = content.width / k;
    let right_w = row_w.max(dw).max(pw).min((width - 12.0).max(0.0));
    let (_, time_h) = time.size()?;
    let date_h = if show_details { date.size()?.1 } else { 0.0 };
    let top_h = ((time_h - 10.0) + date_h).max(row_h + dh + ph);
    with_transform(gpu, Matrix3x2::scale(k as f32, k as f32) * Matrix3x2::translation(content.x as f32, content.y as f32), || {
        let left_w = (width - 12.0 - right_w).max(0.0);
        time.draw_in(gpu, -2.0, -10.0, Some(left_w + 2.0))?;
        if show_details {
            date.draw_in(gpu, 0.0, time_h - 10.0, Some(left_w))?;
        }
        let rx = width - right_w;
        let row_x = rx + (right_w - row_w).max(0.0);
        draw_text(gpu, v.glyph, &gs, row_x, (row_h - gh) / 2.0, None)?;
        temp.draw(gpu, row_x + gw + 8.0, (row_h - (th - 8.0)) / 2.0 - 8.0)?;
        if show_desc {
            desc.draw_in(gpu, rx + (right_w - dw).max(0.0), row_h, Some(right_w))?;
        }
        if show_details {
            place.draw_in(gpu, rx + (right_w - pw).max(0.0), row_h + dh, Some(right_w))?;
        }
        Ok(())
    })?;
    if (v.compact && content.height < 132.) || v.hours.is_empty() {
        return Ok(());
    }
    // prochaines heures : une rangée de colonnes égales, centrée dans la place restante (marge 14 au-dessus)
    let rest = rect(content.x, content.y + top_h * k + 14.0, content.width, (content.bottom() - content.y - top_h * k - 14.0).max(0.0));
    let roomy = crate::smoked::active() && rest.height >= 82. && rest.width / v.hours.len() as f64 >= 54.;
    if roomy {
        p[4].defaults.size = 13.
    }
    let ls = ui(if roomy { 12. } else { META_SIZE }, weight::NORMAL, if roomy { 0.78 } else { 0.6 });
    let rs = crate::text::TextStyle { color: Color::rgb(0x8C, 0xC4, 0xFF), ..ui(if roomy { 11. } else { 10. }, weight::NORMAL, 1.0) };
    let hs = ui(if roomy { 22. } else { 20. }, weight::NORMAL, 1.0);
    let mut cell_h: f64 = 0.0;
    for c in v.hours {
        let h = measure(c.label, &ls)?.1
            + 3.0
            + measure(c.glyph, &hs)?.1
            + 3.0
            + Run::new(&p[4], v.styles, c.temp).size()?.1
            + c.rain.map_or(Ok(0.0), |r| measure(r, &rs).map(|m| m.1))?;
        cell_h = cell_h.max(h);
    }
    let cols = if rest.height >= cell_h * 2. + 22. && rest.width < 450. { v.hours.len().div_ceil(2) } else { v.hours.len() };
    let cw = rest.width / cols as f64;
    let row_h = rest.height / v.hours.len().div_ceil(cols) as f64;
    let y0 = rest.y + (row_h - cell_h) / 2.0;
    for (i, c) in v.hours.iter().enumerate() {
        let x = rest.x + (i % cols) as f64 * cw;
        let (lw, lh) = measure(c.label, &ls)?;
        let (glw, glh) = measure(c.glyph, &hs)?;
        let t = Run::new(&p[4], v.styles, c.temp);
        let (ttw, tth) = t.size()?;
        let (rw, _) = c.rain.map_or(Ok((0.0, 0.0)), |r| measure(r, &rs))?;
        let width = lw.max(glw).max(ttw).max(rw);
        // colonnes en haut de la rangée (StackPanel d'une case de UniformGrid)
        let mut y = y0 + (i / cols) as f64 * row_h;
        let cx = x + (cw - width) / 2.0;
        draw_text(gpu, c.label, &ls, cx + (width - lw) / 2.0, y, None)?;
        y += lh + 3.0;
        draw_text(gpu, c.glyph, &hs, cx + (width - glw) / 2.0, y, None)?;
        y += glh + 3.0;
        t.draw(gpu, cx + (width - ttw) / 2.0, y)?;
        y += tth;
        if let Some(r) = c.rain {
            draw_text(gpu, r, &rs, cx + (width - rw) / 2.0, y, None)?;
        }
    }
    Ok(())
}
