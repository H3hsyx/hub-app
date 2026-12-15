//! Port de SnappingTests.cs (magnétisme, historique, Smart Resize).
use hub_core::history::{LayoutHistory, LayoutSnapshot};
use hub_core::primitives::{rect, size};
use hub_core::shape::{WidgetShape, WidgetSizeClass};
use hub_core::snapping::{overlaps, snap};
use hub_core::WidgetInstance;

const SCREEN: hub_core::Size = size(1920.0, 1080.0);

#[test]
fn s_accroche_juste_apres_une_autre_carte_avec_l_ecart_standard() {
    let r = snap(rect(423.0, 140.0, 200.0, 100.0), &[rect(100.0, 100.0, 300.0, 200.0)], SCREEN, false);
    assert_eq!(r.rect.x, 416.0);
    assert_eq!(r.vertical_guides, vec![416.0]);
}

#[test]
fn s_aligne_sur_le_haut_d_une_autre_carte() {
    let r = snap(rect(700.0, 106.0, 200.0, 100.0), &[rect(100.0, 100.0, 300.0, 200.0)], SCREEN, false);
    assert_eq!(r.rect.y, 100.0);
    assert_eq!(r.horizontal_guides, vec![100.0]);
}

#[test]
fn loin_de_tout_ne_bouge_pas() {
    let m = rect(800.0, 500.0, 200.0, 100.0);
    let r = snap(m, &[rect(100.0, 100.0, 300.0, 200.0)], SCREEN, false);
    assert_eq!(r.rect, m);
    assert!(r.vertical_guides.is_empty() && r.horizontal_guides.is_empty());
}

#[test]
fn redimensionner_accroche_le_bord_droit_a_la_marge() {
    let r = snap(rect(1500.0, 100.0, 398.0, 200.0), &[], SCREEN, true);
    assert_eq!(r.rect.x, 1500.0);
    assert_eq!(r.rect.right(), 1920.0 - 16.0);
}

#[test]
fn chevauchement() {
    assert!(overlaps(&rect(0.0, 0.0, 100.0, 100.0), &rect(50.0, 50.0, 100.0, 100.0)));
    assert!(!overlaps(&rect(0.0, 0.0, 100.0, 100.0), &rect(116.0, 0.0, 100.0, 100.0)));
}

#[test]
fn historique_annuler_retablir_position_et_cartes_retirees() {
    let a = WidgetInstance { kind: "clock".into(), x: 0.1, ..Default::default() };
    let b = WidgetInstance { kind: "notes".into(), x: 0.5, ..Default::default() };
    let (a_id, b_id) = (a.id.clone(), b.id.clone());
    let mut widgets = vec![a, b];
    let mut h = LayoutHistory::new(LayoutSnapshot::capture(&widgets));

    widgets[0].x = 0.3;
    h.commit(LayoutSnapshot::capture(&widgets)); // déplacement
    widgets.retain(|w| w.id != b_id);
    h.commit(LayoutSnapshot::capture(&widgets)); // retrait

    let (added, removed) = LayoutHistory::restore(&h.undo().unwrap(), &mut widgets);
    assert_eq!(added, vec![b_id.clone()]); // b revient
    assert!(removed.is_empty());
    assert_eq!(widgets.len(), 2);

    LayoutHistory::restore(&h.undo().unwrap(), &mut widgets);
    assert_eq!(widgets.iter().find(|w| w.id == a_id).unwrap().x, 0.1);

    LayoutHistory::restore(&h.redo().unwrap(), &mut widgets);
    assert_eq!(widgets.iter().find(|w| w.id == a_id).unwrap().x, 0.3);
    assert!(h.can_redo());
}

#[test]
fn historique_sans_changement_rien_a_annuler() {
    let widgets = vec![WidgetInstance { kind: "clock".into(), ..Default::default() }];
    let mut h = LayoutHistory::new(LayoutSnapshot::capture(&widgets));
    h.commit(LayoutSnapshot::capture(&widgets));
    assert!(!h.can_undo());
}

#[test]
fn historique_limite_a_50_etats() {
    let mut widgets = vec![WidgetInstance::default()];
    let mut h = LayoutHistory::new(LayoutSnapshot::capture(&widgets));
    for i in 1..=60 {
        widgets[0].x = i as f64 / 100.0;
        h.commit(LayoutSnapshot::capture(&widgets));
    }
    let mut n = 0;
    while h.undo().is_some() {
        n += 1;
    }
    assert_eq!(n, 50);
    assert_eq!(widgets[0].x, 0.6); // l'instantané ne touche pas la liste tant qu'on ne restaure pas
}

#[test]
fn classes() {
    for (w, h, c) in [
        (180.0, 120.0, WidgetSizeClass::Compact),
        (320.0, 200.0, WidgetSizeClass::Medium),
        (600.0, 400.0, WidgetSizeClass::Large),
        (150.0, 400.0, WidgetSizeClass::Compact),
    ] {
        assert_eq!(WidgetShape::of(w, h, None).size, c, "{w}x{h}");
    }
}

#[test]
fn orientation() {
    assert!(WidgetShape::of(600.0, 200.0, None).horizontal);
    assert!(WidgetShape::of(200.0, 400.0, None).vertical);
    assert!(!WidgetShape::of(300.0, 300.0, None).horizontal);
}

#[test]
fn hysteresis_pas_d_aller_retour_autour_du_seuil() {
    let medium = WidgetShape::of(300.0, 160.0, None);
    assert_eq!(medium.size, WidgetSizeClass::Medium);
    assert_eq!(WidgetShape::of(300.0, 146.0, Some(medium)).size, WidgetSizeClass::Medium);
    assert_eq!(WidgetShape::of(300.0, 140.0, Some(medium)).size, WidgetSizeClass::Compact);
}

#[test]
fn bandeau() {
    assert!(WidgetShape::of(528.0, 88.0, None).banner);
    assert!(!WidgetShape::of(248.0, 118.0, None).banner);
}
