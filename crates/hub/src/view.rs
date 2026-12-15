//! Dessin de la fenêtre du hub (`HubWindow` / `WidgetHost`) : fond flouté, cartes, boutons ronds en haut à droite.
//! Chaque carte est dessinée une fois à l'ouverture (comme le DrawingGroup gardé par WPF), puis seulement déplacée,
//! agrandie et fondue pendant les animations.

use hub_core::catalog;
use hub_core::geometry::{clamp_widget, to_viewport};
use hub_core::motion::stagger;
use hub_core::primitives::{rect, Rect, Size, Vector};
use hub_core::theme::{GlassTheme, HEADER_SIZE};
use hub_core::HubLayout;
use hub_render::glass::{draw_card, draw_plain_card, Backdrop, Card};
use hub_render::text::{draw_text, TextStyle};
use hub_render::Gpu;
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows_numerics::Vector2;

/// Place autour de la carte dans sa bitmap : ombres du verre (~17) et ombre portée des cartes simples (~30).
pub const MARGIN: f64 = 32.0;

pub struct CardView {
    pub bitmap: ID2D1Bitmap1,
    pub rect: Rect,
    pub delay: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Edit,
    Add,
    Templates,
    Settings,
    Close,
}

/// Boutons ronds de 40, en haut à droite, 6 d'écart, marge 16 (`HubWindow` : `tools`).
pub fn buttons(viewport: Size) -> [(Rect, Button, &'static str); 5] {
    let start = viewport.width - 16.0 - 5.0 * 46.0;
    let b = |i: usize| rect(start + 6.0 + i as f64 * 46.0, 16.0, 40.0, 40.0);
    [
        (b(0), Button::Edit, "move"),
        (b(1), Button::Add, "plus"),
        (b(2), Button::Templates, "layout"),
        (b(3), Button::Settings, "gear"),
        (b(4), Button::Close, "close"),
    ]
}

pub fn card_rects(layout: &HubLayout, viewport: Size) -> Vec<(usize, Rect)> {
    layout
        .widgets
        .iter()
        .enumerate()
        .filter(|(_, w)| catalog::find(&w.kind).is_some()) // type inconnu : ignoré à l'affichage, gardé dans le profil
        .map(|(i, w)| {
            let mut w = w.clone();
            clamp_widget(&mut w);
            (i, to_viewport(&w, viewport))
        })
        .collect()
}

pub fn build_cards(
    gpu: &Gpu,
    layout: &HubLayout,
    viewport: Size,
    scale: f32,
    backdrop: Option<&Backdrop>,
    theme: &GlassTheme,
) -> Result<Vec<CardView>> {
    let placed = card_rects(layout, viewport);
    let delays = stagger(&placed.iter().map(|(_, r)| *r).collect::<Vec<_>>());
    let mut cards = Vec::with_capacity(placed.len());
    for ((index, r), delay) in placed.into_iter().zip(delays) {
        let w = &layout.widgets[index];
        let size = |v: f64| ((v + 2.0 * MARGIN) * scale as f64).ceil() as u32;
        let bitmap = gpu.render_bitmap(size(r.width), size(r.height), scale, |_| {
            let bounds = rect(MARGIN, MARGIN, r.width, r.height);
            if w.style.liquid_glass.unwrap_or(true) {
                draw_card(
                    gpu,
                    &Card {
                        bounds,
                        style: &w.style,
                        theme,
                        backdrop,
                        sample: rect(r.x / viewport.width, r.y / viewport.height, r.width / viewport.width, r.height / viewport.height),
                        advanced: layout.settings.advanced_graphics,
                        pointer: Default::default(),
                        highlight: 0.0,
                    },
                )?;
            } else {
                draw_plain_card(gpu, bounds, &w.style)?;
            }
            // shortcut: contenu des widgets porté en phase 5 ; d'ici là le nom du widget (version d'essai seulement)
            let name = catalog::find(&w.kind).map_or("", |t| t.name);
            let style = TextStyle {
                fonts: hub_core::theme::FONT,
                size: HEADER_SIZE,
                weight: 600,
                italic: false,
                underline: false,
                color: hub_core::color::Color::WHITE,
                opacity: 0.55,
            };
            draw_text(gpu, name, &style, MARGIN + 16.0, MARGIN + 16.0, Some(r.width - 32.0))
        })?;
        cards.push(CardView { bitmap, rect: r, delay });
    }
    Ok(cards)
}

/// Une carte à l'écran : position, zoom autour de son centre, décalage vertical, opacité.
pub fn draw_card_view(dc: &ID2D1DeviceContext, c: &CardView, scale: f64, offset: Vector, opacity: f64) {
    if opacity <= 0.0 {
        return;
    }
    let m = MARGIN as f32;
    let (cx, cy) = ((c.rect.x + c.rect.width / 2.0 + offset.x) as f32, (c.rect.y + c.rect.height / 2.0 + offset.y) as f32);
    let (hw, hh) = ((c.rect.width as f32 / 2.0 + m) * scale as f32, (c.rect.height as f32 / 2.0 + m) * scale as f32);
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe {
        dc.DrawBitmap(
            &c.bitmap,
            Some(&D2D_RECT_F { left: cx - hw, top: cy - hh, right: cx + hw, bottom: cy + hh }),
            opacity as f32,
            D2D1_INTERPOLATION_MODE_LINEAR,
            None,
            None,
        );
    }
}

/// Bouton rond (`RoundTemplate`) : disque blanc à 20 % (0x33) et icône de 16.
pub fn draw_buttons(gpu: &Gpu, viewport: Size) -> Result<()> {
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe {
        let fill = gpu.dc.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0x33 as f32 / 255.0 }, None)?;
        for (r, _, icon) in buttons(viewport) {
            let center = Vector2 { X: (r.x + 20.0) as f32, Y: (r.y + 20.0) as f32 };
            gpu.dc.FillEllipse(&D2D1_ELLIPSE { point: center, radiusX: 20.0, radiusY: 20.0 }, &fill);
            hub_render::icons::draw_icon(gpu, icon, r.x + 12.0, r.y + 12.0, 16.0, None)?;
        }
    }
    Ok(())
}
