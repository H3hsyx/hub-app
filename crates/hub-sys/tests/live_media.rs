//! Essais sur le vrai Windows et le vrai réseau, en lecture seule (aucune commande envoyée au lecteur).
//! `HUB_LIVE_MEDIA=1 cargo test -p hub-sys --test live_media -- --nocapture`

use hub_sys::media::{MediaEvent, MediaWatcher};
use std::sync::mpsc::channel;
use std::time::Duration;

fn live() -> bool {
    std::env::var("HUB_LIVE_MEDIA").is_ok()
}

#[test]
fn lecture_en_cours() {
    if !live() {
        return;
    }
    let (tx, rx) = channel();
    let watcher = MediaWatcher::new(
        |_| true,
        None,
        move |e| {
            let _ = tx.send(e);
        },
    );
    let first = rx.recv_timeout(Duration::from_secs(10)).expect("aucune réponse de Windows");
    let mut events = vec![first];
    while let Ok(e) = rx.recv_timeout(Duration::from_millis(800)) {
        events.push(e);
        if events.len() > 6 {
            break;
        }
    }
    for e in &events {
        match e {
            MediaEvent::Cover(c) => println!("pochette : {:?} octets", c.as_ref().map(Vec::len)),
            MediaEvent::Track { app_id, duration_ms, .. } => println!("morceau : lecteur {app_id}, {duration_ms} ms"),
            e => println!("{e:?}"),
        }
    }
    drop(watcher);
    // l'observateur détruit, son fil se termine : plus aucun message
    let end = loop {
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(_) => continue,
            Err(e) => break e,
        }
    };
    assert_eq!(end, std::sync::mpsc::RecvTimeoutError::Disconnected);
}

#[test]
fn applis_et_logos() {
    if !live() {
        return;
    }
    let apps = hub_sys::shell_apps::installed();
    println!("{} applis installées", apps.len());
    let logo = hub_sys::shell_apps::icon(&apps.first().expect("aucune appli").id, 96).expect("pas d'icône");
    assert_eq!(logo.data.len(), (logo.width * logo.height * 4) as usize);
    println!("Spotify : {:?}", hub_sys::shell_apps::logo_for("Spotify.exe", 96).map(|p| (p.width, p.height)));
}

#[test]
fn paroles() {
    if !live() {
        return;
    }
    let (exact, search) = hub_core::spotify::lyrics_urls("Midnight City", "M83", 0);
    let r = hub_sys::http::request("GET", &search, &[("User-Agent", "Hub/1.0")], &[], 10_000).unwrap();
    assert!(r.ok(), "statut {}", r.status);
    let lines = hub_core::spotify::best_lyrics(&String::from_utf8(r.body).unwrap(), 244_000);
    println!("{} lignes ; morceau exact : statut {}", lines.len(), hub_sys::http::request("GET", &exact, &[], &[], 10_000).unwrap().status);
    assert!(!lines.is_empty());
}
