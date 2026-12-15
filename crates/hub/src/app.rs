//! L'application résidente : boucle de messages unique, raccourci, geste, ouverture / fermeture du hub.
//! Ports de `App.xaml.cs`, `HubWindow.cs` (ouverture, fermeture, aperçu du geste) et `GestureController.cs`.
//!
//! Hub fermé : aucune fenêtre affichée, aucune image dessinée, aucune minuterie de dessin ; la boucle de messages
//! attend (GetMessage). Pendant une animation seulement, une image par rafraîchissement de l'écran.

use crate::view::{self, Button, CardView};
use crate::Config;
use hub_core::gesture::{is_surface, preview_progress, GestureRecognizer, GestureResult};
use hub_core::motion::{appear, parallax, Easing, Tween};
use hub_core::primitives::{size, Point, Rect, Size, Vector};
use hub_core::theme::GlassTheme;
use hub_core::{HubLayout, LayoutStore};
use hub_render::background::{draw_background, levels};
use hub_render::capture::capture_screen;
use hub_render::glass::{create_backdrop, Backdrop};
use hub_render::surface::Surface;
use hub_render::Gpu;
use hub_sys::mouse_hook::{replay, root_class_at, HookButton, MouseHook};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::core::{w, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, SetFocus, UnregisterHotKey, HOT_KEY_MODIFIERS, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_GESTURE_PRESS: u32 = WM_APP + 1;
const WM_GESTURE_RELEASE: u32 = WM_APP + 2;
const HOTKEY_ID: i32 = 1;
/// Appareil graphique gardé après la fermeture : réouverture rapide, puis rendu (~90 Mo de pilote).
const GPU_GRACE: Duration = Duration::from_secs(30);
const OPEN_BLUR_MS: f64 = 240.0;

/// Ce que le fil du crochet souris transmet au fil principal.
struct GestureEvent {
    button: HookButton,
    press_at: Point,
    at: Point,
    opens: bool,
}

#[derive(Default)]
struct HookState {
    pending: Option<(GestureRecognizer, Point)>,
}

struct Preview {
    origin: Point,
    scale: f64,
    moved: bool,
    timer: usize,
}

/// Ce qui n'existe que pendant que le hub (ou l'aperçu du geste) est à l'écran.
struct Screen {
    monitor: Rect,
    scale: f32,
    viewport: Size,
    /// capture gardée sur la carte graphique ; la copie processeur n'est faite que le temps de préparer le verre
    capture: windows::Win32::Graphics::Direct2D::ID2D1Bitmap1,
    surface: Surface,
    shown: bool,
}

pub struct App {
    config: Config,
    hwnd: HWND,
    store: LayoutStore,
    layout: HubLayout,
    theme: GlassTheme,
    gpu: Option<Gpu>,
    gpu_pending: Option<JoinHandle<Result<Gpu>>>,
    gpu_idle_since: Option<Instant>,
    screen: Option<Screen>,
    backdrop: Option<Backdrop>,
    cards: Vec<CardView>,
    open: Arc<AtomicBool>,
    anim: Option<(Instant, f64, bool)>, // début, fin (ms), animation du fond
    parallax: Vector,
    preview: Option<Preview>,
    hook: Option<MouseHook>,
    hook_state: Arc<Mutex<HookState>>,
    grace_timer: usize,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn tick() -> i32 {
    // SAFETY: appel sans pointeur.
    unsafe { GetTickCount() as i32 }
}

fn dpi_scale(p: Point) -> f32 {
    let (mut x, mut y) = (96u32, 96u32);
    // SAFETY: lecture du DPI de l'écran contenant ce point.
    unsafe {
        let m = MonitorFromPoint(POINT { x: p.x as i32, y: p.y as i32 }, MONITOR_DEFAULTTOPRIMARY);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x as f32 / 96.0
}

pub fn run(config: Config) -> Result<()> {
    // SAFETY: classe et fenêtre du hub, créées cachées ; le fil principal garde la boucle de messages.
    let hwnd = unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: w!("HubWindow"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
            w!("HubWindow"),
            w!("Hub"),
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
    let mut store = LayoutStore::new(&config.layout_path);
    let layout = store.load();
    let theme = GlassTheme::from_settings(&layout.settings);
    let mut app = App {
        config,
        hwnd,
        store,
        layout,
        theme,
        gpu: None,
        gpu_pending: None,
        gpu_idle_since: None,
        screen: None,
        backdrop: None,
        cards: Vec::new(),
        open: Arc::new(AtomicBool::new(false)),
        anim: None,
        parallax: Vector::default(),
        preview: None,
        hook: None,
        hook_state: Arc::new(Mutex::new(HookState::default())),
        grace_timer: 0,
    };
    app.register_hotkey();
    app.start_hook();
    if app.config.touches_system {
        app.first_run();
    }
    hub_sys::native::trim_working_set(); // après le démarrage : rien à garder tant que le hub n'est pas ouvert
    APP.with(|a| *a.borrow_mut() = Some(app));

    let mut msg = MSG::default();
    loop {
        let animating = with_app(|a| a.anim.is_some()).unwrap_or(false);
        // SAFETY: boucle de messages standard du fil principal.
        unsafe {
            if animating {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        return Ok(());
                    }
                    dispatch(&msg);
                }
                guarded(|a| a.frame());
            } else {
                if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    return Ok(());
                }
                dispatch(&msg);
            }
        }
    }
}

/// Une erreur imprévue ne doit pas tuer l'app résidente : on la note et on ferme le hub (comme le C#).
fn guarded(f: impl FnOnce(&mut App) -> Result<()>) {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| with_app(f)));
    let failed = match outcome {
        Ok(Some(Err(e))) => Some(e.to_string()),
        Err(_) => Some("panique".into()),
        _ => None,
    };
    if let Some(e) = failed {
        with_app(|a| {
            crate::log_error(a.config.layout_path.parent().unwrap_or(std::path::Path::new(".")), &e);
            a.close();
        });
    }
}

fn dispatch(msg: &MSG) {
    if msg.hwnd.is_invalid() {
        let m = *msg;
        guarded(move |a| a.on_thread_message(&m));
    } else {
        // SAFETY: distribution standard vers la procédure de fenêtre.
        unsafe {
            let _ = TranslateMessage(msg);
            DispatchMessageW(msg);
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let point = || Point { x: (lparam.0 & 0xFFFF) as i16 as f64, y: ((lparam.0 >> 16) & 0xFFFF) as i16 as f64 };
    let handled = match msg {
        WM_KEYDOWN if wparam.0 as u16 == VK_ESCAPE.0 => {
            guarded(|a| {
                a.close();
                Ok(())
            });
            true
        }
        WM_LBUTTONDOWN => {
            let p = point();
            guarded(move |a| a.on_click(p));
            true
        }
        WM_MOUSEMOVE => {
            let p = point();
            guarded(move |a| a.on_mouse_move(p));
            true
        }
        // Alt+F4 ferme le hub, pas l'application
        WM_CLOSE => {
            guarded(|a| {
                a.close();
                Ok(())
            });
            true
        }
        _ => false,
    };
    if handled {
        LRESULT(0)
    } else {
        // SAFETY: traitement par défaut.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

impl App {
    /// Notifications Windows ; premier lancement : démarrage avec Windows et message d'accueil (version en un seul .exe).
    fn first_run(&mut self) {
        hub_sys::toast::register();
        if self.layout.settings.first_run_done {
            return;
        }
        hub_sys::autostart::set(true);
        self.layout.settings.first_run_done = true;
        let _ = self.store.try_save(&self.layout); // échec (disque plein, fichier verrouillé) : on garde en mémoire
        crate::message(
            "Bienvenue dans Hub",
            "Hub est lancé et démarrera avec Windows.\n\n\
             Pour l'ouvrir : Win+Alt+H, ou maintiens le clic du milieu (la molette) sur le bureau et glisse vite à gauche puis à droite. \
             (Un bouton dans la barre des tâches peut être ajouté dans les réglages.)\n\n\
             Ensuite : + pour ajouter des widgets, clic droit sur un widget pour ses réglages. \
             Le démarrage automatique se coupe dans les réglages du hub.",
        );
    }

    fn register_hotkey(&self) {
        let text = self.config.hotkey_override.unwrap_or(&self.layout.settings.open_hotkey);
        // SAFETY: raccourci global du fil principal (WM_HOTKEY arrive dans sa file).
        unsafe {
            let _ = UnregisterHotKey(None, HOTKEY_ID);
            if let Some((mods, vk)) = hub_sys::hotkey::parse(text) {
                let _ = RegisterHotKey(None, HOTKEY_ID, HOT_KEY_MODIFIERS(mods | hub_sys::hotkey::MOD_NOREPEAT), vk);
            }
        }
    }

    /// Crochet souris : le clic est retenu sur le bureau ou la barre des tâches le temps de reconnaître le geste.
    fn start_hook(&mut self) {
        // SAFETY: identifiant du fil principal, destinataire des messages du crochet.
        let main = unsafe { GetCurrentThreadId() };
        let post = move |id: u32, e: GestureEvent| {
            let raw = Box::into_raw(Box::new(e));
            // SAFETY: le fil principal reprend la boîte (Box::from_raw) en traitant le message.
            unsafe {
                if PostThreadMessageW(main, id, WPARAM(0), LPARAM(raw as isize)).is_err() {
                    drop(Box::from_raw(raw));
                }
            }
        };
        let (state, open) = (self.hook_state.clone(), self.open.clone());
        let pressed = move |button: HookButton, p: Point| -> bool {
            let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
            s.pending = None;
            if open.load(Ordering::Relaxed) || !is_surface(&root_class_at(p)) {
                return false; // ailleurs : rien ne change
            }
            let mut r = GestureRecognizer::new(hub_sys::native::system_scale());
            r.press(p, tick());
            s.pending = Some((r, p));
            post(WM_GESTURE_PRESS, GestureEvent { button, press_at: p, at: p, opens: false });
            true
        };
        let state = self.hook_state.clone();
        let released = move |button: HookButton, p: Point| -> bool {
            let Some((mut r, press_at)) = state.lock().unwrap_or_else(|e| e.into_inner()).pending.take() else { return false };
            let opens = r.release(p, tick(), button == HookButton::Right) == GestureResult::Gesture;
            // hors du crochet : Windows retire un crochet qui met trop de temps à répondre
            post(WM_GESTURE_RELEASE, GestureEvent { button, press_at, at: p, opens });
            true
        };
        let button = HookButton::from_setting(&self.layout.settings.gesture_button);
        self.hook = Some(MouseHook::new(button, Box::new(pressed), Box::new(released)));
    }

    fn on_thread_message(&mut self, msg: &MSG) -> Result<()> {
        match msg.message {
            WM_HOTKEY if msg.wParam.0 as i32 == HOTKEY_ID => self.toggle(),
            WM_GESTURE_PRESS | WM_GESTURE_RELEASE => {
                // SAFETY: boîte créée par le fil du crochet pour ce message.
                let e = unsafe { Box::from_raw(msg.lParam.0 as *mut GestureEvent) };
                if msg.message == WM_GESTURE_PRESS {
                    self.on_gesture_press(&e);
                    Ok(())
                } else {
                    self.on_gesture_release(&e)
                }
            }
            WM_TIMER => self.on_timer(msg.wParam.0),
            _ => Ok(()),
        }
    }

    // ---------------- appareil graphique ----------------

    /// Démarre la création de l'appareil graphique sans attendre (dès l'appui du geste).
    fn warm_gpu(&mut self) {
        if self.gpu.is_none() && self.gpu_pending.is_none() {
            self.gpu_pending = Some(Gpu::new_in_background(false));
        }
    }

    fn gpu(&mut self) -> Result<&Gpu> {
        if self.gpu.is_none() {
            let gpu = match self.gpu_pending.take() {
                Some(p) => p.join().unwrap_or_else(|_| Gpu::new(false))?,
                None => Gpu::new(false)?,
            };
            self.gpu = Some(gpu);
        }
        self.gpu_idle_since = None;
        Ok(self.gpu.as_ref().expect("appareil graphique créé ci-dessus"))
    }

    // ---------------- écran : capture + surface ----------------

    fn ensure_screen(&mut self, monitor: Rect) -> Result<()> {
        if self.screen.is_some() {
            return Ok(());
        }
        let Some(image) = capture_screen(monitor) else { return Ok(()) }; // bureau sécurisé : rien à montrer
        let scale = dpi_scale(Point { x: monitor.x + monitor.width / 2.0, y: monitor.y + monitor.height / 2.0 });
        let advanced = self.layout.settings.advanced_graphics;
        let glass = self.layout.widgets.iter().any(|w| w.style.liquid_glass.unwrap_or(true));
        let hwnd = self.hwnd;
        let gpu = self.gpu()?;
        let capture = gpu.bitmap(&image)?;
        // le verre se prépare sur la capture complète ; la copie processeur est ensuite libérée
        let backdrop = if advanced && glass { Some(create_backdrop(gpu, &image, scale as f64)?) } else { None };
        drop(image);
        let surface = Surface::new(gpu, hwnd, monitor.width as u32, monitor.height as u32, scale)?;
        self.backdrop = backdrop;
        let viewport = size(monitor.width / scale as f64, monitor.height / scale as f64);
        self.screen = Some(Screen { monitor, scale, viewport, capture, surface, shown: false });
        Ok(())
    }

    fn show_window(&mut self, activate: bool) {
        let Some(s) = self.screen.as_mut() else { return };
        // SAFETY: fenêtre du hub, placée en pixels physiques sur son écran.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                s.monitor.x as i32,
                s.monitor.y as i32,
                s.monitor.width as i32,
                s.monitor.height as i32,
                if activate { SWP_SHOWWINDOW } else { SWP_SHOWWINDOW | SWP_NOACTIVATE },
            );
            if activate {
                let _ = SetForegroundWindow(self.hwnd);
                let _ = SetFocus(Some(self.hwnd));
            }
        }
        s.shown = true;
    }

    fn hide_and_release(&mut self) {
        // SAFETY: masque la fenêtre du hub.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.cards.clear();
        self.screen = None; // libère la capture et la surface
        self.backdrop = None;
        self.anim = None;
        if let Some(g) = &self.gpu {
            g.clear_caches();
        }
        self.gpu_idle_since = Some(Instant::now());
        // SAFETY: minuterie du fil principal pour rendre l'appareil graphique après le délai de grâce.
        unsafe {
            if self.grace_timer != 0 {
                let _ = KillTimer(None, self.grace_timer);
            }
            self.grace_timer = SetTimer(None, 0, GPU_GRACE.as_millis() as u32 + 100, None);
        }
        hub_sys::native::trim_working_set(); // hub fermé : on rend la mémoire au système
    }

    // ---------------- ouverture / fermeture ----------------

    fn toggle(&mut self) -> Result<()> {
        if self.open.load(Ordering::Relaxed) {
            self.close();
            Ok(())
        } else {
            self.open_hub(None, true)
        }
    }

    /// `monitor` : écran déjà capturé par l'aperçu du geste (même écran, même capture) ; sinon l'écran sous la souris.
    fn open_hub(&mut self, monitor: Option<Rect>, animate: bool) -> Result<()> {
        if self.open.load(Ordering::Relaxed) {
            return Ok(());
        }
        self.cancel_preview_timer();
        let monitor = monitor.unwrap_or_else(hub_sys::native::monitor_at_cursor);
        self.ensure_screen(monitor)?;
        let Some(s) = self.screen.as_ref() else { return Ok(()) };
        let (viewport, scale) = (s.viewport, s.scale);
        let gpu = self.gpu.as_ref().expect("créé par ensure_screen");
        self.cards = view::build_cards(gpu, &self.layout, viewport, scale, self.backdrop.as_ref(), &self.theme)?;
        let animate = animate && !self.theme.reduce_motion;
        let end = if animate { self.cards.iter().map(|c| c.delay + 380.0).fold(OPEN_BLUR_MS, f64::max) } else { 0.0 };
        self.anim = animate.then(|| (Instant::now(), end, true));
        self.parallax = Vector::default();
        self.open.store(true, Ordering::Relaxed);
        self.frame()?;
        self.show_window(true);
        Ok(())
    }

    pub fn close(&mut self) {
        self.cancel_preview_timer();
        if !self.open.swap(false, Ordering::Relaxed) && self.screen.is_none() {
            return;
        }
        self.hide_and_release();
    }

    // ---------------- dessin ----------------

    fn frame(&mut self) -> Result<()> {
        let Some(s) = self.screen.as_ref() else {
            self.anim = None;
            return Ok(());
        };
        let Some(gpu) = self.gpu.as_ref() else { return Ok(()) };
        let open = self.open.load(Ordering::Relaxed);
        let now = self.anim.map_or(f64::MAX, |(start, _, _)| start.elapsed().as_secs_f64() * 1000.0);
        let (blur, dim) = levels(&self.layout.settings, 1.0);
        let animate_bg = self.anim.is_some_and(|(_, _, bg)| bg);
        let eased =
            |target: f64| if animate_bg { Tween::new(0.0, target, 0.0, OPEN_BLUR_MS, Easing::Quadratic).value(now) } else { target };
        let (viewport, cards, parallax) = (s.viewport, &self.cards, self.parallax);
        s.surface.frame(gpu, |dc| {
            draw_background(gpu, &s.capture, viewport.width as f32, viewport.height as f32, eased(blur), eased(dim))?;
            if open {
                for c in cards {
                    let (opacity, dy, sc) = if now == f64::MAX { (1.0, 0.0, 1.0) } else { appear(now, c.delay, 1.0) };
                    view::draw_card_view(dc, c, sc, Vector { x: parallax.x, y: parallax.y + dy }, opacity);
                }
                view::draw_buttons(gpu, viewport)?;
            }
            Ok(())
        })?;
        if let Some((_, end, _)) = self.anim {
            if now >= end {
                self.anim = None;
                gpu.clear_caches(); // l'image finale est affichée : les images intermédiaires du flou ne servent plus
            }
        }
        Ok(())
    }

    // ---------------- souris dans le hub ----------------

    fn to_dip(&self, p: Point) -> Point {
        let scale = self.screen.as_ref().map_or(1.0, |s| s.scale as f64);
        Point { x: p.x / scale, y: p.y / scale }
    }

    fn on_click(&mut self, p: Point) -> Result<()> {
        if !self.open.load(Ordering::Relaxed) {
            return Ok(());
        }
        let p = self.to_dip(p);
        let Some(viewport) = self.screen.as_ref().map(|s| s.viewport) else { return Ok(()) };
        if let Some((_, button, _)) = view::buttons(viewport).into_iter().find(|(r, _, _)| r.contains(p)) {
            if button == Button::Close {
                self.close();
            }
            // shortcut: édition, ajout, modèles et réglages arrivent dans la suite de la phase 4
            return Ok(());
        }
        // un clic sur un widget ne ferme pas le hub ; dans le vide, si
        if !self.cards.iter().any(|c| c.rect.contains(p)) {
            self.close();
        }
        Ok(())
    }

    fn on_mouse_move(&mut self, p: Point) -> Result<()> {
        // parallaxe très légère : hub ouvert, effets avancés et animations permises
        if !self.open.load(Ordering::Relaxed) || self.theme.reduce_motion || !self.layout.settings.advanced_graphics {
            return Ok(());
        }
        let p = self.to_dip(p);
        let Some(viewport) = self.screen.as_ref().map(|s| s.viewport) else { return Ok(()) };
        let next = parallax(p, viewport, 3.0);
        if next != self.parallax {
            self.parallax = next;
            if self.anim.is_none() {
                self.frame()?;
            }
        }
        Ok(())
    }

    // ---------------- geste ----------------

    fn on_gesture_press(&mut self, e: &GestureEvent) {
        self.warm_gpu(); // pendant le glissé : l'appareil graphique est prêt au relâchement
        if e.button == HookButton::Middle && !self.open.load(Ordering::Relaxed) {
            // SAFETY: minuterie du fil principal, à la cadence de rendu, seulement pendant l'appui.
            let timer = unsafe { SetTimer(None, 0, 16, None) };
            self.preview = Some(Preview { origin: e.press_at, scale: hub_sys::native::system_scale(), moved: false, timer });
        }
    }

    fn cancel_preview_timer(&mut self) {
        if let Some(p) = self.preview.take() {
            // SAFETY: minuterie créée par on_gesture_press.
            unsafe {
                let _ = KillTimer(None, p.timer);
            }
        }
    }

    fn on_gesture_release(&mut self, e: &GestureEvent) -> Result<()> {
        let preview = self.preview.as_ref().map(|p| (p.moved, p.scale));
        self.cancel_preview_timer();
        if self.open.load(Ordering::Relaxed) {
            return Ok(());
        }
        if e.opens {
            // même écran et même capture quand le geste a déjà affiché le fond
            let monitor = self.screen.as_ref().map(|s| s.monitor).unwrap_or_else(|| hub_sys::native::monitor_at(e.press_at));
            return self.open_hub(Some(monitor), e.button != HookButton::Middle);
        }
        if self.screen.is_some() {
            self.hide_and_release();
        }
        let replay_click = match (e.button, preview) {
            (HookButton::Middle, Some((moved, scale))) => !moved && preview_progress(e.press_at, e.at, scale) == 0.0,
            (HookButton::Middle, None) => true,
            (HookButton::Right, _) => true,
        };
        if replay_click {
            replay(e.button, e.press_at, e.at);
        }
        Ok(())
    }

    /// Aperçu pendant l'appui du clic du milieu : le fond se floute et s'assombrit à mesure du glissé.
    fn preview_tick(&mut self) -> Result<()> {
        let Some(p) = self.preview.as_ref() else { return Ok(()) };
        let (origin, scale) = (p.origin, p.scale);
        let Some(cursor) = hub_sys::native::cursor_position() else { return Ok(()) };
        let progress = preview_progress(origin, cursor, scale);
        if let Some(p) = self.preview.as_mut() {
            p.moved |= progress > 0.0;
        }
        let (blur, dim) = levels(&self.layout.settings, progress);
        if progress <= 0.0 || (blur <= 0.0 && dim <= 0.0) {
            if self.screen.as_ref().is_some_and(|s| s.shown) {
                // SAFETY: masque la fenêtre ; la capture est gardée pour la suite du geste.
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                if let Some(s) = self.screen.as_mut() {
                    s.shown = false;
                }
            }
            return Ok(());
        }
        self.ensure_screen(hub_sys::native::monitor_at(origin))?;
        let Some(s) = self.screen.as_ref() else { return Ok(()) };
        let gpu = self.gpu.as_ref().expect("créé par ensure_screen");
        s.surface.frame(gpu, |_| draw_background(gpu, &s.capture, s.viewport.width as f32, s.viewport.height as f32, blur, dim))?;
        if !s.shown {
            self.show_window(false);
        }
        Ok(())
    }

    fn on_timer(&mut self, id: usize) -> Result<()> {
        if self.preview.as_ref().is_some_and(|p| p.timer == id) {
            return self.preview_tick();
        }
        if id == self.grace_timer {
            // SAFETY: minuterie créée par hide_and_release.
            unsafe {
                let _ = KillTimer(None, id);
            }
            self.grace_timer = 0;
            if !self.open.load(Ordering::Relaxed) && self.gpu_idle_since.is_some_and(|t| t.elapsed() >= GPU_GRACE) {
                self.gpu = None; // libération complète (Drop de Gpu)
                hub_sys::native::trim_working_set();
            }
        }
        Ok(())
    }
}
