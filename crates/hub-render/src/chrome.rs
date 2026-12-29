//! Éléments du mode édition (`WidgetHost` et `HubWindow` en C#) : contour de la carte, croix pour retirer,
//! poignée de redimensionnement, lignes guides du magnétisme, barre « Mode édition » avec ses boutons (`Dark.xaml`).

use crate::glass::{rgba, rounded, solid, v2};
use crate::gpu::Gpu;
use crate::text::{draw_text, measure, TextStyle};
use hub_core::color::Color;
use hub_core::primitives::{rect, Rect, Size};
use hub_core::theme::FONT;
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;

/// Trait fin non étiré (Path WPF sans `Stretch`), bouts plats comme le stylo par défaut de WPF.
fn stroke_path(gpu: &Gpu, x: f64, y: f64, path: &str, thickness: f32, color: D2D1_COLOR_F, opacity: f32) -> Result<()> {
    let Some(geom) = crate::icons::geometry(gpu, path)? else { return Ok(()) };
    // SAFETY: dessin pendant BeginDraw ; transformation remise ensuite.
    unsafe {
        let brush = gpu.dc.CreateSolidColorBrush(&color, None)?;
        brush.SetOpacity(opacity);
        let mut old = windows_numerics::Matrix3x2::default();
        gpu.dc.GetTransform(&mut old);
        gpu.dc.SetTransform(&(windows_numerics::Matrix3x2::translation(x as f32, y as f32) * old));
        gpu.dc.DrawGeometry(&geom, &brush, thickness, None);
        gpu.dc.SetTransform(&old);
    }
    Ok(())
}

/// Contour du mode édition (bordure 1,5 de la carte) : blanc discret, ou rouge si la carte en recouvre une autre.
pub fn draw_outline(gpu: &Gpu, card: Rect, radius: f64, overlap: bool, opacity: f64) -> Result<()> {
    if opacity <= 0.0 {
        return Ok(());
    }
    let c = if overlap { rgba(0xC0, 0xFF, 0x5A, 0x5A) } else { rgba(0x59, 0xFF, 0xFF, 0xFF) };
    // Border WPF d'épaisseur 1,5 : trait centré à 0,75 du bord
    let r = rect(card.x + 0.75, card.y + 0.75, card.width - 1.5, card.height - 1.5);
    // SAFETY: dessin pendant BeginDraw.
    unsafe {
        let brush = solid(&gpu.dc, c)?;
        brush.SetOpacity(opacity as f32);
        gpu.dc.DrawRoundedRectangle(&rounded(r, radius), &brush, 1.5, None);
    }
    Ok(())
}

/// Croix ronde pour retirer la carte : 24 × 24, décalée de (-9, -9) depuis le coin haut gauche.
pub fn settings_target(card: Rect) -> Option<Rect> {
    (card.width >= 84. && card.height >= 66.).then(|| rect(card.right() - 35., card.y + 3., 32., 32.))
}
pub fn draw_settings(gpu: &Gpu, card: Rect) -> Result<()> {
    if let Some(b) = settings_target(card) {
        crate::navigation::fill(gpu, b, 16., [222, 39, 40, 49])?;
        crate::icons::draw_icon(gpu, "gear", b.x + 7., b.y + 7., 18., None)?;
    }
    Ok(())
}
pub fn draw_focus(gpu: &Gpu, r: Rect, radius: f64) -> Result<()> {
    // SAFETY: contour pendant BeginDraw dans le contexte du Hub.
    unsafe {
        gpu.dc.DrawRoundedRectangle(
            &rounded(rect(r.x + 1., r.y + 1., r.width - 2., r.height - 2.), radius),
            &solid(&gpu.dc, {
                let c = crate::settings::accent();
                rgba(255, c.r, c.g, c.b)
            })?,
            2.,
            None,
        );
    }
    Ok(())
}
pub fn remove_target(card: Rect) -> Rect {
    rect(card.x - 13., card.y - 13., 32., 32.)
}
pub fn resize_target(card: Rect) -> Rect {
    rect(card.right() - 34., card.bottom() - 34., 34., 34.)
}
pub fn remove_button_rect(card: Rect) -> Rect {
    rect(card.x - 9.0, card.y - 9.0, 24.0, 24.0)
}

pub fn draw_minus(g: &Gpu, r: Rect, opacity: f64) -> Result<()> {
    let b = remove_button_rect(r);
    crate::navigation::fill(g, b, 12., [(opacity * 235.) as u8, 248, 248, 248])?;
    crate::navigation::fill(g, rect(b.x + 6., b.y + 11., 12., 2.), 1., [(opacity * 245.) as u8, 34, 34, 38])
}
pub fn draw_remove_button(gpu: &Gpu, card: Rect, opacity: f64) -> Result<()> {
    if opacity <= 0.0 {
        return Ok(());
    }
    let r = remove_button_rect(card);
    // SAFETY: dessin pendant BeginDraw.
    unsafe {
        let circle = D2D1_ELLIPSE { point: v2(r.x + 12.0, r.y + 12.0), radiusX: 12.0, radiusY: 12.0 };
        let fill = solid(&gpu.dc, rgba(0xE6, 0x2A, 0x2A, 0x32))?;
        fill.SetOpacity(opacity as f32);
        gpu.dc.FillEllipse(&circle, &fill);
        let border = solid(&gpu.dc, rgba(0x55, 0xFF, 0xFF, 0xFF))?;
        border.SetOpacity(opacity as f32);
        // Border WPF d'épaisseur 1 : trait centré à 0,5 du bord
        gpu.dc.DrawEllipse(&D2D1_ELLIPSE { radiusX: 11.5, radiusY: 11.5, ..circle }, &border, 1.0, None);
    }
    stroke_path(gpu, r.x, r.y, "M8,8 L16,16 M16,8 L8,16", 1.6, rgba(255, 255, 255, 255), opacity as f32)
}

/// Poignée de redimensionnement : 22 × 22 en bas à droite, deux traits en biais.
pub fn grip_rect(card: Rect) -> Rect {
    rect(card.right() - 22.0, card.bottom() - 22.0, 22.0, 22.0)
}

pub fn draw_grip(gpu: &Gpu, card: Rect, opacity: f64) -> Result<()> {
    if opacity <= 0.0 {
        return Ok(());
    }
    let r = grip_rect(card);
    stroke_path(gpu, r.x, r.y, "M14,4 L4,14 M14,9 L9,14", 1.5, rgba(255, 255, 255, 255), opacity as f32)
}

/// Lignes guides du magnétisme : pointillés 4/4, bleu clair.
pub fn draw_guides(gpu: &Gpu, viewport: Size, vertical: &[f64], horizontal: &[f64]) -> Result<()> {
    if vertical.is_empty() && horizontal.is_empty() {
        return Ok(());
    }
    // SAFETY: style de trait et pinceau créés pour ce dessin, pendant BeginDraw.
    unsafe {
        let style = gpu.factory.CreateStrokeStyle(
            &D2D1_STROKE_STYLE_PROPERTIES1 {
                startCap: D2D1_CAP_STYLE_FLAT,
                endCap: D2D1_CAP_STYLE_FLAT,
                dashCap: D2D1_CAP_STYLE_FLAT,
                lineJoin: D2D1_LINE_JOIN_MITER,
                miterLimit: 10.0,
                dashStyle: D2D1_DASH_STYLE_CUSTOM,
                dashOffset: 0.0,
                transformType: D2D1_STROKE_TRANSFORM_TYPE_NORMAL,
            },
            Some(&[4.0, 4.0]),
        )?;
        let brush = solid(&gpu.dc, {
            let c = crate::settings::accent();
            rgba(205, c.r, c.g, c.b)
        })?;
        for &x in vertical {
            gpu.dc.DrawLine(v2(x, 0.0), v2(x, viewport.height), &brush, 1.0, &style);
        }
        for &y in horizontal {
            gpu.dc.DrawLine(v2(0.0, y), v2(viewport.width, y), &brush, 1.0, &style);
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditAction {
    Undo,
    Redo,
    Done,
}

fn edit_caption() -> &'static str {
    if crate::smoked::active() {
        "Mode édition"
    } else {
        "Mode édition · glisse pour déplacer, coin pour redimensionner, Alt pour placer librement"
    }
}
pub fn compact_layout(viewport: Size) -> Result<(Rect, [BarButton; 3])> {
    crate::smoked::scope(true, || edit_bar_layout(viewport))
}

fn text_style(size: f64, color: Color, opacity: f64) -> TextStyle<'static> {
    TextStyle { fonts: FONT, size, weight: 400, italic: false, underline: false, color, opacity }
}

/// Bouton de la barre : place, action, libellé.
pub type BarButton = (Rect, EditAction, &'static str);

/// Disposition de la barre « Mode édition » (centrée en haut, marge 16) : cadre et boutons.
pub fn edit_bar_layout(viewport: Size) -> Result<(Rect, [BarButton; 3])> {
    // la fenêtre du hub arrondit sa disposition au pixel (UseLayoutRounding) : tailles arrondies comme WPF
    let (tw, th) = measure(edit_caption(), &text_style(13.0, Color::WHITE, 1.0)).map(|(w, h)| (w.round(), h.round()))?;
    let labels = [("Annuler", EditAction::Undo), ("Rétablir", EditAction::Redo), ("Terminer", EditAction::Done)];
    let mut widths = [0.0; 3];
    let mut bh: f64 = 0.0;
    for (i, (label, _)) in labels.iter().enumerate() {
        let (w, h) = measure(label, &text_style(13.0, Color::WHITE, 1.0)).map(|(w, h)| (w.round(), h.round()))?;
        widths[i] = w + 24.0; // Padding 12,5
        bh = bh.max(h + 10.0);
    }
    let content_h = bh.max(th);
    // Border : épaisseur 1, padding (10,6,6,6) ; texte : marge (4,0,14,0) ; boutons : marge gauche 4
    let content_w = 4.0 + tw + 14.0 + widths.iter().map(|w| w + 4.0).sum::<f64>();
    let frame = rect(0.0, 16.0, 1.0 + 10.0 + content_w + 6.0 + 1.0, 1.0 + 6.0 + content_h + 6.0 + 1.0);
    let frame = Rect { x: ((viewport.width - frame.width) / 2.0).round(), ..frame };
    let mut x = frame.x + 11.0 + 4.0 + tw + 14.0;
    let y = (frame.y + 7.0 + (content_h - bh) / 2.0).round();
    let mut buttons = [(Rect::default(), EditAction::Undo, ""); 3];
    for (i, (label, action)) in labels.into_iter().enumerate() {
        x += 4.0;
        buttons[i] = (rect(x, y, widths[i], bh), action, label);
        x += widths[i];
    }
    Ok((frame, buttons))
}

/// Barre « Mode édition ». `enabled` : Annuler et Rétablir désactivés sans historique (opacité 0,4) ; `hover` : bouton survolé.
pub fn draw_edit_bar(gpu: &Gpu, viewport: Size, opacity: f64, enabled: [bool; 2], hover: Option<EditAction>) -> Result<()> {
    if opacity <= 0.0 {
        return Ok(());
    }
    let (frame, buttons) = edit_bar_layout(viewport)?;
    let dc = &gpu.dc;
    // SAFETY: dessin pendant BeginDraw, dans un calque d'opacité refermé à la fin.
    unsafe {
        let params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: D2D_RECT_F { left: f32::MIN, top: f32::MIN, right: f32::MAX, bottom: f32::MAX },
            geometricMask: std::mem::ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: windows_numerics::Matrix3x2::identity(),
            opacity: opacity as f32,
            opacityBrush: std::mem::ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        dc.PushLayer(&params, None);
        let inner = rect(frame.x + 0.5, frame.y + 0.5, frame.width - 1.0, frame.height - 1.0);
        dc.FillRoundedRectangle(
            &rounded(rect(frame.x + 1.0, frame.y + 1.0, frame.width - 2.0, frame.height - 2.0), 13.5),
            &solid(dc, rgba(0xE0, 0x1E, 0x1D, 0x25))?,
        );
        dc.DrawRoundedRectangle(&rounded(inner, 14.0), &solid(dc, rgba(0x30, 0xFF, 0xFF, 0xFF))?, 1.0, None);
        let th = measure(edit_caption(), &text_style(13.0, Color::WHITE, 1.0))?.1.round();
        let content_h = buttons[0].0.height.max(th);
        draw_text(
            gpu,
            edit_caption(),
            &text_style(13.0, Color::WHITE, 0.85),
            frame.x + 15.0,
            (frame.y + 7.0 + (content_h - th) / 2.0).round(),
            None,
        )?;
        for (r, action, label) in buttons {
            let primary = action == EditAction::Done;
            let on = hover == Some(action);
            let active = match action {
                EditAction::Undo => enabled[0],
                EditAction::Redo => enabled[1],
                EditAction::Done => true,
            };
            let bg = if primary {
                Some(if on { rgba(255, 255, 255, 255) } else { rgba(255, 0xE6, 0xE6, 0xE6) })
            } else if on && active {
                Some(rgba(255, 0x24, 0x24, 0x2A))
            } else {
                None
            };
            let fade = if active { 1.0 } else { 0.4 };
            if let Some(bg) = bg {
                let b = solid(dc, bg)?;
                b.SetOpacity(fade);
                dc.FillRoundedRectangle(&rounded(r, 7.0), &b);
            }
            let fg = if primary {
                Color::rgb(0x11, 0x11, 0x11)
            } else if on && active {
                Color::WHITE
            } else {
                Color::rgb(0xAA, 0xAA, 0xAA)
            };
            let (w, h) = measure(label, &text_style(13.0, fg, 1.0)).map(|(w, h)| (w.round(), h.round()))?;
            let (tx, ty) = ((r.x + (r.width - w) / 2.0).round(), (r.y + (r.height - h) / 2.0).round());
            draw_text(gpu, label, &text_style(13.0, fg, fade as f64), tx, ty, None)?;
        }
        dc.PopLayer();
    }
    Ok(())
}

/// Bouton de la barre des tâches (`TaskbarButton`) : Border de 24 en (4,4) dans 32 × 32, bleu, coins 7,
/// contour blanc translucide de 1,5 (fond à l'intérieur du contour, contour centré à 0,75 du bord).
pub fn draw_taskbar_button(gpu: &Gpu) -> Result<()> {
    // SAFETY: dessin pendant BeginDraw.
    unsafe {
        gpu.dc.FillRoundedRectangle(&rounded(rect(5.5, 5.5, 21.0, 21.0), 6.25), &solid(&gpu.dc, rgba(255, 0x3F, 0xA9, 0xF5))?);
        gpu.dc.DrawRoundedRectangle(&rounded(rect(4.75, 4.75, 22.5, 22.5), 7.0), &solid(&gpu.dc, rgba(0x99, 0xFF, 0xFF, 0xFF))?, 1.5, None);
    }
    Ok(())
}

/// Infobulle de `Dark.xaml` (fond #18181C, bord #26262C, coins 7, marges 8,5, texte 12) posée sous le pointeur
/// comme le placement « Mouse » de WPF, et gardée dans l'écran.
pub fn draw_tooltip(gpu: &Gpu, viewport: Size, at: hub_core::primitives::Point, text: &str) -> Result<()> {
    let style = text_style(12.0, Color::rgb(0xE6, 0xE6, 0xE6), 1.0);
    let (w, h) = measure(text, &style)?;
    let (bw, bh) = ((w + 16.0 + 2.0).ceil(), (h + 10.0 + 2.0).ceil());
    let x = at.x.min(viewport.width - bw).max(0.0).round();
    let below = at.y + 20.0; // sous la flèche de la souris
    let y = if below + bh > viewport.height { at.y - bh } else { below }.max(0.0).round();
    let dc = &gpu.dc;
    // SAFETY: dessin pendant BeginDraw.
    unsafe {
        dc.FillRoundedRectangle(&rounded(rect(x, y, bw, bh), 7.0), &solid(dc, rgba(255, 0x18, 0x18, 0x1C))?);
        dc.DrawRoundedRectangle(
            &rounded(rect(x + 0.5, y + 0.5, bw - 1.0, bh - 1.0), 6.5),
            &solid(dc, rgba(255, 0x26, 0x26, 0x2C))?,
            1.0,
            None,
        );
    }
    draw_text(gpu, text, &style, x + 9.0, y + 6.0, None)
}
