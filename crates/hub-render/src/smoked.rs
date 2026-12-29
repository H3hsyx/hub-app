//! Matériau « verre fumé » V2 (planches Hub-Verre-Fume-V2, finition Neutre) : réutilisable par toutes les cartes.
//!
//! Pile de calques reprise de `Figma/code.js` (« Widget / Horloge ») : ombre portée (0, 14, flou 28), fond flouté et
//! réfracté près des bords, teinte #303236 à 48 %, trois dégradés de surface, reflets elliptiques en haut et en bas,
//! deux filets lumineux, liseré extérieur dégradé et liseré intérieur diagonal, ombre interne claire (0, 2, flou 10).
//! La réfraction est faite sur la carte graphique : un effet de déplacement (`DisplacementMap`) lit le fond vers
//! l'extérieur dans une bande de 14 DIP le long du contour, d'au plus 5 DIP, un peu plus pour le rouge que pour le
//! bleu (dispersion 0,025).

use crate::glass::{rf, rgba, rounded, solid, v2, Backdrop, Card};
use crate::gpu::Gpu;
use hub_core::color::parse_color;
use hub_core::primitives::{rect, Point, Rect};
use windows::core::{Interface, Result};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;

/// Réglages Figma de la finition Neutre.
pub const TINT: [u8; 3] = [0x30, 0x32, 0x36];
/// Planche 12, finition Neutre.
pub const TINT_OPACITY: f64 = 0.48;
/// largeur de la bande réfractée et déplacement maximal (DIP), pour une réfraction de 0,68
pub const BAND: f64 = 14.0;
pub const MAX_SHIFT: f64 = 5.0;
pub const DISPERSION: f64 = 0.025;
/// dépoli propre au verre (DIP)
pub const FROST_SIGMA: f64 = 8.0;
/// saturation du fond vu à travers le verre (verre neutre, sans dominante colorée)
pub const BACKDROP_SATURATION: f32 = 0.45;
const LIGHT: [u8; 3] = [0xF5, 0xF8, 0xFF];

thread_local! {
    /// Contenu d'une carte en verre fumé en cours de dessin : les composants communs (en-tête, boutons ronds, barres,
    /// tuiles) prennent alors leur variante verre fumé, sans que chaque widget ait à la choisir.
    static ACTIVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Vrai pendant le dessin du contenu d'une carte en verre fumé.
pub(crate) fn thumbnail(gpu: &Gpu, img: &ID2D1Bitmap1, r: Rect, radius: f64, zoom: f64) -> Result<()> {
    let brush = crate::spotify::image_brush(gpu, img, r)?;
    // SAFETY: pinceau du contexte courant, utilisé uniquement pendant BeginDraw.
    unsafe {
        if active() {
            // Annuler le zoom sur le masque pour que les coins restent immobiles.
            let w = r.width / zoom;
            let h = r.height / zoom;
            let mask = rect(r.x + (r.width - w) * 0.5, r.y + (r.height - h) * 0.5, w, h);
            gpu.dc.FillRoundedRectangle(&rounded(mask, radius / zoom), &brush);
        } else {
            gpu.dc.FillRectangle(&rf(r), &brush);
        }
    }
    Ok(())
}
pub fn active() -> bool {
    ACTIVE.with(|a| a.get())
}

/// Dessine `f` avec (ou sans) la variante verre fumé des composants communs.
pub fn scope<R>(on: bool, f: impl FnOnce() -> R) -> R {
    let before = ACTIVE.with(|a| a.replace(on));
    let r = f();
    ACTIVE.with(|a| a.set(before));
    r
}

type Stops<'a> = &'a [(f32, [u8; 3], f64)];

fn brush_stops(dc: &ID2D1DeviceContext, s: Stops) -> Result<ID2D1GradientStopCollection> {
    let list: Vec<D2D1_GRADIENT_STOP> = s
        .iter()
        .map(|(o, c, a)| D2D1_GRADIENT_STOP {
            position: *o,
            color: D2D1_COLOR_F { r: c[0] as f32 / 255.0, g: c[1] as f32 / 255.0, b: c[2] as f32 / 255.0, a: *a as f32 },
        })
        .collect();
    let rt: &ID2D1RenderTarget = dc; // interpolation sRGB (gamma 2,2), comme Figma
                                     // SAFETY: arrêts valides pendant l'appel.
    unsafe { rt.CreateGradientStopCollection(&list, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }
}

/// Dégradé linéaire relatif au rectangle : « v » (haut → bas), « h » (gauche → droite), « diag » (coin à coin).
pub(crate) fn linear(dc: &ID2D1DeviceContext, r: Rect, dir: &str, s: Stops) -> Result<ID2D1Brush> {
    let (a, b) = match dir {
        "v" => ((r.x, r.y), (r.x, r.bottom())),
        "h" => ((r.x, r.y), (r.right(), r.y)),
        _ => ((r.x, r.y), (r.right(), r.bottom())),
    };
    let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v2(a.0, a.1), endPoint: v2(b.0, b.1) };
    // SAFETY: pinceau créé pendant BeginDraw de l'appelant.
    unsafe { dc.CreateLinearGradientBrush(&props, None, &brush_stops(dc, s)?)?.cast() }
}

fn radial(dc: &ID2D1DeviceContext, c: (f64, f64), rx: f64, ry: f64, s: Stops) -> Result<ID2D1RadialGradientBrush> {
    let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
        center: v2(c.0, c.1),
        gradientOriginOffset: v2(0.0, 0.0),
        radiusX: rx as f32,
        radiusY: ry as f32,
    };
    // SAFETY: pinceau créé pendant BeginDraw de l'appelant.
    unsafe { dc.CreateRadialGradientBrush(&props, None, &brush_stops(dc, s)?) }
}

pub(crate) fn ellipse_light(dc: &ID2D1DeviceContext, e: Rect, peak: f64) -> Result<()> {
    let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
        center: v2(e.x + e.width / 2.0, e.y + e.height / 2.0),
        gradientOriginOffset: v2(0.0, 0.0),
        radiusX: (e.width / 2.0) as f32,
        radiusY: (e.height / 2.0) as f32,
    };
    let s = [(0.0, LIGHT, peak), (0.42, LIGHT, peak * 0.42), (1.0, LIGHT, 0.0)];
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe {
        let b = dc.CreateRadialGradientBrush(&props, None, &brush_stops(dc, &s)?)?;
        dc.FillEllipse(&D2D1_ELLIPSE { point: props.center, radiusX: props.radiusX, radiusY: props.radiusY }, &b);
    }
    Ok(())
}

/// Distance signée au contour arrondi (négative dedans) et normale vers l'extérieur.
fn sdf(px: f64, py: f64, w: f64, h: f64, r: f64) -> (f64, f64, f64) {
    let (hx, hy) = (w / 2.0, h / 2.0);
    let (dx, dy) = (px - hx, py - hy);
    let (qx, qy) = (dx.abs() - (hx - r), dy.abs() - (hy - r));
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    let outside = (ox * ox + oy * oy).sqrt();
    let d = outside + qx.max(qy).min(0.0) - r;
    let (nx, ny) = if ox > 0.0 || oy > 0.0 {
        let l = outside.max(1e-6);
        (ox / l, oy / l)
    } else if qx > qy {
        (1.0, 0.0)
    } else {
        (0.0, 1.0)
    };
    (d, nx * dx.signum(), ny * dy.signum())
}

/// Carte de déplacement (rouge : x, vert : y ; 0,5 = immobile), en pixels de `scale` : lecture vers l'extérieur dans la
/// bande du contour, adoucie (carré de la proximité au bord).
fn displacement_map(gpu: &Gpu, w: f64, h: f64, radius: f64, scale: f64) -> Result<ID2D1Bitmap1> {
    let (pw, ph) = ((w * scale).ceil().max(1.0) as u32, (h * scale).ceil().max(1.0) as u32);
    let mut img = crate::image::Image::new(pw, ph);
    for y in 0..ph {
        for x in 0..pw {
            let (d, nx, ny) = sdf((x as f64 + 0.5) / scale, (y as f64 + 0.5) / scale, w, h, radius);
            let t = (-d).clamp(0.0, BAND);
            let f = (1.0 - t / BAND).powi(2);
            // ±1 dans la carte = ±MAX_SHIFT (l'échelle de l'effet vaut 2 × MAX_SHIFT)
            let (vx, vy) = (0.5 + 0.5 * nx * f, 0.5 + 0.5 * ny * f);
            let i = ((y * pw + x) * 4) as usize;
            // BGRA prémultiplié, opaque
            img.pixels[i] = 128;
            img.pixels[i + 1] = (vy * 255.0).round() as u8;
            img.pixels[i + 2] = (vx * 255.0).round() as u8;
            img.pixels[i + 3] = 255;
        }
    }
    let dpi = 96.0 * scale as f32;
    // SAFETY: données de pw × ph × 4 octets ; résolution réglée pour que la carte couvre `w × h` DIP.
    unsafe {
        gpu.dc.CreateBitmap(
            D2D_SIZE_U { width: pw, height: ph },
            Some(img.pixels.as_ptr().cast()),
            pw * 4,
            &D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi,
                dpiY: dpi,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: std::mem::ManuallyDrop::new(None),
            },
        )
    }
}

fn set_f32(e: &ID2D1Effect, prop: u32, v: f32) -> Result<()> {
    // SAFETY: propriété flottante de l'effet.
    unsafe { e.SetValue(prop, D2D1_PROPERTY_TYPE_FLOAT, &v.to_le_bytes()) }
}

fn set_enum(e: &ID2D1Effect, prop: u32, v: u32) -> Result<()> {
    // SAFETY: propriété énumérée de l'effet.
    unsafe { e.SetValue(prop, D2D1_PROPERTY_TYPE_ENUM, &v.to_le_bytes()) }
}

fn set_vec4(e: &ID2D1Effect, prop: u32, v: [f32; 4]) -> Result<()> {
    let bytes: Vec<u8> = v.iter().flat_map(|f| f.to_le_bytes()).collect();
    // SAFETY: propriété vecteur de l'effet.
    unsafe { e.SetValue(prop, D2D1_PROPERTY_TYPE_VECTOR4, &bytes) }
}

/// Fond flouté sous la carte, réfracté près des bords (trois déplacements légèrement différents pour la dispersion).
fn refracted_backdrop(gpu: &Gpu, b: Rect, radius: f64, bd: &Backdrop, sample: Rect, strength: f64) -> Result<()> {
    let dc = &gpu.dc;
    // SAFETY: liste de commandes et effets créés et dessinés pendant BeginDraw de l'appelant ; cible remise.
    unsafe {
        let source = bd.scene.as_ref().unwrap_or(&bd.frosted);
        let size = source.GetSize();
        let (sw, sh) = (size.width as f64, size.height as f64);
        // le fond est lu un peu au-delà de la carte : le contour montre ce qui est juste à côté
        let m = MAX_SHIFT * 2.0;
        let (fx, fy) = (sample.width / b.width.max(1.0), sample.height / b.height.max(1.0));
        let src = D2D_RECT_F {
            left: ((sample.x - m * fx) * sw) as f32,
            top: ((sample.y - m * fy) * sh) as f32,
            right: ((sample.right() + m * fx) * sw) as f32,
            bottom: ((sample.bottom() + m * fy) * sh) as f32,
        };
        let target = dc.GetTarget().ok();
        let list = dc.CreateCommandList()?;
        dc.SetTarget(&list);
        let mut old = windows_numerics::Matrix3x2::default();
        dc.GetTransform(&mut old);
        dc.SetTransform(&windows_numerics::Matrix3x2::identity());
        dc.DrawBitmap(
            source,
            Some(&rf(rect(-m, -m, b.width + 2.0 * m, b.height + 2.0 * m))),
            1.0,
            D2D1_INTERPOLATION_MODE_LINEAR,
            Some(&src),
            None,
        );
        dc.SetTransform(&old);
        list.Close()?;
        dc.SetTarget(target.as_ref());

        let mut dpi = (96.0f32, 96.0f32);
        dc.GetDpi(&mut dpi.0, &mut dpi.1);
        let map = displacement_map(gpu, b.width, b.height, radius, dpi.0 as f64 / 96.0)?;
        let composite = dc.CreateEffect(&CLSID_D2D1Composite)?;
        set_enum(&composite, D2D1_COMPOSITE_PROP_MODE.0 as u32, D2D1_COMPOSITE_MODE_PLUS.0 as u32)?;
        composite.SetInputCount(3)?;
        // rouge un peu plus dévié, bleu un peu moins (dispersion)
        // chaque canal reste opaque : un alpha nul effacerait sa couleur (images prémultipliées), la somme est bornée à 1
        for (k, (spread, mask)) in
            [(1.0 + DISPERSION * 4.0, [1.0, 0.0, 0.0, 1.0]), (1.0, [0.0, 1.0, 0.0, 1.0]), (1.0 - DISPERSION * 4.0, [0.0, 0.0, 1.0, 1.0])]
                .iter()
                .enumerate()
        {
            let shift = dc.CreateEffect(&CLSID_D2D1DisplacementMap)?;
            shift.SetInput(0, &list, true);
            shift.SetInput(1, &map, true);
            // en pixels de l'appareil : 2 × déplacement maximal × facteur d'échelle
            set_f32(&shift, D2D1_DISPLACEMENTMAP_PROP_SCALE.0 as u32, (2.0 * MAX_SHIFT * strength * spread * dpi.0 as f64 / 96.0) as f32)?;
            set_enum(&shift, D2D1_DISPLACEMENTMAP_PROP_X_CHANNEL_SELECT.0 as u32, D2D1_CHANNEL_SELECTOR_R.0 as u32)?;
            set_enum(&shift, D2D1_DISPLACEMENTMAP_PROP_Y_CHANNEL_SELECT.0 as u32, D2D1_CHANNEL_SELECTOR_G.0 as u32)?;
            let only = dc.CreateEffect(&CLSID_D2D1ColorMatrix)?;
            only.SetInput(0, &shift.GetOutput()?, true);
            let mut mtx = [0f32; 20];
            mtx[0] = mask[0];
            mtx[5] = mask[1];
            mtx[10] = mask[2];
            mtx[15] = mask[3];
            let bytes: Vec<u8> = mtx.iter().flat_map(|f| f.to_le_bytes()).collect();
            only.SetValue(D2D1_COLORMATRIX_PROP_COLOR_MATRIX.0 as u32, D2D1_PROPERTY_TYPE_MATRIX_5X4, &bytes)?;
            composite.SetInput(k as u32, &only.GetOutput()?, true);
        }
        let gray = dc.CreateEffect(&CLSID_D2D1Saturation)?;
        gray.SetInput(0, &composite.GetOutput()?, true);
        set_f32(&gray, D2D1_SATURATION_PROP_SATURATION.0 as u32, BACKDROP_SATURATION)?;
        dc.DrawImage(&gray.GetOutput()?, Some(&v2(b.x, b.y)), None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
    }
    Ok(())
}

/// Ombre d'une forme (effet `Shadow`), décalée.
fn shadow_of(gpu: &Gpu, shape: &ID2D1Geometry, sigma: f32, color: [f32; 4], offset: (f64, f64)) -> Result<()> {
    let dc = &gpu.dc;
    // SAFETY: liste de commandes puis effet d'ombre, dessinés pendant BeginDraw de l'appelant ; cible remise.
    unsafe {
        let target = dc.GetTarget().ok();
        let list = dc.CreateCommandList()?;
        dc.SetTarget(&list);
        dc.FillGeometry(shape, &solid(dc, rgba(255, 0, 0, 0))?, None);
        list.Close()?;
        dc.SetTarget(target.as_ref());
        let s = dc.CreateEffect(&CLSID_D2D1Shadow)?;
        s.SetInput(0, &list, true);
        set_f32(&s, D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION.0 as u32, sigma)?;
        set_vec4(&s, D2D1_SHADOW_PROP_COLOR.0 as u32, color)?;
        dc.DrawImage(&s.GetOutput()?, Some(&v2(offset.0, offset.1)), None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
    }
    Ok(())
}

/// Teinte de la carte : #303236 à 48 % par défaut ; une couleur ou une transparence choisies par l'utilisateur gardent
/// leur rapport (0,08, transparence d'origine, donne 48 %).
fn tint(c: &Card) -> (u8, [u8; 3]) {
    let s = c.style;
    let rgb = if s.background.trim().eq_ignore_ascii_case("#FFFFFF") {
        TINT
    } else {
        parse_color(&s.background).map_or(TINT, |k| [k.r, k.g, k.b])
    };
    let a = (TINT_OPACITY * s.opacity / 0.08 * c.theme.opacity).clamp(0.0, 1.0);
    ((a * 255.0).round() as u8, rgb)
}

/// Corps de la carte en verre fumé (gardé en cache) ; les reflets qui suivent la souris sont dessinés à part.
pub fn draw_smoked(gpu: &Gpu, c: &Card) -> Result<()> {
    draw_smoked_with(gpu, c, 1.0)
}

/// Idem avec des reflets localisés (ellipses, filets, éclats du liseré) multipliés par `sheen` (Spotify : 1,2).
pub fn draw_smoked_with(gpu: &Gpu, c: &Card, sheen: f64) -> Result<()> {
    let b = c.bounds;
    if b.width < 2.0 || b.height < 2.0 {
        return Ok(());
    }
    let (dc, t) = (&gpu.dc, c.theme);
    let radius = t.corner_radius(c.style).min(b.width.min(b.height) / 2.0);
    // « Équilibré » (reflets 0,75) = lumière 0,29 de Figma
    let light = (t.reflections / 0.75).clamp(0.0, 1.34);
    // SAFETY: dessin entre BeginDraw/EndDraw de l'appelant ; tous les objets restent vivants pendant l'appel.
    unsafe {
        let shape: ID2D1Geometry = gpu.factory.CreateRoundedRectangleGeometry(&rounded(b, radius))?.cast()?;
        // ombre portée douce (0, 14, flou 28 → écart type 14), plus marquée si l'utilisateur veut une ombre
        let depth = if c.style.shadow { 0.34 } else { 0.25 } * t.shadows;
        shadow_of(gpu, &shape, 14.0, [0.01, 0.02, 0.03, depth as f32], (0.0, 14.0))?;

        crate::glass::push_clip(gpu, b, radius, 1.0)?;
        if let Some(bd) = c.backdrop.filter(|_| c.advanced) {
            // « Équilibré » (réfraction 0,6) = finition Neutre de Figma
            refracted_backdrop(gpu, b, radius, bd, c.sample, (t.refraction / 0.6).clamp(0.0, 1.67))?;
        }
        let (a, rgb) = tint(c);
        dc.FillRectangle(&rf(b), &solid(dc, rgba(a, rgb[0], rgb[1], rgb[2]))?);
        let diag: Stops = &[
            (0.0, [0xD4, 0xD9, 0xDD], 0.15),
            (0.26, [0xA7, 0xAF, 0xB4], 0.073),
            (0.5, [0x1B, 0x1D, 0x20], 0.102),
            (0.84, [0x26, 0x2A, 0x2F], 0.08),
            (1.0, [0xA3, 0xAC, 0xB4], 0.082),
        ];
        dc.FillRectangle(&rf(b), &linear(dc, b, "diag", diag)?);
        let v: Stops = &[(0.0, LIGHT, 0.076), (0.1, LIGHT, 0.009), (0.56, LIGHT, 0.0), (0.87, LIGHT, 0.005), (1.0, LIGHT, 0.086)];
        dc.FillRectangle(&rf(b), &linear(dc, b, "v", v)?);
        let h: Stops = &[(0.0, LIGHT, 0.047), (0.095, LIGHT, 0.0), (0.86, LIGHT, 0.0), (1.0, LIGHT, 0.023)];
        dc.FillRectangle(&rf(b), &linear(dc, b, "h", h)?);

        // ombre interne claire (0, 2, flou 10) : lumière qui entre par le haut du verre
        let frame = gpu.factory.CreateRectangleGeometry(&rf(crate::glass::inflate(b, 40.0, 40.0)))?;
        let path = gpu.factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        frame.CombineWithGeometry(&shape, D2D1_COMBINE_MODE_EXCLUDE, None, 0.25, &sink)?;
        sink.Close()?;
        let rim: ID2D1Geometry = path.cast()?;
        shadow_of(gpu, &rim, 4.0, [0.91, 0.95, 1.0, (0.11 * light) as f32], (0.0, 2.0))?;
        // relief : ombre interne sombre remontant du bas, le centre reste calme
        shadow_of(gpu, &rim, 6.0, [0.0, 0.01, 0.02, (0.16 * t.shadows) as f32], (0.0, -2.5))?;

        // reflets : x et largeur suivent la carte, hauteurs en DIP (repères de la carte Figma de 332 × 218)
        let (w, top, bottom) = (b.width, b.y, b.bottom());
        let e = |x: f64, y: f64, ew: f64, eh: f64| rect(b.x + x * w, y, ew * w, eh);
        let l = |p: f64| p * light;
        let sl = |p: f64| l(p) * sheen;
        // concentrés près du haut-gauche et du bas-droite : le centre reste transparent
        ellipse_light(dc, e(0.060, top - 14.0, 0.460, 32.0), sl(0.085))?;
        ellipse_light(dc, e(0.440, bottom - 26.0, 0.400, 38.0), sl(0.10))?;
        ellipse_light(dc, e(0.500, bottom - 30.0, 0.320, 30.0), sl(0.04))?;
        ellipse_light(dc, e(0.200, top - 6.5, 0.220, 14.0), sl(0.25))?;
        ellipse_light(dc, e(0.540, bottom - 8.0, 0.220, 14.0), sl(0.20))?;
        let line = |s: f64| -> [(f32, [u8; 3], f64); 5] {
            [(0.0, LIGHT, 0.0), (0.28, LIGHT, sl(0.18)), (0.5, LIGHT, sl(s)), (0.72, LIGHT, sl(0.16)), (1.0, LIGHT, 0.0)]
        };
        let tl = e(0.12, top + 0.6, 0.38, 1.0);
        dc.FillRoundedRectangle(&rounded(tl, 0.8), &linear(dc, tl, "h", &line(0.8))?);
        let bl = e(0.48, bottom - 1.8, 0.38, 1.0);
        dc.FillRoundedRectangle(&rounded(bl, 0.8), &linear(dc, bl, "h", &line(0.64))?);

        // liserés : extérieur dégradé de haut en bas (jamais un trait blanc uniforme), intérieur diagonal plus discret
        let outer = crate::glass::inflate(b, -0.85, -0.85);
        let os: Stops =
            &[(0.0, LIGHT, l(0.22)), (0.18, LIGHT, l(0.09)), (0.52, LIGHT, l(0.035)), (0.82, LIGHT, l(0.08)), (1.0, LIGHT, l(0.2))];
        if c.style.border {
            let ring = rounded(outer, (radius - 0.85).max(0.0));
            dc.DrawRoundedRectangle(&ring, &linear(dc, outer, "v", os)?, 0.75, None);
            // éclats localisés sur le liseré, en face des reflets : luminosité non uniforme
            let glint = |cx: f64, cy: f64, peak: f64| -> Result<ID2D1RadialGradientBrush> {
                let s: Stops = &[(0.0, LIGHT, sl(peak)), (0.5, LIGHT, sl(peak) * 0.3), (1.0, LIGHT, 0.0)];
                radial(dc, (b.x + cx * w, cy), (w * 0.24).clamp(30.0, 120.0), (b.height * 0.45).clamp(24.0, 90.0), s)
            };
            dc.DrawRoundedRectangle(&ring, &glint(0.28, top, 0.38)?, 0.75, None);
            dc.DrawRoundedRectangle(&ring, &glint(0.66, bottom, 0.28)?, 0.75, None);
            let inner = crate::glass::inflate(b, -2.06, -2.06);
            let is: Stops =
                &[(0.0, LIGHT, l(0.28) * 0.33), (0.14, LIGHT, l(0.04) * 0.33), (0.73, LIGHT, 0.0), (1.0, LIGHT, l(0.24) * 0.33)];
            dc.DrawRoundedRectangle(&rounded(inner, (radius - 2.06).max(0.0)), &linear(dc, inner, "diag", is)?, 1.0, None);
        }
        dc.PopLayer();
    }
    Ok(())
}

/// Reflet spéculaire qui suit la souris (lumière 0,29) : halo très doux dedans, plage plus vive sur le liseré proche.
pub fn draw_smoked_highlight(gpu: &Gpu, b: Rect, c: &Card, pointer: Point, highlight: f64) -> Result<()> {
    let hl = highlight * (c.theme.reflections / 0.75).clamp(0.0, 1.34);
    if !c.advanced || hl <= 0.001 || b.width < 2.0 || b.height < 2.0 {
        return Ok(());
    }
    let radius = c.theme.corner_radius(c.style).min(b.width.min(b.height) / 2.0);
    let dc = &gpu.dc;
    let center = (b.x + pointer.x.clamp(0.0, b.width), b.y + pointer.y.clamp(0.0, b.height));
    crate::glass::push_clip(gpu, b, radius, hl as f32)?;
    let spot =
        |rx: f64, ry: f64, peak: f64| radial(dc, center, rx, ry, &[(0.0, LIGHT, peak), (0.45, LIGHT, peak * 0.35), (1.0, LIGHT, 0.0)]);
    // SAFETY: dessin dans le calque ouvert ci-dessus, refermé à la fin.
    unsafe {
        dc.FillRectangle(&rf(b), &spot(b.width * 0.45, b.height * 0.7, 0.06)?);
        if c.style.border {
            let pen = spot((b.width * 0.3).clamp(36.0, 140.0), (b.height * 0.4).clamp(26.0, 110.0), 0.29 * 1.6)?;
            // Un second reflet très doux longe le bord opposé au pointeur.
            let bounce = radial(
                dc,
                (2. * b.x + b.width - center.0, 2. * b.y + b.height - center.1),
                b.width * 0.36,
                b.height * 0.42,
                &[(0., LIGHT, 0.17), (1., LIGHT, 0.)],
            )?;
            dc.DrawRoundedRectangle(&rounded(crate::glass::inflate(b, -1., -1.), (radius - 1.).max(0.)), &bounce, 1., None);
            dc.DrawRoundedRectangle(&rounded(crate::glass::inflate(b, -0.85, -0.85), (radius - 0.85).max(0.0)), &pen, 1.0, None);
        }
        dc.PopLayer();
    }
    Ok(())
}

// Limiter le cumul du flou du bureau et du dépoli. Le réglage maximal
// d'assombrissement doit toujours masquer entièrement la capture.
fn glass_levels(blur: f64, dim: f64) -> (f64, f64) {
    (blur.clamp(0., 100.) * 0.35, dim.clamp(0., 1.).powi(2))
}

/// Fond partagé des cartes, préparé à mi-résolution une fois par ouverture.
pub fn scene_backdrop(gpu: &Gpu, capture: &ID2D1Bitmap1, viewport: (f64, f64), blur: f64, dim: f64) -> Result<ID2D1Bitmap1> {
    let scale = 0.5f64.min(1600.0 / viewport.0.max(viewport.1));
    let (w, h) = ((viewport.0 * scale).ceil() as u32, (viewport.1 * scale).ceil() as u32);
    let (blur, dim) = glass_levels(blur, dim);
    let shown = gpu.render_bitmap(w, h, scale as f32, |_| {
        crate::background::draw_background(gpu, capture, viewport.0 as f32, viewport.1 as f32, blur, dim)
    })?;
    gpu.render_bitmap(w, h, scale as f32, |dc| {
        // SAFETY: effets créés et dessinés pendant BeginDraw.
        unsafe {
            let border = dc.CreateEffect(&CLSID_D2D1Border)?;
            border.SetInput(0, &shown, true);
            set_enum(&border, D2D1_BORDER_PROP_EDGE_MODE_X.0 as u32, D2D1_BORDER_EDGE_MODE_MIRROR.0 as u32)?;
            set_enum(&border, D2D1_BORDER_PROP_EDGE_MODE_Y.0 as u32, D2D1_BORDER_EDGE_MODE_MIRROR.0 as u32)?;
            let frost = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            frost.SetInput(0, &border.GetOutput()?, true);
            // dépoli léger : les lignes restent lisibles à travers le verre (planche 12)
            set_f32(&frost, D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32, FROST_SIGMA as f32)?;
            set_enum(&frost, D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32, D2D1_BORDER_MODE_HARD.0 as u32)?;
            dc.DrawImage(&frost.GetOutput()?, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
        }
        Ok(())
    })
}

/// Bouton rond en verre optique (planches 06 et 13) : verre sombre bombé, reflet haut, lumière de bord en bas,
/// liseré fin non uniforme. `hover` (0-1, animé par l'appelant) éclaire le verre ; `scale` < 1 quand il est enfoncé.
#[allow(clippy::too_many_arguments)]
pub fn smoked_button(
    gpu: &Gpu,
    b: Rect,
    primary: bool,
    hover: f64,
    opacity: f64,
    scale: f64,
    content: impl FnOnce() -> Result<()>,
) -> Result<()> {
    use windows_numerics::Matrix3x2;
    let (cx, cy) = (b.x + b.width / 2.0, b.y + b.height / 2.0);
    let m = Matrix3x2::translation(-cx as f32, -cy as f32)
        * Matrix3x2::scale(scale as f32, scale as f32)
        * Matrix3x2::translation(cx as f32, cy as f32);
    // enfoncé : le verre s'assombrit légèrement (0,94 → 1)
    let pressed = ((1.0 - scale) / 0.06).clamp(0.0, 1.0);
    let h = hover.clamp(0.0, 1.0);
    crate::spotify::with_transform(gpu, if scale == 1.0 { Matrix3x2::identity() } else { m }, || {
        crate::spotify::with_opacity(gpu, opacity, || {
            let dc = &gpu.dc;
            let (r, ry) = (b.width / 2.0, b.height / 2.0);
            let disc = |inset: f64| D2D1_ELLIPSE { point: v2(cx, cy), radiusX: (r - inset) as f32, radiusY: (ry - inset) as f32 };
            // SAFETY: dessin pendant BeginDraw de l'appelant.
            unsafe {
                // ombre de contact sous le bouton
                let drop = radial(dc, (cx, cy + 3.0), r * 1.18, ry * 1.18, &[(0.7, [0, 2, 6], 0.36), (1.0, [0, 2, 6], 0.0)])?;
                dc.FillEllipse(&D2D1_ELLIPSE { point: v2(cx, cy + 3.0), radiusX: (r * 1.18) as f32, radiusY: (ry * 1.18) as f32 }, &drop);
                // corps : verre fumé bombé, plus clair au centre-haut
                let a = if primary { 0.62 } else { 0.5 } + 0.06 * pressed;
                let body = radial(
                    dc,
                    (cx, cy - ry * 0.35),
                    r * 1.25,
                    ry * 1.35,
                    &[(0.0, [0x5A, 0x5E, 0x64], a * (0.55 + 0.25 * h) * (1.0 - 0.3 * pressed)), (1.0, TINT, a)],
                )?;
                dc.FillEllipse(&disc(0.5), &body);
                // relief : creux sombre sous le centre, le verre paraît bombé
                let hollow =
                    radial(dc, (cx, cy + ry * 0.5), r * 0.85, ry * 0.6, &[(0.0, [0, 2, 6], 0.2 * (1.0 + pressed)), (1.0, [0, 2, 6], 0.0)])?;
                dc.FillEllipse(&disc(0.5), &hollow);
                // reflet spéculaire localisé en haut
                let shine = rect(cx - r * 0.55, cy - ry * 0.92, r * 1.1, ry * 0.62);
                let peak = (if primary { 0.26 } else { 0.2 } + 0.08 * h) * (1.0 - 0.5 * pressed);
                let sb = radial(
                    dc,
                    (shine.x + shine.width / 2.0, shine.y + shine.height / 2.0),
                    shine.width / 2.0,
                    shine.height / 2.0,
                    &[(0.0, LIGHT, peak), (0.5, LIGHT, peak * 0.35), (1.0, LIGHT, 0.0)],
                )?;
                dc.FillEllipse(&disc(0.5), &sb);
                // lumière de bord en bas (réfraction du verre)
                let low = radial(dc, (cx, cy + ry), r * 0.7, ry * 0.4, &[(0.0, LIGHT, 0.16 + 0.05 * h), (1.0, LIGHT, 0.0)])?;
                dc.FillEllipse(&disc(0.5), &low);
                // liseré fin : vif en haut, quasi absent sur les côtés, repris en bas
                let edge = rect(cx - r + 0.5, cy - ry + 0.5, b.width - 1.0, b.height - 1.0);
                let ring: Stops = &[
                    (0.0, LIGHT, 0.5 + 0.18 * h),
                    (0.3, LIGHT, 0.12),
                    (0.55, LIGHT, 0.04),
                    (0.8, LIGHT, 0.1),
                    (1.0, LIGHT, 0.26 + 0.1 * h),
                ];
                dc.DrawEllipse(&disc(0.5), &linear(dc, edge, "v", ring)?, 0.8, None);
            }
            content()
        })
    })
}

/// Barre de progression fine (planches 06 et 13) : piste de 3 DIP, remplissage blanc à reflet, curseur lumineux discret.
pub fn smoked_progress(gpu: &Gpu, b: Rect, progress: f64, hover: bool) -> Result<()> {
    if b.width < 7.0 || b.height < 4.0 {
        return Ok(());
    }
    let dc = &gpu.dc;
    let cy = b.y + b.height / 2.0;
    let height = if hover { 6. } else { 4. };
    let track = rect(b.x + 2.5, cy - height / 2., b.width - 5., height);
    let p = progress.clamp(0.0, 1.0);
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe {
        dc.FillRoundedRectangle(&rounded(track, height / 2.), &solid(dc, rgba(46, 0xF5, 0xF8, 0xFF))?);
        if p <= 0.0 {
            return Ok(());
        }
        let fill = rect(track.x, track.y, track.width * p, track.height);
        let fs: Stops = &[(0.0, LIGHT, 0.7), (1.0, LIGHT, 0.95)];
        dc.FillRoundedRectangle(&rounded(fill, height / 2.), &linear(dc, fill, "h", fs)?);
        // reflet discret : filet clair sur le haut du remplissage, plus vif vers le curseur
        let gleam = rect(fill.x + 1.0, fill.y + 0.3, (fill.width - 2.0).max(0.0), 0.9);
        let gs: Stops = &[(0.0, LIGHT, 0.0), (0.7, LIGHT, 0.35), (1.0, LIGHT, 0.6)];
        dc.FillRoundedRectangle(&rounded(gleam, 0.45), &linear(dc, gleam, "h", gs)?);
        let (x, k) = (fill.right(), if hover { 5.5 } else { 4.0 });
        let glow = radial(dc, (x, cy), k * 3.0, k * 2.2, &[(0.0, LIGHT, 0.32), (0.5, LIGHT, 0.08), (1.0, LIGHT, 0.0)])?;
        dc.FillEllipse(&D2D1_ELLIPSE { point: v2(x, cy), radiusX: (k * 3.0) as f32, radiusY: (k * 2.2) as f32 }, &glow);
        dc.FillEllipse(&D2D1_ELLIPSE { point: v2(x, cy), radiusX: k as f32, radiusY: k as f32 }, &solid(dc, rgba(255, 0xF6, 0xF7, 0xF9))?);
    }
    Ok(())
}

/// Tuile intérieure d'une carte (tuiles de Mon PC…) : verre plus clair, filet lumineux en haut, liseré très fin.
pub fn inner_panel(gpu: &Gpu, r: Rect, radius: f64) -> Result<()> {
    panel(gpu, r, radius, false)
}

/// Les commandes reçoivent un reflet plus marqué que les tuiles d'information.
pub(crate) fn control_panel(gpu: &Gpu, r: Rect, radius: f64) -> Result<()> {
    panel(gpu, r, radius, true)
}
fn panel(gpu: &Gpu, r: Rect, radius: f64, control: bool) -> Result<()> {
    let dc = &gpu.dc;
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe {
        let fill: Stops = if control {
            &[(0., LIGHT, 0.135), (0.38, LIGHT, 0.065), (0.74, LIGHT, 0.038), (1., LIGHT, 0.092)]
        } else {
            &[(0.0, LIGHT, 0.075), (0.5, LIGHT, 0.04), (1.0, LIGHT, 0.055)]
        };
        dc.FillRoundedRectangle(&rounded(r, radius), &linear(dc, r, "v", fill)?);
        let e = crate::glass::inflate(r, -0.5, -0.5);
        let ring: Stops = if control {
            &[(0., LIGHT, 0.32), (0.28, LIGHT, 0.08), (0.72, LIGHT, 0.035), (1., LIGHT, 0.19)]
        } else {
            &[(0.0, LIGHT, 0.2), (0.3, LIGHT, 0.06), (0.75, LIGHT, 0.03), (1.0, LIGHT, 0.1)]
        };
        dc.DrawRoundedRectangle(&rounded(e, (radius - 0.5).max(0.0)), &linear(dc, e, "v", ring)?, 0.6, None);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn neutral_scene_preserves_endpoints() {
        assert_eq!(glass_levels(0., 0.), (0., 0.));
        assert_eq!(glass_levels(100., 1.), (35., 1.));
        let (blur, dim) = glass_levels(40., 0.35);
        assert_eq!(blur, 14.);
        assert!((dim - 0.1225).abs() < 1e-6);
    }
}
