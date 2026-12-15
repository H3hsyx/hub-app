//! Port de GlassThemeTests.cs.
use hub_core::theme::{apply_quality, GlassTheme};
use hub_core::{HubSettings, WidgetStyle};

#[test]
fn reglages_par_defaut_gardent_la_teinte_d_origine() {
    let t = GlassTheme::default();
    assert!((t.opacity - 1.0).abs() < 1e-6);
    assert_eq!(t.radius, 22.0);
}

#[test]
fn valeurs_hors_limites_bornees() {
    let t = GlassTheme::from_settings(&HubSettings {
        glass_opacity: 5.0,
        glass_refraction: -1.0,
        glass_corner_radius: 999.0,
        ..Default::default()
    });
    assert_eq!((t.opacity, t.refraction, t.radius), (2.0, 0.0, 40.0));
}

#[test]
fn reduire_les_animations() {
    assert!(GlassTheme::from_settings(&HubSettings { reduce_motion: true, ..Default::default() }).reduce_motion);
}

#[test]
fn niveaux_de_qualite() {
    for (q, advanced, refraction) in [("Economie", false, 0.0), ("Equilibre", true, 0.6), ("Ultra", true, 1.0)] {
        let mut s = HubSettings { blur_radius: 80.0, ..Default::default() };
        apply_quality(&mut s, q);
        assert_eq!((s.advanced_graphics, s.glass_refraction, s.quality.as_str()), (advanced, refraction, q));
        if q == "Economie" {
            assert!(s.blur_radius <= 25.0);
        }
    }
}

#[test]
fn arrondi_par_defaut_suit_le_theme() {
    let t = GlassTheme::default();
    assert_eq!(t.corner_radius(&WidgetStyle::default()), 22.0);
    assert_eq!(t.corner_radius(&WidgetStyle { corner_radius: 30.0, ..Default::default() }), 30.0);
    assert_eq!(t.corner_radius(&WidgetStyle { corner_radius: 90.0, ..Default::default() }), 40.0);
}
