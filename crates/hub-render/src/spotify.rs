//! Widget Spotify (`SpotifyWidget.cs`) : mini lecteur, vinyle, paroles, pochettes empilées, anneau de temps,
//! file d'attente. Même mise en page que la grille WPF (lignes Auto / étoile), mêmes tailles et couleurs.
//! L'état (morceau, temps, animations en cours) vient de l'appelant ; le dessin renvoie les zones cliquables.

use crate::glass::{rf, rgba, rounded, solid, stops, v2, BLUR_SIGMA_PER_RADIUS};
use crate::gpu::Gpu;
use crate::icons::{draw_icon, geometry};
use crate::progress::{draw_progress, Progress};
use crate::text::{draw_layout, draw_text, ink_extent, layout_wrapped, measure, measure_layout, TextStyle};
use crate::widgets::{draw_header, Part, Run};
use hub_core::color::Color;
use hub_core::layout::TextStyle as UserStyle;
use hub_core::primitives::{rect, Rect};
use hub_core::text_style::{weight, TextDefaults};
use hub_core::theme::{BODY_SIZE, FONT, HEADER_SIZE, META_SIZE, SECONDARY_SIZE};
use std::collections::BTreeMap;
use std::mem::ManuallyDrop;
use windows::core::{Interface, Result};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows_numerics::Matrix3x2;

pub const GREEN: Color = Color { a: 255, r: 0x1D, g: 0xB9, b: 0x54 };

const fn part(id: &'static str, label: &'static str, size: f64, w: u16, opacity: f64) -> Part {
    Part { id, label, defaults: TextDefaults { size, weight: w, opacity, upper: false } }
}

/// Parties de texte, dans l'ordre des réglages (en-tête d'abord).
pub const PARTS: [Part; 6] = [
    part("title", "Titre", HEADER_SIZE, weight::SEMI_BOLD, 1.0),
    part("track", "Morceau", 19.0, weight::SEMI_BOLD, 1.0),
    part("artist", "Artiste", 13.0, weight::NORMAL, 0.72),
    part("times", "Temps", 11.0, weight::MEDIUM, 0.75),
    part("lyrics", "Paroles", 17.0, weight::SEMI_BOLD, 1.0),
    part("queue", "À suivre", 13.0, weight::SEMI_BOLD, 1.0),
];

/// Élément cliquable du widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Prev,
    Play,
    Next,
    /// barre de progression : on avance dans le morceau
    Bar,
}

/// Pochette d'une file ou de l'historique : cachée, visible sans image, ou avec image.
pub type Back<'a> = Option<Option<&'a ID2D1Bitmap1>>;

/// Ligne « À suivre » (titre, artiste, pochette chargée ou non).
pub struct QueueRow<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub cover: Option<&'a ID2D1Bitmap1>,
}

/// Animation des paroles : de la ligne `from` vers la ligne `to` ; `fade` (360 ms, linéaire) pour l'opacité et
/// la taille, `shift` (420 ms, décélération cubique déjà appliquée) pour le défilement.
#[derive(Clone, Copy, Debug)]
pub struct LyricMotion {
    pub from: i32,
    pub to: i32,
    pub fade: f64,
    pub shift: f64,
}

impl LyricMotion {
    pub fn still(index: i32) -> Self {
        LyricMotion { from: index, to: index, fade: 1.0, shift: 1.0 }
    }
}

pub struct View<'a> {
    pub mode: &'a str,
    pub lyrics: bool,
    pub queue: bool,
    pub styles: &'a BTreeMap<String, UserStyle>,
    pub title: &'a str,
    pub artist: &'a str,
    pub elapsed: &'a str,
    pub remaining: &'a str,
    pub cover: Option<&'a ID2D1Bitmap1>,
    /// Garder la géométrie précédente pendant la recherche des paroles.
    pub reserve_lyrics: bool,
    /// Progression du fondu entre les deux pochettes, sans changement de taille.
    pub cover_in: f64,
    pub progress: f64,
    pub playing: bool,
    /// commandes actives (un morceau est là)
    pub enabled: bool,
    /// rotation du disque (degrés) et sortie hors de la pochette (0-34)
    pub spin: f64,
    pub slide: f64,
    pub back_left: Back<'a>,
    pub back_right: Back<'a>,
    /// paroles synchronisées (texte de chaque ligne)
    pub lines: &'a [String],
    pub lyric: LyricMotion,
    /// un morceau a été reconnu (pour le message des paroles vides)
    pub has_track: bool,
    pub upcoming: &'a [QueueRow<'a>],
    pub connected: bool,
    /// opacité des commandes et de la progression (mode immersif)
    pub chrome: f64,
    /// vrai logo de Spotify à la place de la tuile verte
    pub logo: Option<&'a ID2D1Bitmap1>,
    pub advanced: bool,
    pub hover: Option<Hit>,
    /// bouton enfoncé et son échelle (0,94 enfoncé, rebond au relâchement)
    pub press: Option<(Hit, f64)>,
    /// verre fumé V2 : boutons en verre optique, barre fine
    pub smoked: bool,
    /// survol animé du verre fumé : allumage du bouton survolé (0-1) et extinction du précédent
    pub glow: f64,
    pub glow_out: Option<(Hit, f64)>,
}

fn small(mode: &str) -> bool {
    matches!(mode, "mini" | "lyrics" | "queue")
}

/// Texte hérité de la fenêtre du hub (police de l'interface), pour les textes sans partie.
pub(crate) fn ui(size: f64, w: u16, opacity: f64) -> TextStyle<'static> {
    TextStyle { fonts: FONT, size, weight: w, italic: false, underline: false, color: Color::WHITE, opacity }
}

fn line_h(size: f64, w: u16) -> f64 {
    measure("Ag", &ui(size, w, 1.0)).map_or(size * 1.33, |m| m.1)
}

/// Dessine le widget dans `content` ; renvoie les zones cliquables (coordonnées de `content`).
pub fn draw_music(g: &Gpu, mut r: Rect, v: &View) -> Result<Vec<(Rect, Hit)>> {
    let h = crate::widgets::header_height(v.styles);
    if r.height >= h + 145. {
        draw_header(g, r.x, r.y, v.styles, "Musique", "music", Color::rgb(120, 116, 194), None)?;
        r.y += h;
        r.height -= h;
    }
    draw(g, r, v)
}
pub fn draw(gpu: &Gpu, content: Rect, v: &View) -> Result<Vec<(Rect, Hit)>> {
    draw_around(gpu, content, v, true).map(|(hits, _)| hits)
}

/// Widget enregistré en tracés (aussi net qu'un dessin direct), rejoué à chaque image : seul le disque bouge.
pub struct Scene {
    pub hits: Vec<(Rect, Hit)>,
    disc: Option<(Matrix3x2, ID2D1CommandList, ID2D1CommandList)>,
    rest: ID2D1CommandList,
}

impl Scene {
    pub fn record(gpu: &Gpu, content: Rect, v: &View) -> Result<Self> {
        let mut drawn = None;
        let rest = record(gpu, || {
            drawn = Some(draw_around(gpu, content, v, false)?);
            Ok(())
        })?;
        let (hits, stage) = drawn.unwrap_or_default();
        let disc = match stage {
            Some(m) if v.mode == "vinyl" => Some((m, record(gpu, || disc_turning(gpu, v))?, record(gpu, || disc_shine(gpu, v.smoked))?)),
            _ => None,
        };
        Ok(Scene { hits, disc, rest })
    }

    pub fn draw(&self, gpu: &Gpu, spin: f64, slide: f64) -> Result<()> {
        if let Some((stage, turning, shine)) = &self.disc {
            // le disque est derrière la pochette, donc dessiné d'abord
            with_transform(gpu, disc_place(slide) * *stage, || {
                with_transform(gpu, rotate(spin, 96.0, 96.0), || replay(gpu, turning))?;
                replay(gpu, shine)
            })?;
        }
        replay(gpu, &self.rest)
    }
}

/// Enregistre un dessin, en coordonnées locales ; la cible et la transformation d'origine sont remises.
pub(crate) fn record(gpu: &Gpu, draw: impl FnOnce() -> Result<()>) -> Result<ID2D1CommandList> {
    let dc = &gpu.dc;
    // SAFETY: liste créée ici, fermée après le dessin ; la cible d'origine est remise même en cas d'erreur.
    unsafe {
        let target = dc.GetTarget()?;
        let list = dc.CreateCommandList()?;
        let mut old = Matrix3x2::identity();
        dc.GetTransform(&mut old);
        dc.SetTarget(&list);
        dc.SetTransform(&Matrix3x2::identity());
        let result = draw();
        dc.SetTransform(&old);
        dc.SetTarget(&target);
        result?;
        list.Close()?;
        Ok(list)
    }
}

fn replay(gpu: &Gpu, list: &ID2D1CommandList) -> Result<()> {
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe { gpu.dc.DrawImage(list, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER) };
    Ok(())
}

/// Zones cliquables, et transformation de la scène (illustration) s'il y en a une.
type Drawn = (Vec<(Rect, Hit)>, Option<Matrix3x2>);

fn draw_around(gpu: &Gpu, content: Rect, v: &View, disc: bool) -> Result<Drawn> {
    let mut stage = None;
    let mut hits = Vec::new();
    let mut title = Run::new(&PARTS[1], v.styles, v.title);
    title.r.size = if small(v.mode) { 15.0 } else { 19.0 }; // Rebuild impose la taille du titre
    let artist = Run::new(&PARTS[2], v.styles, v.artist);
    let (x, y, w, h) = (content.x, content.y, content.width, content.height);
    let header_h = || -> Result<f64> { Ok(crate::widgets::header_height(v.styles)) };
    let texts_h = |t: &Run| -> Result<f64> { Ok(t.size()?.1 + artist.size()?.1) };
    let times = time_run(v, "0");
    let progress_h = times.size()?.1.max(14.0) + 10.0;
    let controls_h = button_sizes(v).1;
    match v.mode {
        "vinyl" if w > h * 1.65 && w >= 335. && !v.queue && !v.lyrics => {
            let right = (w * 0.49).max(controls_width(v) + 8.);
            let s = ((w - right - 12.) / 334.).min(h / 210.);
            let place =
                Matrix3x2::scale(s as f32, s as f32) * Matrix3x2::translation((x - 104. * s) as f32, (y + (h - 210. * s) / 2.) as f32);
            stage = Some(place);
            with_transform(gpu, place, || stage_vinyl(gpu, v, disc))?;
            let tx = x + w - right;
            let ty = y + (h - texts_h(&title)? - progress_h - controls_h) / 2.;
            centered_texts(gpu, &title, &artist, tx, ty, right)?;
            let by = ty + texts_h(&title)?;
            progress_row(gpu, v, rect(tx, by, right, progress_h), &mut hits)?;
            controls(gpu, v, rect(tx, by + progress_h, right, controls_h), &mut hits)?;
        }
        "mini" if w < 300. || h >= 175. => {
            let size = (h - controls_h - progress_h - 10.).clamp(38., 102.).min(w * 0.36);
            let top = y + ((h - size - controls_h - progress_h) * 0.5).max(0.);
            mini_row(gpu, v, &title, &artist, rect(x, top, w, size), size, false, &mut hits)?;
            progress_row(gpu, v, rect(x, top + size, w, progress_h), &mut hits)?;
            controls(gpu, v, rect(x, top + size + progress_h, w, controls_h), &mut hits)?;
        }
        "mini" | "queue" => {
            let top_h = 56.0f64.max(controls_h).max(texts_h(&title)?);
            let block = top_h + progress_h;
            let top = if v.mode == "queue" { y } else { y + ((h - block) / 2.0).max(0.0) };
            mini_row(gpu, v, &title, &artist, rect(x, top, w, top_h), 56.0, true, &mut hits)?;
            progress_row(gpu, v, rect(x, top + top_h, w, progress_h), &mut hits)?;
            if v.mode == "queue" {
                queue_rows(gpu, v, rect(x, top + block + 14.0, w, (h - block - 14.0).max(0.0)), 7)?;
            }
        }
        "lyrics" => {
            let top_h = 46.0f64.max(texts_h(&title)?);
            mini_row(gpu, v, &title, &artist, rect(x, y, w, top_h), 46.0, false, &mut hits)?;
            let bottom = progress_h + controls_h;
            let lyr = rect(x, y + top_h + 6.0 + 6.0, w, (h - top_h - 6.0 - 12.0 - bottom).max(0.0));
            lyrics(gpu, v, lyr, 1.3)?;
            progress_row(gpu, v, rect(x, lyr.bottom() + 6.0, w, progress_h), &mut hits)?;
            controls(gpu, v, rect(x, lyr.bottom() + 6.0 + progress_h, w, controls_h), &mut hits)?;
        }
        _ => {
            // colonne : en-tête, illustration, titre, artiste, progression, commandes, puis paroles et file
            let hh = if h >= 270. {
                draw_header(gpu, x, y, v.styles, "Spotify", "music", GREEN, v.logo)?;
                header_h()?
            } else {
                0.
            };
            let ring = v.mode == "ring";
            let (natural, max_h) = match v.mode {
                "stack" => ((420.0, 236.0), 280.0),
                "ring" => ((240.0, 240.0), 280.0),
                _ => ((420.0, 210.0), 260.0),
            };
            let texts_top = if ring { 4.0 } else { 0.0 };
            let ring_times = ui(12.0, weight::NORMAL, 0.7);
            let after = texts_top + texts_h(&title)? + if ring { 6.0 + line_h(12.0, weight::NORMAL) } else { progress_h } + controls_h;
            let vinyl = v.mode == "vinyl";
            let show_lines = vinyl && v.lyrics && (!v.smoked || v.reserve_lyrics || v.lines.iter().any(|line| !line.trim().is_empty()));
            // La scène du vinyle va de 110 à 432, marge incluse pour le disque en rotation.
            let expand = vinyl && v.smoked && !show_lines;
            let (natural, max_h) = if expand { ((334., 210.), 360.) } else { (natural, max_h) };
            let auto_art = show_lines && h > after + hh + 170.;
            let scale_w = w / natural.0;
            let (art_slot_top, art_slot_h) = if auto_art {
                let s = scale_w.min(max_h / natural.1).min((h - after - hh - 110.) / natural.1);
                (y + hh + 4.0, natural.1 * s)
            } else {
                let mut extra = 0.0;
                if v.queue && v.mode == "vinyl" {
                    extra += 10.0 + queue_height(v, 3)?;
                }
                (y + hh + 4.0, (h - hh - after - extra - 14.0).max(0.0))
            };
            let s = scale_w.min(art_slot_h.min(max_h) / natural.1).max(0.0);
            let (aw, ah) = (natural.0 * s, natural.1 * s);
            let art = rect(x + (w - aw) / 2.0, art_slot_top + (art_slot_h - ah) / 2.0, aw, ah);
            let left = if expand { art.x - 104. * s } else { art.x };
            let place = Matrix3x2::scale(s as f32, s as f32) * Matrix3x2::translation(left as f32, art.y as f32);
            stage = Some(place);
            with_transform(gpu, place, || match v.mode {
                "stack" => stage_stack(gpu, v),
                "ring" => stage_ring(gpu, v),
                _ => stage_vinyl(gpu, v, disc),
            })?;
            let mut cy = art_slot_top + art_slot_h + 10.0 + texts_top;
            centered_texts(gpu, &title, &artist, x, cy, w)?;
            cy += texts_h(&title)?;
            if ring {
                let (tw, _) = measure(v.elapsed, &ring_times)?;
                draw_text(gpu, v.elapsed, &ring_times, x + (w - tw) / 2.0, cy + 6.0, None)?;
                cy += 6.0 + line_h(12.0, weight::NORMAL);
            } else {
                progress_row(gpu, v, rect(x, cy, w, progress_h), &mut hits)?;
                cy += progress_h;
            }
            controls(gpu, v, rect(x, cy, w, controls_h), &mut hits)?;
            cy += controls_h;
            if show_lines && y + h - cy >= 56. {
                let rest = (y + h - cy - 14.0 - if v.queue { 10.0 + queue_height(v, 3)? } else { 0.0 }).max(0.0);
                lyrics(gpu, v, rect(x, cy + 14.0, w, rest), 1.0)?;
                cy += 14.0 + rest;
            }
            if v.queue && v.mode == "vinyl" {
                queue_rows(gpu, v, rect(x, cy + 10.0, w, (y + h - cy - 10.0).max(0.0)), 3)?;
            }
        }
    }
    let hits = hits.into_iter().map(|(r, hit)| (rect(r.x - content.x, r.y - content.y, r.width, r.height), hit)).collect();
    Ok((hits, stage))
}

pub(crate) fn with_transform(gpu: &Gpu, m: Matrix3x2, draw: impl FnOnce() -> Result<()>) -> Result<()> {
    // SAFETY: transformation remise à l'identique après le dessin.
    unsafe {
        let mut old = Matrix3x2::default();
        gpu.dc.GetTransform(&mut old);
        gpu.dc.SetTransform(&(m * old));
        let r = draw();
        gpu.dc.SetTransform(&old);
        r
    }
}

/// Calque d'opacité (comme `UIElement.Opacity`), refermé après le dessin.
pub(crate) fn with_opacity(gpu: &Gpu, opacity: f64, draw: impl FnOnce() -> Result<()>) -> Result<()> {
    if opacity >= 1.0 {
        return draw();
    }
    if opacity <= 0.0 {
        return Ok(());
    }
    push_layer(gpu, None, opacity, None)?;
    let r = draw();
    // SAFETY: referme le calque ouvert ci-dessus.
    unsafe { gpu.dc.PopLayer() };
    r
}

pub(crate) fn push_layer(gpu: &Gpu, clip: Option<ID2D1Geometry>, opacity: f64, mask: Option<ID2D1Brush>) -> Result<()> {
    // SAFETY: géométrie et masque gardés vivants par le calque jusqu'à PopLayer.
    unsafe {
        let params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: D2D_RECT_F { left: f32::MIN, top: f32::MIN, right: f32::MAX, bottom: f32::MAX },
            geometricMask: ManuallyDrop::new(clip),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: opacity as f32,
            opacityBrush: ManuallyDrop::new(mask),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        gpu.dc.PushLayer(&params, None);
        drop(ManuallyDrop::into_inner(params.geometricMask));
        drop(ManuallyDrop::into_inner(params.opacityBrush));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Pochettes
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Shape {
    Rounded(f64),
    Ellipse,
}

fn fill_shape(gpu: &Gpu, r: Rect, shape: Shape, brush: &ID2D1Brush) {
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe {
        match shape {
            Shape::Rounded(radius) => gpu.dc.FillRoundedRectangle(&rounded(r, radius), brush),
            Shape::Ellipse => gpu.dc.FillEllipse(&ellipse(r), brush),
        }
    }
}

fn ellipse(r: Rect) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE { point: v2(r.x + r.width / 2.0, r.y + r.height / 2.0), radiusX: (r.width / 2.0) as f32, radiusY: (r.height / 2.0) as f32 }
}

/// Image étirée pour remplir la forme sans déformation (`Stretch.UniformToFill`), centrée.
pub(crate) fn image_brush(gpu: &Gpu, img: &ID2D1Bitmap1, r: Rect) -> Result<ID2D1Brush> {
    // SAFETY: pinceau créé sur une image vivante ; transformation calculée depuis sa taille.
    unsafe {
        let size = img.GetSize();
        let (iw, ih) = (size.width as f64, size.height as f64);
        let s = (r.width / iw).max(r.height / ih);
        let (ox, oy) = (r.x + (r.width - iw * s) / 2.0, r.y + (r.height - ih * s) / 2.0);
        let brush = gpu.dc.CreateBitmapBrush(
            img,
            Some(&D2D1_BITMAP_BRUSH_PROPERTIES1 {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR,
            }),
            None,
        )?;
        brush.SetTransform(&(Matrix3x2::scale(s as f32, s as f32) * Matrix3x2::translation(ox as f32, oy as f32)));
        brush.cast()
    }
}

/// Dégradé des pochettes absentes (`EmptyCover`) : blanc 42 → 10, à 45°.
fn empty_cover(gpu: &Gpu, r: Rect) -> Result<ID2D1Brush> {
    linear(
        gpu,
        r,
        (0.0, 0.0),
        (45f64.to_radians().cos(), 45f64.to_radians().sin()),
        &[(0.0, [42, 255, 255, 255]), (1.0, [10, 255, 255, 255])],
    )
}

/// Dégradé linéaire WPF (points relatifs au rectangle).
fn linear(gpu: &Gpu, r: Rect, a: (f64, f64), b: (f64, f64), wpf: &[(f32, [u8; 4])]) -> Result<ID2D1Brush> {
    let dc = &gpu.dc;
    let s = stops(dc, wpf)?;
    let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
        startPoint: v2(r.x + a.0 * r.width, r.y + a.1 * r.height),
        endPoint: v2(r.x + b.0 * r.width, r.y + b.1 * r.height),
    };
    // SAFETY: propriétés et arrêts valides.
    unsafe { dc.CreateLinearGradientBrush(&props, None, &s)?.cast() }
}

/// Pochette (ou dégradé et note de musique si aucune image), dans la forme donnée.
fn cover(gpu: &Gpu, r: Rect, shape: Shape, img: Option<&ID2D1Bitmap1>, icon: Option<(f64, u8)>) -> Result<()> {
    match img {
        Some(img) => fill_shape(gpu, r, shape, &image_brush(gpu, img, r)?),
        None => {
            fill_shape(gpu, r, shape, &empty_cover(gpu, r)?);
            if let Some((size, alpha)) = icon {
                draw_icon(
                    gpu,
                    "music",
                    r.x + (r.width - size) / 2.0,
                    r.y + (r.height - size) / 2.0,
                    size,
                    Some(Color { a: alpha, ..Color::WHITE }),
                )?;
            }
        }
    }
    Ok(())
}

/// Ombre portée WPF (`DropShadowEffect`) d'un dessin : flou, décalage vers 315°, opacité.
fn drop_shadow(gpu: &Gpu, bounds: Rect, blur_radius: f64, depth: f64, opacity: f32, draw: impl Fn() -> Result<()>) -> Result<()> {
    let dc = &gpu.dc;
    // SAFETY: liste de commandes enregistrée puis utilisée comme entrée de l'effet d'ombre, cible d'origine remise.
    unsafe {
        let target = dc.GetTarget()?;
        let list = dc.CreateCommandList()?;
        // Le Viewbox transforme la liste à la lecture. Enregistrer en coordonnées locales.
        let mut transform = Matrix3x2::identity();
        dc.GetTransform(&mut transform);
        dc.SetTarget(&list);
        dc.SetTransform(&Matrix3x2::identity());
        let result = draw();
        dc.SetTransform(&transform);
        dc.SetTarget(&target);
        result?;
        list.Close()?;
        let shadow = dc.CreateEffect(&CLSID_D2D1Shadow)?;
        shadow.SetInput(0, &list, true);
        let sigma = blur_radius as f32 * BLUR_SIGMA_PER_RADIUS;
        shadow.SetValue(D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &sigma.to_le_bytes())?;
        let bytes: Vec<u8> = [0.0f32, 0.0, 0.0, opacity].iter().flat_map(|f| f.to_le_bytes()).collect();
        shadow.SetValue(D2D1_SHADOW_PROP_COLOR.0 as u32, D2D1_PROPERTY_TYPE_VECTOR4, &bytes)?;
        let d = depth * std::f64::consts::FRAC_1_SQRT_2;
        let output = shadow.GetOutput()?;
        // ClipToBounds du Border WPF limite aussi son effet aux dimensions de la pochette.
        dc.PushAxisAlignedClip(&rf(bounds), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        dc.DrawImage(&output, Some(&v2(d, d)), None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
        dc.DrawImage(&list, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
        dc.PopAxisAlignedClip();
    }
    Ok(())
}

/// Grande pochette (coins 18, ombre 26 / 8 / 0,45), avec l'animation d'arrivée.
fn transition_cover(gpu: &Gpu, v: &View, r: Rect, shape: Shape, icon: Option<(f64, u8)>) -> Result<()> {
    if v.cover_in < 1. && v.cover.is_some() {
        if let Some(old) = v.back_left.flatten() {
            // Garder le fond opaque pour éviter un flash au milieu du fondu.
            cover(gpu, r, shape, Some(old), None)?;
            let t = v.cover_in.clamp(0., 1.);
            if let Some(new) = v.cover {
                let brush = image_brush(gpu, new, r)?;
                // SAFETY: ce pinceau est local au fondu. Pas de calque imbriqué dans la liste d'ombre.
                unsafe {
                    brush.SetOpacity((t * t * (3. - 2. * t)) as f32);
                }
                fill_shape(gpu, r, shape, &brush);
                return Ok(());
            }
        }
    }
    cover(gpu, r, shape, v.cover, icon)
}

fn big_cover(gpu: &Gpu, v: &View, r: Rect) -> Result<()> {
    if v.smoked {
        contact_shadow(gpu, r)?;
    }
    drop_shadow(gpu, r, 26., 8., 0.45, || transition_cover(gpu, v, r, Shape::Rounded(18.), Some((52., 0x66))))
}

/// Ombre de contact (verre fumé) : ovale sombre et flou juste sous le bas de la pochette.
fn contact_shadow(gpu: &Gpu, r: Rect) -> Result<()> {
    let dc = &gpu.dc;
    let (cx, cy, rx, ry) = (r.x + r.width / 2.0, r.bottom() + 2.0, r.width * 0.46, 11.0);
    let s = stops(dc, &[(0.0, [0x80, 0, 2, 6]), (0.55, [0x38, 0, 2, 6]), (1.0, [0, 0, 2, 6])])?;
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe {
        let b = dc.CreateRadialGradientBrush(
            &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: v2(cx, cy),
                gradientOriginOffset: v2(0.0, 0.0),
                radiusX: rx as f32,
                radiusY: ry as f32,
            },
            None,
            &s,
        )?;
        dc.FillEllipse(&ellipse(rect(cx - rx, cy - ry, 2.0 * rx, 2.0 * ry)), &b);
    }
    Ok(())
}

/// Rotation de `degrees` autour de (cx, cy).
fn rotate(degrees: f64, cx: f64, cy: f64) -> Matrix3x2 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (s, c) = (sin as f32, cos as f32);
    Matrix3x2::translation(-cx as f32, -cy as f32)
        * Matrix3x2 { M11: c, M12: s, M21: -s, M22: c, M31: 0.0, M32: 0.0 }
        * Matrix3x2::translation(cx as f32, cy as f32)
}

// ---------------------------------------------------------------------------------------------
// Scènes (Canvas du C#, avant mise à l'échelle par le Viewbox)
// ---------------------------------------------------------------------------------------------

fn stage_vinyl(gpu: &Gpu, v: &View, disc: bool) -> Result<()> {
    if disc {
        with_transform(gpu, disc_place(v.slide), || {
            with_transform(gpu, rotate(v.spin, 96.0, 96.0), || disc_turning(gpu, v))?;
            disc_shine(gpu, v.smoked)
        })?;
    }
    big_cover(gpu, v, rect(110.0, 5.0, 200.0, 200.0))
}

/// Place du disque (192 × 192) dans la scène ; il sort de la pochette pendant la lecture.
fn disc_place(slide: f64) -> Matrix3x2 {
    Matrix3x2::translation((206.0 + slide) as f32, 9.0)
}

/// Partie du disque qui tourne autour de (96, 96) : plateau, sillons, étiquette, trou.
fn disc_turning(gpu: &Gpu, v: &View) -> Result<()> {
    let dc = &gpu.dc;
    let c = (96.0, 96.0);
    let disc = rect(0.5, 0.5, 191.0, 191.0);
    let s = stops(dc, &[(0.0, [255, 0x26, 0x26, 0x2B]), (1.0, [255, 0x09, 0x09, 0x0B])])?;
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe {
        let radial = dc.CreateRadialGradientBrush(
            &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: v2(c.0, c.1),
                gradientOriginOffset: v2(0.0, 0.0),
                radiusX: 95.5,
                radiusY: 95.5,
            },
            None,
            &s,
        )?;
        dc.FillEllipse(&ellipse(disc), &radial);
        dc.DrawEllipse(&ellipse(disc), &solid(dc, rgba(0x38, 255, 255, 255))?, 1.0, None);
        let groove = solid(dc, rgba(0x18, 255, 255, 255))?;
        let mut d = 192.0 - 14.0;
        while d > 84.0 {
            let r = rect(c.0 - d / 2.0 + 0.4, c.1 - d / 2.0 + 0.4, d - 0.8, d - 0.8);
            dc.DrawEllipse(&ellipse(r), &groove, 0.8, None);
            d -= 8.0;
        }
    }
    let label = rect(c.0 - 35.0, c.1 - 35.0, 70.0, 70.0);
    match v.cover {
        Some(_) => transition_cover(gpu, v, label, Shape::Ellipse, None)?,
        // SAFETY: dessin pendant BeginDraw de l'appelant.
        None => unsafe { dc.FillEllipse(&ellipse(label), &solid(dc, rgba(255, 0x3A, 0x3A, 0x42))?) },
    }
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe { dc.FillEllipse(&ellipse(rect(c.0 - 4.0, c.1 - 4.0, 8.0, 8.0)), &solid(dc, rgba(255, 0x10, 0x10, 0x12))?) };
    Ok(())
}

/// Reflet fixe : il ne tourne pas avec le disque.
fn disc_shine(gpu: &Gpu, smoked: bool) -> Result<()> {
    let full = rect(0.0, 0.0, 192.0, 192.0);
    let a = 60f64.to_radians();
    let shine = linear(gpu, full, (0.0, 0.0), (a.cos(), a.sin()), &[(0.0, [0x22, 255, 255, 255]), (1.0, [0, 255, 255, 255])])?;
    fill_shape(gpu, full, Shape::Ellipse, &shine);
    if smoked {
        // verre fumé : reflet radial subtil en haut à gauche, rappel plus faible en bas à droite
        let dc = &gpu.dc;
        for (x, y, r, a) in [(62.0, 54.0, 74.0, 0x1C), (138.0, 142.0, 56.0, 0x0C)] {
            let s = stops(dc, &[(0.0, [a, 255, 255, 255]), (1.0, [0, 255, 255, 255])])?;
            // SAFETY: dessin pendant BeginDraw de l'appelant.
            unsafe {
                let b = dc.CreateRadialGradientBrush(
                    &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: v2(x, y),
                        gradientOriginOffset: v2(0.0, 0.0),
                        radiusX: r as f32,
                        radiusY: (r * 0.8) as f32,
                    },
                    None,
                    &s,
                )?;
                b.SetTransform(&rotate(-35.0, x, y));
                fill_shape(gpu, full, Shape::Ellipse, &b.cast()?);
            }
        }
    }
    Ok(())
}

fn stage_stack(gpu: &Gpu, v: &View) -> Result<()> {
    back(gpu, rect(52.0, 38.0, 170.0, 170.0), -8.0, v.back_left)?;
    back(gpu, rect(198.0, 38.0, 170.0, 170.0), 8.0, v.back_right)?;
    big_cover(gpu, v, rect(105.0, 8.0, 210.0, 210.0))
}

/// Pochette précédente ou suivante, tournée derrière la pochette en cours (opacité 0,55).
fn back(gpu: &Gpu, r: Rect, angle: f64, b: Back) -> Result<()> {
    let Some(img) = b else { return Ok(()) };
    let (cx, cy) = (r.x + r.width / 2.0, r.y + r.height / 2.0);
    with_transform(gpu, rotate(angle, cx, cy), || {
        with_opacity(gpu, 0.55, || {
            // Border WPF : fond à l'intérieur du contour de 1
            let inner = rect(r.x + 1.0, r.y + 1.0, r.width - 2.0, r.height - 2.0);
            cover(gpu, inner, Shape::Rounded(15.5), img, Some((30.0, 0x55)))?;
            // SAFETY: dessin pendant BeginDraw de l'appelant.
            unsafe {
                gpu.dc.DrawRoundedRectangle(
                    &rounded(rect(r.x + 0.5, r.y + 0.5, r.width - 1.0, r.height - 1.0), 16.0),
                    &solid(&gpu.dc, rgba(0x26, 255, 255, 255))?,
                    1.0,
                    None,
                );
            }
            Ok(())
        })
    })
}

fn stage_ring(gpu: &Gpu, v: &View) -> Result<()> {
    let dc = &gpu.dc;
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe {
        dc.DrawEllipse(&ellipse(rect(9.0, 9.0, 222.0, 222.0)), &solid(dc, rgba(0x26, 255, 255, 255))?, 6.0, None);
    }
    let p = v.progress.clamp(0.0, 0.9999);
    if p > 0.0 {
        let (c, r) = (120.0, 114.0);
        let angle = p * std::f64::consts::TAU;
        // SAFETY: géométrie remplie puis fermée ; dessin pendant BeginDraw.
        unsafe {
            let geom = gpu.factory.CreatePathGeometry()?;
            let sink = geom.Open()?;
            sink.BeginFigure(v2(c, c - r), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: v2(c + r * angle.sin(), c - r * angle.cos()),
                size: D2D_SIZE_F { width: r as f32, height: r as f32 },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if p > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            let style = gpu.factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES1 {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_FLAT,
                    lineJoin: D2D1_LINE_JOIN_MITER,
                    miterLimit: 10.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                    transformType: D2D1_STROKE_TRANSFORM_TYPE_NORMAL,
                },
                None,
            )?;
            dc.DrawGeometry(&geom, &solid(dc, rgba(255, 255, 255, 255))?, 6.0, &style);
        }
    }
    transition_cover(gpu, v, rect(22., 22., 196., 196.), Shape::Ellipse, None)
}

// ---------------------------------------------------------------------------------------------
// Lignes de la colonne
// ---------------------------------------------------------------------------------------------

fn centered_texts(gpu: &Gpu, title: &Run, artist: &Run, x: f64, y: f64, w: f64) -> Result<()> {
    let (tw, th) = title.size()?;
    title.draw_in(gpu, x + ((w - tw).max(0.0)) / 2.0, y, Some(w))?;
    let (aw, _) = artist.size()?;
    artist.draw_in(gpu, x + ((w - aw).max(0.0)) / 2.0, y + th, Some(w))
}

/// Pochette, textes, et commandes à droite (mini lecteur) ; textes seuls (paroles).
#[allow(clippy::too_many_arguments)]
fn mini_row(
    gpu: &Gpu,
    v: &View,
    title: &Run,
    artist: &Run,
    r: Rect,
    size: f64,
    with_controls: bool,
    hits: &mut Vec<(Rect, Hit)>,
) -> Result<()> {
    let art = rect(r.x, r.y + (r.height - size) / 2.0, size, size);
    transition_cover(gpu, v, art, Shape::Rounded(12.), Some((22., 0x66)))?;
    let ctrl_w = if with_controls { controls_width(v) } else { 0.0 };
    let tx = r.x + size + 12.0;
    let tw = (r.width - size - 12.0 - ctrl_w).max(0.0);
    let th = title.size()?.1 + artist.size()?.1;
    let ty = r.y + (r.height - th) / 2.0;
    title.draw_in(gpu, tx, ty, Some(tw))?;
    artist.draw_in(gpu, tx, ty + title.size()?.1, Some(tw))?;
    if with_controls {
        let ch = button_sizes(v).1;
        controls(gpu, v, rect(r.right() - ctrl_w, r.y + (r.height - ch) / 2.0, ctrl_w, ch), hits)?;
    }
    Ok(())
}

/// Marges autour des boutons latéraux et du bouton principal (le verre fumé les espace comme Figma).
fn margins(v: &View) -> (f64, f64) {
    if v.smoked {
        (5.0, 9.0)
    } else {
        (3.0, 7.0)
    }
}

/// Diamètres des boutons latéraux et du bouton principal (10 % plus grands en verre fumé).
fn button_sizes(v: &View) -> (f64, f64) {
    let (side, main) = if small(v.mode) { (32.0, 40.0) } else { (42.0, 54.0) };
    let k = if v.smoked { 1.1 } else { 1.0 };
    (side * k, main * k)
}

fn controls_width(v: &View) -> f64 {
    let (side, main) = margins(v);
    let (bs, bm) = button_sizes(v);
    4.0 * side + 2.0 * main + 2.0 * bs + bm
}

/// Précédent, lecture / pause, suivant, centrés (boutons en verre de `GlassMotion.Button`).
fn controls(gpu: &Gpu, v: &View, r: Rect, hits: &mut Vec<(Rect, Hit)>) -> Result<()> {
    let (side, main) = button_sizes(v);
    let total = controls_width(v);
    let mut x = r.x + (r.width - total) / 2.0;
    let cy = r.y + r.height / 2.0;
    let (ms, mm) = margins(v);
    with_opacity(gpu, v.chrome, || {
        for (hit, size, margin, primary) in [(Hit::Prev, side, ms, false), (Hit::Play, main, mm, true), (Hit::Next, side, ms, false)] {
            x += margin;
            let b = rect(x, cy - size / 2.0, size, size);
            let scale = v.press.filter(|(h, _)| *h == hit).map_or(1.0, |(_, s)| s);
            let hover = v.enabled && v.hover == Some(hit);
            let icon = || match hit {
                Hit::Play => play_icon(gpu, b, v.playing),
                Hit::Prev => draw_icon(gpu, "prev", b.x + (size - 19.0) / 2.0, b.y + (size - 19.0) / 2.0, 19.0, None),
                _ => draw_icon(gpu, "next", b.x + (size - 19.0) / 2.0, b.y + (size - 19.0) / 2.0, 19.0, None),
            };
            let opacity = if v.enabled { 1.0 } else { 0.45 };
            if v.smoked {
                let lit = if hover { v.glow } else { v.glow_out.filter(|(h, _)| *h == hit).map_or(0.0, |(_, t)| t) };
                crate::smoked::smoked_button(gpu, b, primary, if v.enabled { lit } else { 0.0 }, opacity, scale, icon)?;
            } else {
                glass_button(gpu, b, primary, hover, opacity, scale, icon)?;
            }
            if v.chrome > 0.0 && v.enabled {
                hits.push((b, hit));
            }
            x += size + margin;
        }
        Ok(())
    })
}

/// Lecture (triangle) ou pause (deux barres) : tracé 24 × 24 rempli de blanc, centré.
fn play_icon(gpu: &Gpu, b: Rect, playing: bool) -> Result<()> {
    let path = if playing {
        "M6,5 Q6,4 7,4 H9 Q10,4 10,5 V19 Q10,20 9,20 H7 Q6,20 6,19 Z M14,5 Q14,4 15,4 H17 Q18,4 18,5 V19 Q18,20 17,20 H15 Q14,20 14,19 Z"
    } else {
        "M8,4 Q7,3.5 7,5 V19 Q7,20.5 8,20 L20,13 Q21.5,12 20,11 Z"
    };
    let Some(geom) = geometry(gpu, path)? else { return Ok(()) };
    let (ox, oy) = (b.x + (b.width - 24.0) / 2.0, b.y + (b.height - 24.0) / 2.0);
    with_transform(gpu, Matrix3x2::translation(ox as f32, oy as f32), || {
        // SAFETY: dessin pendant BeginDraw de l'appelant.
        unsafe { gpu.dc.FillGeometry(&geom, &solid(&gpu.dc, rgba(255, 255, 255, 255))?, None) };
        Ok(())
    })
}

/// Bouton rond en verre (`GlassMotion.Button`) : fond dégradé, liseré, reflet, contenu.
pub fn glass_button(
    gpu: &Gpu,
    b: Rect,
    primary: bool,
    highlighted: bool,
    opacity: f64,
    scale: f64,
    content: impl FnOnce() -> Result<()>,
) -> Result<()> {
    if crate::smoked::active() {
        return crate::smoked::smoked_button(gpu, b, primary, if highlighted { 1.0 } else { 0.0 }, opacity, scale, content);
    }
    let (cx, cy) = (b.x + b.width / 2.0, b.y + b.height / 2.0);
    let m = Matrix3x2::translation(-cx as f32, -cy as f32)
        * Matrix3x2::scale(scale as f32, scale as f32)
        * Matrix3x2::translation(cx as f32, cy as f32);
    with_transform(gpu, if scale == 1.0 { Matrix3x2::identity() } else { m }, || {
        with_opacity(gpu, opacity, || {
            let dc = &gpu.dc;
            let inner = rect(b.x + 1.0, b.y + 1.0, b.width - 2.0, b.height - 2.0);
            let top = if highlighted {
                103
            } else if primary {
                67
            } else {
                35
            };
            let mid = if highlighted {
                54
            } else if primary {
                34
            } else {
                18
            };
            let bg = linear(
                gpu,
                inner,
                (0.22, 0.0),
                (0.68, 1.0),
                &[
                    (0.0, [top, 249, 253, 255]),
                    (0.48, [mid, 220, 237, 251]),
                    (0.76, [14, 14, 24, 40]),
                    (1.0, [if primary { 41 } else { 26 }, 245, 251, 255]),
                ],
            )?;
            fill_shape(gpu, inner, Shape::Ellipse, &bg);
            let edge = rect(b.x + 0.5, b.y + 0.5, b.width - 1.0, b.height - 1.0);
            let pen = linear(
                gpu,
                edge,
                (0.1, 0.0),
                (0.9, 1.0),
                &[(0.0, [150, 255, 255, 255]), (0.28, [30, 255, 255, 255]), (0.58, [3, 255, 255, 255]), (1.0, [103, 255, 255, 255])],
            )?;
            // SAFETY: dessin pendant BeginDraw de l'appelant.
            unsafe { dc.DrawEllipse(&ellipse(edge), &pen, 1.0, None) };
            let shine = rect(b.x + 1.7, b.y + 1.7, b.width - 3.4, b.height - 3.4);
            let s = stops(dc, &[(0.0, [if primary { 36 } else { 20 }, 255, 255, 255]), (1.0, [0, 255, 255, 255])])?;
            // SAFETY: propriétés et arrêts valides ; dessin pendant BeginDraw.
            unsafe {
                let radial = dc.CreateRadialGradientBrush(
                    &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: v2(shine.x + 0.27 * shine.width, shine.y + 0.10 * shine.height),
                        gradientOriginOffset: v2(0.0, 0.0),
                        radiusX: (0.8 * shine.width) as f32,
                        radiusY: (0.55 * shine.height) as f32,
                    },
                    None,
                    &s,
                )?;
                dc.FillEllipse(&ellipse(shine), &radial);
            }
            content()
        })
    })
}

/// Temps écoulé, barre, temps restant (Grid Auto / * / Auto ; marges 0,8,0,2).
fn time_run(v: &View, t: &str) -> Run {
    let mut p = PARTS[3];
    if v.smoked {
        p.defaults.size = 12.;
    }
    Run::new(&p, v.styles, t)
}
fn progress_row(gpu: &Gpu, v: &View, r: Rect, hits: &mut Vec<(Rect, Hit)>) -> Result<()> {
    let e = time_run(v, v.elapsed);
    let rem = time_run(v, v.remaining);
    let (ew, eh) = e.size()?;
    let (rw, rh) = rem.size()?;
    let inner = rect(r.x, r.y + 8.0, r.width, r.height - 10.0);
    let left = ew.max(34.0) + 10.0;
    let right = rw.max(34.0) + 10.0;
    with_opacity(gpu, v.chrome, || {
        e.draw_in(gpu, inner.x, inner.y + (inner.height - eh) / 2.0, None)?;
        rem.draw_in(gpu, inner.right() - rw, inner.y + (inner.height - rh) / 2.0, None)?;
        let bar = rect(inner.x + left, inner.y + (inner.height - 14.0) / 2.0, (inner.width - left - right).max(0.0), 14.0);
        if v.smoked {
            crate::smoked::smoked_progress(gpu, bar, v.progress, v.hover == Some(Hit::Bar))?;
        } else {
            draw_progress(
                gpu,
                bar,
                &Progress { progress: v.progress, accent: None, advanced: v.advanced, seek_hover: v.hover == Some(Hit::Bar) },
            )?;
        }
        if v.chrome > 0.0 && v.enabled {
            hits.push((bar, Hit::Bar));
        }
        Ok(())
    })
}

// ---------------------------------------------------------------------------------------------
// Paroles
// ---------------------------------------------------------------------------------------------

fn lyrics(gpu: &Gpu, v: &View, host: Rect, factor: f64) -> Result<()> {
    if v.lines.is_empty() {
        if v.mode == "lyrics" {
            let text = if v.has_track { "Pas de paroles synchronisées pour ce morceau" } else { "Pas de musique en cours" };
            empty_state(gpu, rect(host.x, host.y, host.width, host.height), "note", text, None, false)?;
        }
        return Ok(());
    }
    let mut style = Run::new(&PARTS[4], v.styles, "").r;
    style.size *= factor;
    let fonts = [style.font.as_str()];
    let ts = TextStyle {
        fonts: &fonts,
        size: style.size,
        weight: style.weight,
        italic: style.italic,
        underline: style.underline,
        color: style.color,
        opacity: 1.0,
    };
    // pile des lignes (marges 5 en haut et en bas), largeur de la zone
    let mut layouts = Vec::new();
    let mut tops = Vec::new();
    let mut y = 0.0;
    for text in v.lines {
        let shown = if text.is_empty() { "♪" } else { text.as_str() };
        let shown = if style.upper { shown.to_uppercase() } else { shown.to_owned() };
        let l = layout_wrapped(&shown, &ts, host.width, false)?;
        let (_, lh) = measure_layout(&l)?;
        y += 5.0;
        tops.push((y, lh));
        y += lh + 5.0;
        layouts.push(l);
    }
    let target = |index: i32| -> f64 {
        if index < 0 {
            return host.height * 0.35;
        }
        let (top, lh) = tops[(index as usize).min(tops.len() - 1)];
        host.height * 0.35 - top - lh / 2.0
    };
    let look = |index: i32, i: usize| -> (f64, f64) {
        let d = if index < 0 { i as i32 + 1 } else { (i as i32 - index).abs() };
        if d == 0 {
            (1.0, 1.0)
        } else {
            ((0.6 - 0.16 * (d - 1) as f64).max(0.12), 0.94)
        }
    };
    let m = v.lyric;
    let shift = target(m.from) + (target(m.to) - target(m.from)) * m.shift.clamp(0.0, 1.0);
    let t = m.fade.clamp(0.0, 1.0);
    let look_now = |i: usize| {
        let ((o0, s0), (o1, s1)) = (look(m.from, i), look(m.to, i));
        (o0 + (o1 - o0) * t, s0 + (s1 - s0) * t)
    };
    // le masque WPF est relatif au tracé des lettres (lignes réduites comprises), limité à la zone
    let edge = |i: usize, below: bool| -> Result<f64> {
        let ((line_top, lh), ink) = (tops[i], ink_extent(&layouts[i])?);
        let ink = if below { ink.1 } else { ink.0 };
        Ok(host.y + shift + line_top + lh / 2.0 + (ink - lh / 2.0) * look_now(i).1)
    };
    let top = edge(0, false)?.max(host.y);
    let bottom = edge(layouts.len() - 1, true)?.min(host.bottom());
    if bottom <= top {
        return Ok(());
    }
    let mask = linear(
        gpu,
        rect(host.x, top, host.width, bottom - top),
        (0.0, 0.0),
        (0.0, 1.0),
        if v.smoked {
            // verre fumé : fondu plus long et plus doux aux deux bords
            &[
                (0.0, [0, 0, 0, 0]),
                (0.1, [70, 0, 0, 0]),
                (0.24, [230, 0, 0, 0]),
                (0.3, [255, 0, 0, 0]),
                (0.7, [255, 0, 0, 0]),
                (0.76, [230, 0, 0, 0]),
                (0.9, [70, 0, 0, 0]),
                (1.0, [0, 0, 0, 0]),
            ]
        } else {
            &[(0.0, [0, 0, 0, 0]), (0.14, [255, 0, 0, 0]), (0.86, [255, 0, 0, 0]), (1.0, [0, 0, 0, 0])]
        },
    )?;
    // SAFETY: géométrie de découpe créée ici.
    let clip: ID2D1Geometry = unsafe { gpu.factory.CreateRectangleGeometry(&rf(host))?.cast()? };
    push_layer(gpu, Some(clip), 1.0, Some(mask))?;
    let c = style.color;
    let r = (|| -> Result<()> {
        for (i, l) in layouts.iter().enumerate() {
            let (top, lh) = tops[i];
            let ly = host.y + shift + top;
            if ly + lh < host.y - 40.0 || ly > host.bottom() + 40.0 {
                continue;
            }
            let (o, s) = look_now(i);
            let pivot = (host.x, ly + lh / 2.0);
            let st = TextStyle { color: Color { a: c.a, ..c }, opacity: o, ..ts.clone() };
            with_transform(
                gpu,
                Matrix3x2::translation(-pivot.0 as f32, -pivot.1 as f32)
                    * Matrix3x2::scale(s as f32, s as f32)
                    * Matrix3x2::translation(pivot.0 as f32, pivot.1 as f32),
                || draw_layout(gpu, l, &st, host.x, ly),
            )?;
        }
        Ok(())
    })();
    // SAFETY: referme le calque ouvert ci-dessus.
    unsafe { gpu.dc.PopLayer() };
    r
}

// ---------------------------------------------------------------------------------------------
// File d'attente
// ---------------------------------------------------------------------------------------------

fn queue_height(v: &View, max: usize) -> Result<f64> {
    if v.upcoming.is_empty() {
        return Ok(0.0);
    }
    let caption = line_h(META_SIZE, weight::SEMI_BOLD) + 6.0;
    let name = Run::new(&PARTS[5], v.styles, "Ag").size()?.1;
    let row = 38f64.max(name + line_h(SECONDARY_SIZE, weight::NORMAL)) + 8.0;
    Ok(caption + row * v.upcoming.len().min(max) as f64)
}

fn queue_rows(gpu: &Gpu, v: &View, r: Rect, max: usize) -> Result<()> {
    if v.upcoming.is_empty() {
        if v.mode == "queue" {
            let (t, hint) = if v.connected {
                ("Rien à suivre pour l'instant", "Ajoute des morceaux à ta file dans Spotify")
            } else {
                ("File d'attente indisponible", "Connecte ton compte Spotify dans les réglages du widget")
            };
            empty_state(gpu, r, "music", t, Some(hint), true)?;
        }
        return Ok(());
    }
    let cap = ui(META_SIZE, weight::SEMI_BOLD, 0.55);
    draw_text(gpu, "À SUIVRE", &cap, r.x, r.y, None)?;
    let mut y = r.y + line_h(META_SIZE, weight::SEMI_BOLD) + 6.0;
    let who_style = ui(SECONDARY_SIZE, weight::NORMAL, 0.6);
    let num_style = ui(SECONDARY_SIZE, weight::NORMAL, 0.45);
    for (i, item) in v.upcoming.iter().take(max).enumerate() {
        let name = Run::new(&PARTS[5], v.styles, item.title);
        let nh = name.size()?.1;
        let wh = line_h(SECONDARY_SIZE, weight::NORMAL);
        let row_h = 38f64.max(nh + wh);
        let top = y + 4.0;
        let num = format!("{:02}", i + 1);
        draw_text(gpu, &num, &num_style, r.x, top + (row_h - wh) / 2.0, None)?;
        let art = rect(r.x + 26.0, top + (row_h - 38.0) / 2.0, 38.0, 38.0);
        cover(gpu, art, Shape::Rounded(8.0), item.cover, None)?;
        let tx = art.right() + 12.0;
        let tw = (r.right() - tx).max(0.0);
        let ty = top + (row_h - nh - wh) / 2.0;
        name.draw_in(gpu, tx, ty, Some(tw))?;
        draw_text(gpu, item.artist, &who_style, tx, ty + nh, Some(tw))?;
        y = top + row_h + 4.0;
    }
    Ok(())
}

/// Hauteur de l'état vide (marges 12 en haut et en bas comprises) dans une largeur donnée.
pub fn empty_state_height(width: f64, text: &str, hint: Option<&str>) -> Result<f64> {
    let w = (width - 16.0).max(1.0);
    let th = measure_layout(&layout_wrapped(text, &ui(BODY_SIZE, weight::SEMI_BOLD, 0.85), w, true)?)?.1;
    let hh = match hint {
        Some(h) => 3.0 + measure_layout(&layout_wrapped(h, &ui(SECONDARY_SIZE, weight::NORMAL, 0.55), w, true)?)?.1,
        None => 0.0,
    };
    Ok(12.0 + 26.0 + 8.0 + th + hh + 12.0)
}

/// État vide commun (`WidgetUi.EmptyState`) : icône discrète, phrase, indication ; centré dans `r`
/// (en haut de `r` quand il est dans une pile, comme la file d'attente).
pub fn empty_state(gpu: &Gpu, r: Rect, icon: &str, text: &str, hint: Option<&str>, top: bool) -> Result<()> {
    let w = (r.width - 16.0).max(1.0);
    let roomy = crate::smoked::active() && !top && r.height >= 140. && r.width >= 240.;
    let icon_size = if roomy { 32. } else { 26. };
    let title_style = ui(if roomy { 15. } else { BODY_SIZE }, weight::SEMI_BOLD, 0.9);
    let hint_style = ui(if roomy { 13. } else { SECONDARY_SIZE }, weight::NORMAL, 0.73);
    let tl = layout_wrapped(text, &title_style, w, true)?;
    let (tw, th) = measure_layout(&tl)?;
    let hl = hint.map(|h| layout_wrapped(h, &hint_style, w, true)).transpose()?;
    let (hw, hh) = hl.as_ref().map(measure_layout).transpose()?.unwrap_or((0.0, 0.0));
    let inner_h = icon_size + 8.0 + th + if hl.is_some() { 3.0 + hh } else { 0.0 };
    let inner_w = icon_size.max(tw).max(hw);
    let y = if top { r.y + 12.0 } else { r.y + ((r.height - inner_h - 24.0) / 2.0).max(0.0) + 12.0 };
    let x = r.x + (r.width - inner_w) / 2.0;
    draw_icon(gpu, icon, x + (inner_w - icon_size) / 2.0, y, icon_size, Some(Color { a: 0xAC, ..Color::WHITE }))?;
    // texte centré dans la largeur de la pile (largeur de son plus long élément)
    let tl = layout_wrapped(text, &title_style, inner_w, true)?;
    draw_layout(gpu, &tl, &title_style, x, y + icon_size + 8.)?;
    if let Some(h) = hint {
        let hl = layout_wrapped(h, &hint_style, inner_w, true)?;
        draw_layout(gpu, &hl, &hint_style, x, y + icon_size + 8. + th + 3.0)?;
    }
    Ok(())
}
