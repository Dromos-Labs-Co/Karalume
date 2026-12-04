//! Detects what is playing through Windows' System Media Transport Controls
//! (the same source as the volume flyout media card). Works with Spotify,
//! browsers (YouTube, SoundCloud…), Apple Music, Windows Media Player, etc.

use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui;

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
    /// Friendly name of the app playing it ("Spotify", "Chrome"…).
    pub source: String,
}

impl Track {
    /// Identifies a track for lyric lookups and caching.
    pub fn key(&self) -> String {
        format!("{}\u{1f}{}", self.artist.to_lowercase(), self.title.to_lowercase())
    }

    pub fn is_browser(&self) -> bool {
        matches!(self.source.as_str(), "Chrome" | "Edge" | "Firefox" | "Opera" | "Brave" | "Browser")
    }
}

#[derive(Clone, Debug)]
pub struct NowPlaying {
    pub track: Track,
    position_ms: f64,
    captured: Instant,
    pub playing: bool,
    rate: f64,
    /// Encoded album art (JPEG/PNG) as reported by the player, if any.
    pub art: Option<Arc<Vec<u8>>>,
    /// Changes whenever `art` changes.
    pub art_id: u64,
}

impl NowPlaying {
    /// A simulated track playing from `position_ms`, for `--demo`.
    pub fn demo(title: &str, artist: &str, duration_ms: u64, position_ms: f64) -> Self {
        Self {
            track: Track {
                title: title.into(),
                artist: artist.into(),
                album: String::new(),
                duration_ms,
                source: "Demo".into(),
            },
            position_ms,
            captured: Instant::now(),
            playing: true,
            rate: 1.0,
            art: None,
            art_id: 0,
        }
    }

    /// Playback position right now, extrapolated from the last report.
    pub fn position_now(&self) -> f64 {
        let mut p = self.position_ms;
        if self.playing {
            p += self.captured.elapsed().as_secs_f64() * 1000.0 * self.rate;
        }
        if self.track.duration_ms > 0 {
            p = p.min(self.track.duration_ms as f64);
        }
        p.max(0.0)
    }
}

pub enum Command {
    TogglePlay,
    Next,
    Previous,
}

pub struct MediaWatcher {
    state: Arc<Mutex<Option<NowPlaying>>>,
    tx: mpsc::Sender<Command>,
}

impl MediaWatcher {
    pub fn spawn(ctx: egui::Context) -> Self {
        let state = Arc::new(Mutex::new(None));
        let (tx, rx) = mpsc::channel();
        let shared = state.clone();
        std::thread::Builder::new()
            .name("media-watcher".into())
            .spawn(move || run(shared, rx, ctx))
            .expect("spawn media thread");
        Self { state, tx }
    }

    pub fn snapshot(&self) -> Option<NowPlaying> {
        self.state.lock().ok().and_then(|s| s.clone())
    }

    pub fn send(&self, cmd: Command) {
        let _ = self.tx.send(cmd);
    }
}

#[cfg(windows)]
fn run(state: Arc<Mutex<Option<NowPlaying>>>, rx: mpsc::Receiver<Command>, ctx: egui::Context) {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;

    let manager = loop {
        match Manager::RequestAsync().and_then(|op| op.join()) {
            Ok(m) => break m,
            Err(_) => std::thread::sleep(Duration::from_secs(2)),
        }
    };

    let mut last_track: Option<Track> = None;
    let mut last_playing = false;
    // Album art: players often update the thumbnail a moment after the title,
    // so keep re-reading it for the first seconds of each track.
    let mut art_key = String::new();
    let mut art_since = Instant::now();
    let mut art: Option<Arc<Vec<u8>>> = None;
    let mut art_id = 0u64;
    loop {
        match rx.recv_timeout(Duration::from_millis(400)) {
            Ok(cmd) => {
                if let Ok(session) = manager.GetCurrentSession() {
                    let op = match cmd {
                        Command::TogglePlay => session.TryTogglePlayPauseAsync(),
                        Command::Next => session.TrySkipNextAsync(),
                        Command::Previous => session.TrySkipPreviousAsync(),
                    };
                    if let Ok(op) = op {
                        let _ = op.join();
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }

        let mut snap = read_session(&manager).ok().flatten();
        let mut art_changed = false;
        if let Some(s) = &mut snap {
            let key = s.track.key();
            if key != art_key {
                art_key = key;
                art_since = Instant::now();
            }
            let age = art_since.elapsed();
            if (age < Duration::from_secs(6) || (art.is_none() && age < Duration::from_secs(20)))
                && let Some(bytes) = read_thumbnail(&manager) {
                    let id = hash_bytes(&bytes);
                    if id != art_id {
                        art_id = id;
                        art = Some(Arc::new(bytes));
                        art_changed = true;
                    }
                }
            s.art = art.clone();
            s.art_id = art_id;
        }
        let track = snap.as_ref().map(|s| s.track.clone());
        let playing = snap.as_ref().is_some_and(|s| s.playing);
        let changed = art_changed || track != last_track || playing != last_playing;
        last_track = track;
        last_playing = playing;
        if let Ok(mut s) = state.lock() {
            *s = snap;
        }
        if changed {
            ctx.request_repaint();
        }
    }
}

#[cfg(windows)]
fn read_session(
    manager: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager,
) -> windows::core::Result<Option<NowPlaying>> {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status;

    // Errors here simply mean "no session".
    let Ok(session) = manager.GetCurrentSession() else {
        return Ok(None);
    };
    let props = session.TryGetMediaPropertiesAsync()?.join()?;
    let title = props.Title()?.to_string_lossy();
    if title.trim().is_empty() {
        return Ok(None);
    }
    let artist = props.Artist()?.to_string_lossy();
    let album = props.AlbumTitle().map(|s| s.to_string_lossy()).unwrap_or_default();

    let timeline = session.GetTimelineProperties()?;
    let start = timeline.StartTime()?.duration;
    let end = timeline.EndTime()?.duration;
    let position = timeline.Position()?.duration;
    let updated = timeline.LastUpdatedTime()?.universal_time;

    let info = session.GetPlaybackInfo()?;
    let playing = info.PlaybackStatus()? == Status::Playing;
    let rate = info
        .PlaybackRate()
        .and_then(|r| r.Value())
        .ok()
        .filter(|r| *r > 0.0)
        .unwrap_or(1.0);

    // Many players (Spotify especially) only refresh the timeline on
    // play/pause/seek, so advance the position by the time since that report.
    let mut ticks = position - start;
    if playing && updated > 0 {
        let delta = filetime_now() - updated;
        if delta > 0 && delta < 10 * 3600 * 10_000_000 {
            ticks += (delta as f64 * rate) as i64;
        }
    }

    let source = session
        .SourceAppUserModelId()
        .map(|s| friendly_source(&s.to_string_lossy()))
        .unwrap_or_default();

    Ok(Some(NowPlaying {
        track: Track {
            title,
            artist,
            album,
            duration_ms: ((end - start).max(0) / 10_000) as u64,
            source,
        },
        position_ms: ticks.max(0) as f64 / 10_000.0,
        captured: Instant::now(),
        playing,
        rate,
        art: None,
        art_id: 0,
    }))
}

#[cfg(windows)]
fn read_thumbnail(
    manager: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager,
) -> Option<Vec<u8>> {
    use windows::Storage::Streams::DataReader;
    let session = manager.GetCurrentSession().ok()?;
    let props = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > 16 * 1024 * 1024 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let loaded = reader.LoadAsync(size as u32).ok()?.join().ok()?;
    let mut buf = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut buf).ok()?;
    Some(buf)
}

fn hash_bytes(b: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    b.hash(&mut h);
    h.finish().max(1)
}

#[cfg(not(windows))]
fn run(_state: Arc<Mutex<Option<NowPlaying>>>, rx: mpsc::Receiver<Command>, _ctx: egui::Context) {
    // Only Windows is supported for now; keep the channel alive.
    while rx.recv().is_ok() {}
}

/// Current time in Windows FILETIME units (100 ns since 1601-01-01).
fn filetime_now() -> i64 {
    let since_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    (since_unix.as_nanos() / 100) as i64 + 116_444_736_000_000_000
}

fn friendly_source(aumid: &str) -> String {
    let l = aumid.to_lowercase();
    let known = [
        ("spotify", "Spotify"),
        ("chrome", "Chrome"),
        ("msedge", "Edge"),
        ("firefox", "Firefox"),
        ("opera", "Opera"),
        ("brave", "Brave"),
        ("applemusic", "Apple Music"),
        ("appleinc", "Apple Music"),
        ("zunemusic", "Media Player"),
        ("tidal", "TIDAL"),
        ("deezer", "Deezer"),
        ("amazon", "Amazon Music"),
        ("youtube", "YouTube Music"),
        ("vlc", "VLC"),
        ("foobar", "foobar2000"),
        ("musicbee", "MusicBee"),
    ];
    for (needle, name) in known {
        if l.contains(needle) {
            return name.to_string();
        }
    }
    let tail = aumid.rsplit(['\\', '/', '!']).next().unwrap_or(aumid);
    tail.trim_end_matches(".exe").to_string()
}
