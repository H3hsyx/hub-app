//! Types de widgets, dans l'ordre du sélecteur « ＋ » (`WidgetCatalog.cs`) : identifiant, nom affiché,
//! taille par défaut (fractions de l'écran) et icône.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WidgetType {
    pub id: &'static str,
    pub name: &'static str,
    pub default_w: f64,
    pub default_h: f64,
    pub icon: &'static str,
}

const fn t(id: &'static str, name: &'static str, default_w: f64, default_h: f64, icon: &'static str) -> WidgetType {
    WidgetType { id, name, default_w, default_h, icon }
}

pub const ALL: &[WidgetType] = &[
    t("clock", "Horloge", 0.2, 0.14, "clock"),
    t("clockweather", "Horloge et météo", 0.28, 0.26, "sun"),
    t("music", "Musique", 0.25, 0.18, "music"),
    t("spotify", "Spotify", 0.26, 0.62, "music"),
    t("spotify-lyrics", "Paroles (Spotify)", 0.26, 0.42, "note"),
    t("youtube", "YouTube", 0.24, 0.4, "video"),
    t("twitch", "Twitch", 0.24, 0.36, "live"),
    t("launcher", "Lanceur (applis et sites)", 0.26, 0.34, "apps"),
    t("apps", "Applications", 0.22, 0.2, "apps"),
    t("sites", "Sites favoris", 0.22, 0.2, "globe"),
    t("notifications", "Notifications", 0.22, 0.28, "bell"),
    t("pc", "Mon PC", 0.18, 0.24, "pc"),
    t("system", "Volume et système", 0.2, 0.24, "volume"),
    t("weather", "Météo", 0.14, 0.16, "sun"),
    t("timer", "Minuteur", 0.16, 0.18, "timer"),
    t("calendar", "Calendrier", 0.2, 0.3, "calendar"),
    t("notes", "Notes rapides", 0.2, 0.25, "note"),
    t("photos", "Photos", 0.18, 0.28, "camera"),
    t("reminders", "Rappels", 0.22, 0.26, "bell"),
    t("world", "Horloges du monde", 0.28, 0.18, "globe"),
    t("battery", "Batteries", 0.15, 0.2, "pc"),
    t("files", "Fichiers", 0.22, 0.25, "apps"),
    t("tapo", "Tapo LED", 0.23, 0.23, "sun"),
    t("discord", "Discord", 0.26, 0.32, "volume"),
];

/// Types retirés : plus proposés dans « Ajouter » (Musique : Spotify le remplace), mais les cartes déjà posées
/// restent dans le profil, sans perte de données.
pub const RETIRED: &[&str] = &["music"];

/// Types proposés dans « Ajouter ».
pub fn addable() -> impl Iterator<Item = &'static WidgetType> {
    ALL.iter().filter(|t| !RETIRED.contains(&t.id))
}

/// Type connu ; `None` : ignoré à l'affichage, mais gardé dans le profil.
pub fn find(id: &str) -> Option<&'static WidgetType> {
    ALL.iter().find(|w| w.id == id)
}
