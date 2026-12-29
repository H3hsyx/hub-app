//! Connexion facultative au compte Spotify (OAuth PKCE, sans secret) et file d'attente (`SpotifyApi.cs`).
//! Le jeton de rafraîchissement est chiffré (DPAPI) par l'appelant dans les options du widget.

use crate::{browsers, http, sha256};
use hub_core::spotify::{self as core, QueueItem, Tokens};
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::time::{Duration, Instant};
use windows_sys::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};

const TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
const QUEUE_URL: &str = "https://api.spotify.com/v1/me/player/queue";
const TIMEOUT_MS: i32 = 10_000;
/// Délai laissé pour autoriser le hub dans la page Spotify, comme en C#.
pub const LOGIN_TIMEOUT: Duration = Duration::from_secs(180);

/// Octets aléatoires du générateur de Windows (CNG).
fn random(n: usize) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; n];
    // SAFETY: tampon de `n` octets ; générateur système préféré, sans handle d'algorithme.
    let status =
        unsafe { BCryptGenRandom(std::ptr::null_mut(), buf.as_mut_ptr(), u32::try_from(n).ok()?, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    (status == 0).then_some(buf)
}

/// Défi S256 du vérificateur PKCE.
pub fn challenge(verifier: &str) -> Option<String> {
    Some(core::base64_url(&sha256::digest(verifier.as_bytes())?))
}

/// Ouvre la page Spotify, attend le retour sur 127.0.0.1 et renvoie les jetons ; `None` si refusé ou délai dépassé.
/// Bloquant : à appeler depuis un fil de travail.
pub fn login(client_id: &str, browser: Option<&str>) -> Option<Tokens> {
    login_with(core::PORT, LOGIN_TIMEOUT, client_id, |url| browsers::open(url, browser), |body| token(&body))
}

/// `login` avec le port, l'ouverture de la page et l'échange du code fournis (pour les tests).
// shortcut: pas d'annulation, l'écoute dure jusqu'au délai (comme en C#) ; ajouter un drapeau si l'attente gêne.
pub fn login_with(
    port: u16,
    timeout: Duration,
    client_id: &str,
    open: impl FnOnce(&str),
    exchange: impl FnOnce(String) -> Option<Tokens>,
) -> Option<Tokens> {
    let verifier = core::base64_url(&random(48)?);
    let state = core::base64_url(&random(16)?);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).ok()?; // seulement cette machine
    listener.set_nonblocking(true).ok()?;
    open(&core::authorize_url(client_id, &challenge(&verifier)?, &state));
    let deadline = Instant::now() + timeout;
    loop {
        if Instant::now() >= deadline {
            return None;
        }
        let mut stream = match listener.accept() {
            Ok((s, _)) => s,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(_) => return None,
        };
        // une connexion ouverte d'avance par le navigateur et restée muette ne bloque pas l'attente
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
        let mut buf = [0u8; 4096];
        let Ok(n) = stream.read(&mut buf) else { continue };
        let text = String::from_utf8_lossy(&buf[..n]);
        let query = core::parse_callback(text.split("\r\n").next().unwrap_or(""));
        let get = |k: &str| query.as_ref().and_then(|q| q.iter().find(|(key, _)| key == k)).map(|(_, v)| v.clone());
        let code = get("code").filter(|_| get("state").as_deref() == Some(state.as_str()));
        let body = core::callback_page(code.is_some());
        let head = format!(
            "HTTP/1.1 {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            if query.is_none() { "404 Not Found" } else { "200 OK" },
            body.len()
        );
        let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(body.as_bytes()));
        if query.is_none() {
            continue; // favicon ou autre requête du navigateur
        }
        let code = code?;
        drop(listener);
        return exchange(core::form(&[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", core::REDIRECT_URI),
            ("client_id", client_id),
            ("code_verifier", &verifier),
        ]));
    }
}

/// Nouveau jeton d'accès ; Spotify peut aussi renvoyer un nouveau jeton de rafraîchissement (à garder).
pub fn refresh(client_id: &str, refresh: &str) -> Option<Tokens> {
    token(&core::form(&[("grant_type", "refresh_token"), ("refresh_token", refresh), ("client_id", client_id)]))
}

fn token(body: &str) -> Option<Tokens> {
    let r = http::request("POST", TOKEN_URL, &[("Content-Type", "application/x-www-form-urlencoded")], body.as_bytes(), TIMEOUT_MS).ok()?;
    if !r.ok() {
        return None;
    }
    core::parse_tokens(std::str::from_utf8(&r.body).ok()?)
}

/// Titres « À suivre » ; `None` si Spotify refuse (jeton expiré, pas de lecteur).
pub fn queue(access: &str) -> Option<Vec<QueueItem>> {
    let auth = format!("Bearer {access}");
    let r = http::request("GET", QUEUE_URL, &[("Authorization", &auth)], &[], TIMEOUT_MS).ok()?;
    r.ok().then(|| core::parse_queue(&String::from_utf8_lossy(&r.body)))
}
