//! Courbes d'animation identiques à WPF, et port de HubMotionTests.cs (état final, rien ne traîne).
use hub_core::motion::{appear, timing, Easing, Tween};

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}

#[test]
fn courbes_ease_out_de_wpf() {
    near(Easing::Cubic.ease_out(0.5), 0.875); // 1 - 0,5³
    near(Easing::Quadratic.ease_out(0.5), 0.75);
    near(Easing::Linear.ease_out(0.3), 0.3);
    for e in [Easing::Cubic, Easing::Quadratic, timing::RELEASE] {
        near(e.ease_out(0.0), 0.0);
        near(e.ease_out(1.0), 1.0);
    }
}

#[test]
fn elastique_depasse_puis_revient() {
    // ElasticEase { Oscillations = 1, Springiness = 5 } en EaseOut : dépasse la cible puis s'y pose
    let e = timing::RELEASE;
    let peak = (1..100).map(|i| e.ease_out(i as f64 / 100.0)).fold(0.0, f64::max);
    assert!(peak > 1.0 && peak < 1.2, "dépassement {peak}");
    // valeur calculée avec la formule de WPF : 1 - expo(0,5) * sin((2π + π/2) * 0,5)
    let expo = ((5.0f64 * 0.5).exp() - 1.0) / (5f64.exp() - 1.0);
    near(e.ease_out(0.5), 1.0 - expo * ((std::f64::consts::PI * 2.5) * 0.5).sin());
}

#[test]
fn tween_attend_son_delai_et_finit_a_la_cible() {
    let t = Tween::new(14.0, 0.0, 1000.0, 380.0, Easing::Cubic).delayed(100.0);
    near(t.value(1050.0), 14.0);
    near(t.value(1480.0), 0.0);
    near(t.value(5000.0), 0.0);
    assert!(!t.finished(1479.0) && t.finished(1480.0));
}

#[test]
fn apparition_invisible_pendant_le_delai_puis_etat_normal() {
    let (o, y, s) = appear(60.0, 120.0, 1.0);
    assert_eq!(o, 0.0); // pas de clignotement
    near(y, 14.0);
    near(s, 0.96);
    let (o, y, s) = appear(120.0 + 700.0, 120.0, 1.0);
    near(o, 1.0);
    near(y, 0.0);
    near(s, 1.0);
    // en mode édition, la carte revient à son échelle de base
    near(appear(2000.0, 0.0, timing::EDIT_SCALE).2, timing::EDIT_SCALE);
}
