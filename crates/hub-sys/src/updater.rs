//! Mise à jour de l'exécutable unique (`Updater.cs`) : vérifie la dernière release, télécharge le nouveau .exe,
//! contrôle son empreinte SHA-256, le met à la place de l'ancien (un .exe en cours d'exécution peut être renommé)
//! puis relance le hub. Mêmes fichiers et mêmes messages que la version C#.

use crate::{http, rollback, sha256};
use hub_core::update::{is_newer, parse_sha256, UpdateInfo, Version, LATEST_API};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const UPDATED_ARGUMENT: &str = "--updated";
const API_TIMEOUT_MS: i32 = 30_000;
const EXE_TIMEOUT_MS: i32 = 10 * 60_000; // le .exe peut être gros

pub fn current() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version::new(1, 0, 0))
}

/// Dernière version si elle est plus récente ; `None` sinon (ou hors ligne : on réessaiera plus tard).
pub fn check(installed: Option<Version>) -> Option<UpdateInfo> {
    let info = UpdateInfo::parse(&http::get_string(LATEST_API, API_TIMEOUT_MS).ok()?)?;
    is_newer(&installed.unwrap_or_else(current), &info.version).then_some(info)
}

pub const ERR_LOCATION: &str = "Emplacement du hub introuvable.";
pub const ERR_DOWNLOAD: &str = "Téléchargement impossible. Réessaie plus tard.";
pub const ERR_CORRUPT: &str = "Le fichier téléchargé est abîmé ou ne correspond pas. Rien n'a été changé.";
pub const ERR_REPLACE: &str = "Impossible de remplacer le fichier du hub (dossier protégé ?). Rien n'a été changé.";

/// Télécharge, vérifie et installe ; `Ok` si le nouveau hub est en place (et lancé si `launch`) :
/// l'appelant doit alors quitter. `exe_path` : fichier à remplacer (le hub en cours par défaut).
pub fn install(info: &UpdateInfo, exe_path: Option<&Path>, launch: bool) -> Result<(), &'static str> {
    let exe: PathBuf = match exe_path {
        Some(p) => p.to_owned(),
        None => std::env::current_exe().map_err(|_| ERR_LOCATION)?,
    };
    if !exe.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        return Err(ERR_LOCATION);
    }
    let bytes = http::get(&info.exe_url, EXE_TIMEOUT_MS).map_err(|_| ERR_DOWNLOAD)?;
    let expected = http::get_string(&info.sha_url, API_TIMEOUT_MS).map_err(|_| ERR_DOWNLOAD)?;
    // le fichier reçu doit être exactement celui publié : sinon on ne remplace rien
    match (parse_sha256(&expected), sha256::hex(&bytes)) {
        (Some(e), Some(actual)) if e == actual => {}
        _ => return Err(ERR_CORRUPT),
    }
    let old = rollback::old_path(&exe);
    if old.exists() && fs::remove_file(&old).is_err() {
        return Err(ERR_REPLACE);
    }
    fs::rename(&exe, &old).map_err(|_| ERR_REPLACE)?; // le .exe en cours est renommé, il continue de tourner
    let written = fs::File::create(&exe).and_then(|mut f| {
        f.write_all(&bytes)?;
        f.sync_all()
    });
    if written.is_err() {
        let _ = fs::remove_file(&exe);
        let _ = fs::rename(&old, &exe); // échec : on remet l'ancien, le hub reste intact
        return Err(ERR_REPLACE);
    }
    if launch {
        std::process::Command::new(&exe).arg(UPDATED_ARGUMENT).spawn().map_err(|_| ERR_REPLACE)?;
    }
    Ok(())
}
