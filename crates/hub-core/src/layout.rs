//! Le profil de l'utilisateur, `%APPDATA%\Hub\layout.json`.
//! Mêmes noms de clés, mêmes valeurs par défaut et même ordre que `HubLayout.cs` :
//! le fichier écrit par la version C# se relit tel quel, et inversement (retour arrière possible).

use crate::lenient;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HubLayout {
    #[serde(rename = "Widgets", deserialize_with = "lenient::vec_skip_null")]
    pub widgets: Vec<WidgetInstance>,
    #[serde(rename = "Settings", deserialize_with = "lenient::or_default")]
    pub settings: HubSettings,
}

impl HubLayout {
    /// Disposition d'un premier lancement : une horloge.
    pub fn initial() -> Self {
        HubLayout {
            widgets: vec![WidgetInstance { kind: "clock".into(), x: 0.4, y: 0.08, w: 0.2, h: 0.14, ..Default::default() }],
            settings: HubSettings::default(),
        }
    }
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetInstance {
    #[serde(rename = "Id", deserialize_with = "id")]
    pub id: String,
    #[serde(rename = "Type", deserialize_with = "lenient::string")]
    pub kind: String,
    // fractions du format historique, utilisées si aucun placement natif n'a été sauvegardé
    #[serde(rename = "X")]
    pub x: f64,
    #[serde(rename = "Y")]
    pub y: f64,
    #[serde(rename = "W")]
    pub w: f64,
    #[serde(rename = "H")]
    pub h: f64,
    #[serde(rename = "Placement", skip_serializing_if = "Option::is_none")]
    pub placement: Option<WidgetPlacement>,
    #[serde(rename = "Style", deserialize_with = "lenient::or_default")]
    pub style: WidgetStyle,
    #[serde(rename = "Options", deserialize_with = "lenient::options")]
    pub options: BTreeMap<String, String>,
    // réglages de texte par partie ; absent = aspect d'origine
    #[serde(rename = "TextStyles", deserialize_with = "lenient::map_skip_null")]
    pub text_styles: BTreeMap<String, TextStyle>,
}

impl Default for WidgetInstance {
    fn default() -> Self {
        WidgetInstance {
            id: new_id(),
            kind: String::new(),
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            placement: None,
            style: WidgetStyle::default(),
            options: BTreeMap::new(),
            text_styles: BTreeMap::new(),
        }
    }
}

/// Identifiant absent ou nul : un nouveau, comme `Guid.NewGuid()` du C#.
fn id<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(lenient::opt_string(d)?.filter(|s| !s.is_empty()).unwrap_or_else(new_id))
}

/// Position relative à l'espace libre et dimensions préférées en unités indépendantes du DPI,
/// avec la taille de l'écran où la carte a été rangée (0 = inconnue).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetPlacement {
    #[serde(rename = "AnchorX")]
    pub anchor_x: f64,
    #[serde(rename = "AnchorY")]
    pub anchor_y: f64,
    #[serde(rename = "WidthDip")]
    pub width_dip: f64,
    #[serde(rename = "HeightDip")]
    pub height_dip: f64,
    #[serde(rename = "ViewportWidth")]
    pub viewport_width: f64,
    #[serde(rename = "ViewportHeight")]
    pub viewport_height: f64,
}

impl WidgetPlacement {
    pub const fn new(anchor_x: f64, anchor_y: f64, width_dip: f64, height_dip: f64) -> Self {
        Self::with_viewport(anchor_x, anchor_y, width_dip, height_dip, 0.0, 0.0)
    }
    pub const fn with_viewport(ax: f64, ay: f64, w: f64, h: f64, vw: f64, vh: f64) -> Self {
        WidgetPlacement { anchor_x: ax, anchor_y: ay, width_dip: w, height_dip: h, viewport_width: vw, viewport_height: vh }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetStyle {
    #[serde(rename = "LiquidGlass")]
    pub liquid_glass: Option<bool>,
    #[serde(rename = "Background", deserialize_with = "lenient::string")]
    pub background: String,
    #[serde(rename = "Opacity")]
    pub opacity: f64,
    #[serde(rename = "CornerRadius")]
    pub corner_radius: f64,
    #[serde(rename = "Border")]
    pub border: bool,
    #[serde(rename = "Shadow")]
    pub shadow: bool,
}

impl Default for WidgetStyle {
    fn default() -> Self {
        WidgetStyle { liquid_glass: None, background: "#FFFFFF".into(), opacity: 0.08, corner_radius: 18.0, border: true, shadow: false }
    }
}

/// Réglages de l'utilisateur pour une partie de texte ; `None` = valeur par défaut de la partie.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextStyle {
    #[serde(rename = "Font", deserialize_with = "lenient::opt_string")]
    pub font: Option<String>,
    #[serde(rename = "Size")]
    pub size: Option<f64>,
    #[serde(rename = "Bold")]
    pub bold: Option<bool>,
    #[serde(rename = "Italic")]
    pub italic: Option<bool>,
    #[serde(rename = "Underline")]
    pub underline: Option<bool>,
    #[serde(rename = "Upper")]
    pub upper: Option<bool>,
    #[serde(rename = "Color", deserialize_with = "lenient::opt_string")]
    pub color: Option<String>,
    #[serde(rename = "Opacity")]
    pub opacity: Option<f64>,
    #[serde(rename = "Visible")]
    pub visible: Option<bool>,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HubSettings {
    #[serde(rename = "AccentIndex", skip_serializing_if = "is_default", deserialize_with = "lenient::or_default")]
    pub accent_index: usize,
    #[serde(rename = "PrivateView", skip_serializing_if = "is_default", deserialize_with = "lenient::or_default")]
    pub private_view: bool,
    #[serde(rename = "LayoutSlots", skip_serializing_if = "is_default", deserialize_with = "lenient::or_default")]
    pub layout_slots: [BTreeMap<String, WidgetPlacement>; 3],
    #[serde(rename = "AdvancedGraphics")]
    pub advanced_graphics: bool,
    #[serde(rename = "BlurRadius")]
    pub blur_radius: f64,
    #[serde(rename = "Dim")]
    pub dim: f64,
    #[serde(rename = "OpenHotkey", deserialize_with = "lenient::string")]
    pub open_hotkey: String,
    /// clic du milieu par défaut : le clic droit garde son menu
    #[serde(rename = "GestureButton", deserialize_with = "lenient::gesture_button")]
    pub gesture_button: String,
    #[serde(rename = "ButtonOffsetX")]
    pub button_offset_x: f64,
    /// carré bleu sur la barre des tâches (caché par défaut)
    #[serde(rename = "ShowTaskbarButton")]
    pub show_taskbar_button: bool,
    #[serde(rename = "Quality", deserialize_with = "lenient::quality")]
    pub quality: String,
    /// 0.5 = teinte d'origine
    #[serde(rename = "GlassOpacity")]
    pub glass_opacity: f64,
    #[serde(rename = "GlassRefraction")]
    pub glass_refraction: f64,
    #[serde(rename = "GlassReflections")]
    pub glass_reflections: f64,
    #[serde(rename = "GlassShadows")]
    pub glass_shadows: f64,
    #[serde(rename = "GlassCornerRadius")]
    pub glass_corner_radius: f64,
    #[serde(rename = "ReduceMotion")]
    pub reduce_motion: bool,
    /// grille magnétique et guides en mode édition
    #[serde(rename = "Snap")]
    pub snap: bool,
    /// premier lancement : démarrage auto + message d'accueil
    #[serde(rename = "FirstRunDone")]
    pub first_run_done: bool,
    /// proposer les nouvelles versions
    #[serde(rename = "OnlineLyrics", skip_serializing_if = "lyrics_default")]
    pub online_lyrics: bool,
    #[serde(rename = "AutoUpdate")]
    pub auto_update: bool,
}

// Conserver la forme du profil existant lorsque les paroles restent activées.
fn lyrics_default(enabled: &bool) -> bool {
    *enabled
}

impl Default for HubSettings {
    fn default() -> Self {
        HubSettings {
            accent_index: 0,
            private_view: false,
            layout_slots: Default::default(),
            advanced_graphics: true,
            blur_radius: 40.0,
            dim: 0.35,
            open_hotkey: "Win+Alt+H".into(),
            gesture_button: "Middle".into(),
            button_offset_x: 0.0,
            show_taskbar_button: false,
            quality: "Equilibre".into(),
            glass_opacity: 0.5,
            glass_refraction: 0.8,
            glass_reflections: 0.8,
            glass_shadows: 1.0,
            glass_corner_radius: 22.0,
            reduce_motion: false,
            snap: true,
            first_run_done: false,
            online_lyrics: true,
            auto_update: true,
        }
    }
}
