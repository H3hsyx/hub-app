//! Widget Notes branché dans le hub : champ de texte qui prend le clavier au clic (sélection, presse-papiers, annuler),
//! enregistré au plus une fois par seconde pendant la frappe, et tout de suite à la fermeture du hub.

use crate::live::{Ctx, Effect, Live, Post};
use crate::view::CardView;
use hub_core::layout::TextStyle as UserStyle;
use hub_core::primitives::{Point, Rect};
use hub_core::text_edit::Edit;
use hub_core::WidgetInstance;
use hub_render::notes::{note_box, NoteBox};
use hub_render::Gpu;
use std::cell::RefCell;
use std::collections::BTreeMap;
use windows::core::Result;

const BOX: u32 = 1;
const UNDO_MAX: usize = 100;

#[derive(Default)]
pub struct Notes {
    edit: Edit,
    focused: bool,
    blink_on: bool,
    scroll: f64,
    dirty: bool,
    undo: Vec<(String, usize)>,
    redo: Vec<(String, usize)>,
    /// dernière saisie : un mot tapé s'annule d'un coup (comme WPF)
    typing: bool,
    /// dernier dessin : zone de contenu et styles (pour la mise en page hors dessin)
    last: RefCell<Option<(Rect, BTreeMap<String, UserStyle>)>>,
}

impl Notes {
    fn layout(&self) -> Option<NoteBox> {
        let last = self.last.borrow();
        let (content, styles) = last.as_ref()?;
        note_box(*content, styles, &self.edit.text).ok()
    }

    fn snapshot(&mut self, typing: bool) {
        if !(typing && self.typing) {
            self.undo.push((self.edit.text.clone(), self.edit.caret));
            if self.undo.len() > UNDO_MAX {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        self.typing = typing;
    }

    /// Après une modification : curseur visible, texte à enregistrer.
    fn changed(&mut self, before: &str) -> Effect {
        if self.edit.text != before {
            self.dirty = true;
        }
        self.blink_on = true;
        if let Some(b) = self.layout() {
            self.scroll = b.follow(self.edit.caret, self.scroll);
        }
        Effect::redraw()
    }

    fn edit_with(&mut self, typing: bool, f: impl FnOnce(&mut Edit)) -> Effect {
        let before = self.edit.text.clone();
        let mut probe = self.edit.clone();
        f(&mut probe);
        if probe.text != before {
            self.snapshot(typing);
        } else {
            self.typing = false;
        }
        self.edit = probe;
        self.changed(&before)
    }

    fn cut(&mut self) -> Effect {
        let t = self.edit.selected_text();
        if t.is_empty() {
            return Effect::none();
        }
        hub_sys::clipboard::set_text(&t.replace('\n', "\r\n"));
        self.edit_with(false, |e| e.insert(""))
    }

    fn save(&mut self) -> Option<BTreeMap<String, String>> {
        if !self.dirty {
            return None;
        }
        Some([("text".to_owned(), self.edit.text.clone())].into())
    }
}

impl Live for Notes {
    fn saved(&mut self, w: &WidgetInstance) {
        if w.options.get("text") == Some(&self.edit.text) {
            self.dirty = false;
        }
    }
    fn apply(&mut self, w: &WidgetInstance, _: &Post) {
        if !self.focused && !self.dirty {
            self.edit = Edit::new(w.options.get("text").map_or("", String::as_str), true);
            self.edit.move_to(0, false);
        }
    }

    /// Hub fermé pendant la frappe : enregistré tout de suite ; le champ rend le clavier.
    fn pause(&mut self) -> Option<BTreeMap<String, String>> {
        self.focused = false;
        self.save()
    }

    fn ticks(&self) -> bool {
        true
    }

    /// Une sauvegarde au plus par seconde pendant la frappe.
    fn tick(&mut self, _: &WidgetInstance, _: &Post, _: f64) -> Effect {
        Effect { save: self.save(), ..Default::default() }
    }

    fn draw(&self, gpu: &Gpu, c: &CardView, content: Rect, _: f64) -> Result<()> {
        hub_render::notes::draw_title(gpu, content, &c.text_styles)?;
        *self.last.borrow_mut() = Some((content, c.text_styles.clone()));
        let b = note_box(content, &c.text_styles, &self.edit.text)?;
        if self.edit.text.is_empty() && !self.focused && b.frame.height > 20. && b.frame.width > 32. {
            return hub_render::text::draw_text(
                gpu,
                "Écrire une note…",
                &hub_render::dialog::style(14., 400, hub_core::color::Color::rgb(204, 210, 220)),
                b.frame.x + 2.,
                b.frame.y + 2.,
                Some(b.frame.width - 4.),
            );
        }
        let caret = (self.focused && self.blink_on).then_some(self.edit.caret);
        b.draw(gpu, &c.text_styles, self.scroll.min(b.max_scroll()), caret, self.edit.selection().filter(|_| self.focused))
    }

    fn hit(&self, p: Point) -> Option<u32> {
        self.layout().filter(|b| b.frame.contains(p)).map(|_| BOX)
    }

    fn text_cursor(&self, _: u32) -> bool {
        true
    }

    fn press(&mut self, _: u32, p: Point, x: &Ctx) -> Effect {
        let Some(b) = self.layout() else { return Effect::none() };
        let i = b.hit(p, self.scroll);
        if x.double {
            self.edit.select_word(i);
        } else {
            self.edit.move_to(i, false);
        }
        self.focused = true;
        self.typing = false;
        self.blink_on = true;
        Effect::redraw()
    }

    fn drag(&mut self, _: u32, p: Point, _: &Ctx) -> Effect {
        let Some(b) = self.layout() else { return Effect::none() };
        let i = b.hit(p, self.scroll);
        self.edit.move_to(i, true);
        self.scroll = b.follow(i, self.scroll);
        Effect::redraw()
    }

    fn wheel(&mut self, _: Point, delta: i32, _: &Ctx) -> Effect {
        let Some(b) = self.layout() else { return Effect::none() };
        let to = (self.scroll - delta as f64 / 120.0 * 48.0).clamp(0.0, b.max_scroll());
        if to == self.scroll {
            return Effect::none();
        }
        self.scroll = to;
        Effect::redraw()
    }

    fn has_focus(&self) -> bool {
        self.focused
    }

    fn blur(&mut self) -> Effect {
        self.focused = false;
        Effect::redraw()
    }

    fn blink(&mut self) -> bool {
        self.blink_on = !self.blink_on;
        self.focused
    }

    fn char(&mut self, c: char, _: &Ctx) -> Effect {
        let s = match c {
            '\r' => "\n".to_owned(),
            '\t' => "\t".to_owned(), // AcceptsTab
            c if c.is_control() => return Effect::none(),
            c => c.to_string(),
        };
        // une espace ou une fin de ligne termine le mot : la saisie suivante s'annule à part
        let typing = !s.chars().all(char::is_whitespace);
        let e = self.edit_with(true, |e| e.insert_raw(&s));
        if !typing {
            self.typing = false;
        }
        e
    }

    fn key(&mut self, vk: u16, ctrl: bool, shift: bool, _: &Ctx) -> Option<Effect> {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        let k = VIRTUAL_KEY(vk);
        Some(match k {
            VK_BACK => self.edit_with(false, |e| e.backspace(ctrl)),
            VK_DELETE if shift => self.cut(),
            VK_DELETE => self.edit_with(false, |e| e.delete(ctrl)),
            VK_LEFT => self.edit_with(false, |e| e.left(shift, ctrl)),
            VK_RIGHT => self.edit_with(false, |e| e.right(shift, ctrl)),
            VK_HOME => self.edit_with(false, |e| e.home(shift, ctrl)),
            VK_END => self.edit_with(false, |e| e.end(shift, ctrl)),
            VK_UP | VK_DOWN => {
                let to = self.layout().map(|b| b.vertical(self.edit.caret, if k == VK_UP { -1 } else { 1 }));
                match to {
                    Some(i) => self.edit_with(false, |e| e.move_to(i, shift)),
                    None => Effect::none(),
                }
            }
            _ if ctrl && vk == b'A' as u16 => self.edit_with(false, Edit::select_all),
            _ if ctrl && (vk == b'C' as u16 || k == VK_INSERT) => {
                let t = self.edit.selected_text();
                if !t.is_empty() {
                    hub_sys::clipboard::set_text(&t.replace('\n', "\r\n"));
                }
                Effect::none()
            }
            _ if ctrl && vk == b'X' as u16 => self.cut(),
            _ if (ctrl && vk == b'V' as u16) || (shift && k == VK_INSERT) => match hub_sys::clipboard::get_text() {
                Some(t) => self.edit_with(false, |e| e.insert(&t)),
                None => Effect::none(),
            },
            _ if ctrl && vk == b'Z' as u16 => match self.undo.pop() {
                Some((t, c)) => {
                    let before = self.edit.text.clone();
                    self.redo.push((before.clone(), self.edit.caret));
                    (self.edit.text, self.edit.anchor, self.typing) = (t, None, false);
                    self.edit.move_to(c, false);
                    self.changed(&before)
                }
                None => Effect::none(),
            },
            _ if ctrl && vk == b'Y' as u16 => match self.redo.pop() {
                Some((t, c)) => {
                    let before = self.edit.text.clone();
                    self.undo.push((before.clone(), self.edit.caret));
                    (self.edit.text, self.edit.anchor, self.typing) = (t, None, false);
                    self.edit.move_to(c, false);
                    self.changed(&before)
                }
                None => Effect::none(),
            },
            _ => return None,
        })
    }
}

#[cfg(test)]
mod persistence_tests {
    use super::*;
    #[test]
    fn notes_wait_for_matching_saved_version() {
        let mut note = Notes { dirty: true, ..Default::default() };
        note.edit.text = "nouvelle".into();
        let mut w = WidgetInstance { options: note.pause().unwrap(), ..Default::default() };
        assert!(note.dirty);
        note.edit.text = "plus récente".into();
        note.saved(&w);
        assert!(note.dirty);
        w.options = note.save().unwrap();
        note.saved(&w);
        assert!(note.save().is_none());
    }
}
