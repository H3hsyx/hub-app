//! Réglages du Hub et des widgets. Les contrôles et les valeurs restent ceux des formulaires.
use crate::{
    dialog::{close_button, style, TEXT},
    forms::{self, Form, TextTab},
    icons::{draw_icon, draw_path},
    navigation::{fill, panel},
    smoked::{self, control_panel, inner_panel},
    text::draw_text,
    ui::*,
    Gpu,
};
use hub_core::{
    color::Color,
    primitives::{rect, Rect, Size},
    WidgetStyle,
};
use windows::core::Result;

pub const NAV: [&str; 4] = ["nav-card", "nav-text", "nav-options", "nav-account"];
pub const MODES: [&str; 6] = ["tile-mini", "tile-vinyl", "tile-lyrics", "tile-stack", "tile-ring", "tile-queue"];
const SUB: Color = Color::rgb(192, 198, 206);
const ACCENTS: [(&str, Color); 5] = [
    ("Lilas", Color::rgb(198, 188, 234)),
    ("Ciel", Color::rgb(134, 206, 255)),
    ("Menthe", Color::rgb(127, 230, 191)),
    ("Pêche", Color::rgb(255, 185, 143)),
    ("Rose", Color::rgb(255, 166, 208)),
];
thread_local! { static TINT:std::cell::Cell<Color>=const {std::cell::Cell::new(ACCENTS[0].1)}; }
pub fn set_accent(index: usize) {
    TINT.set(ACCENTS.get(index).unwrap_or(&ACCENTS[0]).1);
}
pub(crate) fn accent() -> Color {
    TINT.get()
}
pub(crate) fn accent_rgba(alpha: u8) -> [u8; 4] {
    let c = accent();
    [alpha, c.r, c.g, c.b]
}
const WIDTH: f64 = 748.;
const SIDE: f64 = 228.;
const X: f64 = SIDE + 40.;
const BODY: f64 = WIDTH - X - 40.;

pub fn widget(name: &str, s: &WidgetStyle, t: Option<TextTab>, mut options: Option<Node>, tab: usize) -> Form {
    let spotify = options.as_ref().is_some_and(|o| ["login", "mode", "immersive"].iter().all(|id| find(o, id).is_some()));
    let account = 2 + usize::from(t.is_some());
    if spotify {
        if let Some(Node { kind: Kind::Stack { children, .. }, .. }) = &mut options {
            if tab == account {
                let status = children.last().unwrap().clone().width(BODY).margin(th(0., 2., 0., 8.));
                let field = children.iter().find(|c| c.id == "clientId").unwrap().clone();
                let mut actions = children.iter().find(|c| matches!(c.kind, Kind::Stack { .. })).unwrap().clone();
                if let Kind::Stack { children, .. } = &mut actions.kind {
                    for b in children {
                        if let Kind::Button { padding, primary, .. } = &mut b.kind {
                            *padding = th(15., 8., 15., 8.);
                            *primary = b.id == "login";
                        }
                    }
                }
                let step = |t: &str| semibold(text(t, 14., TEXT)).margin(th(0., 9., 0., 6.));
                options = Some(vstack(vec![
                    status,
                    step("1   Crée une application Spotify"),
                    button("developer", "Ouvrir le tableau de bord ↗", false).align(Align::Left),
                    step("2   Ajoute cette adresse dans « Redirect URIs »"),
                    hstack(vec![
                        text(hub_core::spotify::REDIRECT_URI, 13., SUB).margin(th(0., 7., 18., 0.)),
                        button("copyRedirect", "Copier", false),
                    ]),
                    step("3   Coche « Web API », enregistre et colle le Client ID"),
                    field,
                    actions,
                ]));
            } else {
                let source = options.as_ref().expect("options Spotify");
                let mode = find(source, "mode").expect("mode Spotify").clone();
                let immersive = find(source, "immersive").expect("mode immersif").clone();
                options = Some(vstack(vec![
                    line("Présentation", mode.margin(Thickness::default())),
                    rule(),
                    semibold(text("Modes du lecteur", 14., Color::WHITE)).margin(th(0., 6., 0., 190.)),
                    immersive.margin(th(0., 5., 0., 10.)),
                    text("En mode automatique, le lecteur s’adapte à la taille du widget.", 13., SUB),
                ]));
            }
        }
    }
    let mut f = forms::widget_settings(name, s, t, options, tab);
    if let Kind::Stack { children, .. } = &mut f.body.kind {
        if let Kind::Tabs { titles, selected, content } = &mut children[0].kind {
            for title in titles.iter_mut() {
                match title.as_str() {
                    "Texte" => *title = "Apparence".into(),
                    "Options" => *title = "Général".into(),
                    _ => {}
                }
            }
            if spotify {
                titles.push("Connexion".into());
                *selected = tab.min(titles.len() - 1);
            }
            if titles[*selected] == "Général" && !spotify {
                if let Kind::Stack { children, .. } = &mut content.kind {
                    for node in children {
                        if matches!(node.kind, Kind::Text { wrap: true, .. }) {
                            node.width = Some(BODY);
                        }
                        if let Kind::Button { padding, .. } = &mut node.kind {
                            padding.left = 12.;
                            padding.right = 12.;
                        }
                    }
                    content.width = Some(BODY);
                }
            }
            if titles[*selected] == "Carte" || titles[*selected] == "Apparence" {
                if let Kind::Stack { children, .. } = &mut content.kind {
                    children.retain(|c| !matches!(c.kind, Kind::Rule));
                    for c in children {
                        if let Kind::Line { control, .. } = &c.kind {
                            let padding = match control.kind {
                                Kind::Colors { .. } => 2.,
                                Kind::Combo { .. } => 7.,
                                Kind::Toggles { .. } => 9.,
                                _ => 14.,
                            };
                            c.margin = th(0., padding, 0., padding);
                        }
                        if c.id == "reset" {
                            *c = padded(button("reset", "Réinitialiser cette partie", false), th(14., 8., 14., 8.))
                                .margin(th(0., 7., 0., 0.));
                        }
                    }
                }
            }
        }
        children[1] = hstack(vec![
            padded(button("cancel", "Annuler", false), th(24., 10., 24., 10.)).margin(th(0., 0., 12., 0.)),
            padded(button("ok", "Enregistrer", true), th(24., 10., 24., 10.)),
        ])
        .align(Align::Right);
    }
    f
}

/// Flou, assombrissement et opacité. La qualité graphique reste indépendante.
pub const FINISHES: [(&str, &str, [f64; 3]); 3] = [
    ("clearGlass", "Clair", [24., 0.22, 0.34]),
    ("balancedGlass", "Équilibré", [40., 0.35, 0.5]),
    ("darkGlass", "Fumé", [58., 0.45, 0.68]),
];
pub fn hub_pages(s: &hub_core::HubSettings, autostart: bool, version: &str, trial: Option<&str>) -> Vec<Form> {
    let names = ["Général", "Verre et effets", "Confidentialité", "Prise en main"];
    let space = |n: Node| n.margin(th(0., 6., 0., 10.));
    let heading = |t: &str| semibold(text(t, 15., TEXT)).margin(th(0., 9., 0., 5.));
    let info = |t: &str| wrapped(t, 13., SUB, BODY - 6.).margin(th(0., 0., 0., 12.));
    let key = trial.unwrap_or(&s.open_hotkey);
    let mut general = vec![
        space(line("Raccourci", if trial.is_some() { semibold(text(key, 14., TEXT)) } else { text_box("hotkey", key) })),
        space(line("Geste", combo("gesture", &forms::GESTURES.map(|g| g.1), usize::from(s.gesture_button == "Middle")))),
        space(check("taskbar", "Afficher le bouton dans la barre des tâches", s.show_taskbar_button)),
        space(line("Position bouton", slider_value("offset", -200., 400., s.button_offset_x, Unit::Px))),
        space(check("reduce", "Réduire les animations", s.reduce_motion)),
        space(check("snap", "Activer la grille magnétique et les guides", s.snap)),
    ];
    if trial.is_none() {
        general.push(space(check("autostart", "Démarrer avec Windows", autostart)));
    }
    general.push(padded(button("quit", "Quitter Hub", false), th(16., 7., 16., 7.)).align(Align::Left).margin(th(0., 12., 0., 0.)));
    let quality = forms::QUALITIES.iter().position(|q| q.0 == s.quality).unwrap_or(1);
    let mut effects = vec![
        hstack(
            FINISHES
                .iter()
                .map(|&(id, name, _)| padded(button(id, name, false), th(8., 13., 8., 13.)).width(140.).margin(th(0., 0., 9., 6.)))
                .collect(),
        ),
        space(line("Accent", combo("accent", &ACCENTS.map(|a| a.0), s.accent_index.min(ACCENTS.len() - 1)))),
        space(line("Qualité", combo("quality", &forms::QUALITIES.map(|q| q.1), quality))),
        space(check("graphics", "Activer les effets graphiques avancés", s.advanced_graphics)),
    ];
    for (id, title, min, max, value, unit) in [
        ("blur", "Flou du fond", 0., 100., s.blur_radius, Unit::Px),
        ("dim", "Fond sombre", 0., 1., s.dim, Unit::Percent),
        ("opacity", "Opacité", 0., 1., s.glass_opacity, Unit::Percent),
        ("refraction", "Réfraction", 0., 1., s.glass_refraction, Unit::Percent),
        ("reflections", "Reflets", 0., 1., s.glass_reflections, Unit::Percent),
        ("shadows", "Ombres", 0., 1., s.glass_shadows, Unit::Percent),
        ("radius", "Arrondi", 8., 36., s.glass_corner_radius, Unit::Px),
    ] {
        effects.push(line(title, slider_value(id, min, max, value, unit)).margin(th(0., 3., 0., 5.)));
    }
    effects.push(
        padded(button("resetGlass", "Réinitialiser les effets", false), th(12., 5., 12., 5.)).margin(th(0., 6., 0., 0.)).align(Align::Left),
    );
    let mut privacy = vec![heading("Partage d’écran"),
 space(check("privateView","Masquer le contenu privé",s.private_view)),
 info("Ctrl + Maj + P bascule en mode privé. Seuls l’horloge, le calendrier et le minuteur restent visibles dans Hub."),
 heading("Recherche de paroles"),
 space(check("onlineLyrics","Rechercher les paroles en ligne avec LRCLIB",s.online_lyrics)),
 info("Hub envoie le titre, le nom de l’artiste et la durée du morceau à LRCLIB. Décoche cette option pour désactiver ces recherches."),
 ];
    if trial.is_some() {
        privacy.push(heading("Profil d’essai"));
        privacy.push(info(r"Tes réglages et tes widgets sont enregistrés séparément dans %LOCALAPPDATA%\Hub-Essai."));
    } else {
        privacy.push(space(check("updates", "Proposer les mises à jour", s.auto_update)));
        privacy.push(padded(button("uninstall", "Désinstaller Hub…", false), th(15., 7., 15., 7.)).align(Align::Left));
    }
    privacy.push(text(&format!("Hub {version}"), 12., SUB).margin(th(0., 10., 0., 0.)));
    let guide = vec![
        heading("Ouvrir et masquer le bureau"),
        info(&format!("Raccourci du Hub · {key}. Échap masque le Hub.")),
        heading("Profils de disposition"),
info("Ctrl + Maj + F1, F2 ou F3 enregistre les tailles et positions. Ctrl + F1, F2 ou F3 rappelle le profil correspondant."),
heading("Ajouter et organiser"),
 info("Ctrl + N ouvre le catalogue. Entrée ajoute le widget. E active l’édition. Alt ignore la grille. Ctrl + Z annule le dernier changement."),
 heading("Ouvrir les réglages"),
 info("Ctrl + , ouvre les réglages du Hub. Clic droit pour une carte."),
 heading("Utiliser le clavier"),
 info("Tab et Maj + Tab parcourent les cartes. F2 ouvre leurs réglages. Utilise ← et → dans Calendrier ou Applications, Entrée pour lancer une application et Ctrl + F dans le Lanceur."),
 ];
    [general, effects, privacy, guide]
        .into_iter()
        .enumerate()
        .map(|(i, rows)| Form {
            title: "Hub".into(),
            body: vstack(vec![
                tabs(&names, i, vstack(rows)),
                hstack(vec![
                    padded(button("cancel", "Annuler", false), th(24., 10., 24., 10.)).margin(th(0., 0., 12., 0.)),
                    padded(button("ok", "Enregistrer", true), th(24., 10., 24., 10.)),
                ])
                .align(Align::Right),
            ]),
        })
        .collect()
}

impl Form {
    pub fn is_settings(&self) -> bool {
        find(&self.body, "tabs").is_some() || find(&self.body, "quality").is_some()
    }
    pub fn window_layout(&self) -> Result<(Size, Arranged)> {
        let Some(Node { kind: Kind::Tabs { titles, content, .. }, .. }) = find(&self.body, "tabs") else {
            if !self.is_settings() {
                return self.layout();
            }
            let (w, h) = measure_node(&self.body, f64::INFINITY)?;
            let mut at = Arranged::default();
            arrange(&self.body, 32., 86., w, &mut at)?;
            return Ok((Size { width: w + 64., height: (h + 124.).ceil() }, at));
        };
        let Kind::Stack { children, .. } = &self.body.kind else { return self.layout() };
        let mut at = Arranged::default();
        let height = (measure_node(content, BODY)?.1 + 204.).ceil().max(if self.title == "Hub" { 604. } else { 568. });
        let size = Size { width: WIDTH, height };
        // Même ordre de parcours que draw_node. Les zones de navigation suivent les contrôles.
        at.rects.push(("", rect(0., 0., WIDTH, height)));
        at.rects.push(("", Rect::default()));
        arrange(content, X, 104., BODY, &mut at)?;
        arrange(&children[1], X, height - 64., BODY + 16., &mut at)?;
        for (i, id) in NAV.iter().take(titles.len()).enumerate() {
            at.rects.push((id, rect(16., 113. + i as f64 * 44., SIDE - 32., 40.)));
        }
        if find(content, "immersive").is_some() {
            for (i, id) in MODES.iter().enumerate() {
                let pos = [0, 1, 4, 3, 2, 5][i];
                at.rects.push((id, rect(X + (pos % 3) as f64 * 150., 195. + (pos / 3) as f64 * 85., 140., 75.)));
            }
        }
        Ok((size, at))
    }

    pub fn draw_window(
        &self,
        g: &Gpu,
        state: &UiState,
        close_hover: bool,
        paint: &mut dyn FnMut(&str, usize, Rect) -> Result<()>,
    ) -> Result<Size> {
        if !self.is_settings() {
            return self.draw(g, state, close_hover, paint);
        }
        let (size, at) = self.window_layout()?;
        panel(g, size, 31.)?;
        let close = close_button(size);
        control_panel(g, close, 13.)?;
        if close_hover {
            fill(g, close, 13., [42, 255, 255, 255])?;
        }
        draw_icon(g, "close", close.x + 8., close.y + 8., 10., None)?;
        let label = |s: &str, x, y, pt, w, color| draw_text(g, s, &style(pt, w, color), x, y, None);
        if let Some(Node { kind: Kind::Tabs { titles, selected, content }, .. }) = find(&self.body, "tabs") {
            fill(g, rect(8., 8., SIDE - 9., size.height - 16.), 24., [8, 207, 218, 232])?;
            fill(g, rect(SIDE, 1., 1., size.height - 2.), 0., [48, 237, 243, 251])?;
            fill(g, rect(24., 96., SIDE - 48., 1.), 0., [42, 235, 241, 249])?;
            control_panel(g, rect(22., 25., 48., 48.), 14.)?;
            let entry = hub_core::catalog::ALL.iter().find(|t| t.name == self.title);
            crate::brands::widget_icon(g, &self.title, entry.map_or("apps", |e| e.icon), 30., 33., 32., Color::WHITE)?;
            let title_pt = if self.title.chars().count() > 18 {
                12.
            } else if self.title.chars().count() > 13 {
                14.
            } else {
                18.
            };
            draw_text(g, &self.title, &style(title_pt, 600, Color::WHITE), 82., 26., Some(SIDE - 90.))?;
            if self.title == "Hub" {
                label("Ctrl + Tab  ·  Onglet suivant", 26., size.height - 51., 12., 400, SUB)?;
            }
            label(if self.title == "Hub" { "Réglages du bureau" } else { "Paramètres du widget" }, 82., 53., 12., 400, SUB)?;
            for (k, title) in titles.iter().enumerate() {
                let id = NAV[k];
                let r = at.get(id).unwrap();
                if k == *selected {
                    fill(g, r, 12., [43, 220, 224, 242])?;
                    control_panel(g, r, 12.)?;
                } else if state.hover == Some(id) {
                    inner_panel(g, r, 12.)?;
                }
                let icon = match title.as_str() {
                    "Carte" | "Verre et effets" => "layout",
                    "Confidentialité" => "lock",
                    "Prise en main" => "apps",
                    "Connexion" => "globe",
                    _ => "gear",
                };
                if title == "Apparence" {
                    label("Aa", r.x + 15., r.y + 9., 15., 400, Color::WHITE)?;
                } else {
                    draw_icon(g, icon, r.x + 16., r.y + 12., 16., None)?;
                }
                label(title, r.x + 48., r.y + 9., 15., if k == *selected { 600 } else { 400 }, Color::WHITE)?;
            }
            let title = &titles[*selected];
            label(title, X - 10., 23., 21., 600, Color::WHITE)?;
            let hint = match title.as_str() {
                "Général" if self.title == "Hub" => "Choisis comment ouvrir et organiser ton bureau.",
                "Verre et effets" => "Ajuste le fond du bureau et le verre des widgets.",
                "Confidentialité" => "Gère les données utilisées par Hub.",
                "Prise en main" => "Quelques gestes pour démarrer avec Hub.",
                "Apparence" => "Personnalise le texte affiché sur le widget.",
                "Connexion" => "Connexion facultative pour afficher la file d’attente.",
                "Carte" => "Ajuste le verre, les couleurs et les contours.",
                _ if find(content, "immersive").is_some() => "Choisis la présentation de ton lecteur.",
                _ => "Configure les options du widget.",
            };
            label(hint, X - 10., 54., 14., 400, SUB)?;
            let surface = rect(SIDE + 20., 88., WIDTH - SIDE - 40., size.height - 172.);
            fill(g, surface, 17., [91, 13, 17, 22])?;
            inner_panel(g, surface, 17.)?;
            if let Some(Node { kind: Kind::Combo { selected, .. }, .. }) = find(content, "mode") {
                for (i, id) in MODES.iter().enumerate() {
                    let Some(r) = at.get(id) else { continue };
                    if *selected == i + 1 {
                        fill(g, r, 12., [63, 220, 222, 238])?;
                    }
                    control_panel(g, r, 12.)?;
                    if state.hover == Some(*id) {
                        fill(g, r, 12., [24, 255, 255, 255])?;
                    }
                    let (caption, path) = [
                        ("Mini", "M1,6 H10 V17 H1 Z M14,7 H24 M14,12 H23 M14,17 H20"),
                        ("Vinyle", "M1,5 H14 V19 H1 Z M15,4 A8,8 0 1 1 15,20"),
                        ("Paroles", "M2,5 H22 M2,11 H19 M2,17 H15"),
                        ("Pile", "M6,4 H18 V20 H6 Z M3,6 H1 V18 H3 M21,6 H23 V18 H21"),
                        ("Anneau", "M12,2 A10,10 0 1 1 11.99,2 Z M12,7 A5,5 0 1 1 11.99,7 Z"),
                        ("File d’attente", "M2,5 H5 M9,5 H22 M2,11 H5 M9,11 H22 M2,17 H5 M9,17 H22"),
                    ][i];
                    draw_path(g, path, r.x + 57., r.y + 11., 26., None)?;
                    let w = crate::text::measure(caption, &style(13., 400, TEXT))?.0;
                    label(caption, r.x + (r.width - w) / 2., r.y + 45., 13., 400, TEXT)?;
                }
            }
        } else {
            label(&self.title, 32., 16., 21., 600, Color::WHITE)?;
            for (x, title) in [(32., "Bureau et commandes"), (360., "Verre et effets")] {
                inner_panel(g, rect(x - 14., 55., 312., size.height - 128.), 17.)?;
                label(title, x, 65., 15., 600, Color::WHITE)?;
            }
        }
        smoked::scope(true, || draw(g, &self.body, &at, state, paint))?;
        if let Some(r) = state.focus.and_then(|id| at.get(id)) {
            fill(g, rect(r.x, r.bottom() + 1., r.width, 2.), 1., [255, 209, 171, 255])?;
        }
        for (id, _, values) in FINISHES {
            if let Some(r) = at.get(id) {
                let selected = ["blur", "dim", "opacity"].into_iter().zip(values).all(
                    |(key, v)| matches!(find(&self.body,key).map(|n|&n.kind),Some(Kind::SliderValue{value,..}) if (*value-v).abs()<0.0001),
                );
                let tint = (240. - values[2] * 250.) as u8;
                fill(g, rect(r.x + 10., r.y + 10., 20., r.height - 20.), 6., [255, tint, tint + 10, tint + 44])?;
                if selected {
                    fill(g, rect(r.x + 14., r.bottom() - 4., r.width - 28., 3.), 1.5, [255, 213, 181, 255])?;
                }
            }
        }
        Ok(size)
    }
}

pub(crate) fn input(g: &Gpu, r: Rect, focus: bool) -> Result<()> {
    control_panel(g, r, 10.)?;
    if focus {
        // SAFETY: trait intérieur sur le champ actif pendant la frame.
        unsafe {
            g.dc.DrawRoundedRectangle(
                &crate::glass::rounded(crate::glass::inflate(r, -0.75, -0.75), 9.),
                &crate::glass::solid(&g.dc, {
                    let c = accent();
                    crate::glass::rgba(210, c.r, c.g, c.b)
                })?,
                1.5,
                None,
            );
        }
    }
    Ok(())
}

pub(crate) fn button_surface(g: &Gpu, r: Rect, primary: bool, hover: bool) -> Result<()> {
    if primary {
        let gradient = smoked::linear(&g.dc, r, "v", &[(0., [250, 251, 253], 1.), (0.7, [198, 202, 210], 1.), (1., [229, 231, 236], 1.)])?;
        // SAFETY: fond du bouton dans la frame courante.
        unsafe {
            g.dc.FillRoundedRectangle(&crate::glass::rounded(r, 12.), &gradient);
        }
    } else {
        control_panel(g, r, 10.)?;
    }
    if hover {
        fill(g, r, 11., [if primary { 60 } else { 23 }, 255, 255, 255])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hub_core::primitives::Point;

    fn clickable(at: &Arranged, id: &str) {
        let r = at.get(id).unwrap_or_else(|| panic!("missing {id}"));
        assert_eq!(at.hit(Point { x: r.x + r.width / 2., y: r.y + r.height / 2. }), Some(id));
    }

    #[test]
    fn spotify_settings_targets() {
        let plain = hub_core::text_style::resolve(&crate::spotify::PARTS[0].defaults, None);
        let controls: &[&[&str]] = &[
            &["glass", "corners"],
            &["part", "font", "bold", "reset"],
            &["mode", "immersive"],
            &["clientId", "login", "logout", "developer", "copyRedirect"],
        ];
        for (tab, ids) in controls.iter().enumerate() {
            let t = TextTab { parts: &["Titre"], part: 0, relative: false, fonts: &["Default"], font: 0, r: &plain };
            let opts = forms::spotify_options(2, false, "test", "Compte non connecte.", true);
            let f = widget("Spotify", &WidgetStyle::default(), Some(t), Some(opts), tab);
            let (size, at) = f.window_layout().unwrap();
            for id in NAV.into_iter().chain(["ok", "cancel"]) {
                clickable(&at, id);
            }
            for id in *ids {
                clickable(&at, id);
                assert!(at.get(id).unwrap().bottom() < size.height - 70., "{id}");
            }
            for id in MODES {
                if tab == 2 {
                    clickable(&at, id);
                } else {
                    assert!(at.get(id).is_none());
                }
            }
        }
    }

    #[test]
    fn card_only_has_one_tab() {
        let f = widget("Horloge", &WidgetStyle::default(), None, None, 0);
        let (_, at) = f.window_layout().unwrap();
        clickable(&at, NAV[0]);
        assert!(at.get(NAV[1]).is_none());
        clickable(&at, "glass");
    }
}

#[cfg(test)]
mod hub_tests {
    use super::*;
    #[test]
    fn pages_keep_size_and_expose_only_available_controls() {
        for trial in [None, Some("Win+Alt+J")] {
            let pages = hub_pages(&Default::default(), false, "dev", trial);
            assert_eq!(pages.len(), 4);
            for page in &pages {
                let (size, at) = page.window_layout().unwrap();
                assert_eq!(size.height, 604.);
                for id in NAV.into_iter().chain(["ok", "cancel"]) {
                    assert!(at.get(id).is_some(), "{id}");
                }
            }
            let (_, at) = pages[1].window_layout().unwrap();
            for (id, _, _) in FINISHES {
                let r = at.get(id).unwrap();
                assert!(r.width >= 136. && r.right() <= X + BODY);
            }
            assert!(at.get("resetGlass").unwrap().bottom() < at.get("ok").unwrap().y);
            for id in ["uninstall", "hotkey", "updates", "autostart"] {
                assert_eq!(pages.iter().any(|f| find(&f.body, id).is_some()), trial.is_none(), "{id}");
            }
            for id in ["quit", "onlineLyrics", "gesture", "quality", "graphics", "snap", "taskbar", "reduce", "accent", "privateView"] {
                assert_eq!(pages.iter().filter(|f| find(&f.body, id).is_some()).count(), 1, "{id}");
            }
            for id in ["offset", "blur", "dim", "opacity", "refraction", "reflections", "shadows", "radius"] {
                let n = pages.iter().find_map(|f| find(&f.body, id)).unwrap();
                assert!(matches!(n.kind, Kind::SliderValue { .. }));
            }
        }
    }
}
