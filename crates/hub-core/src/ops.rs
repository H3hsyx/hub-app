//! Opérations sur la disposition (`LayoutOps.cs`, `WidgetSnapshot.cs`).

use crate::geometry::clamp_widget;
use crate::layout::{new_id, HubLayout, TextStyle, WidgetInstance, WidgetStyle};
use std::collections::BTreeMap;

/// Copie indépendante (style, options, styles de texte), décalée, ajoutée devant les autres.
pub fn duplicate(layout: &mut HubLayout, index: usize) -> &WidgetInstance {
    let src = &layout.widgets[index];
    let mut copy = WidgetInstance {
        id: new_id(),
        x: src.x + 0.02,
        y: src.y + 0.02,
        placement: src.placement.map(|mut p| {
            p.anchor_x = (p.anchor_x + 0.02).clamp(0.0, 1.0);
            p.anchor_y = (p.anchor_y + 0.02).clamp(0.0, 1.0);
            p
        }),
        ..src.clone()
    };
    if matches!(copy.kind.as_str(), "spotify" | "spotify-lyrics") {
        copy.options.remove("refresh");
    }
    clamp_widget(&mut copy);
    layout.widgets.push(copy);
    layout.widgets.last().expect("vient d'être ajouté")
}

/// L'ordre de la liste est l'ordre d'empilement : le dernier est devant.
pub fn bring_to_front(layout: &mut HubLayout, id: &str) {
    if let Some(i) = layout.widgets.iter().position(|w| w.id == id) {
        let w = layout.widgets.remove(i);
        layout.widgets.push(w);
    }
}

/// Copie de l'aspect et des options d'un widget, pour que « Annuler » remette tout exactement.
#[derive(Clone, Debug)]
pub struct WidgetSnapshot {
    style: WidgetStyle,
    options: BTreeMap<String, String>,
    texts: BTreeMap<String, TextStyle>,
}

impl WidgetSnapshot {
    pub fn take(w: &WidgetInstance) -> Self {
        WidgetSnapshot { style: w.style.clone(), options: w.options.clone(), texts: w.text_styles.clone() }
    }

    pub fn merge_options(&self, w: &mut WidgetInstance, edited: &BTreeMap<String, String>) {
        for key in self.options.keys() {
            if !edited.contains_key(key) {
                w.options.remove(key);
            }
        }
        for (k, v) in edited {
            if self.options.get(k) != Some(v) {
                w.options.insert(k.clone(), v.clone());
            }
        }
    }
    pub fn restore_style(&self, w: &mut WidgetInstance) {
        w.style = self.style.clone();
        w.text_styles = self.texts.clone();
    }
    pub fn restore(&self, w: &mut WidgetInstance) {
        self.restore_style(w);
        w.options = self.options.clone();
    }
}

#[cfg(test)]
mod merge_tests {
    use super::*;
    #[test]
    fn concurrent_widget_changes_survive_save_and_cancel() {
        let mut w = WidgetInstance::default();
        for key in ["text", "refresh", "old"] {
            w.options.insert(key.into(), "before".into());
        }
        let s = WidgetSnapshot::take(&w);
        let mut edited = w.options.clone();
        edited.remove("old");
        edited.insert("mode".into(), "auto".into());
        for key in ["text", "refresh", "avatars"] {
            w.options.insert(key.into(), "new".into());
        }
        s.restore_style(&mut w);
        s.merge_options(&mut w, &edited);
        for key in ["text", "refresh", "avatars"] {
            assert_eq!(w.options[key], "new");
        }
        assert!(!w.options.contains_key("old"));
        assert_eq!(w.options["mode"], "auto");
    }
}
