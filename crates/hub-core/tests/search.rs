use hub_core::catalog::ALL;
use hub_core::search::{fold, matches};

#[test]
fn sans_accents_ni_casse() {
    assert_eq!(fold("Météo À Noël"), "meteo a noel");
    assert!(matches("Météo", "meteo"));
    assert!(matches("Météo", "  MÉT "));
    assert!(!matches("Horloge", "meteo"));
}

#[test]
fn recherche_me_comme_le_csharp() {
    let found: Vec<_> = ALL.iter().filter(|t| matches(t.name, "me")).map(|t| t.name).collect();
    assert_eq!(found, ["Horloge et météo", "Volume et système", "Météo"]);
}
