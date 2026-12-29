//! Widget Notes (`NotesWidget.cs`) : en-tête, puis un champ de texte transparent qui remplit la carte, à la ligne,
//! barre de défilement fine (Dark.xaml) quand le texte dépasse.

use crate::glass::{rf, rgba, rounded, solid};
use crate::gpu::Gpu;
use crate::text::{draw_layout, layout_wrapped, measure_layout, TextStyle};
use crate::widgets::{draw_header, header_height, Part, HEADER_PART};
use hub_core::color::Color;
use hub_core::layout::TextStyle as UserStyle;
use hub_core::primitives::{rect, Point, Rect};
use hub_core::text_style::{resolve, weight, TextDefaults};
use std::collections::BTreeMap;
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED;
use windows::Win32::Graphics::DirectWrite::{IDWriteTextLayout, DWRITE_HIT_TEST_METRICS};

pub const PARTS: [Part; 2] = [
    HEADER_PART,
    Part { id: "text", label: "Texte", defaults: TextDefaults { size: 14.0, weight: weight::NORMAL, opacity: 1.0, upper: false } },
];

/// Champ de texte placé : cadre, texte mis en page, défilement possible.
pub struct NoteBox {
    pub frame: Rect,
    layout: IDWriteTextLayout,
    text: String,
    pub height: f64,
    pub scrolls: bool,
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

/// Mise en page du champ dans le contenu (texte à 2 du bord gauche, 6 réservés à la barre quand elle apparaît).
pub fn note_box(content: Rect, styles: &BTreeMap<String, UserStyle>, text: &str) -> Result<NoteBox> {
    let top = header_height(styles) + if content.height > 200. { 10. } else { 0. };
    let frame = rect(content.x, content.y + top, content.width, (content.height - top).max(0.0));
    let r = resolve(&PARTS[1].defaults, styles.get("text"));
    let fonts = [r.font.as_str()];
    let s = TextStyle {
        fonts: &fonts,
        size: r.size,
        weight: r.weight,
        italic: r.italic,
        underline: r.underline,
        color: r.color,
        opacity: r.opacity,
    };
    // un texte vide garde la hauteur d'une ligne (curseur)
    let shown = if text.is_empty() { " " } else { text };
    let make = |w: f64| layout_wrapped(shown, &s, w.max(1.0), false);
    let mut layout = make(frame.width - 4.0)?;
    let mut height = measure_layout(&layout)?.1;
    let scrolls = height > frame.height + 0.5;
    if scrolls {
        layout = make(frame.width - 4.0 - 6.0)?;
        height = measure_layout(&layout)?.1;
    }
    Ok(NoteBox { frame, layout, text: text.to_owned(), height, scrolls })
}

impl NoteBox {
    pub fn max_scroll(&self) -> f64 {
        (self.height - self.frame.height).max(0.0)
    }

    fn origin(&self, scroll: f64) -> (f64, f64) {
        (self.frame.x + 2.0, self.frame.y - scroll)
    }

    /// Place du curseur (x, y, hauteur) sans défilement, dans le repère du texte.
    pub fn caret(&self, i: usize) -> (f64, f64, f64) {
        let (mut x, mut y) = (0f32, 0f32);
        let mut m = DWRITE_HIT_TEST_METRICS::default();
        // SAFETY: lecture de la mise en page.
        let _ = unsafe { self.layout.HitTestTextPosition(utf16_at(&self.text, i), false, &mut x, &mut y, &mut m) };
        (x as f64, y as f64, m.height as f64)
    }

    /// Caractère sous un point de l'écran.
    pub fn hit(&self, p: Point, scroll: f64) -> usize {
        let (ox, oy) = self.origin(scroll);
        let (mut trailing, mut inside) = (windows::core::BOOL::default(), windows::core::BOOL::default());
        let mut m = DWRITE_HIT_TEST_METRICS::default();
        // SAFETY: lecture de la mise en page.
        let _ = unsafe { self.layout.HitTestPoint((p.x - ox) as f32, (p.y - oy) as f32, &mut trailing, &mut inside, &mut m) };
        let pos = m.textPosition + if trailing.as_bool() { m.length } else { 0 };
        chars_at(&self.text, pos).min(self.text.chars().count())
    }

    /// Caractère à la même place sur la ligne du dessus ou du dessous (lignes à l'écran, comme WPF).
    pub fn vertical(&self, i: usize, delta: i32) -> usize {
        let (x, y, h) = self.caret(i);
        let ty = y + h / 2.0 + delta as f64 * h;
        if ty < 0.0 {
            return 0;
        }
        if ty > self.height {
            return self.text.chars().count();
        }
        self.hit(Point { x: self.frame.x + 2.0 + x, y: self.frame.y + ty }, 0.0)
    }

    /// Défilement qui garde le curseur visible.
    pub fn follow(&self, caret: usize, scroll: f64) -> f64 {
        let (_, y, h) = self.caret(caret);
        scroll.min(y).max(y + h - self.frame.height).clamp(0.0, self.max_scroll())
    }

    pub fn draw(
        &self,
        gpu: &Gpu,
        styles: &BTreeMap<String, UserStyle>,
        scroll: f64,
        caret: Option<usize>,
        selection: Option<(usize, usize)>,
    ) -> Result<()> {
        let dc = &gpu.dc;
        let (x, y) = self.origin(scroll);
        // SAFETY: découpe retirée à la fin.
        unsafe { dc.PushAxisAlignedClip(&rf(self.frame), D2D1_ANTIALIAS_MODE_ALIASED) };
        let drawn = (|| -> Result<()> {
            if let Some((s, e)) = selection {
                let (start, len) = (utf16_at(&self.text, s), utf16_at(&self.text, e) - utf16_at(&self.text, s));
                let mut count = 0u32;
                // SAFETY: lecture de la mise en page ; tampon dimensionné par le premier appel.
                unsafe {
                    let _ = self.layout.HitTestTextRange(start, len, x as f32, y as f32, None, &mut count);
                    let mut rects = vec![DWRITE_HIT_TEST_METRICS::default(); count as usize];
                    self.layout.HitTestTextRange(start, len, x as f32, y as f32, Some(&mut rects), &mut count)?;
                    let brush = solid(dc, rgba(0x55, 255, 255, 255))?;
                    for m in &rects[..count as usize] {
                        let w = if m.width < 1.0 { 4.0 } else { m.width as f64 };
                        dc.FillRectangle(&rf(rect(m.left as f64, m.top as f64, w, m.height as f64)), &brush);
                    }
                }
            }
            if !self.text.is_empty() {
                let r = resolve(&PARTS[1].defaults, styles.get("text"));
                let fonts = [r.font.as_str()];
                let s = TextStyle {
                    fonts: &fonts,
                    size: r.size,
                    weight: r.weight,
                    italic: r.italic,
                    underline: r.underline,
                    color: r.color,
                    opacity: r.opacity,
                };
                draw_layout(gpu, &self.layout, &s, x, y)?;
            }
            if let Some(i) = caret {
                let (cx, cy, h) = self.caret(i);
                // SAFETY: dessin pendant BeginDraw de l'appelant.
                unsafe { dc.FillRectangle(&rf(rect((x + cx).round(), y + cy, 1.0, h)), &solid(dc, rgba(255, 0xE6, 0xE6, 0xE6))?) };
            }
            if self.scrolls {
                let track = rect(self.frame.right() - 6.0 + 1.0, self.frame.y + 2.0, 4.0, self.frame.height - 4.0);
                let thumb_h = (track.height * self.frame.height / self.height).max(4.0);
                let thumb_y = track.y + (track.height - thumb_h) * scroll / self.max_scroll().max(1.0);
                // SAFETY: dessin pendant BeginDraw de l'appelant.
                unsafe {
                    dc.FillRoundedRectangle(&rounded(rect(track.x, thumb_y, 4.0, thumb_h), 2.0), &solid(dc, rgba(255, 0x3A, 0x3A, 0x42))?)
                };
            }
            Ok(())
        })();
        // SAFETY: découpe posée ci-dessus.
        unsafe { dc.PopAxisAlignedClip() };
        drawn
    }
}

/// En-tête des notes (tuile jaune « note »).
pub fn draw_title(gpu: &Gpu, content: Rect, styles: &BTreeMap<String, UserStyle>) -> Result<()> {
    if content.height > 200. {
        crate::navigation::fill(gpu, rect(content.x, content.y + header_height(styles), content.width, 1.), 0., [86, 255, 209, 94])?;
    }
    draw_header(gpu, content.x, content.y, styles, "Notes", "note", Color::rgb(0xF2, 0xB1, 0x1F), None)
}
