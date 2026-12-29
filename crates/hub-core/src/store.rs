//! Lecture / écriture de `layout.json`, portée de `LayoutStore.cs` avec les mêmes garanties :
//! - fichier absent -> disposition initiale ;
//! - fichier illisible (verrouillé) -> disposition initiale ET sauvegarde bloquée, pour ne pas écraser la vraie ;
//! - fichier abîmé -> copié en `.bak`, puis disposition initiale ;
//! - écriture atomique : fichier temporaire, vidé sur le disque, puis renommé.
//!
//! En plus du C# : avant la toute première écriture par la version Rust, une copie
//! `layout.avant-rust.json` du profil C# est gardée (jamais écrasée ensuite).

use crate::color::parse_color;
use crate::layout::{HubLayout, WidgetStyle};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct LayoutStore {
    path: PathBuf,
    read_only: bool,
}

pub const MIGRATION_BACKUP: &str = "layout.avant-rust.json";

impl LayoutStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        LayoutStore { path: path.into(), read_only: false }
    }

    /// `%APPDATA%\Hub\layout.json`
    pub fn default_path() -> Option<PathBuf> {
        std::env::var_os("APPDATA").map(|a| Path::new(&a).join("Hub").join("layout.json"))
    }

    pub fn read_only(&self) -> bool {
        self.read_only
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&mut self) -> HubLayout {
        let bytes = match read_with_retry(&self.path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return HubLayout::initial(),
            Err(_) => {
                self.read_only = true;
                return HubLayout::initial();
            }
        };
        let text = String::from_utf8_lossy(&bytes);
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        match serde_json::from_str::<Option<HubLayout>>(text) {
            Ok(layout) => normalize(layout.unwrap_or_else(HubLayout::initial)),
            Err(_) => {
                // fichier abîmé : on le garde de côté pour ne rien perdre, et on repart du défaut
                if fs::write(self.sibling(".bak"), &bytes).is_err() {
                    self.read_only = true;
                }
                HubLayout::initial()
            }
        }
    }

    pub fn save(&self, layout: &HubLayout) -> io::Result<()> {
        if self.read_only {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "La disposition n'a pas pu être lue : sauvegarde désactivée pour ne pas l'écraser.",
            ));
        }
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        self.backup_before_first_write()?;
        let json = serde_json::to_vec_pretty(layout).map_err(io::Error::other)?;
        let tmp = self.sibling(".tmp");
        {
            let mut f = OpenOptions::new().write(true).create(true).truncate(true).open(&tmp)?;
            f.write_all(&json)?;
            f.sync_all()?; // données sur le disque avant le renommage : survit à une coupure
        }
        fs::rename(&tmp, &self.path) // MoveFileExW(REPLACE_EXISTING) : remplacement atomique
    }

    /// Comme `save`, mais renvoie false au lieu d'une erreur (disque plein, fichier verrouillé…).
    pub fn try_save(&self, layout: &HubLayout) -> bool {
        self.save(layout).is_ok()
    }

    /// Profil C# gardé tel quel avant que la version Rust n'écrive pour la première fois.
    fn backup_before_first_write(&self) -> io::Result<()> {
        let backup = self.path.with_file_name(MIGRATION_BACKUP);
        if self.path.try_exists()? && !backup.try_exists()? {
            let tmp = backup.with_extension("json.tmp");
            let mut input = File::open(&self.path)?;
            let mut out = File::create(&tmp)?;
            io::copy(&mut input, &mut out)?;
            out.sync_all()?;
            drop(out);
            fs::rename(tmp, backup)?;
        }
        Ok(())
    }

    fn sibling(&self, suffix: &str) -> PathBuf {
        let mut s = self.path.clone().into_os_string();
        s.push(suffix);
        s.into()
    }
}

fn read_with_retry(path: &Path) -> io::Result<Vec<u8>> {
    let read = || -> io::Result<Vec<u8>> {
        let mut f = File::open(path)?;
        let mut buf = Vec::new();
        io::Read::read_to_end(&mut f, &mut buf)?;
        Ok(buf)
    };
    match read() {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            std::thread::sleep(Duration::from_millis(200)); // un antivirus ou une synchro tient souvent le fichier un court instant
            read()
        }
        r => r,
    }
}

/// Remplace les valeurs invalides d'un fichier modifié à la main (les `null` sont déjà traités à la lecture).
fn normalize(mut layout: HubLayout) -> HubLayout {
    for w in &mut layout.widgets {
        if parse_color(&w.style.background).is_none() {
            w.style.background = WidgetStyle::default().background;
        }
        w.style.corner_radius = w.style.corner_radius.max(0.0);
        w.style.opacity = w.style.opacity.clamp(0.0, 1.0);
    }
    layout
}
