//! Fenêtre « Ajouter » (`WidgetPicker`) : recherche sans accents, un clic ou Entrée ajoute, Échap ou ✕ ferme.
//! Fenêtre à part (comme la boîte de dialogue WPF), au-dessus du hub, centrée sur lui, déplaçable par son en-tête.

use hub_core::catalog::{self, WidgetType};
use hub_core::primitives::{Point, Rect};
use hub_core::search::matches;
use hub_render::dialog::{close_button, header, Picker};
use hub_render::dialog::{edit_hit, edit_scroll};
use hub_render::navigation::{search_area, SEARCH_PAD};
use hub_render::surface::Surface;
use hub_render::Gpu;
use windows::core::{w, Result};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetFocus, VK_BACK, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::*;

pub enum Action {
    None,
    Redraw,
    Close,
    Add(&'static WidgetType),
}

pub struct PickerDialog {
    pub hwnd: HWND,
    surface: Option<Surface>,
    scale: f32,
    query: String,
    offset: (f64, f64),
    selected: Option<usize>,
    caret: usize,
    pub caret_on: bool,
    pub blink_timer: usize,
    hover: Option<usize>,
    close_hover: bool,
    scroll: usize,
    size_px: (u32, u32),
}

fn rows(query: &str) -> Vec<&'static WidgetType> {
    let group = hub_render::navigation::category;
    let mut items: Vec<_> = catalog::addable().filter(|t| matches(t.name, query) || matches(group(t.id).1, query)).collect();
    items.sort_by_key(|t| (!matches(t.name, query), group(t.id).0));
    items
}

impl PickerDialog {
    pub fn open(owner: HWND, wndproc: WNDPROC, monitor: Rect, scale: f32) -> Result<Self> {
        // SAFETY: classe et fenêtre de la boîte de dialogue, détenue par la fenêtre du hub.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = WNDCLASSW {
                lpfnWndProc: wndproc,
                hInstance: instance.into(),
                lpszClassName: w!("HubDialog"),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            };
            RegisterClassW(&class); // déjà inscrite à la deuxième ouverture : sans effet
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
                w!("HubDialog"),
                w!("Ajouter"),
                WS_POPUP,
                monitor.x as i32,
                monitor.y as i32,
                1,
                1,
                Some(owner),
                None,
                Some(instance.into()),
                None,
            )?
        };
        // SAFETY: minuterie de clignotement de la barre de saisie (durée réglée dans Windows).
        let blink_timer = unsafe { SetTimer(Some(hwnd), 1, windows::Win32::UI::WindowsAndMessaging::GetCaretBlinkTime().max(200), None) };
        let scale = scale.min(((monitor.height - 16.) / 562.).max(0.1) as f32).min(((monitor.width - 16.) / 652.).max(0.1) as f32);
        let d = PickerDialog {
            hwnd,
            surface: None,
            scale,
            query: String::new(),
            offset: (0., 0.),
            selected: None,
            caret: 0,
            caret_on: true,
            blink_timer,
            hover: None,
            close_hover: false,
            scroll: 0,
            size_px: (0, 0),
        };
        let all: Vec<_> = rows("").iter().map(|t| (t.icon, t.name)).collect();
        let size = d.view(&all).glass_size();
        // centrée sur le hub (WindowStartupLocation.CenterOwner)
        let (w, h) = ((652. * scale as f64).ceil(), (size.height * scale as f64).ceil());
        let (x, y) = (monitor.x + (monitor.width - w) / 2.0, monitor.y + (monitor.height - h) / 2.0);
        // SAFETY: placement de la fenêtre créée ci-dessus.
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x as i32, y as i32, w as i32, h as i32, SWP_NOACTIVATE);
        }
        Ok(d)
    }

    fn view<'a>(&'a self, list: &'a [(&'a str, &'a str)]) -> Picker<'a> {
        Picker {
            query: &self.query,
            caret: self.caret_on.then_some(self.caret),
            rows: list,
            hover: self.selected.or(self.hover).or_else(|| (!self.query.trim().is_empty() && !list.is_empty()).then_some(self.scroll)),
            scroll: self.scroll,
            close_hover: self.close_hover,
        }
    }

    pub fn draw(&mut self, gpu: &Gpu) -> Result<()> {
        let found = rows(&self.query);
        let list: Vec<(&str, &str)> = found.iter().map(|t| (t.icon, t.name)).collect();
        let view = self.view(&list);
        let size = view.glass_size();
        let px = ((652. * self.scale as f64).ceil() as u32, (size.height.max(258.) * self.scale as f64).ceil() as u32);
        if self.surface.is_none() || px != self.size_px {
            // la fenêtre suit son contenu (SizeToContent) : même coin haut gauche
            self.surface = None;
            // SAFETY: redimensionne la fenêtre de la boîte de dialogue.
            unsafe {
                let _ = SetWindowPos(self.hwnd, None, 0, 0, px.0 as i32, px.1 as i32, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            self.surface = Some(Surface::new(gpu, self.hwnd, px.0, px.1, self.scale)?);
            self.size_px = px;
        }
        self.offset = edit_scroll(search_area(), &self.query, self.caret, self.offset, SEARCH_PAD)?;
        let view = self.view(&list);
        self.surface.as_ref().expect("créée ci-dessus").frame(gpu, |dc| {
            // SAFETY: fond transparent autour des coins arrondis.
            unsafe { dc.Clear(Some(&windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F::default())) };
            view.draw_glass(gpu, self.offset)?;
            if let Some(item) = found.get(view.hover.unwrap_or(self.scroll)) {
                hub_render::navigation::preview(gpu, item, &crate::widgets::now())?;
            }
            Ok(())
        })
    }

    pub fn show(&self) {
        // SAFETY: affichage et clavier pour la boîte de dialogue.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(Some(self.hwnd));
        }
    }

    fn dip(&self, lparam: LPARAM) -> Point {
        let s = self.scale as f64;
        Point { x: (lparam.0 & 0xFFFF) as i16 as f64 / s, y: ((lparam.0 >> 16) & 0xFFFF) as i16 as f64 / s }
    }

    fn size(&self) -> hub_core::Size {
        hub_core::Size { width: 338., height: self.size_px.1 as f64 / self.scale as f64 }
    }

    /// Message reçu par la fenêtre ; `None` : traitement par défaut de Windows.
    pub fn handle(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<Action> {
        let found = rows(&self.query);
        let list: Vec<(&str, &str)> = found.iter().map(|t| (t.icon, t.name)).collect();
        Some(match msg {
            WM_TIMER => {
                self.caret_on = !self.caret_on;
                Action::Redraw
            }
            WM_CHAR => {
                let ch = char::from_u32(wparam.0 as u32).filter(|c| !c.is_control());
                let Some(ch) = ch else { return Some(Action::None) };
                let at = self.query.char_indices().nth(self.caret).map_or(self.query.len(), |(i, _)| i);
                self.query.insert(at, ch);
                self.caret += 1;
                self.after_edit()
            }
            WM_KEYDOWN => match wparam.0 as u16 {
                k if k == VK_ESCAPE.0 && !self.query.is_empty() => {
                    self.query.clear();
                    self.caret = 0;
                    self.after_edit()
                }
                k if k == VK_ESCAPE.0 => Action::Close,
                k if k == VK_RETURN.0 => {
                    found.get(self.selected.or(self.hover).unwrap_or(self.scroll)).map_or(Action::None, |t| Action::Add(t))
                }
                k if (k == VK_UP.0 || k == VK_DOWN.0) && !found.is_empty() => {
                    let i = if k == VK_DOWN.0 {
                        self.selected
                            .or(self.hover)
                            .map_or(if self.query.is_empty() { self.scroll } else { (self.scroll + 1) % found.len() }, |i| {
                                (i + 1) % found.len()
                            })
                    } else {
                        self.selected.map_or(found.len() - 1, |i| (i + found.len() - 1) % found.len())
                    };
                    let visible = self.view(&list).glass_list().visible();
                    self.scroll = self.scroll.min(i).max((i + 1).saturating_sub(visible));
                    self.close_hover = false;
                    self.selected = Some(i);
                    Action::Redraw
                }
                k if k == VK_BACK.0 && self.caret > 0 => {
                    self.caret -= 1;
                    self.remove_at(self.caret);
                    self.after_edit()
                }
                k if k == VK_DELETE.0 && self.caret < self.query.chars().count() => {
                    self.remove_at(self.caret);
                    self.after_edit()
                }
                k if k == VK_LEFT.0 => self.move_caret(self.caret.saturating_sub(1)),
                k if k == VK_RIGHT.0 => self.move_caret((self.caret + 1).min(self.query.chars().count())),
                k if k == VK_HOME.0 => self.move_caret(0),
                k if k == VK_END.0 => self.move_caret(self.query.chars().count()),
                _ => Action::None,
            },
            WM_MOUSEMOVE => {
                let p = self.dip(lparam);
                let (hover, close) = (self.view(&list).glass_list().row_at(p), close_button(self.size()).contains(p));
                if self.selected.is_none() && (hover, close) == (self.hover, self.close_hover) {
                    Action::None
                } else {
                    self.selected = None;
                    (self.hover, self.close_hover) = (hover, close);
                    Action::Redraw
                }
            }
            WM_LBUTTONDOWN => {
                let p = self.dip(lparam);
                if close_button(self.size()).contains(p) {
                    Action::Close
                } else if found.is_empty() && self.view(&list).clear_search_rect().contains(p) {
                    self.query.clear();
                    self.caret = 0;
                    self.after_edit()
                } else if Picker::glass_search().contains(p) {
                    let index = edit_hit(search_area(), &self.query, p, self.offset, SEARCH_PAD).unwrap_or(self.caret);
                    self.move_caret(index)
                } else if let Some(i) = self.view(&list).glass_list().row_at(p) {
                    Action::Add(found[i]) // un clic ajoute, sans bouton « OK »
                } else if header(self.size()).contains(p) {
                    // déplacer la fenêtre par son en-tête (DragMove)
                    // SAFETY: déplacement natif de la fenêtre.
                    unsafe {
                        let _ = ReleaseCapture();
                        SendMessageW(self.hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0)));
                    }
                    Action::None
                } else {
                    Action::None
                }
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let max = self.view(&list).glass_list().max_scroll();
                // trois lignes par cran (défilement logique de WPF)
                let next = (self.scroll as i32 - delta.signum() * 3).clamp(0, max as i32) as usize;
                if next == self.scroll {
                    Action::None
                } else {
                    self.scroll = next;
                    self.selected = None;
                    self.hover = None;
                    Action::Redraw
                }
            }
            WM_CLOSE => Action::Close,
            _ => return None,
        })
    }

    fn remove_at(&mut self, index: usize) {
        if let Some((i, _)) = self.query.char_indices().nth(index) {
            self.query.remove(i);
        }
    }

    fn move_caret(&mut self, to: usize) -> Action {
        self.caret = to;
        self.caret_on = true;
        Action::Redraw
    }

    fn after_edit(&mut self) -> Action {
        self.scroll = 0;
        self.selected = None;
        self.hover = None;
        self.caret_on = true;
        Action::Redraw
    }

    pub fn destroy(self) {
        // SAFETY: fermeture de la fenêtre créée par open.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), self.blink_timer);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_by_category_and_name() {
        assert_eq!(rows("meteo").iter().map(|w| w.id).collect::<Vec<_>>(), ["clockweather", "weather"]);
        assert!(rows("productivite").iter().any(|w| w.id == "notes"));
        assert!(rows("multimedia").iter().any(|w| w.id == "spotify"));
        assert_eq!(rows("discord")[0].id, "discord");
        assert!(rows("multimedia").iter().any(|w| w.id == "discord"));
        assert_eq!(rows("systeme")[0].id, "system");
        assert!(rows("zzzzz").is_empty());
    }
}
