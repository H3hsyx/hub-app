//! Port de UpdaterLiveTests.cs : test réel contre les releases publiées (réseau, ~80 Mo).
//! Désactivé par défaut : `HUB_LIVE_UPDATE=1 cargo test -p hub-sys --test live_update -- --nocapture`.
use hub_core::update::Version;
use hub_sys::updater::{check, install, ERR_CORRUPT};
use std::fs;

fn enabled() -> bool {
    std::env::var("HUB_LIVE_UPDATE").as_deref() == Ok("1")
}

fn temp_exe(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("hub-maj-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let exe = d.join("Hub.exe");
    fs::write(&exe, "ancienne version").unwrap(); // le hub installé chez un ami
    exe
}

#[test]
fn mise_a_jour_reelle_depuis_la_version_101() {
    if !enabled() {
        return;
    }
    let info = check(Some(Version::new(1, 0, 1))).expect("une version plus récente est publiée");
    println!("version proposée : {}, notes : {}", info.version, info.notes);
    let exe = temp_exe("ok");
    install(&info, Some(&exe), false).expect("installation");
    let size = fs::metadata(&exe).unwrap().len();
    println!("fichier remplacé : {} Mo ; ancien gardé en Hub.exe.old", size / 1_000_000);
    assert!(size > 1_000_000);
    assert_eq!(&fs::read(&exe).unwrap()[..2], b"MZ"); // un vrai exécutable Windows
    assert_eq!(fs::read_to_string(exe.with_extension("exe.old")).unwrap(), "ancienne version");
    fs::remove_dir_all(exe.parent().unwrap()).unwrap();
}

#[test]
fn fichier_altere_refuse_rien_ne_change() {
    if !enabled() {
        return;
    }
    let mut other = check(Some(Version::new(1, 0, 1))).unwrap();
    // même .exe, mais l'empreinte annoncée est celle d'une autre version : le fichier reçu « ne correspond pas »
    other.sha_url = "https://github.com/H3hsyx/hub-app/releases/download/v1.0.0/Hub.exe.sha256".into();
    let exe = temp_exe("altere");
    assert_eq!(install(&other, Some(&exe), false), Err(ERR_CORRUPT));
    assert_eq!(fs::read_to_string(&exe).unwrap(), "ancienne version"); // l'ancien hub est intact
    assert!(!exe.with_extension("exe.old").exists());
    fs::remove_dir_all(exe.parent().unwrap()).unwrap();
}

#[test]
fn depuis_102_une_version_plus_recente_est_proposee() {
    if !enabled() {
        return;
    }
    let info = check(Some(Version::new(1, 0, 2)));
    println!("hub 1.0.2 -> proposé : {:?}", info.as_ref().map(|i| i.version.to_string()));
    assert!(info.is_some());
}
