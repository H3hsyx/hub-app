//! Port de LayoutTemplatesTests.cs, MotionMathTests.cs, GestureRecognizerTests.cs, GestureSurfaceTests.cs.
use hub_core::gesture::{is_surface, preview_progress, GestureRecognizer, GestureResult};
use hub_core::motion::{parallax, stagger};
use hub_core::primitives::{pt, rect, size};
use hub_core::templates::{arrange, ALL};
use hub_core::{Vector, WidgetInstance};

fn mes_widgets() -> Vec<WidgetInstance> {
    ["clock", "notes", "pc", "notifications", "youtube", "sites", "apps", "twitch", "weather", "music"]
        .iter()
        .map(|t| WidgetInstance { kind: (*t).into(), ..Default::default() })
        .collect()
}

#[test]
fn chaque_modele_place_tout_dans_l_ecran_sans_chevauchement() {
    let screen = size(2560.0, 1440.0);
    let widgets = mes_widgets();
    for t in ALL {
        let r = arrange(t, &widgets, screen);
        assert_eq!(r.len(), widgets.len(), "{}", t.id);
        for a in &r {
            assert!(
                a.left() >= 0.0 && a.top() >= 0.0 && a.right() <= screen.width + 0.001 && a.bottom() <= screen.height + 0.001,
                "{} {a:?} hors écran",
                t.id
            );
            assert!(a.width > 40.0 && a.height > 40.0);
        }
        for i in 0..r.len() {
            for j in i + 1..r.len() {
                let ok = r[i].intersect(&r[j]).is_none_or(|x| x.width * x.height < 1.0);
                assert!(ok, "{}: {:?} chevauche {:?}", t.id, r[i], r[j]);
            }
        }
    }
}

#[test]
fn trois_colonnes_youtube_au_centre_et_colonne_vide_supprimee() {
    let screen = size(2560.0, 1440.0);
    let widgets = mes_widgets();
    let idx = |ws: &[WidgetInstance], k: &str| ws.iter().position(|w| w.kind == k).unwrap();
    let r = arrange(&ALL[0], &widgets, screen);
    let yt = r[idx(&widgets, "youtube")];
    assert!(yt.left() > r[idx(&widgets, "clock")].right());
    assert!(yt.right() < r[idx(&widgets, "apps")].left());

    let sans: Vec<_> = widgets.into_iter().filter(|w| w.kind != "youtube").collect();
    let r2 = arrange(&ALL[0], &sans, screen);
    assert!(r2[idx(&sans, "clock")].width > 1000.0);
}

#[test]
fn aucun_widget_rien_a_placer() {
    assert!(arrange(&ALL[0], &[], size(1920.0, 1080.0)).is_empty());
}

#[test]
fn apparition_dans_l_ordre_de_lecture_et_plafonnee() {
    let cards = [rect(800.0, 20.0, 100.0, 100.0), rect(20.0, 30.0, 100.0, 100.0), rect(20.0, 400.0, 100.0, 100.0)];
    assert_eq!(stagger(&cards), vec![35.0, 0.0, 70.0]);
    let many: Vec<_> = (0..30).map(|i| rect(i as f64 * 10.0, 0.0, 5.0, 5.0)).collect();
    assert!(stagger(&many).iter().all(|d| *d <= 280.0));
}

#[test]
fn parallaxe_opposee_a_la_souris_et_limitee() {
    let s = size(1000.0, 500.0);
    assert_eq!(parallax(pt(500.0, 250.0), s, 3.0), Vector { x: -0.0, y: -0.0 });
    assert_eq!(parallax(pt(1000.0, 500.0), s, 3.0), Vector { x: -3.0, y: -3.0 });
    assert_eq!(parallax(pt(-500.0, -500.0), s, 3.0), Vector { x: 3.0, y: 3.0 });
    assert_eq!(parallax(pt(1.0, 1.0), size(0.0, 0.0), 3.0), Vector::default());
}

fn swipe(scale: f64, from: (f64, f64), to: (f64, f64), ms: i32) -> GestureResult {
    let mut r = GestureRecognizer::new(scale);
    r.press(pt(from.0, from.1), 1000);
    r.release(pt(to.0, to.1), 1000 + ms, true)
}

#[test]
fn gestes() {
    use GestureResult::*;
    assert_eq!(Gesture, swipe(1.0, (100.0, 500.0), (300.0, 520.0), 200)); // glissé droite rapide
    assert_eq!(Gesture, swipe(1.0, (500.0, 500.0), (300.0, 490.0), 200)); // gauche
    assert_eq!(Replay, swipe(1.0, (100.0, 500.0), (101.0, 500.0), 80)); // clic simple
    assert_eq!(Replay, swipe(1.0, (100.0, 500.0), (200.0, 500.0), 150)); // trop court
    assert_eq!(Replay, swipe(1.0, (100.0, 500.0), (400.0, 500.0), 900)); // trop lent
    assert_eq!(Replay, swipe(1.0, (100.0, 500.0), (300.0, 650.0), 200)); // trop vertical
    assert_eq!(Replay, swipe(1.25, (100.0, 500.0), (240.0, 500.0), 200)); // zoom 125 % : seuil agrandi
    assert_eq!(Gesture, swipe(1.25, (100.0, 500.0), (260.0, 500.0), 200));
}

#[test]
fn apercu_suit_la_distance_dans_les_deux_sens() {
    let s = pt(400.0, 500.0);
    assert_eq!(preview_progress(s, s, 1.0), 0.0);
    assert_eq!(preview_progress(s, pt(405.0, 500.0), 1.0), 0.0);
    assert_eq!(preview_progress(s, pt(464.0, 500.0), 1.0), 0.5);
    assert_eq!(preview_progress(s, pt(336.0, 500.0), 1.0), 0.5);
    assert_eq!(preview_progress(s, pt(550.0, 500.0), 1.0), 1.0);
    assert_eq!(preview_progress(s, pt(550.0, 600.0), 1.0), 0.0);
}

#[test]
fn retour_au_point_de_depart_annule_le_geste() {
    let s = pt(400.0, 500.0);
    let mut r = GestureRecognizer::new(1.0);
    r.press(s, 1000);
    assert_eq!(GestureResult::Replay, r.release(s, 2500, false));
}

#[test]
fn relachement_apres_une_longue_pression_au_seuil_ouvre_le_hub() {
    let mut r = GestureRecognizer::new(1.25);
    r.press(pt(400.0, 500.0), 1000);
    assert_eq!(GestureResult::Gesture, r.release(pt(550.0, 500.0), 2500, false));
}

#[test]
fn release_sans_press_replay() {
    assert_eq!(GestureResult::Replay, GestureRecognizer::new(1.0).release(pt(300.0, 500.0), 100, true));
}

#[test]
fn compteur_qui_repasse_par_zero_geste() {
    let mut r = GestureRecognizer::new(1.0);
    r.press(pt(100.0, 500.0), i32::MAX - 50);
    assert_eq!(GestureResult::Gesture, r.release(pt(300.0, 500.0), i32::MAX.wrapping_add(150), true));
}

#[test]
fn surfaces() {
    for c in ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"] {
        assert!(is_surface(c));
    }
    for c in ["Chrome_WidgetWin_1", "UnityWndClass", "CabinetWClass", ""] {
        assert!(!is_surface(c));
    }
}
