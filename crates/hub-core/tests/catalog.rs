//! Port de CatalogTests.cs.
use hub_core::catalog::{find, ALL};
use hub_core::icons::get;

#[test]
fn ids_uniques() {
    let mut ids: Vec<_> = ALL.iter().map(|t| t.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), ALL.len());
}

#[test]
fn ordre_du_selecteur() {
    let ids: Vec<_> = ALL.iter().map(|t| t.id).collect();
    assert_eq!(
        ids,
        [
            "clock",
            "clockweather",
            "music",
            "spotify",
            "spotify-lyrics",
            "youtube",
            "twitch",
            "launcher",
            "apps",
            "sites",
            "notifications",
            "pc",
            "system",
            "weather",
            "timer",
            "calendar",
            "notes",
            "photos",
            "reminders",
            "world",
            "battery",
            "files",
            "tapo",
            "discord"
        ]
    );
}

#[test]
fn tailles_dans_l_ecran_et_icones() {
    for t in ALL {
        assert!((0.01..=1.0).contains(&t.default_w) && (0.01..=1.0).contains(&t.default_h), "{}", t.id);
        assert_ne!(get(t.icon), "M0,0", "{}", t.id); // IconsTests.Catalogue_ChaqueTypeAUneIcone
    }
    assert!(find("inconnu").is_none());
    assert_eq!(find("timer").unwrap().name, "Minuteur");
}

#[test]
fn musique_retiree_de_ajouter() {
    use hub_core::catalog::{addable, find};
    assert!(addable().all(|t| t.id != "music"));
    assert!(addable().any(|t| t.id == "spotify"));
    assert!(find("music").is_some(), "une carte Musique déjà posée reste reconnue (rien n'est perdu)");
}
