//! Texte avec DirectWrite (le moteur de texte qu'utilise aussi WPF) : même police, mêmes tailles en unités
//! indépendantes du DPI, coupure par « … » comme `TextTrimming.CharacterEllipsis`.

use crate::glass::{rgba, v2};
use crate::gpu::Gpu;
use hub_core::color::Color;
use std::sync::OnceLock;
use windows::core::{Result, HSTRING};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;

#[derive(Clone, Debug)]
pub struct TextStyle<'a> {
    /// familles par ordre de préférence (« Segoe UI Variable Text, Segoe UI »)
    pub fonts: &'a [&'a str],
    pub size: f64,
    pub weight: u16,
    pub italic: bool,
    pub underline: bool,
    pub color: Color,
    pub opacity: f64,
}

struct Factory(IDWriteFactory);
// SAFETY: la fabrique DirectWrite partagée est utilisable depuis n'importe quel fil.
unsafe impl Send for Factory {}
unsafe impl Sync for Factory {}

pub fn factory() -> Result<&'static IDWriteFactory> {
    static F: OnceLock<Option<Factory>> = OnceLock::new();
    F.get_or_init(|| {
        // SAFETY: création de la fabrique partagée du processus.
        unsafe { DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED).ok().map(Factory) }
    })
    .as_ref()
    .map(|f| &f.0)
    .ok_or_else(windows::core::Error::from_win32)
}

/// Première famille installée de la liste (comme la liste de repli de WPF), sinon la dernière.
pub fn resolve_family(fonts: &[&str]) -> Result<String> {
    // SAFETY: lecture de la collection de polices du système.
    unsafe {
        let mut collection = None;
        factory()?.GetSystemFontCollection(&mut collection, false)?;
        let collection = collection.expect("polices du système");
        for f in fonts {
            let (mut index, mut exists) = (0, windows::core::BOOL(0));
            collection.FindFamilyName(&HSTRING::from(*f), &mut index, &mut exists)?;
            if exists.as_bool() {
                return Ok((*f).to_owned());
            }
        }
    }
    Ok(fonts.last().copied().unwrap_or("Segoe UI").to_owned())
}

/// Mise en page d'un texte sur une ligne ; `max_width` : coupure par « … » au-delà.
pub fn layout(text: &str, style: &TextStyle, max_width: Option<f64>) -> Result<IDWriteTextLayout> {
    layout_with(text, style, max_width, false)
}

/// Texte à la ligne dans `width` (`TextWrapping.Wrap`), aligné à gauche ou centré.
pub fn layout_wrapped(text: &str, style: &TextStyle, width: f64, centered: bool) -> Result<IDWriteTextLayout> {
    let l = layout_with(text, style, Some(width), true)?;
    if centered {
        // SAFETY: réglage de la mise en page créée ci-dessus.
        unsafe { l.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)? };
    }
    Ok(l)
}

/// Texte à la ligne dans `width`, limité aux lignes entières qui tiennent dans `max_height` (au moins une), la dernière
/// coupée par « … » (TextBlock WPF avec `MaxHeight` et `TextTrimming.CharacterEllipsis`).
pub fn layout_clamped(text: &str, style: &TextStyle, width: f64, max_height: f64) -> Result<IDWriteTextLayout> {
    let l = layout_with(text, style, Some(width), true)?;
    // SAFETY: lecture et réglage de la mise en page créée ci-dessus.
    unsafe {
        let mut count = 0u32;
        let _ = l.GetLineMetrics(None, &mut count);
        let mut lines = vec![DWRITE_LINE_METRICS::default(); count as usize];
        l.GetLineMetrics(Some(&mut lines), &mut count)?;
        let (mut h, mut kept) = (0.0f32, 0usize);
        for m in &lines {
            if kept > 0 && (h + m.height) as f64 > max_height + 0.01 {
                break;
            }
            h += m.height;
            kept += 1;
        }
        if kept < lines.len() {
            l.SetMaxHeight(h)?;
            let sign = factory()?.CreateEllipsisTrimmingSign(&l)?;
            l.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &sign)?;
        }
    }
    Ok(l)
}

/// Largeur (lignes les plus longues) et hauteur d'un texte à la ligne.
pub fn measure_layout(l: &IDWriteTextLayout) -> Result<(f64, f64)> {
    // SAFETY: lecture des mesures d'une mise en page valide.
    unsafe {
        let mut m = DWRITE_TEXT_METRICS::default();
        l.GetMetrics(&mut m)?;
        Ok((m.widthIncludingTrailingWhitespace as f64, m.height as f64))
    }
}

/// Haut et bas du tracé réel des lettres, depuis le haut de la mise en page.
pub fn ink_extent(l: &IDWriteTextLayout) -> Result<(f64, f64)> {
    // SAFETY: lecture des mesures d'une mise en page valide.
    unsafe {
        let o = l.GetOverhangMetrics()?;
        Ok((-o.top as f64, l.GetMaxHeight() as f64 + o.bottom as f64))
    }
}

/// Dessine une mise en page déjà faite (coin haut gauche en x, y).
pub fn draw_layout(gpu: &Gpu, l: &IDWriteTextLayout, style: &TextStyle, x: f64, y: f64) -> Result<()> {
    let c = style.color;
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe {
        let brush = gpu.dc.CreateSolidColorBrush(&rgba(c.a, c.r, c.g, c.b), None)?;
        brush.SetOpacity(style.opacity as f32);
        gpu.dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        gpu.dc.DrawTextLayout(v2(x, y), l, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
    }
    Ok(())
}

fn layout_with(text: &str, style: &TextStyle, max_width: Option<f64>, wrap: bool) -> Result<IDWriteTextLayout> {
    let f = factory()?;
    let family = resolve_family(style.fonts)?;
    let wide: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: objets DirectWrite créés et configurés ici.
    unsafe {
        let format = f.CreateTextFormat(
            &HSTRING::from(family),
            None,
            DWRITE_FONT_WEIGHT(style.weight as i32),
            if style.italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL },
            DWRITE_FONT_STRETCH_NORMAL,
            style.size as f32,
            &HSTRING::from("fr-fr"),
        )?;
        format.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP })?;
        let layout = f.CreateTextLayout(&wide, &format, max_width.unwrap_or(1.0e6) as f32, 1.0e6)?;
        if max_width.is_some() && !wrap {
            let sign = f.CreateEllipsisTrimmingSign(&format)?;
            layout.SetTrimming(
                &DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 },
                &sign,
            )?;
        }
        if style.underline {
            layout.SetUnderline(true, DWRITE_TEXT_RANGE { startPosition: 0, length: wide.len() as u32 })?;
        }
        Ok(layout)
    }
}

/// Dessine le texte avec son coin haut gauche en (x, y).
pub fn draw_text(gpu: &Gpu, text: &str, style: &TextStyle, x: f64, y: f64, max_width: Option<f64>) -> Result<()> {
    let layout = layout(text, style, max_width)?;
    let c = style.color;
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe {
        let brush = gpu.dc.CreateSolidColorBrush(&rgba(c.a, c.r, c.g, c.b), None)?;
        brush.SetOpacity(style.opacity as f32);
        // fond transparent : anticrénelage en niveaux de gris, comme WPF dans ce cas
        gpu.dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        // réglages DirectWrite par défaut : les plus proches de WPF parmi 18 combinaisons gamma/contraste/mode (mesuré)
        gpu.dc.DrawTextLayout(v2(x, y), &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
    }
    Ok(())
}

/// Largeur et hauteur d'un texte sur une ligne (comme la taille voulue d'un TextBlock WPF).
pub fn measure(text: &str, style: &TextStyle) -> Result<(f64, f64)> {
    let layout = layout(text, style, None)?;
    // SAFETY: lecture des mesures de la mise en page créée ci-dessus.
    unsafe {
        let mut m = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut m)?;
        Ok((m.widthIncludingTrailingWhitespace as f64, m.height as f64))
    }
}

/// Polices installées (noms de famille), triées sans tenir compte de la casse, sans doublon
/// (comme `Fonts.SystemFontFamilies` dans la liste « Police »).
pub fn system_font_families() -> Result<Vec<String>> {
    let mut names = Vec::new();
    // SAFETY: lecture de la collection de polices du système.
    unsafe {
        let mut collection = None;
        factory()?.GetSystemFontCollection(&mut collection, false)?;
        let collection = collection.expect("polices du système");
        for i in 0..collection.GetFontFamilyCount() {
            let family = collection.GetFontFamily(i)?;
            let localized = family.GetFamilyNames()?;
            let (mut index, mut exists) = (0, windows::core::BOOL(0));
            localized.FindLocaleName(&HSTRING::from("en-us"), &mut index, &mut exists)?;
            let index = if exists.as_bool() { index } else { 0 };
            let len = localized.GetStringLength(index)? as usize;
            let mut buf = vec![0u16; len + 1];
            localized.GetString(index, &mut buf)?;
            names.push(String::from_utf16_lossy(&buf[..len]));
        }
    }
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    Ok(names)
}
