//! Appareil graphique : Direct3D 11 (avec repli logiciel WARP) et contexte Direct2D 1.1.

use crate::image::Image;
use std::mem::ManuallyDrop;
use windows::core::{Interface, Result};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;

pub struct Gpu {
    pub d3d: ID3D11Device,
    pub factory: ID2D1Factory1,
    pub device: ID2D1Device,
    pub dc: ID2D1DeviceContext,
}

pub(crate) fn props(options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: options,
        colorContext: ManuallyDrop::new(None),
    }
}

impl Gpu {
    /// `software` : WARP (rendu processeur de Direct3D), pour des tests identiques sur toutes les machines.
    pub fn new(software: bool) -> Result<Self> {
        let driver = if software { D3D_DRIVER_TYPE_WARP } else { D3D_DRIVER_TYPE_HARDWARE };
        let mut d3d = None;
        // SAFETY: création standard ; les interfaces renvoyées sont possédées par Gpu.
        unsafe {
            let created = D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                None,
            );
            if created.is_err() && !software {
                return Self::new(true); // pas de carte graphique utilisable : rendu logiciel
            }
            created?;
            let d3d: ID3D11Device = d3d.expect("appareil Direct3D");
            let dxgi: IDXGIDevice = d3d.cast()?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let device = factory.CreateDevice(&dxgi)?;
            let dc = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            Ok(Gpu { d3d, factory, device, dc })
        }
    }

    /// Création sur un autre fil, pendant que le fil principal capture l'écran (ouverture à froid plus rapide).
    pub fn new_in_background(software: bool) -> std::thread::JoinHandle<Result<Gpu>> {
        std::thread::spawn(move || Gpu::new(software))
    }

    /// Fin d'une ouverture ou fermeture : rend les images intermédiaires gardées en cache par Direct2D
    /// et vide les commandes en attente (mesuré : -30 à -40 Mo sur le palier).
    pub fn clear_caches(&self) {
        // SAFETY: appels sans pointeur sur des objets possédés.
        unsafe {
            self.device.ClearResources(0);
            if let Ok(ctx) = self.d3d.GetImmediateContext() {
                ctx.Flush();
            }
        }
    }

    pub fn bitmap(&self, img: &Image) -> Result<ID2D1Bitmap1> {
        // SAFETY: données de taille width*height*4, pas = width*4.
        unsafe {
            self.dc.CreateBitmap(
                D2D_SIZE_U { width: img.width, height: img.height },
                Some(img.pixels.as_ptr().cast()),
                img.width * 4,
                &props(D2D1_BITMAP_OPTIONS_NONE),
            )
        }
    }

    pub fn target(&self, width: u32, height: u32) -> Result<ID2D1Bitmap1> {
        // SAFETY: bitmap cible sans données initiales.
        unsafe { self.dc.CreateBitmap(D2D_SIZE_U { width, height }, None, 0, &props(D2D1_BITMAP_OPTIONS_TARGET)) }
    }

    /// Dessine hors écran sur une bitmap transparente de `width × height` pixels, gardée sur la carte graphique.
    /// `scale` : facteur DPI (le dessin se fait en unités indépendantes du DPI).
    pub fn render_bitmap(
        &self,
        width: u32,
        height: u32,
        scale: f32,
        draw: impl FnOnce(&ID2D1DeviceContext) -> Result<()>,
    ) -> Result<ID2D1Bitmap1> {
        let mut p = props(D2D1_BITMAP_OPTIONS_TARGET);
        p.dpiX = 96.0 * scale;
        p.dpiY = 96.0 * scale;
        // SAFETY: bitmap cible créée ici ; dessin encadré par BeginDraw/EndDraw.
        unsafe {
            let target = self.dc.CreateBitmap(D2D_SIZE_U { width, height }, None, 0, &p)?;
            self.dc.SetTarget(&target);
            self.dc.SetDpi(96.0 * scale, 96.0 * scale);
            self.dc.BeginDraw();
            self.dc.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            let drawn = draw(&self.dc);
            self.dc.EndDraw(None, None)?;
            self.dc.SetTarget(None);
            self.dc.SetDpi(96.0, 96.0);
            drawn?;
            Ok(target)
        }
    }

    /// Dessine hors écran sur une image transparente de `width × height`, puis la relit.
    pub fn render(&self, width: u32, height: u32, draw: impl FnOnce(&ID2D1DeviceContext) -> Result<()>) -> Result<Image> {
        let target = self.render_bitmap(width, height, 1.0, draw)?;
        self.read(&target)
    }

    pub fn read(&self, bitmap: &ID2D1Bitmap1) -> Result<Image> {
        // SAFETY: copie vers une bitmap lisible par le processeur, lue ligne par ligne selon son pas, puis libérée.
        unsafe {
            let size = bitmap.GetPixelSize();
            let cpu = self.dc.CreateBitmap(size, None, 0, &props(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW))?;
            cpu.CopyFromBitmap(None, bitmap, None)?;
            let map = cpu.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut img = Image::new(size.width, size.height);
            let row = (size.width * 4) as usize;
            for y in 0..size.height as usize {
                let src = std::slice::from_raw_parts(map.bits.add(y * map.pitch as usize), row);
                img.pixels[y * row..(y + 1) * row].copy_from_slice(src);
            }
            cpu.Unmap()?;
            Ok(img)
        }
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        // SAFETY: vide l'état et les commandes en attente avant la libération de l'appareil (mesuré : 76 -> 18 Mo).
        unsafe {
            self.dc.SetTarget(None);
            if let Ok(ctx) = self.d3d.GetImmediateContext() {
                ctx.ClearState();
                ctx.Flush();
            }
            if let Ok(d) = self.d3d.cast::<windows::Win32::Graphics::Dxgi::IDXGIDevice3>() {
                d.Trim();
            }
        }
    }
}
