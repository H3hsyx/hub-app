//! Port de GeometryTests.cs, LayoutTemplatesTests.Assign et ScreenTests (partie calcul).
use hub_core::geometry::*;
use hub_core::primitives::{rect, size};
use hub_core::{WidgetInstance, WidgetPlacement};

const SCREEN: hub_core::Size = size(1536.0, 864.0);

fn w(x: f64, y: f64, ww: f64, h: f64) -> WidgetInstance {
    WidgetInstance { x, y, w: ww, h, ..Default::default() }
}
fn near(a: f64, b: f64, digits: i32) {
    assert!((a - b).abs() < 10f64.powi(-digits), "{a} != {b}");
}

#[test]
fn to_pixels_fractions() {
    assert_eq!(rect(384.0, 432.0, 768.0, 216.0), to_pixels(&w(0.25, 0.5, 0.5, 0.25), SCREEN));
}

#[test]
fn from_pixels_aller_retour() {
    let a = w(0.123, 0.456, 0.2, 0.3);
    let mut c = WidgetInstance::default();
    from_pixels(&mut c, to_pixels(&a, SCREEN), SCREEN);
    near(a.x, c.x, 9);
    near(a.y, c.y, 9);
    near(a.w, c.w, 9);
    near(a.h, c.h, 9);
}

#[test]
fn clamp_cas_limites() {
    let mut a = w(0.9, 0.1, 0.2, 0.2);
    clamp_widget(&mut a);
    near(a.x, 0.8, 9);
    let mut b = w(-0.1, -0.3, 0.2, 0.2);
    clamp_widget(&mut b);
    assert_eq!((b.x, b.y), (0.0, 0.0));
    let mut c = w(0.1, 0.1, 0.01, 0.2);
    clamp_widget(&mut c);
    near(c.w, 0.05, 9);
    let mut d = w(0.3, 0.1, 1.4, 0.2);
    clamp_widget(&mut d);
    assert_eq!((d.w, d.x), (1.0, 0.0));
}

#[test]
fn taille_stable_et_ancrage_du_centre_sur_les_trois_resolutions() {
    let a = w(0.375, 0.375, 0.25, 0.25);
    for vp in [size(1920.0, 1080.0), size(2560.0, 1440.0), size(3840.0, 2160.0)] {
        let b = to_viewport(&a, vp);
        assert_eq!((b.width, b.height), (384.0, 216.0));
        assert_eq!(vp.width / 2.0, b.left() + b.width / 2.0);
        assert_eq!(vp.height / 2.0, b.top() + b.height / 2.0);
    }
}

#[test]
fn ancienne_carte_ancree_au_coin_droit_reste_au_coin_droit() {
    assert_eq!(rect(1664.0, 936.0, 384.0, 216.0), to_viewport(&w(0.75, 0.75, 0.25, 0.25), size(2048.0, 1152.0)));
}

#[test]
fn redimensionnement_conserve_la_taille_choisie_au_dela_de_la_reference() {
    let mut a = w(0.25, 0.25, 0.25, 0.25);
    let vp = size(2560.0, 1440.0);
    let bounds = rect(160.0, 40.0, 1700.0, 950.0);
    from_viewport(&mut a, bounds, vp);
    assert_eq!(bounds, to_viewport(&a, vp));
    assert_eq!(bounds.size(), to_viewport(&a, size(3840.0, 2160.0)).size());
}

#[test]
fn deplacement_sur_petit_ecran_ne_reduit_pas_la_taille_preferee() {
    let mut a = WidgetInstance { placement: Some(WidgetPlacement::new(1.0, 0.5, 1200.0, 200.0)), ..Default::default() };
    from_viewport(&mut a, rect(0.0, 0.0, 700.0, 200.0), size(700.0, 500.0));
    assert_eq!(rect(400.0, 0.0, 1200.0, 200.0), to_viewport(&a, size(1600.0, 900.0)));
}

#[test]
fn agencement_range_2k_rapetisse_sur_ecran_hd() {
    let a = WidgetInstance {
        placement: Some(WidgetPlacement::with_viewport(1919.0 / (2560.0 - 609.0), 80.0 / (1440.0 - 205.0), 609.0, 205.0, 2560.0, 1440.0)),
        ..Default::default()
    };
    let r = to_viewport(&a, size(1536.0, 864.0));
    near(r.width, 609.0 * 0.6, 6);
    near(r.height, 205.0 * 0.6, 6);
    near(r.x, 1919.0 * 0.6, 6);
    near(r.y, 80.0 * 0.6, 6);
    assert_eq!(rect(1919.0, 80.0, 609.0, 205.0), to_viewport(&a, size(2560.0, 1440.0)));
}

#[test]
fn redimensionner_sur_ecran_hd_garde_l_echelle_du_2k() {
    let mut a =
        WidgetInstance { placement: Some(WidgetPlacement::with_viewport(0.0, 0.0, 600.0, 200.0, 2560.0, 1440.0)), ..Default::default() };
    from_viewport(&mut a, rect(0.0, 0.0, 480.0, 120.0), size(1536.0, 864.0));
    let p = a.placement.unwrap();
    near(p.width_dip, 800.0, 6);
    assert_eq!(p.viewport_width, 2560.0);
    near(to_viewport(&a, size(2560.0, 1440.0)).width, 800.0, 6);
}

#[test]
fn contenu_reduit_du_meme_facteur_que_la_carte() {
    let a =
        WidgetInstance { placement: Some(WidgetPlacement::with_viewport(0.0, 0.0, 600.0, 200.0, 2560.0, 1440.0)), ..Default::default() };
    near(content_scale(&a, size(1536.0, 864.0)), 0.6, 6);
    assert_eq!(content_scale(&a, size(3840.0, 2160.0)), 1.0);
}

#[test]
fn assign_garde_le_rectangle_et_l_ecran_de_reference() {
    let mut a = WidgetInstance::default();
    assign(&mut a, rect(100.0, 50.0, 400.0, 300.0), SCREEN);
    assert_eq!(rect(100.0, 50.0, 400.0, 300.0), to_viewport(&a, SCREEN));
    assert_eq!(a.placement.unwrap().viewport_width, 1536.0);
}

#[test]
fn ecran_du_hub_position_dans_le_hub() {
    let r = to_logical(rect(-2460.0, 1400.0, 40.0, 40.0), rect(-2560.0, 0.0, 2560.0, 1440.0), 1.25, 1.25);
    assert_eq!(Some(rect(80.0, 1120.0, 32.0, 32.0)), r);
}

#[test]
fn autre_ecran_none() {
    assert_eq!(None, to_logical(rect(100.0, 1400.0, 32.0, 32.0), rect(-1920.0, 0.0, 1920.0, 1080.0), 1.0, 1.0));
}

#[test]
fn canvas_cartes_suivent_le_viewport_sans_agrandir() {
    // ScreenTests.CanvasDuHubSuitLeViewport... : horloge 0.2 x 0.14 du catalogue, centrée
    let a = WidgetInstance { kind: "clock".into(), x: 0.4, y: 0.08, w: 0.2, h: 0.14, ..Default::default() };
    for vp in [size(1920.0, 1080.0), size(2560.0, 1440.0), size(3840.0, 2160.0)] {
        let r = to_viewport(&a, vp);
        near(r.width, 307.2, 6);
        near(r.x, (vp.width - r.width) / 2.0, 6);
    }
}
