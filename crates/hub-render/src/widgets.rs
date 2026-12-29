//! Contenu des widgets, porté widget par widget depuis `src/Hub/Widgets`. Chaque vue reçoit ses textes déjà calculés
//! (l'heure, la météo…) et dessine dans la zone de contenu de la carte (carte moins son rembourrage).

use crate::gpu::Gpu;
use crate::text::{draw_text, measure, TextStyle};
use hub_core::layout::TextStyle as UserStyle;
use hub_core::primitives::{rect, Rect};
use hub_core::shape::{WidgetShape, WidgetSizeClass};
use hub_core::text_style::{resolve, weight, ResolvedText, TextDefaults};
use std::collections::BTreeMap;
use windows::core::Result;
use windows_numerics::Matrix3x2;

/// Rembourrage du contenu dans la carte (`WidgetHost.ApplyStyle`) : 16 en verre (19,13,19,10 pour Musique), 12 sinon.
pub fn content_rect(card: Rect, kind: &str, glass: bool) -> Rect {
    let (l, t, r, b) = match (glass, kind) {
        (true, "music") => (19.0, 13.0, 19.0, 10.0),
        (true, _) => (16.0, 16.0, 16.0, 16.0),
        (false, _) => (12.0, 12.0, 12.0, 12.0),
    };
    rect(card.x + l, card.y + t, (card.width - l - r).max(0.0), (card.height - t - b).max(0.0))
}

/// Partie de texte d'un widget (`TextParts.Define`) : identifiant, libellé dans les réglages, aspect d'origine.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub id: &'static str,
    pub label: &'static str,
    pub defaults: TextDefaults,
}

/// Aspect d'une partie : celui d'origine, modifié par les réglages de l'utilisateur.
pub fn resolved(part: &Part, styles: &BTreeMap<String, UserStyle>) -> ResolvedText {
    resolve(&part.defaults, styles.get(part.id))
}

/// Texte d'une partie, prêt à mesurer et dessiner (majuscules appliquées comme `TextParts.SetText`).
pub struct Run {
    pub text: String,
    pub font: String,
    pub r: ResolvedText,
}

impl Run {
    /// Ajuste uniquement la taille par défaut en verre fumé. Le style personnel reste prioritaire.
    pub(crate) fn glass(part: &Part, styles: &BTreeMap<String, UserStyle>, text: &str, size: f64) -> Self {
        let mut part = *part;
        if crate::smoked::active() {
            part.defaults.size = size;
        }
        Self::new(&part, styles, text)
    }
    pub fn new(part: &Part, styles: &BTreeMap<String, UserStyle>, text: &str) -> Self {
        let r = resolved(part, styles);
        let text = if r.upper { text.to_uppercase() } else { text.to_owned() };
        Run { text, font: r.font.clone(), r }
    }

    /// Aspect DirectWrite de la partie, prêté le temps de `f` (sans copie durable de la police).
    fn with_style<R>(&self, f: impl FnOnce(&TextStyle) -> R) -> R {
        let fonts = [self.font.as_str()];
        f(&TextStyle {
            fonts: &fonts,
            size: self.r.size,
            weight: self.r.weight,
            italic: self.r.italic,
            underline: self.r.underline,
            color: self.r.color,
            opacity: self.r.opacity,
        })
    }

    pub fn size(&self) -> Result<(f64, f64)> {
        if !self.r.visible {
            return Ok((0.0, 0.0)); // partie masquée : ne prend pas de place (Collapsed)
        }
        self.with_style(|s| measure(&self.text, s))
    }

    pub fn draw(&self, gpu: &Gpu, x: f64, y: f64) -> Result<()> {
        self.draw_in(gpu, x, y, None)
    }

    /// Dessin coupé par « … » au-delà de `max_width` (`TextTrimming.CharacterEllipsis`).
    pub fn draw_in(&self, gpu: &Gpu, x: f64, y: f64, max_width: Option<f64>) -> Result<()> {
        if !self.r.visible {
            return Ok(());
        }
        self.with_style(|s| draw_text(gpu, &self.text, s, x, y, max_width))
    }
}

impl Run {
    /// Texte à la ligne dans `width`, au plus les lignes qui tiennent dans `max_height` (« … » sur la dernière).
    pub fn clamped(&self, width: f64, max_height: f64) -> Result<Option<windows::Win32::Graphics::DirectWrite::IDWriteTextLayout>> {
        if !self.r.visible {
            return Ok(None);
        }
        self.with_style(|s| crate::text::layout_clamped(&self.text, s, width.max(1.0), max_height)).map(Some)
    }

    /// Taille d'une mise en page faite par `clamped` (hauteur des lignes gardées).
    pub fn clamped_size(l: Option<&windows::Win32::Graphics::DirectWrite::IDWriteTextLayout>) -> Result<(f64, f64)> {
        match l {
            None => Ok((0.0, 0.0)),
            // SAFETY: lecture de la mise en page.
            Some(l) => crate::text::measure_layout(l).map(|(w, h)| (w, h.min(unsafe { l.GetMaxHeight() } as f64))),
        }
    }

    pub fn draw_layout(
        &self,
        gpu: &Gpu,
        l: Option<&windows::Win32::Graphics::DirectWrite::IDWriteTextLayout>,
        x: f64,
        y: f64,
    ) -> Result<()> {
        match l {
            Some(l) => self.with_style(|s| crate::text::draw_layout(gpu, l, s, x, y)),
            None => Ok(()),
        }
    }
}

/// Partie « Titre » de l'en-tête des widgets (`TextParts.DefineHeader`).
pub const HEADER_PART: Part = Part {
    id: "title",
    label: "Titre",
    defaults: TextDefaults { size: hub_core::theme::HEADER_SIZE, weight: weight::SEMI_BOLD, opacity: 1.0, upper: false },
};

/// Hauteur de l'en-tête, marge de 10 comprise.
pub fn header_height(styles: &BTreeMap<String, UserStyle>) -> f64 {
    let t = Run::new(&HEADER_PART, styles, "Ag");
    t.size().map_or(22.0, |s| s.1.max(22.0)) + 10.0
}

/// En-tête d'un widget : tuile 22 × 22 (dégradé de la couleur, icône blanche 13) ou vrai logo, puis le titre.
#[allow(clippy::too_many_arguments)]
pub fn draw_header(
    gpu: &Gpu,
    x: f64,
    y: f64,
    styles: &BTreeMap<String, UserStyle>,
    text: &str,
    icon: &str,
    color: hub_core::color::Color,
    logo: Option<&windows::Win32::Graphics::Direct2D::ID2D1Bitmap1>,
) -> Result<()> {
    use crate::glass::{rounded, v2};
    use windows::core::Interface;
    use windows::Win32::Graphics::Direct2D::*;
    let t = Run::new(&HEADER_PART, styles, text);
    let (_, th) = t.size()?;
    let row = th.max(22.0);
    let tile = rect(x, y + (row - 22.0) / 2.0, 22.0, 22.0);
    let dc = &gpu.dc;
    if (logo.is_none() || crate::smoked::active()) && crate::brands::draw(gpu, text, tile.x, tile.y, tile.width)? {
        return t.draw(gpu, x + 30., y + (row - th) / 2.);
    }
    if logo.is_none() && crate::smoked::active() {
        // verre fumé (Figma V2) : icône au trait blanche, sans tuile colorée
        crate::icons::draw_icon(gpu, icon, tile.x + 1.0, tile.y + 1.0, 20.0, None)?;
        return t.draw(gpu, x + 30.0, y + (row - th) / 2.0);
    }
    match logo {
        // SAFETY: dessin pendant BeginDraw de l'appelant.
        Some(img) => unsafe {
            dc.DrawBitmap(img, Some(&crate::glass::rf(tile)), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None);
        },
        None => {
            let light = |c: u8| (c as f64 + (255.0 - c as f64) * 0.18) as u8; // (byte) du C# : troncature
            let s = crate::glass::stops(
                dc,
                &[(0.0, [255, light(color.r), light(color.g), light(color.b)]), (1.0, [255, color.r, color.g, color.b])],
            )?;
            // SAFETY: pinceau et dessin pendant BeginDraw de l'appelant.
            unsafe {
                let a = 90f64.to_radians();
                let brush = dc.CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: v2(tile.x, tile.y),
                        endPoint: v2(tile.x + a.cos() * tile.width, tile.y + a.sin() * tile.height),
                    },
                    None,
                    &s,
                )?;
                dc.FillRoundedRectangle(&rounded(tile, 6.0), &brush.cast::<ID2D1Brush>()?);
            }
            crate::icons::draw_icon(gpu, icon, tile.x + 4.5, tile.y + 4.5, 13.0, None)?;
        }
    }
    t.draw(gpu, x + 30.0, y + (row - th) / 2.0)
}

/// Contenu mis à l'échelle comme un `Viewbox` (Stretch.Uniform) : la taille naturelle remplit la zone, centrée.
pub fn viewbox(gpu: &Gpu, area: Rect, natural: (f64, f64), draw: impl FnOnce() -> Result<()>) -> Result<()> {
    let (w, h) = natural;
    if w <= 0.0 || h <= 0.0 || area.width <= 0.0 || area.height <= 0.0 {
        return Ok(());
    }
    let s = (area.width / w).min(area.height / h);
    let (x, y) = (area.x + (area.width - w * s) / 2.0, area.y + (area.height - h * s) / 2.0);
    // SAFETY: transformation remise à l'identique après le dessin.
    unsafe {
        let mut old = Matrix3x2::default();
        gpu.dc.GetTransform(&mut old);
        gpu.dc.SetTransform(&(Matrix3x2::scale(s as f32, s as f32) * Matrix3x2::translation(x as f32, y as f32) * old));
        let r = draw();
        gpu.dc.SetTransform(&old);
        r
    }
}

// ---------------------------------------------------------------------------------------------
// Horloge (ClockWidget.cs)
// ---------------------------------------------------------------------------------------------

pub const CLOCK_PARTS: [Part; 2] = [
    Part { id: "time", label: "Heure", defaults: TextDefaults { size: 64.0, weight: weight::LIGHT, opacity: 1.0, upper: false } },
    Part { id: "date", label: "Date", defaults: TextDefaults { size: 18.0, weight: weight::NORMAL, opacity: 0.8, upper: false } },
];

/// Heure du verre fumé V2 : Regular (400) comme Figma ; un gras réglé par l'utilisateur reste prioritaire.
pub const SMOKED_CLOCK_TIME: Part =
    Part { id: "time", label: "Heure", defaults: TextDefaults { size: 64.0, weight: weight::NORMAL, opacity: 1.0, upper: false } };

/// Heure en grand, date en dessous ; date masquée sur une carte compacte (sauf en largeur) ; sur un bandeau,
/// date à droite de l'heure (marge 18). Le tout dans un Viewbox avec une marge de 8.
pub fn draw_clock(
    gpu: &Gpu,
    content: Rect,
    shape: WidgetShape,
    styles: &BTreeMap<String, UserStyle>,
    time: &str,
    date: &str,
    smoked: bool,
) -> Result<()> {
    let t = Run::new(if smoked { &SMOKED_CLOCK_TIME } else { &CLOCK_PARTS[0] }, styles, time);
    let mut d = Run::new(&CLOCK_PARTS[1], styles, date);
    if shape.size == WidgetSizeClass::Compact && !shape.horizontal {
        d.r.visible = false;
    }
    let (tw, th) = t.size()?;
    let (dw, dh) = d.size()?;
    let side = shape.banner;
    let gap = if side && d.r.visible { 18.0 } else { 0.0 };
    let natural = if side { (tw + gap + dw, th.max(dh)) } else { (tw.max(dw), th + dh) };
    let area = rect(content.x + 8.0, content.y + 8.0, content.width - 16.0, content.height - 16.0);
    viewbox(gpu, area, natural, || {
        if side {
            t.draw(gpu, 0.0, 0.0)?;
            d.draw(gpu, tw + gap, (natural.1 - dh) / 2.0)
        } else {
            t.draw(gpu, (natural.0 - tw) / 2.0, 0.0)?;
            d.draw(gpu, (natural.0 - dw) / 2.0, th)
        }
    })
}

/// Calque d'opacité autour d'un dessin (fondu de recomposition `WidgetUi.Recompose`).
pub fn faded(gpu: &Gpu, opacity: f64, draw: impl FnOnce() -> Result<()>) -> Result<()> {
    crate::spotify::with_opacity(gpu, opacity, draw)
}
