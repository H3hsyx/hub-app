//! Dessin de la fenêtre du hub (`HubWindow` / `WidgetHost`) : fond flouté, cartes, boutons ronds en haut à droite.
//! Chaque carte est dessinée une fois (comme le DrawingGroup gardé par WPF), puis seulement transformée pendant les
//! animations ; le reflet sous la souris et les éléments du mode édition sont dessinés par-dessus.

use hub_core::catalog;
use hub_core::geometry::{clamp_widget, to_viewport};
use hub_core::motion::{stagger, Easing, Tween};
use hub_core::primitives::{rect, Point, Rect, Size, Vector};
use hub_core::theme::{GlassTheme, HEADER_SIZE};
use hub_core::{HubLayout, WidgetInstance, WidgetStyle};
use hub_render::chrome::{draw_grip, draw_outline, draw_remove_button};
use hub_render::glass::{draw_card, draw_highlight, draw_plain_card, Backdrop, Card};
use hub_render::text::{draw_text, TextStyle};
use hub_render::Gpu;
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows_numerics::{Matrix3x2, Vector2};

/// Place autour de la carte dans sa bitmap : ombres du verre (~17) et ombre portée des cartes simples (~30).
pub const MARGIN: f64 = 32.0;

/// Valeur animée qui repart toujours de la valeur affichée (animations interruptibles, comme WPF).
#[derive(Clone, Copy, Debug)]
pub struct Anim {
    base: f64,
    tween: Option<Tween>,
}

impl Anim {
    pub const fn new(v: f64) -> Self {
        Anim { base: v, tween: None }
    }
    pub fn value(&self, now: f64) -> f64 {
        self.tween.map_or(self.base, |t| t.value(now))
    }
    pub fn target(&self) -> f64 {
        self.base
    }
    /// Va vers `target` en `ms` (immédiat si `animate` est faux).
    pub fn to(&mut self, target: f64, ms: f64, easing: Easing, now: f64, animate: bool) {
        let from = self.value(now);
        self.base = target;
        self.tween = (animate && from != target).then(|| Tween::new(from, target, now, ms, easing));
    }
    /// Part de `from` pour revenir à la valeur actuelle (glissement depuis l'ancienne place).
    pub fn from(&mut self, from: f64, ms: f64, easing: Easing, now: f64, animate: bool) {
        self.tween = (animate && from != self.base).then(|| Tween::new(from, self.base, now, ms, easing));
    }
    /// Vrai tant que l'animation tourne ; l'efface quand elle est finie.
    pub fn active(&mut self, now: f64) -> bool {
        if self.tween.is_some_and(|t| t.finished(now)) {
            self.tween = None;
        }
        self.tween.is_some()
    }
}

pub struct CardView {
    pub id: String,
    pub bitmap: ID2D1Bitmap1,
    pub rect: Rect,
    pub delay: f64,
    pub style: WidgetStyle,
    pub glass: bool,
    pub scale: Anim,
    pub dx: Anim,
    pub dy: Anim,
    pub fade: Anim,
    pub highlight: Anim,
    pub pointer: Point,
    pub outline: Anim,
    pub grip: Anim,
    pub overlap: bool,
    pub removing: bool,
}

impl CardView {
    pub fn animating(&mut self, now: f64) -> bool {
        // pas de court-circuit : chaque animation finie est effacée
        [&mut self.scale, &mut self.dx, &mut self.dy, &mut self.fade, &mut self.highlight, &mut self.outline, &mut self.grip]
            .into_iter()
            .fold(false, |any, a| a.active(now) | any)
    }

    /// Zoom autour du centre, puis décalages (glissement, apparition, parallaxe) : `RenderTransform` du WidgetHost.
    pub fn transform(&self, now: f64, extra_scale: f64, offset: Vector) -> Matrix3x2 {
        let s = (self.scale.value(now) * extra_scale) as f32;
        let (cx, cy) = ((self.rect.x + self.rect.width / 2.0) as f32, (self.rect.y + self.rect.height / 2.0) as f32);
        Matrix3x2::translation(-cx, -cy)
            * Matrix3x2::scale(s, s)
            * Matrix3x2::translation(cx + (self.dx.value(now) + offset.x) as f32, cy + (self.dy.value(now) + offset.y) as f32)
    }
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

/// Rectangle d'une carte à l'écran (la carte est d'abord ramenée dans l'écran, comme `Place`).
pub fn place(w: &WidgetInstance, viewport: Size) -> Rect {
    let mut w = w.clone();
    clamp_widget(&mut w);
    to_viewport(&w, viewport)
}

pub fn card_rects(layout: &HubLayout, viewport: Size) -> Vec<(usize, Rect)> {
    layout
        .widgets
        .iter()
        .enumerate()
        .filter(|(_, w)| catalog::find(&w.kind).is_some()) // type inconnu : ignoré à l'affichage, gardé dans le profil
        .map(|(i, w)| (i, place(w, viewport)))
        .collect()
}

/// Ce dont le dessin d'une carte a besoin, commun à toutes les cartes.
pub struct Painter<'a> {
    pub gpu: &'a Gpu,
    pub viewport: Size,
    pub scale: f32,
    pub backdrop: Option<&'a Backdrop>,
    pub theme: &'a GlassTheme,
    pub advanced: bool,
}

impl Painter<'_> {
    /// Corps de la carte (verre ou carte simple) et son contenu, à la place `r` (le verre dépend de la place).
    pub fn render(&self, w: &WidgetInstance, r: Rect) -> Result<ID2D1Bitmap1> {
        let size = |v: f64| ((v + 2.0 * MARGIN) * self.scale as f64).ceil() as u32;
        let (vp, gpu) = (self.viewport, self.gpu);
        gpu.render_bitmap(size(r.width), size(r.height), self.scale, |_| {
            let bounds = rect(MARGIN, MARGIN, r.width, r.height);
            if w.style.liquid_glass.unwrap_or(true) {
                draw_card(
                    gpu,
                    &Card {
                        bounds,
                        style: &w.style,
                        theme: self.theme,
                        backdrop: self.backdrop,
                        sample: rect(r.x / vp.width, r.y / vp.height, r.width / vp.width, r.height / vp.height),
                        advanced: self.advanced,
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
        })
    }

    pub fn card(&self, w: &WidgetInstance, r: Rect, delay: f64) -> Result<CardView> {
        Ok(CardView {
            id: w.id.clone(),
            bitmap: self.render(w, r)?,
            rect: r,
            delay,
            style: w.style.clone(),
            glass: w.style.liquid_glass.unwrap_or(true),
            scale: Anim::new(1.0),
            dx: Anim::new(0.0),
            dy: Anim::new(0.0),
            fade: Anim::new(1.0),
            highlight: Anim::new(0.0),
            pointer: Point::default(),
            outline: Anim::new(0.0),
            grip: Anim::new(0.0),
            overlap: false,
            removing: false,
        })
    }

    pub fn cards(&self, layout: &HubLayout) -> Result<Vec<CardView>> {
        let placed = card_rects(layout, self.viewport);
        let delays = stagger(&placed.iter().map(|(_, r)| *r).collect::<Vec<_>>());
        placed.into_iter().zip(delays).map(|((i, r), delay)| self.card(&layout.widgets[i], r, delay)).collect()
    }

    /// Une carte à l'écran avec ses transformations, son reflet et, en mode édition, son contour, sa croix et sa poignée.
    pub fn draw(&self, c: &CardView, now: f64, appear: (f64, f64, f64), parallax: Vector, edit: bool) -> Result<()> {
        let (opacity, dy, sc) = appear;
        let opacity = opacity * c.fade.value(now);
        if opacity <= 0.0 {
            return Ok(());
        }
        let dc = &self.gpu.dc;
        let m = MARGIN as f32;
        // SAFETY: dessin pendant BeginDraw ; la transformation est remise à la fin.
        unsafe {
            dc.SetTransform(&c.transform(now, sc, Vector { x: parallax.x, y: parallax.y + dy }));
            let r = c.rect;
            dc.DrawBitmap(
                &c.bitmap,
                Some(&D2D_RECT_F { left: r.x as f32 - m, top: r.y as f32 - m, right: r.right() as f32 + m, bottom: r.bottom() as f32 + m }),
                opacity as f32,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
            if c.glass {
                draw_highlight(self.gpu, r, &c.style, self.theme, self.advanced, c.pointer, c.highlight.value(now) * opacity)?;
            }
            let radius = if c.glass { self.theme.corner_radius(&c.style) } else { c.style.corner_radius.max(0.0) };
            draw_outline(self.gpu, r, radius.min(r.width.min(r.height) / 2.0), c.overlap, c.outline.value(now) * opacity)?;
            draw_grip(self.gpu, r, c.grip.value(now) * opacity)?;
            if edit && !c.removing {
                draw_remove_button(self.gpu, r, opacity)?;
            }
            dc.SetTransform(&Matrix3x2::identity());
        }
        Ok(())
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
