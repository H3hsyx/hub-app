//! Requêtes HTTPS avec WinHTTP : certificats et proxy de Windows, aucune bibliothèque TLS embarquée.
//! Une seule session pour tout le processus (connexions réutilisées).

use crate::wide;
use std::io;
use std::sync::OnceLock;
use windows_sys::Win32::Networking::WinHttp::*;

const USER_AGENT: &str = "Hub-updater"; // l'API GitHub refuse les requêtes sans User-Agent

struct Handle(*mut core::ffi::c_void);
// SAFETY: les handles WinHTTP peuvent être utilisés depuis n'importe quel fil.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: handle WinHTTP possédé.
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn last_error(what: &str) -> io::Error {
    io::Error::other(format!("{what} : {}", io::Error::last_os_error()))
}

fn session() -> io::Result<&'static Handle> {
    static SESSION: OnceLock<Option<Handle>> = OnceLock::new();
    SESSION
        .get_or_init(|| {
            let ua = wide(USER_AGENT);
            // SAFETY: chaîne valide ; proxy automatique de Windows (8.1 et plus).
            let h = unsafe { WinHttpOpen(ua.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0) };
            (!h.is_null()).then_some(Handle(h))
        })
        .as_ref()
        .ok_or_else(|| last_error("WinHttpOpen"))
}

/// Réponse d'un serveur, quel que soit son statut.
pub struct Response {
    pub status: u32,
    pub body: Vec<u8>,
}

impl Response {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// GET d'une adresse https ; suit les redirections ; erreur si le statut n'est pas 2xx.
pub fn get(url: &str, timeout_ms: i32) -> io::Result<Vec<u8>> {
    let r = request("GET", url, &[], &[], timeout_ms)?;
    if r.ok() {
        Ok(r.body)
    } else {
        Err(io::Error::other(format!("statut HTTP {}", r.status)))
    }
}

/// Requête https avec en-têtes et corps ; suit les redirections.
pub fn request(method: &str, url: &str, headers: &[(&str, &str)], body: &[u8], timeout_ms: i32) -> io::Result<Response> {
    if headers.iter().any(|(k, v)| k.contains(['\r', '\n']) || v.contains(['\r', '\n'])) {
        return Err(io::Error::other("en-tête invalide"));
    }
    let head: Vec<u16> = headers.iter().flat_map(|(k, v)| format!("{k}: {v}\r\n").encode_utf16().collect::<Vec<_>>()).collect();
    let session = session()?;
    let u = wide(url);
    let mut host = vec![0u16; 256];
    let mut path = vec![0u16; 4096];
    // SAFETY: structure initialisée avec sa taille et des tampons de taille connue.
    let mut parts: URL_COMPONENTS = unsafe { std::mem::zeroed() };
    parts.dwStructSize = std::mem::size_of::<URL_COMPONENTS>() as u32;
    parts.lpszHostName = host.as_mut_ptr();
    parts.dwHostNameLength = host.len() as u32;
    parts.lpszUrlPath = path.as_mut_ptr();
    parts.dwUrlPathLength = path.len() as u32;
    let mut extra = vec![0u16; 4096]; // la requête (?…) est ajoutée au chemin ci-dessous
    parts.lpszExtraInfo = extra.as_mut_ptr();
    parts.dwExtraInfoLength = extra.len() as u32;
    // SAFETY: tampons fournis ci-dessus.
    if unsafe { WinHttpCrackUrl(u.as_ptr(), 0, 0, &mut parts) } == 0 {
        return Err(last_error("adresse invalide"));
    }
    if parts.nScheme != WINHTTP_INTERNET_SCHEME_HTTPS {
        return Err(io::Error::other("seules les adresses https sont acceptées"));
    }
    let mut full_path: Vec<u16> = path[..parts.dwUrlPathLength as usize].to_vec();
    full_path.extend_from_slice(&extra[..parts.dwExtraInfoLength as usize]);
    full_path.push(0);
    host.truncate(parts.dwHostNameLength as usize);
    host.push(0);

    // SAFETY: handles fermés par Drop ; tampons valides pendant chaque appel.
    unsafe {
        let conn = Handle(WinHttpConnect(session.0, host.as_ptr(), parts.nPort, 0));
        if conn.0.is_null() {
            return Err(last_error("connexion"));
        }
        let verb = wide(method);
        let req = Handle(WinHttpOpenRequest(
            conn.0,
            verb.as_ptr(),
            full_path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if req.0.is_null() {
            return Err(last_error("requête"));
        }
        WinHttpSetTimeouts(req.0, 15_000, 15_000, 30_000, timeout_ms);
        let (head_ptr, body_ptr) = (
            if head.is_empty() { std::ptr::null() } else { head.as_ptr() },
            if body.is_empty() { std::ptr::null() } else { body.as_ptr().cast() },
        );
        if WinHttpSendRequest(req.0, head_ptr, head.len() as u32, body_ptr, body.len() as u32, body.len() as u32, 0) == 0
            || WinHttpReceiveResponse(req.0, std::ptr::null_mut()) == 0
        {
            return Err(last_error("pas de réponse"));
        }
        let mut status = 0u32;
        let mut size = 4u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut status as *mut u32).cast(),
            &mut size,
            std::ptr::null_mut(),
        );
        let mut body = Vec::new();
        loop {
            let mut available = 0u32;
            if WinHttpQueryDataAvailable(req.0, &mut available) == 0 {
                return Err(last_error("lecture"));
            }
            if available == 0 {
                return Ok(Response { status, body });
            }
            let start = body.len();
            body.resize(start + available as usize, 0);
            let mut read = 0u32;
            if WinHttpReadData(req.0, body[start..].as_mut_ptr().cast(), available, &mut read) == 0 {
                return Err(last_error("lecture"));
            }
            body.truncate(start + read as usize);
        }
    }
}

pub fn get_string(url: &str, timeout_ms: i32) -> io::Result<String> {
    String::from_utf8(get(url, timeout_ms)?).map_err(io::Error::other)
}
