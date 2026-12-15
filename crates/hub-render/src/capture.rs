//! Capture d'un écran (`Native.CaptureScreen`) : BitBlt de l'écran vers une image BGRA, en pixels physiques.

use crate::image::Image;
use hub_core::primitives::Rect;
use windows::Win32::Graphics::Gdi::*;

/// `None` si Windows refuse la capture (bureau sécurisé, session verrouillée).
pub fn capture_screen(monitor_px: Rect) -> Option<Image> {
    let (x, y, w, h) = (monitor_px.x as i32, monitor_px.y as i32, monitor_px.width as i32, monitor_px.height as i32);
    if w <= 0 || h <= 0 {
        return None;
    }
    // SAFETY: contextes et bitmap GDI créés puis libérés ici ; tampon de la taille exacte demandée à GetDIBits.
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp.into());
        let ok = BitBlt(mem, 0, 0, w, h, Some(screen), x, y, SRCCOPY).is_ok();
        SelectObject(mem, old);
        let mut img = Image::new(w as u32, h as u32);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // lignes de haut en bas
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let lines = if ok { GetDIBits(mem, bmp, 0, h as u32, Some(img.pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS) } else { 0 };
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        if lines != h {
            return None;
        }
        for p in img.pixels.chunks_exact_mut(4) {
            p[3] = 255; // l'écran est opaque
        }
        Some(img)
    }
}
