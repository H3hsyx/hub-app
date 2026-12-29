//! Widget Twitch (`TwitchWidget.cs`) : en-tête violet, live principal en grand (16:9, EN DIRECT, spectateurs, carrousel),
//! autres lives en photos, chaînes hors ligne, liste compacte, bandeau, état calme quand personne n'est en direct.

use crate::glass::{rf, rgba, rounded, solid, v2};
use crate::gpu::Gpu;
use crate::icons::draw_icon;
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

pub const PARTS: [Part; 4] = [
    part("title", "Titre", HEADER_SIZE + 1.0, weight::SEMI_BOLD, 1.0),
    part("channel", "Chaînes", SECONDARY_SIZE, weight::NORMAL, 0.75),
    part("stream", "Titre du live", 13.0, weight::SEMI_BOLD, 1.0),
    part("meta", "Jeu", META_SIZE, weight::NORMAL, 0.62),
];

const LIVE: [u8; 3] = [0xEB, 0x04, 0x00];
const PURPLE: [u8; 3] = [0x91, 0x46, 0xFF];

/// Un live prêt à dessiner.
pub struct Live<'a> {
    pub login: &'a str,
    pub name: &'a str,
    pub game: &'a str,
    pub title: &'a str,
    pub viewers: &'a str,
    pub avatar: Option<&'a ID2D1Bitmap1>,
}

/// Chaîne hors ligne (son login et sa photo).
pub struct Offline<'a> {
    pub login: &'a str,
    pub avatar: Option<&'a ID2D1Bitmap1>,
}

pub enum Body<'a> {
    /// chaînes ou codes absents
    Empty,
    Message(&'a str),
    Lives {
        layout: &'a str,
        /// triés par spectateurs ; `featured` : rang du live en grand
        live: &'a [Live<'a>],
        featured: usize,
        thumb: Option<&'a ID2D1Bitmap1>,
        offline: &'a [Offline<'a>],
        /// grossissement de la miniature au survol (1 → 1,04)
        zoom: f64,
    },
}

pub struct View<'a> {
    pub styles: &'a BTreeMap<String, UserStyle>,
    pub body: Body<'a>,
    pub scroll: f64,
    pub opacity: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    /// miniature du live en grand : ouvre la chaîne
    Thumb,
    /// flèche du carrousel (-1, +1)
    Arrow(i32),
    /// autre live : le met en grand (rang dans `live`)
    LiveAvatar(usize),
    /// chaîne hors ligne : ouvre la chaîne (rang dans `offline`)
    OfflineAvatar(usize),
    /// ligne de la liste compacte : ouvre la chaîne (rang dans `live`)
    Row(usize),
}

#[derive(Default)]
pub struct Drawn {
    pub hits: Vec<(Rect, Hit)>,
    pub max_scroll: f64,
    pub viewport: Rect,
    /// zone de la miniature quand elle est un carrousel (la molette y change de live)
    pub carousel: Option<Rect>,
}

fn fill(gpu: &Gpu, r: Rect, radius: f64, a: u8, c: [u8; 3]) -> Result<()> {
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe { gpu.dc.FillRoundedRectangle(&rounded(r, radius), &solid(&gpu.dc, rgba(a, c[0], c[1], c[2]))?) };
    Ok(())
}

/// Photo ronde ; en direct : anneau rouge de 2 (l'image remplit l'intérieur de l'anneau, comme le fond d'un Border).
fn avatar(gpu: &Gpu, r: Rect, img: Option<&ID2D1Bitmap1>, live: bool) -> Result<()> {
    let inner = if live { rect(r.x + 2.0, r.y + 2.0, r.width - 4.0, r.height - 4.0) } else { r };
    let e = |r: Rect| D2D1_ELLIPSE {
        point: v2(r.x + r.width / 2.0, r.y + r.height / 2.0),
        radiusX: (r.width / 2.0) as f32,
        radiusY: (r.height / 2.0) as f32,
    };
    // SAFETY: dessin pendant BeginDraw de l'appelant.
    unsafe {
        match img {
            Some(img) => gpu.dc.FillEllipse(&e(inner), &image_brush(gpu, img, inner)?),
            None => gpu.dc.FillEllipse(&e(inner), &solid(&gpu.dc, rgba(0x33, 255, 255, 255))?),
        }
        if live {
            let ring = rect(r.x + 1.0, r.y + 1.0, r.width - 2.0, r.height - 2.0);
            gpu.dc.DrawEllipse(&e(ring), &solid(&gpu.dc, rgba(255, LIVE[0], LIVE[1], LIVE[2]))?, 2.0, None);
        }
    }
    Ok(())
}

fn badge(gpu: &Gpu, text: &str, bg: (u8, [u8; 3]), x: f64, y: Option<f64>, bottom: f64) -> Result<()> {
    let s = ui(10.5, weight::SEMI_BOLD, 1.0);
    let (tw, th) = measure(text, &s)?;
    let (w, h) = (tw + 12.0, th + 4.0);
    let r = rect(x, y.unwrap_or(bottom - h), w, h);
    fill(gpu, r, 5.0, bg.0, bg.1)?;
    draw_text(gpu, text, &s, r.x + 6.0, r.y + 2.0, None)
}

/// Miniature 16:9 avec EN DIRECT et spectateurs ; plusieurs lives : flèches et points.
fn thumbnail(
    gpu: &Gpu,
    r: Rect,
    s: &Live,
    img: Option<&ID2D1Bitmap1>,
    zoom: f64,
    carousel: Option<(usize, usize)>,
    d: &mut Drawn,
) -> Result<()> {
    fill(gpu, r, 14.0, 0x22, [255, 255, 255])?;
    if let Some(img) = img {
        let dc = &gpu.dc;
        // SAFETY: découpe rectangulaire (ClipToBounds) retirée ensuite.
        unsafe { dc.PushAxisAlignedClip(&rf(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        let (cx, cy) = ((r.x + r.width / 2.0) as f32, (r.y + r.height / 2.0) as f32);
        let m = Matrix3x2::translation(-cx, -cy) * Matrix3x2::scale(zoom as f32, zoom as f32) * Matrix3x2::translation(cx, cy);
        let drawn = with_transform(gpu, m, || {
            // SAFETY: dessin pendant BeginDraw de l'appelant.
            crate::smoked::thumbnail(gpu, img, r, 14., zoom)?;
            Ok(())
        });
        // SAFETY: découpe posée ci-dessus.
        unsafe { dc.PopAxisAlignedClip() };
        drawn?;
    }
    d.hits.push((r, Hit::Thumb));
    badge(gpu, "EN DIRECT", (255, LIVE), r.x + 10.0, Some(r.y + 10.0), 0.0)?;
    badge(gpu, &format!("{} spectateurs", s.viewers), (0xB8, [0, 0, 0]), r.x + 10.0, None, r.bottom() - 10.0)?;
    if let Some((count, current)) = carousel {
        d.carousel = Some(r);
        for (delta, icon, x) in [(-1, "chevronLeft", r.x + 8.0), (1, "chevronRight", r.right() - 8.0 - 32.0)] {
            let b = rect(x, r.y + (r.height - 32.0) / 2.0, 32.0, 32.0);
            fill(gpu, b, 16.0, 0x99, [0x10, 0x10, 0x14])?;
            draw_icon(gpu, icon, b.x + 9.0, b.y + 9.0, 14.0, None)?;
            d.hits.push((b, Hit::Arrow(delta)));
        }
        let width: f64 = (0..count).map(|i| if i == current { 14.0 } else { 6.0 } + 4.0).sum();
        let mut x = r.right() - 10.0 - width;
        for i in 0..count {
            let w = if i == current { 14.0 } else { 6.0 };
            fill(gpu, rect(x + 2.0, r.bottom() - 10.0 - 6.0, w, 6.0), 3.0, if i == current { 0xF0 } else { 0x80 }, [255, 255, 255])?;
            x += w + 4.0;
        }
    }
    Ok(())
}

fn info_height(v: &View, s: &Live, size: f64, scale: f64, width: f64) -> Result<f64> {
    let (name, title, game) = info_runs(v, s, scale);
    let tw = width - size - 12.0;
    let tl = title.clamped(tw, title.r.size * 2.8)?;
    let h = name.size()?.1 + 2.0 + Run::clamped_size(tl.as_ref())?.1 + 4.0 + game.size()?.1 + 5.0;
    Ok(h.max(2.0 + size))
}

fn info_runs(v: &View, s: &Live, scale: f64) -> (Run, Run, Run) {
    let mut name = Run::new(&PARTS[1], v.styles, s.name);
    (name.r.weight, name.r.size, name.r.opacity) = (weight::SEMI_BOLD, 15.0, 1.0);
    let mut title = Run::new(&PARTS[2], v.styles, s.title);
    title.r.size *= scale;
    let game = Run::new(&PARTS[3], v.styles, if s.game.is_empty() { "Discussion" } else { s.game });
    (name, title, game)
}

/// Photo, nom en évidence, titre du live (2 lignes), jeu dans une pastille violette.
#[allow(clippy::too_many_arguments)]
fn info(gpu: &Gpu, v: &View, s: &Live, x: f64, y: f64, width: f64, size: f64, scale: f64) -> Result<f64> {
    avatar(gpu, rect(x, y + 2.0, size, size), s.avatar, true)?;
    let (name, title, game) = info_runs(v, s, scale);
    let (tx, tw) = (x + size + 12.0, width - size - 12.0);
    name.draw_in(gpu, tx, y, Some(tw))?;
    let mut ty = y + name.size()?.1 + 2.0;
    let tl = title.clamped(tw, title.r.size * 2.8)?;
    title.draw_layout(gpu, tl.as_ref(), tx, ty)?;
    ty += Run::clamped_size(tl.as_ref())?.1 + 4.0;
    let (gw, gh) = game.size()?;
    fill(gpu, rect(tx, ty, (gw + 16.0).min(tw), gh + 5.0), 8.0, 0x2E, PURPLE)?;
    game.draw_in(gpu, tx + 8.0, ty + 2.0, Some(tw - 16.0))?;
    info_height(v, s, size, scale, width)
}

fn caption(gpu: &Gpu, text: &str, x: f64, y: f64, top: f64) -> Result<f64> {
    let s = ui(META_SIZE, weight::SEMI_BOLD, 0.55);
    let t = text.to_uppercase();
    draw_text(gpu, &t, &s, x, y + top, None)?;
    Ok(top + measure(&t, &s)?.1 + 8.0)
}

/// Autre live : photo à anneau rouge (44), nom (70 max), spectateurs ; colonne de 74, marges 0,0,6,6.
fn live_avatar(gpu: &Gpu, s: &Live, x: f64, y: f64) -> Result<f64> {
    avatar(gpu, rect(x + 15.0, y, 44.0, 44.0), s.avatar, true)?;
    let name_s = ui(META_SIZE, weight::NORMAL, 1.0);
    let (nw, nh) = measure(s.name, &name_s)?;
    let nw = nw.min(70.0);
    draw_text(gpu, s.name, &name_s, x + (74.0 - nw) / 2.0, y + 48.0, Some(70.0))?;
    let vs = ui(10.0, weight::NORMAL, 0.6);
    let (vw, vh) = measure(s.viewers, &vs)?;
    draw_text(gpu, s.viewers, &vs, x + (74.0 - vw) / 2.0, y + 48.0 + nh, None)?;
    Ok(48.0 + nh + vh)
}

fn live_avatar_height() -> Result<f64> {
    Ok(48.0 + measure("Ag", &ui(META_SIZE, weight::NORMAL, 1.0))?.1 + measure("Ag", &ui(10.0, weight::NORMAL, 1.0))?.1)
}

/// Chaîne hors ligne : photo 34, login (64 max) ; colonne de 66, marges 0,0,4,6, à moitié effacée.
fn offline_metrics() -> (f64, f64) {
    if crate::smoked::active() {
        (42., 12.)
    } else {
        (34., META_SIZE)
    }
}
fn offline_avatar(gpu: &Gpu, o: &Offline, x: f64, y: f64) -> Result<()> {
    with_opacity(gpu, if crate::smoked::active() { 0.78 } else { 0.5 }, || {
        let (size, font) = offline_metrics();
        avatar(gpu, rect(x + (66. - size) * 0.5, y, size, size), o.avatar, false)?;
        let s = ui(font, weight::NORMAL, 1.);
        let w = measure(o.login, &s)?.0.min(64.0);
        draw_text(gpu, o.login, &s, x + (66.0 - w) / 2.0, y + size + 4., Some(64.0))
    })
}

fn offline_avatar_height() -> Result<f64> {
    let (size, font) = offline_metrics();
    Ok(size + 4. + measure("Ag", &ui(font, weight::NORMAL, 1.))?.1)
}

/// Rangée qui passe à la ligne (`WrapPanel`) : place de chaque élément (largeur de colonne, hauteur, marges).
fn wrap(count: usize, x: f64, width: f64, cell: (f64, f64), gap: (f64, f64)) -> (Vec<(f64, f64)>, f64) {
    let per = (((width + 0.01) / (cell.0 + gap.0)).floor() as usize).max(1);
    let pos = (0..count).map(|i| (x + (i % per) as f64 * (cell.0 + gap.0), (i / per) as f64 * (cell.1 + gap.1))).collect();
    (pos, count.div_ceil(per) as f64 * (cell.1 + gap.1))
}

fn header(gpu: &Gpu, v: &View, x: f64, y: f64) -> Result<f64> {
    let title = Run::new(&PARTS[0], v.styles, "Twitch");
    let (_, th) = title.size()?;
    let row = th.max(22.0);
    let logo = rect(x + 2.0, y + (row - 22.0) / 2.0, 22.0, 22.0);
    crate::brands::draw(gpu, "Twitch", logo.x - 1., logo.y - 1., 24.)?;
    title.draw(gpu, logo.right() + 8.0, y + (row - th) / 2.0)?;
    Ok(row + 12.0)
}

/// Dessine le widget dans `content` ; renvoie les zones cliquables (repère de `content`) et le défilement possible.
pub fn draw(gpu: &Gpu, content: Rect, v: &View) -> Result<Drawn> {
    let mut d = Drawn::default();
    let top = header(gpu, v, content.x, content.y)?;
    let area = rect(content.x, content.y + top, content.width, (content.height - top).max(0.0));
    d.viewport = area;
    let Body::Lives { layout, live, featured, thumb, offline, zoom } = &v.body else {
        match &v.body {
            Body::Empty => empty_state(
                gpu,
                area,
                "live",
                "Twitch n'est pas configuré",
                Some("Clic droit › Réglages pour ajouter tes chaînes et ton Client ID"),
                false,
            )?,
            Body::Message(t) => {
                let s = ui(SECONDARY_SIZE, weight::NORMAL, 0.7);
                let l = crate::text::layout_wrapped(t, &s, (area.width - 8.0).max(1.0), false)?;
                crate::text::draw_layout(gpu, &l, &s, area.x + 4.0, area.y + 4.0)?;
            }
            Body::Lives { .. } => {}
        }
        return Ok(d);
    };
    // SAFETY: découpe retirée à la fin.
    unsafe { gpu.dc.PushAxisAlignedClip(&rf(area), D2D1_ANTIALIAS_MODE_ALIASED) };
    let drawn = with_opacity(gpu, v.opacity, || {
        if live.is_empty() {
            nobody(gpu, v, area, offline, &mut d)
        } else {
            match *layout {
                "list" => list(gpu, v, area, live, offline, &mut d),
                "banner" => banner(gpu, v, area, live, *featured, *thumb, offline, *zoom, &mut d),
                _ => center(gpu, v, area, live, *featured, *thumb, offline, *zoom, &mut d),
            }
        }
    });
    // SAFETY: découpe posée ci-dessus.
    unsafe { gpu.dc.PopAxisAlignedClip() };
    drawn?;
    // zones cliquables limitées à la vue
    d.hits.retain_mut(|(r, _)| {
        let (x0, y0, x1, y1) = (r.x.max(area.x), r.y.max(area.y), r.right().min(area.right()), r.bottom().min(area.bottom()));
        *r = rect(x0, y0, x1 - x0, y1 - y0);
        x1 > x0 && y1 > y0
    });
    Ok(d)
}

fn offline_rows(gpu: &Gpu, area: Rect, y: f64, offline: &[Offline], d: &mut Drawn) -> Result<f64> {
    if offline.is_empty() {
        return Ok(0.0);
    }
    let cap = caption(gpu, "Hors ligne", area.x, y, 14.0)?;
    let h = offline_avatar_height()?;
    let (pos, total) = wrap(offline.len(), area.x, area.width, (66.0, h), (4.0, 6.0));
    for (k, (o, (x, dy))) in offline.iter().zip(pos).enumerate() {
        offline_avatar(gpu, o, x, y + cap + dy)?;
        d.hits.push((rect(x, y + cap + dy, 66.0, h), Hit::OfflineAvatar(k)));
    }
    Ok(cap + total)
}

#[allow(clippy::too_many_arguments)]
fn center(
    gpu: &Gpu,
    v: &View,
    area: Rect,
    live: &[Live],
    featured: usize,
    img: Option<&ID2D1Bitmap1>,
    offline: &[Offline],
    zoom: f64,
    d: &mut Drawn,
) -> Result<()> {
    let s = &live[featured.min(live.len() - 1)];
    let w = area.width;
    // hauteur totale (pour le défilement) puis dessin décalé
    let others: Vec<usize> = (0..live.len()).filter(|i| *i != featured).collect();
    let natural = w * 9.0 / 16.0;
    let smoked = crate::smoked::active();
    let (size, scale) = if smoked && w >= 300. { (48., 1.24) } else { (42., 1.15) };
    let ih = 12.0 + info_height(v, s, size, scale, w)?;
    let th = natural.min((area.height - ih - 2.).max(74.));
    let lh = live_avatar_height()?;
    let others_h = if others.is_empty() {
        0.0
    } else {
        16.0 + measure("A", &ui(META_SIZE, weight::SEMI_BOLD, 1.0))?.1 + 8.0 + wrap(others.len(), 0.0, w, (74.0, lh), (6.0, 6.0)).1
    };
    let off_h = if offline.is_empty() {
        0.0
    } else {
        14.0 + measure("A", &ui(META_SIZE, weight::SEMI_BOLD, 1.0))?.1
            + 8.0
            + wrap(offline.len(), 0.0, w, (66.0, offline_avatar_height()?), (4.0, 6.0)).1
    };
    d.max_scroll = (th + ih + others_h + off_h - area.height).max(0.0);
    let space = if smoked && !offline.is_empty() { (area.height - th - ih - others_h - off_h).clamp(0., 60.) } else { 0. };
    let y0 = area.y - v.scroll.clamp(0.0, d.max_scroll);
    thumbnail(gpu, rect(area.x, y0, w, th), s, img, zoom, (live.len() > 1).then_some((live.len(), featured)), d)?;
    info(gpu, v, s, area.x, y0 + th + 12.0 + space * 0.25, w, size, scale)?;
    let mut y = y0 + th + ih + space * 0.75;
    if !others.is_empty() {
        let cap = caption(gpu, "Aussi en direct", area.x, y, 16.0)?;
        let (pos, total) = wrap(others.len(), area.x, w, (74.0, lh), (6.0, 6.0));
        for (k, (x, dy)) in others.iter().zip(pos) {
            live_avatar(gpu, &live[*k], x, y + cap + dy)?;
            d.hits.push((rect(x, y + cap + dy, 74.0, lh), Hit::LiveAvatar(*k)));
        }
        y += cap + total;
    }
    offline_rows(gpu, area, y, offline, d)?;
    Ok(())
}

fn list(gpu: &Gpu, v: &View, area: Rect, live: &[Live], offline: &[Offline], d: &mut Drawn) -> Result<()> {
    let ms = ui(META_SIZE, weight::NORMAL, 0.8);
    let rows: Vec<(Run, Run, f64)> = live
        .iter()
        .map(|s| {
            let (name, game) = (Run::new(&PARTS[2], v.styles, s.name), Run::new(&PARTS[3], v.styles, s.game));
            let h = 34f64.max(name.size().map_or(0.0, |m| m.1) + game.size().map_or(0.0, |m| m.1));
            (name, game, h)
        })
        .collect();
    let rows_h: f64 = rows.iter().map(|r| r.2 + 10.0).sum();
    let off_h = if offline.is_empty() {
        0.0
    } else {
        14.0 + measure("A", &ui(META_SIZE, weight::SEMI_BOLD, 1.0))?.1
            + 8.0
            + wrap(offline.len(), 0.0, area.width, (66.0, offline_avatar_height()?), (4.0, 6.0)).1
    };
    d.max_scroll = (rows_h + off_h - area.height).max(0.0);
    let mut y = area.y - v.scroll.clamp(0.0, d.max_scroll);
    for (k, (s, (name, game, h))) in live.iter().zip(&rows).enumerate() {
        avatar(gpu, rect(area.x, y, 34.0, 34.0), s.avatar, true)?;
        let (vw, vh) = measure(s.viewers, &ms)?;
        let vx = area.right() - vw;
        draw_text(gpu, s.viewers, &ms, vx, y + (h - vh) / 2.0, None)?;
        let dot = rect(vx - 8.0 - 7.0, y + (h - 7.0) / 2.0, 7.0, 7.0);
        fill(gpu, dot, 3.5, 255, LIVE)?;
        let (tx, tw) = (area.x + 44.0, (dot.x - 8.0 - area.x - 44.0).max(0.0));
        let (nh, gh) = (name.size()?.1, game.size()?.1);
        let ty = y + (h - nh - gh) / 2.0;
        name.draw_in(gpu, tx, ty, Some(tw))?;
        game.draw_in(gpu, tx, ty + nh, Some(tw))?;
        d.hits.push((rect(area.x, y, area.width, *h), Hit::Row(k)));
        y += h + 10.0;
    }
    offline_rows(gpu, area, y, offline, d)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn banner(
    gpu: &Gpu,
    v: &View,
    area: Rect,
    live: &[Live],
    featured: usize,
    img: Option<&ID2D1Bitmap1>,
    offline: &[Offline],
    zoom: f64,
    d: &mut Drawn,
) -> Result<()> {
    let s = &live[featured.min(live.len() - 1)];
    let height = if area.height > 40.0 { area.height } else { 220.0 };
    let tw = (height * 16.0 / 9.0).min(200f64.max(area.width * 0.5));
    thumbnail(gpu, rect(area.x, area.y, tw, tw * 9.0 / 16.0), s, img, zoom, (live.len() > 1).then_some((live.len(), featured)), d)?;
    // colonne de droite : WrapPanel vertical (autres lives puis hors ligne), haute comme le contenu
    let (lh, oh) = (live_avatar_height()?, offline_avatar_height()?);
    let mut items: Vec<(f64, f64, bool, usize)> = Vec::new(); // largeur, hauteur, en direct, rang
    for k in (0..live.len()).filter(|k| *k != featured) {
        items.push((80.0, lh + 6.0, true, k));
    }
    for k in 0..offline.len() {
        items.push((70.0, oh + 6.0, false, k));
    }
    let mut columns: Vec<Column> = Vec::new();
    let mut col_h = f64::MAX;
    for it in items {
        if col_h + it.1 > height + 0.01 {
            columns.push((0.0, Vec::new()));
            col_h = 0.0;
        }
        let c = columns.last_mut().expect("colonne ajoutée");
        c.1.push((col_h, it));
        c.0 = c.0.max(it.0);
        col_h += it.1;
    }
    let others_w: f64 = columns.iter().map(|c| c.0).sum();
    let mut x = area.right() - others_w;
    for (w, cells) in &columns {
        for (y, (_, _, is_live, k)) in cells {
            if *is_live {
                live_avatar(gpu, &live[*k], x, area.y + y)?;
                d.hits.push((rect(x, area.y + y, 74.0, lh), Hit::LiveAvatar(*k)));
            } else {
                offline_avatar(gpu, &offline[*k], x, area.y + y)?;
                d.hits.push((rect(x, area.y + y, 66.0, oh), Hit::OfflineAvatar(*k)));
            }
        }
        x += w;
    }
    let ix = area.x + tw + 16.0;
    info(gpu, v, s, ix, area.y, (area.right() - others_w - 12.0 - ix).max(0.0), 38.0, 1.1)?;
    Ok(())
}

/// Colonne de la rangée verticale du bandeau : largeur, puis (haut, (largeur, hauteur, en direct, rang)).
type Column = (f64, Vec<(f64, (f64, f64, bool, usize))>);

/// Personne en direct : état calme, puis les photos des chaînes suivies au centre ; le tout centré verticalement.
fn nobody(gpu: &Gpu, v: &View, area: Rect, offline: &[Offline], d: &mut Drawn) -> Result<()> {
    let hint =
        if offline.len() == 1 { "Ta chaîne est hors ligne".to_owned() } else { format!("Tes {} chaînes sont hors ligne", offline.len()) };
    let state_h = crate::spotify::empty_state_height(area.width, "Personne n'est en direct", Some(&hint))?;
    let oh = offline_avatar_height()?;
    let per = (((area.width + 0.01) / 70.0).floor() as usize).max(1);
    let rows = offline.len().div_ceil(per);
    let row_h = rows as f64 * (oh + 6.0);
    let total = state_h + 4.0 + row_h;
    d.max_scroll = (total - area.height).max(0.0);
    let y = area.y + ((area.height - total) / 2.0).max(0.0) - v.scroll.clamp(0.0, d.max_scroll);
    empty_state(gpu, rect(area.x, y, area.width, state_h), "live", "Personne n'est en direct", Some(&hint), true)?;
    // rangée centrée (WrapPanel centré : chaque ligne au milieu)
    for r in 0..rows {
        let n = (offline.len() - r * per).min(per);
        let x0 = area.x + (area.width - n as f64 * 70.0) / 2.0;
        for i in 0..n {
            let k = r * per + i;
            let (x, yy) = (x0 + i as f64 * 70.0, y + state_h + 4.0 + r as f64 * (oh + 6.0));
            offline_avatar(gpu, &offline[k], x, yy)?;
            d.hits.push((rect(x, yy, 66.0, oh), Hit::OfflineAvatar(k)));
        }
    }
    Ok(())
}
