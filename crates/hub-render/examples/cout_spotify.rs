//! Temps processeur et temps réel d'une image du widget Spotify (vinyle, puis 60 lignes de paroles), hors écran.
use hub_core::primitives::rect;
use hub_render::spotify::{draw, LyricMotion, Scene, View};
use hub_render::Gpu;
use std::time::Instant;

fn main() {
    let gpu = Gpu::new(false).unwrap();
    let cover = gpu.bitmap(&hub_render::Image::new(400, 400)).unwrap();
    let lines: Vec<String> = (0..60).map(|i| format!("Une ligne de paroles un peu longue numéro {i}")).collect();
    let styles = Default::default();
    for (name, mode, lyrics, w, h) in [
        ("vinyle", "vinyl", false, 460.0, 460.0),
        ("vinyle et paroles", "vinyl", true, 460.0, 620.0),
        ("paroles", "lyrics", true, 460.0, 420.0),
        ("mini", "mini", false, 460.0, 150.0),
        ("pile", "stack", false, 460.0, 460.0),
        ("anneau", "ring", false, 460.0, 460.0),
    ] {
        let target = gpu.target((w * 1.5) as u32, (h * 1.5) as u32).unwrap();
        for replay in [false, true] {
            let mut scene: Option<Scene> = None;
            let mut one = |i: usize| {
                let v = View {
                    mode,
                    lyrics,
                    queue: false,
                    styles: &styles,
                    title: "Midnight City",
                    artist: "M83",
                    elapsed: "1:24",
                    remaining: "-2:39",
                    cover: Some(&cover),
                    reserve_lyrics: false,
                    cover_in: 1.0,
                    progress: 0.35,
                    playing: true,
                    enabled: true,
                    spin: i as f64,
                    slide: 34.0,
                    back_left: None,
                    back_right: None,
                    lines: if lyrics { &lines } else { &[] },
                    lyric: LyricMotion::still(20),
                    has_track: true,
                    upcoming: &[],
                    connected: false,
                    chrome: 1.0,
                    logo: None,
                    advanced: true,
                    hover: None,
                    press: None,
                    smoked: false,
                    glow: 1.0,
                    glow_out: None,
                };
                unsafe {
                    gpu.dc.SetTarget(&target);
                    gpu.dc.SetDpi(144.0, 144.0);
                    gpu.dc.BeginDraw();
                    if replay {
                        let s = scene.get_or_insert_with(|| Scene::record(&gpu, rect(0.0, 0.0, w, h), &v).unwrap());
                        s.draw(&gpu, v.spin, v.slide).unwrap();
                    } else {
                        draw(&gpu, rect(0.0, 0.0, w, h), &v).unwrap();
                    }
                    gpu.dc.EndDraw(None, None).unwrap();
                }
            };
            (0..20).for_each(&mut one);
            let t = Instant::now();
            (0..200).for_each(&mut one);
            println!(
                "{name:<20} {} {:.2} ms par image",
                if replay { "rejoué" } else { "direct" },
                t.elapsed().as_secs_f64() * 1000.0 / 200.0
            );
        }
    }
}
