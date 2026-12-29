//! Dernière version publiée sur GitHub (`UpdateInfo.cs`) : numéro, notes, adresses du .exe et de son empreinte.

use serde_json::Value;
use std::cmp::Ordering;
use std::fmt;

pub const REPOSITORY: &str = "H3hsyx/hub-app";
pub const LATEST_API: &str = "https://api.github.com/repos/H3hsyx/hub-app/releases/latest";
// les fichiers ne sont acceptés que depuis les releases de ce dépôt (une réponse altérée ne peut pas faire télécharger autre chose)
const ALLOWED_PREFIX: &str = "https://github.com/H3hsyx/hub-app/releases/download/";

/// Numéro de version comme `System.Version` : 2 à 4 nombres ; `build`/`revision` absents = -1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: i32,
    pub minor: i32,
    pub build: i32,
    pub revision: i32,
}

impl Version {
    pub const fn new(major: i32, minor: i32, build: i32) -> Self {
        Version { major, minor, build, revision: -1 }
    }

    pub fn parse(s: &str) -> Option<Self> {
        let parts: Vec<i32> = s.trim().split('.').map(|p| p.trim().parse::<i32>().ok().filter(|v| *v >= 0)).collect::<Option<_>>()?;
        match parts[..] {
            [a, b] => Some(Version { major: a, minor: b, build: -1, revision: -1 }),
            [a, b, c] => Some(Version { major: a, minor: b, build: c, revision: -1 }),
            [a, b, c, d] => Some(Version { major: a, minor: b, build: c, revision: d }),
            _ => None,
        }
    }

    /// 1.2 = 1.2.0 ; la révision est ignorée.
    fn key(&self) -> (i32, i32, i32) {
        (self.major, self.minor, self.build.max(0))
    }
}

impl fmt::Display for Version {
    /// Trois nombres, comme `ToString(3)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.build.max(0))
    }
}

/// Plus récente que la version installée ?
pub fn is_newer(installed: &Version, latest: &Version) -> bool {
    latest.key().cmp(&installed.key()) == Ordering::Greater
}

#[derive(Clone, Debug, PartialEq)]
pub struct UpdateInfo {
    pub version: Version,
    pub notes: String,
    pub exe_url: String,
    pub sha_url: String,
}

impl UpdateInfo {
    /// Réponse de l'API GitHub -> mise à jour ; `None` si incomplète ou si un fichier vient d'ailleurs.
    pub fn parse(json: &str) -> Option<Self> {
        let r: Value = serde_json::from_str(json).ok()?;
        let tag = r.get("tag_name")?.as_str()?.trim_start_matches(['v', 'V']);
        let version = Version::parse(tag)?;
        let assets = r.get("assets")?.as_array()?;
        let asset = |name: &str| -> Option<Option<String>> {
            for a in assets {
                if a.get("name")?.as_str()?.eq_ignore_ascii_case(name) {
                    return Some(Some(a.get("browser_download_url")?.as_str()?.to_owned()));
                }
            }
            Some(None)
        };
        let exe = asset("Hub.exe")??;
        let sha = asset("Hub.exe.sha256")??;
        if !exe.starts_with(ALLOWED_PREFIX) || !sha.starts_with(ALLOWED_PREFIX) {
            return None;
        }
        let notes = match r.get("body") {
            Some(Value::String(s)) => s.trim().to_owned(),
            Some(Value::Null) | None => String::new(),
            Some(_) => return None,
        };
        Some(UpdateInfo { version, notes, exe_url: exe, sha_url: sha })
    }
}

/// Contenu d'un fichier .sha256 (« abc123…  Hub.exe ») -> empreinte en minuscules ; `None` si invalide.
pub fn parse_sha256(text: &str) -> Option<String> {
    let token = text.split_whitespace().next()?.to_ascii_lowercase();
    (token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit())).then_some(token)
}
