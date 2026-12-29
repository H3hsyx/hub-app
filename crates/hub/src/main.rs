//! Hub.exe — démarrage de l'application, porté de `App.xaml.cs`.
//!
//! Le mode --essai utilise un profil et un raccourci indépendants.

#![windows_subsystem = "windows"]

mod app;
mod apps;
mod buttons;
mod calendar;
mod collection;
mod discord;
mod extras;
mod form_window;
mod images;
mod live;
mod menu;
mod music;
mod notes;
mod pc;
mod picker;
mod popup;
mod sites;
mod spotify;
mod system;
mod tapo;
mod taskbar;
mod timer;
mod twitch;
mod view;
mod weather;
mod widgets;
mod youtube;

use hub_core::LayoutStore;
use hub_sys::instance::{SingleInstance, TRIES_AFTER_UPDATE};
use hub_sys::updater::UPDATED_ARGUMENT;
use std::path::PathBuf;
use windows::core::HSTRING;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};

/// Réglages qui changent entre le vrai hub et le mode essai.
pub struct Config {
    pub layout_path: PathBuf,
    pub mutex_name: &'static str,
    /// remplace le raccourci du profil (mode essai : ne pas prendre celui du hub C#)
    pub hotkey_override: Option<&'static str>,
    /// démarrage avec Windows, notifications, mises à jour, premier lancement
    pub touches_system: bool,
}

pub fn message(title: &str, text: &str) {
    // SAFETY: boîte de message standard.
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), MB_OK | MB_ICONINFORMATION) };
}

/// Erreur imprévue : notée dans `erreurs.log` (jamais de secret : seulement le message de la panique).
pub fn log_error(dir: &std::path::Path, what: &str) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("erreurs.log")) {
        let _ = writeln!(f, "{:?} {what}\n", std::time::SystemTime::now());
    }
}

fn essai_config() -> Option<Config> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Hub-Essai");
    Some(Config {
        layout_path: dir.join("layout.json"),
        mutex_name: r"Local\Hub.Essai",
        hotkey_override: Some("Win+Alt+J"),
        touches_system: false,
    })
}

// L'instance exclusive est déjà acquise. Import unique sans modifier les profils sources.
fn seed_profile(dst: &std::path::Path, sources: impl IntoIterator<Item = PathBuf>) -> std::io::Result<()> {
    use std::{fs, io::Write};
    if dst.try_exists()? {
        return Ok(());
    }
    fs::create_dir_all(dst.parent().unwrap())?;
    for src in sources {
        if !src.try_exists()? {
            continue;
        }
        let data = fs::read(src)?;
        let tmp = dst.with_extension("import");
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&data)?;
        f.sync_all()?;
        drop(f);
        return fs::rename(tmp, dst);
    }
    Ok(())
}

fn startup(args: &[String]) -> Option<(Config, bool)> {
    if args.iter().any(|a| a == "--essai") {
        return Some((essai_config()?, false));
    }
    let config = Config {
        layout_path: LayoutStore::default_path()?,
        mutex_name: hub_sys::instance::MUTEX_NAME,
        hotkey_override: None,
        touches_system: true,
    };
    Some((config, args.iter().any(|a| a == UPDATED_ARGUMENT)))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((config, updated)) = startup(&args) else {
        message("Hub", "Dossier de profil Windows introuvable. Lancement annulé.");
        return;
    };
    // SAFETY: réglage du processus avant toute fenêtre.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    if config.touches_system {
        if let Ok(exe) = std::env::current_exe() {
            if hub_sys::rollback::on_start(&exe, updated) == hub_sys::rollback::Decision::Rollback {
                return; // l'ancienne version a été remise et relancée
            }
        }
    }
    // après une mise à jour, l'ancien hub est en train de se fermer : on attend qu'il libère sa place
    let Some(_instance) = SingleInstance::acquire_named(config.mutex_name, if updated { TRIES_AFTER_UPDATE } else { 1 }) else {
        return; // déjà lancé
    };
    if !config.touches_system {
        let old = std::env::temp_dir().join("hub-essai").join("layout.json");
        if let Err(e) = seed_profile(&config.layout_path, std::iter::once(old).chain(LayoutStore::default_path())) {
            message("Hub • Essai", &format!("Import du profil impossible. Les originaux sont conservés.\n{e}"));
            return;
        }
    }
    let log_dir = config.layout_path.parent().map(PathBuf::from).unwrap_or_default();
    let dir = log_dir.clone();
    std::panic::set_hook(Box::new(move |info| log_error(&dir, &info.to_string())));
    if let Err(e) = app::run(config) {
        log_error(&log_dir, &format!("arrêt : {e}"));
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;
    #[test]
    fn production_startup() {
        for args in [vec![], vec![UPDATED_ARGUMENT.to_owned()]] {
            let (cfg, updated) = startup(&args).unwrap();
            assert!(cfg.touches_system);
            assert_eq!(cfg.layout_path, LayoutStore::default_path().unwrap());
            assert_eq!(cfg.mutex_name, hub_sys::instance::MUTEX_NAME);
            assert_eq!(cfg.hotkey_override, None);
            assert_eq!(updated, !args.is_empty());
        }
    }
    #[test]
    fn trial_is_explicit_and_isolated() {
        for args in [vec!["--essai".into()], vec!["--essai".into(), UPDATED_ARGUMENT.into()]] {
            let (cfg, updated) = startup(&args).unwrap();
            assert!(!cfg.touches_system && !updated);
            assert_ne!(cfg.layout_path, LayoutStore::default_path().unwrap());
            assert_ne!(cfg.mutex_name, hub_sys::instance::MUTEX_NAME);
            assert_eq!(cfg.hotkey_override, Some("Win+Alt+J"));
        }
    }
    #[test]
    fn essai_keeps_session_and_leaves_original_untouched() {
        let dir = std::env::temp_dir().join(format!("seed-hub-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dst = dir.join("test.json");
        let old = dir.join("ancien.json");
        let real = dir.join("profil.json");
        std::fs::write(&real, "original").unwrap();
        std::fs::write(&old, "essai").unwrap();
        let seed = || seed_profile(&dst, [old.clone(), real.clone()]).unwrap();
        seed();
        assert_eq!(std::fs::read_to_string(&dst).unwrap(), "essai");
        std::fs::write(&dst, "note").unwrap();
        seed();
        assert_eq!(std::fs::read_to_string(&dst).unwrap(), "note");
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "original");
        for file in [dst, old, real] {
            std::fs::remove_file(file).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }
}
