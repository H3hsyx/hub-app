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
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        let layout = f.CreateTextLayout(&wide, &format, max_width.unwrap_or(1.0e6) as f32, 1.0e6)?;
        if max_width.is_some() {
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
