//! Lecture en cours dans Windows (`GlobalSystemMediaTransportControlsSessionManager`), sur un fil à part.
//! Le fil ne vit que tant que l'observateur existe : hub fermé, plus aucun abonnement ni aucune minuterie.

use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::core::Result;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;

/// Comme la minuterie du C# : le lecteur ne prévient pas toujours quand on avance dans le morceau.
const POLL: Duration = Duration::from_millis(250);
/// Une pochette plus lourde n'en est pas une.
const MAX_COVER: u64 = 16_000_000;

/// Position dans le morceau, vraie à l'instant `at`.
#[derive(Clone, Copy, Debug)]
pub struct Timeline {
    pub position_ms: i64,
    pub end_ms: i64,
    pub playing: bool,
    /// la position avance toute seule depuis `at`
    pub running: bool,
    pub at: Instant,
}

impl Timeline {
    pub fn position(&self) -> i64 {
        let p = self.position_ms + if self.running { self.at.elapsed().as_millis() as i64 } else { 0 };
        if self.end_ms > 0 {
            p.min(self.end_ms)
        } else {
            p
        }
    }
}

#[derive(Debug)]
pub enum MediaEvent {
    /// aucun lecteur accepté par le filtre
    Closed,
    Track {
        app_id: String,
        title: String,
        artist: String,
        duration_ms: i64,
    },
    /// fichier image de la pochette du dernier `Track`
    Cover(Option<Vec<u8>>),
    Timeline(Timeline),
}

#[derive(Clone, Copy, Debug)]
pub enum MediaCommand {
    Previous,
    Toggle,
    Next,
    /// fraction du morceau (0-1)
    Seek(f64),
}

enum Wake {
    Sessions,
    Media,
    Playback,
    Command(MediaCommand),
    Stop,
}

/// Observateur du premier lecteur accepté par le filtre ; sa destruction arrête le fil et les abonnements.
pub struct MediaWatcher {
    tx: Sender<Wake>,
}

impl MediaWatcher {
    /// `known` : morceau (titre, artiste) déjà affiché, dont la pochette n'est pas relue.
    pub fn new(filter: fn(&str) -> bool, known: Option<(String, String)>, emit: impl Fn(MediaEvent) + Send + 'static) -> Self {
        let (tx, rx) = channel();
        let wake = tx.clone();
        std::thread::spawn(move || {
            if watch(filter, known, &rx, &wake, &emit).is_err() {
                emit(MediaEvent::Closed);
            }
        });
        MediaWatcher { tx }
    }

    pub fn send(&self, c: MediaCommand) {
        let _ = self.tx.send(Wake::Command(c));
    }
}

impl Drop for MediaWatcher {
    fn drop(&mut self) {
        let _ = self.tx.send(Wake::Stop);
    }
}

/// Session suivie et ses abonnements, retirés avec elle.
struct Attached {
    session: Session,
    app_id: String,
    media: i64,
    playback: i64,
}

impl Attached {
    fn new(session: Session, app_id: String, wake: &Sender<Wake>) -> Result<Self> {
        let w = wake.clone();
        let media = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            let _ = w.send(Wake::Media);
            Ok(())
        }))?;
        let w = wake.clone();
        let playback = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            let _ = w.send(Wake::Playback);
            Ok(())
        }))?;
        Ok(Attached { session, app_id, media, playback })
    }
}

impl Drop for Attached {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.media);
        let _ = self.session.RemovePlaybackInfoChanged(self.playback);
    }
}

fn watch(
    filter: fn(&str) -> bool,
    mut known: Option<(String, String)>,
    rx: &Receiver<Wake>,
    wake: &Sender<Wake>,
    emit: &dyn Fn(MediaEvent),
) -> Result<()> {
    let manager = Manager::RequestAsync()?.get()?;
    let w = wake.clone();
    let token = manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        let _ = w.send(Wake::Sessions);
        Ok(())
    }))?;
    let mut current: Option<Attached> = None;
    let mut last = None;
    let mut todo = Wake::Sessions;
    let mut first = true;
    loop {
        match todo {
            Wake::Stop => break,
            Wake::Sessions => {
                let found = find(&manager, filter);
                if first || found.as_ref().map(|(s, _)| s) != current.as_ref().map(|c| &c.session) {
                    first = false;
                    last = None;
                    current = found.and_then(|(s, id)| Attached::new(s, id, wake).ok());
                    match &current {
                        Some(c) => read_media(c, &mut known, emit),
                        None => {
                            known = None;
                            emit(MediaEvent::Closed);
                        }
                    }
                }
            }
            Wake::Media => {
                if let Some(c) = &current {
                    read_media(c, &mut known, emit);
                }
            }
            Wake::Command(c) => {
                if let Some(a) = &current {
                    let _ = run(&a.session, c); // lecteur qui refuse ou vient de se fermer
                }
            }
            Wake::Playback => {}
        }
        if let Some((raw, t)) = current.as_ref().and_then(|c| timeline(&c.session).ok()) {
            if last != Some(raw) {
                last = Some(raw);
                emit(MediaEvent::Timeline(t));
            }
        }
        todo = match if current.is_some() { rx.recv_timeout(POLL) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } {
            Ok(w) => w,
            Err(RecvTimeoutError::Timeout) => Wake::Playback,
            Err(RecvTimeoutError::Disconnected) => break,
        };
    }
    drop(current);
    let _ = manager.RemoveSessionsChanged(token);
    Ok(())
}

fn find(manager: &Manager, filter: fn(&str) -> bool) -> Option<(Session, String)> {
    manager.GetSessions().ok()?.into_iter().find_map(|s| {
        let id = s.SourceAppUserModelId().ok()?.to_string();
        filter(&id).then_some((s, id))
    })
}

fn read_media(c: &Attached, known: &mut Option<(String, String)>, emit: &dyn Fn(MediaEvent)) {
    let Ok(p) = c.session.TryGetMediaPropertiesAsync().and_then(|o| o.get()) else {
        *known = None;
        emit(MediaEvent::Closed);
        return;
    };
    let title = p.Title().map(|t| t.to_string()).unwrap_or_default();
    let title = if title.trim().is_empty() { "Sans titre".to_owned() } else { title };
    let artist = p.Artist().map(|t| t.to_string()).unwrap_or_default();
    let key = (title, artist);
    let same = known.as_ref() == Some(&key); // Spotify renvoie parfois les mêmes infos plusieurs fois
    let duration_ms = timeline(&c.session).map_or(0, |(_, t)| t.end_ms);
    let (title, artist) = key.clone();
    emit(MediaEvent::Track { app_id: c.app_id.clone(), title, artist, duration_ms });
    if !same {
        *known = Some(key);
        emit(MediaEvent::Cover(cover(&p).ok()));
    }
}

fn cover(p: &Properties) -> Result<Vec<u8>> {
    let stream = p.Thumbnail()?.OpenReadAsync()?.get()?;
    let size = stream.Size()?.min(MAX_COVER) as u32;
    let reader = DataReader::CreateDataReader(&stream)?;
    let read = reader.LoadAsync(size)?.get()?;
    let mut data = vec![0u8; read as usize];
    reader.ReadBytes(&mut data)?;
    Ok(data)
}

/// Valeurs brutes (pour ne prévenir que d'un vrai changement) et position ramenée à maintenant.
fn timeline(s: &Session) -> Result<((i64, i64, i64, bool), Timeline)> {
    const TICKS_PER_MS: i64 = 10_000;
    let t = s.GetTimelineProperties()?;
    let playing = s.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing;
    let start = t.StartTime()?.Duration;
    let (position, end) = (t.Position()?.Duration - start, t.EndTime()?.Duration - start);
    let updated = t.LastUpdatedTime()?.UniversalTime;
    let running = playing && updated > 0;
    let since = if running { (file_time_now() - updated).max(0) } else { 0 };
    let now = Timeline { position_ms: (position + since) / TICKS_PER_MS, end_ms: end / TICKS_PER_MS, playing, running, at: Instant::now() };
    Ok(((position, end, updated, playing), now))
}

/// Heure actuelle dans l'unité de `DateTime` (centaines de nanosecondes depuis 1601).
fn file_time_now() -> i64 {
    const UNIX_1601: i64 = 11_644_473_600 * 10_000_000;
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| (d.as_nanos() / 100) as i64) + UNIX_1601
}

fn run(s: &Session, c: MediaCommand) -> Result<bool> {
    match c {
        MediaCommand::Previous => s.TrySkipPreviousAsync()?.get(),
        MediaCommand::Toggle => s.TryTogglePlayPauseAsync()?.get(),
        MediaCommand::Next => s.TrySkipNextAsync()?.get(),
        MediaCommand::Seek(f) => {
            let t = s.GetTimelineProperties()?;
            let TimeSpan { Duration: start } = t.StartTime()?;
            let end = t.EndTime()?.Duration - start;
            if end <= 0 {
                return Ok(false);
            }
            s.TryChangePlaybackPositionAsync(start + (end as f64 * f.clamp(0.0, 1.0)) as i64)?.get()
        }
    }
}
