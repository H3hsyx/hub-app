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
    draw_text_box_padded(gpu, r, text, hint, caret, 8.0)
}

/// Champ de texte avec un rembourrage gauche différent (le champ « #RRGGBB » des couleurs : 6).
pub fn draw_text_box_padded(gpu: &Gpu, r: Rect, text: &str, hint: &str, caret: Option<usize>, pad_left: f64) -> Result<()> {
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe {
        gpu.dc.FillRoundedRectangle(&rounded(r, 7.0), &solid(&gpu.dc, c(SURFACE))?);
    }
    let (x, y) = (r.x + 2.0 * pad_left + 2.0, r.y + 12.0);
    if text.is_empty() {
        let lh = line_height(13.0);
        draw_text(gpu, hint, &style(13.0, 400, MUTED), r.x + 10.0, r.y + (r.height - lh) / 2.0, Some(r.width - 20.0))?;
    }
    if !text.is_empty() {
        draw_text(gpu, text, &style(13.0, 400, TEXT), x, y, None)?;
    }
    if let Some(i) = caret {
        let before: String = text.chars().take(i).collect();
        let cx = x + if before.is_empty() { 0.0 } else { measure(&before, &style(13.0, 400, TEXT))?.0 };
        // SAFETY: dessin pendant BeginDraw de l'appelant.
        unsafe {
            gpu.dc.FillRectangle(&crate::glass::rf(rect(cx.round(), y, 1.0, line_height(13.0))), &solid(&gpu.dc, c(TEXT))?);
        }
    }
    Ok(())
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
}

impl Dropdown<'_> {
    fn row_height() -> f64 {
        6.0 + line_height(13.0) + 6.0
    }

    pub fn size(&self) -> Size {
        let text = self.items.iter().map(|t| measure(t, &style(13.0, 600, TEXT)).map_or(0.0, |m| m.0)).fold(0.0, f64::max);
        let w = (1.0 + 4.0 + 9.0 + text + 9.0 + 4.0 + 1.0).max(self.min_width);
        Size { width: w.ceil(), height: (10.0 + self.items.len() as f64 * Self::row_height()).min(300.0).ceil() }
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
        for (i, label) in self.items.iter().enumerate() {
            let row = rect(5.0, 5.0 + i as f64 * rh, s.width - 10.0, rh);
            if self.hover == Some(i) || i == self.selected {
                // SAFETY: dessin pendant BeginDraw de l'appelant.
                unsafe {
                    dc.FillRoundedRectangle(&rounded(row, 6.0), &solid(dc, c(HOVER))?);
                }
            }
            let weight = if i == self.selected { 600 } else { 400 };
            draw_text(gpu, label, &style(13.0, weight, TEXT), row.x + 9.0, row.y + 6.0, None)?;
        }
        Ok(())
    }
}
