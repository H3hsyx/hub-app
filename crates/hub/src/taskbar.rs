//! Petit bouton posé sur la barre des tâches (`TaskbarButton.cs`), en option : carré bleu de 24 dans une fenêtre de 32,
//! juste après le bouton Widgets de Windows 11. Windows n'a pas d'API pour un vrai bouton : c'est une fenêtre outil
//! toujours au-dessus, cachée pendant une vidéo ou un jeu en plein écran.
//!
//! L'image est dessinée une fois puis confiée à Windows (fenêtre « layered ») : aucun appareil graphique n'est gardé.

use hub_core::primitives::{Point, Rect};
use hub_render::{Gpu, Image};
use windows::core::{w, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const SIZE: f64 = 32.0;
/// Vérification toutes les 2 s (plein écran, barre déplacée, bouton passé derrière).
pub const KEEP_ALIVE_MS: u32 = 2000;

pub struct TaskbarButton {
    pub hwnd: HWND,
    shown: bool,
    timer: usize,
    scale: f32,
}

/// Le carré bleu : bordure blanche translucide de 1,5, coins 7, centré dans 32 × 32.
fn picture(scale: f32) -> Result<Image> {
    let px = (SIZE * scale as f64).ceil() as u32;
    // rendu logiciel (WARP) : quelques millisecondes, puis plus rien n'est gardé en mémoire graphique
    let gpu = Gpu::new(true)?;
    let bitmap = gpu.render_bitmap(px, px, scale, |_| hub_render::chrome::draw_taskbar_button(&gpu))?;
    gpu.read(&bitmap)
}

fn taskbar_scale(bar: Rect) -> f32 {
    let (mut x, mut y) = (96u32, 96u32);
    // SAFETY: lecture du DPI de l'écran de la barre des tâches.
    unsafe {
        let m =
            MonitorFromPoint(POINT { x: (bar.x + bar.width / 2.0) as i32, y: (bar.y + bar.height / 2.0) as i32 }, MONITOR_DEFAULTTOPRIMARY);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x as f32 / 96.0
}

impl TaskbarButton {
    pub fn new(wndproc: WNDPROC) -> Result<Self> {
        // SAFETY: classe et fenêtre du bouton, créées cachées.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = WNDCLASSW {
                lpfnWndProc: wndproc,
                hInstance: instance.into(),
                lpszClassName: w!("HubTaskbarButton"),
                hCursor: LoadCursorW(None, IDC_HAND)?,
                ..Default::default()
            };
            RegisterClassW(&class);
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                w!("HubTaskbarButton"),
                w!("Ouvrir le hub"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance.into()),
                None,
            )?
        };
        Ok(TaskbarButton { hwnd, shown: false, timer: 0, scale: 0.0 })
    }

    /// Place sur la barre : après le bouton Widgets (s'il est affiché) et le décalage choisi, centré en hauteur.
    fn place(&mut self, offset_x: f64) -> Result<()> {
        let Some(bar) = hub_sys::native::taskbar_rect() else { return Ok(()) };
        let scale = taskbar_scale(bar);
        let s = scale as f64;
        let x = (bar.x / s + hub_sys::native::widgets_button_width() + offset_x) * s;
        let y = (bar.y / s + (bar.height / s - SIZE) / 2.0) * s;
        if scale != self.scale {
            self.scale = scale;
            self.paint(Point { x, y })?;
        }
        let px = (SIZE * s).ceil() as i32;
        // SAFETY: déplacement de la fenêtre du bouton, remise au premier plan.
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x as i32, y as i32, px, px, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        Ok(())
    }

    /// Image du bouton confiée à Windows (alpha prémultiplié).
    fn paint(&self, at: Point) -> Result<()> {
        let img = picture(self.scale)?;
        let (w, h) = (img.width as i32, img.height as i32);
        // SAFETY: section DIB de la taille de l'image, remplie puis transmise à UpdateLayeredWindow, enfin libérée.
        unsafe {
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let dib = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            std::ptr::copy_nonoverlapping(img.pixels.as_ptr(), bits as *mut u8, img.pixels.len());
            let old = SelectObject(mem, dib.into());
            let blend =
                BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let _ = UpdateLayeredWindow(
                self.hwnd,
                Some(screen),
                Some(&POINT { x: at.x as i32, y: at.y as i32 }),
                Some(&SIZE { cx: w, cy: h }),
                Some(mem),
                Some(&POINT { x: 0, y: 0 }),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            SelectObject(mem, old);
            let _ = DeleteObject(dib.into());
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
        }
        Ok(())
    }

    pub fn show(&mut self, offset_x: f64) -> Result<()> {
        self.place(offset_x)?;
        if !self.shown {
            self.shown = true;
            // SAFETY: minuterie de la fenêtre du bouton.
            self.timer = unsafe { SetTimer(Some(self.hwnd), 1, KEEP_ALIVE_MS, None) };
        }
        Ok(())
    }

    /// Bouton désactivé dans les réglages : plus rien ne tourne pour lui.
    pub fn hide(&mut self) {
        // SAFETY: fenêtre et minuterie du bouton.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            if self.timer != 0 {
                let _ = KillTimer(Some(self.hwnd), self.timer);
            }
        }
        self.timer = 0;
        self.shown = false;
    }

    /// Vidéo ou jeu en plein écran : Windows cache la barre, on cache le bouton aussi ; sinon il revient au premier plan.
    pub fn keep_alive(&mut self, hub_open: bool, offset_x: f64) -> Result<()> {
        if hub_open || !self.shown {
            return Ok(());
        }
        let full = hub_sys::native::foreground_window().is_some_and(|(r, m, class)| hub_sys::native::is_fullscreen(r, m, &class));
        if full {
            // SAFETY: masque la fenêtre du bouton (il réapparaîtra à la vérification suivante).
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            return Ok(());
        }
        self.place(offset_x)
    }

    /// Explorateur redémarré (message « TaskbarCreated ») : le bouton se replace.
    pub fn taskbar_created(&mut self, offset_x: f64) -> Result<()> {
        if self.shown {
            self.place(offset_x)?;
        }
        Ok(())
    }
}

/// Message envoyé par Windows quand la barre des tâches est recréée.
pub fn taskbar_created_message() -> u32 {
    // SAFETY: inscription d'un nom de message système.
    unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }
}
