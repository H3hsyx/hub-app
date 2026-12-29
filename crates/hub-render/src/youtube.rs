//! Widget YouTube (`YouTubeWidget.cs`) : en-tête (logo, titre, badge des nouveautés), puces de chaînes, puis les vidéos
//! en grille, liste, vidéo à la une, bento ou carrousel. Le contenu défile (molette) dans la zone qui reste.

use crate::glass::{rf, rgba, rounded, solid, v2};
use crate::gpu::Gpu;
use crate::spotify::{empty_state, image_brush, ui, with_opacity, with_transform};
use crate::text::{draw_text, measure};
use crate::widgets::{Part, Run};
use hub_core::layout::TextStyle as UserStyle;
use hub_core::primitives::{rect, Rect};
use hub_core::text_style::{weight, TextDefaults};
use hub_core::theme::{HEADER_SIZE, META_SIZE, SECONDARY_SIZE};
use std::collections::BTreeMap;
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::*;
use windows_numerics::Matrix3x2;

const fn part(id: &'static str, label: &'static str, size: f64, w: u16, opacity: f64) -> Part {
    Part { id, label, defaults: TextDefaults { size, weight: w, opacity, upper: false } }
}

pub const PARTS: [Part; 3] = [
    part("title", "Titre", HEADER_SIZE + 1.0, weight::SEMI_BOLD, 1.0),
    part("video", "Titre des vidéos", 13.0, weight::SEMI_BOLD, 1.0),
    part("meta", "Chaîne et date", META_SIZE, weight::NORMAL, 0.62),
];

/// Une vidéo prête à dessiner.
pub struct Item<'a> {
    pub title: &'a str,
    /// « chaîne · vues · date » (cartes) et « chaîne · date » (lignes)
    pub meta: &'a str,
    pub row_meta: &'a str,
    pub thumb: Option<&'a ID2D1Bitmap1>,
    /// photo de la chaîne (rond gris tant qu'elle n'est pas là)
    pub avatar: Option<&'a ID2D1Bitmap1>,
    pub is_new: bool,
    /// grossissement de la miniature au survol (1 → 1,05)
    pub zoom: f64,
}

/// Puce de filtre : `avatar` absent si la chaîne n'a pas de photo connue (marge de 14 à gauche).
pub struct Chip<'a> {
    pub name: &'a str,
    pub avatar: Option<Option<&'a ID2D1Bitmap1>>,
    pub selected: bool,
}

pub enum Body<'a> {
    /// aucune chaîne suivie
    Empty,
    /// « Chargement… », « Chaîne introuvable », « YouTube indisponible »
    Message(&'a str),
    Videos {
        mode: &'a str,
        items: Vec<Item<'a>>,
    },
}

pub struct View<'a> {
    pub styles: &'a BTreeMap<String, UserStyle>,
    pub new_count: usize,
    pub chips: &'a [Chip<'a>],
    pub body: Body<'a>,
    /// défilement (vertical, ou horizontal pour le carrousel)
    pub scroll: f64,
    /// fondu de recomposition (0,55 → 1)
    pub opacity: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Chip(usize),
    Video(usize),
}

/// Ce que le dessin a placé : zones cliquables et défilement possible.
#[derive(Default)]
pub struct Drawn {
    pub hits: Vec<(Rect, Hit)>,
    /// défilement maximal (0 : tout tient)
    pub max_scroll: f64,
    /// zone qui défile (la molette n'agit que dessus)
    pub viewport: Rect,
    pub horizontal: bool,
}

const RED: [u8; 3] = [0xFF, 0x00, 0x33];

#[derive(Clone, Copy)]
enum Kind {
    Card { big: bool },
    Row,
}

/// Une vidéo placée dans le contenu (avant défilement) ; `clip` : sa cellule (le bento coupe ce qui dépasse).
struct Placed {
    index: usize,
    kind: Kind,
    r: Rect,
    clip: Rect,
}

fn title_run(v: &View, text: &str, big: bool) -> Run {
    let mut run = Run::new(&PARTS[1], v.styles, text);
    if big {
        run.r.size *= 1.3;
    }
    run
}

/// Hauteur d'une carte (marges comprises) dans une colonne de largeur `w`.
fn card_height(v: &View, it: &Item, w: f64, big: bool) -> Result<f64> {
    let inner = (w - 12.0).max(0.0);
    let avatar = if big { 30.0 } else { 26.0 };
    let title = title_run(v, it.title, big);
    let tl = title.clamped(inner - avatar - 10.0, title.r.size * 2.8)?;
    let th = Run::clamped_size(tl.as_ref())?.1;
    let mh = Run::new(&PARTS[2], v.styles, it.meta).size()?.1;
    let info = (1.0 + avatar).max(th + 2.0 + mh);
    Ok(inner * 9.0 / 16.0 + 9.0 + info + 16.0)
}

fn row_height(v: &View, it: &Item, w: f64) -> Result<f64> {
    let title = title_run(v, it.title, false);
    let tl = title.clamped(w - 140.0, title.r.size * 2.8)?;
    let th = Run::clamped_size(tl.as_ref())?.1;
    let mh = Run::new(&PARTS[2], v.styles, it.row_meta).size()?.1;
    Ok(72f64.max(th + 3.0 + mh) + 10.0)
}

/// Grille uniforme (`UniformGrid`) : toutes les cellules ont la hauteur de la plus haute.
#[allow(clippy::too_many_arguments)]
fn grid(v: &View, items: &[Item], first: usize, count: usize, x: f64, y: f64, w: f64, cols: usize, out: &mut Vec<Placed>) -> Result<f64> {
    if count == 0 {
        return Ok(0.0);
    }
    let cw = w / cols as f64;
    let mut h: f64 = 0.0;
    for it in &items[first..first + count] {
        h = h.max(card_height(v, it, cw, false)?);
    }
    for k in 0..count {
        let (col, row) = (k % cols, k / cols);
        let r = rect(x + col as f64 * cw, y + row as f64 * h, cw, h);
        out.push(Placed { index: first + k, kind: Kind::Card { big: false }, r, clip: r });
    }
    Ok(h * count.div_ceil(cols) as f64)
}

fn rows(v: &View, items: &[Item], first: usize, x: f64, mut y: f64, w: f64, out: &mut Vec<Placed>) -> Result<f64> {
    let top = y;
    for (k, it) in items.iter().enumerate().skip(first) {
        let h = row_height(v, it, w)?;
        let r = rect(x, y, w, h);
        out.push(Placed { index: k, kind: Kind::Row, r, clip: r });
        y += h;
    }
    Ok(y - top)
}

/// Place les vidéos selon la présentation ; renvoie la taille du contenu (largeur pour le carrousel, sinon hauteur).
fn arrange(v: &View, mode: &str, items: &[Item], area: Rect) -> Result<(Vec<Placed>, f64)> {
    let (x, y, w) = (area.x, area.y, area.width);
    let mut out = Vec::new();
    let n = items.len();
    let extent = match mode {
        "featured" if w >= 265. && area.height < 185. && n == 1 => {
            let h = row_height(v, &items[0], w)?.max(area.height);
            let r = rect(x, y, w, h);
            out.push(Placed { index: 0, kind: Kind::Row, r, clip: r });
            h
        }
        "featured" if w >= 265. && area.height < 185. => rows(v, items, 0, x, y, w, &mut out)?,
        "featured" if w >= 500. && n == 1 => {
            let cw = w.min(((area.height - 70.) * 16. / 9.).max(230.));
            let h = card_height(v, &items[0], cw, true)?;
            let r = rect(x + (w - cw) / 2., y, cw, h);
            out.push(Placed { index: 0, kind: Kind::Card { big: true }, r, clip: r });
            h
        }
        "featured" if w >= 500. && n > 1 => grid(v, items, 0, n, x, y, w, 2, &mut out)?,
        "list" => rows(v, items, 0, x, y, w, &mut out)?,
        "featured" if n > 0 => {
            let h = card_height(v, &items[0], w, true)?;
            let r = rect(x, y, w, h);
            out.push(Placed { index: 0, kind: Kind::Card { big: true }, r, clip: r });
            h + if w >= 520.0 {
                grid(v, items, 1, n - 1, x, y + h, w, hub_core::youtube::columns(w).max(2), &mut out)?
            } else {
                rows(v, items, 1, x, y + h, w, &mut out)?
            }
        }
        "bento" if n > 0 => {
            // deux colonnes 2* et 1*, deux lignes de même hauteur : la grande sur les deux, deux petites à côté
            let (w0, w1) = (w * 2.0 / 3.0, w / 3.0);
            let hb = card_height(v, &items[0], w0, true)?;
            let small: Vec<f64> = (1..n.min(3)).map(|i| card_height(v, &items[i], w1, false)).collect::<Result<_>>()?;
            let total = hb.max(small.iter().sum::<f64>());
            let half = total / 2.0;
            let r = rect(x, y, w0, total);
            out.push(Placed { index: 0, kind: Kind::Card { big: true }, r, clip: r });
            for (i, h) in small.iter().enumerate() {
                let cell = rect(x + w0, y + half * i as f64, w1, half);
                out.push(Placed { index: i + 1, kind: Kind::Card { big: false }, r: rect(cell.x, cell.y, w1, *h), clip: cell });
            }
            total + if n > 3 { grid(v, items, 3, n - 3, x, y + total, w, 3, &mut out)? } else { 0.0 }
        }
        "carousel" => {
            for (k, it) in items.iter().enumerate() {
                let h = card_height(v, it, 252.0, false)?;
                let r = rect(x + k as f64 * 252.0, y, 252.0, h);
                out.push(Placed { index: k, kind: Kind::Card { big: false }, r, clip: r });
            }
            n as f64 * 252.0
        }
        "featured" | "bento" => 0.0,
        _ => grid(v, items, 0, n, x, y, w, hub_core::youtube::columns(w), &mut out)?,
    };
    Ok((out, extent))
}

/// Miniature : fond gris, image remplie (coins carrés : `ClipToBounds` ne suit pas l'arrondi en WPF), grossie au survol.
fn thumb(gpu: &Gpu, r: Rect, radius: f64, img: Option<&ID2D1Bitmap1>, zoom: f64, is_new: bool) -> Result<()> {
    let dc = &gpu.dc;
    // SAFETY: dessin pendant BeginDraw de l'appelant ; découpe retirée ensuite.
    unsafe {
        dc.FillRoundedRectangle(&rounded(r, radius), &solid(dc, rgba(0x22, 255, 255, 255))?);
        if let Some(img) = img {
            dc.PushAxisAlignedClip(&rf(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let (cx, cy) = ((r.x + r.width / 2.0) as f32, (r.y + r.height / 2.0) as f32);
            let m = Matrix3x2::translation(-cx, -cy) * Matrix3x2::scale(zoom as f32, zoom as f32) * Matrix3x2::translation(cx, cy);
            let drawn = with_transform(gpu, m, || {
                crate::smoked::thumbnail(gpu, img, r, radius, zoom)?;
                Ok(())
            });
            dc.PopAxisAlignedClip();
            drawn?;
        }
    }
    if is_new {
        // « NOUVEAU » : marge 7, coins 5, rembourrage 6,1,6,2, rouge
        let s = crate::text::TextStyle { weight: weight::BOLD, ..ui(9.5, weight::BOLD, 1.0) };
        let (tw, th) = measure("NOUVEAU", &s)?;
        let b = rect(r.x + 7.0, r.y + 7.0, tw + 12.0, th + 3.0);
        // SAFETY: dessin pendant BeginDraw de l'appelant.
        unsafe { gpu.dc.FillRoundedRectangle(&rounded(b, 5.0), &solid(&gpu.dc, rgba(255, RED[0], RED[1], RED[2]))?) };
        draw_text(gpu, "NOUVEAU", &s, b.x + 6.0, b.y + 1.0, None)?;
    }
    Ok(())
}

fn circle(gpu: &Gpu, r: Rect, img: Option<&ID2D1Bitmap1>, empty_alpha: u8) -> Result<()> {
    let e = D2D1_ELLIPSE {
        point: v2(r.x + r.width / 2.0, r.y + r.height / 2.0),
        radiusX: (r.width / 2.0) as f32,
        radiusY: (r.height / 2.0) as f32,
    };
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe {
        match img {
            Some(img) => gpu.dc.FillEllipse(&e, &image_brush(gpu, img, r)?),
            None => gpu.dc.FillEllipse(&e, &solid(&gpu.dc, rgba(empty_alpha, 255, 255, 255))?),
        }
    }
    Ok(())
}

fn draw_card(gpu: &Gpu, v: &View, it: &Item, r: Rect, big: bool) -> Result<()> {
    let inner = rect(r.x + 6.0, r.y, (r.width - 12.0).max(0.0), r.height);
    let th = inner.width * 9.0 / 16.0;
    thumb(gpu, rect(inner.x, inner.y, inner.width, th), if big { 14.0 } else { 12.0 }, it.thumb, it.zoom, it.is_new)?;
    let size = if big { 30.0 } else { 26.0 };
    let y = inner.y + th + 9.0;
    circle(gpu, rect(inner.x, y + 1.0, size, size), it.avatar, 0x33)?;
    let tx = inner.x + size + 10.0;
    let title = title_run(v, it.title, big);
    let tl = title.clamped(inner.right() - tx, title.r.size * 2.8)?;
    title.draw_layout(gpu, tl.as_ref(), tx, y)?;
    let h = Run::clamped_size(tl.as_ref())?.1;
    Run::new(&PARTS[2], v.styles, it.meta).draw_in(gpu, tx, y + h + 2.0, Some(inner.right() - tx))
}

fn draw_row(gpu: &Gpu, v: &View, it: &Item, r: Rect) -> Result<()> {
    let width = ((r.height - 10.) * 16. / 9.).min((r.width * 0.49).max(128.)).max(128.);
    let height = width * 9. / 16.;
    thumb(gpu, rect(r.x, r.y + (r.height - 10. - height) / 2., width, height), 10.0, it.thumb, it.zoom, it.is_new)?;
    let (tx, w) = (r.x + width + 12., r.width - width - 12.);
    let title = title_run(v, it.title, false);
    let tl = title.clamped(w, title.r.size * 2.8)?;
    let th = Run::clamped_size(tl.as_ref())?.1;
    let meta = Run::new(&PARTS[2], v.styles, if width > 145. { it.meta } else { it.row_meta });
    let mh = meta.size()?.1;
    let y = r.y + ((r.height - 10.0) - (th + 3.0 + mh)) / 2.0; // textes centrés sur la miniature
    title.draw_layout(gpu, tl.as_ref(), tx, y)?;
    meta.draw_in(gpu, tx, y + th + 3.0, Some(w))
}

/// En-tête : logo rouge 26 × 18 (triangle blanc), titre, badge « n nouvelles ». Renvoie sa hauteur (marge comprise).
fn header(gpu: &Gpu, v: &View, x: f64, y: f64) -> Result<f64> {
    let title = Run::new(&PARTS[0], v.styles, "YouTube");
    let (tw, th) = title.size()?;
    let badge_text = if v.new_count == 1 { "1 nouvelle".to_owned() } else { format!("{} nouvelles", v.new_count) };
    let bs = crate::text::TextStyle { color: hub_core::color::Color::rgb(0xFF, 0x8A, 0x9E), ..ui(META_SIZE, weight::SEMI_BOLD, 1.0) };
    let (bw, bth) = measure(&badge_text, &bs)?;
    let bh = if v.new_count > 0 { bth + 3.0 } else { 0.0 };
    let row = 18f64.max(th).max(bh);
    let lx = x + 2.0;
    let dc = &gpu.dc;
    crate::brands::draw(gpu, "YouTube", lx, y + (row - 26.) / 2., 26.)?;
    let tx = lx + 26.0 + 8.0;
    title.draw(gpu, tx, y + (row - th) / 2.0)?;
    if v.new_count > 0 {
        let b = rect(tx + tw + 10.0, y + (row - bh) / 2.0, bw + 16.0, bh);
        // SAFETY: dessin pendant BeginDraw de l'appelant.
        unsafe { dc.FillRoundedRectangle(&rounded(b, 9.0), &solid(dc, rgba(0x33, RED[0], RED[1], RED[2]))?) };
        draw_text(gpu, &badge_text, &bs, b.x + 8.0, b.y + 1.0, None)?;
    }
    Ok(row + 10.0)
}

/// Puces dans un `WrapPanel` (marges 0,0,8,8 ; 10 sous le panneau). Renvoie la hauteur prise.
fn chips(gpu: &Gpu, v: &View, area: Rect, hits: &mut Vec<(Rect, Hit)>) -> Result<f64> {
    if v.chips.len() <= 1 {
        return Ok(0.0);
    }
    let (mut x, mut y, mut line) = (area.x, area.y, 0.0f64);
    for (i, c) in v.chips.iter().enumerate() {
        let s = crate::text::TextStyle {
            color: if c.selected { hub_core::color::Color::rgb(0x14, 0x14, 0x18) } else { hub_core::color::Color::WHITE },
            ..ui(SECONDARY_SIZE + 1.0, if c.selected { weight::SEMI_BOLD } else { weight::NORMAL }, 1.0)
        };
        let (tw, th) = measure(c.name, &s)?;
        let left = if c.avatar.is_some() { 6.0 } else { 14.0 };
        let icon = if c.avatar.is_some() { 27.0 } else { 0.0 };
        let content_h = th.max(if c.avatar.is_some() { 20.0 } else { 0.0 });
        let (w, h) = (left + icon + tw + 14.0, (content_h + 12.0).max(32.0));
        if x > area.x && x + w + 8.0 > area.right() + 0.01 {
            (x, y, line) = (area.x, y + line, 0.0);
        }
        let r = rect(x, y, w, h);
        // SAFETY: dessin pendant BeginDraw de l'appelant.
        unsafe {
            let bg = if c.selected { rgba(0xE6, 255, 255, 255) } else { rgba(0x1F, 255, 255, 255) };
            if crate::smoked::active() && !c.selected {
                crate::smoked::inner_panel(gpu, r, h / 2.)?;
            } else {
                gpu.dc.FillRoundedRectangle(&rounded(r, 16.0), &solid(&gpu.dc, bg)?);
            }
        }
        let cy = r.y + (h - content_h) / 2.0;
        if let Some(a) = c.avatar {
            circle(gpu, rect(r.x + left, r.y + (h - 20.0) / 2.0, 20.0, 20.0), a, 0)?;
        }
        draw_text(gpu, c.name, &s, r.x + left + icon, cy + (content_h - th) / 2.0, None)?;
        hits.push((r, Hit::Chip(i)));
        x += w + 8.0;
        line = line.max(h + 8.0);
    }
    Ok(y + line - area.y + 10.0)
}

/// Dessine le widget dans `content` ; renvoie les zones cliquables (repère de `content`) et le défilement possible.
pub fn draw(gpu: &Gpu, content: Rect, v: &View) -> Result<Drawn> {
    let mut d = Drawn::default();
    let top = if content.height < 230. && matches!(v.body, Body::Videos { .. }) { 0. } else { header(gpu, v, content.x, content.y)? };
    let mut area = rect(content.x, content.y + top, content.width, (content.height - top).max(0.0));
    if let Body::Videos { .. } = v.body {
        let used = chips(gpu, v, area, &mut d.hits)?;
        area = rect(area.x, area.y + used, area.width, (area.height - used).max(0.0));
    }
    d.viewport = area;
    match &v.body {
        Body::Empty => {
            empty_state(gpu, area, "video", "Aucune chaîne suivie", Some("Clic droit › Réglages pour ajouter tes chaînes"), false)?
        }
        Body::Message(t) => {
            draw_text(gpu, t, &ui(SECONDARY_SIZE, weight::NORMAL, 0.7), area.x + 4.0, area.y + 4.0, Some(area.width - 8.0))?
        }
        Body::Videos { mode, items } => {
            let horizontal = *mode == "carousel";
            let (placed, extent) = arrange(v, mode, items, area)?;
            d.horizontal = horizontal;
            d.max_scroll = (extent - if horizontal { area.width } else { area.height }).max(0.0);
            let scroll = v.scroll.clamp(0.0, d.max_scroll);
            let (dx, dy) = if horizontal { (-scroll, 0.0) } else { (0.0, -scroll) };
            // SAFETY: découpe retirée après le dessin.
            unsafe { gpu.dc.PushAxisAlignedClip(&rf(area), D2D1_ANTIALIAS_MODE_ALIASED) };
            let drawn = with_opacity(gpu, v.opacity, || {
                for p in &placed {
                    let r = rect(p.r.x + dx, p.r.y + dy, p.r.width, p.r.height);
                    let clip = rect(p.clip.x + dx, p.clip.y + dy, p.clip.width, p.clip.height);
                    // Masquer les amorces de vignette sans bloquer le défilement.
                    if crate::smoked::active() && !horizontal && clip.y > area.y && area.bottom() - clip.y < 32_f64.min(clip.height * 0.4) {
                        continue;
                    }
                    if clip.bottom() < area.y || clip.y > area.bottom() || clip.right() < area.x || clip.x > area.right() {
                        continue; // hors de la vue
                    }
                    let it = &items[p.index];
                    // SAFETY: découpe de la cellule retirée juste après.
                    unsafe { gpu.dc.PushAxisAlignedClip(&rf(clip), D2D1_ANTIALIAS_MODE_ALIASED) };
                    let r2 = match p.kind {
                        Kind::Card { big } => draw_card(gpu, v, it, r, big),
                        Kind::Row => draw_row(gpu, v, it, r),
                    };
                    // SAFETY: découpe posée ci-dessus.
                    unsafe { gpu.dc.PopAxisAlignedClip() };
                    r2?;
                    // zone cliquable : l'élément (marges des cartes comprises, fond transparent), limité à la vue
                    let hit = match p.kind {
                        Kind::Card { .. } => rect(r.x + 6.0, r.y, r.width - 12.0, r.height - 16.0),
                        Kind::Row => rect(r.x, r.y, r.width, r.height - 10.0),
                    };
                    let (x0, y0) = (hit.x.max(area.x).max(clip.x), hit.y.max(area.y).max(clip.y));
                    let (x1, y1) = (hit.right().min(area.right()).min(clip.right()), hit.bottom().min(area.bottom()).min(clip.bottom()));
                    if x1 > x0 && y1 > y0 {
                        d.hits.push((rect(x0, y0, x1 - x0, y1 - y0), Hit::Video(p.index)));
                    }
                }
                Ok(())
            });
            // SAFETY: découpe posée ci-dessus.
            unsafe { gpu.dc.PopAxisAlignedClip() };
            drawn?;
            if crate::smoked::active() && !horizontal && d.max_scroll > 0. && area.height > 32. {
                let height = (area.height * area.height / extent).clamp(18., area.height);
                let y = area.y + (area.height - height) * scroll / d.max_scroll;
                crate::navigation::fill(gpu, rect(area.right() - 3., y, 3., height), 1.5, [108, 255, 255, 255])?;
            }
        }
    }
    Ok(d)
}
