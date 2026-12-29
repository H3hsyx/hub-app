//! Images en mémoire (BGRA prémultiplié, comme `Pbgra32` en WPF) et lecture / écriture PNG par WIC.

use windows::core::{Result, GUID, HSTRING};
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};

#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// BGRA prémultiplié, lignes contiguës (`width * 4` octets)
    pub pixels: Vec<u8>,
}

impl Image {
    pub fn new(width: u32, height: u32) -> Self {
        Image { width, height, pixels: vec![0; (width * height * 4) as usize] }
    }

    /// Retire les marges transparentes des icônes Windows. Le canevas carré
    /// conserve les proportions du dessin quand il est placé dans une tuile.
    pub fn fitted_icon(self) -> Self {
        let (mut left, mut top, mut right, mut bottom) = (self.width, self.height, 0, 0);
        for y in 0..self.height {
            for x in 0..self.width {
                if self.pixel(x, y)[3] != 0 {
                    left = left.min(x);
                    top = top.min(y);
                    right = right.max(x + 1);
                    bottom = bottom.max(y + 1);
                }
            }
        }
        if right == 0 {
            return self;
        }
        let (w, h) = (right - left, bottom - top);
        let side = w.max(h);
        if side == self.width && side == self.height {
            return self;
        }
        let mut out = Self::new(side, side);
        for row in 0..h {
            let from = (((top + row) * self.width + left) * 4) as usize;
            let to = ((((side - h) / 2 + row) * side + (side - w) / 2) * 4) as usize;
            let len = w as usize * 4;
            out.pixels[to..to + len].copy_from_slice(&self.pixels[from..from + len]);
        }
        out
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2], self.pixels[i + 3]]
    }
}

pub(crate) fn wic() -> Result<IWICImagingFactory> {
    // SAFETY: initialisation COM du fil (sans effet si déjà faite) puis création de la fabrique WIC.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
    }
}

pub fn load_png(path: &std::path::Path) -> Result<Image> {
    let wic = wic()?;
    // SAFETY: objets WIC possédés ; tampon de la taille exacte de l'image.
    unsafe {
        let decoder =
            wic.CreateDecoderFromFilename(&HSTRING::from(path.as_os_str()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let (mut w, mut h) = (0, 0);
        conv.GetSize(&mut w, &mut h)?;
        let mut img = Image::new(w, h);
        conv.CopyPixels(std::ptr::null(), w * 4, &mut img.pixels)?;
        Ok(img)
    }
}

/// Image d'un fichier en mémoire (JPEG, PNG, ICO…), réduite à `max_width` au plus ; la plus grande image du fichier.
pub fn decode(data: &[u8], max_width: u32) -> Result<Image> {
    decode_bounds(data, max_width, false)
}
pub fn photo(data: &[u8]) -> Result<Image> {
    decode_bounds(data, 1600, true)
}
fn decode_bounds(data: &[u8], max_width: u32, photo: bool) -> Result<Image> {
    let wic = wic()?;
    // SAFETY: `data` vit plus longtemps que le flux ; tampon de la taille exacte de l'image.
    unsafe {
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(data)?;
        let decoder = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let mut best = None;
        for i in 0..if photo { 1 } else { decoder.GetFrameCount()? } {
            let frame = decoder.GetFrame(i)?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h)?;
            if best.as_ref().is_none_or(|(_, bw, _)| w > *bw) {
                best = Some((frame, w, h));
            }
        }
        let Some((frame, w, h)) = best.filter(|(_, w, h)| *w > 0 && *h > 0) else { return Err(windows::Win32::Foundation::E_FAIL.into()) };
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let (tw, th) = if photo && h > w && h > max_width {
            (((w as f64 * max_width as f64 / h as f64).round() as u32).max(1), max_width)
        } else if w > max_width {
            (max_width, ((h as f64 * max_width as f64 / w as f64).round() as u32).max(1))
        } else {
            (w, h)
        };
        let mut img = Image::new(tw, th);
        if tw == w && th == h {
            conv.CopyPixels(std::ptr::null(), tw * 4, &mut img.pixels)?;
        } else {
            let scaler = wic.CreateBitmapScaler()?;
            scaler.Initialize(&conv, tw, th, WICBitmapInterpolationModeFant)?;
            scaler.CopyPixels(std::ptr::null(), tw * 4, &mut img.pixels)?;
        }
        Ok(img)
    }
}

/// Enregistre en PNG (alpha non prémultiplié, comme le fait WPF).
pub fn save_png(img: &Image, path: &std::path::Path) -> Result<()> {
    let mut straight = img.pixels.clone();
    for p in straight.chunks_exact_mut(4) {
        let a = p[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    let wic = wic()?;
    // SAFETY: objets WIC possédés ; tampon de la taille de l'image.
    unsafe {
        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path.as_os_str()), GENERIC_WRITE.0)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.expect("cadre PNG");
        frame.Initialize(None)?;
        frame.SetSize(img.width, img.height)?;
        let mut format: GUID = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut format)?;
        frame.WritePixels(img.height, img.width * 4, &straight)?;
        frame.Commit()?;
        encoder.Commit()
    }
}

#[test]
fn icone_centree_sans_marges() {
    let mut img = Image::new(12, 12);
    for y in 5..7 {
        for x in 3..9 {
            img.pixels[(y * 12 + x) * 4 + 3] = 255;
        }
    }
    let out = img.fitted_icon();
    assert_eq!((out.width, out.height), (6, 6));
    assert_eq!(out.pixel(0, 2)[3], 255);
    assert_eq!(out.pixel(5, 3)[3], 255);
    assert_eq!(out.pixel(2, 4)[3], 0);
    assert_eq!(Image::new(8, 8).fitted_icon(), Image::new(8, 8));
}
