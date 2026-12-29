//! Résolution des réglages de texte d'une partie de widget (`TextStyleResolver.cs`).

use crate::color::{parse_color, Color};
use crate::layout::TextStyle;

pub const MIN_SIZE: f64 = 8.0;
pub const MAX_SIZE: f64 = 96.0;
pub const DEFAULT_FONT: &str = "Segoe UI";

/// Épaisseurs WPF (`FontWeights`).
pub mod weight {
    pub const LIGHT: u16 = 300;
    pub const MEDIUM: u16 = 500;
    pub const NORMAL: u16 = 400;
    pub const SEMI_BOLD: u16 = 600;
    pub const BOLD: u16 = 700;
}

/// Aspect d'origine d'une partie, défini par le widget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextDefaults {
    pub size: f64,
    pub weight: u16,
    pub opacity: f64,
    pub upper: bool,
}

impl TextDefaults {
    pub const fn new(size: f64, weight: u16) -> Self {
        TextDefaults { size, weight, opacity: 1.0, upper: false }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedText {
    pub font: String,
    pub size: f64,
    pub weight: u16,
    pub italic: bool,
    pub underline: bool,
    pub upper: bool,
    pub color: Color,
    pub opacity: f64,
    pub visible: bool,
}

/// Valeurs absurdes ou illisibles -> valeur par défaut de la partie, jamais d'erreur.
pub fn resolve(d: &TextDefaults, s: Option<&TextStyle>) -> ResolvedText {
    let s = s.cloned().unwrap_or_default();
    ResolvedText {
        font: s.font.filter(|f| !f.trim().is_empty()).unwrap_or_else(|| DEFAULT_FONT.into()),
        size: s.size.filter(|v| (MIN_SIZE..=MAX_SIZE).contains(v)).unwrap_or(d.size),
        weight: match s.bold {
            Some(true) => weight::BOLD,
            Some(false) => weight::NORMAL,
            None => d.weight,
        },
        italic: s.italic == Some(true),
        underline: s.underline == Some(true),
        upper: s.upper.unwrap_or(d.upper),
        color: s.color.as_deref().and_then(parse_color).unwrap_or(Color::WHITE),
        opacity: s.opacity.unwrap_or(d.opacity).clamp(0.2, 1.0),
        visible: s.visible.unwrap_or(true),
    }
}

/// Valeur à enregistrer quand on désactive « gras » : retour à l'épaisseur d'origine (fine, demi-grasse…).
pub fn bold_off(default_weight: u16) -> Option<bool> {
    (default_weight == weight::BOLD).then_some(false)
}
