//! Planche de comparaison : référence WPF (en haut) et rendu Rust (en bas), sur fond sombre, agrandis.
//! `cargo run -p hub-render --example comparer -- <nom> <zoom>`
use hub_render::image::{load_png, save_png, Image};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let name = &args[1];
    let zoom: u32 = args.get(2).and_then(|z| z.parse().ok()).unwrap_or(3);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let a = load_png(&root.join("tests/reference").join(format!("{name}.png"))).unwrap();
    let b = load_png(&root.join("../../target/parity").join(format!("{name}.rust.png"))).unwrap();
    let (w, h) = (a.width * zoom, a.height * zoom);
    let mut out = Image::new(w, h * 2 + 4);
    for (k, img) in [&a, &b].iter().enumerate() {
        for y in 0..h {
            for x in 0..w {
                let p = img.pixel(x / zoom, y / zoom);
                let a = p[3] as u32;
                let o = (((y + k as u32 * (h + 4)) * w + x) * 4) as usize;
                for c in 0..3 {
                    out.pixels[o + c] = (p[c] as u32 + 30 * (255 - a) / 255) as u8;
                    // fond gris foncé (30)
                }
                out.pixels[o + 3] = 255;
            }
        }
    }
    save_png(&out, &root.join("../../target/parity").join(format!("{name}.comparaison.png"))).unwrap();
}
