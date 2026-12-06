use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetOption, URL_COMPONENTS, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
    WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS,
};

use crate::startup::to_wide_null;

pub const APP_VERSION: &str = "1.4.2";
const RELEASES_API_URL: &str =
    "https://api.github.com/repos/FatihSahinBm/buds-switcher/releases/latest";
const FALLBACK_EXE_URL: &str =
    "https://github.com/FatihSahinBm/buds-switcher/releases/latest/download/BudsSwitcher.exe";

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available { version: String, download_url: String },
    Downloading,
    Failed(String),
}

pub struct AutoUpdater {
    state: Arc<Mutex<UpdateState>>,
    quit_flag: Arc<AtomicBool>,
}

impl AutoUpdater {
    pub fn new(quit_flag: Arc<AtomicBool>) -> Self {
        let updater = Self {
            state: Arc::new(Mutex::new(UpdateState::Idle)),
            quit_flag,
        };
        // Başlangıçtan 4 sn sonra arka planda sessizce yeni sürüm kontrolü yap
        let st = Arc::clone(&updater.state);
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(4));
            run_check(&st, true);
        });
        updater
    }

    pub fn state(&self) -> UpdateState {
        self.state.lock().unwrap().clone()
    }

    pub fn check_now(&self) {
        let cur = self.state();
        if matches!(cur, UpdateState::Checking | UpdateState::Downloading) {
            return;
        }
        let st = Arc::clone(&self.state);
        thread::spawn(move || {
            run_check(&st, false);
        });
    }

    pub fn download_and_install(&self) {
        let url = match self.state() {
            UpdateState::Available { download_url, .. } => download_url,
            _ => return,
        };
        let st = Arc::clone(&self.state);
        let quit = Arc::clone(&self.quit_flag);
        thread::spawn(move || {
            *st.lock().unwrap() = UpdateState::Downloading;
            match perform_self_update(&url) {
                Ok(()) => {
                    quit.store(true, Ordering::Release);
                }
                Err(e) => {
                    *st.lock().unwrap() = UpdateState::Failed(e);
                }
            }
        });
    }
}

fn parse_semver(tag: &str) -> Option<(u32, u32, u32)> {
    let clean = tag.trim().trim_start_matches('v').trim_start_matches('V');
    let mut parts = clean.split('.');
    let maj = parts.next()?.parse::<u32>().ok()?;
    let min = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let pat_str = parts.next().unwrap_or("0");
    let pat_digits: String = pat_str.chars().take_while(|c| c.is_ascii_digit()).collect();
    let pat = pat_digits.parse::<u32>().unwrap_or(0);
    Some((maj, min, pat))
}

fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let pos = json.find(&needle)?;
    let rest = &json[pos + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if !after.starts_with('"') {
        return None;
    }
    let body = &after[1..];
    let end = body.find('"')?;
    Some(body[..end].to_string())
}

fn extract_exe_download_url(json: &str) -> String {
    let mut search = json;
    while let Some(pos) = search.find("\"browser_download_url\"") {
        let rest = &search[pos + 22..];
        if let Some(colon) = rest.find(':') {
            let after = rest[colon + 1..].trim_start();
            if let Some(stripped) = after.strip_prefix('"') {
                if let Some(end) = stripped.find('"') {
                    let url = &stripped[..end];
                    if url.ends_with("/BudsSwitcher.exe") || url.ends_with("/buds-switcher.exe") {
                        return url.to_string();
                    }
                }
            }
        }
        search = &search[pos + 22..];
    }
    FALLBACK_EXE_URL.to_string()
}

fn run_check(state: &Arc<Mutex<UpdateState>>, silent: bool) {
    if !silent {
        *state.lock().unwrap() = UpdateState::Checking;
    }

    match winhttp_get_bytes(RELEASES_API_URL) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            if let Some(tag) = extract_json_string(&text, "tag_name") {
                let remote = parse_semver(&tag);
                let local = parse_semver(APP_VERSION);
                if let (Some(r), Some(l)) = (remote, local) {
                    if r > l {
                        let dl_url = extract_exe_download_url(&text);
                        *state.lock().unwrap() = UpdateState::Available {
                            version: tag,
                            download_url: dl_url,
                        };
                        return;
                    }
                }
                if !silent {
                    *state.lock().unwrap() = UpdateState::UpToDate;
                }
            } else if !silent {
                *state.lock().unwrap() = UpdateState::UpToDate;
            }
        }
        Err(e) => {
            if !silent {
                *state.lock().unwrap() = UpdateState::Failed(e);
            }
        }
    }
}

fn strip_windows_verbatim_prefix(path: &std::path::Path) -> String {
    let raw = path.to_string_lossy();
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        raw.into_owned()
    }
}

fn build_self_update_cmd(new_s: &str, cur_s: &str) -> String {
    format!(
        "@echo off\r\n\
         ping -n 2 127.0.0.1 >nul\r\n\
         for /L %%i in (1,1,15) do (\r\n\
         \tmove /Y \"{new_s}\" \"{cur_s}\" >nul 2>&1\r\n\
         \tif not errorlevel 1 goto :run\r\n\
         \tping -n 2 127.0.0.1 >nul\r\n\
         )\r\n\
         :run\r\n\
         start \"\" \"{cur_s}\"\r\n\
         (goto) 2>nul & del \"%~f0\"\r\n"
    )
}

fn perform_self_update(download_url: &str) -> Result<(), String> {
    let bytes = winhttp_get_bytes(download_url)?;
    if bytes.len() < 150_000 || &bytes[..2] != b"MZ" {
        return Err("Geçersiz güncelleme dosyası".to_string());
    }

    let cur_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new_exe = cur_exe.with_extension("exe.new");
    std::fs::write(&new_exe, &bytes).map_err(|e| format!("Yazma hatası: {e}"))?;

    let cur_s = strip_windows_verbatim_prefix(&cur_exe);
    let new_s = strip_windows_verbatim_prefix(&new_exe);
    let bat_path = std::env::temp_dir().join("buds_switcher_update.cmd");
    let script = build_self_update_cmd(&new_s, &cur_s);
    std::fs::write(&bat_path, script.as_bytes())
        .map_err(|e| format!("Güncelleme betiği yazılamadı: {e}"))?;

    let bat_s = strip_windows_verbatim_prefix(&bat_path);
    Command::new("cmd")
        .args(["/C", &bat_s])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Güncelleme başlatılamadı: {e}"))?;

    Ok(())
}

pub(crate) fn winhttp_get_bytes(url: &str) -> Result<Vec<u8>, String> {
    let url_w = to_wide_null(url);
    unsafe {
        let mut host_buf = [0u16; 256];
        let mut path_buf = [0u16; 1024];
        let mut comp: URL_COMPONENTS = std::mem::zeroed();
        comp.dwStructSize = std::mem::size_of::<URL_COMPONENTS>() as u32;
        comp.lpszHostName = host_buf.as_mut_ptr();
        comp.dwHostNameLength = host_buf.len() as u32;
        comp.lpszUrlPath = path_buf.as_mut_ptr();
        comp.dwUrlPathLength = path_buf.len() as u32;

        if WinHttpCrackUrl(url_w.as_ptr(), 0, 0, &mut comp) == 0 {
            return Err("URL ayrıştırılamadı".to_string());
        }

        let ua = to_wide_null("BudsSwitcher-Updater/1.2");
        let h_session = WinHttpOpen(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        );
        if h_session.is_null() {
            return Err("WinHTTP başlatılamadı".to_string());
        }

        let mut redirect_policy = WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS;
        let _ = WinHttpSetOption(
            h_session,
            WINHTTP_OPTION_REDIRECT_POLICY,
            &mut redirect_policy as *mut u32 as *const c_void,
            std::mem::size_of::<u32>() as u32,
        );

        let h_connect = WinHttpConnect(h_session, comp.lpszHostName, comp.nPort, 0);
        if h_connect.is_null() {
            WinHttpCloseHandle(h_session);
            return Err("Sunucuya bağlanılamadı".to_string());
        }

        let verb = to_wide_null("GET");
        let flags = if comp.nScheme == 2 {
            WINHTTP_FLAG_SECURE
        } else {
            0
        };
        let h_req = WinHttpOpenRequest(
            h_connect,
            verb.as_ptr(),
            comp.lpszUrlPath,
            null(),
            null(),
            null(),
            flags,
        );
        if h_req.is_null() {
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err("İstek oluşturulamadı".to_string());
        }

        let ok_send = WinHttpSendRequest(h_req, null(), 0, null(), 0, 0, 0);
        let ok_recv = if ok_send != 0 {
            WinHttpReceiveResponse(h_req, null_mut())
        } else {
            0
        };

        let mut out = Vec::new();
        if ok_recv != 0 {
            loop {
                let mut avail: u32 = 0;
                if WinHttpQueryDataAvailable(h_req, &mut avail) == 0 || avail == 0 {
                    break;
                }
                let mut chunk = vec![0u8; avail as usize];
                let mut read: u32 = 0;
                if WinHttpReadData(
                    h_req,
                    chunk.as_mut_ptr() as *mut c_void,
                    avail,
                    &mut read,
                ) == 0
                    || read == 0
                {
                    break;
                }
                out.extend_from_slice(&chunk[..read as usize]);
            }
        }

        WinHttpCloseHandle(h_req);
        WinHttpCloseHandle(h_connect);
        WinHttpCloseHandle(h_session);

        if out.is_empty() {
            Err("Bağlantı başarısız".to_string())
        } else {
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn strip_verbatim_prefix_handles_standard_and_unc_paths() {
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\C:\Users\test\BudsSwitcher.exe")),
            r"C:\Users\test\BudsSwitcher.exe"
        );
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\UNC\server\share\BudsSwitcher.exe")),
            r"\\server\share\BudsSwitcher.exe"
        );
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"C:\Tools\BudsSwitcher.exe")),
            r"C:\Tools\BudsSwitcher.exe"
        );
    }

    #[test]
    fn build_self_update_cmd_contains_move_retry_and_start() {
        let script = build_self_update_cmd(
            r"C:\Users\test\BudsSwitcher.exe.new",
            r"C:\Users\test\BudsSwitcher.exe",
        );
        assert!(script.contains(
            "move /Y \"C:\\Users\\test\\BudsSwitcher.exe.new\" \"C:\\Users\\test\\BudsSwitcher.exe\""
        ));
        assert!(script.contains("start \"\" \"C:\\Users\\test\\BudsSwitcher.exe\""));
        assert!(!script.contains(r"\\?\"));
    }
}
