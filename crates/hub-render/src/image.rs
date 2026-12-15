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
