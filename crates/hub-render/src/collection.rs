//! Onglets et contenu défilant des cartes Lanceur et Notifications.
use crate::{
    glass::{rf, rgba, rounded, solid},
    smoked,
    spotify::ui,
    text::{draw_text, measure},
    widgets::{draw_header, header_height},
    Gpu,
};
use hub_core::{
    color::Color,
    layout::TextStyle,
    primitives::{rect, Rect},
    text_style::weight,
};
use std::collections::BTreeMap;
use windows::{core::Result, Win32::Graphics::Direct2D::*};

pub struct Item<'a> {
    pub name: &'a str,
    pub app_id: &'a str,
    pub detail: &'a str,
    pub age: &'a str,
    pub icon: Option<&'a ID2D1Bitmap1>,
    pub marked: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Tab(usize),
    Item(usize),
    Action(usize),
    Clear,
    Allow,
    Search,
}
#[derive(Default)]
pub struct Drawn {
    pub hits: Vec<(Rect, Hit)>,
    pub max_scroll: f64,
}
pub struct View<'a> {
    pub styles: &'a BTreeMap<String, TextStyle>,
    pub notices: bool,
    pub tabs: &'a [String],
    pub active: usize,
    pub items: &'a [Item<'a>],
    pub hover: Option<Hit>,
    pub scroll: f64,
    pub status: &'a str,
    pub allow: bool,
    pub search: Option<&'a str>,
}
/// Pictogrammes de secours pour les applications système dont Windows masque le logo.
fn system_symbol(id: &str, notification: Option<&str>) -> Option<&'static str> {
    // Le nom d'un groupe peut se terminer par « · 2 ⌄ ». Limiter le repli
    // par libellé aux notifications, jamais aux raccourcis du lanceur.
    let package = id.strip_prefix("app:").unwrap_or(id).split(['_', '!']).next()?.to_ascii_lowercase();
    Some(match package.as_str() {
        "microsoft.screensketch" | "microsoft.windows.camera" | "microsoft.windows.photos" => "camera",
        "microsoft.sechealthui"
        | "microsoft.windows.sechealthui"
        | "windows.systemtoast.securityandmaintenance"
        | "windows.systemtoast.securitycenter"
        | "windows.defender" => "lock",
        "microsoft.windowsalarms" => "clock",
        "microsoft.windowsnotepad" => "note",
        "microsoft.windowscalculator" => "apps",
        _ if notification
            .is_some_and(|label| matches!(label.split('·').next().unwrap_or("").trim(), "Sécurité Windows" | "Windows Security")) =>
        {
            "lock"
        }
        _ => return None,
    })
}
fn panel(g: &Gpu, r: Rect, radius: f64, selected: bool) -> Result<()> {
    if smoked::active() && !selected {
        return smoked::control_panel(g, r, radius);
    }
    // SAFETY: dessin entre BeginDraw et EndDraw.
    unsafe { g.dc.FillRoundedRectangle(&rounded(r, radius), &solid(&g.dc, rgba(if selected { 226 } else { 26 }, 255, 255, 255))?) }
    Ok(())
}
fn pill(g: &Gpu, r: Rect, text: &str, on: bool) -> Result<()> {
    panel(g, r, r.height / 2., on)?;
    let mut s = ui(12., weight::MEDIUM, 1.);
    if on {
        s.color = Color::rgb(24, 25, 29);
    }
    let (w, h) = measure(text, &s)?;
    draw_text(g, text, &s, r.x + ((r.width - w) / 2.).max(5.), r.y + (r.height - h) / 2., Some((r.width - 10.).max(1.)))
}
pub fn draw(g: &Gpu, r: Rect, v: &View) -> Result<Drawn> {
    let mut d = Drawn::default();
    let (title, icon) = if v.notices { ("Notifications", "bell") } else { ("Lanceur", "apps") };
    draw_header(g, r.x, r.y, v.styles, title, icon, Color::rgb(85, 139, 220), None)?;
    let mut y = r.y + header_height(v.styles);
    let action = if v.allow {
        Some(("Autoriser", Hit::Allow))
    } else if !v.notices {
        Some(("Rechercher", Hit::Search))
    } else if !v.items.is_empty() {
        Some(("Effacer…", Hit::Clear))
    } else {
        None
    };
    if let Some((label, hit)) = action {
        if r.width < 225. {
            y += 26.;
        }
        let b = rect(r.right() - 94., y - 32., 94., 24.);
        pill(g, b, label, v.hover == Some(hit))?;
        d.hits.push((b, hit));
    }
    if let Some(q) = v.search {
        let b = rect(r.x, y, r.width, 28.);
        panel(g, b, 10., false)?;
        draw_text(g, &format!("{q}│"), &ui(13., weight::NORMAL, 1.), r.x + 10., y + 5., Some((r.width - 20.).max(1.)))?;
        y += 35.;
    }
    let mut x = r.x;
    let tabs = if v.notices && v.items.is_empty() && v.tabs.len() <= 1 { &v.tabs[..0] } else { v.tabs };
    for (i, t) in tabs.iter().enumerate() {
        let w = (measure(t, &ui(12., weight::MEDIUM, 1.))?.0 + 22.).min(r.width);
        if x > r.x && x + w > r.right() {
            y += 32.;
            x = r.x;
        }
        let b = rect(x, y, w, 26.);
        pill(g, b, t, i == v.active || v.hover == Some(Hit::Tab(i)))?;
        d.hits.push((b, Hit::Tab(i)));
        x += w + 6.;
    }
    if !tabs.is_empty() {
        y += 35.;
    }
    let area = rect(r.x, y, r.width, (r.bottom() - y).max(0.));
    if area.height < 1. || area.width < 1. {
        return Ok(d);
    }
    if v.items.is_empty() {
        let hint = (v.notices && v.status == "Aucune notification" && area.height >= 110. && area.width >= 200.)
            .then_some("Les notifications Windows apparaîtront ici.");
        crate::spotify::empty_state(g, area, icon, v.status, hint, false)?;
        return Ok(d);
    }
    let cols = if v.notices { 1 } else { ((area.width / 77.).floor() as usize).max(1).min(v.items.len().max(1)) };
    let cw = area.width / cols as f64;
    let ch = if v.notices {
        62.
    } else if area.height >= 150. && area.height < 164. {
        area.height / 2.
    } else {
        82.
    };
    d.max_scroll = (v.items.len().div_ceil(cols) as f64 * ch - area.height).max(0.);
    let offset = v.scroll.clamp(0., d.max_scroll)
        - if v.notices { 0. } else { ((area.height - v.items.len().div_ceil(cols) as f64 * ch) * 0.5).max(0.) };
    // SAFETY: la découpe est retirée même si le dessin échoue.
    unsafe { g.dc.PushAxisAlignedClip(&rf(area), D2D1_ANTIALIAS_MODE_ALIASED) }
    let result = (|| -> Result<()> {
        for (i, item) in v.items.iter().enumerate() {
            let x = r.x + (i % cols) as f64 * cw;
            let y = area.y + (i / cols) as f64 * ch - offset;
            if y >= area.bottom() || y + ch <= area.y {
                continue;
            }
            let b = rect(x + 1., y + 1., (cw - 2.).max(1.), ch - 4.);
            if v.notices && i > 0 {
                // SAFETY: filet dans la découpe active.
                unsafe { g.dc.FillRectangle(&rf(rect(x + 4., y, (cw - 8.).max(1.), 1.)), &solid(&g.dc, rgba(26, 255, 255, 255))?) }
            }
            if v.hover == Some(Hit::Item(i)) {
                panel(g, b, 12., false)?;
            }
            let tile = if v.notices { rect(x + 4., y + 10., 36., 36.) } else { rect(x + (cw - 46.) / 2., y + 6., 46., 46.) };
            panel(g, tile, 12., false)?;
            if let Some(img) = item.icon {
                // SAFETY: bitmap du contexte actif.
                unsafe {
                    g.dc.DrawBitmap(
                        img,
                        Some(&rf(rect(tile.x + 4., tile.y + 4., tile.width - 8., tile.height - 8.))),
                        1.,
                        D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                        None,
                        None,
                    )
                }
            } else if let Some(icon) = system_symbol(item.app_id, v.notices.then_some(item.name)) {
                let size = tile.width * 0.52;
                let inset = (tile.width - size) * 0.5;
                crate::icons::draw_icon(g, icon, tile.x + inset, tile.y + inset, size, None)?;
            } else {
                let letter = item.name.chars().next().unwrap_or('?').to_uppercase().to_string();
                let s = ui(18., weight::MEDIUM, 1.);
                let (w, h) = measure(&letter, &s)?;
                draw_text(g, &letter, &s, tile.x + (tile.width - w) / 2., tile.y + (tile.height - h) / 2., None)?;
            }
            let label = ui(
                if v.notices {
                    14.
                } else if smoked::active() {
                    13.
                } else {
                    12.
                },
                weight::SEMI_BOLD,
                1.,
            );
            let mut action = rect(x + cw - 32., y, 32., 32.);
            if v.notices {
                let age = ui(if smoked::active() { 12. } else { 11. }, weight::NORMAL, 0.78);
                let aw = measure(item.age, &age)?.0;
                draw_text(g, item.name, &label, x + 50., y + 7., Some((cw - 92. - aw).max(1.)))?;
                draw_text(g, item.age, &age, x + cw - 36. - aw, y + 9., None)?;
                draw_text(
                    g,
                    item.detail,
                    &ui(if smoked::active() { 13. } else { 12. }, weight::NORMAL, 0.85),
                    x + 50.,
                    y + 29.,
                    Some((cw - 86.).max(1.)),
                )?;
                action.y += 11.;
            } else {
                let w = measure(item.name, &label)?.0.min(cw - 6.);
                draw_text(g, item.name, &label, x + (cw - w) / 2., y + 57., Some(w.max(1.)))?;
            }
            let symbol = if v.notices {
                "×"
            } else if item.marked {
                "★"
            } else {
                "☆"
            };
            let s = ui(16., weight::NORMAL, if v.hover == Some(Hit::Action(i)) || item.marked { 1. } else { 0.65 });
            let (sw, sh) = measure(symbol, &s)?;
            draw_text(g, symbol, &s, action.x + (32. - sw) / 2., action.y + (32. - sh) / 2., None)?;
            for (hit, bounds) in [(Hit::Action(i), action), (Hit::Item(i), b)] {
                let top = bounds.y.max(area.y);
                let h = bounds.bottom().min(area.bottom()) - top;
                if h > 0. {
                    d.hits.push((rect(bounds.x, top, bounds.width, h), hit));
                }
            }
        }
        Ok(())
    })();
    // SAFETY: correspond au PushAxisAlignedClip ci-dessus.
    unsafe { g.dc.PopAxisAlignedClip() }
    result?;
    Ok(d)
}

#[test]
fn notification_securite_sans_logo() {
    assert_eq!(system_symbol("Windows.SystemToast.SecurityCenter", None), Some("lock"));
    assert_eq!(system_symbol("", Some("Sécurité Windows  ·  2  ⌄")), Some("lock"));
    assert_eq!(system_symbol("unknown", Some("Windows Security")), Some("lock"));
    assert_eq!(system_symbol("site:example.org", None), None);
    assert_eq!(system_symbol("", Some("Sécurité Windows autre")), None);
}
