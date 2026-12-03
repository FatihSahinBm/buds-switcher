use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use windows::core::HSTRING;
use windows::Devices::Enumeration::DeviceInformation;
use windows::Media::Audio::{
    AudioPlaybackConnection, AudioPlaybackConnectionOpenResultStatus, AudioPlaybackConnectionState,
};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

#[derive(Clone, Debug)]
pub struct SinkSourceDevice {
    pub name: String,
    pub id: String,
}

#[derive(Clone, Debug)]
pub struct SinkStateSnapshot {
    pub sources: Vec<SinkSourceDevice>,
    pub selected_idx: usize,
    pub active: bool,
    pub busy: bool,
    pub active_device_name: Option<String>,
    pub last_message: Option<String>,
    pub version: u64,
}

impl SinkStateSnapshot {
    pub fn selected_name(&self) -> String {
        self.sources
            .get(self.selected_idx)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| "Eşli telefon yok".to_string())
    }

    pub fn selected_id(&self) -> Option<String> {
        self.sources.get(self.selected_idx).map(|d| d.id.clone())
    }
}

enum SinkCmd {
    RefreshSources,
    Toggle,
    CycleSource,
    CheckAlive,
    Shutdown,
}

pub struct A2dpSinkController {
    tx: Sender<SinkCmd>,
    state: Arc<Mutex<SinkStateSnapshot>>,
}

impl A2dpSinkController {
    pub fn spawn(preferred_id: Option<String>) -> Self {
        let (tx, rx) = mpsc::channel::<SinkCmd>();
        let state = Arc::new(Mutex::new(SinkStateSnapshot {
            sources: Vec::new(),
            selected_idx: 0,
            active: false,
            busy: false,
            active_device_name: None,
            last_message: None,
            version: 0,
        }));

        let st_clone = Arc::clone(&state);
        thread::spawn(move || {
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }

            let mut active_conn: Option<AudioPlaybackConnection> = None;

            // Başlangıçta eşli tüm Android / iPhone A2DP kaynaklarını tara
            refresh_devices(&st_clone, preferred_id.as_deref());

            while let Ok(cmd) = rx.recv() {
                match cmd {
                    SinkCmd::RefreshSources => {
                        refresh_devices(&st_clone, None);
                    }
                    SinkCmd::CycleSource => {
                        let was_active = active_conn.is_some();
                        if let Some(conn) = active_conn.take() {
                            let _ = conn.Close();
                        }
                        if let Ok(mut guard) = st_clone.lock() {
                            if guard.sources.is_empty() {
                                drop(guard);
                                refresh_devices(&st_clone, None);
                            } else {
                                guard.selected_idx = (guard.selected_idx + 1) % guard.sources.len();
                                guard.active = false;
                                guard.active_device_name = None;
                                guard.last_message =
                                    Some(format!("Telefon kaynağı: {}", guard.selected_name()));
                                guard.version += 1;
                            }
                        }
                        if was_active {
                            open_selected(&st_clone, &mut active_conn);
                        }
                    }
                    SinkCmd::Toggle => {
                        if active_conn.is_some() {
                            close_active(&st_clone, &mut active_conn);
                        } else {
                            open_selected(&st_clone, &mut active_conn);
                        }
                    }
                    SinkCmd::CheckAlive => {
                        if let Some(ref conn) = active_conn {
                            let still_open = conn
                                .State()
                                .map(|s| s == AudioPlaybackConnectionState::Opened)
                                .unwrap_or(false);
                            if !still_open {
                                let _ = conn.Close();
                                active_conn = None;
                                if let Ok(mut guard) = st_clone.lock() {
                                    guard.active = false;
                                    guard.active_device_name = None;
                                    guard.last_message =
                                        Some("Telefon ses bağlantısı kapandı".to_string());
                                    guard.version += 1;
                                }
                            }
                        }
                    }
                    SinkCmd::Shutdown => {
                        if let Some(conn) = active_conn.take() {
                            let _ = conn.Close();
                        }
                        break;
                    }
                }
            }
        });

        Self { tx, state }
    }

    pub fn snapshot(&self) -> SinkStateSnapshot {
        self.state.lock().unwrap().clone()
    }

    pub fn toggle(&self) {
        let _ = self.tx.send(SinkCmd::Toggle);
    }

    pub fn cycle_source(&self) {
        let _ = self.tx.send(SinkCmd::CycleSource);
    }

    #[allow(dead_code)]
    pub fn refresh_sources(&self) {
        let _ = self.tx.send(SinkCmd::RefreshSources);
    }

    pub fn check_alive(&self) {
        let _ = self.tx.send(SinkCmd::CheckAlive);
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(SinkCmd::Shutdown);
    }
}

fn enumerate_sink_sources() -> Vec<SinkSourceDevice> {
    let selector = match AudioPlaybackConnection::GetDeviceSelector() {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let op = match DeviceInformation::FindAllAsyncAqsFilter(&selector) {
        Ok(o) => o,
        Err(_) => return Vec::new(),
    };
    let collection = match op.get() {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };

    let mut list = Vec::new();
    for dev in &collection {
        let name = dev
            .Name()
            .map(|h| h.to_string_lossy())
            .unwrap_or_default();
        let id = dev.Id().map(|h| h.to_string_lossy()).unwrap_or_default();
        if !id.is_empty() {
            list.push(SinkSourceDevice { name, id });
        }
    }

    // Telefonları (iPhone, Galaxy, Redmi, Pixel, Xiaomi, OnePlus, Poco, Oppo) öne al
    list.sort_by_key(|d| {
        let lc_name = d.name.to_lowercase();
        let lc_id = d.id.to_lowercase();
        if lc_name.contains("iphone") || lc_id.contains("vid&0001004c") {
            0
        } else if lc_name.contains("phone")
            || lc_name.contains("galaxy")
            || lc_name.contains("redmi")
            || lc_name.contains("xiaomi")
            || lc_name.contains("pixel")
            || lc_name.contains("poco")
            || lc_name.contains("oneplus")
            || lc_name.contains("huawei")
            || lc_name.contains("samsung")
        {
            1
        } else {
            2
        }
    });

    list
}

fn refresh_devices(state: &Arc<Mutex<SinkStateSnapshot>>, preferred_id: Option<&str>) {
    let sources = enumerate_sink_sources();
    if let Ok(mut guard) = state.lock() {
        let prev_id = preferred_id
            .map(|s| s.to_string())
            .or_else(|| guard.sources.get(guard.selected_idx).map(|d| d.id.clone()));
        guard.sources = sources;
        if let Some(pid) = prev_id {
            if let Some(pos) = guard.sources.iter().position(|d| d.id == pid) {
                guard.selected_idx = pos;
            } else {
                guard.selected_idx = 0;
            }
        } else {
            guard.selected_idx = 0;
        }
        guard.version += 1;
    }
}

fn close_active(
    state: &Arc<Mutex<SinkStateSnapshot>>,
    active_conn: &mut Option<AudioPlaybackConnection>,
) {
    if let Some(conn) = active_conn.take() {
        let _ = conn.Close();
    }
    if let Ok(mut guard) = state.lock() {
        guard.active = false;
        guard.busy = false;
        guard.active_device_name = None;
        guard.last_message = Some("Sanal Multipoint kapatıldı".to_string());
        guard.version += 1;
    }
}

fn open_selected(
    state: &Arc<Mutex<SinkStateSnapshot>>,
    active_conn: &mut Option<AudioPlaybackConnection>,
) {
    let mut target = {
        let guard = state.lock().unwrap();
        guard.sources.get(guard.selected_idx).cloned()
    };
    if target.is_none() {
        refresh_devices(state, None);
        let guard = state.lock().unwrap();
        target = guard.sources.get(guard.selected_idx).cloned();
    }

    let dev = match target {
        Some(d) => d,
        None => {
            if let Ok(mut guard) = state.lock() {
                guard.busy = false;
                guard.active = false;
                guard.last_message =
                    Some("Bluetooth ile eşli Android/iPhone bulunamadı".to_string());
                guard.version += 1;
            }
            return;
        }
    };

    if let Ok(mut guard) = state.lock() {
        guard.busy = true;
        guard.last_message = Some(format!("{} bağlanıyor...", dev.name));
        guard.version += 1;
    }

    let h_id = HSTRING::from(&dev.id);
    let conn = match AudioPlaybackConnection::TryCreateFromId(&h_id) {
        Ok(c) => c,
        Err(e) => {
            if let Ok(mut guard) = state.lock() {
                guard.busy = false;
                guard.active = false;
                guard.last_message = Some(format!("A2DP Sink oluşturulamadı ({e})"));
                guard.version += 1;
            }
            return;
        }
    };

    if let Err(e) = conn.Start() {
        let _ = conn.Close();
        if let Ok(mut guard) = state.lock() {
            guard.busy = false;
            guard.active = false;
            guard.last_message = Some(format!("A2DP Sink başlatılamadı ({e})"));
            guard.version += 1;
        }
        return;
    }

    match conn.Open() {
        Ok(res) => match res.Status() {
            Ok(AudioPlaybackConnectionOpenResultStatus::Success) => {
                *active_conn = Some(conn);
                if let Ok(mut guard) = state.lock() {
                    guard.busy = false;
                    guard.active = true;
                    guard.active_device_name = Some(dev.name.clone());
                    guard.last_message = Some(format!("{} sesi PC'den çalıyor ✓", dev.name));
                    guard.version += 1;
                }
            }
            Ok(AudioPlaybackConnectionOpenResultStatus::RequestTimedOut) => {
                let _ = conn.Close();
                if let Ok(mut guard) = state.lock() {
                    guard.busy = false;
                    guard.active = false;
                    guard.last_message = Some(
                        "Zaman aşımı: Telefon Bluetooth'unun açık olduğundan emin olun".to_string(),
                    );
                    guard.version += 1;
                }
            }
            Ok(AudioPlaybackConnectionOpenResultStatus::DeniedBySystem) => {
                let _ = conn.Close();
                if let Ok(mut guard) = state.lock() {
                    guard.busy = false;
                    guard.active = false;
                    guard.last_message = Some("Sistem erişimi reddetti".to_string());
                    guard.version += 1;
                }
            }
            _ => {
                let _ = conn.Close();
                if let Ok(mut guard) = state.lock() {
                    guard.busy = false;
                    guard.active = false;
                    guard.last_message =
                        Some("Bağlanamadı: Telefon yakın ve Bluetooth açık olmalı".to_string());
                    guard.version += 1;
                }
            }
        },
        Err(_) => {
            let _ = conn.Close();
            if let Ok(mut guard) = state.lock() {
                guard.busy = false;
                guard.active = false;
                guard.last_message = Some("Telefon A2DP bağlantısı açılamadı".to_string());
                guard.version += 1;
            }
        }
    }
}
