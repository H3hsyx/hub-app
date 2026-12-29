//! Connexion PKCE contre un faux navigateur local : aucun accès à Spotify ni identifiant.

use hub_core::spotify::{base64_url, Tokens};
use hub_sys::spotify_api::{challenge, login_with};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::mpsc;
use std::time::Duration;

fn param(url: &str, key: &str) -> String {
    let start = url.find(&format!("&{key}=")).unwrap() + key.len() + 2;
    url[start..].split('&').next().unwrap().to_owned()
}

fn send(port: u16, line: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(format!("{line}\r\nHost: 127.0.0.1\r\n\r\n").as_bytes()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    out
}

fn tokens() -> Tokens {
    Tokens { access: "A".into(), refresh: Some("R".into()), valid_s: 3540 }
}

#[test]
fn defi_s256() {
    // RFC 7636, annexe B
    assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").unwrap(), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    assert_eq!(base64_url(&[0xfb, 0xff]), "-_8");
}

#[test]
fn retour_accepte() {
    const PORT: u16 = 43871;
    let (tx, rx) = mpsc::channel();
    let got = login_with(
        PORT,
        Duration::from_secs(20),
        "client",
        |url| {
            let (state, challenge_sent) = (param(url, "state"), param(url, "code_challenge"));
            std::thread::spawn(move || {
                let favicon = send(PORT, "GET /favicon.ico HTTP/1.1");
                let back = send(PORT, &format!("GET /callback?code=le%20code&state={state} HTTP/1.1"));
                tx.send((favicon, back, challenge_sent)).unwrap();
            });
        },
        |body| {
            let verifier = body.split("code_verifier=").nth(1).unwrap().to_owned();
            assert!(body.starts_with(
                "grant_type=authorization_code&code=le%20code&redirect_uri=http%3A%2F%2F127.0.0.1%3A43821%2Fcallback&client_id=client&"
            ));
            assert_eq!(verifier.len(), 64); // 48 octets en base64url
            Some(Tokens { access: verifier, ..tokens() })
        },
    )
    .unwrap();
    let (favicon, back, challenge_sent) = rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(favicon.starts_with("HTTP/1.1 404 Not Found\r\n"));
    assert!(back.starts_with("HTTP/1.1 200 OK\r\n") && back.contains("tu peux fermer cet onglet"));
    assert_eq!(challenge(&got.access).unwrap(), challenge_sent, "le défi envoyé correspond au vérificateur échangé");
}

#[test]
fn mauvais_etat_refuse() {
    const PORT: u16 = 43872;
    let (tx, rx) = mpsc::channel();
    let got = login_with(
        PORT,
        Duration::from_secs(20),
        "client",
        |_| {
            std::thread::spawn(move || tx.send(send(PORT, "GET /callback?code=x&state=faux HTTP/1.1")).unwrap());
        },
        |_| panic!("aucun échange sans le bon état"),
    );
    assert!(got.is_none());
    assert!(rx.recv_timeout(Duration::from_secs(10)).unwrap().contains("Connexion refusée"));
}

#[test]
fn delai_depasse_et_connexion_muette() {
    const PORT: u16 = 43873;
    let got = login_with(
        PORT,
        Duration::from_millis(600),
        "client",
        |_| {
            // connexion ouverte et jamais utilisée (pré-connexion d'un navigateur)
            std::thread::spawn(|| {
                let _s = TcpStream::connect(("127.0.0.1", PORT)).unwrap();
                std::thread::sleep(Duration::from_secs(7));
            });
        },
        |_| panic!("aucun échange"),
    );
    assert!(got.is_none());
}
