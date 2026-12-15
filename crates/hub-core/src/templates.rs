//! Modèles d'agencement (`LayoutTemplates.cs`) : rangent les widgets existants sur l'écran actuel.
//! Chaque widget a un poids de hauteur ; une colonne vide disparaît et les autres s'élargissent.

use crate::layout::WidgetInstance;
use crate::primitives::{rect, Rect, Size};
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateKind {
    Columns,
    Balanced,
    Grid,
}

/// Une colonne : largeur relative et types acceptés (`None` = tout le reste).
#[derive(Clone, Copy, Debug)]
pub struct TemplateColumn {
    pub weight: f64,
    pub types: Option<&'static [&'static str]>,
}

#[derive(Clone, Copy, Debug)]
pub struct LayoutTemplate {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub kind: TemplateKind,
    pub columns: &'static [TemplateColumn],
    pub top_bar: Option<&'static [&'static str]>,
}

const INFO: &[&str] = &[
    "clock",
    "clockweather",
    "weather",
    "calendar",
    "music",
    "spotify",
    "spotify-lyrics",
    "spotify-lyrics",
    "timer",
    "pc",
    "system",
    "notes",
];
const ORDER: &[&str] = &[
    "clock",
    "clockweather",
    "weather",
    "calendar",
    "music",
    "spotify",
    "timer",
    "pc",
    "system",
    "notes",
    "youtube",
    "twitch",
    "launcher",
    "apps",
    "sites",
    "notifications",
];
const WEIGHTS: &[(&str, f64)] = &[
    ("clock", 1.0),
    ("clockweather", 1.9),
    ("weather", 1.0),
    ("calendar", 1.8),
    ("music", 1.8),
    ("spotify", 4.0),
    ("spotify-lyrics", 2.6),
    ("timer", 1.2),
    ("pc", 1.2),
    ("system", 1.4),
    ("notes", 1.1),
    ("youtube", 4.0),
    ("twitch", 1.8),
    ("launcher", 1.6),
    ("apps", 1.0),
    ("sites", 1.0),
    ("notifications", 2.0),
];

const fn col(weight: f64, types: Option<&'static [&'static str]>) -> TemplateColumn {
    TemplateColumn { weight, types }
}
const YT: &[&str] = &["youtube"];
const STANDARD: &[TemplateColumn] = &[col(3.0, Some(INFO)), col(6.0, Some(YT)), col(3.0, None)];

pub const ALL: &[LayoutTemplate] = &[
    LayoutTemplate {
        id: "columns",
        name: "Trois colonnes",
        description: "Infos à gauche, vidéos au centre, raccourcis à droite",
        kind: TemplateKind::Columns,
        columns: STANDARD,
        top_bar: None,
    },
    LayoutTemplate {
        id: "topbar",
        name: "Barre en haut",
        description: "Horloge, météo et raccourcis sur une ligne en haut",
        kind: TemplateKind::Columns,
        columns: STANDARD,
        top_bar: Some(&["clock", "clockweather", "weather", "apps", "sites"]),
    },
    LayoutTemplate {
        id: "media",
        name: "Vidéos à gauche",
        description: "Grande zone vidéo à gauche, le reste sur deux colonnes",
        kind: TemplateKind::Columns,
        columns: &[col(6.0, Some(&["youtube", "twitch"])), col(3.0, Some(INFO)), col(3.0, None)],
        top_bar: None,
    },
    LayoutTemplate {
        id: "balanced",
        name: "Colonnes équilibrées",
        description: "Quatre colonnes de même hauteur remplies au mieux",
        kind: TemplateKind::Balanced,
        columns: &[],
        top_bar: None,
    },
    LayoutTemplate {
        id: "grid",
        name: "Grille",
        description: "Toutes les cartes de la même taille",
        kind: TemplateKind::Grid,
        columns: &[],
        top_bar: None,
    },
];

pub fn weight(kind: &str) -> f64 {
    WEIGHTS.iter().find(|(k, _)| *k == kind).map_or(1.2, |&(_, w)| w)
}

fn rank(kind: &str) -> usize {
    ORDER.iter().position(|k| *k == kind).unwrap_or(ORDER.len())
}

fn cmp_f(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

/// Rectangle de chaque widget (même ordre que `widgets`, unités indépendantes du DPI) ; vide si rien à placer.
pub fn arrange(t: &LayoutTemplate, widgets: &[WidgetInstance], screen: Size) -> Vec<Rect> {
    let mut result = vec![Rect::default(); widgets.len()];
    if widgets.is_empty() || screen.width <= 0.0 || screen.height <= 0.0 {
        return Vec::new();
    }
    let k = screen.width / 2560.0;
    let gap = 10f64.max(16.0 * k);
    let side = 16f64.max(32.0 * k);
    let top = 60f64.max(80.0 * k); // en haut : place pour les boutons
    let mut area = rect(side, top, 1f64.max(screen.width - 2.0 * side), 1f64.max(screen.height - top - side));
    let ty = |i: &usize| widgets[*i].kind.as_str();
    // ordre stable et lisible
    let mut ordered: Vec<usize> = (0..widgets.len()).collect();
    ordered.sort_by(|a, b| rank(ty(a)).cmp(&rank(ty(b))).then(cmp_f(widgets[*a].y, widgets[*b].y)));

    match t.kind {
        TemplateKind::Grid => {
            let n = ordered.len();
            let cols = 1usize.max((n as f64 * area.width / area.height).sqrt().ceil() as usize);
            let rows = n.div_ceil(cols);
            let cw = (area.width - (cols - 1) as f64 * gap) / cols as f64;
            let rh = (area.height - (rows - 1) as f64 * gap) / rows as f64;
            for (i, &w) in ordered.iter().enumerate() {
                result[w] = rect(area.x + (i % cols) as f64 * (cw + gap), area.y + (i / cols) as f64 * (rh + gap), cw, rh);
            }
        }
        TemplateKind::Balanced => {
            let mut columns: Vec<Vec<usize>> = vec![Vec::new(); 4.min(ordered.len())];
            let mut by_weight = ordered.clone();
            by_weight.sort_by(|a, b| cmp_f(weight(ty(b)), weight(ty(a))).then(rank(ty(a)).cmp(&rank(ty(b)))));
            for w in by_weight {
                let sum = |c: &Vec<usize>| c.iter().map(|i| weight(ty(i))).sum::<f64>();
                // MinBy : la première colonne la plus légère
                let mut target = 0;
                for (ci, c) in columns.iter().enumerate() {
                    if sum(c) < sum(&columns[target]) {
                        target = ci;
                    }
                }
                columns[target].push(w);
            }
            let cols = columns
                .into_iter()
                .map(|mut c| {
                    c.sort_by(|a, b| rank(ty(a)).cmp(&rank(ty(b))).then(cmp_f(widgets[*a].y, widgets[*b].y)));
                    (1.0, c)
                })
                .collect();
            place_columns(cols, area, gap, widgets, &mut result);
        }
        TemplateKind::Columns => {
            let mut bar = Vec::new();
            let mut cols: Vec<(f64, Vec<usize>)> = t.columns.iter().map(|c| (c.weight, Vec::new())).collect();
            for w in ordered {
                let kind = ty(&w);
                if t.top_bar.is_some_and(|b| b.contains(&kind)) && bar.len() < 5 {
                    bar.push(w);
                    continue;
                }
                let target = t
                    .columns
                    .iter()
                    .position(|c| c.types.is_some_and(|ts| ts.contains(&kind)))
                    .or_else(|| t.columns.iter().position(|c| c.types.is_none()))
                    .unwrap_or(cols.len() - 1);
                cols[target].1.push(w);
            }
            if !bar.is_empty() {
                let bar_height = (area.height - gap) * 0.16;
                let row = rect(area.x, area.y, area.width, bar_height);
                let width = (row.width - (bar.len() - 1) as f64 * gap) / bar.len() as f64;
                for (i, &w) in bar.iter().enumerate() {
                    result[w] = rect(row.x + i as f64 * (width + gap), row.y, width, row.height);
                }
                area = rect(area.x, area.y + bar_height + gap, area.width, 1f64.max(area.height - bar_height - gap));
            }
            place_columns(cols.into_iter().filter(|c| !c.1.is_empty()).collect(), area, gap, widgets, &mut result);
        }
    }
    result
}

fn place_columns(columns: Vec<(f64, Vec<usize>)>, area: Rect, gap: f64, widgets: &[WidgetInstance], result: &mut [Rect]) {
    if columns.is_empty() {
        return;
    }
    let free = area.width - (columns.len() - 1) as f64 * gap;
    let total: f64 = columns.iter().map(|c| c.0).sum();
    let mut x = area.x;
    for (w_col, list) in columns {
        let width = free * w_col / total;
        let avail = area.height - (list.len() as f64 - 1.0) * gap;
        let sum: f64 = list.iter().map(|i| weight(&widgets[*i].kind)).sum();
        let mut y = area.y;
        for i in list {
            let h = avail * weight(&widgets[i].kind) / sum;
            result[i] = rect(x, y, width, h);
            y += h + gap;
        }
        x += width + gap;
    }
}
