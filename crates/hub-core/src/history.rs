//! Annuler / rétablir les changements de disposition (`LayoutSnapshot` / `LayoutHistory` de `Snapping.cs`).
//! Le C# gardait des références aux cartes ; ici chaque instantané garde une copie des cartes,
//! identifiées par leur `Id`, pour pouvoir remettre une carte retirée entre-temps.

use crate::layout::{WidgetInstance, WidgetPlacement};
use std::collections::VecDeque;

#[derive(Clone, Debug)]
pub struct LayoutSnapshot {
    items: Vec<WidgetInstance>,
}

fn key(w: &WidgetInstance) -> (&str, Option<WidgetPlacement>, f64, f64, f64, f64) {
    (&w.id, w.placement, w.x, w.y, w.w, w.h)
}

impl LayoutSnapshot {
    pub fn capture(widgets: &[WidgetInstance]) -> Self {
        LayoutSnapshot { items: widgets.to_vec() }
    }

    /// Identifiants dans l'ordre de l'instantané (ordre d'empilement).
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.items.iter().map(|w| w.id.as_str())
    }

    pub fn same_as(&self, other: &LayoutSnapshot) -> bool {
        self.items.len() == other.items.len() && self.items.iter().zip(&other.items).all(|(a, b)| key(a) == key(b))
    }
}

const MAX: usize = 50;

pub struct LayoutHistory {
    undo: VecDeque<LayoutSnapshot>,
    redo: Vec<LayoutSnapshot>,
    current: LayoutSnapshot,
}

impl LayoutHistory {
    pub fn new(initial: LayoutSnapshot) -> Self {
        LayoutHistory { undo: VecDeque::new(), redo: Vec::new(), current: initial }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// À appeler après chaque changement : l'état précédent devient annulable.
    pub fn commit(&mut self, now: LayoutSnapshot) {
        if now.same_as(&self.current) {
            return;
        }
        self.undo.push_back(std::mem::replace(&mut self.current, now));
        if self.undo.len() > MAX {
            self.undo.pop_front();
        }
        self.redo.clear();
    }

    pub fn undo(&mut self) -> Option<LayoutSnapshot> {
        let prev = self.undo.pop_back()?;
        self.redo.push(std::mem::replace(&mut self.current, prev));
        Some(self.current.clone())
    }

    pub fn redo(&mut self) -> Option<LayoutSnapshot> {
        let next = self.redo.pop()?;
        self.undo.push_back(std::mem::replace(&mut self.current, next));
        Some(self.current.clone())
    }

    /// Remet chaque carte à sa place dans `current` ; renvoie les Id remis (retirés depuis) et enlevés (ajoutés depuis).
    /// Les cartes encore présentes gardent leurs réglages actuels : seule leur position change.
    pub fn restore(snap: &LayoutSnapshot, current: &mut Vec<WidgetInstance>) -> (Vec<String>, Vec<String>) {
        let wanted = |id: &str| snap.items.iter().any(|w| w.id == id);
        let removed: Vec<String> = current.iter().filter(|w| !wanted(&w.id)).map(|w| w.id.clone()).collect();
        current.retain(|w| wanted(&w.id));
        let mut added = Vec::new();
        for s in &snap.items {
            match current.iter_mut().find(|w| w.id == s.id) {
                Some(w) => {
                    w.placement = s.placement;
                    (w.x, w.y, w.w, w.h) = (s.x, s.y, s.w, s.h);
                }
                None => {
                    added.push(s.id.clone());
                    current.push(s.clone());
                }
            }
        }
        (added, removed)
    }
}
