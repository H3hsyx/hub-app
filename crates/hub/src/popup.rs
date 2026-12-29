//! Petite fenêtre « Minuteur terminé » en bas à droite (`TimerDonePopup`) : toujours au-dessus, ne prend pas le clavier,
//! fermée par « OK » ou seule après 30 s. Elle a son propre appareil graphique (le hub peut être fermé).

use hub_core::primitives::{rect, Point, Rect};
use hub_render::surface::Surface;
use hub_render::Gpu;
use std::cell::RefCell;
use windows::core::{w, Result};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

struct Popup {
    hwnd: HWND,
    gpu: Gpu,
    surface: Surface,
    size: (f64, f64),
    scale: f32,
    hover: bool,
}

thread_local! {
    static POPUP: RefCell<Option<Popup>> = const { RefCell::new(None) };
}

const TEXT: &str = "⏰  Minuteur terminé";

/// Taille de la fenêtre, bouton « OK », place du texte.
type Layout = ((f64, f64), Rect, (f64, f64));

fn layout() -> Result<Layout> {
    let s = hub_render::dialog::style(16.0, 400, hub_core::color::Color::WHITE);
    let (tw, th) = hub_render::text::measure(TEXT, &s)?;
    let bh = 7.0 + hub_render::dialog::line_height(13.0) + 7.0;
    let row = th.max(bh);
    let size = (1.0 + 18.0 + tw + 16.0 + 70.0 + 18.0 + 1.0, 1.0 + 14.0 + row + 14.0 + 1.0);
    let ok = rect(19.0 + tw + 16.0, 15.0 + (row - bh) / 2.0, 70.0, bh);
    Ok((size, ok, (19.0, 15.0 + (row - th) / 2.0)))
}

fn draw(p: &Popup) -> Result<()> {
    let ((w, h), ok, text_at) = layout()?;
    p.surface.frame(&p.gpu, |dc| {
        // SAFETY: dessin pendant la trame.
        unsafe {
            dc.Clear(Some(&hub_render::glass::rgba(255, 0x20, 0x20, 0x26)));
            dc.DrawRectangle(
                &hub_render::glass::rf(rect(0.5, 0.5, w - 1.0, h - 1.0)),
                &hub_render::glass::solid(dc, hub_render::glass::rgba(255, 0x3F, 0xA9, 0xF5))?,
                1.0,
                None,
            );
            if p.hover {
                dc.FillRoundedRectangle(
                    &hub_render::glass::rounded(ok, 7.0),
                    &hub_render::glass::solid(dc, hub_render::glass::rgba(255, 0x24, 0x24, 0x2A))?,
                );
            }
        }
        hub_render::text::draw_text(
            &p.gpu,
            TEXT,
            &hub_render::dialog::style(16.0, 400, hub_core::color::Color::WHITE),
            text_at.0,
            text_at.1,
            None,
        )?;
        let s = hub_render::dialog::style(13.0, 400, if p.hover { hub_core::color::Color::WHITE } else { hub_render::ui::FLAT_TEXT });
        let (tw, th) = hub_render::text::measure("OK", &s)?;
        hub_render::text::draw_text(&p.gpu, "OK", &s, ok.x + (ok.width - tw) / 2.0, ok.y + (ok.height - th) / 2.0, None)
    })
}

fn close() {
    if let Some(p) = POPUP.with(|c| c.borrow_mut().take()) {
        // SAFETY: fenêtre créée par `show`.
        unsafe {
            let _ = DestroyWindow(p.hwnd);
        }
    }
}

extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let dip = |p: &Popup| Point {
        x: (lparam.0 & 0xFFFF) as i16 as f64 / p.scale as f64,
        y: ((lparam.0 >> 16) & 0xFFFF) as i16 as f64 / p.scale as f64,
    };
    match msg {
        WM_MOUSEMOVE => {
            POPUP.with(|c| {
                if let Some(p) = c.borrow_mut().as_mut() {
                    let on = layout().is_ok_and(|(_, ok, _)| ok.contains(dip(p)));
                    if on != p.hover {
                        p.hover = on;
                        let _ = draw(p);
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let hit = POPUP.with(|c| c.borrow().as_ref().is_some_and(|p| layout().is_ok_and(|(_, ok, _)| ok.contains(dip(p)))));
            if hit {
                close();
            }
            LRESULT(0)
        }
        WM_TIMER => {
            close();
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize), // ne vole pas le clavier (jeu, frappe en cours)
        // SAFETY: traitement par défaut de Windows.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Affiche la fenêtre (une seule à la fois).
pub fn show() -> Result<()> {
    close();
    let scale = hub_sys::native::system_scale() as f32;
    let ((w, h), _, _) = layout()?;
    let (pw, ph) = ((w * scale as f64).ceil() as i32, (h * scale as f64).ceil() as i32);
    let mut work = RECT::default();
    // SAFETY: zone de travail de l'écran principal, classe et fenêtre créées ici.
    let hwnd = unsafe {
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&mut work as *mut RECT).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: w!("HubTimerPopup"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&class);
        let margin = (16.0 * scale) as i32;
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            w!("HubTimerPopup"),
            w!("Minuteur terminé"),
            WS_POPUP,
            work.right - pw - margin,
            work.bottom - ph - margin,
            pw,
            ph,
            None,
            None,
            Some(instance.into()),
            None,
        )?
    };
    let gpu = Gpu::new(false)?;
    let surface = Surface::new(&gpu, hwnd, pw as u32, ph as u32, scale)?;
    let p = Popup { hwnd, gpu, surface, size: (w, h), scale, hover: false };
    draw(&p)?;
    let _ = p.size;
    // SAFETY: affichage sans activation, fermeture automatique après 30 s.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(Some(hwnd), 1, 30_000, None);
    }
    POPUP.with(|c| *c.borrow_mut() = Some(p));
    Ok(())
}
