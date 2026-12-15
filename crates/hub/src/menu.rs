//! Menu du clic droit d'une carte (`WidgetHost.ContextMenu`) : Réglages, Dupliquer, Mettre devant, Retirer.
//! Petite fenêtre posée à la souris ; se ferme au choix, avec Échap, ou dès qu'on clique ailleurs.

use hub_core::primitives::Point;
use hub_render::dialog::Menu;
use hub_render::surface::Surface;
use hub_render::Gpu;
use windows::core::{w, Result};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Menu d'une carte.
pub const CARD_ITEMS: &[(&str, bool)] = &[("Réglages", false), ("Dupliquer", false), ("Mettre devant", false), ("Retirer", true)];
/// Menu du bouton de la barre des tâches (`TaskbarButton`).
pub const TASKBAR_ITEMS: &[(&str, bool)] = &[("Réglages du hub…", false), ("Quitter", false)];

pub enum Action {
    None,
    Redraw,
    Close,
    /// entrée choisie (son rang)
    Chosen(usize),
}

pub struct MenuWindow {
    pub hwnd: HWND,
    surface: Surface,
    scale: f32,
    hover: Option<usize>,
    /// carte visée (vide pour le menu du bouton de la barre des tâches)
    pub target: String,
    items: &'static [(&'static str, bool)],
}

impl MenuWindow {
    pub fn open(
        owner: HWND,
        wndproc: WNDPROC,
        at_px: Point,
        scale: f32,
        target: String,
        items: &'static [(&'static str, bool)],
        gpu: &Gpu,
    ) -> Result<Self> {
        let size = Menu { items, hover: None }.size();
        let (w, h) = ((size.width * scale as f64).ceil() as u32, (size.height * scale as f64).ceil() as u32);
        // SAFETY: classe et fenêtre du menu, détenue par la fenêtre du hub, posée à la souris.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = WNDCLASSW {
                lpfnWndProc: wndproc,
                hInstance: instance.into(),
                lpszClassName: w!("HubMenu"),
                hCursor: LoadCursorW(None, IDC_HAND)?, // Cursor="Hand" sur les entrées du menu
                ..Default::default()
            };
            RegisterClassW(&class);
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
                w!("HubMenu"),
                w!("Menu"),
                WS_POPUP,
                at_px.x as i32,
                at_px.y as i32,
                w as i32,
                h as i32,
                Some(owner),
                None,
                Some(instance.into()),
                None,
            )?
        };
        let m = MenuWindow { hwnd, surface: Surface::new(gpu, hwnd, w, h, scale)?, scale, hover: None, target, items };
        m.draw(gpu)?;
        // SAFETY: affichage et clavier pour le menu.
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(hwnd));
        }
        Ok(m)
    }

    pub fn draw(&self, gpu: &Gpu) -> Result<()> {
        let menu = Menu { items: self.items, hover: self.hover };
        self.surface.frame(gpu, |dc| {
            // SAFETY: fond transparent autour des coins arrondis.
            unsafe { dc.Clear(Some(&windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F::default())) };
            menu.draw(gpu)
        })
    }

    pub fn handle(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<Action> {
        let p = || {
            let s = self.scale as f64;
            Point { x: (lparam.0 & 0xFFFF) as i16 as f64 / s, y: ((lparam.0 >> 16) & 0xFFFF) as i16 as f64 / s }
        };
        Some(match msg {
            WM_MOUSEMOVE => {
                let hover = Menu { items: self.items, hover: None }.item_at(p());
                if hover == self.hover {
                    Action::None
                } else {
                    self.hover = hover;
                    Action::Redraw
                }
            }
            WM_LBUTTONUP => match (Menu { items: self.items, hover: None }).item_at(p()) {
                Some(i) => Action::Chosen(i),
                None => Action::None,
            },
            WM_KEYDOWN if wparam.0 as u16 == VK_ESCAPE.0 => Action::Close,
            // clic ailleurs : le menu perd la main et se ferme
            WM_ACTIVATE if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE => Action::Close,
            _ => return None,
        })
    }

    pub fn destroy(self) {
        // SAFETY: fermeture de la fenêtre créée par open.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
