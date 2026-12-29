//! Navigateurs installés (ceux de « Applications par défaut ») et ouverture d'un lien dans l'un d'eux (`Browsers.cs`).

use crate::{reg, wide};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Option des widgets qui garde le navigateur choisi.
pub const OPTION: &str = "browser";

#[derive(Debug, Clone, PartialEq)]
pub struct Browser {
    pub key: String,
    pub name: String,
    pub exe: String,
}

const ROOT: &str = r"SOFTWARE\Clients\StartMenuInternet";

/// Navigateurs déclarés dans HKCU puis HKLM, triés par nom ; IE est ignoré (il renvoie vers Edge).
pub fn installed() -> Vec<Browser> {
    let mut found: Vec<Browser> = Vec::new();
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for key in reg::subkeys(root, ROOT) {
            if key.eq_ignore_ascii_case("IEXPLORE.EXE") || found.iter().any(|b| b.key.eq_ignore_ascii_case(&key)) {
                continue;
            }
            let path = format!(r"{ROOT}\{key}");
            let Some(exe) = exe_of(reg::get_string_in(root, &format!(r"{path}\shell\open\command"), "").as_deref()) else { continue };
            if !std::path::Path::new(&exe).is_file() {
                continue;
            }
            let name = reg::get_string_in(root, &path, "").filter(|n| !n.is_empty()).unwrap_or_else(|| key.clone());
            found.push(Browser { key, name, exe });
        }
    }
    found.sort_by_key(|b| b.name.to_lowercase());
    found
}

/// « "C:\…\firefox.exe" -osint » → C:\…\firefox.exe
pub fn exe_of(command: Option<&str>) -> Option<String> {
    let c = command.unwrap_or("").trim();
    if c.is_empty() {
        return None;
    }
    if let Some(rest) = c.strip_prefix('"') {
        return rest.find('"').filter(|&end| end > 0).map(|end| rest[..end].to_owned());
    }
    match c.to_ascii_lowercase().find(".exe") {
        Some(i) if i > 0 => Some(c[..i + 4].to_owned()),
        _ => Some(c.to_owned()),
    }
}

/// Ouvre l'adresse dans le navigateur choisi ; navigateur par défaut s'il n'est pas (ou plus) installé.
pub fn open(url: &str, browser_key: Option<&str>) {
    if let Some(key) = browser_key.filter(|k| !k.is_empty()) {
        if let Some(b) = installed().into_iter().find(|b| b.key.eq_ignore_ascii_case(key)) {
            // une seule valeur, citée par la bibliothèque standard : pas d'injection d'options via l'adresse
            if std::process::Command::new(&b.exe).arg(url).spawn().is_ok() {
                return;
            }
        }
    }
    let (verb, target) = (wide("open"), wide(url));
    // SAFETY: chaînes UTF-16 terminées par zéro ; le résultat (instance fictive) est ignoré comme en C#.
    unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), target.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
}

#[cfg(test)]
mod tests {
    use super::exe_of;

    #[test]
    fn chemin_du_navigateur() {
        assert_eq!(exe_of(Some(r#""C:\a b\firefox.exe" -osint -url "%1""#)).as_deref(), Some(r"C:\a b\firefox.exe"));
        assert_eq!(exe_of(Some(r"C:\Edge\msedge.EXE --single")).as_deref(), Some(r"C:\Edge\msedge.EXE"));
        assert_eq!(exe_of(Some("  ")), None);
        assert_eq!(exe_of(None), None);
        assert_eq!(exe_of(Some("\"")), None);
        assert_eq!(exe_of(Some("navigateur")).as_deref(), Some("navigateur"));
    }
}
