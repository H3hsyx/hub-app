//! Désinstallation propre (`Uninstaller.cs`) : retire ce que le hub a écrit sur le PC (démarrage avec Windows,
//! raccourcis, identifiant des notifications) et, au choix, ses réglages. Les fichiers sont effacés par une
//! commande cachée qui attend la fermeture du hub (un .exe ouvert ne peut pas s'effacer).

use crate::{autostart, reg, toast};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;

/// Version en un seul .exe (amis) : le fichier est effacé aussi.
pub const DELETES_EXE: bool = true;

pub fn settings_folder() -> Option<PathBuf> {
    hub_core::LayoutStore::default_path().and_then(|p| p.parent().map(PathBuf::from))
}

/// Commande qui, 2 s après la fermeture, efface les fichiers demandés (chemins entre guillemets).
pub fn cleanup_command(exe_path: Option<&str>, settings_folder: Option<&str>) -> Option<String> {
    let mut targets = Vec::new();
    if let Some(e) = exe_path {
        targets.push(format!("del /f /q \"{e}\""));
    }
    if let Some(s) = settings_folder {
        targets.push(format!("rmdir /s /q \"{s}\""));
    }
    (!targets.is_empty()).then(|| format!("/c ping -n 3 127.0.0.1 >nul & {}", targets.join(" & ")))
}

/// Chaque étape impossible n'empêche pas les autres.
pub fn run(delete_settings: bool) {
    reg::delete_value(autostart::RUN_KEY, "Hub");
    reg::delete_tree(&format!(r"Software\Classes\AppUserModelId\{}", toast::APP_ID));
    for folder in [crate::native::startup_folder(), crate::native::programs_folder()].into_iter().flatten() {
        let _ = std::fs::remove_file(folder.join("Hub.lnk"));
    }
    let exe = DELETES_EXE.then(|| std::env::current_exe().ok()).flatten().map(|p| p.to_string_lossy().into_owned());
    let settings = delete_settings.then(settings_folder).flatten().map(|p| p.to_string_lossy().into_owned());
    if let Some(cmd) = cleanup_command(exe.as_deref(), settings.as_deref()) {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("cmd.exe").raw_arg(cmd).creation_flags(CREATE_NO_WINDOW).spawn();
    }
}
