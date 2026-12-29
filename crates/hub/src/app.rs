//! L'application résidente : boucle de messages unique, raccourci, geste, ouverture / fermeture du hub, mode édition.
//! Ports de `App.xaml.cs`, `HubWindow.cs`, `WidgetHost.cs` (souris, édition) et `GestureController.cs`.
//!
//! Hub fermé : aucune fenêtre affichée, aucune image dessinée, aucune minuterie de dessin ; la boucle de messages
//! attend (GetMessage). Pendant une animation seulement, une image par rafraîchissement de l'écran.

use crate::form_window::{Event, FormWindow};
use crate::menu::{self, MenuWindow, CARD_ITEMS, TASKBAR_ITEMS};
use crate::picker::{self, PickerDialog};
use crate::spotify::{bar_fraction, Msg as SpotifyMsg, Music};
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
use hub_render::chrome::{
    compact_layout as edit_bar_layout, draw_edit_bar, draw_guides, remove_target as remove_button_rect, resize_target as grip_rect,
    EditAction,
};
use hub_render::glass::{create_backdrop, Backdrop};
use hub_render::spotify::Hit;
use hub_render::surface::Surface;
use hub_render::Gpu;
use hub_sys::media::MediaCommand;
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
const WM_SPOTIFY: u32 = WM_APP + 6;
const WM_SPOTIFY_LOGIN: u32 = WM_APP + 7;
const WM_YOUTUBE: u32 = WM_APP + 8;
const WM_TWITCH: u32 = WM_APP + 9;
const WM_APPS: u32 = WM_APP + 10;
const WM_LIVE: u32 = WM_APP + 11;

/// Élément cliquable d'un widget à liens (YouTube, Twitch).
#[derive(Clone, Copy, PartialEq)]
enum Link {
    YouTube(hub_render::youtube::Hit),
    Twitch(hub_render::twitch::Hit),
    /// appli du carrousel (rang)
    App(usize),
    /// élément d'un widget vivant (interface commune)
    Live(u32),
}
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
    /// fond flouté et assombri gardé une fois l'animation d'ouverture finie (pas de flou recalculé à chaque image)
    background: Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap1>,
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
    pending_save: bool,
    retry_timer: usize,
    registered: Option<(i32, u32, u32)>,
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
    /// minuterie d'une seconde pendant que le hub est ouvert (horloges) et dernière heure dessinée
    tick_timer: usize,
    last_tick: Option<(u8, u8)>,
    /// musique en cours (cartes Spotify), sa minuterie (temps, paroles) et l'élément tenu par la souris
    music: Option<Music>,
    youtube: Option<crate::youtube::YouTube>,
    twitch: Option<crate::twitch::Twitch>,
    apps: Option<crate::apps::Apps>,
    /// widgets vivants à interface commune, par carte
    live: std::collections::HashMap<String, Box<dyn crate::live::Live>>,
    live_post: crate::live::Post,
    /// minuterie d'une seconde (hub ouvert) et clignotement de la barre de saisie
    live_timer: usize,
    blink_timer: usize,
    /// minuterie de la prochaine échéance d'un widget (fin du minuteur), active même hub fermé
    due_timer: usize,
    /// le clic en cours est un double-clic
    double: bool,
    twitch_timer: usize,
    /// minuterie d'une minute hub ouvert : flux relus après 30 min
    feed_timer: usize,
    /// lien appuyé (carte, élément) : ouvert au relâchement dessus
    pressed_link: Option<(String, Link)>,
    music_timer: usize,
    /// infobulle : texte, place du pointeur, affichée ?, déjà retirée (ne revient qu'en changeant d'élément)
    tip: Option<Tip>,
    tip_timer: usize,
    pressed: Option<(String, Hit)>,
    main_thread: u32,
    stable_timer: usize,
    update_timer: usize,
    pending_update: Option<hub_core::update::UpdateInfo>,
    next_ask: Option<Instant>,
    edit: bool,
    bar: Anim,
    keyboard_card: Option<String>,
    bar_hover: Option<EditAction>,
    tool_hover: Option<usize>,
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
    /// polices proposées dans l'onglet « Texte » (lues à la première ouverture de cet onglet)
    fonts: Option<Vec<String>>,
}

enum FormKind {
    /// « Choisir les applications », ouverte depuis les réglages d'une carte Applications
    AppChooser(Box<crate::apps::Chooser>),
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
        /// onglet affiché, partie de texte choisie, options en attente d'« Enregistrer »
        tab: usize,
        part: usize,
        options: std::collections::BTreeMap<String, String>,
        login: crate::widgets::SpotifyLogin,
    },
    /// modèle essayé, et places d'avant pour « Annuler »
    Templates {
        selected: Option<usize>,
        before: Vec<hub_core::WidgetInstance>,
    },
}

struct Tip {
    text: String,
    at: Point,
    shown: bool,
    done: bool,
}

/// Délais de WPF : apparition au bout du temps de survol de Windows (400 ms), retrait au bout de 5 s.
const TIP_SHOW_MS: u32 = 400;
const TIP_HIDE_MS: u32 = 5000;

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
            style: CS_DBLCLKS, // double-clic dans les notes : sélection d'un mot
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
    if store.read_only() {
        crate::message("Hub • Profil inaccessible","Le profil ne peut pas être lu ou sauvegardé en sécurité. Ferme les programmes qui le verrouillent et relance Hub. Le profil reste intact.");
        return Ok(());
    }
    hub_render::settings::set_accent(layout.settings.accent_index);
    let theme = GlassTheme::from_settings(&layout.settings);
    let history = LayoutHistory::new(LayoutSnapshot::capture(&layout.widgets));
    let mut app = App {
        config,
        hwnd,
        store,
        pending_save: false,
        retry_timer: 0,
        registered: None,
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
        tick_timer: 0,
        last_tick: None,
        music: None,
        youtube: None,
        twitch: None,
        apps: None,
        live: std::collections::HashMap::new(),
        live_post: Arc::new(|_, _| {}),
        live_timer: 0,
        blink_timer: 0,
        due_timer: 0,
        double: false,
        twitch_timer: 0,
        feed_timer: 0,
        pressed_link: None,
        music_timer: 0,
        tip: None,
        tip_timer: 0,
        pressed: None,
        // SAFETY: identifiant du fil principal (destinataire des résultats des fils de mise à jour).
        main_thread: unsafe { GetCurrentThreadId() },
        stable_timer: 0,
        update_timer: 0,
        pending_update: None,
        next_ask: None,
        edit: false,
        bar: Anim::new(0.0),
        bar_hover: None,
        keyboard_card: None,
        tool_hover: None,
        drag: None,
        guides: (Vec::new(), Vec::new()),
        picker: None,
        menu: None,
        forms: Vec::new(),
        taskbar: None,
        taskbar_created: crate::taskbar::taskbar_created_message(),
        fonts: None,
    };
    let trial = app.config.hotkey_override;
    let key = trial.unwrap_or(&app.layout.settings.open_hotkey).to_owned();
    if !app.register_hotkey(&key) {
        if trial.is_some() && app.register_hotkey("Win+Alt+K") {
            app.config.hotkey_override = Some("Win+Alt+K");
            crate::message("Hub • Essai", "Win+Alt+J indisponible. Utilise Win+Alt+K pour cette session.");
        } else {
            crate::message(
                "Hub • Raccourci indisponible",
                &format!("Impossible d’enregistrer {key}. Utilise le geste de la souris pour ouvrir Hub."),
            );
        }
    }
    app.start_hook();
    app.update_taskbar_button()?;
    let welcome = !app.layout.settings.first_run_done;
    if app.config.touches_system {
        app.first_run();
        if std::env::current_exe().is_ok_and(|exe| hub_sys::rollback::in_trial(&exe)) {
            // SAFETY: minuterie du fil principal, validée par la boucle de messages.
            app.stable_timer = unsafe { SetTimer(None, 0, hub_sys::rollback::STABLE_AFTER.as_millis() as u32, None) };
        }
        // vérification discrète 15 s après le démarrage, puis une fois par jour
        // SAFETY: minuterie du fil principal.
        app.update_timer = unsafe { SetTimer(None, 0, 15_000, None) };
    }
    hub_sys::native::trim_working_set(); // après le démarrage : rien à garder tant que le hub n'est pas ouvert
    APP.with(|a| *a.borrow_mut() = Some(app));
    if welcome {
        guarded(|a| {
            a.open_hub(None, false)?;
            if a.open.load(Ordering::Relaxed) {
                a.open_form(FormKind::HubSettings)?;
                a.layout.settings.first_run_done = true;
                a.save();
            }
            Ok(())
        });
    }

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
            if lparam.0 & (1 << 30) == 0 || !matches!(vk, 0x50 | 0x70..=0x72) {
                guarded(move |a| a.on_key(vk));
            }
            true
        }
        WM_LBUTTONDOWN => {
            guarded(move |a| a.on_mouse_down(point));
            true
        }
        WM_LBUTTONDBLCLK => {
            guarded(move |a| {
                a.double = true;
                let r = a.on_mouse_down(point);
                a.double = false;
                r
            });
            true
        }
        WM_CHAR => {
            let c = char::from_u32(wparam.0 as u32);
            guarded(move |a| c.map_or(Ok(()), |c| a.on_char(c)));
            true
        }
        WM_MOUSEMOVE => {
            guarded(move |a| a.on_mouse_move(point));
            true
        }
        WM_LBUTTONUP => {
            guarded(move |a| a.on_mouse_up(Some(point)));
            true
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
            guarded(move |a| a.on_wheel(point, delta));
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
            guarded(|a| a.on_mouse_up(None));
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
    }

    /// Échec (disque plein, fichier verrouillé) : la disposition reste en mémoire.
    fn save(&mut self) {
        let first = !self.pending_save;
        self.pending_save = true;
        match self.store.save(&self.layout) {
            Ok(()) => {
                self.pending_save = false;
                if self.retry_timer != 0 {
                    // SAFETY: minuterie du fil du Hub, créée ci-dessous.
                    unsafe {
                        let _ = KillTimer(None, self.retry_timer);
                    }
                    self.retry_timer = 0;
                }
                for w in &self.layout.widgets {
                    if let Some(l) = self.live.get_mut(&w.id) {
                        l.saved(w);
                    }
                }
            }
            Err(error) => {
                if self.retry_timer == 0 {
                    // SAFETY: minuterie indépendante des animations et de la visibilité du Hub.
                    self.retry_timer = unsafe { SetTimer(None, 0, 5000, None) };
                }
                if first {
                    let retry = if self.retry_timer == 0 {
                        "Nouvel essai à la prochaine modification."
                    } else {
                        "Nouvel essai automatique dans 5 secondes."
                    };
                    crate::message(
                        "Hub • Sauvegarde impossible",
                        &format!(
                            "Modifications conservées en mémoire. Garde Hub ouvert. {retry}\n{}\n{error}",
                            self.store.path().display()
                        ),
                    );
                }
            }
        }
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
        if let Some(m) = &mut self.music {
            let vinyl = self.cards.iter().any(|c| c.spotify.as_ref().is_some_and(|s| s.layout(c).mode == "vinyl"));
            any |= m.animating(now, vinyl);
        }
        if let Some(y) = &mut self.youtube {
            any |= y.animating(now);
        }
        if let Some(t) = &mut self.twitch {
            any |= t.animating(now);
        }
        if let Some(a) = &mut self.apps {
            any |= a.animating(now);
        }
        for l in self.live.values_mut() {
            any |= l.animating(now);
        }
        any
    }

    fn register_hotkey(&mut self, text: &str) -> bool {
        let Some((mods, vk)) = hub_sys::hotkey::parse(text) else { return false };
        if self.registered.is_some_and(|(_, m, k)| (m, k) == (mods, vk)) {
            return true;
        }
        let id = if self.registered.is_some_and(|(id, _, _)| id == HOTKEY_ID) { HOTKEY_ID + 1 } else { HOTKEY_ID };
        // SAFETY: réserver la nouvelle combinaison avant de libérer l'ancienne sur ce même fil.
        unsafe {
            if RegisterHotKey(None, id, HOT_KEY_MODIFIERS(mods | hub_sys::hotkey::MOD_NOREPEAT), vk).is_err() {
                return false;
            }
            if let Some((old, _, _)) = self.registered {
                if UnregisterHotKey(None, old).is_err() {
                    let _ = UnregisterHotKey(None, id);
                    return false;
                }
            }
        }
        self.registered = Some((id, mods, vk));
        true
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
            WM_HOTKEY if self.registered.is_some_and(|(id, _, _)| msg.wParam.0 as i32 == id) => self.toggle(),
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
            WM_SPOTIFY => {
                // SAFETY: boîte créée par un fil de travail de Spotify pour ce message.
                let m = unsafe { Box::from_raw(msg.lParam.0 as *mut SpotifyMsg) };
                let (now, animate) = (self.now(), self.widget_animations());
                let redraw = self.music.as_mut().is_some_and(|music| music.on_message(*m, now, animate));
                if let Some((card, refresh)) = self.music.as_mut().and_then(|m| m.rotated.take()) {
                    if let Some(w) = self.layout.widgets.iter_mut().find(|w| w.id == card) {
                        w.options.insert("refresh".into(), hub_core::secret::protect(&refresh));
                        self.save();
                    }
                }
                if redraw && self.open.load(Ordering::Relaxed) {
                    return self.redraw();
                }
                Ok(())
            }
            WM_YOUTUBE => {
                // SAFETY: boîte créée par un fil de travail de YouTube pour ce message.
                let m = unsafe { Box::from_raw(msg.lParam.0 as *mut crate::youtube::Msg) };
                let (now, animate) = (self.now(), self.widget_animations());
                let Some(y) = self.youtube.as_mut() else { return Ok(()) };
                let effect = y.on_message(*m, now, animate);
                if let Some((card, ids, avatars)) = effect.save {
                    // chaîne trouvée une fois : plus besoin de relire sa page
                    if let Some(w) = self.layout.widgets.iter_mut().find(|w| w.id == card) {
                        w.options.insert("ids".into(), ids);
                        w.options.insert("avatars".into(), avatars);
                        self.save();
                    }
                }
                if effect.redraw && self.open.load(Ordering::Relaxed) {
                    return self.redraw();
                }
                Ok(())
            }
            WM_LIVE => {
                // SAFETY: boîte créée par un fil de travail d'un widget pour ce message.
                let m = unsafe { Box::from_raw(msg.lParam.0 as *mut (String, crate::live::Payload)) };
                let (card, payload) = *m;
                let (now, animate) = (self.now(), self.widget_animations());
                let Some(l) = self.live.get_mut(&card) else { return Ok(()) };
                let e = l.message(payload, now, animate);
                self.apply_effect(&card, e)
            }
            WM_APPS => {
                // SAFETY: boîte créée par le fil des icônes pour ce message.
                let m = unsafe { Box::from_raw(msg.lParam.0 as *mut crate::apps::Msg) };
                if self.apps.as_mut().is_some_and(|a| a.on_message(*m)) && self.open.load(Ordering::Relaxed) {
                    return self.redraw();
                }
                Ok(())
            }
            WM_TWITCH => {
                // SAFETY: boîte créée par un fil de travail de Twitch pour ce message.
                let m = unsafe { Box::from_raw(msg.lParam.0 as *mut crate::twitch::Msg) };
                let (now, animate) = (self.now(), self.widget_animations());
                if self.twitch.as_mut().is_some_and(|t| t.on_message(*m, now, animate)) && self.open.load(Ordering::Relaxed) {
                    return self.redraw();
                }
                Ok(())
            }
            WM_SPOTIFY_LOGIN => {
                // SAFETY: boîte créée par le fil de connexion pour ce message.
                let done = unsafe { Box::from_raw(msg.lParam.0 as *mut (String, Option<String>)) };
                self.on_spotify_login(done.0, done.1, msg.wParam.0)
            }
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
            music: self.music.as_ref(),
            youtube: self.youtube.as_ref(),
            live: Some(&self.live),
            twitch: self.twitch.as_ref(),
            apps: self.apps.as_ref(),
            now: self.now(),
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
        let smoked = self.layout.widgets.iter().any(|w| view::smoked(&w.kind) && w.style.liquid_glass.unwrap_or(true));
        let (blur, dim) = (self.layout.settings.blur_radius, self.layout.settings.dim);
        let gpu = self.gpu()?;
        let capture = gpu.bitmap(&image)?;
        // le verre se prépare sur la capture complète ; la copie processeur est ensuite libérée
        let backdrop = if advanced && glass { Some(create_backdrop(gpu, &image, scale as f64)?) } else { None };
        drop(image);
        let surface = Surface::new(gpu, hwnd, monitor.width as u32, monitor.height as u32, scale)?;
        let viewport = size(monitor.width / scale as f64, monitor.height / scale as f64);
        let mut backdrop = backdrop;
        if let Some(bd) = backdrop.as_mut().filter(|_| smoked) {
            bd.scene = Some(hub_render::smoked::scene_backdrop(gpu, &capture, (viewport.width, viewport.height), blur, dim)?);
        }
        self.backdrop = backdrop;
        self.screen = Some(Screen { monitor, scale, viewport, capture, background: None, surface, shown: false });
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
        // SAFETY: masque la fenêtre du hub et arrête la minuterie des horloges.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            if self.tick_timer != 0 {
                let _ = KillTimer(None, self.tick_timer);
            }
        }
        self.tick_timer = 0;
        self.pause_music();
        self.pause_feeds();
        if let Some(m) = &mut self.music {
            m.release(); // même sans ouverture : l'aperçu du geste dessine aussi les cartes
        }
        if let Some(y) = &mut self.youtube {
            y.release();
        }
        if let Some(t) = &mut self.twitch {
            t.release();
        }
        if let Some(a) = &mut self.apps {
            a.release();
        }
        for l in self.live.values_mut() {
            l.release();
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
        // une seconde : les horloges suivent l'heure (rien ne tourne quand le hub est fermé)
        if self.tick_timer == 0 {
            // SAFETY: minuterie du fil principal.
            self.tick_timer = unsafe { SetTimer(None, 0, 1000, None) };
        }
        self.last_tick = crate::widgets::tick_key(&self.cards, &crate::widgets::now());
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
        self.keyboard_card = None;
        self.tool_hover = None;
        self.cancel_preview_timer();
        self.hide_tip();
        self.tip = None;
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

    /// Fond final mis de côté une fois l'animation du fond finie : les images suivantes ne refont pas le flou.
    fn cache_background(&mut self) -> Result<()> {
        if self.anim.is_some_and(|(_, _, bg)| bg) {
            return Ok(());
        }
        let (blur, dim) = levels(&self.layout.settings, 1.0);
        let (Some(s), Some(gpu)) = (self.screen.as_mut(), self.gpu.as_ref()) else { return Ok(()) };
        if s.background.is_some() {
            return Ok(());
        }
        let (capture, vp) = (s.capture.clone(), s.viewport);
        let (w, h) = (s.monitor.width as u32, s.monitor.height as u32);
        s.background =
            Some(gpu.render_bitmap(w, h, s.scale, |_| draw_background(gpu, &capture, vp.width as f32, vp.height as f32, blur, dim))?);
        Ok(())
    }

    fn frame(&mut self) -> Result<()> {
        match self.draw_frame() {
            Err(e) if matches!(e.code().0 as u32, 0x88990012 | 0x88990013) && self.cards.iter().any(|c| c.spotify.is_some()) => {
                // Une liste ou un bitmap de l'ancien contexte ne peut pas être rejoué. Une seule nouvelle tentative.
                for state in self.cards.iter().filter_map(|c| c.spotify.as_ref()) {
                    state.invalidate();
                }
                if let Some(m) = self.music.as_mut() {
                    m.release();
                }
                self.draw_frame()
            }
            result => result,
        }
    }
    fn draw_frame(&mut self) -> Result<()> {
        self.cache_background()?;
        self.sync_music();
        self.sync_feeds()?;
        let now = self.now();
        if let (Some(m), Some(gpu), true) = (self.music.as_mut(), self.gpu.as_ref(), self.cards.iter().any(|c| c.spotify.is_some())) {
            m.upload(gpu)?;
        }
        self.cards.retain_mut(|c| !c.removing || c.animating(now)); // carte retirée : partie une fois effacée
        let Some(p) = self.painter() else {
            self.anim = None;
            return Ok(());
        };
        let s = self.screen.as_ref().expect("vérifié par painter");
        let open = self.open.load(Ordering::Relaxed);
        let t = crate::widgets::now();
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
            if self.layout.settings.private_view {
                hub_render::navigation::private_background(p.gpu, viewport)?;
                if open {
                    for c in &self.cards {
                        if !c.removing && matches!(c.kind.as_str(), "clock" | "timer" | "calendar") {
                            if hub_render::compact::custom(&c.kind, &c.options) == Some(2) {
                                hub_render::compact::surface(p.gpu, c.rect, &c.kind, 2, None, c.rect)?;
                            } else {
                                hub_render::navigation::private_card(p.gpu, c.rect)?;
                            }
                            crate::widgets::draw(&p, c, &t, now)?;
                        }
                    }
                    hub_render::chrome::draw_tooltip(
                        p.gpu,
                        viewport,
                        Point { x: 12., y: 10. },
                        "Mode privé · Ctrl + Maj + P pour quitter · Échap pour fermer",
                    )?;
                }
                return Ok(());
            }
            match (&s.background, animate_bg) {
                // SAFETY: dessin pendant BeginDraw.
                (Some(bg), false) => unsafe {
                    let full = windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
                        left: 0.0,
                        top: 0.0,
                        right: viewport.width as f32,
                        bottom: viewport.height as f32,
                    };
                    p.gpu.dc.DrawBitmap(
                        bg,
                        Some(&full),
                        1.0,
                        windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                        None,
                        None,
                    );
                },
                _ => draw_background(p.gpu, &s.capture, viewport.width as f32, viewport.height as f32, eased(blur), eased(dim))?,
            }
            if open {
                for c in &self.cards {
                    let base = c.scale.value(now);
                    let a = since_open.map_or((1.0, 0.0, 1.0), |t| {
                        let (o, dy, sc) = appear(t, c.delay, base);
                        (o, dy * (1. - (2. * c.rect.y + c.rect.height) / viewport.height), sc / base)
                        // le zoom d'édition est déjà dans la transformation de la carte
                    });
                    p.draw(c, now, a, parallax, edit, &t)?;
                    if !c.removing && self.keyboard_card.as_deref() == Some(c.id.as_str()) {
                        let r = c.rect;
                        hub_render::chrome::draw_focus(
                            p.gpu,
                            rect(r.x + c.dx.value(now) + parallax.x, r.y + c.dy.value(now) + parallax.y, r.width, r.height),
                            self.theme.corner_radius(&c.style),
                        )?;
                    }
                }
                draw_guides(p.gpu, viewport, &self.guides.0, &self.guides.1)?;
                hub_render::navigation::toolbar(p.gpu, viewport, edit, self.tool_hover)?;
                hub_render::smoked::scope(true, || draw_edit_bar(p.gpu, viewport, bar, enabled, hover))?;
                if let Some(card) = self.drag.as_ref().filter(|d| d.resize).and_then(|d| self.cards.iter().find(|c| c.id == d.id)) {
                    let r = card.rect;
                    hub_render::chrome::draw_tooltip(
                        p.gpu,
                        viewport,
                        Point { x: r.right() + 6., y: r.bottom() },
                        &format!("{:.0} × {:.0}", r.width, r.height),
                    )?;
                } else if let Some(t) = self.tip.as_ref().filter(|t| t.shown) {
                    hub_render::chrome::draw_tooltip(p.gpu, viewport, t.at, &t.text)?;
                }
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

    /// Animations des widgets : effets avancés et animations permis.
    fn widget_animations(&self) -> bool {
        self.layout.settings.advanced_graphics && self.animations()
    }

    /// Spotify est observé tant que le hub est ouvert avec au moins une carte Spotify, jamais autrement.
    /// Suspendre la file si plusieurs cartes ont des identifiants.
    fn sync_account(&mut self) {
        let Some(music) = self.music.as_mut() else { return };
        let account = crate::spotify::queue_owner(&self.layout.widgets).ok().flatten().and_then(|w| {
            let client = w.options.get("clientId").map(|c| c.trim().to_owned()).filter(|c| !c.is_empty())?;
            let refresh = hub_core::secret::unprotect(w.options.get("refresh").map(String::as_str));
            (!refresh.is_empty()).then(|| crate::spotify::Account { card: w.id.clone(), client, refresh })
        });
        music.set_account(account);
    }

    fn sync_music(&mut self) {
        let wanted = self.open.load(Ordering::Relaxed) && self.cards.iter().any(|c| c.spotify.is_some() && !c.removing);
        if !wanted {
            return self.pause_music();
        }
        if self.music_timer == 0 {
            let main = self.main_thread;
            let music = self.music.get_or_insert_with(|| {
                Music::new(Arc::new(move |m| {
                    let raw = Box::into_raw(Box::new(m));
                    // SAFETY: le fil principal reprend la boîte en traitant le message.
                    unsafe {
                        if PostThreadMessageW(main, WM_SPOTIFY, WPARAM(0), LPARAM(raw as isize)).is_err() {
                            drop(Box::from_raw(raw));
                        }
                    }
                }))
            });
            music.set_online_lyrics(self.layout.settings.online_lyrics);
            music.resume();
            self.sync_account();
            // SAFETY: minuterie du fil principal, arrêtée par pause_music.
            self.music_timer = unsafe { SetTimer(None, 0, 250, None) };
        }
    }

    /// Widgets à flux (YouTube) : relus à l'ouverture s'ils ont plus de 30 min, puis chaque minute on vérifie leur âge.
    fn sync_feeds(&mut self) -> Result<()> {
        let open = self.open.load(Ordering::Relaxed);
        self.sync_twitch(open)?;
        self.sync_apps()?;
        self.sync_live(open)?;
        if !self.layout.widgets.iter().any(|w| crate::youtube::is_youtube(&w.kind)) {
            return Ok(());
        }
        let (main, now, animate) = (self.main_thread, self.now(), self.widget_animations());
        let y = self.youtube.get_or_insert_with(|| {
            crate::youtube::YouTube::new(Arc::new(move |m| {
                let raw = Box::into_raw(Box::new(m));
                // SAFETY: le fil principal reprend la boîte en traitant le message.
                unsafe {
                    if PostThreadMessageW(main, WM_YOUTUBE, WPARAM(0), LPARAM(raw as isize)).is_err() {
                        drop(Box::from_raw(raw));
                    }
                }
            }))
        });
        y.sync(&self.layout.widgets);
        if open && self.feed_timer == 0 {
            y.resume(&self.layout.widgets);
            // SAFETY: minuterie du fil principal, arrêtée par pause_feeds.
            self.feed_timer = unsafe { SetTimer(None, 0, 60_000, None) };
        }
        for c in self.cards.iter().filter(|c| crate::youtube::is_youtube(&c.kind)) {
            y.reshape(c, now, animate);
        }
        y.prepare(&self.cards, self.gpu.as_ref())
    }

    /// Widgets à interface commune : créés avec leur carte, repris à l'ouverture, minuterie d'une seconde hub ouvert.
    fn sync_live(&mut self, open: bool) -> Result<()> {
        if !self.layout.widgets.iter().any(|w| crate::live::is_live(&w.kind)) && self.live.is_empty() {
            return Ok(());
        }
        let main = self.main_thread;
        self.live_post = Arc::new(move |card, payload| {
            let raw = Box::into_raw(Box::new((card, payload)));
            // SAFETY: le fil principal reprend la boîte en traitant le message.
            unsafe {
                if PostThreadMessageW(main, WM_LIVE, WPARAM(0), LPARAM(raw as isize)).is_err() {
                    drop(Box::from_raw(raw));
                }
            }
        });
        let widgets = &self.layout.widgets;
        self.live.retain(|id, _| widgets.iter().any(|w| w.id == *id && crate::live::is_live(&w.kind)));
        for w in widgets.iter().filter(|w| crate::live::is_live(&w.kind)) {
            if !self.live.contains_key(&w.id) {
                if let Some(mut l) = crate::live::create(&w.kind) {
                    l.apply(w, &self.live_post);
                    if open && self.live_timer != 0 {
                        l.resume(w, &self.live_post);
                    }
                    self.live.insert(w.id.clone(), l);
                }
            }
        }
        if open && self.live_timer == 0 {
            for w in widgets.iter() {
                if let Some(l) = self.live.get_mut(&w.id) {
                    l.resume(w, &self.live_post);
                }
            }
            // SAFETY: minuterie du fil principal, arrêtée par pause_feeds.
            self.live_timer = unsafe { SetTimer(None, 0, 1000, None) };
        }
        let motion = self.widget_animations();
        for l in self.live.values_mut() {
            l.motion(motion);
        }
        if let Some(gpu) = self.gpu.as_ref() {
            for l in self.live.values_mut() {
                l.upload(gpu)?;
            }
        }
        Ok(())
    }

    /// Programme la minuterie pour la prochaine échéance (aucun travail avant).
    fn schedule_due(&mut self) {
        let next = self.live.values().filter_map(|l| l.due()).min();
        // SAFETY: minuterie du fil principal.
        unsafe {
            if self.due_timer != 0 {
                let _ = KillTimer(None, self.due_timer);
                self.due_timer = 0;
            }
            if let Some(at) = next {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
                self.due_timer = SetTimer(None, 0, (at - now).clamp(1, u32::MAX as i64) as u32, None);
            }
        }
    }

    /// Suite d'une action sur un widget : options à garder, lien à ouvrir, infobulle, nouvelle image.
    fn apply_effect(&mut self, card: &str, e: crate::live::Effect) -> Result<()> {
        self.schedule_due();
        if let Some(o) = e.save {
            if let Some(w) = self.layout.widgets.iter_mut().find(|w| w.id == card) {
                w.options.extend(o);
                let options = w.options.clone();
                self.save();
                if let Some(c) = self.cards.iter_mut().find(|c| c.id == card) {
                    c.options = options;
                }
            }
        }
        if let Some(url) = e.open_url {
            let browser = self.layout.widgets.iter().find(|w| w.id == card).and_then(|w| w.options.get(hub_sys::browsers::OPTION).cloned());
            hub_sys::browsers::open(&url, browser.as_deref());
            self.close();
            return Ok(());
        }
        if e.close_hub {
            self.close();
            if let Some(f) = e.then {
                f();
            }
            return Ok(());
        }
        if let Some(t) = e.tip_now {
            let mut pt = POINT::default();
            // SAFETY: position de la souris ramenée dans la fenêtre du hub.
            unsafe {
                let _ = GetCursorPos(&mut pt);
                let _ = windows::Win32::Graphics::Gdi::ScreenToClient(self.hwnd, &mut pt);
            }
            let p = self.to_dip(Point { x: pt.x as f64, y: pt.y as f64 });
            self.set_tip_owned(t, p);
            if let Some(tip) = self.tip.as_mut() {
                tip.shown = true;
            }
            return self.redraw();
        }
        if e.redraw && self.open.load(Ordering::Relaxed) {
            return self.redraw();
        }
        Ok(())
    }

    /// Le widget qui a le clavier le rend (clic ailleurs, hub fermé).
    fn blur_live(&mut self, except: Option<&str>) -> Result<()> {
        let focused: Vec<String> =
            self.live.iter().filter(|(id, l)| l.has_focus() && Some(id.as_str()) != except).map(|(id, _)| id.clone()).collect();
        for id in focused {
            let e = self.live.get_mut(&id).map(|l| l.blur()).unwrap_or_default();
            self.apply_effect(&id, e)?;
        }
        self.sync_blink();
        Ok(())
    }

    /// Clignotement de la barre de saisie tant qu'un widget a le clavier.
    fn sync_blink(&mut self) {
        let want = self.live.values().any(|l| l.has_focus()) && self.open.load(Ordering::Relaxed);
        // SAFETY: minuterie du fil principal.
        unsafe {
            if want && self.blink_timer == 0 {
                self.blink_timer = SetTimer(None, 0, GetCaretBlinkTime().max(200), None);
            } else if !want && self.blink_timer != 0 {
                let _ = KillTimer(None, self.blink_timer);
                self.blink_timer = 0;
            }
        }
    }

    fn live_ctx(&self, card: &str) -> Option<(f64, bool, usize)> {
        let i = self.cards.iter().position(|c| c.id == card)?;
        Some((self.now(), self.widget_animations(), i))
    }

    fn on_char(&mut self, c: char) -> Result<()> {
        if self.layout.settings.private_view {
            return Ok(());
        }
        let Some(id) = self.live.iter().find(|(_, l)| l.has_focus()).map(|(id, _)| id.clone()) else { return Ok(()) };
        let Some((now, animate, i)) = self.live_ctx(&id) else { return Ok(()) };
        let e = {
            let x = crate::live::Ctx { now, animate, card: &self.cards[i], double: false };
            match self.live.get_mut(&id) {
                Some(l) => l.char(c, &x),
                None => return Ok(()),
            }
        };
        self.apply_effect(&id, e)
    }

    /// Applications : icônes lues une fois par liste choisie (même hub fermé, comme le C# qui les lit à la création).
    fn sync_apps(&mut self) -> Result<()> {
        if !self.layout.widgets.iter().any(|w| crate::apps::is_apps(&w.kind)) {
            return Ok(());
        }
        let main = self.main_thread;
        let a = self.apps.get_or_insert_with(|| {
            crate::apps::Apps::new(Arc::new(move |m| {
                let raw = Box::into_raw(Box::new(m));
                // SAFETY: le fil principal reprend la boîte en traitant le message.
                unsafe {
                    if PostThreadMessageW(main, WM_APPS, WPARAM(0), LPARAM(raw as isize)).is_err() {
                        drop(Box::from_raw(raw));
                    }
                }
            }))
        });
        a.sync(&self.layout.widgets);
        match self.gpu.as_ref() {
            Some(gpu) => a.upload(gpu),
            None => Ok(()),
        }
    }

    fn sync_twitch(&mut self, open: bool) -> Result<()> {
        if !self.layout.widgets.iter().any(|w| crate::twitch::is_twitch(&w.kind)) {
            return Ok(());
        }
        let (main, now, animate) = (self.main_thread, self.now(), self.widget_animations());
        let t = self.twitch.get_or_insert_with(|| {
            crate::twitch::Twitch::new(Arc::new(move |m| {
                let raw = Box::into_raw(Box::new(m));
                // SAFETY: le fil principal reprend la boîte en traitant le message.
                unsafe {
                    if PostThreadMessageW(main, WM_TWITCH, WPARAM(0), LPARAM(raw as isize)).is_err() {
                        drop(Box::from_raw(raw));
                    }
                }
            }))
        });
        t.sync(&self.layout.widgets);
        if open && self.twitch_timer == 0 {
            t.refresh(&self.layout.widgets);
            // SAFETY: minuterie du fil principal, arrêtée par pause_feeds.
            self.twitch_timer = unsafe { SetTimer(None, 0, crate::twitch::REFRESH_MS, None) };
        }
        for c in self.cards.iter().filter(|c| crate::twitch::is_twitch(&c.kind)) {
            t.reshape(c, now, animate);
        }
        t.prepare(&self.cards, self.gpu.as_ref())
    }

    /// Suspend les flux et conserve les modifications en cours.
    fn pause_feeds(&mut self) {
        // SAFETY: minuteries créées par sync_live et sync_blink.
        unsafe {
            if self.live_timer != 0 {
                let _ = KillTimer(None, self.live_timer);
            }
            if self.blink_timer != 0 {
                let _ = KillTimer(None, self.blink_timer);
            }
        }
        (self.live_timer, self.blink_timer) = (0, 0);
        let ids: Vec<String> = self.live.keys().cloned().collect();
        for id in ids {
            if let Some(o) = self.live.get_mut(&id).and_then(|l| l.pause()) {
                if let Some(w) = self.layout.widgets.iter_mut().find(|w| w.id == id) {
                    w.options.extend(o);
                }
                self.save();
            }
        }
        if self.twitch_timer != 0 {
            // SAFETY: minuterie créée par sync_twitch.
            unsafe {
                let _ = KillTimer(None, self.twitch_timer);
            }
            self.twitch_timer = 0;
        }
        if let Some(t) = &mut self.twitch {
            t.pause();
        }
        if self.feed_timer != 0 {
            // SAFETY: minuterie créée par sync_feeds.
            unsafe {
                let _ = KillTimer(None, self.feed_timer);
            }
            self.feed_timer = 0;
        }
        self.pressed_link = None;
        let Some(y) = &mut self.youtube else { return };
        y.pause();
    }

    fn pause_music(&mut self) {
        if self.music_timer != 0 {
            // SAFETY: minuterie créée par sync_music.
            unsafe {
                let _ = KillTimer(None, self.music_timer);
            }
            self.music_timer = 0;
            self.pressed = None;
            let now = self.now();
            if let Some(m) = &mut self.music {
                m.pause(now);
            }
        }
    }

    /// Élément cliquable d'un widget sous la souris (hors mode édition).
    fn widget_hit(&self, i: usize, p: Point) -> Option<(Hit, Rect)> {
        let c = &self.cards[i];
        c.spotify.as_ref()?.hit(crate::widgets::content_point(c, self.in_card(c, p)))
    }

    /// Élément cliquable d'un widget YouTube ou Twitch sous la souris.
    fn link_hit(&self, i: usize, p: Point) -> Option<Link> {
        let c = &self.cards[i];
        let local = crate::widgets::content_point(c, self.in_card(c, p));
        if crate::youtube::is_youtube(&c.kind) {
            self.youtube.as_ref()?.hit(&c.id, local).map(Link::YouTube)
        } else if crate::twitch::is_twitch(&c.kind) {
            self.twitch.as_ref()?.hit(&c.id, local).map(Link::Twitch)
        } else if crate::apps::is_apps(&c.kind) {
            self.apps.as_ref()?.hit(&c.id, local).map(Link::App)
        } else if let Some(l) = self.live.get(&c.id) {
            l.hit(local).map(Link::Live)
        } else {
            None
        }
    }

    /// Molette : fait défiler les vidéos de la carte sous la souris.
    fn on_wheel(&mut self, screen: Point, delta: i32) -> Result<()> {
        if self.layout.settings.private_view {
            return Ok(());
        }
        if !self.open.load(Ordering::Relaxed) || self.edit {
            return Ok(());
        }
        let mut pt = POINT { x: screen.x as i32, y: screen.y as i32 };
        // SAFETY: point de l'écran ramené dans la fenêtre du hub.
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::ScreenToClient(self.hwnd, &mut pt);
        }
        let p = self.to_dip(Point { x: pt.x as f64, y: pt.y as f64 });
        let Some(i) = self.card_at(p) else { return Ok(()) };
        let c = &self.cards[i];
        let (id, local) = (c.id.clone(), crate::widgets::content_point(c, self.in_card(c, p)));
        let (now, animate) = (self.now(), self.widget_animations());
        let moved = self.youtube.as_mut().is_some_and(|y| y.wheel(&id, local, delta))
            || self.twitch.as_mut().is_some_and(|t| t.wheel(&id, local, delta, now, animate))
            || self.apps.as_mut().is_some_and(|a| a.wheel(&id, delta, now, animate));
        if !moved && self.live.contains_key(&id) {
            let e = {
                let x = crate::live::Ctx { now, animate, card: &self.cards[i], double: false };
                self.live.get_mut(&id).map(|l| l.wheel(local, delta, &x)).unwrap_or_default()
            };
            return self.apply_effect(&id, e);
        }
        if moved {
            return self.redraw();
        }
        Ok(())
    }

    /// Avance dans le morceau pendant que la barre est tenue.
    fn drag_bar(&mut self, id: &str, p: Point) {
        let Some(c) = self.cards.iter().find(|c| c.id == id) else { return };
        let x = crate::widgets::content_point(c, self.in_card(c, p)).x;
        let f = c.spotify.as_ref().and_then(|s| s.bar()).map(|bar| bar_fraction(bar, x));
        if let (Some(m), Some(f)) = (&mut self.music, f) {
            m.drag(Some(f));
        }
    }

    fn press_widget(&mut self, id: &str, hit: Hit, down: bool) {
        let (now, animate) = (self.now(), self.widget_animations());
        if let Some(s) = self.cards.iter_mut().find(|c| c.id == id).and_then(|c| c.spotify.as_mut()) {
            s.press(hit, down, now, animate);
        }
    }

    /// Bouton ou barre relâché ; `at` absent : la souris a été reprise par une autre fenêtre, rien n'est déclenché.
    fn release_widget(&mut self, id: String, hit: Hit, at: Option<Point>) -> Result<()> {
        // SAFETY: fin de la capture de la souris.
        unsafe {
            let _ = ReleaseCapture();
        }
        self.press_widget(&id, hit, false);
        if hit == Hit::Bar {
            if let Some(m) = &mut self.music {
                if let Some(f) = m.dragging().filter(|_| at.is_some()) {
                    m.command(MediaCommand::Seek(f));
                }
                m.drag(None);
            }
        } else if let (Some(p), Some(i)) = (at, self.cards.iter().position(|c| c.id == id)) {
            // comme un bouton : relâché ailleurs, le clic est annulé
            if self.widget_hit(i, p).is_some_and(|(h, _)| h == hit) {
                if let Some(m) = &self.music {
                    m.command(match hit {
                        Hit::Prev => MediaCommand::Previous,
                        Hit::Next => MediaCommand::Next,
                        _ => MediaCommand::Toggle,
                    });
                }
            }
        }
        self.redraw()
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
        Point { x: cx + (p.x - cx - ox) / (s * c.stretch_x.value(now)), y: cy + (p.y - cy - oy) / (s * c.stretch_y.value(now)) }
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
                if remove_button_rect(c.rect).contains(local)
                    || hub_render::chrome::settings_target(c.rect).is_some_and(|r| r.contains(local))
                {
                    Some(IDC_HAND)
                } else if grip_rect(c.rect).contains(local) {
                    Some(IDC_SIZENWSE)
                } else {
                    c.rect.contains(local).then_some(IDC_SIZEALL)
                }
            })
        } else if self.card_at(p).is_some_and(
            |i| matches!(self.link_hit(i, p), Some(Link::Live(h)) if self.live.get(&self.cards[i].id).is_some_and(|l| l.text_cursor(h))),
        ) {
            Some(IDC_IBEAM)
        } else if self.pressed.is_some()
            || self.pressed_link.is_some()
            || self.card_at(p).is_some_and(|i| self.widget_hit(i, p).is_some() || self.link_hit(i, p).is_some())
        {
            Some(IDC_HAND)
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

    fn profile_slot(&mut self, slot: usize, store: bool) -> Result<()> {
        let Some(v) = self.viewport() else { return Ok(()) };
        let profile = &mut self.layout.settings.layout_slots[slot];
        let status = if store {
            *profile = self.layout.widgets.iter().map(|w| (w.id.clone(), hub_core::geometry::preferred_placement(w))).collect();
            self.save();
            "mémorisé"
        } else if profile.is_empty() {
            "vide — Ctrl + Maj + F1/F2/F3 pour enregistrer"
        } else {
            let mut found = false;
            for w in &mut self.layout.widgets {
                if let Some(pos) = profile.get(&w.id) {
                    w.placement = Some(*pos);
                    let r = view::place(w, v);
                    from_viewport(w, r, v);
                    found = true;
                }
            }
            if found {
                self.relayout_gliding()?;
                self.commit();
                "appliqué"
            } else {
                "sans widget commun"
            }
        };
        self.set_tip_owned(format!("Profil {} · {status}", slot + 1), Point { x: v.width / 2. - 60., y: 40. });
        if let Some(t) = self.tip.as_mut() {
            t.shown = true;
        }
        self.redraw()
    }

    fn on_key(&mut self, vk: u16) -> Result<()> {
        if self.picker.is_some() || !self.forms.is_empty() {
            return Ok(());
        }
        let ctrl = key_down(VK_CONTROL.0);
        if ctrl
            && vk == 0x50
            && key_down(VK_SHIFT.0)
            && self.drag.is_none()
            && self.pressed.is_none()
            && self.pressed_link.is_none()
            && self.menu.is_none()
        {
            self.blur_live(None)?;
            self.keyboard_card = None;
            self.hide_tip();
            self.set_edit_mode(false);
            self.layout.settings.private_view = !self.layout.settings.private_view;
            self.save();
            return self.redraw();
        }
        if self.layout.settings.private_view {
            if vk == VK_ESCAPE.0 {
                self.close();
            }
            if ctrl && vk == 0xbc {
                return self.open_form(FormKind::HubSettings);
            }
            return Ok(());
        }
        // Échap quitte la saisie avant le mode édition ou le Hub.
        if vk == VK_ESCAPE.0 && self.live.values().any(|l| l.has_focus()) {
            self.blur_live(None)?;
            return self.redraw();
        }
        if vk != VK_ESCAPE.0 {
            if let Some(id) = self.live.iter().find(|(_, l)| l.has_focus()).map(|(id, _)| id.clone()) {
                if let Some((now, animate, i)) = self.live_ctx(&id) {
                    let shift = key_down(VK_SHIFT.0);
                    let e = {
                        let x = crate::live::Ctx { now, animate, card: &self.cards[i], double: false };
                        self.live.get_mut(&id).and_then(|l| l.key(vk, ctrl, shift, &x))
                    };
                    if let Some(e) = e {
                        return self.apply_effect(&id, e);
                    }
                    if !ctrl {
                        return Ok(()); // les lettres arrivent par WM_CHAR, pas en raccourcis du hub (E…)
                    }
                }
            }
        }
        if self.menu.is_some() || self.drag.is_some() || self.pressed_link.is_some() {
            return Ok(());
        }
        if ctrl && (0x70..=0x72).contains(&vk) && self.pressed.is_none() {
            self.blur_live(None)?;
            return self.profile_slot((vk - 0x70) as usize, key_down(VK_SHIFT.0));
        }
        if ctrl && vk == 0x4e {
            self.blur_live(None)?;
            return self.open_picker();
        }
        if ctrl && vk == 0xbc {
            self.blur_live(None)?;
            return self.open_form(FormKind::HubSettings);
        }
        if !self.edit && !self.live.values().any(|l| l.has_focus()) {
            if vk == 9 && !ctrl {
                let cards: Vec<_> = self.cards.iter().filter(|c| !c.removing).collect();
                let n = cards.len();
                if n == 0 {
                    return Ok(());
                }
                let prev = key_down(VK_SHIFT.0);
                let pos = cards.iter().position(|c| Some(&c.id) == self.keyboard_card.as_ref());
                let i = pos.map_or(if prev { n - 1 } else { 0 }, |i| if prev { (i + n - 1) % n } else { (i + 1) % n });
                self.keyboard_card = Some(cards[i].id.clone());
                self.hide_tip();
                return self.redraw();
            }
            if let Some(id) = self.keyboard_card.clone() {
                if let Some((now, animate, i)) = self.live_ctx(&id) {
                    let c = &self.cards[i];
                    if vk == 0x71 {
                        return self.on_menu_choice(0, &id);
                    }
                    if crate::apps::is_apps(&c.kind) && !ctrl {
                        if vk == 37 || vk == 39 {
                            if let Some(apps) = &mut self.apps {
                                apps.wheel(&id, if vk == 37 { 120 } else { -120 }, now, animate);
                            }
                            return self.redraw();
                        }
                        if vk == 13 {
                            if let Some(app) = self.apps.as_ref().and_then(|a| a.selected_app(&id)) {
                                if hub_sys::shell_apps::launch(app) {
                                    self.close();
                                } else {
                                    crate::message("Hub", "Impossible d’ouvrir cette application.");
                                }
                            }
                            return Ok(());
                        }
                    }
                    if c.kind == "calendar" || c.kind == "launcher" {
                        let x = crate::live::Ctx { now, animate, card: c, double: false };
                        if let Some(e) = self.live.get_mut(&id).and_then(|l| l.key(vk, ctrl, key_down(VK_SHIFT.0), &x)) {
                            return self.apply_effect(&id, e);
                        }
                    }
                }
            }
        }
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
        if self.layout.settings.private_view {
            return Ok(());
        }
        if self.keyboard_card.take().is_some() {
            self.redraw()?;
        }
        if !self.open.load(Ordering::Relaxed) {
            return Ok(());
        }
        if self.tip.as_ref().is_some_and(|t| t.shown) {
            self.hide_tip();
            self.redraw()?;
        } else {
            self.hide_tip();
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
                if hub_render::chrome::settings_target(c.rect).is_some_and(|r| r.contains(local)) {
                    let id = c.id.clone();
                    return self.on_menu_choice(0, &id);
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
        let Some(i) = self.card_at(p) else {
            self.close();
            return Ok(());
        };
        let link = self.link_hit(i, p).filter(|_| !self.edit);
        let card_id = self.cards[i].id.clone();
        self.blur_live(if matches!(link, Some(Link::Live(_))) { Some(card_id.as_str()) } else { None })?;
        if let Some(Link::Live(h)) = link {
            let local = crate::widgets::content_point(&self.cards[i], self.in_card(&self.cards[i], p));
            let (now, animate, double) = (self.now(), self.widget_animations(), self.double);
            let e = {
                let x = crate::live::Ctx { now, animate, card: &self.cards[i], double };
                self.live.get_mut(&card_id).map(|l| l.press(h, local, &x)).unwrap_or_default()
            };
            // SAFETY: capture de la souris jusqu'au relâchement.
            unsafe {
                SetCapture(self.hwnd);
            }
            self.pressed_link = Some((card_id.clone(), Link::Live(h)));
            self.sync_blink();
            return self.apply_effect(&card_id, e);
        }
        if let Some(link) = link {
            let (id, now, animate) = (self.cards[i].id.clone(), self.now(), self.widget_animations());
            let pressed = match link {
                // ces éléments réagissent dès l'appui (la carte se tasse un peu au clic, ils pouvaient glisser sous la souris)
                Link::YouTube(hub_render::youtube::Hit::Chip(k)) => {
                    self.youtube.as_mut().is_some_and(|y| y.choose_chip(&id, k, now, animate))
                }
                Link::Twitch(h @ (hub_render::twitch::Hit::Arrow(_) | hub_render::twitch::Hit::LiveAvatar(_))) => {
                    self.twitch.as_mut().is_some_and(|t| t.press(&id, h, now, animate))
                }
                _ => {
                    // SAFETY: capture de la souris jusqu'au relâchement.
                    unsafe {
                        SetCapture(self.hwnd);
                    }
                    self.pressed_link = Some((id, link));
                    false
                }
            };
            return if pressed { self.redraw() } else { Ok(()) };
        }
        if let Some((hit, _)) = self.widget_hit(i, p).filter(|_| !self.edit) {
            let id = self.cards[i].id.clone();
            // SAFETY: capture de la souris pendant que le bouton ou la barre est tenu.
            unsafe {
                SetCapture(self.hwnd);
            }
            if hit == Hit::Bar {
                self.drag_bar(&id, p);
            } else {
                self.press_widget(&id, hit, true);
            }
            self.pressed = Some((id, hit));
            return self.redraw();
        }
        Ok(())
    }

    fn on_mouse_move(&mut self, p: Point) -> Result<()> {
        if self.layout.settings.private_view {
            return Ok(());
        }
        if !self.open.load(Ordering::Relaxed) {
            return Ok(());
        }
        let p = self.to_dip(p);
        let Some(viewport) = self.viewport() else { return Ok(()) };
        if self.drag.is_some() {
            return self.drag_to(p, viewport);
        }
        if let Some((card, Link::Live(h))) = self.pressed_link.clone() {
            let Some(i) = self.cards.iter().position(|c| c.id == card) else { return Ok(()) };
            let local = crate::widgets::content_point(&self.cards[i], self.in_card(&self.cards[i], p));
            let (now, animate) = (self.now(), self.widget_animations());
            let e = {
                let x = crate::live::Ctx { now, animate, card: &self.cards[i], double: false };
                self.live.get_mut(&card).map(|l| l.drag(h, local, &x)).unwrap_or_default()
            };
            return self.apply_effect(&card, e);
        }
        if let Some((id, Hit::Bar)) = self.pressed.clone() {
            self.drag_bar(&id, p);
            return self.redraw();
        }
        let now = self.now();
        let animate = self.layout.settings.advanced_graphics && self.animations();
        // reflet sous la souris : la carte survolée s'éclaire (135 ms), les autres s'éteignent (220 ms)
        self.tool_hover = view::buttons(viewport).iter().position(|(r, _, _)| r.contains(p));
        let hovered = self.card_at(p).filter(|_| self.tool_hover.is_none());
        let hover_hit = hovered.filter(|_| !self.edit).and_then(|i| self.widget_hit(i, p)).map(|(h, _)| h);
        let fades = self.animations();
        for i in 0..self.cards.len() {
            let local = self.in_card(&self.cards[i], p);
            if let Some(s) = self.cards[i].spotify.as_mut() {
                let inside = Some(i) == hovered;
                s.set_hover(hover_hit.filter(|_| inside), now, fades);
                s.pointer_inside(inside, now, fades);
            }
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
        let link = hovered.filter(|_| !self.edit).and_then(|i| self.link_hit(i, p));
        let link_tip = match (link, hovered) {
            (Some(Link::YouTube(hub_render::youtube::Hit::Video(k))), Some(i)) => {
                let c = &self.cards[i];
                self.youtube.as_ref().and_then(|y| y.video_title(&c.id, k, &c.options))
            }
            (Some(Link::Twitch(h)), Some(i)) => self.twitch.as_ref().and_then(|t| t.tip(&self.cards[i].id, h)),
            (Some(Link::App(k)), Some(i)) => self.apps.as_ref().and_then(|a| a.name(&self.cards[i].id, k)),
            (Some(Link::Live(h)), Some(i)) => self.live.get(&self.cards[i].id).and_then(|l| l.tip(h)),
            _ => None,
        };
        for i in 0..self.cards.len() {
            let here = |l: Option<Link>| if Some(i) == hovered { l } else { None };
            let (id, options, kind) = (self.cards[i].id.clone(), self.cards[i].options.clone(), self.cards[i].kind.clone());
            if crate::youtube::is_youtube(&kind) {
                let k = match here(link) {
                    Some(Link::YouTube(hub_render::youtube::Hit::Video(k))) => Some(k),
                    _ => None,
                };
                if let Some(y) = &mut self.youtube {
                    y.hover(&id, k, &options, now, fades);
                }
            } else if crate::twitch::is_twitch(&kind) {
                let h = match here(link) {
                    Some(Link::Twitch(h)) => Some(h),
                    _ => None,
                };
                if let Some(t) = &mut self.twitch {
                    t.hover(&id, h, now, fades);
                }
            } else if self.live.contains_key(&id) {
                let h = match here(link) {
                    Some(Link::Live(h)) => Some(h),
                    _ => None,
                };
                let local = crate::widgets::content_point(&self.cards[i], self.in_card(&self.cards[i], p));
                let x = crate::live::Ctx { now, animate: fades, card: &self.cards[i], double: false };
                if let Some(l) = self.live.get_mut(&id) {
                    l.hover(h, local, &x);
                }
            }
        }
        let text = self.tip_text(p, viewport, hover_hit);
        match link_tip {
            Some(t) => self.set_tip_owned(t, p),
            None => self.set_tip(text, p),
        }
        self.redraw()
    }

    /// Aide au survol, y compris pour les actions momentanément indisponibles.
    fn tip_text(&self, p: Point, viewport: Size, spotify: Option<Hit>) -> Option<&'static str> {
        if let Some((_, b, _)) = view::buttons(viewport).into_iter().find(|(r, _, _)| r.contains(p)) {
            return Some(match b {
                Button::Edit => "Modifier la disposition (E) · Alt pour déplacer librement",
                Button::Add => "Ajouter un widget (Ctrl + N)",
                Button::Templates => "Modèles d'agencement",
                Button::Settings => "Réglages du Hub (Ctrl + ,)",
                Button::Close => "Masquer le Hub (Échap)",
            });
        }
        if self.edit {
            return match self.bar_hover {
                Some(EditAction::Undo) => Some(if self.history.can_undo() {
                    "Annuler la dernière modification (Ctrl + Z)"
                } else {
                    "Aucune modification à annuler"
                }),
                Some(EditAction::Redo) => {
                    Some(if self.history.can_redo() { "Rétablir la modification (Ctrl + Y)" } else { "Aucune modification à rétablir" })
                }
                Some(EditAction::Done) => Some("Terminer la modification du bureau"),
                None => self.card_at(p).and_then(|i| {
                    let c = &self.cards[i];
                    hub_render::chrome::settings_target(c.rect).filter(|r| r.contains(self.in_card(c, p))).map(|_| "Réglages du widget")
                }),
            };
        }
        spotify.map(|h| match h {
            Hit::Prev => "Précédent",
            Hit::Play => "Lecture / pause",
            Hit::Next => "Suivant",
            Hit::Bar => "Clique ou glisse pour avancer dans le morceau",
        })
    }

    fn set_tip(&mut self, text: Option<&'static str>, at: Point) {
        self.set_tip_text(text.map(String::from), at);
    }

    fn set_tip_owned(&mut self, text: String, at: Point) {
        self.set_tip_text(Some(text), at);
    }

    /// Nouvel élément survolé : l'infobulle repart de zéro ; même élément : elle reste où elle est.
    fn set_tip_text(&mut self, text: Option<String>, at: Point) {
        if text.is_some() && self.tip.as_ref().map(|t| &t.text) == text.as_ref() {
            if let Some(t) = self.tip.as_mut().filter(|t| !t.shown && !t.done) {
                t.at = at;
            }
            return;
        }
        self.kill_tip_timer();
        self.tip = text.map(|text| Tip { text, at, shown: false, done: false });
        if self.tip.is_some() {
            // SAFETY: minuterie du fil principal, arrêtée par kill_tip_timer.
            self.tip_timer = unsafe { SetTimer(None, 0, TIP_SHOW_MS, None) };
        }
    }

    fn kill_tip_timer(&mut self) {
        if self.tip_timer != 0 {
            // SAFETY: minuterie créée par set_tip.
            unsafe {
                let _ = KillTimer(None, self.tip_timer);
            }
            self.tip_timer = 0;
        }
    }

    /// Clic, fermeture : l'infobulle disparaît jusqu'au prochain élément.
    fn hide_tip(&mut self) {
        self.kill_tip_timer();
        if let Some(t) = self.tip.as_mut() {
            (t.shown, t.done) = (false, true);
        }
    }

    /// `at` absent : la capture de la souris a été perdue.
    fn on_mouse_up(&mut self, at: Option<Point>) -> Result<()> {
        if let Some((card, link)) = self.pressed_link.take() {
            // SAFETY: fin de la capture de la souris.
            unsafe {
                let _ = ReleaseCapture();
            }
            let at = at.map(|p| self.to_dip(p));
            let i = self.cards.iter().position(|c| c.id == card);
            let still = matches!((at, i), (Some(p), Some(i)) if self.link_hit(i, p) == Some(link));
            let options = self.cards.iter().find(|c| c.id == card).map(|c| c.options.clone()).unwrap_or_default();
            if let Link::Live(h) = link {
                let local = match (at, i) {
                    (Some(p), Some(i)) => crate::widgets::content_point(&self.cards[i], self.in_card(&self.cards[i], p)),
                    _ => Point::default(),
                };
                let Some(i) = i else { return Ok(()) };
                let (now, animate) = (self.now(), self.widget_animations());
                let e = {
                    let x = crate::live::Ctx { now, animate, card: &self.cards[i], double: false };
                    self.live.get_mut(&card).map(|l| l.release_press(h, still, local, &x)).unwrap_or_default()
                };
                return self.apply_effect(&card, e);
            }
            if let (true, Link::App(k)) = (still, link) {
                let (now, animate) = (self.now(), self.widget_animations());
                let Some(id) = self.apps.as_mut().and_then(|a| a.click(&card, k, now, animate)) else { return self.redraw() };
                if hub_sys::shell_apps::launch(&id) {
                    self.close();
                } else if let Some(p) = at {
                    // affichée tout de suite, comme le ToolTip ouvert par le C#
                    self.set_tip_owned("Impossible d'ouvrir cette application".into(), p);
                    if let Some(t) = self.tip.as_mut() {
                        t.shown = true;
                    }
                    return self.redraw();
                }
                return Ok(());
            }
            let url = match link {
                Link::YouTube(hub_render::youtube::Hit::Video(k)) if still => {
                    let opened = self.youtube.as_mut().and_then(|y| y.open_video(&card, k, &options));
                    opened.map(|(url, ids)| {
                        if let Some(w) = self.layout.widgets.iter_mut().find(|w| w.id == card) {
                            w.options.insert("openedVideos".into(), ids);
                            self.save();
                        }
                        url
                    })
                }
                Link::Twitch(h) => self.twitch.as_ref().and_then(|t| t.link(&card, h)),
                Link::YouTube(_) | Link::App(_) | Link::Live(_) => None,
            };
            if let (true, Some(url)) = (still, url) {
                hub_sys::browsers::open(&url, options.get(hub_sys::browsers::OPTION).map(String::as_str));
                self.close();
            }
            return Ok(());
        }
        if let Some((id, hit)) = self.pressed.take() {
            let at = at.map(|p| self.to_dip(p));
            return self.release_widget(id, hit, at);
        }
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
            c.reshape();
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
            c.reshape();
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
        self.keyboard_card = None;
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
        self.sync_account();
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
        self.rebuild_cards(&added)?;
        self.sync_account();
        self.save();
        self.redraw()
    }

    // ---------------- boîtes de dialogue à formulaire ----------------

    fn open_form(&mut self, kind: FormKind) -> Result<()> {
        let Some((monitor, scale)) = self.screen.as_ref().map(|s| (s.monitor, s.scale)) else { return Ok(()) };
        let mut pages = Vec::new();
        let form = match &kind {
            FormKind::HubSettings => {
                let version = hub_sys::updater::current().to_string();
                pages = hub_render::settings::hub_pages(
                    &self.layout.settings,
                    self.config.touches_system && hub_sys::autostart::is_enabled(),
                    &version,
                    self.config.hotkey_override.map(|k| if self.registered.is_some() { k } else { "indisponible" }),
                );
                pages[if self.layout.settings.first_run_done { 0 } else { 3 }].clone()
            }
            FormKind::Uninstall => hub_render::forms::uninstall(hub_sys::uninstall::DELETES_EXE),
            FormKind::AppChooser(c) => c.form(),
            FormKind::WidgetSettings { id, tab, part, options, login, .. } => {
                let (id, tab, part, options, login) = (id.clone(), *tab, *part, options.clone(), login.clone());
                match self.widget_settings_form(&id, tab, part, &options, &login)? {
                    Some(f) => f,
                    None => return Ok(()),
                }
            }
            FormKind::Templates { .. } => hub_render::forms::templates()?,
            FormKind::Update { info, .. } => update_form(info, None, true, true, "Non, plus tard"),
        };
        let mut f = FormWindow::open(self.hwnd, Some(dialog_proc), monitor, scale, form)?;
        f.hub_pages = pages;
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
                let chooser = match &kind {
                    FormKind::AppChooser(c) => Some(c),
                    _ => None,
                };
                let mut paint = |id: &str, k: usize, r: Rect| {
                    if let Some(c) = chooser {
                        return c.draw_icon(gpu, k, r);
                    }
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
            Event::Row(_, _) if !matches!(self.forms[i].0, FormKind::AppChooser(_)) => {}
            Event::Row(list, k) => {
                debug_assert_eq!(list, "apps");
                if let FormKind::AppChooser(c) = &mut self.forms[i].0 {
                    c.toggle(k);
                    let f = c.form();
                    self.forms[i].1.set_form(f);
                }
                self.draw_form(i)?;
            }
            Event::Changed("search") if matches!(self.forms[i].0, FormKind::AppChooser(_)) => {
                let q = self.forms[i].1.text("search");
                if let FormKind::AppChooser(c) = &mut self.forms[i].0 {
                    c.query = q;
                    let f = c.form();
                    self.forms[i].1.set_form(f);
                    self.forms[i].1.reset_list();
                }
                self.draw_form(i)?;
            }
            Event::Tab(k) if is_settings => {
                self.forms[i].1.switch_page(k);
                self.draw_form(i)?;
            }
            Event::Tab(k) => {
                if let FormKind::WidgetSettings { tab, .. } = &mut self.forms[i].0 {
                    *tab = k;
                }
                self.rebuild_widget_form(i)?;
            }
            Event::Changed(id) if matches!(self.forms[i].0, FormKind::WidgetSettings { .. }) => self.on_widget_form_change(i, id)?,
            Event::Button(id) if matches!(self.forms[i].0, FormKind::WidgetSettings { .. }) && id != "ok" => {
                self.on_widget_form_change(i, id)?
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
                let FormKind::WidgetSettings { id, snapshot, .. } = &self.forms[i].0 else { return Ok(true) };
                let (id, snapshot) = (id.clone(), snapshot.clone());
                self.close_form(i);
                if let Some(w) = self.layout.widgets.iter_mut().find(|w| w.id == id) {
                    snapshot.restore_style(w);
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
                FormKind::AppChooser(ref c) => {
                    // la liste choisie va dans les options en attente de la carte (Enregistrer des réglages)
                    let (card, json) = (c.card.clone(), hub_core::apps::serialize(&c.chosen));
                    self.close_form(i);
                    let settings = self.forms.iter().position(|(k, _)| matches!(k, FormKind::WidgetSettings { id, .. } if *id == card));
                    if let Some(j) = settings {
                        if let FormKind::WidgetSettings { options, .. } = &mut self.forms[j].0 {
                            options.insert("apps".into(), json);
                        }
                        self.rebuild_widget_form(j)?;
                    }
                }
                FormKind::HubSettings => {
                    if self.config.hotkey_override.is_none() {
                        let key = self.forms[i].1.text("hotkey").trim().to_owned();
                        if !self.register_hotkey(&key) {
                            crate::message(
                                "Hub • Raccourci invalide ou déjà utilisé",
                                "Choisis une autre combinaison. Le raccourci précédent est conservé.",
                            );
                            return Ok(true);
                        }
                        self.layout.settings.open_hotkey = key;
                    }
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
                FormKind::WidgetSettings { ref id, ref options, ref snapshot, .. } => {
                    // les options du widget s'appliquent à l'enregistrement (ApplyOptions)
                    let (id, options, snapshot) = (id.clone(), options.clone(), snapshot.clone());
                    self.close_form(i);
                    if let Some(w) = self.layout.widgets.iter_mut().find(|w| w.id == id) {
                        snapshot.merge_options(w, &options);
                    }
                    self.refresh_card(&id)?;
                    self.save();
                    self.sync_account();
                    if let (Some(y), Some(w)) = (self.youtube.as_mut(), self.layout.widgets.iter().find(|w| w.id == id)) {
                        if crate::youtube::is_youtube(&w.kind) {
                            y.apply_options(w);
                        }
                    }
                    if let (Some(l), Some(w)) = (self.live.get_mut(&id), self.layout.widgets.iter().find(|w| w.id == id)) {
                        l.apply(w, &self.live_post);
                    }
                    if let (Some(t), Some(w)) = (self.twitch.as_mut(), self.layout.widgets.iter().find(|w| w.id == id)) {
                        if crate::twitch::is_twitch(&w.kind) {
                            t.apply_options(w);
                        }
                    }
                }
            },
            Event::Button(id) if is_settings && id.ends_with("Glass") => {
                use hub_render::ui::Value;
                let f = &mut self.forms[i].1;
                let values = if id == "resetGlass" {
                    let s = hub_core::HubSettings::default();
                    for (key, val) in [
                        ("radius", s.glass_corner_radius),
                        ("refraction", s.glass_refraction),
                        ("reflections", s.glass_reflections),
                        ("shadows", s.glass_shadows),
                    ] {
                        f.set_value(key, Value::Num(val));
                    }
                    f.set_value("graphics", Value::Bool(s.advanced_graphics));
                    f.set_value("quality", Value::Choice(hub_render::forms::QUALITIES.iter().position(|q| q.0 == s.quality).unwrap_or(1)));
                    [s.blur_radius, s.dim, s.glass_opacity]
                } else if let Some((_, _, v)) = hub_render::settings::FINISHES.iter().find(|p| p.0 == id) {
                    *v
                } else {
                    return Ok(true);
                };
                for (key, val) in ["blur", "dim", "opacity"].into_iter().zip(values) {
                    f.set_value(key, Value::Num(val));
                }
                self.draw_form(i)?;
            }
            Event::Button("quit") => self.quit(),
            Event::Button("uninstall") => self.open_form(FormKind::Uninstall)?,
            Event::Button(_) => {}
        }
        Ok(true)
    }

    /// Fenêtre de réglages d'une carte : onglet « Texte » si le widget a des parties de texte (choisi d'emblée, comme
    /// en C#), onglet « Options » si le widget a des réglages propres.
    fn widget_settings_form(
        &mut self,
        id: &str,
        tab: usize,
        part: usize,
        options: &std::collections::BTreeMap<String, String>,
        login: &crate::widgets::SpotifyLogin,
    ) -> Result<Option<hub_render::forms::Form>> {
        let Some(w) = self.layout.widgets.iter().find(|w| w.id == id).cloned() else { return Ok(None) };
        let name = hub_core::catalog::find(&w.kind).map_or("Widget", |t| t.name);
        let parts = crate::widgets::parts(&w.kind);
        let mut status = login.clone();
        if crate::spotify::is_spotify_card(&w.kind) && status.note.is_none() && crate::spotify::queue_owner(&self.layout.widgets).is_err() {
            status.note = Some("File suspendue. Garde une seule carte connectée.");
        }
        let opts = crate::widgets::options_view(&w.kind, options, &status);
        if parts.is_empty() {
            return Ok(Some(hub_render::settings::widget(name, &w.style, None, opts, tab)));
        }
        if self.fonts.is_none() {
            let mut fonts = vec!["(Par défaut)".to_owned()];
            fonts.extend(hub_render::text::system_font_families()?);
            self.fonts = Some(fonts);
        }
        let fonts = self.fonts.as_ref().expect("lues ci-dessus");
        let part = part.min(parts.len() - 1);
        let style = w.text_styles.get(parts[part].id);
        let r = hub_core::text_style::resolve(&parts[part].defaults, style);
        let font = style.and_then(|s| s.font.as_ref()).and_then(|f| fonts.iter().position(|x| x == f)).unwrap_or(0);
        let labels: Vec<&str> = parts.iter().map(|p| p.label).collect();
        let font_names: Vec<&str> = fonts.iter().map(String::as_str).collect();
        let text = hub_render::forms::TextTab {
            parts: &labels,
            part,
            relative: crate::widgets::relative(&w.kind),
            fonts: &font_names,
            font,
            r: &r,
        };
        Ok(Some(hub_render::settings::widget(name, &w.style, Some(text), opts, tab)))
    }

    /// Contenu recalculé (aspect actuel de la partie, onglet) ; la fenêtre suit sa nouvelle taille.
    fn rebuild_widget_form(&mut self, i: usize) -> Result<()> {
        let FormKind::WidgetSettings { id, tab, part, options, login, .. } = &self.forms[i].0 else { return Ok(()) };
        let (id, tab, part, options, login) = (id.clone(), *tab, *part, options.clone(), login.clone());
        if let Some(f) = self.widget_settings_form(&id, tab, part, &options, &login)? {
            self.forms[i].1.set_form(f);
        }
        self.draw_form(i)
    }

    /// Un réglage de la fenêtre a changé : carte (en direct), texte de la partie (en direct), ou option (en attente).
    fn on_widget_form_change(&mut self, i: usize, what: &'static str) -> Result<()> {
        let FormKind::WidgetSettings { id, part, .. } = &self.forms[i].0 else { return Ok(()) };
        let (id, part) = (id.clone(), *part);
        let Some(kind) = self.layout.widgets.iter().find(|w| w.id == id).map(|w| w.kind.clone()) else { return Ok(()) };
        let parts = crate::widgets::parts(&kind);
        match what {
            "glass" | "background" | "opacity" | "corners" | "border" | "shadow" => {
                self.apply_card_form(i)?;
                return self.draw_form(i);
            }
            "part" => {
                let k = self.forms[i].1.choice("part");
                if let FormKind::WidgetSettings { part, .. } = &mut self.forms[i].0 {
                    *part = k;
                }
            }
            "mode" | "immersive" | "clientId" | "copyRedirect" | "developer" | "login" | "logout"
                if crate::spotify::is_spotify_card(&kind) =>
            {
                return self.on_spotify_option(i, &id, what)
            }
            "channels" | "mode" | "sort" | "count" | "browser" if crate::youtube::is_youtube(&kind) => {
                return self.on_youtube_option(i, what)
            }
            "app" | "important" | "count" if kind == "notifications" => {
                let value = self.forms[i].1.text(what).to_owned();
                if let FormKind::WidgetSettings { options, .. } = &mut self.forms[i].0 {
                    options.insert(what.into(), value);
                }
            }
            "chooseFiles" if matches!(kind.as_str(), "photos" | "files") => {
                if let Some(paths) = crate::extras::choose(self.forms[i].1.hwnd, kind == "photos") {
                    if let FormKind::WidgetSettings { options, .. } = &mut self.forms[i].0 {
                        options.insert("paths".into(), paths);
                    }
                    return self.rebuild_widget_form(i);
                }
                return Ok(());
            }
            "paths" | "tasks" | "cities" | "secondsPhoto" if matches!(kind.as_str(), "photos" | "files" | "world" | "reminders") => {
                let value = self.forms[i].1.text(what).to_owned();
                if let FormKind::WidgetSettings { options, .. } = &mut self.forms[i].0 {
                    options.insert(what.into(), value);
                }
                return Ok(());
            }
            "guild" | "favorites" if kind == "discord" => {
                let value = self.forms[i].1.text(what).to_owned();
                if let FormKind::WidgetSettings { options, .. } = &mut self.forms[i].0 {
                    options.insert(what.into(), value);
                }
                return Ok(());
            }
            "city" if kind == "weather" || kind == "clockweather" => {
                let city = self.forms[i].1.text("city").trim().to_owned();
                if let FormKind::WidgetSettings { options, .. } = &mut self.forms[i].0 {
                    options.insert("city".into(), city);
                    // nouvelle ville : le lieu en cache n'est plus valable
                    for k in ["lat", "lon", "place"] {
                        options.remove(k);
                    }
                }
                return Ok(());
            }
            _ if kind == "pc" && (what == "mode" || what == "drive" || what.starts_with("show-")) => {
                let f = &self.forms[i].1;
                let mode = hub_core::pc::MODES.get(f.choice("mode")).map_or("auto", |m| m.0);
                let shown: Vec<&str> = hub_core::pc::ALL_STATS
                    .iter()
                    .zip(hub_render::forms::PC_CHECKS)
                    .filter(|(_, id)| f.flag(id))
                    .map(|(k, _)| *k)
                    .collect();
                let drive = f.text("drive").trim().to_owned();
                // comme le C# : seule l'option touchée est écrite
                if let FormKind::WidgetSettings { options, .. } = &mut self.forms[i].0 {
                    match what {
                        "mode" => options.insert("mode".into(), mode.into()),
                        "drive" => options.insert("drive".into(), drive),
                        _ => options.insert("shown".into(), shown.join(",")),
                    };
                }
                return Ok(());
            }
            "minutes" if kind == "timer" => {
                let m = self.forms[i].1.text("minutes").trim().to_owned();
                if let FormKind::WidgetSettings { options, .. } = &mut self.forms[i].0 {
                    options.insert("minutes".into(), m);
                }
                return Ok(());
            }
            _ if matches!(kind.as_str(), "sites" | "launcher")
                && (what == "addrow" || what == "browser" || hub_render::forms::row_of(what).is_some()) =>
            {
                return self.on_rows_option(i, what, "sites")
            }
            "chooseapps" if crate::apps::is_apps(&kind) || kind == "launcher" => {
                let FormKind::WidgetSettings { options, .. } = &self.forms[i].0 else { return Ok(()) };
                let chosen = hub_core::apps::parse(options.get("apps").map(String::as_str));
                return self.open_form(FormKind::AppChooser(Box::new(crate::apps::Chooser::new(id.clone(), chosen))));
            }
            "channels" | "clientId" | "secret" | "devtwitch" | "browser" if crate::twitch::is_twitch(&kind) => {
                return self.on_twitch_option(i, what)
            }
            "digital" if kind == "clock" => {
                let flag = self.forms[i].1.flag("digital");
                if let FormKind::WidgetSettings { options, .. } = &mut self.forms[i].0 {
                    options.insert("digital".into(), flag.to_string());
                }
            }
            "twelve" | "seconds" => {
                let f = &self.forms[i].1;
                let (twelve, seconds) = (f.flag("twelve"), f.flag("seconds"));
                // comme le C# : seule l'option touchée est écrite
                if let FormKind::WidgetSettings { options, .. } = &mut self.forms[i].0 {
                    if what == "twelve" {
                        options.insert("format".into(), if twelve { "12h" } else { "24h" }.into());
                    } else {
                        options.insert("seconds".into(), seconds.to_string());
                    }
                }
            }
            _ if !parts.is_empty() => {
                let p = parts[part.min(parts.len() - 1)];
                let f = &self.forms[i].1;
                let fonts = self.fonts.clone().unwrap_or_default();
                let Some(w) = self.layout.widgets.iter_mut().find(|w| w.id == id) else { return Ok(()) };
                if what == "reset" {
                    w.text_styles.remove(p.id);
                } else {
                    let current = hub_core::text_style::resolve(&p.defaults, w.text_styles.get(p.id));
                    let st = w.text_styles.entry(p.id.to_owned()).or_default();
                    match what {
                        "font" => st.font = Some(f.choice("font")).filter(|k| *k > 0).and_then(|k| fonts.get(k).cloned()),
                        "size" => st.size = Some(f.num("size").round()),
                        "bold" => {
                            st.bold = if current.weight == hub_core::text_style::weight::BOLD {
                                hub_core::text_style::bold_off(p.defaults.weight)
                            } else {
                                Some(true)
                            }
                        }
                        "italic" => st.italic = Some(!current.italic),
                        "underline" => st.underline = Some(!current.underline),
                        "upper" => st.upper = Some(!current.upper),
                        "color" => {
                            let hex = f.text("color");
                            if hub_core::color::parse_color(&hex).is_some() {
                                st.color = Some(hex.trim().to_owned());
                            }
                        }
                        "textopacity" => st.opacity = Some((f.num("textopacity") * 100.0).round() / 100.0),
                        "visible" => st.visible = Some(f.flag("visible")),
                        _ => {}
                    }
                }
                self.refresh_card(&id)?;
            }
            _ => {}
        }
        self.rebuild_widget_form(i)
    }

    /// Onglet « Options » de Spotify : réglages gardés jusqu'à « Enregistrer », connexion au compte sur un fil à part.
    fn on_spotify_option(&mut self, i: usize, id: &str, what: &'static str) -> Result<()> {
        let (kind, f) = (self.layout.widgets.iter().find(|w| w.id == id).map(|w| w.kind.clone()), &self.forms[i].1);
        let (mode, immersive, client) = (f.choice("mode"), f.flag("immersive"), f.text("clientId").trim().to_owned());
        let FormKind::WidgetSettings { options, login, .. } = &mut self.forms[i].0 else { return Ok(()) };
        match what {
            "mode" => {
                options.insert("mode".into(), hub_core::spotify::MODES[mode.min(hub_core::spotify::MODES.len() - 1)].0.into());
            }
            "immersive" => {
                options.insert("immersive".into(), immersive.to_string());
            }
            "clientId" => {
                if options.get("clientId") != Some(&client) {
                    options.remove("refresh");
                    login.busy = false;
                    login.note = None;
                }
                options.insert("clientId".into(), client);
                return Ok(()); // rien à redessiner : la saisie continue
            }
            "copyRedirect" => {
                login.note = Some(if hub_sys::clipboard::set_text(hub_core::spotify::REDIRECT_URI) {
                    "Adresse de redirection copiée."
                } else {
                    "Copie impossible. Recopie l’adresse affichée."
                });
            }
            "developer" => hub_sys::browsers::open("https://developer.spotify.com/dashboard", None),
            "logout" => {
                options.remove("refresh");
                login.busy = false;
                login.note = None;
            }
            "login" if login.busy || kind.is_none() => return Ok(()),
            "login" if options.get("clientId").is_none_or(|c| c.is_empty()) => login.note = Some("Colle d'abord le Client ID."),
            "login" => {
                if self.layout.widgets.iter().any(|w| {
                    w.id != id && crate::spotify::is_spotify_card(&w.kind) && w.options.get("refresh").is_some_and(|v| !v.is_empty())
                }) {
                    login.note = Some("Déconnecte d’abord l’autre carte Spotify et enregistre.");
                    return self.rebuild_widget_form(i);
                }
                static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
                let request = NEXT.fetch_add(1, Ordering::Relaxed);
                *login = crate::widgets::SpotifyLogin {
                    request,
                    note: Some("Autorise le hub dans la page qui vient de s'ouvrir…"),
                    busy: true,
                    rows: None,
                };
                let (client, browser, id, main) =
                    (options["clientId"].clone(), options.get(hub_sys::browsers::OPTION).cloned(), id.to_owned(), self.main_thread);
                std::thread::spawn(move || {
                    let refresh = std::panic::catch_unwind(|| hub_sys::spotify_api::login(&client, browser.as_deref()))
                        .ok()
                        .flatten()
                        .and_then(|t| t.refresh)
                        .filter(|r| !r.is_empty());
                    let done = Box::into_raw(Box::new((id, refresh)));
                    // SAFETY: le fil principal reprend la boîte en traitant le message.
                    unsafe {
                        if PostThreadMessageW(main, WM_SPOTIFY_LOGIN, WPARAM(request), LPARAM(done as isize)).is_err() {
                            drop(Box::from_raw(done));
                        }
                    }
                });
            }
            _ => {}
        }
        self.rebuild_widget_form(i)
    }

    /// Onglet « Options » de YouTube : chaînes, présentation, ordre, nombre, navigateur (gardés jusqu'à « Enregistrer »).
    fn on_youtube_option(&mut self, i: usize, what: &'static str) -> Result<()> {
        let f = &self.forms[i].1;
        let value = match what {
            "channels" => f.text("channels"),
            "count" => f.text("count").trim().to_owned(),
            "mode" => hub_core::youtube::MODES[f.choice("mode").min(hub_core::youtube::MODES.len() - 1)].0.to_owned(),
            "sort" => if f.choice("sort") == 1 { "oldest" } else { "recent" }.to_owned(),
            _ => crate::widgets::browser_key(f.choice("browser")),
        };
        let FormKind::WidgetSettings { options, .. } = &mut self.forms[i].0 else { return Ok(()) };
        options.insert(if what == "browser" { hub_sys::browsers::OPTION } else { what }.into(), value);
        if matches!(what, "channels" | "count") {
            return Ok(()); // saisie en cours : rien à redessiner
        }
        self.rebuild_widget_form(i)
    }

    /// Lignes réglables (Sites) : nom, adresse, retirer, ajouter ; la liste valable va dans les options à chaque frappe.
    fn on_rows_option(&mut self, i: usize, what: &'static str, key: &str) -> Result<()> {
        let f = &self.forms[i].1;
        let typed = hub_render::forms::row_of(what).map(|(_, k)| (k, f.text(what).trim().to_owned()));
        let browser = (what == "browser").then(|| crate::widgets::browser_key(f.choice("browser")));
        let FormKind::WidgetSettings { options, login, .. } = &mut self.forms[i].0 else { return Ok(()) };
        let mut rows = login
            .rows
            .clone()
            .unwrap_or_else(|| hub_core::sites::parse(options.get(key).map(String::as_str)).into_iter().map(|s| (s.name, s.url)).collect());
        let mut rebuild = true;
        match (hub_render::forms::row_of(what), typed) {
            (Some(("rowname", k)), Some((_, t))) if k < rows.len() => (rows[k].0, rebuild) = (t, false),
            (Some(("rowvalue", k)), Some((_, t))) if k < rows.len() => (rows[k].1, rebuild) = (t, false),
            (Some(("rowdel", k)), _) if k < rows.len() => {
                rows.remove(k);
            }
            _ if what == "addrow" => rows.push(("Site".into(), "https://".into())),
            _ => {}
        }
        if let Some(b) = browser {
            options.insert(hub_sys::browsers::OPTION.into(), b);
        }
        let entries: Vec<hub_core::sites::SiteEntry> =
            rows.iter().map(|(n, u)| hub_core::sites::SiteEntry { name: n.clone(), url: u.clone() }).collect();
        options.insert(key.into(), hub_core::sites::serialize(&entries));
        login.rows = Some(rows);
        if rebuild {
            self.rebuild_widget_form(i)
        } else {
            Ok(())
        }
    }

    /// Onglet « Options » de Twitch : chaînes, Client ID, Secret (chiffré à chaque frappe, comme le C#), navigateur.
    fn on_twitch_option(&mut self, i: usize, what: &'static str) -> Result<()> {
        if what == "devtwitch" {
            hub_sys::browsers::open("https://dev.twitch.tv/console/apps", None);
            return Ok(());
        }
        let f = &self.forms[i].1;
        let (key, value) = match what {
            "channels" => ("channels", f.text("channels")),
            "clientId" => ("clientId", f.text("clientId").trim().to_owned()),
            "secret" => ("secret", hub_core::secret::protect(f.text("secret").trim())),
            _ => (hub_sys::browsers::OPTION, crate::widgets::browser_key(f.choice("browser"))),
        };
        let FormKind::WidgetSettings { options, .. } = &mut self.forms[i].0 else { return Ok(()) };
        options.insert(key.into(), value);
        if what == "browser" {
            return self.rebuild_widget_form(i);
        }
        Ok(()) // saisie en cours : rien à redessiner
    }

    /// Retour de la page Spotify : le jeton est chiffré (DPAPI) dans les options en attente d'« Enregistrer ».
    /// Fenêtre déjà fermée : le jeton est oublié, comme si la connexion avait été annulée.
    fn on_spotify_login(&mut self, id: String, refresh: Option<String>, request: usize) -> Result<()> {
        let Some(i) = self.forms.iter().position(|(k, _)| matches!(k, FormKind::WidgetSettings { id: x, .. } if *x == id)) else {
            return Ok(());
        };
        let FormKind::WidgetSettings { options, login, .. } = &mut self.forms[i].0 else { return Ok(()) };
        if !login.busy || login.request != request {
            return Ok(());
        }
        login.busy = false;
        match refresh {
            Some(r) => {
                options.insert("refresh".into(), hub_core::secret::protect(&r));
                login.note = Some("Connecté. Clique sur Enregistrer.");
            }
            None => login.note = Some("Connexion impossible : vérifie le Client ID et l'adresse de retour, puis réessaie."),
        }
        self.rebuild_widget_form(i)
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
        let now = self.now();
        self.ensure_backdrop()?;
        let Some(w) = self.layout.widgets.iter().find(|w| w.id == id).cloned() else { return Ok(()) };
        let Some(i) = self.cards.iter().position(|c| c.id == id) else { return Ok(()) };
        let rect = self.cards[i].rect;
        let Some(bitmap) = self.painter().map(|p| p.render(&w, rect)) else { return Ok(()) };
        let c = &mut self.cards[i];
        c.bitmap = bitmap?;
        c.style = w.style.clone();
        c.glass = w.style.liquid_glass.unwrap_or(true);
        c.options = w.options.clone();
        c.text_styles = w.text_styles.clone();
        c.spotify = crate::spotify::CardState::new(&w.kind, &w.options, now);
        c.reshape();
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
                let mut bd = create_backdrop(gpu, &image, s.scale as f64)?;
                if self.layout.widgets.iter().any(|w| view::smoked(&w.kind)) {
                    let (blur, dim) = (self.layout.settings.blur_radius, self.layout.settings.dim);
                    bd.scene = Some(hub_render::smoked::scene_backdrop(gpu, &s.capture, (s.viewport.width, s.viewport.height), blur, dim)?);
                }
                self.backdrop = Some(bd);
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

        s.gesture_button = hub_render::forms::GESTURES[f.choice("gesture")].0.into();
        s.advanced_graphics = f.flag("graphics");
        s.reduce_motion = f.flag("reduce");
        s.snap = f.flag("snap");
        s.accent_index = f.choice("accent");
        s.private_view = f.flag("privateView");
        s.online_lyrics = f.flag("onlineLyrics");
        s.show_taskbar_button = f.flag("taskbar");
        if self.config.touches_system {
            hub_sys::autostart::set(f.flag("autostart"));
            s.auto_update = f.flag("updates");
        }
        s.quality = hub_render::forms::QUALITIES[f.choice("quality")].0.into();
        s.glass_opacity = f.num("opacity");
        s.glass_refraction = f.num("refraction");
        s.glass_reflections = f.num("reflections");
        s.glass_shadows = f.num("shadows");
        s.glass_corner_radius = f.num("radius");
    }

    /// Nouveaux réglages : thème du verre, raccourci, bouton du geste, cartes redessinées, profil enregistré.
    fn apply_settings(&mut self) -> Result<()> {
        if let Some(m) = self.music.as_mut() {
            m.set_online_lyrics(self.layout.settings.online_lyrics);
        }
        hub_render::settings::set_accent(self.layout.settings.accent_index);
        if self.layout.settings.private_view {
            self.set_edit_mode(false);
            self.hide_tip();
            self.keyboard_card = None;
        }
        self.theme = GlassTheme::from_settings(&self.layout.settings);

        if let Some(h) = &self.hook {
            h.set_button(HookButton::from_setting(&self.layout.settings.gesture_button));
        }
        self.update_taskbar_button()?;
        if let Some(s) = self.screen.as_mut() {
            s.background = None; // flou ou assombrissement changés
        }
        // effets avancés réactivés : le verre se prépare sur la capture déjà affichée
        self.ensure_backdrop()?;
        // le verre fumé lit le fond tel qu'il est affiché : il suit le nouveau flou et le nouvel assombrissement
        if let (Some(bd), Some(s), Some(gpu)) = (self.backdrop.as_mut(), self.screen.as_ref(), self.gpu.as_ref()) {
            if self.layout.widgets.iter().any(|w| view::smoked(&w.kind)) {
                let (blur, dim) = (self.layout.settings.blur_radius, self.layout.settings.dim);
                bd.scene = Some(hub_render::smoked::scene_backdrop(gpu, &s.capture, (s.viewport.width, s.viewport.height), blur, dim)?);
            }
        }
        self.save();
        self.relayout_gliding()
    }

    /// Toutes les cartes redessinées ; chacune glisse depuis son ancienne place.
    fn rebuild_cards(&mut self, added: &[String]) -> Result<()> {
        let at = self.now();
        let old: Vec<_> = self
            .cards
            .iter()
            .filter(|c| !c.removing)
            .map(|c| {
                let r = c.rect;
                (
                    c.id.clone(),
                    (
                        r.x + r.width / 2. + c.dx.value(at),
                        r.y + r.height / 2. + c.dy.value(at),
                        r.width * c.stretch_x.value(at),
                        r.height * c.stretch_y.value(at),
                    ),
                )
            })
            .collect();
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
            if let Some((_, (x, y, w, h))) = old.iter().find(|(id, _)| *id == c.id) {
                let r = c.rect;
                for (a, start) in [
                    (&mut c.dx, x - r.x - r.width / 2.),
                    (&mut c.dy, y - r.y - r.height / 2.),
                    (&mut c.stretch_x, w / r.width.max(1.)),
                    (&mut c.stretch_y, h / r.height.max(1.)),
                ] {
                    a.from(start, timing::GLIDE_MS, timing::OUT, now, animate);
                }
            } else if added.contains(&c.id) {
                // carte qui revient : même apparition qu'à l'ouverture
                c.fade.from(0.0, timing::APPEAR_FADE_MS, timing::OUT, now, animate);
                c.dy.from(timing::APPEAR_OFFSET, timing::APPEAR_MOVE_MS, timing::OUT, now, animate);
                let to = c.scale.target();
                c.scale.from(timing::APPEAR_SCALE * to, timing::APPEAR_MOVE_MS, timing::OUT, now, animate);
            }
        }
        self.update_overlaps();
        Ok(())
    }
    fn relayout_gliding(&mut self) -> Result<()> {
        self.sync_account();
        self.rebuild_cards(&[])?;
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
        if self.pending_save {
            self.save();
        }
        if self.pending_save {
            // SAFETY: dialogue du fil principal. Le choix par défaut garde le processus ouvert.
            let choice = unsafe {
                MessageBoxW(None,w!("Des changements ne sont pas enregistrés. Quitter et perdre ces changements ? Sélectionne Non pour continuer les tentatives de sauvegarde."),w!("Hub • Modifications en attente"),MB_YESNO|MB_DEFBUTTON2|MB_ICONWARNING)
            };
            if choice != IDYES {
                return;
            }
        }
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
                self.menu = Some(MenuWindow::open(hwnd, Some(dialog_proc), at, scale, String::new(), TASKBAR_ITEMS.to_vec(), gpu)?);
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
        if self.layout.settings.private_view {
            return Ok(());
        }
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
        let c = &self.cards[i];
        let items = if hub_render::compact::pilot(&c.kind) {
            let a = hub_render::compact::look(&c.options);
            hub_render::compact::menu(c.rect, if !c.glass && a == 0 { usize::MAX } else { a })
        } else {
            CARD_ITEMS.to_vec()
        };
        let at = Point { x: monitor.x + p_px.x, y: monitor.y + p_px.y };
        let hwnd = self.hwnd;
        let gpu = self.gpu()?;
        self.menu = Some(MenuWindow::open(hwnd, Some(dialog_proc), at, scale, target, items, gpu)?);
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
                if self.cards.iter().any(|c| c.id == target && hub_render::compact::pilot(&c.kind)) {
                    self.on_compact_menu(choice, &target)?;
                } else {
                    self.on_menu_choice(choice, &target)?;
                }
            }
        }
        Ok(handled)
    }

    fn on_compact_menu(&mut self, choice: usize, id: &str) -> Result<()> {
        match choice {
            0..=6 => {
                let Some(v) = self.viewport() else { return Ok(()) };
                let Some(w) = self.layout.widgets.iter_mut().find(|w| w.id == id) else { return Ok(()) };
                if choice < 4 {
                    let r = view::place(w, v);
                    let (width, height) = hub_render::compact::SIZES[choice];
                    hub_core::geometry::assign(w, rect(r.x, r.y, width, height), v);
                } else {
                    w.options.insert("surface".into(), hub_render::compact::LOOKS[choice - 4].into());
                    if choice == 4 {
                        w.style.liquid_glass = Some(true);
                    }
                }
                self.relayout_gliding()?;
                self.commit();
                Ok(())
            }
            7 => self.on_menu_choice(4, id),
            8 => self.on_menu_choice(0, id),
            9 => self.on_menu_choice(1, id),
            10 => self.on_menu_choice(2, id),
            11 => {
                self.set_edit_mode(true);
                self.redraw()
            }
            12 => self.on_menu_choice(3, id),
            _ => Ok(()),
        }
    }
    fn on_menu_choice(&mut self, choice: usize, id: &str) -> Result<()> {
        match choice {
            1 => {
                let Some(index) = self.layout.widgets.iter().position(|w| w.id == id) else { return Ok(()) };
                let mut copy = hub_core::ops::duplicate(&mut self.layout, index).clone();
                self.place_new(&mut copy);
                if let Some(w) = self.layout.widgets.last_mut() {
                    *w = copy.clone();
                }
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
            0 | 4 => {
                let Some(w) = self.layout.widgets.iter().find(|w| w.id == id) else { return Ok(()) };
                let snapshot = hub_core::ops::WidgetSnapshot::take(w);
                let options = w.options.clone();
                // onglet « Texte » d'emblée quand le widget a des parties de texte
                let tab = if choice == 4
                    || (crate::widgets::parts(&w.kind).is_empty() && !matches!(w.kind.as_str(), "photos" | "reminders" | "world" | "files"))
                {
                    0
                } else {
                    1
                };
                self.open_form(FormKind::WidgetSettings { id: id.to_owned(), snapshot, tab, part: 0, options, login: Default::default() })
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

    fn place_new(&self, w: &mut hub_core::WidgetInstance) {
        let Some(viewport) = self.viewport() else { return };
        let occupied: Vec<_> = self
            .layout
            .widgets
            .iter()
            .filter(|other| other.id != w.id)
            .map(|other| view::place(other, viewport))
            .chain(view::buttons(viewport).into_iter().map(|(r, _, _)| r))
            .collect();
        let wanted = view::place(w, viewport);
        let target = hub_core::geometry::free_position(wanted, viewport, &occupied);
        if target != wanted {
            from_viewport(w, target, viewport);
        }
    }

    /// Ajout sans déplacement des cartes existantes. Ctrl+Z le retire.
    fn add_widget(&mut self, t: &hub_core::catalog::WidgetType) -> Result<()> {
        let mut w = hub_core::WidgetInstance {
            kind: t.id.into(),
            w: t.default_w,
            h: t.default_h,
            x: (1.0 - t.default_w) / 2.0,
            y: (1.0 - t.default_h) / 2.0,
            ..Default::default()
        };
        if matches!(t.id, "tapo" | "photos" | "world" | "battery" | "files" | "reminders") {
            w.options.insert("surface".into(), "native".into());
        }
        if t.id == "spotify-lyrics" {
            w.options.entry("mode".into()).or_insert_with(|| "lyrics".into()); // comme la fabrique C# de ce type
        }
        self.place_new(&mut w);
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
        if self.layout.settings.private_view || progress <= 0.0 || (blur <= 0.0 && dim <= 0.0) {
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
            || self.layout.settings.private_view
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
        if id != 0 && id == self.stable_timer {
            // SAFETY: minuterie créée sur ce fil au démarrage.
            unsafe {
                let _ = KillTimer(None, id);
            }
            self.stable_timer = 0;
            if let Ok(exe) = std::env::current_exe() {
                if hub_sys::rollback::in_trial(&exe) {
                    std::thread::spawn(move || hub_sys::rollback::confirm(&exe));
                }
            }
            return Ok(());
        }
        if id != 0 && id == self.retry_timer {
            self.save();
            return Ok(());
        }
        if id == self.tick_timer && id != 0 {
            let key = crate::widgets::tick_key(&self.cards, &crate::widgets::now());
            if key != self.last_tick {
                self.last_tick = key;
                return self.redraw();
            }
            return Ok(());
        }
        if id == self.due_timer && id != 0 {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
            let open = self.open.load(Ordering::Relaxed);
            let due: Vec<String> = self.live.iter().filter(|(_, l)| l.due().is_some_and(|t| t <= now)).map(|(id, _)| id.clone()).collect();
            for card in due {
                let Some(w) = self.layout.widgets.iter().find(|w| w.id == card).cloned() else { continue };
                let e = self.live.get_mut(&card).map(|l| l.finish(&w, open)).unwrap_or_default();
                self.apply_effect(&card, e)?;
            }
            self.schedule_due();
            return Ok(());
        }
        if id == self.live_timer && id != 0 {
            let ids: Vec<String> = self.live.iter().filter(|(_, l)| l.ticks()).map(|(id, _)| id.clone()).collect();
            let now = self.now();
            let mut redraw = false;
            for card in ids {
                let Some(w) = self.layout.widgets.iter().find(|w| w.id == card).cloned() else { continue };
                let post = self.live_post.clone();
                let Some(e) = self.live.get_mut(&card).map(|l| l.tick(&w, &post, now)) else { continue };
                redraw |= e.redraw;
                self.apply_effect(&card, crate::live::Effect { redraw: false, ..e })?;
            }
            return if redraw { self.redraw() } else { Ok(()) };
        }
        if id == self.blink_timer && id != 0 {
            let mut redraw = false;
            for l in self.live.values_mut() {
                redraw |= l.blink();
            }
            return if redraw { self.redraw() } else { Ok(()) };
        }
        if id == self.twitch_timer && id != 0 {
            if let Some(t) = &mut self.twitch {
                t.refresh(&self.layout.widgets);
            }
            return Ok(());
        }
        if id == self.feed_timer && id != 0 {
            if let Some(y) = &mut self.youtube {
                y.resume(&self.layout.widgets);
            }
            return Ok(());
        }
        if id == self.tip_timer && id != 0 {
            self.kill_tip_timer();
            let Some(t) = self.tip.as_mut() else { return Ok(()) };
            if t.shown {
                (t.shown, t.done) = (false, true);
            } else if !t.done {
                t.shown = true;
                // SAFETY: minuterie du fil principal, arrêtée par kill_tip_timer.
                self.tip_timer = unsafe { SetTimer(None, 0, TIP_HIDE_MS, None) };
            }
            return self.redraw();
        }
        if id == self.music_timer && id != 0 {
            let (now, animate, fades) = (self.now(), self.widget_animations(), self.animations());
            let mut changed = self.music.as_mut().is_some_and(|m| m.tick(now, animate));
            for s in self.cards.iter_mut().filter_map(|c| c.spotify.as_mut()) {
                changed |= s.tick(now, fades);
            }
            return if changed { self.redraw() } else { Ok(()) };
        }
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
