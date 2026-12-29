//! Les boîtes de dialogue du hub, décrites comme dans `Dialogs.cs` (mêmes textes, mêmes marges, même ordre).
//! Le contenu est un arbre `ui::Node` posé dans le cadre commun (`dialog::draw_frame`).

use crate::dialog::{draw_frame, BODY_TOP, BODY_X, MUTED, TEXT};
use crate::gpu::Gpu;
use crate::ui::*;
use hub_core::primitives::{rect, Rect, Size};
use hub_core::HubSettings;
use windows::core::Result;

/// Une boîte de dialogue : titre et contenu.
#[derive(Clone)]
pub struct Form {
    pub title: String,
    pub body: Node,
}

impl Form {
    /// Taille de la fenêtre (SizeToContent, largeur minimale 300) et place de chaque élément.
    pub fn layout(&self) -> Result<(Size, Arranged)> {
        let (w, h) = measure_node(&self.body, f64::INFINITY)?;
        let width = (BODY_X + w + 16.0 + 1.0).max(300.0);
        let mut at = Arranged::default();
        arrange(&self.body, BODY_X, BODY_TOP, width - BODY_X - 17.0, &mut at)?;
        Ok((Size { width, height: (BODY_TOP + h + 16.0 + 1.0).ceil() }, at))
    }

    pub fn draw(
        &self,
        gpu: &Gpu,
        state: &UiState,
        close_hover: bool,
        paint: &mut dyn FnMut(&str, usize, Rect) -> Result<()>,
    ) -> Result<Size> {
        let (size, at) = self.layout()?;
        draw_frame(gpu, size, &self.title, close_hover)?;
        draw(gpu, &self.body, &at, state, paint)?;
        Ok(size)
    }
}

pub const QUALITIES: [(&str, &str); 3] =
    [("Economie", "Économie : sans réfraction, plus léger"), ("Equilibre", "Équilibré"), ("Ultra", "Ultra : tous les effets")];
pub const GESTURES: [(&str, &str); 2] = [("Right", "Clic droit"), ("Middle", "Clic du milieu")];

/// `HubSettingsDialog` : deux colonnes (fond et commandes à gauche, matière du verre à droite).
pub fn hub_settings(s: &HubSettings, autostart: bool, version: &str) -> Form {
    settings_body(s, autostart, version, None, false)
}

pub fn settings_for_profile(s: &HubSettings, autostart: bool, version: &str, trial: Option<&str>) -> Form {
    settings_body(s, autostart, version, trial, true)
}

fn settings_body(s: &HubSettings, autostart: bool, version: &str, trial: Option<&str>, privacy: bool) -> Form {
    let slide = |id, l: &str, min, max, v| vec![label(l), slider(id, min, max, v).width(280.0)];
    let mut left = Vec::new();
    left.extend(slide("blur", "Intensité du flou", 0.0, 100.0, s.blur_radius));
    left.extend(slide("dim", "Assombrissement du fond", 0.0, 1.0, s.dim));
    left.extend(slide("offset", "Décalage du bouton (s'il est affiché)", -200.0, 400.0, s.button_offset_x));
    if let Some(key) = trial {
        left.push(label("Mode essai • Profil local indépendant"));
        left.push(text(&format!("Raccourci actif · {key}"), 13., TEXT));
    } else {
        left.push(label("Raccourci clavier (ex. Win+Alt+H)"));
        left.push(text_box("hotkey", &s.open_hotkey).width(280.0).align(Align::Left));
    }
    left.push(label("Bouton du geste (glisser sur le bureau)"));
    let gesture = if s.gesture_button == "Middle" { 1 } else { 0 };
    left.push(combo("gesture", &GESTURES.map(|g| g.1), gesture).width(280.0).align(Align::Left));
    left.push(check("reduce", "Réduire les animations", s.reduce_motion).margin(th(0.0, 16.0, 0.0, 0.0)));
    left.push(check("snap", "Grille magnétique et guides (mode édition)", s.snap).margin(th(0.0, 8.0, 0.0, 0.0)));
    left.push(check("taskbar", "Afficher le bouton dans la barre des tâches", s.show_taskbar_button).margin(th(0.0, 8.0, 0.0, 0.0)));
    if privacy {
        left.push(check("onlineLyrics", "Paroles en ligne via LRCLIB", s.online_lyrics).margin(th(0., 10., 0., 0.)));
        left.push(text("Envoie le titre, l’artiste et la durée.", 12., GAINSBORO).margin(th(0., 3., 0., 0.)));
    }
    if trial.is_some() {
        left.push(padded(button("quit", "Quitter Hub", false), th(12., 4., 12., 4.)).margin(th(0., 16., 0., 0.)).align(Align::Left));
        left.push(label(&format!("Hub {version} • Essai")));
    } else {
        left.push(hstack(vec![
            padded(button("quit", "Quitter Hub", false), th(12.0, 4.0, 12.0, 4.0)).margin(th(0.0, 16.0, 0.0, 0.0)),
            padded(button("uninstall", "Désinstaller Hub…", false), th(12.0, 4.0, 12.0, 4.0)).margin(th(8.0, 16.0, 0.0, 0.0)),
        ]));
        // numéro de la version installée : pratique pour vérifier qu'une mise à jour est bien passée
        left.push(with_opacity(text(&format!("Hub {version}"), 11.0, TEXT), 0.5).margin(th(0.0, 14.0, 0.0, 0.0)));
        left.push(check("autostart", "Démarrer avec Windows", autostart).margin(th(0.0, 8.0, 0.0, 0.0)));
        left.push(
            check("updates", &format!("Proposer les mises à jour (version {version})"), s.auto_update).margin(th(0.0, 8.0, 0.0, 0.0)),
        );
    }

    let quality = match s.quality.as_str() {
        "Economie" => 0,
        "Ultra" => 2,
        _ => 1,
    };
    let mut right = vec![label("Qualité graphique"), combo("quality", &QUALITIES.map(|q| q.1), quality).width(280.0).align(Align::Left)];
    right.push(check("graphics", "Effets avancés (verre réel, reflets au curseur)", s.advanced_graphics).margin(th(0.0, 10.0, 0.0, 0.0)));
    right.extend(slide("opacity", "Opacité du verre", 0.0, 1.0, s.glass_opacity));
    right.extend(slide("refraction", "Réfraction des bords", 0.0, 1.0, s.glass_refraction));
    right.extend(slide("reflections", "Reflets", 0.0, 1.0, s.glass_reflections));
    right.extend(slide("shadows", "Ombres", 0.0, 1.0, s.glass_shadows));
    right.extend(slide("radius", "Arrondi des coins", 8.0, 36.0, s.glass_corner_radius));

    let columns = hstack(vec![vstack(left).width(300.0).margin(th(0.0, 0.0, 28.0, 0.0)), vstack(right).width(300.0)]);
    Form { title: "Réglages du hub".into(), body: vstack(vec![columns, ok_cancel("Annuler", "Enregistrer")]) }
}

/// `UninstallDialog` : ce qui sera retiré, et au choix les réglages.
pub fn uninstall(deletes_exe: bool) -> Form {
    let what = format!(
        "Hub va être retiré de ce PC : il ne démarrera plus avec Windows, ses raccourcis et son identifiant de notifications sont effacés{} Le hub se fermera.",
        if deletes_exe { ", et le fichier Hub.exe est supprimé." } else { "." }
    );
    Form {
        title: "Désinstaller Hub".into(),
        body: vstack(vec![
            wrapped(&what, 13.0, TEXT, 360.0),
            check("settings", "Effacer aussi mes réglages et ma disposition", true).margin(th(0.0, 12.0, 0.0, 0.0)),
            ok_cancel("Annuler", "Désinstaller"),
        ]),
    }
}

/// `UpdateDialog` : nouvelle version, notes (400 caractères au plus), état du téléchargement.
/// `can_accept` / `can_later` : boutons actifs (grisés pendant le téléchargement ; après une erreur, « Fermer » seulement).
pub fn update(version: &str, current: &str, notes: &str, status: Option<&str>, can_accept: bool, can_later: bool, later: &str) -> Form {
    let mut body =
        vec![wrapped(&format!("Hub {version} est disponible (tu as la {current}). Mettre à jour maintenant ?"), 14.0, TEXT, 340.0)];
    if !notes.is_empty() {
        let short: String = if notes.chars().count() > 400 { notes.chars().take(400).chain(['…']).collect() } else { notes.into() };
        body.push(with_opacity(wrapped(&short, 13.0, TEXT, 340.0), 0.7).margin(th(0.0, 8.0, 0.0, 0.0)));
    }
    if let Some(s) = status {
        body.push(wrapped(s, 13.0, TEXT, 340.0).margin(th(0.0, 10.0, 0.0, 0.0)));
    }
    let (mut no, mut yes) = (button("cancel", later, false).margin(th(0.0, 0.0, 8.0, 0.0)), button("ok", "Oui, mettre à jour", true));
    if !can_later {
        no = disabled(no);
    }
    if !can_accept {
        yes = disabled(yes);
    }
    body.push(hstack(vec![no, yes]).align(Align::Right).margin(th(0.0, 16.0, 0.0, 0.0)));
    Form { title: "Mise à jour disponible".into(), body: vstack(body) }
}

/// Carte d'un modèle (`TemplatesDialog.Card`) : 200 de large, bordure 1,5, rembourrage 8, aperçu 184 × 103,5.
pub const TEMPLATE_CARD_W: f64 = 200.0;
pub const PREVIEW_W: f64 = 184.0;
pub const PREVIEW_H: f64 = PREVIEW_W * 9.0 / 16.0;

pub fn template_card_height(name: &str, description: &str) -> Result<f64> {
    let (_, nh) = measure_node(&semibold(text(name, 13.0, TEXT)), f64::INFINITY)?;
    let inner = TEMPLATE_CARD_W - 3.0 - 16.0;
    let (_, dh) = measure_node(&wrapped(description, 11.5, MUTED, inner), inner)?;
    Ok(1.5 + 8.0 + PREVIEW_H + 8.0 + nh + 2.0 + dh + 8.0 + 1.5)
}

/// `TemplatesDialog` : trois cartes par ligne ; un clic essaie le modèle derrière la fenêtre.
pub fn templates() -> Result<Form> {
    let all = hub_core::templates::ALL;
    let ids = ["modele0", "modele1", "modele2", "modele3", "modele4"];
    let mut rows = Vec::new();
    for (row, chunk) in all.chunks(3).enumerate() {
        let height =
            chunk.iter().map(|t| template_card_height(t.name, t.description)).collect::<Result<Vec<_>>>()?.into_iter().fold(0.0, f64::max);
        let cards = chunk
            .iter()
            .enumerate()
            .map(|(i, _)| paint(ids[row * 3 + i], TEMPLATE_CARD_W, height).margin(th(0.0, 0.0, 12.0, 12.0)))
            .collect();
        rows.push(hstack(cards).width(3.0 * 212.0).align(Align::Left));
    }
    let mut body =
        vec![text("Clique un modèle pour l'essayer : tes widgets et leurs réglages sont gardés.", 13.0, MUTED)
            .margin(th(0.0, 0.0, 0.0, 10.0))];
    body.extend(rows);
    body.push(ok_cancel("Annuler", "Enregistrer"));
    Ok(Form { title: "Modèles d'agencement".into(), body: vstack(body) })
}

/// Place de l'aperçu dans une carte de modèle.
pub fn template_preview(card: Rect) -> Rect {
    rect(card.x + 1.5 + 8.0, card.y + 1.5 + 8.0, PREVIEW_W, PREVIEW_H)
}

/// Couleur d'accent des widgets (`WidgetUi.Accent`) : contour du modèle choisi.
pub const ACCENT: hub_core::color::Color = hub_core::color::Color::rgb(0x3F, 0xA9, 0xF5);

/// Dessine une carte de modèle : aperçu calculé avec les vrais widgets, nom, description.
pub fn draw_template_card(
    gpu: &Gpu,
    card: Rect,
    t: &hub_core::templates::LayoutTemplate,
    widgets: &[hub_core::WidgetInstance],
    screen: Size,
    selected: bool,
) -> Result<()> {
    use crate::glass::{rf, rgba, rounded, solid};
    let dc = &gpu.dc;
    let border = if selected { ACCENT } else { crate::dialog::BORDER };
    let inner_w = TEMPLATE_CARD_W - 3.0 - 16.0;
    let p = template_preview(card);
    let scale = PREVIEW_W / screen.width.max(1.0);
    // SAFETY: dessin pendant BeginDraw ; découpe de l'aperçu refermée plus bas.
    unsafe {
        dc.DrawRoundedRectangle(
            &rounded(rect(card.x + 0.75, card.y + 0.75, card.width - 1.5, card.height - 1.5), 10.0),
            &solid(dc, rgba(border.a, border.r, border.g, border.b))?,
            1.5,
            None,
        );
        dc.FillRoundedRectangle(&rounded(rect(p.x, p.y, inner_w, PREVIEW_H), 6.0), &solid(dc, rgba(0x40, 0, 0, 0))?);
        dc.PushAxisAlignedClip(&rf(p), windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED);
        for (w, r) in widgets.iter().zip(hub_core::templates::arrange(t, widgets, screen)) {
            let media = matches!(w.kind.as_str(), "youtube" | "twitch");
            let fill = if media { rgba(0x99, 0x91, 0x46, 0xFF) } else { rgba(0x38, 0xFF, 0xFF, 0xFF) };
            let b = rect(p.x + r.x * scale, p.y + r.y * scale, (r.width * scale).max(2.0), (r.height * scale).max(2.0));
            dc.FillRoundedRectangle(&rounded(b, 3.0), &solid(dc, fill)?);
        }
        dc.PopAxisAlignedClip();
    }
    let name = semibold(text(t.name, 13.0, TEXT));
    let (_, nh) = measure_node(&name, f64::INFINITY)?;
    let y = p.y + PREVIEW_H + 8.0;
    let mut at = Arranged::default();
    let desc = wrapped(t.description, 11.5, MUTED, inner_w);
    arrange(&name, p.x, y, inner_w, &mut at)?;
    arrange(&desc, p.x, y + nh + 2.0, inner_w, &mut at)?;
    let state = UiState::default();
    let mut none = |_: &str, _: usize, _: Rect| Ok(());
    draw(gpu, &vstack(vec![name, desc]), &relabel(&at, &[p.x, y]), &state, &mut none)
}

/// Les places notées pour deux éléments, précédées de celle de leur pile (même ordre que `draw`).
fn relabel(at: &Arranged, origin: &[f64; 2]) -> Arranged {
    let mut out = Arranged::default();
    out.rects.push(("", rect(origin[0], origin[1], 0.0, 0.0)));
    out.rects.extend(at.rects.iter().cloned());
    out
}

/// Couleurs proposées pour le fond d'une carte (`WidgetSettingsDialog.CardColors`).
pub const CARD_COLORS: [&str; 7] = ["#FFFFFF", "#000000", "#64B5F6", "#81C784", "#FFD54F", "#E57373", "#BA68C8"];

/// Couleurs proposées pour un texte (`WidgetSettingsDialog.TextColors`).
pub const TEXT_COLORS: [&str; 7] = ["#FFFFFF", "#9E9E9E", "#64B5F6", "#81C784", "#FFD54F", "#E57373", "#BA68C8"];

/// Onglet « Texte » : partie choisie, son aspect actuel (réglages appliqués), polices proposées.
pub struct TextTab<'a> {
    pub parts: &'a [&'a str],
    pub part: usize,
    /// widget dont le texte suit la taille de la carte (Viewbox) : tailles relatives
    pub relative: bool,
    pub fonts: &'a [&'a str],
    pub font: usize,
    pub r: &'a hub_core::text_style::ResolvedText,
}

/// `WidgetSettingsDialog` : onglets « Carte », « Texte » (si le widget a des parties de texte) et « Options »
/// (si le widget a des réglages propres). `selected` : rang de l'onglet affiché.
pub fn widget_settings(type_name: &str, s: &hub_core::WidgetStyle, text: Option<TextTab>, options: Option<Node>, selected: usize) -> Form {
    let mut titles = vec!["Carte"];
    if text.is_some() {
        titles.push("Texte");
    }
    if options.is_some() {
        titles.push("Options");
    }
    let selected = selected.min(titles.len() - 1);
    let content = match (titles[selected], text) {
        ("Texte", Some(t)) => text_tab(&t),
        ("Options", _) => options.unwrap_or_else(|| vstack(vec![])),
        _ => vstack(vec![
            line("Verre liquide", check("glass", "", s.liquid_glass.unwrap_or(true))),
            line("Fond", colors("background", &CARD_COLORS, &s.background)),
            line("Transparence", slider_value("opacity", 0.0, 1.0, s.opacity, Unit::Percent)),
            line("Coins", slider_value("corners", 0.0, 40.0, s.corner_radius, Unit::Px)),
            line("Bordure", check("border", "", s.border)),
            line("Ombre", check("shadow", "", s.shadow)),
        ]),
    };
    Form {
        title: type_name.into(),
        body: vstack(vec![
            tabs(&titles, selected, content).width(400.0).margin(th(-16.0, 0.0, -16.0, 0.0)),
            ok_cancel("Annuler", "Enregistrer"),
        ]),
    }
}

fn text_tab(t: &TextTab) -> Node {
    use hub_core::text_style::weight;
    let r = t.r;
    let toggle = |id, label, w, italic, underline, small, on| Toggle { id, label, weight: w, italic, underline, small, on };
    let hex = format!("#{:02X}{:02X}{:02X}", r.color.r, r.color.g, r.color.b);
    vstack(vec![
        line("Partie", combo("part", t.parts, t.part)),
        rule(),
        line("Police", combo("font", t.fonts, t.font)),
        line(if t.relative { "Taille (relative)" } else { "Taille" }, slider_value("size", 8.0, 96.0, r.size, Unit::Px)),
        line(
            "Style",
            toggles(vec![
                toggle("bold", "G", weight::BOLD, false, false, false, r.weight == weight::BOLD),
                toggle("italic", "I", weight::NORMAL, true, false, false, r.italic),
                toggle("underline", "S", weight::NORMAL, false, true, false, r.underline),
                toggle("upper", "AA", weight::NORMAL, false, false, true, r.upper),
            ]),
        ),
        line("Couleur", colors("color", &TEXT_COLORS, &hex)),
        line("Opacité", slider_value("textopacity", 0.2, 1.0, r.opacity, Unit::Percent)),
        line("Afficher", check("visible", "", r.visible)),
        padded(button("reset", "Réinitialiser cette partie", false), th(0.0, 4.0, 0.0, 4.0))
            .margin(th(0.0, 6.0, 0.0, 0.0))
            .align(Align::Left),
    ])
}

/// Options de l'horloge (`ClockWidget.CreateSettingsView`).
pub fn clock_options(twelve_hour: bool, seconds: bool) -> Node {
    vstack(vec![
        check("twelve", "Format 12 heures (AM/PM)", twelve_hour).margin(th(0.0, 4.0, 0.0, 4.0)),
        check("seconds", "Afficher les secondes", seconds).margin(th(0.0, 4.0, 0.0, 4.0)),
    ])
}

/// Options de Spotify (`SpotifyWidget.CreateSettingsView`) ; `status` : ligne d'état sous les boutons.
pub fn spotify_options(mode: usize, immersive: bool, client_id: &str, status: &str, login_enabled: bool) -> Node {
    spotify_account_options(mode, immersive, client_id, status, login_enabled, true)
}
pub fn spotify_account_options(mode: usize, immersive: bool, client_id: &str, status: &str, login_enabled: bool, connected: bool) -> Node {
    let mut actions = vec![];
    const GAINSBORO: hub_core::color::Color = hub_core::color::Color::rgb(0xDC, 0xDC, 0xDC);
    const GRAY: hub_core::color::Color = hub_core::color::Color::rgb(0x80, 0x80, 0x80);
    let modes: Vec<&str> = hub_core::spotify::MODES.iter().map(|m| m.1).collect();
    let steps = format!(
        "1. Crée une appli sur developer.spotify.com (Dashboard › Create app).\n2. Mets cette adresse dans « Redirect URIs » :\n     {}\n3. Coche « Web API », enregistre, puis copie le Client ID ici.",
        hub_core::spotify::REDIRECT_URI
    );
    let login = padded(button("login", "Se connecter à Spotify", false), th(10.0, 4.0, 10.0, 4.0)).margin(th(0.0, 0.0, 8.0, 0.0));
    vstack(vec![
        text("Présentation", 13.0, GAINSBORO),
        combo("mode", &modes, mode).margin(th(0.0, 2.0, 0.0, 8.0)),
        check("immersive", "Mode immersif (les commandes s'effacent, reviennent au survol)", immersive).margin(th(0.0, 0.0, 0.0, 14.0)),
        wrapped(
            "Le widget marche sans compte : pochette, paroles et commandes. Pour voir la file « À suivre », connecte ton compte :",
            13.0,
            GAINSBORO,
            360.0,
        )
        .margin(th(0.0, 0.0, 0.0, 8.0)),
        wrapped(&steps, 12.0, GRAY, 360.0).margin(th(0.0, 0.0, 0.0, 8.0)),
        padded(button("developer", "Ouvrir developer.spotify.com", false), th(8.0, 3.0, 8.0, 3.0))
            .margin(th(0.0, 0.0, 0.0, 8.0))
            .align(Align::Left),
        text("Client ID", 13.0, GAINSBORO),
        text_box("clientId", client_id).margin(th(0.0, 2.0, 0.0, 8.0)),
        {
            actions.push(if login_enabled { login } else { disabled(login) });
            if connected {
                actions.push(padded(button("logout", "Se déconnecter", false), th(10.0, 4.0, 10.0, 4.0)));
            }
            hstack(actions)
        },
        wrapped(status, 13.0, GRAY, 360.0).margin(th(0.0, 6.0, 0.0, 0.0)),
    ])
    .width(360.0)
}

const GAINSBORO: hub_core::color::Color = hub_core::color::Color::rgb(0xDC, 0xDC, 0xDC);

/// « Ouvrir les liens avec » (`Browsers.Picker`) : marge 10 au-dessus, liste de 220 à gauche.
pub fn browser_picker(names: &[&str], selected: usize) -> Node {
    vstack(vec![
        text("Ouvrir les liens avec", 13.0, GAINSBORO).margin(th(0.0, 0.0, 0.0, 2.0)),
        combo("browser", names, selected).width(220.0).align(Align::Left),
    ])
    .margin(th(0.0, 10.0, 0.0, 0.0))
}

/// Options de YouTube (`YouTubeWidget.CreateSettingsView`).
pub fn youtube_options(channels: &str, mode: usize, oldest: bool, count: String, browsers: &[&str], browser: usize) -> Node {
    let modes: Vec<&str> = hub_core::youtube::MODES.iter().map(|m| m.1).collect();
    let label = |t: &str| text(t, 13.0, GAINSBORO).margin(th(0.0, 10.0, 0.0, 2.0));
    vstack(vec![
        wrapped("Chaînes (une par ligne : lien, @nom ou identifiant)", 13.0, GAINSBORO, 340.0),
        text_area("channels", channels, 110.0).margin(th(0.0, 4.0, 0.0, 0.0)),
        label("Présentation"),
        combo("mode", &modes, mode),
        label("Ordre"),
        combo("sort", &["Plus récentes d'abord", "Plus anciennes d'abord"], usize::from(oldest)),
        label("Nombre de vidéos (1 à 20)"),
        text_box("count", &count).width(60.0).align(Align::Left),
        browser_picker(browsers, browser),
    ])
    .width(340.0)
}

/// Options de Twitch (`TwitchWidget.CreateSettingsView`).
pub fn twitch_options(channels: &str, client_id: &str, secret: &str, browsers: &[&str], browser: usize) -> Node {
    let label = |t: &str, top: f64| wrapped(t, 13.0, GAINSBORO, 368.0).margin(th(0.0, top, 0.0, 2.0));
    vstack(vec![
        label("Chaînes (une par ligne : nom ou lien twitch.tv)", 0.0),
        text_area("channels", channels, 90.0),
        label("Client ID", 10.0),
        text_box("clientId", client_id),
        label("Client Secret (chiffré avec ton compte Windows)", 10.0),
        password_box("secret", secret),
        label(
            "Pour obtenir ces deux codes : sur dev.twitch.tv/console/apps, « Enregistrer votre application », URL de redirection http://localhost, catégorie « Application Integration », puis « Nouveau secret ».",
            10.0,
        ),
        padded(button("devtwitch", "Ouvrir dev.twitch.tv", false), th(0.0, 4.0, 0.0, 4.0)).align(Align::Left),
        browser_picker(browsers, browser),
    ])
}

/// Options des Applications (`AppsWidget.CreateSettingsView`) : nombre choisi, bouton qui ouvre la liste.
pub fn notification_options(app: &str, important: &str, count: &str) -> Node {
    let label = |s: &str| text(s, 13., GAINSBORO).margin(th(0., 8., 0., 4.));
    vstack(vec![
        label("Application (vide pour toutes)"),
        text_box("app", app),
        label("Applications prioritaires, séparées par une virgule"),
        text_box("important", important),
        label("Nombre de notifications (1 à 20)"),
        text_box("count", count).width(60.).align(Align::Left),
    ])
    .width(340.)
}
pub fn apps_options(count: usize) -> Node {
    vstack(vec![
        text(&format!("{count} application(s) choisie(s)"), 13.0, GAINSBORO).margin(th(0.0, 0.0, 0.0, 6.0)),
        padded(button("chooseapps", "Choisir les applications…", false), th(10.0, 4.0, 10.0, 4.0)).align(Align::Left),
    ])
}

/// « Choisir les applications » (`AppPicker`) : recherche, liste de 340 × 360 à cases, Annuler / Enregistrer.
pub fn app_chooser(query: &str, rows: Vec<String>, checked: Vec<bool>) -> Form {
    Form {
        title: "Choisir les applications".into(),
        body: vstack(vec![
            label("Rechercher"),
            text_box("search", query).width(340.0).align(Align::Left).margin(th(0.0, 0.0, 0.0, 8.0)),
            check_list("apps", rows, checked, 340.0, 360.0).align(Align::Left),
            ok_cancel("Annuler", "Enregistrer"),
        ]),
    }
}

/// Identifiants des lignes d'une liste réglable (nom, adresse, croix), créés une fois pour toutes.
pub fn row_ids(i: usize) -> Option<(&'static str, &'static str, &'static str)> {
    static IDS: std::sync::OnceLock<Vec<(&'static str, &'static str, &'static str)>> = std::sync::OnceLock::new();
    let ids = IDS.get_or_init(|| {
        (0..100)
            .map(|k| {
                let leak = |p: &str| -> &'static str { Box::leak(format!("{p}{k}").into_boxed_str()) };
                (leak("rowname"), leak("rowvalue"), leak("rowdel"))
            })
            .collect()
    });
    ids.get(i).copied()
}

/// Rang d'une ligne depuis son identifiant (« rowname3 » → (« rowname », 3)).
pub fn row_of(id: &str) -> Option<(&'static str, usize)> {
    ["rowname", "rowvalue", "rowdel"].into_iter().find_map(|p| id.strip_prefix(p).and_then(|k| k.parse().ok()).map(|k| (p, k)))
}

/// Options des Sites (`SitesWidget.CreateSettingsView`) : une ligne nom (90) + adresse + ✕ par site.
pub fn launcher_options(count: usize, sites: Node) -> Node {
    vstack(vec![apps_options(count).margin(th(0., 0., 0., 12.)), sites])
}
pub fn sites_options(rows: &[(String, String)], browsers: &[&str], browser: usize) -> Node {
    let mut items = vec![text("Nom et adresse de chaque site", 13.0, GAINSBORO).margin(th(0.0, 0.0, 0.0, 6.0))];
    let center = ((crate::dialog::text_box_height() - 22.0) / 2.0).max(0.0);
    for (i, (name, url)) in rows.iter().enumerate() {
        let Some((n, u, d)) = row_ids(i) else { break };
        items.push(
            dock(
                vec![
                    text_box(n, name).width(90.0).margin(th(0.0, 0.0, 6.0, 0.0)),
                    text_box(u, url),
                    icon_button(d, "close", 10.0, hub_core::color::Color::rgb(0x80, 0x80, 0x80), 6.0).margin(th(0.0, center, 0.0, 0.0)),
                ],
                1,
            )
            .margin(th(0.0, 0.0, 0.0, 6.0)),
        );
    }
    items.push(padded(button("addrow", "+ Ajouter un site", false), th(0.0, 4.0, 0.0, 4.0)).align(Align::Left));
    items.push(browser_picker(browsers, browser));
    vstack(items)
}

/// Options du Minuteur (`TimerWidget.CreateSettingsView`).
pub fn timer_options(minutes: &str) -> Node {
    vstack(vec![text("Durée en minutes", 13.0, GAINSBORO), text_box("minutes", minutes).width(80.0).align(Align::Left)])
}

/// Options de la Météo (`WeatherWidget.CreateSettingsView`) : la ville, champ de 220.
pub fn extra_options(kind: &str, options: &std::collections::BTreeMap<String, String>) -> Node {
    let get = |key: &str| options.get(key).map(String::as_str);
    match kind {
        "reminders" => vstack(vec![
            text("Sépare les rappels par un point-virgule", 14., GAINSBORO),
            text_box("tasks", get("tasks").unwrap_or("")),
            text("Clique sur une ligne pour la cocher ou la réactiver.", 12., MUTED),
        ]),
        "world" => vstack(vec![
            text("Villes séparées par une virgule", 14., GAINSBORO),
            text_box("cities", get("cities").unwrap_or("Paris, Londres, New York, Tokyo")),
            text("Paris, Londres, Montréal, New York, Los Angeles, Tokyo,", 12., MUTED),
            text("Sydney, Dubaï, Berlin, Rome, Madrid, Pékin, Séoul, UTC", 12., MUTED),
        ]),
        _ => {
            let photo = kind == "photos";
            let mut rows = vec![
                button("chooseFiles", if photo { "Choisir des photos…" } else { "Choisir des fichiers…" }, true),
                text("Sélection multiple avec Ctrl. Chemins séparés par |", 12., MUTED).margin(th(0., 14., 0., 4.)),
                text_box("paths", get("paths").unwrap_or("")),
            ];
            if photo {
                rows.extend([
                    text("Diaporama en secondes (0 pour une image fixe)", 13., GAINSBORO).margin(th(0., 14., 0., 4.)),
                    text_box("secondsPhoto", get("secondsPhoto").unwrap_or("30")),
                    text("Clique sur la photo pour passer à la suivante.", 12., MUTED),
                ]);
            } else {
                rows.push(text("Clique pour afficher le fichier dans l’Explorateur.", 12., MUTED));
            }
            vstack(rows)
        }
    }
}
pub fn discord_options(guild: &str, favorites: &str) -> Node {
    vstack(vec![
        text("Identifiant du serveur ou lien vers un salon", 13., GAINSBORO),
        text_box("guild", guild),
        text("Le widget public du serveur doit être activé.", 12., MUTED),
        text("Pseudos favoris séparés par des virgules", 13., GAINSBORO).margin(th(0., 12., 0., 3.)),
        text_box("favorites", favorites),
        text("La liste publique est limitée à 100 membres.", 12., MUTED),
        text("Le bouton micro agit sur le micro Windows par défaut.", 12., MUTED).margin(th(0., 12., 0., 0.)),
    ])
}
pub fn weather_options(city: &str) -> Node {
    vstack(vec![text("Ville", 13.0, GAINSBORO), text_box("city", city).width(220.0).align(Align::Left)])
}

/// Options de Mon PC (`PcWidget.CreateSettingsView`) : présentation, mesures montrées, lecteur.
pub fn pc_options(mode: usize, shown: &[bool], drive: &str) -> Node {
    let names: Vec<&str> = hub_core::pc::MODES.iter().map(|m| m.1).collect();
    let mut items = vec![
        text("Présentation", 13.0, GAINSBORO).margin(th(0.0, 0.0, 0.0, 2.0)),
        combo("mode", &names, mode).width(220.0).align(Align::Left).margin(th(0.0, 0.0, 0.0, 10.0)),
    ];
    for (i, id) in PC_CHECKS.iter().enumerate() {
        items.push(check(id, hub_core::pc::LABELS[i], shown[i]).margin(th(0.0, 3.0, 0.0, 3.0)));
    }
    items.push(text("Lecteur (ex. C:\\)", 13.0, GAINSBORO).margin(th(0.0, 8.0, 0.0, 2.0)));
    items.push(text_box("drive", drive).width(80.0).align(Align::Left));
    vstack(items)
}

/// Identifiants des cases de Mon PC, dans l'ordre de `hub_core::pc::ALL_STATS`.
pub const PC_CHECKS: [&str; 6] = ["show-cpu", "show-ram", "show-gpu", "show-temp", "show-disk", "show-net"];
