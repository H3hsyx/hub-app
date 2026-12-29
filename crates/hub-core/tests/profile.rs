//! Profil utilisateur : port de LayoutStoreTests.cs, FixTests.cs, OptionsNumberTests, TextStyleTests (chargement),
//! ReviewFixTests, SnapshotTests, LayoutOpsTests ; plus la compatibilité avec un fichier écrit par la version C#.
use hub_core::layout::HubLayout;
use hub_core::ops::{bring_to_front, duplicate, WidgetSnapshot};
use hub_core::store::{LayoutStore, MIGRATION_BACKUP};
use hub_core::{TextStyle, WidgetInstance, WidgetPlacement, WidgetStyle};
use std::fs;
use std::path::PathBuf;

struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        let d = std::env::temp_dir().join("HubTestsRust").join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
    fn file(&self) -> PathBuf {
        self.0.join("layout.json")
    }
    fn load_json(&self, json: &str) -> HubLayout {
        fs::write(self.file(), json).unwrap();
        LayoutStore::new(self.file()).load()
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Ouvre un fichier sans partage (comme `FileShare.None` en C#) : toute autre ouverture échoue.
fn lock(p: &std::path::Path, create: bool) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new().read(true).write(true).create(create).truncate(false).share_mode(0).open(p).unwrap()
}

#[test]
fn fichier_absent_retourne_defaut() {
    let d = Dir::new();
    let l = LayoutStore::new(d.file()).load();
    assert_eq!(l.widgets.len(), 1);
    assert_eq!(l.widgets[0].kind, "clock");
}

#[test]
fn save_load_aller_retour_conserve_tout() {
    let d = Dir::new();
    let mut store = LayoutStore::new(d.file());
    let mut layout = HubLayout::default();
    let mut a = WidgetInstance { kind: "clock".into(), x: 0.1, y: 0.2, w: 0.3, h: 0.4, ..Default::default() };
    a.options.insert("format".into(), "12h".into());
    let b = WidgetInstance {
        kind: "clock".into(),
        x: 0.5,
        y: 0.5,
        w: 0.2,
        h: 0.2,
        style: WidgetStyle { background: "#FF0000".into(), opacity: 0.5, ..Default::default() },
        placement: Some(WidgetPlacement::new(0.25, 0.7, 300.0, 180.0)),
        ..Default::default()
    };
    layout.widgets = vec![a, b];
    layout.settings.blur_radius = 70.0;
    store.save(&layout).unwrap();
    assert_eq!(store.load(), layout);
}

#[test]
fn fichier_corrompu_retourne_defaut_et_garde_bak() {
    let d = Dir::new();
    let l = d.load_json("{pas du json");
    assert_eq!(l.widgets[0].kind, "clock");
    assert_eq!(fs::read_to_string(d.0.join("layout.json.bak")).unwrap(), "{pas du json");
}

#[test]
fn save_cree_le_dossier_si_absent() {
    let d = Dir::new();
    let p = d.0.join("sous").join("layout.json");
    LayoutStore::new(&p).save(&HubLayout::initial()).unwrap();
    assert!(p.exists());
}

#[test]
fn save_echec_en_cours_ancien_fichier_intact() {
    let d = Dir::new();
    let mut store = LayoutStore::new(d.file());
    let a = HubLayout::initial();
    store.save(&a).unwrap();
    {
        let _l = lock(&d.0.join("layout.json.tmp"), true);
        let b = HubLayout { widgets: vec![WidgetInstance { kind: "other".into(), ..Default::default() }], ..Default::default() };
        assert!(store.save(&b).is_err());
        assert!(!store.try_save(&b));
    }
    assert_eq!(store.load().widgets[0].id, a.widgets[0].id);
}

#[test]
fn fichier_verrouille_defaut_sans_ecraser_ensuite() {
    let d = Dir::new();
    let mut store = LayoutStore::new(d.file());
    store
        .save(&HubLayout { widgets: vec![WidgetInstance { kind: "clock".into(), x: 0.3, ..Default::default() }], ..Default::default() })
        .unwrap();
    let before = fs::read(d.file()).unwrap();
    let loaded = {
        let _l = lock(&d.file(), false);
        store.load()
    };
    assert!(!store.try_save(&loaded)); // lecture ratée : on n'écrase pas la vraie disposition
    assert_eq!(fs::read(d.file()).unwrap(), before);
    assert!(!d.0.join("layout.json.bak").exists());
}

#[test]
fn collections_nulles_remplacees() {
    let l = Dir::new().load_json(r#"{"Widgets":null,"Settings":null}"#);
    assert!(l.widgets.is_empty());
    assert_eq!(l.settings.open_hotkey, "Win+Alt+H");
}

#[test]
fn valeurs_invalides_corrigees() {
    let l = Dir::new().load_json(
        r#"{"Widgets":[{"Type":"clock","W":0.2,"H":0.2,"Style":{"Background":"blu","CornerRadius":-5},"Options":null},{"Type":"clock","Style":null}],"Settings":{"OpenHotkey":null}}"#,
    );
    assert_eq!(l.widgets[0].style.background, "#FFFFFF");
    assert_eq!(l.widgets[0].style.corner_radius, 0.0);
    assert!(l.widgets[0].options.is_empty());
    assert_eq!(l.widgets[1].style, WidgetStyle::default());
    assert_eq!(l.settings.open_hotkey, "");
}

#[test]
fn element_nul_retire() {
    assert_eq!(Dir::new().load_json(r#"{"Widgets":[null,{"Type":"clock"}]}"#).widgets.len(), 1);
}

#[test]
fn option_nombre_ou_booleen_convertie_en_texte_sans_perdre_la_disposition() {
    let d = Dir::new();
    let l = d.load_json(r#"{"Widgets":[{"Type":"timer","Options":{"minutes":5,"on":true,"x":null}},{"Type":"notes"}]}"#);
    assert_eq!(l.widgets.len(), 2);
    assert_eq!(l.widgets[0].options["minutes"], "5");
    assert_eq!(l.widgets[0].options["on"], "true");
    assert!(!d.0.join("layout.json.bak").exists());
}

#[test]
fn text_styles_absents_ou_nuls_vides() {
    let l =
        Dir::new().load_json(r#"{"Widgets":[{"Type":"clock","TextStyles":null},{"Type":"notes"},{"Type":"pc","TextStyles":{"x":null}}]}"#);
    assert!(l.widgets.iter().all(|w| w.text_styles.is_empty()));
    assert!(l.widgets[0].style.border);
    assert!(!l.widgets[0].style.shadow);
}

#[test]
fn text_styles_conserves() {
    let d = Dir::new();
    let mut store = LayoutStore::new(d.file());
    let mut w = WidgetInstance { kind: "weather".into(), ..Default::default() };
    w.text_styles.insert(
        "temp".into(),
        TextStyle { font: Some("Impact".into()), size: Some(60.0), bold: Some(true), color: Some("#FFD54F".into()), ..Default::default() },
    );
    store.save(&HubLayout { widgets: vec![w], ..Default::default() }).unwrap();
    let s = store.load().widgets[0].text_styles["temp"].clone();
    assert_eq!(
        (s.font.as_deref(), s.size, s.bold, s.color.as_deref(), s.italic),
        (Some("Impact"), Some(60.0), Some(true), Some("#FFD54F"), None)
    );
}

#[test]
fn couleurs_scrgb_pas_de_plantage() {
    let l = Dir::new().load_json(r#"{"Widgets":[{"Type":"clock","Style":{"Background":"sc#1"},"TextStyles":{"time":{"Color":"sc#"}}}]}"#);
    assert_eq!(l.widgets[0].style.background, "#FFFFFF");
}

#[test]
fn bom_utf8_accepte() {
    let l = Dir::new().load_json("\u{feff}{\"Widgets\":[{\"Type\":\"notes\"}]}");
    assert_eq!(l.widgets[0].kind, "notes");
}

/// Fichier tel qu'écrit par la version C# 1.0.3 (CRLF, nombres entiers sans « .0 », secret DPAPI, caractères échappés).
#[test]
fn profil_ecrit_par_la_version_csharp_relu_a_l_identique() {
    let d = Dir::new();
    let l = d.load_json(include_str!("fixtures/layout-csharp-1.0.3.json"));
    assert_eq!(l.widgets.len(), 3);
    let w = &l.widgets[0];
    assert_eq!(w.id, "0915756c-1d2e-4c8f-9a3b-5e6f7a8b9c0d");
    assert_eq!(w.kind, "clockweather");
    assert_eq!(
        w.placement,
        Some(WidgetPlacement::with_viewport(0.01646090534979424, 0.8221596514760168, 616.0, 157.25559900462153, 2560.0, 1440.0))
    );
    assert_eq!(w.style.liquid_glass, None);
    assert_eq!(w.options["city"], "Brest");
    assert_eq!(w.options["place"], "Brest, Bretagne, France");
    let t = &l.widgets[1];
    assert_eq!(t.options["secret"], "dpapi:TEST/Exemple+sBAAAA");
    assert_eq!(t.placement, None);
    assert_eq!(l.widgets[2].text_styles["time"].size, Some(40.0));
    assert_eq!(l.widgets[2].style.liquid_glass, Some(true));
    let s = &l.settings;
    assert_eq!(
        (s.gesture_button.as_str(), s.quality.as_str(), s.glass_corner_radius, s.snap, s.first_run_done, s.auto_update),
        ("Middle", "Equilibre", 22.0, true, true, false)
    );

    // réécrit par Rust puis relu : rien ne change (les clés restent celles du C#)
    let mut store = LayoutStore::new(d.file());
    store.save(&l).unwrap();
    assert_eq!(store.load(), l);
    let text = fs::read_to_string(d.file()).unwrap();
    for key in ["\"Widgets\"", "\"Settings\"", "\"AnchorX\"", "\"LiquidGlass\"", "\"TextStyles\"", "\"AutoUpdate\""] {
        assert!(text.contains(key), "{key}");
    }
}

#[test]
fn premiere_ecriture_garde_une_copie_du_profil_csharp() {
    let d = Dir::new();
    let original = include_str!("fixtures/layout-csharp-1.0.3.json");
    let l = d.load_json(original);
    let store = LayoutStore::new(d.file());
    store.save(&l).unwrap();
    assert_eq!(fs::read_to_string(d.0.join(MIGRATION_BACKUP)).unwrap(), original);
    store.save(&HubLayout::initial()).unwrap(); // les écritures suivantes ne touchent pas à la copie
    assert_eq!(fs::read_to_string(d.0.join(MIGRATION_BACKUP)).unwrap(), original);
}

fn make() -> WidgetInstance {
    let mut w = WidgetInstance { kind: "weather".into(), ..Default::default() };
    w.options.insert("city".into(), "Brest".into());
    w.options.insert("lat".into(), "48.4".into());
    w.text_styles.insert("temp".into(), TextStyle { size: Some(40.0), bold: Some(true), ..Default::default() });
    w
}

#[test]
fn snapshot_restore_exact() {
    let mut w = make();
    let before = serde_json::to_string(&w).unwrap();
    let snap = WidgetSnapshot::take(&w);
    w.style.background = "#000000".into();
    w.style.shadow = true;
    w.options.insert("city".into(), "Paris".into());
    w.options.remove("lat");
    w.text_styles.get_mut("temp").unwrap().size = Some(10.0);
    w.text_styles.insert("city".into(), TextStyle { color: Some("#FF0000".into()), ..Default::default() });
    snap.restore(&mut w);
    assert_eq!(before, serde_json::to_string(&w).unwrap());
}

#[test]
fn duplicate_copie_independante_decalee_en_fin_de_liste() {
    let mut src = make();
    src.x = 0.79;
    src.y = 0.1;
    src.w = 0.2;
    src.h = 0.2;
    let src_id = src.id.clone();
    let mut layout = HubLayout { widgets: vec![src, make()], ..Default::default() };
    let copy = duplicate(&mut layout, 0).clone();
    assert_ne!(copy.id, src_id);
    assert_eq!(layout.widgets.len(), 3);
    assert_eq!(layout.widgets[2].id, copy.id);
    assert!(copy.x >= 0.0 && copy.x <= 1.0 - copy.w);
    assert!((copy.y - 0.12).abs() < 1e-9);
    layout.widgets[2].options.insert("city".into(), "Paris".into());
    assert_eq!(layout.widgets[0].options["city"], "Brest");
}

#[test]
fn bring_to_front_en_fin_de_liste() {
    let (a, b, c) = (make(), make(), make());
    let ids = [a.id.clone(), b.id.clone(), c.id.clone()];
    let mut layout = HubLayout { widgets: vec![a, b, c], ..Default::default() };
    bring_to_front(&mut layout, &ids[0]);
    let now: Vec<_> = layout.widgets.iter().map(|w| w.id.clone()).collect();
    assert_eq!(now, vec![ids[1].clone(), ids[2].clone(), ids[0].clone()]);
}

/// Fichier écrit par la version Rust, relu par la version C# dans `tests/Hub.Tests/RustCompatTests.cs`
/// (retour à l'ancienne version sans perte). Régénérer : `HUB_WRITE_GOLDEN=1 cargo test`.
#[test]
fn dispositions_privees_persistantes() {
    let mut l = HubLayout::default();
    l.settings.private_view = true;
    l.settings.accent_index = 2;
    let w = hub_core::WidgetInstance::default();
    l.settings.layout_slots[2].insert(w.id.clone(), hub_core::geometry::preferred_placement(&w));
    let json = serde_json::to_string(&l).unwrap();
    let loaded: HubLayout = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded.settings, l.settings);
}

#[test]
fn profil_ecrit_par_rust_est_stable() {
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/layout-rust.json");
    let l: HubLayout = serde_json::from_str(include_str!("fixtures/layout-csharp-1.0.3.json")).unwrap();
    let written = serde_json::to_string_pretty(&l).unwrap();
    if std::env::var_os("HUB_WRITE_GOLDEN").is_some() {
        fs::write(&golden, &written).unwrap();
    }
    assert_eq!(fs::read_to_string(golden).unwrap(), written);
}

#[test]
fn sauvegarde_reprise_apres_echec_du_secours() {
    let d = Dir::new();
    let mut store = LayoutStore::new(d.file());
    let mut profile = HubLayout::initial();
    store.save(&profile).unwrap();
    let before = fs::read(d.file()).unwrap();
    profile.widgets[0].options.insert("text".into(), "note".into());
    {
        let _lock = lock(&d.0.join("layout.avant-rust.json.tmp"), true);
        assert!(store.save(&profile).is_err());
        assert_eq!(fs::read(d.file()).unwrap(), before);
    }
    store.save(&profile).unwrap();
    assert_eq!(store.load(), profile);
    assert_eq!(fs::read(d.0.join("layout.avant-rust.json")).unwrap(), before);
}

#[test]
fn preference_paroles_hors_ligne_conservee() {
    let dir = Dir::new();
    let mut store = LayoutStore::new(dir.file());
    let mut profile = HubLayout::initial();
    assert!(profile.settings.online_lyrics);
    profile.settings.online_lyrics = false;
    store.save(&profile).unwrap();
    assert!(!store.load().settings.online_lyrics);
}
