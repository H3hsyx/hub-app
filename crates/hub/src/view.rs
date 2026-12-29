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
use windows_numerics::Matrix3x2;

/// Place autour de la carte dans sa bitmap : ombre portée du verre fumé (décalée de 14, floue de 28), des cartes simples (~30).
pub const MARGIN: f64 = 56.0;

/// Widgets dessinés avec le nouveau verre fumé.
pub fn smoked(kind: &str) -> bool {
    matches!(
        kind,
        "clock"
            | "weather"
            | "clockweather"
            | "pc"
            | "system"
            | "timer"
            | "calendar"
            | "notes"
            | "sites"
            | "apps"
            | "photos"
            | "reminders"
            | "world"
            | "battery"
            | "files"
            | "tapo"
            | "discord"
            | "twitch"
            | "youtube"
            | "launcher"
            | "notifications"
            | "music"
    ) || crate::spotify::is_spotify_card(kind)
}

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
    pub stretch_x: Anim,
    pub stretch_y: Anim,
    pub fade: Anim,
    pub highlight: Anim,
    pub pointer: Point,
    pub outline: Anim,
    pub grip: Anim,
    pub overlap: bool,
    pub removing: bool,
    /// type, options et styles de texte du widget (le contenu est dessiné à chaque image)
    pub kind: String,
    pub options: std::collections::BTreeMap<String, String>,
    pub text_styles: std::collections::BTreeMap<String, hub_core::TextStyle>,
    /// présentation (Smart Resize, avec hystérésis) et facteur du contenu sur petit écran
    pub shape: hub_core::shape::WidgetShape,
    pub content_scale: f64,
    base_scale: f64,
    /// état du widget Spotify
    pub spotify: Option<crate::spotify::CardState>,
}

use hub_render::compact::adaptive_scale;
impl CardView {
    /// Classe de taille recalculée pour la zone de contenu actuelle (garde la précédente autour des seuils).
    pub fn reshape(&mut self) {
        let area = hub_render::widgets::content_rect(self.rect, &self.kind, self.glass);
        self.content_scale = adaptive_scale(&self.kind, area, self.base_scale);
        let s = self.content_scale.max(0.01);
        self.shape = hub_core::shape::WidgetShape::of(area.width / s, area.height / s, Some(self.shape));
    }
}

impl CardView {
    pub fn animating(&mut self, now: f64) -> bool {
        // pas de court-circuit : chaque animation finie est effacée
        let content = self.spotify.as_mut().is_some_and(|s| s.animating(now));
        [
            &mut self.scale,
            &mut self.dx,
            &mut self.dy,
            &mut self.stretch_x,
            &mut self.stretch_y,
            &mut self.fade,
            &mut self.highlight,
            &mut self.outline,
            &mut self.grip,
        ]
        .into_iter()
        .fold(content, |any, a| a.active(now) | any)
    }

    /// Zoom autour du centre, puis décalages (glissement, apparition, parallaxe) : `RenderTransform` du WidgetHost.
    pub fn transform(&self, now: f64, extra_scale: f64, offset: Vector) -> Matrix3x2 {
        let s = (self.scale.value(now) * extra_scale) as f32;
        let (cx, cy) = ((self.rect.x + self.rect.width / 2.0) as f32, (self.rect.y + self.rect.height / 2.0) as f32);
        Matrix3x2::translation(-cx, -cy)
            * Matrix3x2::scale(s * self.stretch_x.value(now) as f32, s * self.stretch_y.value(now) as f32)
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

pub fn buttons(viewport: Size) -> [(Rect, Button, &'static str); 5] {
    let actions = [Button::Edit, Button::Add, Button::Templates, Button::Settings, Button::Close];
    std::array::from_fn(|i| (hub_render::navigation::tool(viewport, i), actions[i], hub_render::navigation::ICONS[i]))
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
    pub music: Option<&'a crate::spotify::Music>,
    pub youtube: Option<&'a crate::youtube::YouTube>,
    pub twitch: Option<&'a crate::twitch::Twitch>,
    pub apps: Option<&'a crate::apps::Apps>,
    pub live: Option<&'a std::collections::HashMap<String, Box<dyn crate::live::Live>>>,
    pub now: f64,
}

impl Painter<'_> {
    /// Corps de la carte (verre ou carte simple) et son contenu, à la place `r` (le verre dépend de la place).
    pub fn render(&self, w: &WidgetInstance, r: Rect) -> Result<ID2D1Bitmap1> {
        let size = |v: f64| ((v + 2.0 * MARGIN) * self.scale as f64).ceil() as u32;
        let (vp, gpu) = (self.viewport, self.gpu);
        gpu.render_bitmap(size(r.width), size(r.height), self.scale, |_| {
            let bounds = rect(MARGIN, MARGIN, r.width, r.height);
            if let Some(look) = hub_render::compact::custom(&w.kind, &w.options) {
                if matches!(w.kind.as_str(), "weather" | "clockweather") && look == 2 && self.live.is_some_and(|l| l.contains_key(&w.id)) {
                    return Ok(());
                }
                return hub_render::compact::surface(
                    gpu,
                    bounds,
                    &w.kind,
                    look,
                    self.backdrop,
                    rect(r.x / vp.width, r.y / vp.height, r.width / vp.width, r.height / vp.height),
                );
            }
            if w.style.liquid_glass.unwrap_or(true) {
                let card = Card {
                    bounds,
                    style: &w.style,
                    theme: self.theme,
                    backdrop: self.backdrop,
                    sample: rect(r.x / vp.width, r.y / vp.height, r.width / vp.width, r.height / vp.height),
                    advanced: self.advanced,
                    pointer: Default::default(),
                    highlight: 0.0,
                };
                if smoked(&w.kind) {
                    // Spotify : reflets localisés un peu plus présents (planche 06)
                    let sheen = if crate::spotify::is_spotify_card(&w.kind) { 1.2 } else { 1.0 };
                    return hub_render::smoked::draw_smoked_with(gpu, &card, sheen);
                }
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
            if crate::widgets::ported(&w.kind) {
                return Ok(()); // contenu vivant, dessiné à chaque image
            }
            // shortcut: widgets pas encore portés (phase 5) : leur nom en attendant (version d'essai seulement)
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
        let glass = w.style.liquid_glass.unwrap_or(true) || hub_render::compact::custom(&w.kind, &w.options).is_some();
        let base_scale = hub_core::geometry::content_scale(w, self.viewport);
        let area = hub_render::widgets::content_rect(r, &w.kind, glass);
        let content_scale = adaptive_scale(&w.kind, area, base_scale);
        let shape = hub_core::shape::WidgetShape::of(area.width / content_scale, area.height / content_scale, None);
        Ok(CardView {
            spotify: crate::spotify::CardState::new(&w.kind, &w.options, self.now),
            kind: w.kind.clone(),
            options: w.options.clone(),
            text_styles: w.text_styles.clone(),
            shape,
            content_scale,
            base_scale,
            id: w.id.clone(),
            bitmap: self.render(w, r)?,
            rect: r,
            delay,
            style: w.style.clone(),
            glass: w.style.liquid_glass.unwrap_or(true),
            scale: Anim::new(1.0),
            dx: Anim::new(0.0),
            dy: Anim::new(0.0),
            stretch_x: Anim::new(1.),
            stretch_y: Anim::new(1.),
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
    #[allow(clippy::too_many_arguments)] // état de la carte, de l'animation et de l'heure, tous nécessaires au dessin
    pub fn draw(
        &self,
        c: &CardView,
        now: f64,
        appear: (f64, f64, f64),
        parallax: Vector,
        edit: bool,
        t: &hub_core::clock::LocalTime,
    ) -> Result<()> {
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
            let glass = c.glass && hub_render::compact::custom(&c.kind, &c.options).is_none();
            if glass && smoked(&c.kind) {
                let card = Card {
                    bounds: r,
                    style: &c.style,
                    theme: self.theme,
                    backdrop: None,
                    sample: Rect::default(),
                    advanced: self.advanced,
                    pointer: c.pointer,
                    highlight: 0.0,
                };
                hub_render::smoked::draw_smoked_highlight(self.gpu, r, &card, c.pointer, c.highlight.value(now) * opacity)?;
            } else if glass {
                draw_highlight(self.gpu, r, &c.style, self.theme, self.advanced, c.pointer, c.highlight.value(now) * opacity)?;
            }
            // contenu vivant du widget, au-dessus du verre, fondu avec la carte
            let fading = opacity < 0.999;
            if fading {
                let params = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: D2D_RECT_F { left: f32::MIN, top: f32::MIN, right: f32::MAX, bottom: f32::MAX },
                    geometricMask: std::mem::ManuallyDrop::new(None),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: opacity as f32,
                    opacityBrush: std::mem::ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                };
                dc.PushLayer(&params, None);
            }
            let content = crate::widgets::draw(self, c, t, now);
            if fading {
                dc.PopLayer();
            }
            content?;
            let radius = if c.glass { self.theme.corner_radius(&c.style) } else { c.style.corner_radius.max(0.0) };
            draw_outline(self.gpu, r, radius.min(r.width.min(r.height) / 2.0), c.overlap, c.outline.value(now) * opacity)?;
            draw_grip(self.gpu, r, c.grip.value(now) * opacity)?;
            if edit && !c.removing {
                if hub_render::compact::pilot(&c.kind) {
                    hub_render::chrome::draw_minus(self.gpu, r, opacity)?;
                } else {
                    draw_remove_button(self.gpu, r, opacity)?;
                }
                hub_render::chrome::draw_settings(self.gpu, r)?;
            }
            dc.SetTransform(&Matrix3x2::identity());
        }
        Ok(())
    }
}
