//! Navigation du Hub. Les fenêtres superposées n'ont pas accès au fond flouté des cartes.
//! Une teinte plus dense maintient la lisibilité au-dessus de n'importe quelle application.
use crate::dialog::{self, line_height, style, EditView, Picker};
use crate::glass::{rgba, rounded, solid, Card};
use crate::icons::{draw_icon, draw_path};
use crate::smoked::{control_panel, draw_smoked, ellipse_light};
use crate::text::draw_text;
use crate::Gpu;
use hub_core::{
    color::Color,
    primitives::{rect, Point, Rect, Size},
    theme::GlassTheme,
    WidgetStyle,
};
use windows::core::Result;

const SOFT: Color = Color::rgb(204, 210, 215);
/// Aperçu autonome sans accès aux comptes, fichiers ni notifications.
pub fn preview(g: &Gpu, item: &hub_core::catalog::WidgetType, t: &hub_core::clock::LocalTime) -> Result<()> {
    let x = 352.;
    fill(g, rect(x, 0., 300., 258.), 21., [247, 33, 32, 43])?;
    control_panel(g, rect(x, 0., 300., 258.), 21.)?;
    let label = |s: &str, y, pt, weight, c| draw_text(g, s, &style(pt, weight, c), x + 23., y, Some(254.));
    label("APERÇU", 17., 11., 600, crate::settings::accent())?;
    let b = rect(x + 15., 43., 270., 163.);
    fill(g, b, 16., [135, 21, 21, 30])?;
    control_panel(g, b, 16.)?;
    crate::brands::widget_icon(g, item.name, item.icon, x + 27., 56., 18., SOFT)?;
    draw_text(g, item.name, &style(13., 600, Color::WHITE), x + 54., 56., Some(221.))?;
    let line = |s: &str, y, pt, c| draw_text(g, s, &style(pt, 500, c), x + 29., y, Some(242.));
    let bar = |y, p: f64| {
        fill(g, rect(x + 29., y, 240., 4.), 2., [42, 255, 255, 255])?;
        fill(g, rect(x + 29., y, 240. * p, 4.), 2., crate::settings::accent_rgba(255))
    };
    let time = hub_core::clock::time_text(t, false, false);
    let date = hub_core::clock::date_text(t);
    match item.id {
        "world" | "clock" | "clockweather" | "calendar" => {
            let title = match item.id {
                "clockweather" => format!("{time}   18°"),
                "calendar" => format!("{} {}", t.day, hub_core::clock::MONTHS[t.month as usize - 1]),
                _ => time,
            };
            line(&title, 91., 32., Color::WHITE)?;
            line(&date, 146., 15., SOFT)?;
        }
        "pc" => {
            for (i, (s, p)) in
                [("Processeur     34 %", 0.34), ("Mémoire         68 %", 0.68), ("Carte graphique    42 %", 0.42)].into_iter().enumerate()
            {
                let y = 84. + i as f64 * 36.;
                line(s, y, 12., Color::WHITE)?;
                bar(y + 21., p)?;
            }
        }
        "spotify" | "system" | "timer" => {
            let (s, sub, p) = match item.id {
                "timer" => ("18:45", "sur 25 minutes", 0.75),
                "system" => ("Casque", "Volume   65 %", 0.65),
                _ => ("Horizon", "Alix   ·   1:25 / 3:58", 0.36),
            };
            line(s, 88., 23., Color::WHITE)?;
            line(sub, 123., 13., SOFT)?;
            bar(161., p)?;
        }
        "apps" | "launcher" | "sites" => {
            for (i, key) in ["spotify", "twitch", "youtube"].into_iter().enumerate() {
                if let Some(a) = hub_core::catalog::find(key) {
                    let l = x + 26. + i as f64 * 85.;
                    control_panel(g, rect(l, 92., 76., 82.), 13.)?;
                    crate::brands::widget_icon(g, a.name, a.icon, l + 24., 105., 28., SOFT)?;
                    draw_text(g, a.name, &style(12., 500, Color::WHITE), l + 14., 143., Some(61.))?;
                }
            }
        }
        _ => {
            let rows = match item.id {
                "notes" => ["À faire", "Préparer la réunion", "Envoyer les photos"],
                "notifications" => ["Réunion dans 30 min", "Suivi du projet · 18 h", "Téléchargement terminé"],
                "weather" => ["Paris    18°", "Éclaircies · 14° / 21°", "Vent 12 km/h"],
                "spotify-lyrics" => ["Paroles synchronisées", "La ligne en cours", "La ligne suivante"],
                "discord" => ["12 en ligne", "Vocal · Gaming", "Alex, Léa et 2 autres"],
                "twitch" => ["EN DIRECT", "Course en monde ouvert", "NeoTrack · 1,2 k spectateurs"],
                _ => ["Nouvelle vidéo", "Traversée de la côte ouest", "Atlas · 173 k vues"],
            };
            for (i, s) in rows.iter().enumerate() {
                line(s, 91. + i as f64 * 31., if i == 1 { 16. } else { 13. }, if i == 1 { Color::WHITE } else { SOFT })?;
            }
        }
    }
    label("Exemple    ·    Entrée pour ajouter", 220., 13., 400, SOFT)
}

pub fn private_background(g: &Gpu, v: Size) -> Result<()> {
    fill(g, rect(0., 0., v.width, v.height), 0., [255, 20, 19, 29])
}
pub fn private_card(g: &Gpu, r: Rect) -> Result<()> {
    fill(g, r, 18., [255, 43, 41, 56])
}
pub const ICONS: [&str; 5] = ["move", "plus", "layout", "gear", "close"];

pub(crate) fn fill(g: &Gpu, r: Rect, radius: f64, color: [u8; 4]) -> Result<()> {
    let [a, red, green, blue] = color;
    // SAFETY: appel dans une frame Direct2D.
    unsafe { g.dc.FillRoundedRectangle(&rounded(r, radius), &solid(&g.dc, rgba(a, red, green, blue))?) }
    Ok(())
}

pub(crate) fn panel(g: &Gpu, size: Size, radius: f64) -> Result<()> {
    // Les menus sans capture ont besoin de 85 % de couverture, même si la teinte des cartes évolue.
    let style = WidgetStyle {
        background: "#272A2E".into(),
        opacity: 0.85 * 0.08 / crate::smoked::TINT_OPACITY,
        corner_radius: radius,
        ..Default::default()
    };
    draw_smoked(
        g,
        &Card {
            bounds: rect(0., 0., size.width, size.height),
            style: &style,
            theme: &GlassTheme::default(),
            backdrop: None,
            sample: Rect::default(),
            advanced: false,
            pointer: Point::default(),
            highlight: 0.,
        },
    )
}

pub fn tool(v: Size, i: usize) -> Rect {
    rect(v.width - 216. + 40. * i as f64, 8., 40., 40.)
}

pub fn toolbar(g: &Gpu, v: Size, edit: bool, hover: Option<usize>) -> Result<()> {
    let start = tool(v, 0);
    let b = rect(start.x, start.y, 200., 40.);
    // Éviter les passes d'ombre du panneau complet à chaque image du Hub.
    fill(g, b, 20., [185, 39, 42, 46])?;
    control_panel(g, b, 20.)?;
    for (x, y) in [(0.36, b.y + 0.6), (0.61, b.bottom() - 0.6)] {
        ellipse_light(&g.dc, rect(b.x + x * b.width - 38., y - 2., 76., 4.), 0.32)?;
    }
    for (i, icon) in ICONS.iter().enumerate() {
        let r = tool(v, i);
        if hover == Some(i) || (i == 0 && edit) {
            control_panel(g, rect(r.x + 3., r.y + 3., 34., 34.), 17.)?;
        }
        let size = if i == 4 { 14. } else { 18. };
        let pad = (40. - size) / 2.;
        draw_icon(g, icon, r.x + pad, r.y + pad, size, None)?;
    }
    Ok(())
}

pub const SEARCH_PAD: f64 = 8.;
pub fn category(id: &str) -> (usize, &'static str) {
    match id {
        "tapo" | "clock" | "clockweather" | "weather" | "timer" | "calendar" => (0, "Quotidien"),
        "photos" | "spotify" | "spotify-lyrics" | "music" | "youtube" | "twitch" | "discord" => (1, "Multimédia"),
        "files" | "reminders" | "apps" | "launcher" | "sites" | "notes" => (2, "Productivité"),
        _ => (3, "Système"),
    }
}
pub fn search_area() -> Rect {
    let r = Picker::glass_search();
    rect(r.x + 20., r.y, r.width - 20., r.height)
}
const ROW: f64 = 36.;
const PAGE: usize = 9;
pub struct PickerList {
    bounds: Rect,
    rows: Vec<(usize, Option<&'static str>, Rect)>,
    total: usize,
}
impl PickerList {
    pub fn inner(&self) -> Rect {
        self.bounds
    }
    pub fn visible(&self) -> usize {
        self.rows.len()
    }
    pub fn max_scroll(&self) -> usize {
        self.total.saturating_sub(PAGE)
    }
    pub fn scrolls(&self) -> bool {
        self.total > PAGE
    }
    pub fn row_at(&self, p: Point) -> Option<usize> {
        self.rows.iter().find(|(_, _, r)| r.contains(p)).map(|row| row.0)
    }
}
impl Picker<'_> {
    pub fn glass_search() -> Rect {
        rect(17., 56., 304., 40.)
    }
    pub fn glass_list(&self) -> PickerList {
        let mut y = 104.;
        let mut prev = None;
        let mut visible = Vec::new();
        for (i, (_, label)) in self.rows.iter().enumerate().skip(self.scroll).take(PAGE) {
            let group = if self.query.trim().is_empty() {
                hub_core::catalog::ALL.iter().find(|w| w.name == *label).map(|w| category(w.id).1)
            } else {
                None
            };
            let heading = group.filter(|_| group != prev);
            prev = group;
            if heading.is_some() {
                y += 27.;
            }
            visible.push((i, heading, rect(17., y, if self.rows.len() > PAGE { 296. } else { 304. }, ROW)));
            y += ROW;
        }
        PickerList { bounds: rect(17., 104., 304., y - 104.), rows: visible, total: self.rows.len() }
    }
    pub fn glass_size(&self) -> Size {
        let height = if self.rows.is_empty() {
            262.
        } else if self.rows.len() > PAGE && self.query.trim().is_empty() {
            104. + ROW * PAGE as f64 + 81. + 16.
        } else {
            self.glass_list().inner().bottom() + 16.
        };
        Size { width: 338., height }
    }
    pub fn clear_search_rect(&self) -> Rect {
        let r = self.glass_list().inner();
        rect(r.x + (r.width - 164.) / 2., r.y + 86., 164., 36.)
    }
    pub fn draw_glass(&self, g: &Gpu, scroll: (f64, f64)) -> Result<()> {
        let size = self.glass_size();
        panel(g, size, 21.)?;
        draw_text(g, "Ajouter", &style(18., 600, Color::WHITE), 19., 24. - line_height(18.) / 2., None)?;
        let close = dialog::close_button(size);
        if self.close_hover {
            control_panel(g, close, 13.)?;
        }
        draw_icon(g, "close", close.x + 7., close.y + 7., 12., None)?;
        let r = Self::glass_search();
        control_panel(g, r, 13.)?;
        if !self.query.is_empty() {
            fill(g, rect(r.x + 10., r.bottom() - 2., r.width - 20., 2.), 1., crate::settings::accent_rgba(210))?;
        }
        draw_icon(g, "search", r.x + 12., r.y + (r.height - 14.) / 2., 14., Some(SOFT))?;
        if self.query.is_empty() {
            draw_text(g, "Rechercher…", &style(13., 400, SOFT), r.x + 38., r.y + 12., None)?;
        }
        dialog::draw_edit_content(g, search_area(), self.query, SEARCH_PAD, &EditView { caret: self.caret, scroll, ..Default::default() })?;
        let list = self.glass_list();
        let inner = list.inner();
        if self.rows.is_empty() {
            let b = self.clear_search_rect();
            draw_icon(g, "search", b.x + 70., inner.y + 13., 24., Some(SOFT))?;
            for (label, y) in [("Aucun widget trouvé", inner.y + 47.), ("Effacer la recherche", b.y + 9.)] {
                if y > b.y {
                    control_panel(g, b, 10.)?;
                }
                let st = style(13., 500, Color::WHITE);
                let w = crate::text::measure(label, &st)?.0;
                draw_text(g, label, &st, b.x + (b.width - w) / 2., y, None)?;
            }
            return Ok(());
        }
        let rh = ROW;
        for &(i, heading, row) in &list.rows {
            let (icon, label) = self.rows[i];
            let (y, width) = (row.y, row.width);
            if let Some(title) = heading {
                draw_text(g, title, &style(12., 600, crate::settings::accent()), inner.x + 8., y - 22., None)?;
            }
            if self.hover == Some(i) {
                control_panel(g, rect(inner.x, y, width, rh), 11.)?;
            }
            draw_icon(g, "plus", inner.x + width - 24., y + (rh - 12.) / 2., 12., None)?;
            crate::brands::widget_icon(g, label, icon, inner.x + 8., y + (rh - 18.) / 2., 18., SOFT)?;
            draw_text(g, label, &style(13., 400, Color::WHITE), inner.x + 36., y + (rh - line_height(13.)) / 2., Some(width - 66.))?;
        }
        if list.scrolls() {
            let h = inner.height * list.visible() as f64 / self.rows.len() as f64;
            let y = inner.y + (inner.height - h) * self.scroll as f64 / list.max_scroll().max(1) as f64;
            fill(g, rect(inner.right() - 3., y, 3., h), 1.5, [78, 255, 255, 255])?;
        }
        Ok(())
    }
}

pub struct Menu<'a> {
    pub items: &'a [(&'a str, bool)],
    pub hover: Option<usize>,
}

impl Menu<'_> {
    fn pilot(&self) -> bool {
        self.items.len() == 13 && self.items[7].0 == "Personnaliser"
    }
    fn row(&self, i: usize) -> Rect {
        if !self.pilot() {
            return rect(6., 6. + i as f64 * 40., 206., 40.);
        }
        rect(6., 30. + 31. * i as f64 + if i >= 4 { 25. } else { 0. } + if i >= 7 { 9. } else { 0. }, 206., 31.)
    }
    pub fn size(&self) -> Size {
        Size { width: 218., height: self.row(self.items.len()).y + 6. }
    }
    pub fn item_at(&self, p: Point) -> Option<usize> {
        let s = self.size();
        if p.x < 6. || p.x >= s.width - 6. || p.y < 6. || p.y >= s.height - 6. {
            return None;
        }
        (0..self.items.len()).find(|&i| {
            let row = self.row(i);
            p.y >= row.y && p.y < row.y + row.height
        })
    }
    pub fn draw(&self, g: &Gpu) -> Result<()> {
        panel(g, self.size(), 19.)?;
        for (i, &(label, danger)) in self.items.iter().enumerate() {
            let row = self.row(i);
            let y = row.y;
            let h = row.height;
            if self.pilot() && matches!(i, 0 | 4) {
                draw_text(g, if i == 0 { "Taille" } else { "Apparence" }, &style(12., 500, SOFT), 19., y - 20., None)?;
            }
            if self.pilot() && i == 7 {
                fill(g, rect(16., y - 5., 186., 1.), 0., [35, 255, 255, 255])?;
            }
            if danger {
                fill(g, rect(16., y, 186., 1.), 0., [35, 255, 255, 255])?;
            }
            if self.hover == Some(i) {
                control_panel(g, rect(6., y + 2., 206., h - 4.), 12.)?;
            }
            let color = if danger { Color::rgb(255, 173, 164) } else { Color::WHITE };
            let path = match label {
                "Dupliquer" => "M8,8 H21 V21 H8 Z M5,16 H3 V3 H16 V5",
                "Mettre devant" => "M3,10 H14 V21 H3 Z M7,6 V3 H21 V17 H18 M10,13 L19,4 M12,4 H19 V11",
                "Modifier les widgets" => hub_core::icons::get("move"),
                "Personnaliser" => "M3 6 H21 M3 12 H21 M3 18 H21 M8 3 V9 M15 9 V15 M9 15 V21",
                "Retirer" | "Supprimer" => "M3,6 H21 M9,6 V3 H15 V6 M5,6 L7,21 H17 L19,6 M10,10 V17 M14,10 V17",
                "Quitter" => "M12,2 V11 M6,5 A9,9 0 1 0 18,5",
                _ => hub_core::icons::get("gear"),
            };
            if self.pilot() && i < 7 {
                if label.starts_with('✓') {
                    draw_path(g, "M2 12 L9 19 L22 4", 20., y + 10., 12., Some(crate::settings::accent()))?;
                }
            } else {
                draw_path(g, path, 19., y + (h - 14.) / 2., 14., Some(if danger { color } else { SOFT }))?;
            }
            draw_text(
                g,
                label.trim_start_matches("✓ "),
                &style(14., 400, color),
                if self.pilot() { 45. } else { 49. },
                y + (h - line_height(14.)) / 2.,
                Some(if self.pilot() { 164. } else { 155. }),
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn last_result_and_empty_search() {
        let rows = [("clock", "Horloge"); 24];
        let mut p = Picker { rows: &rows, query: "", caret: None, scroll: 0, hover: None, close_hover: false };
        p.scroll = p.glass_list().max_scroll();
        let list = p.glass_list();
        let r = list.inner();
        assert_eq!(list.row_at(Point { x: r.x + 18., y: r.bottom() - 1. }), Some(23));
        assert_eq!(list.row_at(Point { x: r.right() - 1., y: r.bottom() - 1. }), None);
        p.rows = &[];
        p.scroll = 0;
        assert_eq!(p.glass_list().row_at(Point { x: r.x + 18., y: r.y + 10. }), None);
        assert!(p.glass_size().height > r.y + ROW);
    }
    #[test]
    fn catalog_fits_every_scroll_position() {
        let mut items: Vec<_> = hub_core::catalog::addable().collect();
        items.sort_by_key(|t| category(t.id).0);
        let rows: Vec<_> = items.iter().map(|t| (t.icon, t.name)).collect();
        let mut p = Picker { rows: &rows, query: "", caret: None, scroll: 0, hover: None, close_hover: false };
        for start in 0..=p.glass_list().max_scroll() {
            p.scroll = start;
            let list = p.glass_list();
            assert!(list.inner().bottom() <= p.glass_size().height - 16.);
            for &(i, _, r) in &list.rows {
                assert_eq!(list.row_at(Point { x: r.x + 8., y: r.y + 18. }), Some(i));
            }
        }
    }
    #[test]
    fn headers_are_not_clickable() {
        let rows = [("clock", "Horloge"), ("music", "Spotify")];
        let mut p = Picker { rows: &rows, query: "", caret: None, scroll: 0, hover: None, close_hover: false };
        let list = p.glass_list();
        let pt = Point { x: 50., y: list.inner().y + 10. };
        assert_eq!(list.row_at(pt), None);
        assert_eq!(list.row_at(Point { x: 50., y: pt.y + 27. }), Some(0));
        p.query = "o";
        assert_eq!(p.glass_list().row_at(pt), Some(0));
    }
    #[test]
    fn menu_bounds() {
        let m = Menu { items: &[("A", false), ("B", true)], hover: None };
        for (y, hit) in [(5., None), (6., Some(0)), (46., Some(1)), (86., None)] {
            assert_eq!(m.item_at(Point { x: 24., y }), hit);
        }
    }
    #[test]
    fn tools_fit() {
        let v = Size { width: 1280., height: 720. };
        for i in 1..5 {
            assert_eq!(tool(v, i - 1).right(), tool(v, i).x);
        }
        assert_eq!(tool(v, 4).right(), v.width - 16.);
    }
}
