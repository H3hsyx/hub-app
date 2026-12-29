//! Accès au registre de l'utilisateur (HKCU), sans droits administrateur.

use crate::{from_wide, wide};
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegDeleteTreeW, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};

pub fn get_string(subkey: &str, name: &str) -> Option<String> {
    get_string_in(HKEY_CURRENT_USER, subkey, name)
}

/// Valeur texte d'une clé de `root` (HKCU ou HKLM, lecture seule) ; `name` vide = valeur par défaut.
pub fn get_string_in(root: HKEY, subkey: &str, name: &str) -> Option<String> {
    let (k, n) = (wide(subkey), wide(name));
    let mut buf = vec![0u16; 2048];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: tampon et taille valides ; RegGetValueW n'écrit pas au-delà de `size` octets.
    let r = unsafe { RegGetValueW(root, k.as_ptr(), n.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size) };
    (r == ERROR_SUCCESS).then(|| from_wide(&buf))
}

/// Noms des sous-clés de `root\subkey` (vide si la clé n'existe pas).
pub fn subkeys(root: HKEY, subkey: &str) -> Vec<String> {
    let k = wide(subkey);
    let mut key: HKEY = std::ptr::null_mut();
    let mut out = Vec::new();
    // SAFETY: clé ouverte en lecture puis fermée ; tampon de noms de 256 caractères (limite du registre : 255).
    unsafe {
        if RegOpenKeyExW(root, k.as_ptr(), 0, KEY_READ, &mut key) != ERROR_SUCCESS {
            return out;
        }
        for i in 0.. {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            let r = RegEnumKeyExW(
                key,
                i,
                name.as_mut_ptr(),
                &mut len,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if r != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&name[..len as usize]));
        }
        RegCloseKey(key);
    }
    out
}

pub fn get_dword(subkey: &str, name: &str) -> Option<u32> {
    let (k, n) = (wide(subkey), wide(name));
    let mut v = 0u32;
    let mut size = 4u32;
    // SAFETY: lecture d'un DWORD dans une variable de 4 octets.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            k.as_ptr(),
            n.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut v as *mut u32).cast(),
            &mut size,
        )
    };
    (r == ERROR_SUCCESS).then_some(v)
}

pub fn set_string(subkey: &str, name: &str, value: &str) -> bool {
    let (k, n, v) = (wide(subkey), wide(name), wide(value));
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: clé créée/ouverte puis fermée ; la valeur est une chaîne UTF-16 terminée par zéro.
    unsafe {
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            k.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut key,
            std::ptr::null_mut(),
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let r = RegSetValueExW(key, n.as_ptr(), 0, REG_SZ, v.as_ptr().cast(), (v.len() * 2) as u32);
        RegCloseKey(key);
        r == ERROR_SUCCESS
    }
}

pub fn delete_value(subkey: &str, name: &str) {
    let (k, n) = (wide(subkey), wide(name));
    // SAFETY: chaînes valides ; une valeur absente renvoie simplement une erreur ignorée.
    unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr()) };
}

pub fn delete_tree(subkey: &str) {
    let k = wide(subkey);
    // SAFETY: supprime HKCU\subkey et son contenu ; absente = erreur ignorée.
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, k.as_ptr()) };
}
