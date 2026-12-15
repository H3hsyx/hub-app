//! Démarrage avec Windows (`AutoStart.cs`) : valeur « Hub » dans HKCU\…\Run, sans droits administrateur.

use crate::reg;

pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "Hub";

/// Commande enregistrée : le chemin entre guillemets (un dossier avec des espaces reste valide).
pub fn command(exe_path: &str) -> String {
    format!("\"{exe_path}\"")
}

fn exe_path() -> Option<String> {
    std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned())
}

pub fn is_enabled() -> bool {
    match (reg::get_string(RUN_KEY, NAME), exe_path()) {
        (Some(v), Some(exe)) => v == command(&exe),
        _ => false,
    }
}

/// Registre verrouillé par une stratégie : le hub marche quand même, sans démarrage auto.
pub fn set(enabled: bool) {
    match exe_path().filter(|_| enabled) {
        Some(exe) => {
            reg::set_string(RUN_KEY, NAME, &command(&exe));
        }
        None => reg::delete_value(RUN_KEY, NAME),
    }
}
