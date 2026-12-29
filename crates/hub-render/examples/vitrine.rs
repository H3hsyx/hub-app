//! Démonstration du moteur à l'écran (pas encore le hub) : Win+Alt+J capture l'écran sous la souris et ouvre une fenêtre
//! plein écran avec l'animation d'ouverture du hub (flou et assombrissement qui montent en 240 ms, cartes qui apparaissent)
//! et des cartes de verre aux places des widgets du profil (lu, jamais écrit). Se ferme avec Échap, un clic ou après 2,5 s.
//! L'appareil graphique est gardé 30 s après la fermeture (réouverture rapide), puis rendu.
//! Quitte après `HUB_VITRINE_OUVERTURES` ouvertures (2 par défaut) ou 90 s sans ouverture. Affiche les mesures.
//!
//! `cargo run --release -p hub-render --example vitrine`

use hub_core::geometry::to_viewport;
use hub_core::motion::{appear, stagger, Easing, Tween};
use hub_core::primitives::{rect, size, Rect};
use hub_core::theme::GlassTheme;
use hub_core::{LayoutStore, WidgetStyle};
use hub_render::background::{draw_background, levels};
use hub_render::capture::capture_screen;
use hub_render::glass::{create_backdrop, draw_card, Card};
use hub_render::surface::Surface;
use hub_render::Gpu;
use std::time::{Duration, Instant};
use windows::core::{w, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, MOD_ALT, MOD_NOREPEAT, MOD_WIN, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_numerics::Matrix3x2;

const MARGIN: f32 = 24.0; // les ombres dépassent de la carte

fn memory() -> (f64, f64) {
    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
    // SAFETY: structure de la taille annoncée, processus courant.
    unsafe {
        let _ =
            GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS, std::mem::size_of_val(&c) as u32);
    }
    (c.WorkingSetSize as f64 / 1_048_576.0, c.PrivateUsage as f64 / 1_048_576.0)
}

fn cpu_ms() -> f64 {
    let (mut a, mut b, mut k, mut u) = Default::default();
    // SAFETY: lecture des temps du processus courant.
    unsafe {
        let _ = GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u);
    }
    let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 10_000.0;
    t(k) + t(u)
}

fn report(label: &str) {
    let (ws, private) = memory();
    println!("{label:<34} mémoire de travail {ws:>6.1} Mo, mémoire privée {private:>6.1} Mo");
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: procédure de fenêtre standard.
    unsafe {
        match msg {
            WM_KEYDOWN if wparam.0 as u16 == VK_ESCAPE.0 => {
                let _ = DestroyWindow(hwnd);
            }
            WM_DESTROY => PostMessageW(None, WM_APP, WPARAM(0), LPARAM(0)).unwrap_or_default(),
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                let _ = DestroyWindow(hwnd);
            }
            WM_TIMER => {
                let _ = DestroyWindow(hwnd);
            }
            _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
        }
        LRESULT(0)
    }
}

struct CardView {
    bitmap: ID2D1Bitmap1,
    rect: Rect,
    delay: f64,
}

const GRACE: Duration = Duration::from_secs(30);

fn main() -> Result<()> {
    // SAFETY: réglage du processus avant toute fenêtre ; raccourci global de ce fil.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: w!("HubVitrine"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&class);
        RegisterHotKey(None, 1, MOD_WIN | MOD_ALT | MOD_NOREPEAT, 0x4A)?; // Win+Alt+J
        SetTimer(None, 2, 1000, None); // horloge du délai de grâce et de la fin automatique
    }
    let max_opens: u32 = std::env::var("HUB_VITRINE_OUVERTURES").ok().and_then(|v| v.parse().ok()).unwrap_or(2);
    report("au repos, jamais ouvert");
    println!("prêt : Win+Alt+J pour ouvrir");
    let mut gpu: Option<(Gpu, Instant)> = None;
    let (mut opens, mut last) = (0, Instant::now());
    let mut msg = MSG::default();
    // SAFETY: boucle de messages bloquante : aucun travail tant qu'aucun message n'arrive.
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        if msg.message == WM_HOTKEY {
            opens += 1;
            let warm = gpu.is_some();
            // à froid : l'appareil graphique se crée sur un autre fil pendant la capture de l'écran
            let device: Box<dyn FnOnce() -> Result<Gpu>> = match gpu.take() {
                Some((g, _)) => Box::new(move || Ok(g)),
                None => {
                    let pending = Gpu::new_in_background(false);
                    Box::new(move || pending.join().expect("fil de l'appareil graphique"))
                }
            };
            gpu = Some((open(device, opens, warm)?, Instant::now()));
            report("hub refermé (appareil gardé 30 s)");
            last = Instant::now();
        } else if msg.message == WM_TIMER {
            if gpu.as_ref().is_some_and(|(_, closed)| closed.elapsed() >= GRACE) {
                gpu = None; // libération complète (voir Drop de Gpu)
                hub_sys::native::trim_working_set();
                report("hub fermé depuis 30 s (appareil rendu)");
            }
            if (opens >= max_opens && gpu.is_none()) || last.elapsed() > Duration::from_secs(90) {
                break;
            }
        } else {
            // SAFETY: distribution standard.
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    Ok(())
}

fn open(get_gpu: Box<dyn FnOnce() -> Result<Gpu>>, n: u32, warm: bool) -> Result<Gpu> {
    let monitor = hub_sys::native::monitor_at_cursor();
    let cursor = hub_sys::native::cursor_position().unwrap_or_default();
    let scale = {
        let (mut x, mut y) = (96u32, 96u32);
        // SAFETY: lecture du DPI de l'écran sous la souris.
        unsafe {
            let m = MonitorFromPoint(POINT { x: cursor.x as i32, y: cursor.y as i32 }, MONITOR_DEFAULTTOPRIMARY);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        }
        x as f32 / 96.0
    };
    let viewport = size(monitor.width / scale as f64, monitor.height / scale as f64);

    // ---- ouverture : capture, préparation du verre, fenêtre, première image ----
    let t_open = Instant::now();
    let capture = capture_screen(monitor).expect("capture de l'écran");
    let t_capture = t_open.elapsed();
    let device = get_gpu()?;
    let gpu = &device;
    let t_gpu = t_open.elapsed();
    let settings = LayoutStore::default_path().map(|p| LayoutStore::new(p).load()).unwrap_or_else(hub_core::HubLayout::initial);
    let theme = GlassTheme::from_settings(&settings.settings);
    let capture_bitmap = gpu.bitmap(&capture)?;
    let backdrop = create_backdrop(gpu, &capture, scale as f64)?;
    drop(capture); // la copie processeur de la capture n'est plus utile
    let t_backdrop = t_open.elapsed();

    // cartes aux places du profil, dessinées une fois (comme le DrawingGroup gardé par WPF)
    let rects: Vec<Rect> = settings.widgets.iter().map(|w| to_viewport(w, viewport)).collect();
    let delays = stagger(&rects);
    let mut cards = Vec::new();
    for ((w, r), delay) in settings.widgets.iter().zip(&rects).zip(delays) {
        let style: WidgetStyle = w.style.clone();
        let (pw, ph) = (((r.width as f32 + 2.0 * MARGIN) * scale).ceil() as u32, ((r.height as f32 + 2.0 * MARGIN) * scale).ceil() as u32);
        let bitmap = gpu.render_bitmap(pw, ph, scale, |_| {
            draw_card(
                gpu,
                &Card {
                    bounds: rect(MARGIN as f64, MARGIN as f64, r.width, r.height),
                    style: &style,
                    theme: &theme,
                    backdrop: Some(&backdrop),
                    sample: rect(r.x / viewport.width, r.y / viewport.height, r.width / viewport.width, r.height / viewport.height),
                    advanced: settings.settings.advanced_graphics,
                    pointer: Default::default(),
                    highlight: 0.0,
                },
            )
        })?;
        cards.push(CardView { bitmap, rect: *r, delay });
    }
    let t_cards = t_open.elapsed();

    // SAFETY: classe et fenêtre standard ; la fenêtre est détruite avant la fin.
    let hwnd = unsafe {
        let instance = GetModuleHandleW(None)?;
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
            w!("HubVitrine"),
            w!("Hub (démonstration Rust)"),
            WS_POPUP,
            monitor.x as i32,
            monitor.y as i32,
            monitor.width as i32,
            monitor.height as i32,
            None,
            None,
            Some(instance.into()),
            None,
        )?
    };
    let surface = Surface::new(gpu, hwnd, monitor.width as u32, monitor.height as u32, scale)?;
    let (blur_target, dim_target) = levels(&settings.settings, 1.0);
    let animate = !theme.reduce_motion;
    let open_tween =
        |target: f64, now: f64| if animate { Tween::new(0.0, target, 0.0, 240.0, Easing::Quadratic).value(now) } else { target };
    let end_ms = if animate { cards.iter().map(|c| c.delay + 380.0).fold(240.0, f64::max) } else { 0.0 };

    let draw = |now: f64| {
        surface.frame(gpu, |dc| {
            draw_background(
                gpu,
                &capture_bitmap,
                viewport.width as f32,
                viewport.height as f32,
                open_tween(blur_target, now),
                open_tween(dim_target, now),
            )?;
            for c in &cards {
                let (opacity, offset, s) = if animate { appear(now, c.delay, 1.0) } else { (1.0, 0.0, 1.0) };
                if opacity <= 0.0 {
                    continue;
                }
                let (cx, cy) = ((c.rect.x + c.rect.width / 2.0) as f32, (c.rect.y + c.rect.height / 2.0 + offset) as f32);
                let (hw, hh) = ((c.rect.width as f32 / 2.0 + MARGIN) * s as f32, (c.rect.height as f32 / 2.0 + MARGIN) * s as f32);
                // SAFETY: dessin pendant BeginDraw.
                unsafe {
                    dc.SetTransform(&Matrix3x2::identity());
                    dc.DrawBitmap(
                        &c.bitmap,
                        Some(&D2D_RECT_F { left: cx - hw, top: cy - hh, right: cx + hw, bottom: cy + hh }),
                        opacity as f32,
                        D2D1_INTERPOLATION_MODE_LINEAR,
                        None,
                        None,
                    );
                }
            }
            Ok(())
        })
    };

    draw(0.0)?;
    // SAFETY: affichage de la fenêtre créée plus haut.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
    let t_first = t_open.elapsed();

    // ---- animation : une image par synchronisation verticale, seulement tant que quelque chose bouge ----
    let anim_start = Instant::now();
    let mut frames = 1u32;
    let mut msg = MSG::default();
    loop {
        let now = anim_start.elapsed().as_secs_f64() * 1000.0;
        // SAFETY: lecture non bloquante des messages de ce fil.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if msg.message == WM_APP {
            break; // fermée pendant l'animation
        }
        draw(now.min(end_ms))?;
        frames += 1;
        if now >= end_ms {
            break;
        }
    }
    let anim_ms = anim_start.elapsed().as_secs_f64() * 1000.0;
    gpu.clear_caches(); // l'image finale est affichée : les images intermédiaires du flou ne servent plus
    let fps = frames as f64 / (anim_ms / 1000.0);

    println!("--- ouverture {n} ({}) ---", if warm { "appareil graphique déjà prêt" } else { "à froid" });
    println!(
        "capture de l'écran               {:>7.1} ms ({}×{} px, zoom {:.0} %)",
        t_capture.as_secs_f64() * 1000.0,
        monitor.width,
        monitor.height,
        scale * 100.0
    );
    println!("appareil graphique prêt          {:>7.1} ms", t_gpu.as_secs_f64() * 1000.0);
    println!("verre dépoli prêt                {:>7.1} ms", t_backdrop.as_secs_f64() * 1000.0);
    println!("{} cartes préparées              {:>7.1} ms", cards.len(), t_cards.as_secs_f64() * 1000.0);
    println!("première image à l'écran         {:>7.1} ms", t_first.as_secs_f64() * 1000.0);
    println!("animation d'ouverture            {anim_ms:>7.1} ms, {frames} images, {fps:.0} images/s");
    report("hub ouvert (après l'animation)");

    // ---- hub ouvert, immobile : plus aucune image dessinée ----
    let cpu0 = cpu_ms();
    let idle = Instant::now();
    // SAFETY: minuterie de fermeture automatique, puis boucle de messages bloquante (aucun travail sans message).
    unsafe {
        SetTimer(Some(hwnd), 1, 2500, None);
        if msg.message != WM_APP {
            while GetMessageW(&mut msg, None, 0, 0).as_bool() && msg.message != WM_APP {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    let idle_s = idle.elapsed().as_secs_f64();
    println!(
        "hub ouvert immobile              {:>7.1} ms de processeur en {idle_s:.1} s ({:.3} % d'un cœur)",
        cpu_ms() - cpu0,
        (cpu_ms() - cpu0) / (idle_s * 10.0)
    );

    drop(cards);
    drop(surface);
    drop(backdrop);
    drop(capture_bitmap);
    gpu.clear_caches();
    hub_sys::native::trim_working_set();
    Ok(device)
}
