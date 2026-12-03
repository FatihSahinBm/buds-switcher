use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaSnapshot {
    pub has_session: bool,
    pub title: String,
    pub artist: String,
    pub is_playing: bool,
    pub version: u64,
}

enum MediaCmd {
    PlayPause,
    Next,
    Previous,
    SetActive(bool),
    Shutdown,
}

pub struct MediaController {
    tx: Sender<MediaCmd>,
    snap: Arc<Mutex<MediaSnapshot>>,
}

fn sanitize_media_text(raw: &str, max_chars: usize) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .take(max_chars)
        .collect::<String>()
        .trim()
        .to_string()
}

fn query_current_media(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
) -> (bool, String, String, bool) {
    let session = match manager.GetCurrentSession() {
        Ok(s) => s,
        Err(_) => return (false, String::new(), String::new(), false),
    };

    let status = session
        .GetPlaybackInfo()
        .ok()
        .and_then(|info| info.PlaybackStatus().ok())
        .unwrap_or(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Closed);

    if status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Closed {
        return (false, String::new(), String::new(), false);
    }

    let is_playing = status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let mut title = String::new();
    let mut artist = String::new();

    if let Ok(op) = session.TryGetMediaPropertiesAsync() {
        if let Ok(props) = op.get() {
            if let Ok(t) = props.Title() {
                title = sanitize_media_text(&t.to_string_lossy(), 64);
            }
            if let Ok(a) = props.Artist() {
                artist = sanitize_media_text(&a.to_string_lossy(), 48);
            }
        }
    }

    let has_session = !title.is_empty();
    (has_session, title, artist, is_playing)
}

impl MediaController {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<MediaCmd>();
        let snap = Arc::new(Mutex::new(MediaSnapshot::default()));
        let snap_bg = Arc::clone(&snap);

        thread::spawn(move || {
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }

            let mut manager: Option<GlobalSystemMediaTransportControlsSessionManager> = None;
            let mut active = true;
            let mut last = (false, String::new(), String::new(), false);

            loop {
                let timeout = if active {
                    Duration::from_millis(850)
                } else {
                    // HUD gizliyken / oyundayken tamamen bloklu uyku (%0 CPU)
                    Duration::from_secs(3600)
                };

                let mut force_refresh = false;
                match rx.recv_timeout(timeout) {
                    Ok(MediaCmd::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
                    Ok(MediaCmd::SetActive(a)) => {
                        active = a;
                        if a {
                            force_refresh = true;
                        } else {
                            continue;
                        }
                    }
                    Ok(MediaCmd::PlayPause) => {
                        if let Some(ref mgr) = manager {
                            if let Ok(s) = mgr.GetCurrentSession() {
                                let _ = s.TryTogglePlayPauseAsync().and_then(|op| op.get());
                                force_refresh = true;
                            }
                        }
                    }
                    Ok(MediaCmd::Next) => {
                        if let Some(ref mgr) = manager {
                            if let Ok(s) = mgr.GetCurrentSession() {
                                let _ = s.TrySkipNextAsync().and_then(|op| op.get());
                                force_refresh = true;
                            }
                        }
                    }
                    Ok(MediaCmd::Previous) => {
                        if let Some(ref mgr) = manager {
                            if let Ok(s) = mgr.GetCurrentSession() {
                                let _ = s.TrySkipPreviousAsync().and_then(|op| op.get());
                                force_refresh = true;
                            }
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                }

                if !active {
                    continue;
                }

                if manager.is_none() {
                    if let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                    {
                        if let Ok(m) = op.get() {
                            manager = Some(m);
                        }
                    }
                }

                if let Some(ref mgr) = manager {
                    if force_refresh {
                        thread::sleep(Duration::from_millis(120));
                    }
                    let cur = query_current_media(mgr);
                    if cur != last {
                        last = cur.clone();
                        if let Ok(mut g) = snap_bg.lock() {
                            g.has_session = cur.0;
                            g.title = cur.1;
                            g.artist = cur.2;
                            g.is_playing = cur.3;
                            g.version = g.version.wrapping_add(1);
                        }
                    }
                }
            }
        });

        Self { tx, snap }
    }

    pub fn snapshot(&self) -> MediaSnapshot {
        self.snap.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn set_active(&self, active: bool) {
        let _ = self.tx.send(MediaCmd::SetActive(active));
    }

    pub fn toggle_play_pause(&self) {
        let _ = self.tx.send(MediaCmd::PlayPause);
    }

    pub fn next_track(&self) {
        let _ = self.tx.send(MediaCmd::Next);
    }

    pub fn prev_track(&self) {
        let _ = self.tx.send(MediaCmd::Previous);
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(MediaCmd::Shutdown);
    }
}
