//! Couche système Windows du Hub, portée depuis `src/Hub/Interop` (C#) avec le même comportement.
//! Tout ce qui touche à Windows passe par ici ; la logique pure reste dans `hub-core`.

pub mod autostart;
pub mod browsers;
pub mod clipboard;
pub mod hotkey;
pub mod http;
pub mod instance;
pub mod media;
pub mod mouse_hook;
pub mod native;
pub mod pc;
mod reg;
pub mod rollback;
pub mod sha256;
pub mod shell_apps;
pub mod spotify_api;
pub mod toast;
pub mod uninstall;
pub mod updater;

/// Texte UTF-16 terminé par un zéro, pour les API Windows.
pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Texte UTF-16 d'un tampon Windows (s'arrête au premier zéro).
pub(crate) fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub mod notifications;
