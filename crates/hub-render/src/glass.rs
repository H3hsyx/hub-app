//! Verre liquide, porté ligne à ligne de `GlassBackdrop.cs`, `GlassRefraction.cs` (GlassPixels + GlassRefraction)
//! et `LiquidGlassSurface.cs`. Mêmes constantes, mêmes arrondis (`Math.Round` du C# = arrondi au pair).

use crate::gpu::Gpu;
use crate::image::Image;
use hub_core::color::{parse_color, Color};
use hub_core::primitives::{Point, Rect};
use hub_core::theme::GlassTheme;
use hub_core::WidgetStyle;
use std::mem::ManuallyDrop;
use windows::core::{Interface, Result};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows_numerics::{Matrix3x2, Vector2};

/// Rapport entre l'écart type du flou gaussien Direct2D et le `Radius` du `BlurEffect` WPF,
/// mesuré contre l'image de référence (test `flou_calibre_sur_wpf`).
pub const BLUR_SIGMA_PER_RADIUS: f32 = 1.0 / 3.0;

fn round(v: f64) -> f64 {
    v.round_ties_even() // comme Math.Round en C#
}

pub fn rgba(a: u8, r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: a as f32 / 255.0 }
}

pub fn rf(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x as f32, top: r.y as f32, right: r.right() as f32, bottom: r.bottom() as f32 }
}

pub fn rounded(r: Rect, radius: f64) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT { rect: rf(r), radiusX: radius as f32, radiusY: radius as f32 }
}

pub(crate) fn inflate(r: Rect, dx: f64, dy: f64) -> Rect {
    Rect { x: r.x - dx, y: r.y - dy, width: (r.width + 2.0 * dx).max(0.0), height: (r.height + 2.0 * dy).max(0.0) }
}

pub(crate) fn v2(x: f64, y: f64) -> Vector2 {
    Vector2 { X: x as f32, Y: y as f32 }
}

/// WPF mélange les couleurs d'un dégradé sans prémultiplier l'alpha (un dégradé vers `Transparent`, blanc transparent,
/// éclaircit légèrement) ; Direct2D les mélange prémultipliées. Des arrêts intermédiaires calculés comme WPF
/// donnent le même résultat.
pub(crate) fn stops(dc: &ID2D1DeviceContext, wpf: &[(f32, [u8; 4])]) -> Result<ID2D1GradientStopCollection> {
    const STEPS: usize = 16;
    let mut out = Vec::new();
    for w in wpf.windows(2) {
        let ((p0, c0), (p1, c1)) = (w[0], w[1]);
        for s in 0..STEPS {
            let t = s as f32 / STEPS as f32;
            let mix = |i: usize| c0[i] as f32 + (c1[i] as f32 - c0[i] as f32) * t;
            out.push(D2D1_GRADIENT_STOP {
                position: p0 + (p1 - p0) * t,
                color: D2D1_COLOR_F { a: mix(0) / 255.0, r: mix(1) / 255.0, g: mix(2) / 255.0, b: mix(3) / 255.0 },
            });
        }
    }
    let (p, c) = wpf[wpf.len() - 1];
    out.push(D2D1_GRADIENT_STOP { position: p, color: rgba(c[0], c[1], c[2], c[3]) });
    // SAFETY: tableau d'arrêts valide pendant l'appel.
    let rt: &ID2D1RenderTarget = dc; // version Direct2D 1.0 : interpolation sRGB (gamma 2,2) comme WPF
    unsafe { rt.CreateGradientStopCollection(&out, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }
}

pub fn solid(dc: &ID2D1DeviceContext, c: D2D1_COLOR_F) -> Result<ID2D1SolidColorBrush> {
    // SAFETY: couleur valide.
    unsafe { dc.CreateSolidColorBrush(&c, None) }
}

/// `Spot` du C# : tache de lumière radiale (coordonnées absolues).
fn spot(dc: &ID2D1DeviceContext, opacity: u8, origin: Point, rx: f64, ry: f64) -> Result<ID2D1RadialGradientBrush> {
    let s =
        stops(dc, &[(0.0, [opacity, 255, 255, 255]), (0.46, [(opacity as f64 * 0.42) as u8, 255, 255, 255]), (1.0, [0, 255, 255, 255])])?;
    let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
        center: v2(origin.x, origin.y),
        gradientOriginOffset: v2(0.0, 0.0),
        radiusX: rx as f32,
        radiusY: ry as f32,
    };
    // SAFETY: propriétés et arrêts valides.
    unsafe { dc.CreateRadialGradientBrush(&props, None, &s) }
}

/// Calque découpé par un rectangle arrondi (`PushClip`), avec une opacité (`PushOpacity`) ; à refermer par `PopLayer`.
pub(crate) fn push_clip(gpu: &Gpu, r: Rect, radius: f64, opacity: f32) -> Result<()> {
    // SAFETY: la géométrie est gardée vivante par le calque jusqu'à PopLayer ; notre référence est libérée après l'appel.
    unsafe {
        let geom: ID2D1Geometry = gpu.factory.CreateRoundedRectangleGeometry(&rounded(r, radius))?.cast()?;
        let params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: D2D_RECT_F { left: f32::MIN, top: f32::MIN, right: f32::MAX, bottom: f32::MAX },
            geometricMask: ManuallyDrop::new(Some(geom)),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity,
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        gpu.dc.PushLayer(&params, None);
        drop(ManuallyDrop::into_inner(params.geometricMask));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Fond dépoli (GlassBackdrop.cs) et pixels échantillonnés (GlassPixels)
// ---------------------------------------------------------------------------------------------

pub struct Backdrop {
    /// capture réduite et floutée, partagée par toutes les cartes
    pub frosted: ID2D1Bitmap1,
    pub pixels: GlassPixels,
    /// fond tel que le hub l'affiche (flou et assombri par les réglages), légèrement dépoli : lu par le verre fumé
    pub scene: Option<ID2D1Bitmap1>,
}

/// Une seule préparation par ouverture, partagée par toutes les cartes.
/// `dpi` : facteur d'échelle de l'écran capturé (1.25 à 125 %).
pub fn create_backdrop(gpu: &Gpu, source: &Image, dpi: f64) -> Result<Backdrop> {
    create_backdrop_with(gpu, source, dpi, BLUR_SIGMA_PER_RADIUS)
}

pub fn create_backdrop_with(gpu: &Gpu, source: &Image, dpi: f64, sigma_per_radius: f32) -> Result<Backdrop> {
    let width = source.width as f64 / dpi;
    let height = source.height as f64 / dpi;
    // le fond est déjà défocalisé : limiter sa résolution réduit le coût d'ouverture en 4K
    let scale = 0.30f64.min(768.0 / width.max(height));
    let (w, h) = ((width * scale).ceil() as u32, (height * scale).ceil() as u32);
    let radius = 90.0 * scale; // verre plus homogène : plus de bandes laissées par les lignes de texte
    let src = gpu.bitmap(source)?;
    let scaled = gpu.target(w, h)?;
    // SAFETY: dessin encadré sur une cible créée ici.
    unsafe {
        gpu.dc.SetTarget(&scaled);
        gpu.dc.BeginDraw();
        gpu.dc.Clear(Some(&rgba(0, 0, 0, 0)));
        gpu.dc.DrawBitmap(
            &src,
            Some(&D2D_RECT_F { left: 0.0, top: 0.0, right: w as f32, bottom: h as f32 }),
            1.0,
            D2D1_INTERPOLATION_MODE_LINEAR,
            None,
            None,
        );
        gpu.dc.EndDraw(None, None)?;
        gpu.dc.SetTarget(None);
    }
    // Le flou rend les bords transparents : on prolonge l'image en miroir au-delà de ses bords, puis on ne garde que la zone d'origine.
    let frosted_image = gpu.render(w, h, |dc| {
        // SAFETY: effets créés et reliés sur ce contexte, dessinés pendant BeginDraw.
        unsafe {
            let border = dc.CreateEffect(&CLSID_D2D1Border)?;
            border.SetInput(0, &scaled, true);
            let mirror = D2D1_BORDER_EDGE_MODE_MIRROR.0.to_le_bytes();
            border.SetValue(D2D1_BORDER_PROP_EDGE_MODE_X.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &mirror)?;
            border.SetValue(D2D1_BORDER_PROP_EDGE_MODE_Y.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &mirror)?;
            let blur = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            blur.SetInput(0, &border.GetOutput()?, true);
            let sigma = radius as f32 * sigma_per_radius;
            blur.SetValue(D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &sigma.to_le_bytes())?;
            let quality = D2D1_GAUSSIANBLUR_OPTIMIZATION_QUALITY.0.to_le_bytes();
            blur.SetValue(D2D1_GAUSSIANBLUR_PROP_OPTIMIZATION.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &quality)?;
            let hard = D2D1_BORDER_MODE_HARD.0.to_le_bytes();
            blur.SetValue(D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &hard)?;
            dc.DrawImage(&blur.GetOutput()?, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
        }
        Ok(())
    })?;
    Ok(Backdrop { frosted: gpu.bitmap(&frosted_image)?, pixels: GlassPixels::new(frosted_image), scene: None })
}

/// Copie de la capture floutée, lue par la réfraction et la mesure de luminosité (processeur, comme le C#).
pub struct GlassPixels {
    image: Image,
}

impl GlassPixels {
    pub fn new(image: Image) -> Self {
        // shortcut: la version C# réduit à 1600 px de côté ; l'image floutée fait au plus 768 px, jamais réduite ici.
        GlassPixels { image }
    }

    pub fn image(&self) -> &Image {
        &self.image
    }

    /// Échantillon bilinéaire en (u, v) relatifs, prémultiplié par `alpha`.
    pub fn sample(&self, u: f64, v: f64, out: &mut [u8], alpha: u8) {
        let (w, h) = (self.image.width as usize, self.image.height as usize);
        let x = (u * w as f64 - 0.5).clamp(0.0, (w - 1) as f64);
        let y = (v * h as f64 - 0.5).clamp(0.0, (h - 1) as f64);
        let (left, top) = (x as usize, y as usize);
        let right = (left + 1).min(w - 1);
        let bottom = (top + 1).min(h - 1);
        let (fx, fy) = (x - left as f64, y - top as f64);
        let p = &self.image.pixels;
        let (tl, tr, bl, br) = ((top * w + left) * 4, (top * w + right) * 4, (bottom * w + left) * 4, (bottom * w + right) * 4);
        for c in 0..3 {
            let upper = p[tl + c] as f64 * (1.0 - fx) + p[tr + c] as f64 * fx;
            let lower = p[bl + c] as f64 * (1.0 - fx) + p[br + c] as f64 * fx;
            out[c] = ((upper * (1.0 - fy) + lower * fy) * alpha as f64 / 255.0 + 0.5) as u8;
        }
        out[3] = alpha;
    }

    pub fn luminance(&self, s: Rect) -> f64 {
        let mut px = [0u8; 4];
        let mut sum = 0.0;
        for y in 1..=3 {
            for x in 1..=3 {
                self.sample(s.x + s.width * x as f64 / 4.0, s.y + s.height * y as f64 / 4.0, &mut px, 255);
                sum += px[2] as f64 * 0.2126 + px[1] as f64 * 0.7152 + px[0] as f64 * 0.0722;
            }
        }
        sum / (9.0 * 255.0)
    }
}

// ---------------------------------------------------------------------------------------------
// Réfraction du biseau (GlassRefraction)
// ---------------------------------------------------------------------------------------------

fn smooth(start: f64, end: f64, position: f64) -> f64 {
    let t = ((position - start) / (end - start)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Seul le contour (biseau) réfracte : la normale du contour arrondi courbe l'image dans chaque direction.
pub fn refraction(desktop: &GlassPixels, sample: Rect, size_w: f64, size_h: f64, radius: f64) -> Image {
    let scale = 0.9f64.min((700.0 / size_w).min(440.0 / size_h));
    let width = ((size_w * scale).ceil() as i64).max(1) as usize;
    let height = ((size_h * scale).ceil() as i64).max(1) as usize;
    let mut img = Image::new(width as u32, height as u32);
    let rim = (size_w.min(size_h) * 0.12).clamp(4.0, 23.0);
    let step_x = size_w / width as f64;
    let step_y = size_h / height as f64;
    let side = (width / 2).min(((radius + rim) / step_x).ceil() as usize);
    for y in 0..height {
        let local_y = (y as f64 + 0.5) * step_y - size_h / 2.0;
        let near_corner = local_y.abs() >= size_h / 2.0 - radius - rim;
        let mut x = 0;
        while x < width {
            if !near_corner && x == side && width - side > x {
                x = width - side;
            }
            if x >= width {
                break;
            }
            let local_x = (x as f64 + 0.5) * step_x - size_w / 2.0;
            let qx = local_x.abs() - (size_w / 2.0 - radius);
            let qy = local_y.abs() - (size_h / 2.0 - radius);
            let (cx, cy) = (qx.max(0.0), qy.max(0.0));
            let corner = (cx * cx + cy * cy).sqrt();
            let depth = radius - corner - qx.max(qy).min(0.0);
            if depth > 0.0 && depth < rim {
                let nx = if corner > 0.0 {
                    cx / corner
                } else if qx >= qy {
                    1.0
                } else {
                    0.0
                };
                let ny = if corner > 0.0 {
                    cy / corner
                } else if qx >= qy {
                    0.0
                } else {
                    1.0
                };
                let fraction = depth / rim;
                let offset = rim * (0.32 + (std::f64::consts::PI * fraction).sin()) * (1.0 - fraction);
                let opacity = smooth(0.0, 0.16, fraction) * (1.0 - smooth(0.30, 1.0, fraction)) * 0.92;
                let u = ((x as f64 + 0.5) * step_x + (nx * offset).copysign(local_x)) / size_w;
                let v = ((y as f64 + 0.5) * step_y + (ny * offset).copysign(local_y)) / size_h;
                let i = (y * width + x) * 4;
                desktop.sample(
                    sample.x + sample.width * u,
                    sample.y + sample.height * v,
                    &mut img.pixels[i..i + 4],
                    round(opacity * 255.0) as u8,
                );
            }
            x += 1;
        }
    }
    img
}

// ---------------------------------------------------------------------------------------------
// Carte en verre liquide (LiquidGlassSurface)
// ---------------------------------------------------------------------------------------------

pub struct Card<'a> {
    /// rectangle de la carte (unités indépendantes du DPI), dans le repère courant du contexte
    pub bounds: Rect,
    pub style: &'a WidgetStyle,
    pub theme: &'a GlassTheme,
    /// fond dépoli ; `None` si les effets avancés sont coupés
    pub backdrop: Option<&'a Backdrop>,
    /// partie de l'écran sous la carte, en fractions de l'écran
    pub sample: Rect,
    pub advanced: bool,
    /// position de la souris dans la carte, et intensité du reflet (0-1, animée à l'entrée/sortie)
    pub pointer: Point,
    pub highlight: f64,
}

pub fn draw_card(gpu: &Gpu, c: &Card) -> Result<()> {
    let b = c.bounds;
    if b.width < 2.0 || b.height < 2.0 {
        return Ok(());
    }
    let radius = c.theme.corner_radius(c.style).min(b.width.min(b.height) / 2.0);
    draw_body(gpu, c, radius)?;

    draw_highlight(gpu, b, c.style, c.theme, c.advanced, c.pointer, c.highlight)
}

/// Reflet sous la souris (`LiquidGlassSurface.OnRender`, partie animée) : dessiné à part, par-dessus la carte gardée en cache.
/// `pointer` : position de la souris dans la carte ; `highlight` : 0-1 (animé à l'entrée et à la sortie).
pub fn draw_highlight(
    gpu: &Gpu,
    b: Rect,
    style: &WidgetStyle,
    theme: &GlassTheme,
    advanced: bool,
    pointer: Point,
    highlight: f64,
) -> Result<()> {
    let highlight = highlight * theme.reflections;
    if !advanced || highlight <= 0.001 || b.width < 2.0 || b.height < 2.0 {
        return Ok(());
    }
    let radius = theme.corner_radius(style).min(b.width.min(b.height) / 2.0);
    let dc = &gpu.dc;
    push_clip(gpu, b, radius, highlight as f32)?;
    let center = Point { x: b.x + pointer.x.clamp(0.0, b.width), y: b.y + pointer.y.clamp(0.0, b.height) };
    // SAFETY: pinceaux valides, calque ouvert juste au-dessus.
    unsafe {
        dc.FillRectangle(&rf(b), &spot(dc, 25, center, b.width * 0.48, b.height * 0.76)?);
        if style.border {
            let pen = spot(dc, 115, center, (b.width * 0.36).clamp(36.0, 145.0), (b.height * 0.43).clamp(26.0, 112.0))?;
            dc.DrawRoundedRectangle(&rounded(b, radius), &pen, 2.8, None);
        }
        dc.PopLayer();
    }
    Ok(())
}

fn draw_body(gpu: &Gpu, c: &Card, radius: f64) -> Result<()> {
    let (dc, b, s, t) = (&gpu.dc, c.bounds, c.style, c.theme);
    // SAFETY: appels de dessin entre BeginDraw/EndDraw de l'appelant ; tous les objets restent vivants pendant l'appel.
    unsafe {
        for i in (1..=5).rev() {
            let shadow = inflate(b, i as f64 * 2.2, i as f64 * 1.5);
            let shadow = Rect { y: shadow.y + if s.shadow { 6.0 } else { 3.0 }, ..shadow };
            let a = round(if s.shadow { 6.0 } else { 3.0 } * t.shadows) as u8;
            dc.FillRoundedRectangle(&rounded(shadow, radius + i as f64), &solid(dc, rgba(a, 5, 6, 12))?);
        }

        push_clip(gpu, b, radius, 1.0)?;
        let backdrop = if c.advanced { c.backdrop } else { None };
        if let Some(bd) = backdrop {
            let size = bd.frosted.GetSize();
            let src = D2D_RECT_F {
                left: (c.sample.x * size.width as f64) as f32,
                top: (c.sample.y * size.height as f64) as f32,
                right: (c.sample.right() * size.width as f64) as f32,
                bottom: (c.sample.bottom() * size.height as f64) as f32,
            };
            dc.DrawBitmap(&bd.frosted, Some(&rf(b)), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, Some(&src), None);
            if t.refraction > 0.01 {
                let img = refraction(&bd.pixels, c.sample, b.width, b.height, radius);
                dc.DrawBitmap(&gpu.bitmap(&img)?, Some(&rf(b)), t.refraction as f32, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
            }
        }

        let tint = parse_color(&s.background).unwrap_or(Color::WHITE);
        let alpha = round((tint.a as f64 * s.opacity.clamp(0.0, 1.0) * t.opacity).clamp(0.0, 255.0)) as u8;
        dc.FillRectangle(&rf(b), &solid(dc, rgba(alpha, tint.r, tint.g, tint.b))?);

        // le fond local peut être clair alors que le bureau autour est assombri
        let luminance = backdrop.map_or(0.0, |bd| bd.pixels.luminance(c.sample));
        let shade = round(16.0 + ((luminance - 0.32) * 112.0).clamp(0.0, 65.0)) as u8;
        // LinearGradientBrush(c1, c2, 110°) de WPF : de (0,0) à (cos 110°, sin 110°) relatifs au rectangle
        let angle = 110f64.to_radians();
        let shade_brush = dc.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: v2(b.x, b.y),
                endPoint: v2(b.x + b.width * angle.cos(), b.y + b.height * angle.sin()),
            },
            None,
            &stops(dc, &[(0.0, [shade, 12, 14, 24]), (1.0, [(shade as u32 + 17).min(100) as u8, 10, 12, 23])])?,
        )?;
        dc.FillRectangle(&rf(b), &shade_brush);

        // des traits chevauchants donnent une ombre interne progressive
        if b.width > 14.0 && b.height > 14.0 {
            for i in 1..=4 {
                let depth = i as f64 * 1.65;
                let inset = inflate(b, -depth, -depth);
                let inner = (radius - depth).max(0.0);
                let top_a = ((13 - i * 2) as f64 * t.shadows) as u8;
                let bottom_a = ((38 - i * 7) as f64 * t.shadows) as u8;
                let brush = dc.CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: v2(inset.x + inset.width * 0.10, inset.y),
                        endPoint: v2(inset.x + inset.width * 0.38, inset.bottom()),
                    },
                    None,
                    &stops(
                        dc,
                        &[(0.0, [top_a, 9, 10, 18]), (0.27, [0, 255, 255, 255]), (0.60, [0, 255, 255, 255]), (1.0, [bottom_a, 8, 10, 18])],
                    )?,
                )?;
                dc.DrawRoundedRectangle(&rounded(inset, inner), &brush, 4.0, None);
            }
        }

        if s.border {
            // les plages lumineuses décroissent avant de se rejoindre, le contour ne devient jamais un trait continu
            glint(gpu, b, radius, Point { x: b.x + b.width * 0.13, y: b.y }, (0.34, 0.49), 102.0, 2.5, t)?;
            glint(gpu, b, radius, Point { x: b.x + b.width * 0.88, y: b.bottom() }, (0.25, 0.37), 83.0, 2.2, t)?;
            glint(gpu, b, radius, Point { x: b.right(), y: b.y + b.height * 0.17 }, (0.19, 0.28), 57.0, 2.0, t)?;
        }
        dc.PopLayer();
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)] // mêmes paramètres que DrawGlint en C#
fn glint(gpu: &Gpu, r: Rect, radius: f64, origin: Point, size: (f64, f64), opacity: f64, thickness: f32, t: &GlassTheme) -> Result<()> {
    let light = spot(&gpu.dc, round(opacity * t.reflections) as u8, origin, r.width * size.0, r.height * size.1)?;
    // SAFETY: pinceau valide, dessin pendant BeginDraw.
    unsafe { gpu.dc.DrawRoundedRectangle(&rounded(r, radius), &light, thickness, None) };
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Carte sans verre liquide (WidgetHost.ApplyStyle) : Border WPF + DropShadowEffect
// ---------------------------------------------------------------------------------------------

/// Écart type du `DropShadowEffect` (BlurRadius 24) : même rapport rayon / écart type que le flou mesuré.
const SHADOW_SIGMA: f32 = 24.0 * BLUR_SIGMA_PER_RADIUS;

pub fn draw_plain_card(gpu: &Gpu, b: Rect, s: &WidgetStyle) -> Result<()> {
    let dc = &gpu.dc;
    let c = parse_color(&s.background).unwrap_or(Color::WHITE); // couleur en cours de saisie : blanc
    let radius = s.corner_radius.max(0.0);
    let body = |dc: &ID2D1DeviceContext| -> Result<()> {
        // SAFETY: dessin pendant BeginDraw (cible ou liste de commandes).
        unsafe {
            let fill = solid(dc, rgba(c.a, c.r, c.g, c.b))?;
            fill.SetOpacity(s.opacity.clamp(0.0, 1.0) as f32);
            if s.border {
                // Border WPF : fond à l'intérieur du contour, contour centré sur un rectangle réduit d'un demi-trait
                dc.FillRoundedRectangle(&rounded(inflate(b, -1.0, -1.0), (radius - 0.5).max(0.0)), &fill);
                dc.DrawRoundedRectangle(&rounded(inflate(b, -0.5, -0.5), radius), &solid(dc, rgba(0x1F, 255, 255, 255))?, 1.0, None);
            } else {
                dc.FillRoundedRectangle(&rounded(b, radius), &fill);
            }
        }
        Ok(())
    };
    if !s.shadow {
        return body(dc);
    }
    // SAFETY: liste de commandes enregistrée puis utilisée comme entrée de l'effet d'ombre, cible d'origine remise.
    unsafe {
        let target = dc.GetTarget().ok();
        let list = dc.CreateCommandList()?;
        dc.SetTarget(&list);
        body(dc)?;
        list.Close()?;
        dc.SetTarget(target.as_ref());
        let shadow = dc.CreateEffect(&CLSID_D2D1Shadow)?;
        shadow.SetInput(0, &list, true);
        shadow.SetValue(D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &SHADOW_SIGMA.to_le_bytes())?;
        let color = [0.0f32, 0.0, 0.0, 0.45];
        let bytes: Vec<u8> = color.iter().flat_map(|f| f.to_le_bytes()).collect();
        shadow.SetValue(D2D1_SHADOW_PROP_COLOR.0 as u32, D2D1_PROPERTY_TYPE_VECTOR4, &bytes)?;
        // ShadowDepth 6 vers 315° (en bas à droite)
        let d = 6.0 * std::f32::consts::FRAC_1_SQRT_2;
        dc.DrawImage(
            &shadow.GetOutput()?,
            Some(&v2(d as f64, d as f64)),
            None,
            D2D1_INTERPOLATION_MODE_LINEAR,
            D2D1_COMPOSITE_MODE_SOURCE_OVER,
        );
        dc.DrawImage(&list, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
    }
    Ok(())
}
