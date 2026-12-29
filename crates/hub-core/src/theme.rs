//! Design system du verre (`GlassTheme.cs`) : les réglages globaux du hub, bornés, au même endroit.

use crate::layout::{HubSettings, WidgetStyle};

// échelle d'espacement en multiples de 4
pub const SPACE1: f64 = 4.0;
pub const SPACE2: f64 = 8.0;
pub const SPACE3: f64 = 12.0;
pub const SPACE4: f64 = 16.0;
pub const SPACE5: f64 = 20.0;
pub const CARD_PADDING: f64 = SPACE4;
pub const WIDGET_GAP: f64 = SPACE4;
pub const INNER_RADIUS: f64 = 12.0;
// typographie
pub const HEADER_SIZE: f64 = 13.0;
pub const BODY_SIZE: f64 = 14.0;
pub const SECONDARY_SIZE: f64 = 12.0;
pub const META_SIZE: f64 = 11.0;
pub const TITLE_SIZE: f64 = 18.0;
/// Police de l'interface, avec repli (comme la chaîne WPF « Segoe UI Variable Text, Segoe UI »).
pub const FONT: &[&str] = &["Segoe UI Variable Text", "Segoe UI"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassTheme {
    /// arrondi des cartes qui n'ont pas d'arrondi personnalisé
    pub radius: f64,
    /// multiplicateur de la teinte du verre (1 = valeur d'origine)
    pub opacity: f64,
    pub refraction: f64,
    pub reflections: f64,
    pub shadows: f64,
    /// réglage du hub seulement ; la préférence Windows (accessibilité) est ajoutée par l'appelant
    pub reduce_motion: bool,
}

impl GlassTheme {
    pub fn from_settings(s: &HubSettings) -> Self {
        GlassTheme {
            radius: s.glass_corner_radius.clamp(0.0, 40.0),
            opacity: s.glass_opacity.clamp(0.0, 1.0) * 2.0,
            refraction: s.glass_refraction.clamp(0.0, 1.0),
            reflections: s.glass_reflections.clamp(0.0, 1.0),
            shadows: s.glass_shadows.clamp(0.0, 1.0),
            reduce_motion: s.reduce_motion,
        }
    }

    /// Arrondi d'une carte : 18 = arrondi par défaut, celui du thème.
    pub fn corner_radius(&self, style: &WidgetStyle) -> f64 {
        if style.corner_radius == 18.0 {
            self.radius
        } else {
            style.corner_radius.clamp(0.0, 40.0)
        }
    }
}

impl Default for GlassTheme {
    fn default() -> Self {
        Self::from_settings(&HubSettings::default())
    }
}

/// Niveaux de qualité : règle d'un coup les effets coûteux.
pub fn apply_quality(s: &mut HubSettings, quality: &str) {
    s.quality = quality.into();
    match quality {
        "Economie" => {
            s.advanced_graphics = false;
            s.glass_refraction = 0.0;
            s.glass_reflections = 0.4;
            s.blur_radius = s.blur_radius.min(25.0);
        }
        "Ultra" => {
            s.advanced_graphics = true;
            s.glass_refraction = 1.0;
            s.glass_reflections = 1.0;
        }
        _ => {
            s.advanced_graphics = true;
            s.glass_refraction = 0.6;
            s.glass_reflections = 0.75;
        }
    }
}
