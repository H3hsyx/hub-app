//! Secrets chiffrés avec le compte Windows de l'utilisateur (DPAPI), format identique à `Secret.cs` :
//! `dpapi:` + base64 de `CryptProtectData(UTF-8)`, sans entropie ni description.
//! Un secret enregistré par la version C# se relit donc tel quel, et inversement.

use base64::{engine::general_purpose::STANDARD, Engine};

const PREFIX: &str = "dpapi:";

pub fn protect(plain: &str) -> String {
    if plain.is_empty() {
        return String::new();
    }
    crypt(plain.as_bytes(), true).map(|enc| format!("{PREFIX}{}", STANDARD.encode(enc))).unwrap_or_default()
}

/// Secret en clair ; "" si absent ou illisible (copie depuis un autre PC, fichier abîmé).
pub fn unprotect(stored: Option<&str>) -> String {
    let Some(b64) = stored.and_then(|s| s.strip_prefix(PREFIX)) else { return String::new() };
    let Ok(data) = STANDARD.decode(b64) else { return String::new() };
    crypt(&data, false).map(|d| String::from_utf8_lossy(&d).into_owned()).unwrap_or_default()
}

#[cfg(windows)]
fn crypt(input: &[u8], protect: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};

    let input_blob = CRYPT_INTEGER_BLOB { cbData: u32::try_from(input.len()).ok()?, pbData: input.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    // SAFETY: les blobs pointent vers des tampons valides pendant l'appel ; DPAPI alloue `out` avec LocalAlloc,
    // libéré ci-dessous après copie.
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &input_blob,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input_blob,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 || out.pbData.is_null() {
            return None;
        }
        let result = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as _);
        Some(result)
    }
}

#[cfg(not(windows))]
fn crypt(_: &[u8], _: bool) -> Option<Vec<u8>> {
    None
}
