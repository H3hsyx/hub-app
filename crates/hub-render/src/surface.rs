//! Surface d'affichage d'une fenêtre : chaîne d'échange DirectComposition (alpha prémultiplié, sans copie par DWM),
//! dessinée par Direct2D en unités indépendantes du DPI.

use crate::gpu::{props, Gpu};
use windows::core::{Interface, Result};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

pub struct Surface {
    swap: IDXGISwapChain1,
    _dcomp: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    target_bitmap: ID2D1Bitmap1,
    pub width: u32,
    pub height: u32,
    /// facteur DPI de l'écran (1.25 à 125 %)
    pub scale: f32,
}

impl Surface {
    pub fn new(gpu: &Gpu, hwnd: HWND, width: u32, height: u32, scale: f32) -> Result<Self> {
        // SAFETY: objets DXGI/DirectComposition créés sur l'appareil du Gpu, possédés par Surface.
        unsafe {
            let dxgi: IDXGIDevice = gpu.d3d.cast()?;
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: width,
                Height: height,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let swap = factory.CreateSwapChainForComposition(&gpu.d3d, &desc, None)?;
            let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let target = dcomp.CreateTargetForHwnd(hwnd, true)?;
            let visual = dcomp.CreateVisual()?;
            visual.SetContent(&swap)?;
            target.SetRoot(&visual)?;
            dcomp.Commit()?;
            let surface: IDXGISurface = swap.GetBuffer(0)?;
            let mut p = props(D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW);
            p.dpiX = 96.0 * scale;
            p.dpiY = 96.0 * scale;
            let target_bitmap = gpu.dc.CreateBitmapFromDxgiSurface(&surface, Some(&p))?;
            Ok(Surface { swap, _dcomp: dcomp, _target: target, _visual: visual, target_bitmap, width, height, scale })
        }
    }

    /// Dessine une image (en unités indépendantes du DPI) puis l'affiche à la prochaine synchronisation verticale.
    pub fn frame(&self, gpu: &Gpu, draw: impl FnOnce(&ID2D1DeviceContext) -> Result<()>) -> Result<()> {
        // SAFETY: dessin encadré sur la cible de la chaîne d'échange, puis présentation.
        unsafe {
            gpu.dc.SetTarget(&self.target_bitmap);
            gpu.dc.SetDpi(96.0 * self.scale, 96.0 * self.scale);
            gpu.dc.BeginDraw();
            let drawn = draw(&gpu.dc);
            gpu.dc.EndDraw(None, None)?;
            gpu.dc.SetTarget(None);
            gpu.dc.SetDpi(96.0, 96.0);
            drawn?;
            self.swap.Present(1, DXGI_PRESENT(0)).ok()
        }
    }
}
