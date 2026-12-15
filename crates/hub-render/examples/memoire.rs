//! Diagnostic mémoire, sans fenêtre ni touche : répète ce que fait une ouverture du hub (capture, verre dépoli,
//! cartes, images du fond flouté) sur un même appareil graphique, et affiche la mémoire privée après chaque cycle.
//! `cargo run --release -p hub-render --example memoire -- [cycles] [vider]`
use hub_core::primitives::rect;
use hub_core::theme::GlassTheme;
use hub_core::WidgetStyle;
use hub_render::background::draw_background;
use hub_render::glass::{create_backdrop, draw_card, Card};
use hub_render::Gpu;
use std::time::Instant;
use windows::core::Interface;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::GetCurrentProcess;

fn private() -> f64 {
    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
    // SAFETY: structure de la taille annoncée, processus courant.
    unsafe {
        let _ =
            GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS, std::mem::size_of_val(&c) as u32);
    }
    c.PrivateUsage as f64 / 1_048_576.0
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cycles: u32 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(15);
    let flush = args.iter().any(|a| a == "vider");
    let only = |part: &str| !args.iter().any(|a| a.starts_with("seul-")) || args.iter().any(|a| a == &format!("seul-{part}"));
    println!("départ                       {:>6.1} Mo", private());
    let t = Instant::now();
    let gpu = Gpu::new(false).unwrap();
    println!("appareil créé en {:>5.1} ms     {:>6.1} Mo", t.elapsed().as_secs_f64() * 1000.0, private());
    let monitor = hub_sys::native::monitor_at_cursor();
    let theme = GlassTheme::default();
    let style = WidgetStyle::default();
    for i in 1..=cycles {
        {
            let capture = hub_render::capture::capture_screen(monitor).unwrap();
            let capture_bitmap = gpu.bitmap(&capture).unwrap();
            let backdrop = create_backdrop(&gpu, &capture, if only("verre") || only("cartes") { 1.0 } else { 8.0 }).unwrap();
            let mut cards = Vec::new();
            for k in 0..if only("cartes") { 9 } else { 0 } {
                let r = rect(100.0 + k as f64 * 40.0, 100.0, 360.0, 220.0);
                cards.push(
                    gpu.render_bitmap(408, 268, 1.0, |_| {
                        draw_card(
                            &gpu,
                            &Card {
                                bounds: rect(24.0, 24.0, r.width, r.height),
                                style: &style,
                                theme: &theme,
                                backdrop: Some(&backdrop),
                                sample: rect(0.1, 0.1, 0.2, 0.2),
                                advanced: true,
                                pointer: Default::default(),
                                highlight: 0.0,
                            },
                        )
                    })
                    .unwrap(),
                );
            }
            // images de l'animation : le fond flouté redessiné 100 fois
            for f in 0..if only("fond") { 100 } else { 0 } {
                gpu.render_bitmap(2560, 1440, 1.0, |_| draw_background(&gpu, &capture_bitmap, 2560.0, 1440.0, f as f64 * 0.4, 0.35))
                    .unwrap();
            }
        }
        if flush {
            // SAFETY: vide l'état et les commandes en attente du contexte Direct3D.
            unsafe {
                gpu.device.ClearResources(0); // caches d'images intermédiaires de Direct2D
                let ctx = gpu.d3d.GetImmediateContext().unwrap();
                ctx.ClearState();
                ctx.Flush();
                let _ = gpu.d3d.cast::<windows::Win32::Graphics::Dxgi::IDXGIDevice3>().map(|d| d.Trim());
            }
        }
        println!("après l'ouverture {i:>2}          {:>6.1} Mo", private());
    }
    drop(gpu);
    println!("appareil rendu               {:>6.1} Mo", private());
}
