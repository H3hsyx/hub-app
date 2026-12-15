//! Taille de présentation d'un widget (Smart Resize, `WidgetShape` de `IWidget.cs`).

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WidgetSizeClass {
    Compact,
    Medium,
    Large,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WidgetShape {
    pub size: WidgetSizeClass,
    pub horizontal: bool,
    pub vertical: bool,
    /// bandeau : très large et bas
    pub banner: bool,
}

impl WidgetShape {
    /// Classe selon la taille du contenu ; l'hystérésis (8 unités) évite les allers-retours autour d'un seuil.
    pub fn of(width: f64, height: f64, previous: Option<WidgetShape>) -> Self {
        let h = if previous.is_some() { 8.0 } else { 0.0 };
        let was_at_least = |c| previous.is_some_and(|q| q.size >= c);
        let compact_limit = if was_at_least(WidgetSizeClass::Medium) { 150.0 - h } else { 150.0 + h };
        let large = was_at_least(WidgetSizeClass::Large);
        let large_w = if large { 440.0 - h } else { 440.0 + h };
        let large_h = if large { 300.0 - h } else { 300.0 + h };
        let size = if width.min(height) < compact_limit || width < 200.0 {
            WidgetSizeClass::Compact
        } else if width >= large_w && height >= large_h {
            WidgetSizeClass::Large
        } else {
            WidgetSizeClass::Medium
        };
        WidgetShape { size, horizontal: width > height * 1.6, vertical: height > width * 1.4, banner: width > height * 3.0 }
    }
}
