//! L'application résidente : boucle de messages unique, raccourci, geste, ouverture / fermeture du hub, mode édition.
//! Ports de `App.xaml.cs`, `HubWindow.cs`, `WidgetHost.cs` (souris, édition) et `GestureController.cs`.
//!
//! Hub fermé : aucune fenêtre affichée, aucune image dessinée, aucune minuterie de dessin ; la boucle de messages
//! attend (GetMessage). Pendant une animation seulement, une image par rafraîchissement de l'écran.

use crate::form_window::{Event, FormWindow};
use crate::menu::{self, MenuWindow, CARD_ITEMS, TASKBAR_ITEMS};
use crate::picker::{self, PickerDialog};
use crate::taskbar::TaskbarButton;
use crate::view::{self, Anim, Button, CardView, Painter};
use crate::Config;
use hub_core::geometry::{from_viewport, MIN_WIDGET_SIZE_DIP};
use hub_core::gesture::{is_surface, preview_progress, GestureRecognizer, GestureResult};
use hub_core::history::{LayoutHistory, LayoutSnapshot};
use hub_core::motion::{appear, parallax, timing, Easing, Tween};
use hub_core::primitives::{rect, size, Point, Rect, Size, Vector};
use hub_core::snapping::{overlaps, snap_with};
use hub_core::theme::{GlassTheme, WIDGET_GAP};
use hub_core::{HubLayout, LayoutStore};
use hub_render::background::{draw_background, levels};
use hub_render::capture::capture_screen;
use hub_render::chrome::{draw_edit_bar, draw_guides, edit_bar_layout, grip_rect, remove_button_rect, EditAction};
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
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, RegisterHotKey, ReleaseCapture, SetCapture, SetFocus, UnregisterHotKey, HOT_KEY_MODIFIERS, VK_CONTROL, VK_ESCAPE, VK_MENU,
    VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_GESTURE_PRESS: u32 = WM_APP + 1;
const WM_GESTURE_RELEASE: u32 = WM_APP + 2;
const WM_UPDATE_FOUND: u32 = WM_APP + 3;
const WM_UPDATE_DONE: u32 = WM_APP + 4;
const WM_ASK_UPDATE: u32 = WM_APP + 5;
/// « Non, plus tard » : la question revient à une ouverture du lendemain
const ASK_AGAIN: Duration = Duration::from_secs(20 * 3600);
const HOTKEY_ID: i32 = 1;
/// Appareil graphique gardé après la fermeture : réouverture rapide, puis rendu (~90 Mo de pilote).
const GPU_GRACE: Duration = Duration::from_secs(30);
const OPEN_BLUR_MS: f64 = 240.0;
const REFERENCE_VIEWPORT: Size = hub_core::geometry::REFERENCE_SIZE;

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

/// Carte saisie en mode édition : déplacement, ou redimensionnement par la poignée.
struct Drag {
    id: String,
    start: Point,
    start_rect: Rect,
    resize: bool,
}

pub struct App {
    config: Config,
    hwnd: HWND,
    store: LayoutStore,
    layout: HubLayout,
    theme: GlassTheme,
    history: LayoutHistory,
    gpu: Option<Gpu>,
    gpu_pending: Option<JoinHandle<Result<Gpu>>>,
    gpu_idle_since: Option<Instant>,
    screen: Option<Screen>,
    backdrop: Option<Backdrop>,
    cards: Vec<CardView>,
    open: Arc<AtomicBool>,
    anim: Option<(Instant, f64, bool)>, // ouverture : début, fin (ms), animation du fond
    t0: Instant,
    parallax: Vector,
    preview: Option<Preview>,
    hook: Option<MouseHook>,
    hook_state: Arc<Mutex<HookState>>,
    grace_timer: usize,
    main_thread: u32,
    update_timer: usize,
    pending_update: Option<hub_core::update::UpdateInfo>,
    next_ask: Option<Instant>,
    edit: bool,
    bar: Anim,
    bar_hover: Option<EditAction>,
    drag: Option<Drag>,
    guides: (Vec<f64>, Vec<f64>),
    /// boîte de dialogue ouverte : le hub ne réagit plus à la souris ni au clavier (fenêtre modale en C#)
    picker: Option<PickerDialog>,
    menu: Option<MenuWindow>,
    /// boîtes de dialogue à formulaire ouvertes, la dernière au-dessus (désinstaller s'ouvre sur les réglages)
    forms: Vec<(FormKind, FormWindow)>,
    /// bouton de la barre des tâches (option des réglages, caché par défaut)
    taskbar: Option<TaskbarButton>,
    taskbar_created: u32,
}

enum FormKind {
    /// téléchargement en cours ?
    Update {
        info: hub_core::update::UpdateInfo,
        busy: bool,
    },
    HubSettings,
    Uninstall,
    /// réglages d'une carte : appliqués en direct, l'instantané remet tout sur « Annuler »
    WidgetSettings {
        id: String,
        snapshot: hub_core::ops::WidgetSnapshot,
    },
    /// modèle essayé, et places d'avant pour « Annuler »
    Templates {
        selected: Option<usize>,
        before: Vec<hub_core::WidgetInstance>,
    },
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

fn key_down(vk: u16) -> bool {
    // SAFETY: lecture de l'état d'une touche.
    unsafe { GetKeyState(vk as i32) < 0 }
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
    let history = LayoutHistory::new(LayoutSnapshot::capture(&layout.widgets));
    let mut app = App {
        config,
        hwnd,
        store,
        layout,
        theme,
        history,
        gpu: None,
        gpu_pending: None,
        gpu_idle_since: None,
        screen: None,
        backdrop: None,
        cards: Vec::new(),
        open: Arc::new(AtomicBool::new(false)),
        anim: None,
        t0: Instant::now(),
        parallax: Vector::default(),
        preview: None,
        hook: None,
        hook_state: Arc::new(Mutex::new(HookState::default())),
        grace_timer: 0,
        // SAFETY: identifiant du fil principal (destinataire des résultats des fils de mise à jour).
        main_thread: unsafe { GetCurrentThreadId() },
        update_timer: 0,
        pending_update: None,
        next_ask: None,
        edit: false,
        bar: Anim::new(0.0),
        bar_hover: None,
        drag: None,
        guides: (Vec::new(), Vec::new()),
        picker: None,
        menu: None,
        forms: Vec::new(),
        taskbar: None,
        taskbar_created: crate::taskbar::taskbar_created_message(),
    };
    app.register_hotkey();
    app.start_hook();
    app.update_taskbar_button()?;
    if app.config.touches_system {
        app.first_run();
        // vérification discrète 15 s après le démarrage, puis une fois par jour
        // SAFETY: minuterie du fil principal.
        app.update_timer = unsafe { SetTimer(None, 0, 15_000, None) };
    }
    hub_sys::native::trim_working_set(); // après le démarrage : rien à garder tant que le hub n'est pas ouvert
    APP.with(|a| *a.borrow_mut() = Some(app));

    let mut msg = MSG::default();
    loop {
        let animating = with_app(|a| a.animating()).unwrap_or(false);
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

extern "system" fn taskbar_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let mut handled = false;
    guarded(|a| {
        handled = a.on_taskbar(msg)?;
        Ok(())
    });
    if handled {
        LRESULT(0)
    } else {
        // SAFETY: traitement par défaut.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let mut handled = false;
    guarded(|a| {
        handled = if a.menu.as_ref().is_some_and(|m| m.hwnd == hwnd) {
            a.on_menu(msg, wparam, lparam)?
        } else if let Some(i) = a.forms.iter().position(|(_, f)| f.hwnd == hwnd) {
            a.on_form(i, msg, wparam, lparam)?
        } else {
            a.on_picker(msg, wparam, lparam)?
        };
        Ok(())
    });
    if handled {
        LRESULT(0)
    } else {
        // SAFETY: traitement par défaut.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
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
    let point = Point { x: (lparam.0 & 0xFFFF) as i16 as f64, y: ((lparam.0 >> 16) & 0xFFFF) as i16 as f64 };
    let handled = match msg {
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            guarded(move |a| a.on_key(vk));
            true
        }
        WM_LBUTTONDOWN => {
            guarded(move |a| a.on_mouse_down(point));
            true
        }
        WM_MOUSEMOVE => {
            guarded(move |a| a.on_mouse_move(point));
            true
        }
        WM_LBUTTONUP => {
            guarded(move |a| a.on_mouse_up());
            true
        }
        WM_RBUTTONUP => {
            guarded(move |a| a.on_right_click(point));
            true
        }
        // curseurs : main sur les boutons, déplacer / redimensionner en mode édition
        WM_SETCURSOR if (lparam.0 & 0xFFFF) as u32 == HTCLIENT => with_app(|a| a.set_cursor()).unwrap_or(false),
        // résolution, zoom ou écran changés pendant que le hub est ouvert : il se refait sur l'écran actuel
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            guarded(|a| a.on_display_change());
            msg == WM_DPICHANGED
        }
        WM_CAPTURECHANGED => {
            guarded(|a| a.on_mouse_up());
            false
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
        self.save();
        crate::message(
            "Bienvenue dans Hub",
            "Hub est lancé et démarrera avec Windows.\n\n\
             Pour l'ouvrir : Win+Alt+H, ou maintiens le clic du milieu (la molette) sur le bureau et glisse vite à gauche puis à droite. \
             (Un bouton dans la barre des tâches peut être ajouté dans les réglages.)\n\n\
             Ensuite : + pour ajouter des widgets, clic droit sur un widget pour ses réglages. \
             Le démarrage automatique se coupe dans les réglages du hub.",
        );
    }

    /// Échec (disque plein, fichier verrouillé) : la disposition reste en mémoire.
    fn save(&mut self) {
        let _ = self.store.try_save(&self.layout);
    }

    fn now(&self) -> f64 {
        self.t0.elapsed().as_secs_f64() * 1000.0
    }

    /// Animations permises : réglage du hub (la préférence Windows sera ajoutée avec les réglages).
    fn animations(&self) -> bool {
        !self.theme.reduce_motion
    }

    fn animating(&mut self) -> bool {
        let now = self.now();
        let mut any = self.anim.is_some() | self.bar.active(now);
        for c in &mut self.cards {
            any |= c.animating(now) | c.removing;
        }
        any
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
            WM_UPDATE_FOUND => {
                // SAFETY: boîte créée par le fil de vérification pour ce message.
                let info = unsafe { Box::from_raw(msg.lParam.0 as *mut Option<hub_core::update::UpdateInfo>) };
                if let Some(info) = *info {
                    self.pending_update = Some(info); // sinon on garde la précédente (hors ligne)
                }
                Ok(())
            }
            WM_UPDATE_DONE => {
                // SAFETY: boîte créée par le fil d'installation pour ce message.
                let done = unsafe { Box::from_raw(msg.lParam.0 as *mut std::result::Result<(), &'static str>) };
                self.on_update_done(*done)
            }
            WM_ASK_UPDATE => self.maybe_ask_update(),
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

    fn painter(&self) -> Option<Painter<'_>> {
        let (s, gpu) = (self.screen.as_ref()?, self.gpu.as_ref()?);
        Some(Painter {
            gpu,
            viewport: s.viewport,
            scale: s.scale,
            backdrop: self.backdrop.as_ref(),
            theme: &self.theme,
            advanced: self.layout.settings.advanced_graphics,
        })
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
        let Some(cards) = self.painter().map(|p| p.cards(&self.layout)) else { return Ok(()) };
        self.cards = cards?;
        let animate = animate && self.animations();
        let end = if animate { self.cards.iter().map(|c| c.delay + 380.0).fold(OPEN_BLUR_MS, f64::max) } else { 0.0 };
        self.anim = animate.then(|| (Instant::now(), end, true));
        self.parallax = Vector::default();
        self.open.store(true, Ordering::Relaxed);
        self.frame()?;
        self.show_window(true);
        // après l'ouverture : la fenêtre « mise à jour ? » arrive sur le hub déjà affiché
        // SAFETY: message au fil principal, traité après celui-ci.
        unsafe {
            let _ = PostThreadMessageW(self.main_thread, WM_ASK_UPDATE, WPARAM(0), LPARAM(0));
        }
        Ok(())
    }

    pub fn close(&mut self) {
        self.cancel_preview_timer();
        if let Some(d) = self.picker.take() {
            d.destroy();
        }
        if let Some(m) = self.menu.take() {
            m.destroy();
        }
        while let Some((_, f)) = self.forms.pop() {
            f.destroy();
        }
        self.set_edit_mode(false);
        if !self.open.swap(false, Ordering::Relaxed) && self.screen.is_none() {
            return;
        }
        self.hide_and_release();
    }

    // ---------------- dessin ----------------

    fn frame(&mut self) -> Result<()> {
        let now = self.now();
        self.cards.retain_mut(|c| !c.removing || c.animating(now)); // carte retirée : partie une fois effacée
        let Some(p) = self.painter() else {
            self.anim = None;
            return Ok(());
        };
        let s = self.screen.as_ref().expect("vérifié par painter");
        let open = self.open.load(Ordering::Relaxed);
        let since_open = self.anim.map(|(start, _, _)| start.elapsed().as_secs_f64() * 1000.0);
        let (blur, dim) = levels(&self.layout.settings, 1.0);
        let animate_bg = self.anim.is_some_and(|(_, _, bg)| bg);
        let eased = |target: f64| match since_open {
            Some(t) if animate_bg => Tween::new(0.0, target, 0.0, OPEN_BLUR_MS, Easing::Quadratic).value(t),
            _ => target,
        };
        let (viewport, parallax, edit) = (s.viewport, self.parallax, self.edit);
        let (bar, enabled, hover) = (self.bar.value(now), [self.history.can_undo(), self.history.can_redo()], self.bar_hover);
        s.surface.frame(p.gpu, |_| {
            draw_background(p.gpu, &s.capture, viewport.width as f32, viewport.height as f32, eased(blur), eased(dim))?;
            if open {
                for c in &self.cards {
                    let base = c.scale.value(now);
                    let a = since_open.map_or((1.0, 0.0, 1.0), |t| {
                        let (o, dy, sc) = appear(t, c.delay, base);
                        (o, dy, sc / base) // le zoom d'édition est déjà dans la transformation de la carte
                    });
                    p.draw(c, now, a, parallax, edit)?;
                }
                draw_guides(p.gpu, viewport, &self.guides.0, &self.guides.1)?;
                view::draw_buttons(p.gpu, viewport)?;
                draw_edit_bar(p.gpu, viewport, bar, enabled, hover)?;
            }
            Ok(())
        })?;
        let finished = self.anim.is_some_and(|(_, end, _)| since_open.unwrap_or(f64::MAX) >= end);
        if finished {
            p.gpu.clear_caches(); // l'image finale est affichée : les images intermédiaires du flou ne servent plus
            self.anim = None;
        }
        Ok(())
    }

    /// Redessine tout de suite si aucune animation ne s'en charge déjà.
    fn redraw(&mut self) -> Result<()> {
        if self.animating() {
            Ok(())
        } else {
            self.frame()
        }
    }

    // ---------------- souris et clavier dans le hub ----------------

    fn to_dip(&self, p: Point) -> Point {
        let scale = self.screen.as_ref().map_or(1.0, |s| s.scale as f64);
        Point { x: p.x / scale, y: p.y / scale }
    }

    fn viewport(&self) -> Option<Size> {
        self.screen.as_ref().map(|s| s.viewport)
    }

    /// Point de l'écran ramené dans le repère de la carte (le zoom d'édition rapetisse la carte autour de son centre).
    fn in_card(&self, c: &CardView, p: Point) -> Point {
        let now = self.now();
        let s = c.scale.value(now);
        let (cx, cy) = (c.rect.x + c.rect.width / 2.0, c.rect.y + c.rect.height / 2.0);
        let (ox, oy) = (c.dx.value(now) + self.parallax.x, c.dy.value(now) + self.parallax.y);
        Point { x: cx + (p.x - cx - ox) / s, y: cy + (p.y - cy - oy) / s }
    }

    /// Carte sous la souris, la plus en avant d'abord.
    fn card_at(&self, p: Point) -> Option<usize> {
        (0..self.cards.len()).rev().find(|&i| {
            let c = &self.cards[i];
            !c.removing && c.rect.contains(self.in_card(c, p))
        })
    }

    /// Curseur selon ce qui est sous la souris (comme `Cursor` des éléments WPF) ; `false` : curseur normal.
    fn set_cursor(&self) -> bool {
        let Some(viewport) = self.viewport() else { return false };
        let mut pt = POINT::default();
        // SAFETY: position de la souris ramenée dans la fenêtre du hub.
        unsafe {
            if GetCursorPos(&mut pt).is_err() || !windows::Win32::Graphics::Gdi::ScreenToClient(self.hwnd, &mut pt).as_bool() {
                return false;
            }
        }
        let p = self.to_dip(Point { x: pt.x as f64, y: pt.y as f64 });
        let on_button = view::buttons(viewport).iter().any(|(r, _, _)| r.contains(p))
            || (self.edit && edit_bar_layout(viewport).is_ok_and(|(_, b)| b.iter().any(|(r, _, _)| r.contains(p))));
        let shape = if on_button {
            Some(IDC_HAND)
        } else if self.edit {
            // même ordre que le clic : de la carte la plus en avant à la plus en arrière, croix (qui dépasse) comprise
            self.cards.iter().rev().filter(|c| !c.removing).find_map(|c| {
                let local = self.in_card(c, p);
                if remove_button_rect(c.rect).contains(local) {
                    Some(IDC_HAND)
                } else if grip_rect(c.rect).contains(local) {
                    Some(IDC_SIZENWSE)
                } else {
                    c.rect.contains(local).then_some(IDC_SIZEALL)
                }
            })
        } else {
            None
        };
        let Some(shape) = shape else { return false };
        // SAFETY: curseur système partagé.
        unsafe {
            if let Ok(c) = LoadCursorW(None, shape) {
                SetCursor(Some(c));
            }
        }
        true
    }

    fn on_key(&mut self, vk: u16) -> Result<()> {
        if self.picker.is_some() || !self.forms.is_empty() {
            return Ok(());
        }
        let ctrl = key_down(VK_CONTROL.0);
        match vk {
            v if v == VK_ESCAPE.0 => {
                if self.edit {
                    self.set_edit_mode(false);
                    return self.redraw();
                }
                self.close();
            }
            0x45 if !ctrl => {
                self.set_edit_mode(!self.edit); // E
                return self.redraw();
            }
            0x5A if ctrl && key_down(VK_SHIFT.0) => return self.undo_redo(false), // Ctrl+Maj+Z
            0x5A if ctrl => return self.undo_redo(true),                          // Ctrl+Z
            0x59 if ctrl => return self.undo_redo(false),                         // Ctrl+Y
            _ => {}
        }
        Ok(())
    }

    fn on_mouse_down(&mut self, p: Point) -> Result<()> {
        if !self.open.load(Ordering::Relaxed) {
            return Ok(());
        }
        if let Some(d) = &self.picker {
            d.show(); // boîte de dialogue ouverte : elle reprend la main
            return Ok(());
        }
        if let Some((_, f)) = self.forms.last_mut() {
            f.show();
            return Ok(());
        }
        if let Some(m) = self.menu.take() {
            m.destroy(); // un clic ailleurs ferme le menu, sans rien faire d'autre
            return Ok(());
        }
        let p = self.to_dip(p);
        let Some(viewport) = self.viewport() else { return Ok(()) };
        if self.edit {
            if let Some((_, action, _)) = edit_bar_layout(viewport)?.1.into_iter().find(|(r, _, _)| r.contains(p)) {
                return match action {
                    EditAction::Undo => self.undo_redo(true),
                    EditAction::Redo => self.undo_redo(false),
                    EditAction::Done => {
                        self.set_edit_mode(false);
                        self.redraw()
                    }
                };
            }
        }
        if let Some((_, button, _)) = view::buttons(viewport).into_iter().find(|(r, _, _)| r.contains(p)) {
            match button {
                Button::Close => self.close(),
                Button::Edit => {
                    self.set_edit_mode(!self.edit);
                    return self.redraw();
                }
                Button::Add => return self.open_picker(),
                Button::Settings => return self.open_form(FormKind::HubSettings),
                Button::Templates => {
                    let before = self.layout.widgets.clone();
                    return self.open_form(FormKind::Templates { selected: None, before });
                }
            }
            return Ok(());
        }
        if self.edit {
            for i in (0..self.cards.len()).rev() {
                let c = &self.cards[i];
                if c.removing {
                    continue;
                }
                let local = self.in_card(c, p);
                if remove_button_rect(c.rect).contains(local) {
                    return self.remove(i);
                }
                let resize = grip_rect(c.rect).contains(local);
                if resize || c.rect.contains(local) {
                    self.drag = Some(Drag { id: c.id.clone(), start: p, start_rect: c.rect, resize });
                    // SAFETY: capture de la souris par la fenêtre du hub pendant le glisser.
                    unsafe {
                        SetCapture(self.hwnd);
                    }
                    return Ok(());
                }
            }
        }
        // un clic sur un widget ne ferme pas le hub ; dans le vide, si
        if self.card_at(p).is_none() {
            self.close();
        }
        Ok(())
    }

    fn on_mouse_move(&mut self, p: Point) -> Result<()> {
        if !self.open.load(Ordering::Relaxed) {
            return Ok(());
        }
        let p = self.to_dip(p);
        let Some(viewport) = self.viewport() else { return Ok(()) };
        if self.drag.is_some() {
            return self.drag_to(p, viewport);
        }
        let now = self.now();
        let animate = self.layout.settings.advanced_graphics && self.animations();
        // reflet sous la souris : la carte survolée s'éclaire (135 ms), les autres s'éteignent (220 ms)
        let hovered = self.card_at(p);
        for i in 0..self.cards.len() {
            let local = self.in_card(&self.cards[i], p);
            let c = &mut self.cards[i];
            let on = Some(i) == hovered && c.glass && self.layout.settings.advanced_graphics;
            if on {
                c.pointer = Point { x: local.x - c.rect.x, y: local.y - c.rect.y };
            }
            if c.highlight.target() != if on { 1.0 } else { 0.0 } {
                let (to, ms) = if on { (1.0, timing::HIGHLIGHT_IN_MS) } else { (0.0, timing::HIGHLIGHT_OUT_MS) };
                c.highlight.to(to, ms, Easing::Quadratic, now, animate);
            }
        }
        if self.edit {
            self.bar_hover = edit_bar_layout(viewport)?.1.into_iter().find(|(r, _, _)| r.contains(p)).map(|(_, a, _)| a);
        } else if animate {
            // parallaxe très légère : hors édition, effets avancés et animations permises
            self.parallax = parallax(p, viewport, 3.0);
        }
        self.redraw()
    }

    fn on_mouse_up(&mut self) -> Result<()> {
        let Some(drag) = self.drag.take() else { return Ok(()) };
        // SAFETY: fin de la capture de la souris.
        unsafe {
            let _ = ReleaseCapture();
        }
        self.guides = (Vec::new(), Vec::new());
        let Some(viewport) = self.viewport() else { return Ok(()) };
        let Some(i) = self.cards.iter().position(|c| c.id == drag.id) else { return Ok(()) };
        let Some(w) = self.layout.widgets.iter_mut().find(|w| w.id == drag.id) else { return Ok(()) };
        from_viewport(w, self.cards[i].rect, viewport);
        let placed = view::place(w, viewport); // ramène dans l'écran si glissé en partie dehors
        let w = w.clone();
        if let Some(p) = self.painter() {
            let bitmap = p.render(&w, placed)?;
            let c = &mut self.cards[i];
            c.rect = placed;
            c.bitmap = bitmap;
        }
        self.update_overlaps();
        self.commit();
        self.redraw()
    }

    /// Glisser une carte (ou sa poignée) : magnétisme et guides, sauf avec Alt ou si le magnétisme est coupé.
    fn drag_to(&mut self, p: Point, viewport: Size) -> Result<()> {
        let Some(d) = self.drag.as_ref() else { return Ok(()) };
        let (dx, dy) = (p.x - d.start.x, p.y - d.start.y);
        let s = d.start_rect;
        let proposed = if d.resize {
            rect(s.x, s.y, (s.width + dx).max(MIN_WIDGET_SIZE_DIP), (s.height + dy).max(MIN_WIDGET_SIZE_DIP))
        } else {
            rect(s.x + dx, s.y + dy, s.width, s.height)
        };
        let resize = d.resize;
        let id = d.id.clone();
        let r = if self.layout.settings.snap && !key_down(VK_MENU.0) {
            let others: Vec<Rect> = self.cards.iter().filter(|c| c.id != id && !c.removing).map(|c| c.rect).collect();
            let res = snap_with(proposed, &others, viewport, resize, WIDGET_GAP, WIDGET_GAP, 10.0);
            self.guides = (res.vertical_guides, res.horizontal_guides);
            let r = res.rect;
            if resize {
                rect(r.x, r.y, r.width.max(MIN_WIDGET_SIZE_DIP), r.height.max(MIN_WIDGET_SIZE_DIP))
            } else {
                r
            }
        } else {
            self.guides = (Vec::new(), Vec::new());
            proposed
        };
        // le verre suit la carte : il est redessiné à sa nouvelle place (comme UpdateGlassPlacement)
        let Some(w) = self.layout.widgets.iter().find(|w| w.id == id).cloned() else { return Ok(()) };
        let bitmap = match self.painter() {
            Some(p) => p.render(&w, r)?,
            None => return Ok(()),
        };
        if let Some(c) = self.cards.iter_mut().find(|c| c.id == id) {
            c.rect = r;
            c.bitmap = bitmap;
        }
        self.update_overlaps();
        self.redraw()
    }

    // ---------------- mode édition ----------------

    fn set_edit_mode(&mut self, on: bool) {
        if self.edit == on {
            return;
        }
        self.edit = on;
        let now = self.now();
        let animations = self.animations();
        let fade = self.layout.settings.advanced_graphics && animations;
        if on {
            self.parallax = Vector::default(); // en édition, rien ne bouge tout seul
        }
        for c in &mut self.cards {
            c.scale.to(if on { timing::EDIT_SCALE } else { 1.0 }, timing::EDIT_MS, timing::OUT, now, animations);
            c.outline.to(if on { 1.0 } else { 0.0 }, timing::FADE_MS, Easing::Quadratic, now, fade);
            c.grip.to(if on { 0.66 } else { 0.0 }, timing::FADE_MS, Easing::Quadratic, now, fade);
        }
        self.bar.to(if on { 1.0 } else { 0.0 }, timing::FADE_MS, Easing::Quadratic, now, animations);
        self.bar_hover = None;
        self.guides = (Vec::new(), Vec::new());
        self.update_overlaps();
    }

    /// Contour rouge discret quand une carte en recouvre une autre (mode édition).
    fn update_overlaps(&mut self) {
        let rects: Vec<(String, Rect)> = self.cards.iter().filter(|c| !c.removing).map(|c| (c.id.clone(), c.rect)).collect();
        for c in &mut self.cards {
            c.overlap = self.edit && rects.iter().any(|(id, r)| *id != c.id && overlaps(&c.rect, r));
        }
    }

    /// Après chaque changement : l'état précédent devient annulable, et la disposition est enregistrée.
    fn commit(&mut self) {
        self.history.commit(LayoutSnapshot::capture(&self.layout.widgets));
        self.save();
    }

    fn remove(&mut self, index: usize) -> Result<()> {
        let now = self.now();
        let animate = self.animations();
        let c = &mut self.cards[index];
        let id = c.id.clone();
        c.removing = true;
        // la carte rapetisse et s'efface (170 ms), puis part ; Ctrl+Z la remet
        c.scale.to(timing::DISAPPEAR_SCALE, timing::DISAPPEAR_MS, timing::OUT, now, animate);
        c.fade.to(0.0, timing::DISAPPEAR_MS, timing::OUT, now, animate);
        c.highlight = Anim::new(0.0);
        self.layout.widgets.retain(|w| w.id != id);
        self.update_overlaps();
        self.commit();
        self.redraw()
    }

    /// Annuler (`true`) ou rétablir : chaque carte glisse depuis son ancienne place ; une carte retirée revient.
    fn undo_redo(&mut self, undo: bool) -> Result<()> {
        if !self.edit && !self.open.load(Ordering::Relaxed) {
            return Ok(());
        }
        let Some(snap) = (if undo { self.history.undo() } else { self.history.redo() }) else { return Ok(()) };
        let (added, _) = LayoutHistory::restore(&snap, &mut self.layout.widgets);
        let order: Vec<String> = snap.ids().map(String::from).collect();
        self.layout.widgets.sort_by_key(|w| order.iter().position(|id| *id == w.id).unwrap_or(usize::MAX));
        let old: Vec<(String, Rect)> = self.cards.iter().filter(|c| !c.removing).map(|c| (c.id.clone(), c.rect)).collect();
        let Some(cards) = self.painter().map(|p| p.cards(&self.layout)) else { return Ok(()) };
        self.cards = cards?;
        let now = self.now();
        let animate = self.animations();
        let edit = self.edit;
        for c in &mut self.cards {
            if edit {
                c.scale = Anim::new(timing::EDIT_SCALE);
                c.outline = Anim::new(1.0);
                c.grip = Anim::new(0.66);
            }
            if let Some((_, r)) = old.iter().find(|(id, _)| *id == c.id) {
                c.dx.from(r.x - c.rect.x, timing::GLIDE_MS, timing::OUT, now, animate);
                c.dy.from(r.y - c.rect.y, timing::GLIDE_MS, timing::OUT, now, animate);
            } else if added.contains(&c.id) {
                // carte qui revient : même apparition qu'à l'ouverture
                c.fade.from(0.0, timing::APPEAR_FADE_MS, timing::OUT, now, animate);
                c.dy.from(timing::APPEAR_OFFSET, timing::APPEAR_MOVE_MS, timing::OUT, now, animate);
                let to = c.scale.target();
                c.scale.from(timing::APPEAR_SCALE * to, timing::APPEAR_MOVE_MS, timing::OUT, now, animate);
            }
        }
        self.update_overlaps();
        self.save();
        self.redraw()
    }

    // ---------------- boîtes de dialogue à formulaire ----------------

    fn open_form(&mut self, kind: FormKind) -> Result<()> {
        let Some((monitor, scale)) = self.screen.as_ref().map(|s| (s.monitor, s.scale)) else { return Ok(()) };
        let form = match &kind {
            FormKind::HubSettings => {
                let version = hub_sys::updater::current().to_string();
                hub_render::forms::hub_settings(
                    &self.layout.settings,
                    self.config.touches_system && hub_sys::autostart::is_enabled(),
                    &version,
                )
            }
            FormKind::Uninstall => hub_render::forms::uninstall(hub_sys::uninstall::DELETES_EXE),
            FormKind::WidgetSettings { id, .. } => {
                let Some(w) = self.layout.widgets.iter().find(|w| w.id == *id) else { return Ok(()) };
                let name = hub_core::catalog::find(&w.kind).map_or("Widget", |t| t.name);
                hub_render::forms::widget_settings(name, &w.style)
            }
            FormKind::Templates { .. } => hub_render::forms::templates()?,
            FormKind::Update { info, .. } => update_form(info, None, true, true, "Non, plus tard"),
        };
        let f = FormWindow::open(self.hwnd, Some(dialog_proc), monitor, scale, form)?;
        self.forms.push((kind, f));
        self.draw_form(self.forms.len() - 1)?;
        if let Some((_, top)) = self.forms.last_mut() {
            top.show();
        }
        Ok(())
    }

    fn draw_form(&mut self, i: usize) -> Result<()> {
        if i >= self.forms.len() {
            return Ok(());
        }
        let (kind, mut f) = self.forms.remove(i);
        let selected = match &kind {
            FormKind::Templates { selected, .. } => *selected,
            _ => None,
        };
        let viewport = self.viewport().unwrap_or(REFERENCE_VIEWPORT);
        let result = match self.gpu.as_ref() {
            Some(gpu) => {
                let widgets = &self.layout.widgets;
                let mut paint = |id: &str, r: Rect| {
                    let n: usize = id.trim_start_matches("modele").parse().unwrap_or(0);
                    hub_render::forms::draw_template_card(gpu, r, &hub_core::templates::ALL[n], widgets, viewport, selected == Some(n))
                };
                f.draw(gpu, &mut paint)
            }
            None => Ok(()),
        };
        self.forms.insert(i, (kind, f));
        result
    }

    fn close_form(&mut self, i: usize) {
        if i < self.forms.len() {
            let (_, f) = self.forms.remove(i);
            f.destroy();
        }
        match self.forms.last_mut() {
            Some((_, f)) => f.show(),
            None => self.focus_hub(),
        }
    }

    fn on_form(&mut self, i: usize, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Result<bool> {
        let Some(result) = self.forms[i].1.handle(msg, wparam, lparam) else { return Ok(false) };
        let event = result?;
        let is_settings = matches!(self.forms[i].0, FormKind::HubSettings);
        let is_templates = matches!(self.forms[i].0, FormKind::Templates { .. });
        match event {
            Event::None => {}
            Event::Redraw => self.draw_form(i)?,
            Event::Changed(_) if matches!(self.forms[i].0, FormKind::WidgetSettings { .. }) => {
                self.apply_card_form(i)?;
                self.draw_form(i)?;
            }
            Event::Changed(id) => {
                if is_settings && id == "quality" {
                    // un niveau de qualité règle d'un coup les curseurs concernés ; on peut ensuite les ajuster
                    use hub_render::ui::Value;
                    let f = &mut self.forms[i].1;
                    let mut preview = hub_core::HubSettings { blur_radius: f.num("blur"), ..Default::default() };
                    hub_core::theme::apply_quality(&mut preview, hub_render::forms::QUALITIES[f.choice("quality")].0);
                    f.set_value("graphics", Value::Bool(preview.advanced_graphics));
                    f.set_value("refraction", Value::Num(preview.glass_refraction));
                    f.set_value("reflections", Value::Num(preview.glass_reflections));
                    f.set_value("blur", Value::Num(preview.blur_radius));
                }
                self.draw_form(i)?;
            }
            Event::Cancel if matches!(self.forms[i].0, FormKind::Update { busy: true, .. }) => {} // pendant le téléchargement
            Event::Cancel if matches!(self.forms[i].0, FormKind::Update { .. }) => {
                self.next_ask = Some(Instant::now() + ASK_AGAIN);
                self.close_form(i);
            }
            Event::Cancel if matches!(self.forms[i].0, FormKind::WidgetSettings { .. }) => {
                // Annuler, ✕ ou Échap remettent la carte exactement comme avant
                let FormKind::WidgetSettings { id, snapshot } = &self.forms[i].0 else { return Ok(true) };
                let (id, snapshot) = (id.clone(), snapshot.clone());
                self.close_form(i);
                if let Some(w) = self.layout.widgets.iter_mut().find(|w| w.id == id) {
                    snapshot.restore(w);
                }
                self.refresh_card(&id)?;
            }
            Event::Cancel => {
                if let FormKind::Templates { before, .. } = &self.forms[i].0 {
                    // « Annuler » remet chaque carte à sa place d'avant
                    let before = before.clone();
                    self.close_form(i);
                    self.layout.widgets = before;
                    return self.relayout_gliding().map(|_| true);
                }
                self.close_form(i);
            }
            Event::Button(id) if is_templates && id.starts_with("modele") => {
                let n: usize = id.trim_start_matches("modele").parse().unwrap_or(0);
                if let FormKind::Templates { selected, .. } = &mut self.forms[i].0 {
                    *selected = Some(n);
                }
                self.apply_template(n)?;
                self.draw_form(i)?;
            }
            Event::Button("ok") => match self.forms[i].0 {
                FormKind::HubSettings => {
                    self.save_hub_settings(i);
                    self.close_form(i);
                    self.apply_settings()?;
                }
                FormKind::Uninstall => {
                    let delete_settings = self.forms[i].1.flag("settings");
                    while let Some((_, f)) = self.forms.pop() {
                        f.destroy();
                    }
                    if self.config.touches_system {
                        hub_sys::uninstall::run(delete_settings);
                    } else {
                        crate::message("Hub (essai)", "La désinstallation est désactivée en mode essai : rien n'a été retiré.");
                    }
                    self.quit();
                }
                FormKind::Templates { .. } => {
                    self.close_form(i);
                    self.commit();
                }
                FormKind::Update { ref info, busy: false } if !self.forms[i].1.is_disabled("ok") => {
                    let info = info.clone();
                    self.forms[i].0 = FormKind::Update { info: info.clone(), busy: true };
                    self.forms[i].1.form =
                        update_form(&info, Some("Téléchargement de la nouvelle version…"), false, false, "Non, plus tard");
                    self.draw_form(i)?;
                    let main = self.main_thread;
                    std::thread::spawn(move || {
                        let done = Box::into_raw(Box::new(hub_sys::updater::install(&info, None, true)));
                        // SAFETY: le fil principal reprend la boîte en traitant le message.
                        unsafe {
                            if PostThreadMessageW(main, WM_UPDATE_DONE, WPARAM(0), LPARAM(done as isize)).is_err() {
                                drop(Box::from_raw(done));
                            }
                        }
                    });
                }
                FormKind::Update { .. } => {}
                FormKind::WidgetSettings { .. } => {
                    self.close_form(i);
                    self.save();
                }
            },
            Event::Button("quit") => self.quit(),
            Event::Button("uninstall") => self.open_form(FormKind::Uninstall)?,
            Event::Button(_) => {}
        }
        Ok(true)
    }

    /// Réglages de carte appliqués en direct sur le vrai widget (comme `WidgetSettingsDialog`).
    fn apply_card_form(&mut self, i: usize) -> Result<()> {
        let FormKind::WidgetSettings { id, .. } = &self.forms[i].0 else { return Ok(()) };
        let id = id.clone();
        let f = &self.forms[i].1;
        let Some(w) = self.layout.widgets.iter_mut().find(|w| w.id == id) else { return Ok(()) };
        let s = &mut w.style;
        s.liquid_glass = Some(f.flag("glass"));
        let hex = f.text("background");
        // couleur en cours de saisie (ex. « #3F ») : on garde la précédente
        if hub_core::color::parse_color(&hex).is_some() {
            s.background = hex.trim().to_owned();
        }
        s.opacity = f.num("opacity");
        s.corner_radius = f.num("corners");
        s.border = f.flag("border");
        s.shadow = f.flag("shadow");
        self.refresh_card(&id)
    }

    /// Redessine une carte après un changement de style (et prépare le verre s'il vient d'être activé).
    fn refresh_card(&mut self, id: &str) -> Result<()> {
        self.ensure_backdrop()?;
        let Some(w) = self.layout.widgets.iter().find(|w| w.id == id).cloned() else { return Ok(()) };
        let Some(i) = self.cards.iter().position(|c| c.id == id) else { return Ok(()) };
        let rect = self.cards[i].rect;
        let Some(bitmap) = self.painter().map(|p| p.render(&w, rect)) else { return Ok(()) };
        let c = &mut self.cards[i];
        c.bitmap = bitmap?;
        c.style = w.style.clone();
        c.glass = w.style.liquid_glass.unwrap_or(true);
        self.redraw()
    }

    /// Verre préparé si des effets avancés et au moins une carte en verre le demandent ; rendu sinon.
    fn ensure_backdrop(&mut self) -> Result<()> {
        let wants = self.layout.settings.advanced_graphics && self.layout.widgets.iter().any(|w| w.style.liquid_glass.unwrap_or(true));
        if !wants {
            self.backdrop = None;
        } else if self.backdrop.is_none() {
            if let (Some(s), Some(gpu)) = (self.screen.as_ref(), self.gpu.as_ref()) {
                let image = gpu.read(&s.capture)?;
                self.backdrop = Some(create_backdrop(gpu, &image, s.scale as f64)?);
            }
        }
        Ok(())
    }

    /// Valeurs de la fenêtre de réglages recopiées dans le profil (comme à la fermeture de `HubSettingsDialog`).
    fn save_hub_settings(&mut self, i: usize) {
        let f = &self.forms[i].1;
        let s = &mut self.layout.settings;
        s.blur_radius = f.num("blur");
        s.dim = f.num("dim");
        s.button_offset_x = f.num("offset");
        s.open_hotkey = f.text("hotkey").trim().to_owned();
        s.gesture_button = hub_render::forms::GESTURES[f.choice("gesture")].0.into();
        s.advanced_graphics = f.flag("graphics");
        s.reduce_motion = f.flag("reduce");
        s.snap = f.flag("snap");
        s.show_taskbar_button = f.flag("taskbar");
        if self.config.touches_system {
            hub_sys::autostart::set(f.flag("autostart"));
        }
        s.auto_update = f.flag("updates");
        s.quality = hub_render::forms::QUALITIES[f.choice("quality")].0.into();
        s.glass_opacity = f.num("opacity");
        s.glass_refraction = f.num("refraction");
        s.glass_reflections = f.num("reflections");
        s.glass_shadows = f.num("shadows");
        s.glass_corner_radius = f.num("radius");
    }

    /// Nouveaux réglages : thème du verre, raccourci, bouton du geste, cartes redessinées, profil enregistré.
    fn apply_settings(&mut self) -> Result<()> {
        self.theme = GlassTheme::from_settings(&self.layout.settings);
        self.register_hotkey();
        if let Some(h) = &self.hook {
            h.set_button(HookButton::from_setting(&self.layout.settings.gesture_button));
        }
        self.update_taskbar_button()?;
        // effets avancés réactivés : le verre se prépare sur la capture déjà affichée
        self.ensure_backdrop()?;
        self.save();
        self.relayout_gliding()
    }

    /// Toutes les cartes redessinées ; chacune glisse depuis son ancienne place.
    fn relayout_gliding(&mut self) -> Result<()> {
        let old: Vec<(String, Rect)> = self.cards.iter().filter(|c| !c.removing).map(|c| (c.id.clone(), c.rect)).collect();
        let Some(cards) = self.painter().map(|p| p.cards(&self.layout)) else { return Ok(()) };
        self.cards = cards?;
        let (now, animate, edit) = (self.now(), self.animations(), self.edit);
        for c in &mut self.cards {
            if edit {
                c.scale = Anim::new(timing::EDIT_SCALE);
                c.outline = Anim::new(1.0);
                c.grip = Anim::new(0.66);
            }
            if let Some((_, r)) = old.iter().find(|(id, _)| *id == c.id) {
                c.dx.from(r.x - c.rect.x, timing::GLIDE_MS, timing::OUT, now, animate);
                c.dy.from(r.y - c.rect.y, timing::GLIDE_MS, timing::OUT, now, animate);
            }
        }
        self.update_overlaps();
        self.redraw()
    }

    /// Essaie un modèle : les widgets sont rangés sur l'écran actuel, derrière la fenêtre des modèles.
    fn apply_template(&mut self, n: usize) -> Result<()> {
        let Some(viewport) = self.viewport() else { return Ok(()) };
        let t = &hub_core::templates::ALL[n];
        let rects = hub_core::templates::arrange(t, &self.layout.widgets, viewport);
        for (w, r) in self.layout.widgets.iter_mut().zip(rects) {
            hub_core::geometry::assign(w, r, viewport);
        }
        self.relayout_gliding()
    }

    /// « Quitter Hub » : l'application se ferme (le hub résident aussi).
    fn quit(&mut self) {
        self.close();
        // SAFETY: fin de la boucle de messages.
        unsafe { PostQuitMessage(0) };
    }

    // ---------------- écrans ----------------

    /// Comme `DpiChanged` du C# : la fenêtre reprend les dimensions physiques de l'écran (nouvelle capture, nouveau
    /// zoom), les cartes sont replacées. Écran débranché : le hub s'ouvre sur celui où est la souris.
    fn on_display_change(&mut self) -> Result<()> {
        if let Some(b) = self.taskbar.as_mut() {
            b.taskbar_created(self.layout.settings.button_offset_x)?;
        }
        if !self.open.load(Ordering::Relaxed) || self.drag.is_some() || !self.forms.is_empty() || self.picker.is_some() {
            return Ok(());
        }
        let edit = self.edit;
        self.close();
        // le hub se rouvre sans animation sur l'écran actuel, comme s'il ne s'était pas fermé
        self.open_hub(None, false)?;
        if edit {
            self.set_edit_mode(true);
            self.redraw()?;
        }
        Ok(())
    }

    // ---------------- bouton de la barre des tâches ----------------

    /// Bouton affiché ou retiré selon le réglage ; décalage appliqué.
    fn update_taskbar_button(&mut self) -> Result<()> {
        let offset = self.layout.settings.button_offset_x;
        if self.layout.settings.show_taskbar_button {
            if self.taskbar.is_none() {
                self.taskbar = Some(TaskbarButton::new(Some(taskbar_proc))?);
            }
            if let Some(b) = self.taskbar.as_mut() {
                b.show(offset)?;
            }
        } else if let Some(b) = self.taskbar.as_mut() {
            b.hide();
        }
        Ok(())
    }

    fn on_taskbar(&mut self, msg: u32) -> Result<bool> {
        let offset = self.layout.settings.button_offset_x;
        let open = self.open.load(Ordering::Relaxed);
        match msg {
            WM_LBUTTONUP => self.toggle()?,
            WM_RBUTTONUP => {
                if let Some(m) = self.menu.take() {
                    m.destroy();
                }
                let at = hub_sys::native::cursor_position().unwrap_or_default();
                let scale = dpi_scale(at);
                let hwnd = self.taskbar.as_ref().map_or(self.hwnd, |b| b.hwnd);
                let gpu = self.gpu()?;
                self.menu = Some(MenuWindow::open(hwnd, Some(dialog_proc), at, scale, String::new(), TASKBAR_ITEMS, gpu)?);
            }
            WM_TIMER => {
                if let Some(b) = self.taskbar.as_mut() {
                    b.keep_alive(open, offset)?;
                }
            }
            m if m == self.taskbar_created => {
                if let Some(b) = self.taskbar.as_mut() {
                    b.taskbar_created(offset)?; // explorateur redémarré
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Menu du bouton : « Réglages du hub… » ouvre le hub puis ses réglages ; « Quitter » ferme l'application.
    fn on_taskbar_menu(&mut self, choice: usize) -> Result<()> {
        match choice {
            0 => {
                if !self.open.load(Ordering::Relaxed) {
                    self.open_hub(None, true)?;
                }
                self.open_form(FormKind::HubSettings)
            }
            1 => {
                self.quit();
                Ok(())
            }
            _ => Ok(()),
        }
    }

    // ---------------- menu du clic droit ----------------

    fn on_right_click(&mut self, p_px: Point) -> Result<()> {
        if !self.open.load(Ordering::Relaxed) || self.picker.is_some() || self.drag.is_some() {
            return Ok(());
        }
        if let Some(m) = self.menu.take() {
            m.destroy();
        }
        let p = self.to_dip(p_px);
        let Some(i) = self.card_at(p) else { return Ok(()) };
        let Some((monitor, scale)) = self.screen.as_ref().map(|s| (s.monitor, s.scale)) else { return Ok(()) };
        let target = self.cards[i].id.clone();
        let at = Point { x: monitor.x + p_px.x, y: monitor.y + p_px.y };
        let hwnd = self.hwnd;
        let gpu = self.gpu()?;
        self.menu = Some(MenuWindow::open(hwnd, Some(dialog_proc), at, scale, target, CARD_ITEMS, gpu)?);
        Ok(())
    }

    fn on_menu(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Result<bool> {
        let Some(mut m) = self.menu.take() else { return Ok(false) };
        let action = m.handle(msg, wparam, lparam);
        let handled = action.is_some();
        match action.unwrap_or(menu::Action::None) {
            menu::Action::None => self.menu = Some(m),
            menu::Action::Redraw => {
                if let Some(gpu) = self.gpu.as_ref() {
                    m.draw(gpu)?;
                }
                self.menu = Some(m);
            }
            menu::Action::Close => m.destroy(),
            menu::Action::Chosen(choice) => {
                let target = m.target.clone();
                m.destroy();
                if target.is_empty() {
                    // menu du bouton de la barre des tâches
                    return self.on_taskbar_menu(choice).map(|_| true);
                }
                self.focus_hub();
                self.on_menu_choice(choice, &target)?;
            }
        }
        Ok(handled)
    }

    fn on_menu_choice(&mut self, choice: usize, id: &str) -> Result<()> {
        match choice {
            1 => {
                let Some(index) = self.layout.widgets.iter().position(|w| w.id == id) else { return Ok(()) };
                let copy = hub_core::ops::duplicate(&mut self.layout, index).clone();
                self.show_new_card(&copy)?;
                self.commit();
                self.redraw()
            }
            2 => {
                // l'ordre de la liste est l'ordre d'empilement : le dernier est devant
                hub_core::ops::bring_to_front(&mut self.layout, id);
                if let Some(i) = self.cards.iter().position(|c| c.id == id) {
                    let c = self.cards.remove(i);
                    self.cards.push(c);
                }
                self.save();
                self.redraw()
            }
            3 => match self.cards.iter().position(|c| c.id == id) {
                Some(i) => self.remove(i),
                None => Ok(()),
            },
            0 => {
                let Some(w) = self.layout.widgets.iter().find(|w| w.id == id) else { return Ok(()) };
                let snapshot = hub_core::ops::WidgetSnapshot::take(w);
                self.open_form(FormKind::WidgetSettings { id: id.to_owned(), snapshot })
            }
            _ => Ok(()),
        }
    }

    // ---------------- ajouter un widget ----------------

    fn open_picker(&mut self) -> Result<()> {
        let Some((monitor, scale)) = self.screen.as_ref().map(|s| (s.monitor, s.scale)) else { return Ok(()) };
        let mut d = PickerDialog::open(self.hwnd, Some(dialog_proc), monitor, scale)?;
        d.draw(self.gpu()?)?;
        d.show();
        self.picker = Some(d);
        Ok(())
    }

    /// Message de la boîte de dialogue ; `false` : traitement par défaut de Windows.
    fn on_picker(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Result<bool> {
        let Some(mut d) = self.picker.take() else { return Ok(false) };
        let action = d.handle(msg, wparam, lparam);
        let handled = action.is_some();
        match action.unwrap_or(picker::Action::None) {
            picker::Action::None => self.picker = Some(d),
            picker::Action::Redraw => {
                if let Some(gpu) = self.gpu.as_ref() {
                    d.draw(gpu)?;
                }
                self.picker = Some(d);
            }
            picker::Action::Close => {
                d.destroy();
                self.focus_hub();
            }
            picker::Action::Add(t) => {
                d.destroy();
                self.focus_hub();
                self.add_widget(t)?;
            }
        }
        Ok(handled)
    }

    fn focus_hub(&self) {
        // SAFETY: le clavier revient à la fenêtre du hub.
        unsafe {
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(Some(self.hwnd));
        }
    }

    /// Nouveau widget, centré, à sa taille par défaut ; il apparaît comme à l'ouverture. Ctrl+Z le retire.
    fn add_widget(&mut self, t: &hub_core::catalog::WidgetType) -> Result<()> {
        let mut w = hub_core::WidgetInstance {
            kind: t.id.into(),
            w: t.default_w,
            h: t.default_h,
            x: (1.0 - t.default_w) / 2.0,
            y: (1.0 - t.default_h) / 2.0,
            ..Default::default()
        };
        if t.id == "spotify-lyrics" {
            w.options.entry("mode".into()).or_insert_with(|| "lyrics".into()); // comme la fabrique C# de ce type
        }
        self.layout.widgets.push(w.clone());
        self.show_new_card(&w)?;
        self.commit();
        self.redraw()
    }

    /// Carte d'un widget qui vient d'arriver (ajout, copie) : elle apparaît comme à l'ouverture.
    fn show_new_card(&mut self, w: &hub_core::WidgetInstance) -> Result<()> {
        let Some(viewport) = self.viewport() else { return Ok(()) };
        let r = view::place(w, viewport);
        let Some(card) = self.painter().map(|p| p.card(w, r, 0.0)) else { return Ok(()) };
        let mut card = card?;
        let (now, animate) = (self.now(), self.animations());
        if self.edit {
            card.scale = Anim::new(timing::EDIT_SCALE);
            card.outline = Anim::new(1.0);
            card.grip = Anim::new(0.66);
        }
        card.fade.from(0.0, timing::APPEAR_FADE_MS, timing::OUT, now, animate);
        card.dy.from(timing::APPEAR_OFFSET, timing::APPEAR_MOVE_MS, timing::OUT, now, animate);
        let to = card.scale.target();
        card.scale.from(timing::APPEAR_SCALE * to, timing::APPEAR_MOVE_MS, timing::OUT, now, animate);
        self.cards.push(card);
        self.update_overlaps();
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

    /// Nouvelle version déjà trouvée : la question est posée à l'ouverture du hub (pas plus d'une fois en 20 h si « plus tard »).
    fn maybe_ask_update(&mut self) -> Result<()> {
        let waiting = self.next_ask.is_some_and(|t| Instant::now() < t);
        if !self.open.load(Ordering::Relaxed)
            || waiting
            || !self.layout.settings.auto_update
            || self.picker.is_some()
            || !self.forms.is_empty()
        {
            return Ok(());
        }
        let Some(info) = self.pending_update.clone() else { return Ok(()) };
        self.open_form(FormKind::Update { info, busy: false })
    }

    fn on_update_done(&mut self, done: std::result::Result<(), &'static str>) -> Result<()> {
        let Some(i) = self.forms.iter().position(|(k, _)| matches!(k, FormKind::Update { .. })) else { return Ok(()) };
        match done {
            Ok(()) => {
                self.quit(); // le nouveau hub prend le relais
                Ok(())
            }
            Err(error) => {
                let FormKind::Update { info, .. } = &self.forms[i].0 else { return Ok(()) };
                let info = info.clone();
                // « Oui » reste grisé, « Fermer » redevient cliquable
                self.forms[i].1.form = update_form(&info, Some(error), false, true, "Fermer");
                self.forms[i].0 = FormKind::Update { info, busy: false };
                self.draw_form(i)
            }
        }
    }

    fn on_timer(&mut self, id: usize) -> Result<()> {
        if id == self.update_timer && id != 0 {
            // SAFETY: remplace la minuterie de 15 s par celle d'une fois par jour.
            unsafe {
                let _ = KillTimer(None, id);
                self.update_timer = SetTimer(None, 0, 24 * 3600 * 1000, None);
            }
            if self.layout.settings.auto_update {
                let main = self.main_thread;
                std::thread::spawn(move || {
                    let found = Box::into_raw(Box::new(hub_sys::updater::check(None)));
                    // SAFETY: le fil principal reprend la boîte en traitant le message.
                    unsafe {
                        if PostThreadMessageW(main, WM_UPDATE_FOUND, WPARAM(0), LPARAM(found as isize)).is_err() {
                            drop(Box::from_raw(found));
                        }
                    }
                });
            }
            return Ok(());
        }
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

/// Fenêtre « mise à jour disponible » pour cette version.
fn update_form(
    info: &hub_core::update::UpdateInfo,
    status: Option<&str>,
    accept: bool,
    later_ok: bool,
    later: &str,
) -> hub_render::forms::Form {
    hub_render::forms::update(
        &info.version.to_string(),
        &hub_sys::updater::current().to_string(),
        &info.notes,
        status,
        accept,
        later_ok,
        later,
    )
}
