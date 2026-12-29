//! Empreinte SHA-256 avec l'API de chiffrement de Windows (CNG), sans bibliothèque embarquée.

use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};

/// Empreinte brute (32 octets) ; `None` si Windows refuse (ne devrait pas arriver).
pub fn digest(data: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    // SAFETY: tampons valides ; le pseudo-handle SHA-256 existe depuis Windows 10.
    let status = unsafe {
        BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null(), 0, data.as_ptr(), u32::try_from(data.len()).ok()?, out.as_mut_ptr(), 32)
    };
    (status == 0).then_some(out)
}

/// Empreinte en hexadécimal minuscule.
pub fn hex(data: &[u8]) -> Option<String> {
    Some(digest(data)?.iter().map(|b| format!("{b:02x}")).collect())
}
