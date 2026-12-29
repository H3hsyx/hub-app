//! Petit moteur de formulaires pour les boîtes de dialogue (la partie de WPF dont elles se servent) :
//! piles verticales / horizontales avec marges et alignements, textes (avec retour à la ligne), étiquettes, curseurs,
//! cases à cocher, listes déroulantes, champs de texte, boutons, et zones dessinées par l'appelant.
//! Règles de disposition de WPF : un élément de largeur fixe plus étroit que sa place est centré (alignement « Stretch »),
//! sauf alignement à gauche ou à droite demandé.

use crate::dialog::{line_height, style, HOVER, MUTED, SURFACE, TEXT, THUMB};
use crate::glass::{rgba, rounded, solid};
use crate::gpu::Gpu;
use crate::settings::accent;
use crate::smoked::{active, control_panel};
use crate::text::{draw_text, factory, measure, TextStyle};
use hub_core::color::Color;
use hub_core::primitives::{rect, Point, Rect};
use std::collections::HashMap;
use windows::core::{Result, HSTRING};
use windows::Win32::Graphics::DirectWrite::*;

pub const ON_ACCENT: Color = Color::rgb(0x11, 0x11, 0x11);
pub const FLAT_TEXT: Color = Color::rgb(0xAA, 0xAA, 0xAA);
pub const CHECK_BORDER: Color = Color::rgb(0x44, 0x44, 0x4C);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Thickness {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

pub const fn th(left: f64, top: f64, right: f64, bottom: f64) -> Thickness {
    Thickness { left, top, right, bottom }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Stretch,
    Left,
    Right,
}

#[derive(Clone, Debug)]
pub enum Kind {
    Stack {
        horizontal: bool,
        children: Vec<Node>,
        /// rangée : enfant qui prend la place restante (`DockPanel` : ceux d'après vont à droite)
        fill: Option<usize>,
    },
    /// bouton plat avec une icône (rembourrage autour)
    IconButton {
        icon: String,
        size: f64,
        color: Color,
        padding: f64,
    },
    Text {
        text: String,
        size: f64,
        weight: u16,
        color: Color,
        opacity: f64,
        wrap: bool,
    },
    Slider {
        min: f64,
        max: f64,
        value: f64,
    },
    Check {
        text: String,
        checked: bool,
    },
    Combo {
        items: Vec<String>,
        selected: usize,
    },
    TextBox {
        text: String,
        /// zone sur plusieurs lignes (`AcceptsReturn`) de cette hauteur
        area: Option<f64>,
        /// `PasswordBox` : texte masqué par des « ● »
        password: bool,
    },
    /// `ListBox` de cases à cocher (icône par ligne, dessinée par l'appelant), défilement par lignes entières
    CheckList {
        rows: Vec<String>,
        checked: Vec<bool>,
        height: f64,
        scroll: usize,
        hover: Option<usize>,
    },
    Button {
        text: String,
        primary: bool,
        padding: Thickness,
        enabled: bool,
    },
    /// zone dessinée par l'appelant (aperçus des modèles)
    Paint {
        height: f64,
    },
    /// onglets soulignés (TabControl de Dark.xaml) : en-tête, puis le contenu de l'onglet choisi (marge 16,14)
    Tabs {
        titles: Vec<String>,
        selected: usize,
        content: Box<Node>,
    },
    /// ligne « étiquette | réglage » (colonne d'étiquette de 110, étiquette grise centrée verticalement)
    Line {
        label: String,
        control: Box<Node>,
    },
    /// curseur suivi de sa valeur (44 de large, alignée à droite, grise)
    SliderValue {
        min: f64,
        max: f64,
        value: f64,
        unit: Unit,
    },
    /// pastilles de couleur (18, espacées de 5) puis champ « #RRGGBB » (80 de large)
    Colors {
        palette: Vec<&'static str>,
        hex: String,
    },
    /// filet de séparation (1 de haut, couleur des bordures)
    Rule,
    /// boutons à bascule de 32 × 28 (gras, italique, souligné, majuscules)
    Toggles {
        items: Vec<Toggle>,
    },
}

/// Bouton à bascule de l'onglet « Texte » : actif = fond clair, texte foncé ; sinon texte gris.
#[derive(Clone, Debug)]
pub struct Toggle {
    pub id: &'static str,
    pub label: &'static str,
    pub weight: u16,
    pub italic: bool,
    pub underline: bool,
    /// texte de 11 au lieu de 13 (« AA »)
    pub small: bool,
    pub on: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// 0-1 affiché en %
    Percent,
    /// valeur entière en px
    Px,
}

impl Unit {
    pub fn format(self, v: f64) -> String {
        match self {
            Unit::Percent => format!("{:.0} %", v * 100.0),
            Unit::Px => format!("{v:.0} px"),
        }
    }
}

/// Identifiants des pastilles de couleur (la 1re, la 2e…).
pub const DOTS: [&str; 7] = ["dot0", "dot1", "dot2", "dot3", "dot4", "dot5", "dot6"];

#[derive(Clone, Debug)]
pub struct Node {
    pub id: &'static str,
    pub kind: Kind,
    pub width: Option<f64>,
    pub margin: Thickness,
    pub align: Align,
}

impl Node {
    fn new(id: &'static str, kind: Kind) -> Self {
        Node { id, kind, width: None, margin: Thickness::default(), align: Align::Stretch }
    }
    pub fn width(mut self, w: f64) -> Self {
        self.width = Some(w);
        self
    }
    pub fn margin(mut self, m: Thickness) -> Self {
        self.margin = m;
        self
    }
    pub fn align(mut self, a: Align) -> Self {
        self.align = a;
        self
    }
}

pub fn vstack(children: Vec<Node>) -> Node {
    Node::new("", Kind::Stack { horizontal: false, children, fill: None })
}
pub fn hstack(children: Vec<Node>) -> Node {
    Node::new("", Kind::Stack { horizontal: true, children, fill: None })
}
/// Rangée dont l'enfant `fill` prend la place restante (`DockPanel`).
pub fn dock(children: Vec<Node>, fill: usize) -> Node {
    Node::new("", Kind::Stack { horizontal: true, children, fill: Some(fill) })
}
/// Bouton plat à icône (ex. la croix « Retirer » : icône 10 grise, rembourrage 6).
pub fn icon_button(id: &'static str, icon: &str, size: f64, color: Color, padding: f64) -> Node {
    Node::new(id, Kind::IconButton { icon: icon.into(), size, color, padding })
}
pub fn text(t: &str, size: f64, color: Color) -> Node {
    Node::new("", Kind::Text { text: t.into(), size, weight: 400, color, opacity: 1.0, wrap: false })
}
/// Texte qui revient à la ligne dans sa largeur fixe (`TextWrapping.Wrap`).
pub fn wrapped(t: &str, size: f64, color: Color, width: f64) -> Node {
    Node::new("", Kind::Text { text: t.into(), size, weight: 400, color, opacity: 1.0, wrap: true }).width(width)
}
pub fn with_opacity(mut n: Node, o: f64) -> Node {
    if let Kind::Text { opacity, .. } = &mut n.kind {
        *opacity = o;
    }
    n
}
pub fn semibold(mut n: Node) -> Node {
    if let Kind::Text { weight, .. } = &mut n.kind {
        *weight = 600;
    }
    n
}
/// Étiquette grise au-dessus d'un réglage (`DarkDialog.Label`).
pub fn label(t: &str) -> Node {
    text(t, 13.0, MUTED).margin(th(0.0, 10.0, 0.0, 4.0))
}
pub fn slider(id: &'static str, min: f64, max: f64, value: f64) -> Node {
    Node::new(id, Kind::Slider { min, max, value })
}
pub fn check(id: &'static str, t: &str, checked: bool) -> Node {
    Node::new(id, Kind::Check { text: t.into(), checked })
}
pub fn combo(id: &'static str, items: &[&str], selected: usize) -> Node {
    Node::new(id, Kind::Combo { items: items.iter().map(|s| s.to_string()).collect(), selected })
}
pub fn text_box(id: &'static str, t: &str) -> Node {
    Node::new(id, Kind::TextBox { text: t.into(), area: None, password: false })
}
/// Zone de texte sur plusieurs lignes, sans retour automatique, de hauteur fixe.
pub fn text_area(id: &'static str, t: &str, height: f64) -> Node {
    Node::new(id, Kind::TextBox { text: t.into(), area: Some(height), password: false })
}
/// Liste de cases à cocher de hauteur fixe (`ListBox` d'éléments `CheckBox`).
pub fn check_list(id: &'static str, rows: Vec<String>, checked: Vec<bool>, width: f64, height: f64) -> Node {
    Node::new(id, Kind::CheckList { rows, checked, height, scroll: 0, hover: None }).width(width)
}

/// Ligne d'une liste de cases : rembourrage (10,7), case 16, marge 8, icône 24, marge 8, texte.
pub fn check_row_height() -> f64 {
    7.0 + line_height(13.0).max(24.0) + 7.0
}

/// Lignes visibles, défilement maximal, barre de défilement affichée.
pub fn check_list_metrics(rows: usize, r: Rect) -> (usize, usize, bool) {
    let inner = r.height - 2.0;
    let visible = (inner / check_row_height()).floor() as usize;
    (visible, rows.saturating_sub(visible), rows as f64 * check_row_height() > inner + 0.5)
}

/// Ligne sous un point (dans le cadre `r` de la liste).
pub fn check_list_row(rows: usize, scroll: usize, r: Rect, p: Point) -> Option<usize> {
    let (_, _, scrolls) = check_list_metrics(rows, r);
    let inner = rect(r.x + 1.0, r.y + 1.0, r.width - 2.0 - if scrolls { 6.0 } else { 0.0 }, r.height - 2.0);
    if !inner.contains(p) {
        return None;
    }
    let i = scroll + ((p.y - inner.y) / check_row_height()) as usize;
    (i < rows).then_some(i)
}

/// Champ de mot de passe (`PasswordBox` : mêmes marges que le champ de texte, caractères masqués).
pub fn password_box(id: &'static str, t: &str) -> Node {
    Node::new(id, Kind::TextBox { text: t.into(), area: None, password: true })
}
/// Bouton plat de Dark.xaml (rembourrage 14,7 par défaut) ; `primary` : bouton clair.
pub fn button(id: &'static str, t: &str, primary: bool) -> Node {
    Node::new(id, Kind::Button { text: t.into(), primary, padding: th(14.0, 7.0, 14.0, 7.0), enabled: true })
}
pub fn padded(mut n: Node, p: Thickness) -> Node {
    if let Kind::Button { padding, .. } = &mut n.kind {
        *padding = p;
    }
    n
}
pub fn disabled(mut n: Node) -> Node {
    if let Kind::Button { enabled, .. } = &mut n.kind {
        *enabled = false;
    }
    n
}
pub fn tabs(titles: &[&str], selected: usize, content: Node) -> Node {
    Node::new("tabs", Kind::Tabs { titles: titles.iter().map(|t| t.to_string()).collect(), selected, content: Box::new(content) })
}
pub fn line(l: &str, control: Node) -> Node {
    Node::new("", Kind::Line { label: l.into(), control: Box::new(control) }).margin(th(0.0, 0.0, 0.0, 10.0))
}
pub fn slider_value(id: &'static str, min: f64, max: f64, value: f64, unit: Unit) -> Node {
    Node::new(id, Kind::SliderValue { min, max, value: value.clamp(min, max), unit })
}
/// Choix de couleur ; `id` est celui du champ « #RRGGBB ».
pub fn colors(id: &'static str, palette: &[&'static str], hex: &str) -> Node {
    Node::new(id, Kind::Colors { palette: palette.to_vec(), hex: hex.into() })
}

pub fn rule() -> Node {
    Node::new("", Kind::Rule).margin(th(0.0, 4.0, 0.0, 8.0))
}
pub fn toggles(items: Vec<Toggle>) -> Node {
    Node::new("", Kind::Toggles { items })
}

pub fn paint(id: &'static str, width: f64, height: f64) -> Node {
    Node::new(id, Kind::Paint { height }).width(width)
}

/// « Annuler » et le bouton principal en bas à droite (`DarkDialog.AddButtons`).
pub fn ok_cancel(cancel: &str, ok: &str) -> Node {
    hstack(vec![button("cancel", cancel, false).margin(th(0.0, 0.0, 8.0, 0.0)), button("ok", ok, true)])
        .align(Align::Right)
        .margin(th(0.0, 16.0, 0.0, 0.0))
}

/// En-tête des onglets : texte entre deux rembourrages de 8, soulignement de 2, filet de 1.
pub fn tab_header_height() -> f64 {
    8.0 + line_height(13.0) + 8.0 + 2.0 + 1.0
}

fn text_style(size: f64, weight: u16, color: Color) -> TextStyle<'static> {
    TextStyle { weight, ..style(size, 400, color) }
}

/// Mesure d'un texte qui revient à la ligne dans `width`.
fn wrapped_layout(t: &str, s: &TextStyle, width: f64) -> Result<IDWriteTextLayout> {
    let f = factory()?;
    let wide: Vec<u16> = t.encode_utf16().collect();
    // SAFETY: objets DirectWrite créés ici.
    unsafe {
        let format = f.CreateTextFormat(
            &HSTRING::from(crate::text::resolve_family(s.fonts)?),
            None,
            DWRITE_FONT_WEIGHT(s.weight as i32),
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            s.size as f32,
            &HSTRING::from("fr-fr"),
        )?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
        f.CreateTextLayout(&wide, &format, width as f32, 1.0e6)
    }
}

/// Place de chaque élément interactif ou dessiné, après disposition.
#[derive(Default, Debug, Clone)]
pub struct Arranged {
    pub rects: Vec<(&'static str, Rect)>,
}

impl Arranged {
    pub fn get(&self, id: &str) -> Option<Rect> {
        self.rects.iter().find(|(i, _)| *i == id).map(|(_, r)| *r)
    }
    /// Élément interactif sous le point, le plus profond d'abord.
    pub fn hit(&self, p: Point) -> Option<&'static str> {
        self.rects.iter().rev().find(|(id, r)| !id.is_empty() && r.contains(p)).map(|(id, _)| *id)
    }
}

/// Taille voulue (marges comprises) dans une place de largeur `avail`.
pub fn measure_node(n: &Node, avail: f64) -> Result<(f64, f64)> {
    let m = n.margin;
    let inner = n.width.unwrap_or(avail - m.left - m.right).max(0.0);
    let (w, h) = match &n.kind {
        Kind::Stack { horizontal: false, children, .. } => {
            let mut h: f64 = 0.0;
            let mut w: f64 = 0.0;
            for c in children {
                let (cw, ch) = measure_node(c, inner)?;
                h += ch;
                w = w.max(cw);
            }
            (n.width.unwrap_or(w), h)
        }
        Kind::Stack { horizontal: true, children, fill } => {
            let mut w: f64 = 0.0;
            let mut h: f64 = 0.0;
            for (k, c) in children.iter().enumerate() {
                let (cw, ch) = measure_node(c, if Some(k) == *fill { inner } else { f64::INFINITY })?;
                if Some(k) != *fill {
                    w += cw;
                }
                h = h.max(ch);
            }
            (n.width.unwrap_or(if fill.is_some() { inner } else { w }), h)
        }
        Kind::IconButton { size, padding, .. } => (size + 2.0 * padding, size + 2.0 * padding),
        Kind::Text { text, size, weight, wrap, .. } => {
            if *wrap {
                let layout = wrapped_layout(text, &text_style(*size, *weight, TEXT), inner)?;
                let mut metrics = DWRITE_TEXT_METRICS::default();
                // SAFETY: lecture des mesures de la mise en page.
                unsafe { layout.GetMetrics(&mut metrics)? };
                (inner, metrics.height as f64)
            } else {
                let (tw, thh) = measure(text, &text_style(*size, *weight, TEXT))?;
                (n.width.unwrap_or(tw), thh)
            }
        }
        Kind::Slider { .. } => (n.width.unwrap_or(inner), 18.0),
        Kind::Check { text, .. } if text.is_empty() => (24.0, 16.0), // case seule : pas de ligne de texte
        Kind::Check { text, .. } => {
            let (tw, thh) = measure(text, &text_style(13.0, 400, TEXT))?;
            (16.0 + 8.0 + tw, thh.max(16.0))
        }
        Kind::Combo { .. } => (n.width.unwrap_or(inner), 6.0 + line_height(13.0) + 6.0),
        Kind::TextBox { area, .. } => (n.width.unwrap_or(inner), area.unwrap_or_else(crate::dialog::text_box_height)),
        Kind::Button { text, padding, .. } => {
            let (tw, thh) = measure(text, &text_style(13.0, 400, TEXT))?;
            (n.width.unwrap_or(padding.left + tw + padding.right), padding.top + thh + padding.bottom)
        }
        Kind::Paint { height } => (n.width.unwrap_or(inner), *height),
        Kind::CheckList { height, .. } => (n.width.unwrap_or(inner), *height),
        Kind::Tabs { content, .. } => {
            let (_, ch) = measure_node(content, inner - 32.0)?;
            (n.width.unwrap_or(inner), tab_header_height() + 14.0 + ch + 14.0)
        }
        Kind::Line { control, .. } => {
            let (_, ch) = measure_node(control, inner - 110.0)?;
            (inner, ch.max(line_height(13.0)))
        }
        Kind::SliderValue { .. } => (inner, 18.0),
        Kind::Rule => (inner, 1.0),
        Kind::Toggles { items } => (items.len() as f64 * 36.0, 28.0),
        Kind::Colors { .. } => (inner, crate::dialog::text_box_height()),
    };
    Ok((w + m.left + m.right, h + m.top + m.bottom))
}

/// Dispose `n` dans la place (x, y, largeur `slot`) et note la place de chaque élément.
pub fn arrange(n: &Node, x: f64, y: f64, slot: f64, out: &mut Arranged) -> Result<Rect> {
    let m = n.margin;
    let (dw, dh) = measure_node(n, slot)?;
    let own_w = dw - m.left - m.right;
    let room = slot - m.left - m.right;
    // largeur fixe ou contenu plus étroit que la place : centré (Stretch), à gauche ou à droite
    let width = if n.width.is_none() && n.align == Align::Stretch && !matches!(n.kind, Kind::Check { .. } | Kind::Button { .. }) {
        room
    } else {
        own_w
    };
    let left = match n.align {
        Align::Left => x + m.left,
        Align::Right => x + m.left + (room - width),
        Align::Stretch if matches!(n.kind, Kind::Check { .. } | Kind::Button { .. }) && n.width.is_none() => x + m.left, // contenu à gauche
        Align::Stretch => x + m.left + ((room - width) / 2.0).max(0.0),
    };
    let r = rect(left, y + m.top, width, dh - m.top - m.bottom);
    out.rects.push((n.id, r));
    match &n.kind {
        Kind::Stack { horizontal: false, children, .. } => {
            let mut cy = r.y;
            for c in children {
                let cr = arrange(c, r.x, cy, r.width, out)?;
                cy = cr.bottom() + c.margin.bottom;
            }
        }
        Kind::Stack { horizontal: true, children, fill } => {
            let widths: Vec<f64> = children.iter().map(|c| measure_node(c, f64::INFINITY).map(|m| m.0)).collect::<Result<_>>()?;
            let others: f64 = widths.iter().enumerate().filter(|(k, _)| Some(*k) != *fill).map(|(_, w)| w).sum();
            let mut cx = r.x;
            for (k, c) in children.iter().enumerate() {
                let cw = if Some(k) == *fill { (r.width - others).max(0.0) } else { widths[k] };
                arrange(c, cx, r.y, cw, out)?;
                cx += cw;
            }
        }
        Kind::Tabs { content, .. } => {
            arrange(content, r.x + 16.0, r.y + tab_header_height() + 14.0, r.width - 32.0, out)?;
        }
        Kind::Line { control, .. } => {
            let (_, ch) = measure_node(control, r.width - 110.0)?;
            arrange(control, r.x + 110.0, r.y + (r.height - ch) / 2.0, r.width - 110.0, out)?;
        }
        Kind::Colors { palette, .. } => {
            let h = r.height;
            for (i, _) in palette.iter().enumerate() {
                out.rects.push((DOTS[i], rect(r.x + i as f64 * 23.0, r.y + (h - 18.0) / 2.0, 18.0, 18.0)));
            }
        }
        Kind::Toggles { items } => {
            for (i, t) in items.iter().enumerate() {
                out.rects.push((t.id, rect(r.x + i as f64 * 36.0, r.y, 32.0, 28.0)));
            }
        }
        _ => {}
    }
    Ok(r)
}

/// État d'affichage : élément survolé, élément qui a le clavier, barre de saisie visible, valeurs modifiées.
#[derive(Default, Debug, Clone)]
pub struct UiState {
    pub hover: Option<&'static str>,
    pub focus: Option<&'static str>,
    pub caret: Option<usize>,
    /// sélection et défilement du champ qui a le focus
    pub selection: Option<(usize, usize)>,
    pub scroll: (f64, f64),
}

/// Dessine l'arbre déjà disposé (même ordre que `arrange`).
pub fn draw(gpu: &Gpu, n: &Node, at: &Arranged, state: &UiState, paint: &mut dyn FnMut(&str, usize, Rect) -> Result<()>) -> Result<()> {
    let mut i = 0;
    draw_node(gpu, n, at, state, paint, &mut i)
}

fn draw_node(
    gpu: &Gpu,
    n: &Node,
    at: &Arranged,
    state: &UiState,
    paint: &mut dyn FnMut(&str, usize, Rect) -> Result<()>,
    i: &mut usize,
) -> Result<()> {
    let r = at.rects[*i].1;
    *i += 1;
    let dc = &gpu.dc;
    let hover = state.hover == Some(n.id) && !n.id.is_empty();
    match &n.kind {
        Kind::Stack { children, .. } => {
            // largeur imposée (StackPanel Width=…) : WPF coupe ce qui dépasse à droite
            let clip = n.width.is_some();
            if clip {
                // SAFETY: dessin pendant BeginDraw ; retiré ci-dessous.
                unsafe {
                    dc.PushAxisAlignedClip(
                        &crate::glass::rf(rect(r.x, r.y - 1e4, r.width, r.height + 2e4)),
                        windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED,
                    )
                };
            }
            let drawn = children.iter().try_for_each(|c| draw_node(gpu, c, at, state, paint, i));
            if clip {
                // SAFETY: retire la découpe posée ci-dessus.
                unsafe { dc.PopAxisAlignedClip() };
            }
            drawn?;
        }
        Kind::Text { text, size, weight, color, opacity, wrap } => {
            let adjusted = if active() && color.r < 165 { Color::rgb(192, 198, 206) } else { *color };
            let color = &adjusted;
            let s = TextStyle { opacity: *opacity, ..text_style(*size, *weight, *color) };
            if *wrap {
                let layout = wrapped_layout(text, &s, r.width)?;
                // SAFETY: dessin pendant BeginDraw.
                unsafe {
                    let brush = solid(dc, rgba(color.a, color.r, color.g, color.b))?;
                    brush.SetOpacity(*opacity as f32);
                    dc.SetTextAntialiasMode(windows::Win32::Graphics::Direct2D::D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                    dc.DrawTextLayout(
                        crate::glass::v2(r.x, r.y),
                        &layout,
                        &brush,
                        windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                }
            } else {
                draw_text(gpu, text, &s, r.x, r.y, None)?;
            }
        }
        Kind::Slider { min, max, value } => draw_slider(gpu, r, *min, *max, *value)?,
        Kind::Check { text, checked } => {
            let lh = measure(text, &text_style(13.0, 400, TEXT))?.1;
            let h = lh.max(16.0);
            let b = rect(r.x, r.y + (h - 16.0) / 2.0, 16.0, 16.0);
            // SAFETY: dessin pendant BeginDraw.
            unsafe {
                let (bg, border) = if active() && *checked {
                    (accent(), accent())
                } else if active() {
                    (SURFACE, if hover { TEXT } else { FLAT_TEXT })
                } else if *checked {
                    (TEXT, TEXT)
                } else {
                    (SURFACE, CHECK_BORDER)
                };
                dc.FillRoundedRectangle(&rounded(rect(b.x + 1.0, b.y + 1.0, 14.0, 14.0), 3.5), &solid(dc, c(bg))?);
                dc.DrawRoundedRectangle(&rounded(rect(b.x + 0.5, b.y + 0.5, 15.0, 15.0), 4.0), &solid(dc, c(border))?, 1.0, None);
            }
            if *checked {
                stroke(gpu, b.x + 1.0, b.y + 1.0, "M3,8 L6.5,11.5 L13,4.5", 2.0, ON_ACCENT)?;
            }
            draw_text(gpu, text, &text_style(13.0, 400, TEXT), r.x + 24.0, r.y + (h - lh) / 2.0, None)?;
        }
        Kind::Combo { items, selected } => {
            // SAFETY: dessin pendant BeginDraw.
            unsafe {
                if active() {
                    control_panel(gpu, r, 10.)?;
                    if hover {
                        crate::navigation::fill(gpu, r, 10., [18, 255, 255, 255])?;
                    }
                } else {
                    dc.FillRoundedRectangle(&rounded(r, 7.0), &solid(dc, c(if hover { HOVER } else { SURFACE }))?);
                }
            }
            stroke(gpu, r.right() - 10.0 - 8.0, r.y + (r.height - 4.0) / 2.0, "M0,0 L4,4 L8,0", 1.5, if active() { TEXT } else { MUTED })?;
            if let Some(t) = items.get(*selected) {
                draw_text(gpu, t, &text_style(13.0, 400, TEXT), r.x + 9.0, r.y + 6.0, Some(r.width - 37.0))?;
            }
        }
        Kind::TextBox { text, password, .. } => {
            let masked;
            let text = if *password {
                masked = mask(text);
                &masked
            } else {
                text
            };
            let view = if state.focus == Some(n.id) {
                crate::dialog::EditView { caret: state.caret, selection: state.selection, scroll: state.scroll }
            } else {
                Default::default()
            };
            if active() {
                crate::settings::input(gpu, r, state.focus == Some(n.id))?;
                crate::dialog::draw_edit_content(gpu, r, text, 8., &view)?;
            } else {
                crate::dialog::draw_edit_box(gpu, r, text, "", 8.0, &view)?;
            }
        }
        Kind::Button { text, primary, padding, enabled } => {
            let on = hover && *enabled;
            if active() {
                crate::settings::button_surface(gpu, r, *primary, on)?;
                let st = TextStyle {
                    opacity: if *enabled { 1. } else { 0.4 },
                    ..text_style(13., if *primary { 600 } else { 400 }, if *primary { ON_ACCENT } else { Color::WHITE })
                };
                let (w, h) = measure(text, &st)?;
                draw_text(gpu, text, &st, r.x + (r.width - w) / 2., r.y + (r.height - h) / 2., None)?;
                return Ok(());
            }
            let bg = if *primary { Some(if on { Color::WHITE } else { TEXT }) } else { on.then_some(HOVER) };
            let fade = if *enabled { 1.0 } else { 0.4 };
            if let Some(bg) = bg {
                // SAFETY: dessin pendant BeginDraw.
                unsafe {
                    let b = solid(dc, c(bg))?;
                    b.SetOpacity(fade as f32);
                    dc.FillRoundedRectangle(&rounded(r, 7.0), &b);
                }
            }
            let fg = if *primary {
                ON_ACCENT
            } else if on {
                Color::WHITE
            } else {
                FLAT_TEXT
            };
            let s = TextStyle { opacity: fade, ..text_style(13.0, 400, fg) };
            draw_text(gpu, text, &s, r.x + padding.left, r.y + padding.top, None)?;
        }
        Kind::Paint { .. } => paint(n.id, 0, r)?,
        Kind::IconButton { icon, size, color, padding } => {
            if hover {
                // SAFETY: dessin pendant BeginDraw.
                unsafe { dc.FillRoundedRectangle(&rounded(r, 7.0), &solid(dc, c(HOVER))?) };
            }
            crate::icons::draw_icon(gpu, icon, r.x + padding, r.y + padding, *size, Some(*color))?;
        }
        Kind::CheckList { rows, checked, scroll, hover, .. } => {
            let (visible, max, scrolls) = check_list_metrics(rows.len(), r);
            let inner = rect(r.x + 1.0, r.y + 1.0, r.width - 2.0, r.height - 2.0);
            let width = inner.width - if scrolls { 6.0 } else { 0.0 };
            let (rh, lh) = (check_row_height(), line_height(13.0));
            // SAFETY: découpe retirée à la fin.
            unsafe { dc.PushAxisAlignedClip(&crate::glass::rf(inner), windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED) };
            let drawn = (|| -> Result<()> {
                for k in (*scroll..rows.len()).take(visible + 1) {
                    let y = inner.y + (k - scroll) as f64 * rh;
                    let row = rect(inner.x, y, width, rh);
                    if *hover == Some(k) {
                        // SAFETY: dessin pendant BeginDraw.
                        unsafe { dc.FillRoundedRectangle(&rounded(row, 7.0), &solid(dc, c(HOVER))?) };
                    }
                    let content = lh.max(24.0);
                    let b = rect(row.x + 10.0, y + 7.0 + (content - 16.0) / 2.0, 16.0, 16.0);
                    let on = checked.get(k).copied().unwrap_or(false);
                    // SAFETY: dessin pendant BeginDraw.
                    unsafe {
                        let (bg, border) = if on { (TEXT, TEXT) } else { (SURFACE, CHECK_BORDER) };
                        dc.FillRoundedRectangle(&rounded(rect(b.x + 1.0, b.y + 1.0, 14.0, 14.0), 3.5), &solid(dc, c(bg))?);
                        dc.DrawRoundedRectangle(&rounded(rect(b.x + 0.5, b.y + 0.5, 15.0, 15.0), 4.0), &solid(dc, c(border))?, 1.0, None);
                    }
                    if on {
                        stroke(gpu, b.x + 1.0, b.y + 1.0, "M3,8 L6.5,11.5 L13,4.5", 2.0, ON_ACCENT)?;
                    }
                    paint(n.id, k, rect(row.x + 34.0, y + 7.0 + (content - 24.0) / 2.0, 24.0, 24.0))?;
                    draw_text(
                        gpu,
                        &rows[k],
                        &text_style(13.0, 400, TEXT),
                        row.x + 66.0,
                        y + 7.0 + (content - lh) / 2.0,
                        Some(width - 76.0),
                    )?;
                }
                if scrolls {
                    let track = rect(inner.right() - 6.0 + 1.0, inner.y + 2.0, 4.0, inner.height - 4.0);
                    let thumb_h = (track.height * visible as f64 / rows.len() as f64).max(4.0);
                    let thumb_y = track.y + (track.height - thumb_h) * *scroll as f64 / max.max(1) as f64;
                    // SAFETY: dessin pendant BeginDraw.
                    unsafe {
                        dc.FillRoundedRectangle(&rounded(rect(track.x, thumb_y, 4.0, thumb_h), 2.0), &solid(dc, c(crate::dialog::THUMB))?)
                    };
                }
                Ok(())
            })();
            // SAFETY: découpe posée ci-dessus.
            unsafe { dc.PopAxisAlignedClip() };
            drawn?;
        }
        Kind::Tabs { titles, selected, content } => {
            if active() {
                return draw_node(gpu, content, at, state, paint, i);
            }
            let header = tab_header_height();
            // SAFETY: dessin pendant BeginDraw.
            unsafe {
                dc.FillRectangle(&crate::glass::rf(rect(r.x, r.y + header - 1.0, r.width, 1.0)), &solid(dc, c(crate::dialog::BORDER))?);
            }
            let mut x = r.x + 16.0;
            for (k, t) in titles.iter().enumerate() {
                let on = k == *selected;
                let (tw, _) = measure(t, &text_style(13.0, 400, TEXT))?;
                let color = if on { Color::WHITE } else { Color::rgb(0x77, 0x77, 0x77) };
                draw_text(gpu, t, &text_style(13.0, 400, color), x, r.y + 8.0, None)?;
                if on {
                    // SAFETY: dessin pendant BeginDraw.
                    unsafe {
                        dc.FillRectangle(&crate::glass::rf(rect(x, r.y + header - 3.0, tw, 2.0)), &solid(dc, c(TEXT))?);
                    }
                }
                x += tw + 18.0;
            }
            draw_node(gpu, content, at, state, paint, i)?;
        }
        Kind::Line { label, control } => {
            let lh = line_height(13.0);
            if active() {
                crate::navigation::fill(gpu, rect(r.x, r.bottom() + n.margin.bottom.max(2.) - 1., r.width, 1.), 0., [28, 255, 255, 255])?;
                draw_text(gpu, label, &text_style(13., 400, Color::WHITE), r.x, r.y + (r.height - lh) / 2., Some(110.))?;
            } else {
                draw_text(gpu, label, &text_style(13.0, 400, MUTED), r.x, r.y + (r.height - lh) / 2.0, Some(110.0))?;
            }
            draw_node(gpu, control, at, state, paint, i)?;
        }
        Kind::SliderValue { min, max, value, unit } => {
            draw_slider(gpu, rect(r.x, r.y, r.width - if n.id == "offset" { 64. } else { 44. }, 18.0), *min, *max, *value)?;
            let t = unit.format(*value);
            let (tw, lh) = measure(&t, &text_style(13.0, 400, MUTED))?;
            draw_text(gpu, &t, &text_style(13.0, 400, if active() { TEXT } else { MUTED }), r.right() - tw, r.y + (18.0 - lh) / 2.0, None)?;
        }
        Kind::Colors { palette, hex } => {
            for p in palette {
                let d = at.rects[*i].1;
                *i += 1;
                let col = hub_core::color::parse_color(p).unwrap_or(Color::WHITE);
                // SAFETY: dessin pendant BeginDraw.
                unsafe {
                    let e = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                        point: crate::glass::v2(d.x + 9.0, d.y + 9.0),
                        radiusX: 9.0,
                        radiusY: 9.0,
                    };
                    dc.FillEllipse(&e, &solid(dc, c(col))?);
                    if p.eq_ignore_ascii_case(hex.trim()) {
                        // Border d'épaisseur 2 : anneau à l'intérieur du cercle
                        let radius = if active() { 11. } else { 8. };
                        let ring = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE { radiusX: radius, radiusY: radius, ..e };
                        dc.DrawEllipse(
                            &ring,
                            &solid(dc, c(if active() { accent() } else { TEXT }))?,
                            if active() { 1.5 } else { 2. },
                            None,
                        );
                    }
                }
            }
            let b = rect(r.x + palette.len() as f64 * 23.0 + 4.0, r.y, 80.0, r.height);
            let view = if state.focus == Some(n.id) {
                crate::dialog::EditView { caret: state.caret, selection: state.selection, scroll: (0.0, 0.0) }
            } else {
                Default::default()
            };
            if active() {
                crate::settings::input(gpu, b, state.focus == Some(n.id))?;
                crate::dialog::draw_edit_content(gpu, b, hex, 6., &view)?;
            } else {
                crate::dialog::draw_edit_box(gpu, b, hex, "", 6.0, &view)?;
            }
        }
        Kind::Rule => {
            // SAFETY: dessin pendant BeginDraw.
            unsafe {
                dc.FillRectangle(
                    &crate::glass::rf(r),
                    &solid(dc, if active() { rgba(35, 255, 255, 255) } else { c(crate::dialog::BORDER) })?,
                );
            }
        }
        Kind::Toggles { items } => {
            for t in items {
                let b = at.rects[*i].1;
                *i += 1;
                let fade = if state.hover == Some(t.id) { 0.8 } else { 1.0 };
                if active() {
                    control_panel(gpu, b, 8.)?;
                    if t.on {
                        crate::navigation::fill(gpu, b, 8., [73, 204, 205, 225])?;
                    }
                } else if t.on {
                    // SAFETY: dessin pendant BeginDraw.
                    unsafe {
                        let bg = solid(dc, c(TEXT))?;
                        bg.SetOpacity(fade as f32);
                        dc.FillRoundedRectangle(&rounded(b, 6.0), &bg);
                    }
                }
                let size = if t.small { 11.0 } else { 13.0 };
                let s = TextStyle {
                    weight: t.weight,
                    italic: t.italic,
                    underline: t.underline,
                    opacity: fade,
                    ..text_style(
                        size,
                        t.weight,
                        if active() {
                            Color::WHITE
                        } else if t.on {
                            ON_ACCENT
                        } else {
                            MUTED
                        },
                    )
                };
                let (tw, lh) = measure(t.label, &s)?;
                draw_text(gpu, t.label, &s, b.x + (b.width - tw) / 2.0, b.y + (b.height - lh) / 2.0, None)?;
            }
        }
    }
    Ok(())
}

fn draw_slider(gpu: &Gpu, r: Rect, min: f64, max: f64, value: f64) -> Result<()> {
    let dc = &gpu.dc;
    let cy = r.y + 9.0;
    let f = if max > min { ((value - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 };
    let thumb_x = r.x + f * (r.width - 12.0);
    // SAFETY: dessin pendant BeginDraw.
    unsafe {
        dc.FillRoundedRectangle(
            &rounded(rect(r.x, cy - 1.5, r.width, 3.0), 1.5),
            &solid(dc, c(if active() { Color::rgb(89, 93, 100) } else { THUMB }))?,
        );
        if thumb_x > r.x {
            dc.FillRoundedRectangle(
                &rounded(rect(r.x, cy - 1.5, thumb_x - r.x, 3.0), 1.5),
                &solid(dc, c(if active() { accent() } else { TEXT }))?,
            );
        }
        let e = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE { point: crate::glass::v2(thumb_x + 6.0, cy), radiusX: 6.0, radiusY: 6.0 };
        dc.FillEllipse(&e, &solid(dc, c(TEXT))?);
    }
    Ok(())
}

fn c(c: Color) -> windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
    rgba(c.a, c.r, c.g, c.b)
}

/// Trait d'un tracé non étiré (Path WPF), bouts plats.
pub fn stroke(gpu: &Gpu, x: f64, y: f64, path: &str, thickness: f32, color: Color) -> Result<()> {
    let Some(geom) = crate::icons::geometry(gpu, path)? else { return Ok(()) };
    // SAFETY: dessin pendant BeginDraw ; transformation remise ensuite.
    unsafe {
        let mut old = windows_numerics::Matrix3x2::default();
        gpu.dc.GetTransform(&mut old);
        gpu.dc.SetTransform(&(windows_numerics::Matrix3x2::translation(x as f32, y as f32) * old));
        gpu.dc.DrawGeometry(&geom, &solid(&gpu.dc, c(color))?, thickness, None);
        gpu.dc.SetTransform(&old);
    }
    Ok(())
}

/// Valeur d'un curseur à la position `x` (clic = la pastille y va directement : IsMoveToPointEnabled).
pub fn slider_value_at(r: Rect, min: f64, max: f64, x: f64) -> f64 {
    let f = ((x - r.x - 6.0) / (r.width - 12.0)).clamp(0.0, 1.0);
    min + f * (max - min)
}

/// Valeurs modifiables d'un formulaire, par identifiant.
#[derive(Default, Debug, Clone)]
pub struct Values(pub HashMap<&'static str, Value>);

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Num(f64),
    Bool(bool),
    Text(String),
    Choice(usize),
}

/// Remplace dans l'arbre les valeurs modifiées par l'utilisateur.
pub fn apply_values(n: &mut Node, v: &Values) {
    if let Some(val) = v.0.get(n.id) {
        match (&mut n.kind, val) {
            (Kind::Slider { value, .. }, Value::Num(x)) => *value = *x,
            (Kind::Check { checked, .. }, Value::Bool(b)) => *checked = *b,
            (Kind::Combo { selected, .. }, Value::Choice(i)) => *selected = *i,
            (Kind::TextBox { text, .. }, Value::Text(t)) => *text = t.clone(),
            (Kind::SliderValue { value, .. }, Value::Num(x)) => *value = *x,
            (Kind::Colors { hex, .. }, Value::Text(t)) => *hex = t.clone(),
            _ => {}
        }
    }
    match &mut n.kind {
        Kind::Stack { children, .. } => children.iter_mut().for_each(|c| apply_values(c, v)),
        Kind::Tabs { content, .. } | Kind::Line { control: content, .. } => apply_values(content, v),
        _ => {}
    }
}

/// Trouve un élément par identifiant.
pub fn find<'a>(n: &'a Node, id: &str) -> Option<&'a Node> {
    if n.id == id {
        return Some(n);
    }
    match &n.kind {
        Kind::Stack { children, .. } => children.iter().find_map(|c| find(c, id)),
        Kind::Tabs { content, .. } | Kind::Line { control: content, .. } => find(content, id),
        _ => None,
    }
}

pub fn surface_color() -> Color {
    SURFACE
}

/// Texte affiché par un `PasswordBox` : un « ● » par caractère.
pub fn mask(t: &str) -> String {
    "\u{25CF}".repeat(t.chars().count())
}
