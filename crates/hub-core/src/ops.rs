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

    pub fn restore(&self, w: &mut WidgetInstance) {
        w.style = self.style.clone();
        w.options = self.options.clone();
        w.text_styles = self.texts.clone();
    }
}
