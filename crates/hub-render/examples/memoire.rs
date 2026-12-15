//! Diagnostic : mémoire privée et temps de création/libération de l'appareil graphique.
use hub_render::Gpu;
use std::time::Instant;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::GetCurrentProcess;

fn private() -> f64 {
    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
    unsafe {
        let _ =
            GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS, std::mem::size_of_val(&c) as u32);
    }
    c.PrivateUsage as f64 / 1_048_576.0
}

fn main() {
    println!("départ                 {:>6.1} Mo", private());
    for software in [false, false, true] {
        let t = Instant::now();
        let gpu = Gpu::new(software).unwrap();
        let created = t.elapsed().as_secs_f64() * 1000.0;
        let img = hub_render::Image::new(2560, 1440);
        let b = gpu.bitmap(&img).unwrap();
        println!("appareil {} créé en {created:>6.1} ms : {:>6.1} Mo", if software { "WARP" } else { "GPU " }, private());
        drop(b);
        drop(img);
        unsafe {
            use windows::core::Interface;
            let ctx = gpu.d3d.GetImmediateContext().unwrap();
            ctx.ClearState();
            ctx.Flush();
            let _ = gpu.d3d.cast::<windows::Win32::Graphics::Dxgi::IDXGIDevice3>().map(|d| d.Trim());
        }
        drop(gpu);
        println!("  libéré                {:>6.1} Mo", private());
    }
}
