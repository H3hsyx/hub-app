//! Retour automatique à la version précédente si une mise à jour ne démarre pas.
//!
//! Après une mise à jour, l'ancien exécutable reste à côté sous `Hub.exe.old` (c'est ce que font aussi les
//! versions C# 1.0.x). La nouvelle version est « à l'essai » : chaque démarrage est compté dans `Hub.exe.essai`.
//! - après 60 s de fonctionnement normal, l'essai est validé : `.old` et le compteur sont effacés ;
//! - plus de 3 démarrages sans validation (plantages répétés), ou une panique pendant l'essai :
//!   la nouvelle version est mise de côté (`Hub.exe.echec`), l'ancienne est remise et relancée.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const MAX_ATTEMPTS: u32 = 3;
pub const STABLE_AFTER: Duration = Duration::from_secs(60);

pub fn old_path(exe: &Path) -> PathBuf {
    suffixed(exe, ".old")
}
fn marker_path(exe: &Path) -> PathBuf {
    suffixed(exe, ".essai")
}
fn failed_path(exe: &Path) -> PathBuf {
    suffixed(exe, ".echec")
}
fn suffixed(p: &Path, s: &str) -> PathBuf {
    let mut o = p.as_os_str().to_owned();
    o.push(s);
    o.into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// pas de mise à jour en cours
    Normal,
    /// nouvelle version à l'essai (n-ième démarrage)
    Trial(u32),
    /// trop d'échecs : remettre l'ancienne version
    Rollback,
}

/// Décision pure, testée : ancienne version présente ? compteur ? lancé par la mise à jour ?
pub fn decide(old_exists: bool, attempts: Option<u32>, updated: bool) -> Decision {
    if !old_exists || (attempts.is_none() && !updated) {
        return Decision::Normal;
    }
    let n = attempts.unwrap_or(0) + 1;
    if n > MAX_ATTEMPTS {
        Decision::Rollback
    } else {
        Decision::Trial(n)
    }
}

/// À appeler au tout début du démarrage, avant de prendre la place d'instance unique.
/// Renvoie `Rollback` si l'ancienne version vient d'être remise et relancée : il faut alors quitter.
pub fn on_start(exe: &Path, updated: bool) -> Decision {
    on_start_with(exe, updated, true)
}

/// `launch` false : ne relance rien (tests).
pub fn on_start_with(exe: &Path, updated: bool, launch: bool) -> Decision {
    let marker = marker_path(exe);
    let attempts = fs::read_to_string(&marker).ok().and_then(|s| s.trim().parse().ok());
    let d = decide(old_path(exe).exists(), attempts, updated);
    match d {
        Decision::Normal => {
            let _ = fs::remove_file(&marker);
        }
        Decision::Trial(n) => {
            let _ = fs::write(&marker, n.to_string());
        }
        Decision::Rollback => {
            if rollback(exe, launch).is_err() {
                // impossible de remettre l'ancienne : on continue avec la nouvelle plutôt que de ne rien lancer
                let _ = fs::remove_file(&marker);
                return Decision::Normal;
            }
        }
    }
    d
}

/// La nouvelle version fonctionne : on efface l'ancienne (quelques essais, le temps qu'elle se ferme).
pub fn confirm(exe: &Path) {
    let old = old_path(exe);
    for _ in 0..20 {
        if !old.exists() || fs::remove_file(&old).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    let _ = fs::remove_file(marker_path(exe));
}

pub fn in_trial(exe: &Path) -> bool {
    marker_path(exe).exists() && old_path(exe).exists()
}

/// Remet l'ancienne version à la place de la nouvelle (gardée en `.echec`) et, si demandé, la relance.
pub fn rollback(exe: &Path, launch: bool) -> io::Result<()> {
    let old = old_path(exe);
    if !old.exists() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "aucune version précédente"));
    }
    let failed = failed_path(exe);
    let _ = fs::remove_file(&failed);
    fs::rename(exe, &failed)?; // un .exe en cours d'exécution peut être renommé
    if let Err(e) = fs::rename(&old, exe) {
        let _ = fs::rename(&failed, exe);
        return Err(e);
    }
    let _ = fs::remove_file(marker_path(exe));
    if launch {
        // « --updated » : l'ancienne version attend que celle-ci libère la place d'instance unique
        // échec du lancement : l'ancienne version est quand même en place pour le prochain démarrage
        let _ = std::process::Command::new(exe).arg(crate::updater::UPDATED_ARGUMENT).spawn();
    }
    Ok(())
}
