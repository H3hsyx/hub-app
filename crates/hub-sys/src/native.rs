//! Petites fonctions Windows (`Native.cs`) : écrans, curseur, barre des tâches, plein écran, mémoire, DPI.

use crate::{from_wide, reg};
use hub_core::primitives::{rect, Point, Rect};
use std::path::PathBuf;
use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::Shell::{
    FOLDERID_Programs, FOLDERID_Startup, SHAppBarMessage, SHGetKnownFolderPath, SHQueryUserNotificationState, ABM_GETTASKBARPOS, APPBARDATA,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowRect, SM_CXSCREEN, SM_CYSCREEN,
};

fn to_rect(r: RECT) -> Rect {
    rect(r.left as f64, r.top as f64, (r.right - r.left) as f64, (r.bottom - r.top) as f64)
}

pub fn cursor_position() -> Option<Point> {
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: écrit dans une variable locale.
    (unsafe { GetCursorPos(&mut p) } != 0).then_some(Point { x: p.x as f64, y: p.y as f64 })
}

fn monitor_info(h: *mut core::ffi::c_void) -> Option<MONITORINFO> {
    // SAFETY: structure initialisée avec sa taille, comme l'exige GetMonitorInfoW.
    unsafe {
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        (GetMonitorInfoW(h, &mut info) != 0).then_some(info)
    }
}

/// Écran contenant ce point (pixels physiques) ; écran principal si introuvable.
pub fn monitor_at(p: Point) -> Rect {
    let pt = POINT { x: p.x as i32, y: p.y as i32 };
    // SAFETY: appel sans pointeur.
    match monitor_info(unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY) }) {
        Some(i) => to_rect(i.rcMonitor),
        // SAFETY: appels sans pointeur.
        None => unsafe { rect(0.0, 0.0, GetSystemMetrics(SM_CXSCREEN) as f64, GetSystemMetrics(SM_CYSCREEN) as f64) },
    }
}

pub fn monitor_at_cursor() -> Rect {
    monitor_at(cursor_position().unwrap_or_default())
}

/// Rectangle de la barre des tâches, en pixels physiques.
pub fn taskbar_rect() -> Option<Rect> {
    // SAFETY: structure initialisée avec sa taille.
    unsafe {
        let mut data: APPBARDATA = std::mem::zeroed();
        data.cbSize = std::mem::size_of::<APPBARDATA>() as u32;
        (SHAppBarMessage(ABM_GETTASKBARPOS, &mut data) != 0).then(|| to_rect(data.rc))
    }
}

/// Fenêtre au premier plan : son rectangle, celui de son écran (pixels physiques) et sa classe.
pub fn foreground_window() -> Option<(Rect, Rect, String)> {
    // SAFETY: handle renvoyé par Windows, tampons locaux de taille connue.
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut r: RECT = std::mem::zeroed();
        if hwnd.is_null() || GetWindowRect(hwnd, &mut r) == 0 {
            return None;
        }
        let m = monitor_info(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST))?;
        let mut cls = [0u16; 256];
        GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32);
        Some((to_rect(r), to_rect(m.rcMonitor), from_wide(&cls)))
    }
}

/// Une fenêtre (hors bureau) couvre tout l'écran : plein écran (vidéo, jeu sans bordure).
pub fn is_fullscreen(window: Rect, monitor: Rect, class_name: &str) -> bool {
    !matches!(class_name, "Progman" | "WorkerW" | "Shell_TrayWnd")
        && window.left() <= monitor.left()
        && window.top() <= monitor.top()
        && window.right() >= monitor.right()
        && window.bottom() >= monitor.bottom()
}

/// Rend au système la mémoire inutilisée (après fermeture du hub).
pub fn trim_working_set() {
    // SAFETY: pseudo-handle du processus courant.
    unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}

/// État « ne pas déranger » de Windows (5 = accepte les notifications) ; 5 si inconnu.
pub fn notification_state() -> i32 {
    let mut state = 0;
    // SAFETY: écrit un entier local.
    if unsafe { SHQueryUserNotificationState(&mut state) } == 0 {
        state
    } else {
        5
    }
}

/// Zoom de Windows (1.0 à 100 %, 1.25 à 125 %).
pub fn system_scale() -> f64 {
    // SAFETY: appel sans pointeur.
    unsafe { GetDpiForSystem() as f64 / 96.0 }
}

/// Le bouton Widgets de Windows 11 occupe le coin gauche quand il est activé : le bouton du hub se place après.
pub fn widgets_button_width() -> f64 {
    let on = reg::get_dword(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "TaskbarDa").is_none_or(|v| v == 1);
    if on {
        160.0
    } else {
        8.0
    }
}

fn known_folder(id: &windows_sys::core::GUID) -> Option<PathBuf> {
    let mut p: windows_sys::core::PWSTR = std::ptr::null_mut();
    // SAFETY: Windows alloue le chemin, libéré avec CoTaskMemFree après copie.
    unsafe {
        let ok = SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut p) == 0;
        let path = ok.then(|| {
            let len = (0..).take_while(|&i| *p.add(i) != 0).count();
            PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(p, len)))
        });
        windows_sys::Win32::System::Com::CoTaskMemFree(p as _);
        path
    }
}

pub fn startup_folder() -> Option<PathBuf> {
    known_folder(&FOLDERID_Startup)
}

pub fn programs_folder() -> Option<PathBuf> {
    known_folder(&FOLDERID_Programs)
}
