//! Boîtes de dialogue sombres (`DarkDialog` dans `Dialogs.cs`, styles de `Dark.xaml`) : cadre arrondi, titre, bouton ✕,
//! champ de recherche, liste avec icônes, barre de défilement. Police « Segoe UI » 13 (pas celle du hub).
//! Les dimensions suivent la disposition WPF (marges, rembourrages, hauteur de ligne de la police).

use crate::glass::{rgba, rounded, solid};
use crate::gpu::Gpu;
use crate::text::{draw_text, measure, TextStyle};
use hub_core::color::Color;
use hub_core::primitives::{rect, Point, Rect, Size};
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

pub const FONT: &[&str] = &["Segoe UI"];
pub const BG: Color = Color::rgb(0x18, 0x18, 0x1C);
pub const BORDER: Color = Color::rgb(0x26, 0x26, 0x2C);
pub const TEXT: Color = Color::rgb(0xE6, 0xE6, 0xE6);
pub const MUTED: Color = Color::rgb(0x88, 0x88, 0x88);
pub const HOVER: Color = Color::rgb(0x24, 0x24, 0x2A);
pub const SURFACE: Color = Color::rgb(0x20, 0x20, 0x26);
pub const THUMB: Color = Color::rgb(0x3A, 0x3A, 0x42);
pub const ICON: Color = Color::rgb(0xBB, 0xBB, 0xBB);

fn c(c: Color) -> D2D1_COLOR_F {
    rgba(c.a, c.r, c.g, c.b)
}

pub fn style(size: f64, weight: u16, color: Color) -> TextStyle<'static> {
    TextStyle { fonts: FONT, size, weight, italic: false, underline: false, color, opacity: 1.0 }
}

/// Hauteur d'une ligne de texte (TextBlock d'une ligne en WPF).
pub fn line_height(size: f64) -> f64 {
    measure("Ag", &style(size, 400, TEXT)).map_or(size * 1.33, |(_, h)| h)
}

/// Bordure 1, coins 12 ; en-tête : marge (16,10,10,6), titre semi-gras 14, bouton ✕ de 26 (icône 12, rembourrage 7).
pub const HEADER_BOTTOM: f64 = 1.0 + 10.0 + 26.0 + 6.0;
/// Corps : marge (16,4,16,16).
pub const BODY_X: f64 = 1.0 + 16.0;
pub const BODY_TOP: f64 = HEADER_BOTTOM + 4.0;

pub fn close_button(size: Size) -> Rect {
    rect(size.width - 1.0 - 10.0 - 26.0, 11.0, 26.0, 26.0)
}

/// Zone de l'en-tête qui sert à déplacer la fenêtre.
pub fn header(size: Size) -> Rect {
    rect(0.0, 0.0, size.width, HEADER_BOTTOM)
}

pub fn draw_frame(gpu: &Gpu, size: Size, title: &str, close_hover: bool) -> Result<()> {
    let dc = &gpu.dc;
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe {
        dc.FillRoundedRectangle(&rounded(rect(1.0, 1.0, size.width - 2.0, size.height - 2.0), 11.5), &solid(dc, c(BG))?);
        dc.DrawRoundedRectangle(&rounded(rect(0.5, 0.5, size.width - 1.0, size.height - 1.0), 12.0), &solid(dc, c(BORDER))?, 1.0, None);
        let b = close_button(size);
        if close_hover {
            dc.FillRoundedRectangle(&rounded(b, 7.0), &solid(dc, c(HOVER))?);
        }
    }
    let lh = line_height(14.0);
    draw_text(gpu, title, &style(14.0, 600, TEXT), 17.0, 11.0 + (26.0 - lh) / 2.0, Some(size.width - 17.0 - 47.0))?;
    let b = close_button(size);
    crate::icons::draw_icon(gpu, "close", b.x + 7.0, b.y + 7.0, 12.0, Some(MUTED))
}

/// Champ de texte (`TextBox` de Dark.xaml) : fond, coins 7. Mesuré sur la référence WPF : le rembourrage (8,6) du style
/// s'applique deux fois (bordure du modèle et zone de texte), plus 2 px de marge du texte ; le texte d'aide
/// (« Rechercher… », un TextBlock posé par-dessus avec une marge de 10) est centré verticalement.
pub fn text_box_height() -> f64 {
    12.0 + line_height(13.0) + 12.0
}

pub fn draw_text_box(gpu: &Gpu, r: Rect, text: &str, hint: &str, caret: Option<usize>) -> Result<()> {
    draw_edit_box(gpu, r, text, hint, 8.0, &EditView { caret, ..Default::default() })
}

/// Champ avec un rembourrage gauche différent (le champ « #RRGGBB » des couleurs : 6).
pub fn draw_text_box_padded(gpu: &Gpu, r: Rect, text: &str, hint: &str, caret: Option<usize>, pad_left: f64) -> Result<()> {
    draw_edit_box(gpu, r, text, hint, pad_left, &EditView { caret, ..Default::default() })
}

/// Affichage d'un champ en cours d'édition : curseur visible (position en caractères), sélection, défilement.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EditView {
    pub caret: Option<usize>,
    pub selection: Option<(usize, usize)>,
    pub scroll: (f64, f64),
}

/// Coin haut gauche du texte (rembourrage 8,6 du style et marge interne du TextBox WPF).
fn edit_origin(r: Rect, pad_left: f64) -> (f64, f64) {
    (r.x + 2.0 * pad_left + 2.0, r.y + 12.0)
}

/// Zone où le texte est visible (le reste est coupé et défile).
fn edit_inner(r: Rect, pad_left: f64) -> Rect {
    let (x, y) = edit_origin(r, pad_left);
    rect(x, y, (r.right() - 10.0 - x).max(1.0), (r.bottom() - 12.0 - y).max(line_height(13.0)))
}

fn utf16_at(text: &str, chars: usize) -> u32 {
    text.chars().take(chars).map(char::len_utf16).sum::<usize>() as u32
}

fn chars_at(text: &str, utf16: u32) -> usize {
    let mut n = 0u32;
    for (i, c) in text.chars().enumerate() {
        if n >= utf16 {
            return i;
        }
        n += c.len_utf16() as u32;
    }
    text.chars().count()
}

fn edit_layout(text: &str) -> Result<windows::Win32::Graphics::DirectWrite::IDWriteTextLayout> {
    crate::text::layout(text, &style(13.0, 400, TEXT), None)
}

/// Place du curseur (x, y, hauteur) dans le texte, sans défilement.
fn caret_at(text: &str, i: usize) -> Result<(f64, f64, f64)> {
    let l = edit_layout(text)?;
    let (mut x, mut y) = (0f32, 0f32);
    let mut m = windows::Win32::Graphics::DirectWrite::DWRITE_HIT_TEST_METRICS::default();
    // SAFETY: lecture de la mise en page créée ci-dessus.
    unsafe { l.HitTestTextPosition(utf16_at(text, i), false, &mut x, &mut y, &mut m)? };
    Ok((x as f64, y as f64, m.height as f64))
}

/// Caractère sous un point (clic dans le champ).
pub fn edit_hit(r: Rect, text: &str, p: Point, scroll: (f64, f64), pad_left: f64) -> Result<usize> {
    let (ox, oy) = edit_origin(r, pad_left);
    let l = edit_layout(text)?;
    let (mut trailing, mut inside) = (windows::core::BOOL::default(), windows::core::BOOL::default());
    let mut m = windows::Win32::Graphics::DirectWrite::DWRITE_HIT_TEST_METRICS::default();
    // SAFETY: lecture de la mise en page créée ci-dessus.
    unsafe { l.HitTestPoint((p.x - ox + scroll.0) as f32, (p.y - oy + scroll.1) as f32, &mut trailing, &mut inside, &mut m)? };
    let pos = m.textPosition + if trailing.as_bool() { m.length } else { 0 };
    Ok(chars_at(text, pos))
}

/// Défilement qui garde le curseur visible, en bougeant le moins possible depuis `prev`.
pub fn edit_scroll(r: Rect, text: &str, caret: usize, prev: (f64, f64), pad_left: f64) -> Result<(f64, f64)> {
    let inner = edit_inner(r, pad_left);
    let (x, y, h) = caret_at(text, caret)?;
    let (tw, th) = crate::text::measure_layout(&edit_layout(text)?)?;
    let mut s = prev;
    s.0 = s.0.min(x).max(x + 1.0 - inner.width).clamp(0.0, (tw + 1.0 - inner.width).max(0.0));
    s.1 = s.1.min(y).max(y + h - inner.height).clamp(0.0, (th - inner.height).max(0.0));
    Ok(s)
}

/// Champ de texte (`TextBox` de Dark.xaml) : fond, texte coupé à l'intérieur, sélection #55FFFFFF, curseur.
pub fn draw_edit_box(gpu: &Gpu, r: Rect, text: &str, hint: &str, pad_left: f64, v: &EditView) -> Result<()> {
    let dc = &gpu.dc;
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe { dc.FillRoundedRectangle(&rounded(r, 7.0), &solid(dc, c(SURFACE))?) };
    if text.is_empty() {
        let lh = line_height(13.0);
        draw_text(gpu, hint, &style(13.0, 400, MUTED), r.x + 10.0, r.y + (r.height - lh) / 2.0, Some(r.width - 20.0))?;
    }
    draw_edit_content(gpu, r, text, pad_left, v)
}

pub(crate) fn draw_edit_content(gpu: &Gpu, r: Rect, text: &str, pad_left: f64, v: &EditView) -> Result<()> {
    let dc = &gpu.dc;
    let (ox, oy) = edit_origin(r, pad_left);
    let (x, y) = (ox - v.scroll.0, oy - v.scroll.1);
    // le texte peut déborder à gauche du rembourrage (défilement) : on coupe au fond du champ
    let clip = rect(r.x + pad_left, r.y + 6.0, r.width - pad_left - 8.0, r.height - 12.0);
    // SAFETY: découpe retirée à la fin.
    unsafe { dc.PushAxisAlignedClip(&crate::glass::rf(clip), windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED) };
    let drawn = (|| -> Result<()> {
        let l = edit_layout(text)?;
        if let Some((s, e)) = v.selection {
            let (start, len) = (utf16_at(text, s), utf16_at(text, e) - utf16_at(text, s));
            let mut count = 0u32;
            // SAFETY: lecture de la mise en page ; tampon dimensionné par le premier appel.
            unsafe {
                let _ = l.HitTestTextRange(start, len, x as f32, y as f32, None, &mut count);
                let mut rects = vec![windows::Win32::Graphics::DirectWrite::DWRITE_HIT_TEST_METRICS::default(); count as usize];
                l.HitTestTextRange(start, len, x as f32, y as f32, Some(&mut rects), &mut count)?;
                let brush = solid(dc, rgba(0x55, 255, 255, 255))?;
                for m in &rects[..count as usize] {
                    // une fin de ligne sélectionnée montre un petit bout, comme WPF
                    let w = if m.width < 1.0 { 4.0 } else { m.width as f64 };
                    dc.FillRectangle(&crate::glass::rf(rect(m.left as f64, m.top as f64, w, m.height as f64)), &brush);
                }
            }
        }
        if !text.is_empty() {
            crate::text::draw_layout(gpu, &l, &style(13.0, 400, TEXT), x, y)?;
        }
        if let Some(i) = v.caret {
            let (cx, cy, h) = caret_at(text, i)?;
            let h = if h > 0.0 { h } else { line_height(13.0) };
            // SAFETY: dessin pendant BeginDraw de l'appelant.
            unsafe { dc.FillRectangle(&crate::glass::rf(rect((x + cx).round(), y + cy, 1.0, h)), &solid(dc, c(TEXT))?) };
        }
        Ok(())
    })();
    // SAFETY: découpe posée ci-dessus.
    unsafe { dc.PopAxisAlignedClip() };
    drawn
}

/// Liste (`ListBox`) : rembourrage de 1 (modèle WPF par défaut), lignes à rembourrage (10,7) et coins 7, survol en gris ;
/// défilement par lignes entières (défilement logique de WPF) ; barre de 6 px à droite si tout ne tient pas.
pub struct List<'a> {
    /// cadre extérieur de la liste
    pub rect: Rect,
    /// icône (nom) et libellé de chaque ligne
    pub rows: &'a [(&'a str, &'a str)],
    pub hover: Option<usize>,
    /// première ligne affichée
    pub scroll: usize,
}

impl List<'_> {
    pub fn row_height() -> f64 {
        7.0 + line_height(13.0).max(16.0) + 7.0
    }

    /// Hauteur occupée : toutes les lignes et le rembourrage, au plus `max`.
    pub fn height(rows: usize, max: f64) -> f64 {
        (rows as f64 * Self::row_height() + 2.0).min(max)
    }

    /// Zone des lignes (sans le rembourrage de 1).
    pub fn inner(&self) -> Rect {
        rect(self.rect.x + 1.0, self.rect.y + 1.0, self.rect.width - 2.0, self.rect.height - 2.0)
    }

    /// Lignes entièrement visibles.
    pub fn visible(&self) -> usize {
        (self.inner().height / Self::row_height()).floor() as usize
    }

    pub fn scrolls(&self) -> bool {
        self.rows.len() as f64 * Self::row_height() > self.inner().height + 0.5
    }

    pub fn max_scroll(&self) -> usize {
        self.rows.len().saturating_sub(self.visible())
    }

    /// Ligne sous la souris.
    pub fn row_at(&self, p: Point) -> Option<usize> {
        let r = self.inner();
        let width = r.width - if self.scrolls() { 6.0 } else { 0.0 };
        if !rect(r.x, r.y, width, r.height).contains(p) {
            return None;
        }
        let i = self.scroll + ((p.y - r.y) / Self::row_height()) as usize;
        (i < self.rows.len()).then_some(i)
    }

    pub fn draw(&self, gpu: &Gpu) -> Result<()> {
        let dc = &gpu.dc;
        let rh = Self::row_height();
        let scrolls = self.scrolls();
        let inner = self.inner();
        let width = inner.width - if scrolls { 6.0 } else { 0.0 };
        let lh = line_height(13.0);
        // SAFETY: dessin pendant BeginDraw de l'appelant, dans une découpe refermée à la fin.
        unsafe {
            dc.PushAxisAlignedClip(&crate::glass::rf(inner), windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let content = lh.max(16.0);
        for (k, (icon, label)) in self.rows.iter().enumerate().skip(self.scroll) {
            let y = inner.y + (k - self.scroll) as f64 * rh;
            if y >= inner.bottom() {
                break;
            }
            let row = rect(inner.x, y, width, rh);
            if self.hover == Some(k) {
                // SAFETY: dessin pendant BeginDraw de l'appelant.
                unsafe {
                    dc.FillRoundedRectangle(&rounded(row, 7.0), &solid(dc, c(HOVER))?);
                }
            }
            crate::icons::draw_icon(gpu, icon, row.x + 10.0, y + 7.0 + (content - 16.0) / 2.0, 16.0, Some(ICON))?;
            draw_text(gpu, label, &style(13.0, 400, TEXT), row.x + 38.0, y + 7.0 + (content - lh) / 2.0, Some(width - 48.0))?;
        }
        if scrolls {
            // piste : marge (1,2), pouce de 4 px, coins 2, taille proportionnelle aux lignes visibles
            let track = rect(inner.right() - 6.0 + 1.0, inner.y + 2.0, 4.0, inner.height - 4.0);
            let (n, v) = (self.rows.len() as f64, self.visible() as f64);
            let thumb_h = (track.height * v / n).max(4.0);
            let max = self.max_scroll().max(1) as f64;
            let thumb_y = track.y + (track.height - thumb_h) * self.scroll as f64 / max;
            // SAFETY: dessin pendant BeginDraw de l'appelant.
            unsafe {
                dc.FillRoundedRectangle(&rounded(rect(track.x, thumb_y, 4.0, thumb_h), 2.0), &solid(dc, c(THUMB))?);
            }
        }
        // SAFETY: referme la découpe ouverte plus haut.
        unsafe {
            dc.PopAxisAlignedClip();
        }
        Ok(())
    }
}

/// Sélecteur « Ajouter » (`WidgetPicker`) : champ de recherche puis liste de 268 de large, 380 de haut au plus.
pub struct Picker<'a> {
    pub query: &'a str,
    pub caret: Option<usize>,
    pub rows: &'a [(&'a str, &'a str)],
    pub hover: Option<usize>,
    pub scroll: usize,
    pub close_hover: bool,
}

pub const PICKER_LIST_WIDTH: f64 = 268.0;
pub const PICKER_LIST_MAX: f64 = 380.0;

impl Picker<'_> {
    pub fn search_rect() -> Rect {
        rect(BODY_X, BODY_TOP, PICKER_LIST_WIDTH, text_box_height())
    }

    pub fn list(&self) -> List<'_> {
        let top = BODY_TOP + text_box_height() + 8.0;
        List {
            rect: rect(BODY_X, top, PICKER_LIST_WIDTH, List::height(self.rows.len(), PICKER_LIST_MAX)),
            rows: self.rows,
            hover: self.hover,
            scroll: self.scroll,
        }
    }

    /// Taille de la fenêtre (SizeToContent, largeur minimale 300).
    pub fn size(&self) -> Size {
        let l = self.list();
        Size { width: (BODY_X + PICKER_LIST_WIDTH + 16.0 + 1.0).max(300.0), height: (l.rect.bottom() + 16.0 + 1.0).ceil() }
    }

    pub fn draw(&self, gpu: &Gpu) -> Result<()> {
        let size = self.size();
        draw_frame(gpu, size, "Ajouter", self.close_hover)?;
        draw_text_box(gpu, Self::search_rect(), self.query, "Rechercher…", self.caret)?;
        self.list().draw(gpu)
    }
}

pub const DANGER: Color = Color::rgb(0xE5, 0x73, 0x73);

/// Menu du clic droit (`ContextMenu` / `MenuItem` de Dark.xaml) : cadre 1, coins 9, rembourrage 4, 170 de large au moins ;
/// lignes à rembourrage (10,7), coins 6, survol en gris ; la dernière entrée peut être « dangereuse » (rouge).
pub struct Menu<'a> {
    /// libellé, entrée dangereuse
    pub items: &'a [(&'a str, bool)],
    pub hover: Option<usize>,
}

impl Menu<'_> {
    fn row_height() -> f64 {
        7.0 + line_height(13.0) + 7.0
    }

    pub fn size(&self) -> Size {
        let text = self.items.iter().map(|(t, _)| measure(t, &style(13.0, 400, TEXT)).map_or(0.0, |m| m.0)).fold(0.0, f64::max);
        Size {
            width: (1.0 + 4.0 + 10.0 + text + 10.0 + 4.0 + 1.0).max(170.0),
            height: (10.0 + self.items.len() as f64 * Self::row_height()).ceil(),
        }
    }

    pub fn item_at(&self, p: Point) -> Option<usize> {
        let s = self.size();
        if p.x < 5.0 || p.x > s.width - 5.0 || p.y < 5.0 {
            return None;
        }
        let i = ((p.y - 5.0) / Self::row_height()) as usize;
        (i < self.items.len()).then_some(i)
    }

    pub fn draw(&self, gpu: &Gpu) -> Result<()> {
        let s = self.size();
        let dc = &gpu.dc;
        let rh = Self::row_height();
        // SAFETY: dessin pendant BeginDraw de l'appelant.
        unsafe {
            dc.FillRoundedRectangle(&rounded(rect(1.0, 1.0, s.width - 2.0, s.height - 2.0), 8.5), &solid(dc, c(BG))?);
            dc.DrawRoundedRectangle(&rounded(rect(0.5, 0.5, s.width - 1.0, s.height - 1.0), 9.0), &solid(dc, c(BORDER))?, 1.0, None);
        }
        for (i, (label, danger)) in self.items.iter().enumerate() {
            let row = rect(5.0, 5.0 + i as f64 * rh, s.width - 10.0, rh);
            if self.hover == Some(i) {
                // SAFETY: dessin pendant BeginDraw de l'appelant.
                unsafe {
                    dc.FillRoundedRectangle(&rounded(row, 6.0), &solid(dc, c(HOVER))?);
                }
            }
            draw_text(gpu, label, &style(13.0, 400, if *danger { DANGER } else { TEXT }), row.x + 10.0, row.y + 7.0, None)?;
        }
        Ok(())
    }
}

/// Liste déroulante ouverte (`ComboBox` : Popup de Dark.xaml) : cadre 1, coins 9, rembourrage 4, au moins la largeur
/// de la liste ; lignes à rembourrage (9,6), coins 6 ; la valeur choisie en semi-gras sur fond gris, survol en gris.
pub struct Dropdown<'a> {
    pub items: &'a [String],
    pub selected: usize,
    pub hover: Option<usize>,
    pub min_width: f64,
    /// première ligne affichée (liste de plus de 300 de haut : on fait défiler, comme le ScrollViewer de WPF)
    pub scroll: usize,
}

impl Dropdown<'_> {
    fn row_height() -> f64 {
        6.0 + line_height(13.0) + 6.0
    }

    /// Lignes visibles d'un coup.
    pub fn visible(&self) -> usize {
        ((300.0 - 10.0) / Self::row_height()).floor().max(1.0) as usize
    }

    pub fn max_scroll(&self) -> usize {
        self.items.len().saturating_sub(self.visible())
    }

    pub fn size(&self) -> Size {
        // largeur : les lignes visibles seulement (une longue liste de polices ne mesure pas tout)
        let shown = self.items.iter().skip(self.scroll).take(self.visible());
        let text = shown.map(|t| measure(t, &style(13.0, 600, TEXT)).map_or(0.0, |m| m.0)).fold(0.0, f64::max);
        let w = (1.0 + 4.0 + 9.0 + text + 9.0 + 4.0 + 1.0).max(self.min_width);
        Size { width: w.ceil(), height: (10.0 + self.items.len() as f64 * Self::row_height()).min(300.0).ceil() }
    }

    pub fn item_at(&self, p: Point) -> Option<usize> {
        let s = self.size();
        if p.x < 5.0 || p.x > s.width - 5.0 || p.y < 5.0 {
            return None;
        }
        let i = self.scroll + ((p.y - 5.0) / Self::row_height()) as usize;
        (i < self.items.len() && p.y < self.size().height - 5.0).then_some(i)
    }

    pub fn draw(&self, gpu: &Gpu) -> Result<()> {
        let s = self.size();
        let dc = &gpu.dc;
        let rh = Self::row_height();
        // SAFETY: découpe aux lignes de la liste, refermée plus bas.
        unsafe {
            dc.PushAxisAlignedClip(
                &crate::glass::rf(rect(0.0, 0.0, s.width, s.height)),
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED,
            );
        }
        // SAFETY: dessin pendant BeginDraw de l'appelant.
        if crate::smoked::active() {
            crate::navigation::fill(gpu, rect(0., 0., s.width, s.height), 11., [255, 33, 36, 41])?;
            crate::smoked::control_panel(gpu, rect(0., 0., s.width, s.height), 11.)?;
        } else {
            unsafe {
                dc.FillRoundedRectangle(&rounded(rect(1.0, 1.0, s.width - 2.0, s.height - 2.0), 8.5), &solid(dc, c(BG))?);
                dc.DrawRoundedRectangle(&rounded(rect(0.5, 0.5, s.width - 1.0, s.height - 1.0), 9.0), &solid(dc, c(BORDER))?, 1.0, None);
            }
        }
        for (i, label) in self.items.iter().enumerate().skip(self.scroll).take(self.visible() + 1) {
            let row = rect(5.0, 5.0 + (i - self.scroll) as f64 * rh, s.width - 10.0, rh);
            if crate::smoked::active() && (self.hover == Some(i) || i == self.selected) {
                crate::smoked::control_panel(gpu, row, 8.)?;
            } else if self.hover == Some(i) || i == self.selected {
                // SAFETY: dessin pendant BeginDraw de l'appelant.
                unsafe {
                    dc.FillRoundedRectangle(&rounded(row, 6.0), &solid(dc, c(HOVER))?);
                }
            }
            let weight = if i == self.selected { 600 } else { 400 };
            draw_text(gpu, label, &style(13.0, weight, TEXT), row.x + 9.0, row.y + 6.0, None)?;
        }
        // SAFETY: referme la découpe ouverte plus haut.
        unsafe {
            dc.PopAxisAlignedClip();
        }
        Ok(())
    }
}
