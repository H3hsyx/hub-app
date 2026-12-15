//! Comparaison d'images pour la parité visuelle avec la version C#.

use crate::image::Image;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Diff {
    /// plus grand écart sur un canal (0-255)
    pub max: u8,
    /// écart moyen par canal (0-255)
    pub mean: f64,
    /// part des pixels dont un canal s'écarte de plus de 8 (seuil où un œil attentif peut commencer à voir une différence)
    pub visible: f64,
}

/// Écart entre deux images de même taille (BGRA prémultiplié) ; `None` si les tailles diffèrent.
pub fn diff(a: &Image, b: &Image) -> Option<Diff> {
    if (a.width, a.height) != (b.width, b.height) {
        return None;
    }
    let (mut max, mut sum, mut visible) = (0u8, 0u64, 0u64);
    for (pa, pb) in a.pixels.chunks_exact(4).zip(b.pixels.chunks_exact(4)) {
        let mut worst = 0;
        for c in 0..4 {
            let d = pa[c].abs_diff(pb[c]);
            sum += d as u64;
            worst = worst.max(d);
        }
        max = max.max(worst);
        if worst > 8 {
            visible += 1;
        }
    }
    let n = (a.width * a.height) as f64;
    Some(Diff { max, mean: sum as f64 / (n * 4.0), visible: visible as f64 / n })
}

/// Image des écarts, amplifiés ×8, pour voir où les rendus diffèrent.
pub fn diff_image(a: &Image, b: &Image) -> Image {
    let mut out = Image::new(a.width, a.height);
    for ((o, pa), pb) in out.pixels.chunks_exact_mut(4).zip(a.pixels.chunks_exact(4)).zip(b.pixels.chunks_exact(4)) {
        for c in 0..3 {
            o[c] = pa[c].abs_diff(pb[c]).saturating_mul(8);
        }
        o[3] = 255;
    }
    out
}

/// Écart après un très léger flou 3×3 des deux images : ignore les différences d'anticrénelage d'un pixel
/// (invisibles à distance normale) mais garde les vraies différences de forme ou de position.
/// Utile pour les traits fins et le texte, où chaque pixel est un bord.
pub fn diff_smoothed(a: &Image, b: &Image) -> Option<Diff> {
    diff(&box3(a), &box3(b))
}

fn box3(img: &Image) -> Image {
    let (w, h) = (img.width as i64, img.height as i64);
    let mut out = Image::new(img.width, img.height);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 4];
            let mut n = 0;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (sx, sy) = (x + dx, y + dy);
                    if sx >= 0 && sy >= 0 && sx < w && sy < h {
                        let p = img.pixel(sx as u32, sy as u32);
                        for c in 0..4 {
                            sum[c] += p[c] as u32;
                        }
                        n += 1;
                    }
                }
            }
            let o = ((y * w + x) * 4) as usize;
            for c in 0..4 {
                out.pixels[o + c] = ((sum[c] + n / 2) / n) as u8;
            }
        }
    }
    out
}
