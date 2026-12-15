//! Les boîtes de dialogue du hub, décrites comme dans `Dialogs.cs` (mêmes textes, mêmes marges, même ordre).
//! Le contenu est un arbre `ui::Node` posé dans le cadre commun (`dialog::draw_frame`).

use crate::dialog::{draw_frame, BODY_TOP, BODY_X, MUTED, TEXT};
use crate::gpu::Gpu;
use crate::ui::*;
use hub_core::primitives::{rect, Rect, Size};
use hub_core::HubSettings;
use windows::core::Result;

/// Une boîte de dialogue : titre et contenu.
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

    pub fn draw(&self, gpu: &Gpu, state: &UiState, close_hover: bool, paint: &mut dyn FnMut(&str, Rect) -> Result<()>) -> Result<Size> {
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
    let slide = |id, l: &str, min, max, v| vec![label(l), slider(id, min, max, v).width(280.0)];
    let mut left = Vec::new();
    left.extend(slide("blur", "Intensité du flou", 0.0, 100.0, s.blur_radius));
    left.extend(slide("dim", "Assombrissement du fond", 0.0, 1.0, s.dim));
    left.extend(slide("offset", "Décalage du bouton (s'il est affiché)", -200.0, 400.0, s.button_offset_x));
    left.push(label("Raccourci clavier (ex. Win+Alt+H)"));
    left.push(text_box("hotkey", &s.open_hotkey).width(280.0).align(Align::Left));
    left.push(label("Bouton du geste (glisser sur le bureau)"));
    let gesture = if s.gesture_button == "Middle" { 1 } else { 0 };
    left.push(combo("gesture", &GESTURES.map(|g| g.1), gesture).width(280.0).align(Align::Left));
    left.push(check("reduce", "Réduire les animations", s.reduce_motion).margin(th(0.0, 16.0, 0.0, 0.0)));
    left.push(check("snap", "Grille magnétique et guides (mode édition)", s.snap).margin(th(0.0, 8.0, 0.0, 0.0)));
    left.push(check("taskbar", "Afficher le bouton dans la barre des tâches", s.show_taskbar_button).margin(th(0.0, 8.0, 0.0, 0.0)));
    left.push(hstack(vec![
        padded(button("quit", "Quitter Hub", false), th(12.0, 4.0, 12.0, 4.0)).margin(th(0.0, 16.0, 0.0, 0.0)),
        padded(button("uninstall", "Désinstaller Hub…", false), th(12.0, 4.0, 12.0, 4.0)).margin(th(8.0, 16.0, 0.0, 0.0)),
    ]));
    // numéro de la version installée : pratique pour vérifier qu'une mise à jour est bien passée
    left.push(with_opacity(text(&format!("Hub {version}"), 11.0, TEXT), 0.5).margin(th(0.0, 14.0, 0.0, 0.0)));
    left.push(check("autostart", "Démarrer avec Windows", autostart).margin(th(0.0, 8.0, 0.0, 0.0)));
    left.push(check("updates", &format!("Proposer les mises à jour (version {version})"), s.auto_update).margin(th(0.0, 8.0, 0.0, 0.0)));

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
    let mut none = |_: &str, _: Rect| Ok(());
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

/// `WidgetSettingsDialog`, onglet « Carte » : verre liquide, fond, transparence, coins, bordure, ombre.
/// Les onglets « Texte » et « Options » viennent avec chaque widget (phase 5).
pub fn widget_settings(type_name: &str, s: &hub_core::WidgetStyle) -> Form {
    let card = vstack(vec![
        line("Verre liquide", check("glass", "", s.liquid_glass.unwrap_or(true))),
        line("Fond", colors("background", &CARD_COLORS, &s.background)),
        line("Transparence", slider_value("opacity", 0.0, 1.0, s.opacity, Unit::Percent)),
        line("Coins", slider_value("corners", 0.0, 40.0, s.corner_radius, Unit::Px)),
        line("Bordure", check("border", "", s.border)),
        line("Ombre", check("shadow", "", s.shadow)),
    ]);
    Form {
        title: type_name.into(),
        body: vstack(vec![tabs(&["Carte"], 0, card).width(400.0).margin(th(-16.0, 0.0, -16.0, 0.0)), ok_cancel("Annuler", "Enregistrer")]),
    }
}
