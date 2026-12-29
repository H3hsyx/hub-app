//! Crochet souris global bas niveau (`MouseHook.cs`). Seuls l'appui et le relâchement du bouton du geste sont examinés ;
//! tout le reste repart directement à Windows.
//!
//! Le crochet vit sur son propre fil avec sa boucle de messages : Windows fait attendre chaque événement souris du système
//! sur ce fil, il ne doit donc jamais être bloqué par l'interface. Les fonctions `pressed`/`released` sont appelées sur ce fil.

use crate::from_wide;
use hub_core::primitives::Point;
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetAncestor, GetClassNameW, GetMessageW, GetSystemMetrics, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, WindowFromPoint, GA_ROOT, HHOOK, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WH_MOUSE_LL, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_QUIT, WM_RBUTTONDOWN,
    WM_RBUTTONUP,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookButton {
    Right = 0,
    Middle = 1,
}

impl HookButton {
    /// Réglage `GestureButton` du profil (« Middle » par défaut, « Right » sinon).
    pub fn from_setting(s: &str) -> Self {
        if s.eq_ignore_ascii_case("Right") {
            HookButton::Right
        } else {
            HookButton::Middle
        }
    }
}

/// Renvoie true pour RETENIR l'événement (il n'atteint pas Windows). Point en pixels physiques.
pub type Handler = Box<dyn Fn(HookButton, Point) -> bool + Send>;

struct State {
    pressed: Handler,
    released: Handler,
    button: Arc<AtomicU8>,
    hook: HHOOK,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static HELD: Cell<Option<HookButton>> = const { Cell::new(None) };
}

pub struct MouseHook {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
    button: Arc<AtomicU8>,
    installed: bool,
}

impl MouseHook {
    pub fn new(button: HookButton, pressed: Handler, released: Handler) -> Self {
        let shared = Arc::new(AtomicU8::new(button as u8));
        let for_thread = shared.clone();
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("Hub mouse hook".into())
            .spawn(move || {
                // SAFETY: crochet installé et retiré sur ce même fil ; la boucle de messages le fait vivre.
                unsafe {
                    let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(hook_proc), GetModuleHandleW(std::ptr::null()), 0);
                    STATE.with(|s| *s.borrow_mut() = Some(State { pressed, released, button: for_thread, hook }));
                    let _ = tx.send((GetCurrentThreadId(), !hook.is_null()));
                    let mut msg: MSG = std::mem::zeroed();
                    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    if !hook.is_null() {
                        UnhookWindowsHookEx(hook);
                    }
                    STATE.with(|s| s.borrow_mut().take());
                }
            })
            .expect("fil du crochet souris");
        let (thread_id, installed) = rx.recv().unwrap_or((0, false));
        MouseHook { thread_id, thread: Some(thread), button: shared, installed }
    }

    pub fn installed(&self) -> bool {
        self.installed
    }

    pub fn set_button(&self, b: HookButton) {
        self.button.store(b as u8, Ordering::Relaxed);
    }
}

impl Drop for MouseHook {
    fn drop(&mut self) {
        if self.thread_id != 0 {
            // SAFETY: message posté au fil du crochet, qui le retire et se termine.
            unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let mut hook: HHOOK = std::ptr::null_mut();
    // une panique ne peut pas traverser Windows : elle fermerait l'app. On laisse alors passer le clic.
    let swallow = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        STATE.with(|s| {
            let s = s.borrow();
            let Some(st) = s.as_ref() else { return false };
            hook = st.hook;
            if code < 0 {
                return false;
            }
            let held = HELD.with(Cell::get);
            let button = held.unwrap_or(if st.button.load(Ordering::Relaxed) == 0 { HookButton::Right } else { HookButton::Middle });
            let (down, up) = match button {
                HookButton::Right => (WM_RBUTTONDOWN, WM_RBUTTONUP),
                HookButton::Middle => (WM_MBUTTONDOWN, WM_MBUTTONUP),
            };
            let msg = wparam as u32;
            // les mouvements (l'immense majorité) repartent tout de suite, sans rien décoder
            if msg != down && msg != up {
                return false;
            }
            // SAFETY: pour WH_MOUSE_LL, lparam pointe vers un MSLLHOOKSTRUCT valide pendant l'appel.
            let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
            // nos propres clics rejoués sont marqués « injectés » : on les laisse passer, sinon boucle infinie
            if info.flags & LLMHF_INJECTED != 0 {
                return false;
            }
            let p = Point { x: info.pt.x as f64, y: info.pt.y as f64 };
            if msg == down && (st.pressed)(button, p) {
                HELD.with(|h| h.set(Some(button)));
                return true;
            }
            if msg == up && held.is_some() {
                HELD.with(|h| h.set(None));
                return (st.released)(button, p);
            }
            false
        })
    }))
    .unwrap_or(false);
    if swallow {
        1
    } else {
        // SAFETY: transmet l'événement au crochet suivant, comme l'exige Windows.
        unsafe { CallNextHookEx(hook, code, wparam, lparam) }
    }
}

/// Rejoue un clic : appui à `down_at`, relâchement à `up_at` (pixels physiques). À appeler hors du crochet.
pub fn replay(button: HookButton, down_at: Point, up_at: Point) {
    let (down, up) = match button {
        HookButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        HookButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
    };
    let inputs = [mouse(down_at, MOUSEEVENTF_MOVE), mouse(down_at, down), mouse(up_at, MOUSEEVENTF_MOVE), mouse(up_at, up)];
    // SAFETY: tableau d'INPUT initialisés, taille correcte.
    unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
}

fn mouse(p: Point, flags: u32) -> INPUT {
    // coordonnées absolues normalisées 0-65535 sur l'écran virtuel (tous les écrans)
    // SAFETY: appels sans pointeur.
    let (vx, vy, vw, vh) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN) as f64,
            GetSystemMetrics(SM_YVIRTUALSCREEN) as f64,
            (GetSystemMetrics(SM_CXVIRTUALSCREEN) - 1).max(1) as f64,
            (GetSystemMetrics(SM_CYVIRTUALSCREEN) - 1).max(1) as f64,
        )
    };
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: ((p.x - vx) * 65535.0 / vw).round() as i32,
                dy: ((p.y - vy) * 65535.0 / vh).round() as i32,
                mouseData: 0,
                dwFlags: flags | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Classe de la fenêtre racine sous le point (pixels physiques).
pub fn root_class_at(p: Point) -> String {
    // SAFETY: handles renvoyés par Windows, tampon local.
    unsafe {
        let hwnd = WindowFromPoint(POINT { x: p.x as i32, y: p.y as i32 });
        if hwnd.is_null() {
            return String::new();
        }
        let root = GetAncestor(hwnd, GA_ROOT);
        let mut buf = [0u16; 256];
        GetClassNameW(if root.is_null() { hwnd } else { root }, buf.as_mut_ptr(), buf.len() as i32);
        from_wide(&buf)
    }
}
