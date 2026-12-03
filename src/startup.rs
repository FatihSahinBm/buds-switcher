use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ,
};

pub const STARTUP_REG_NAME: &str = "RedmiBudsSwitcher";
const CF_UNICODETEXT: u32 = 13;

pub fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn is_startup_enabled() -> bool {
    let subkey = to_wide_null(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let value_name = to_wide_null(STARTUP_REG_NAME);
    unsafe {
        let mut hkey: HKEY = null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != ERROR_SUCCESS
        {
            return false;
        }
        let res = RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        );
        RegCloseKey(hkey);
        res == ERROR_SUCCESS
    }
}

pub fn set_startup_enabled(enable: bool) -> bool {
    let subkey = to_wide_null(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let value_name = to_wide_null(STARTUP_REG_NAME);
    unsafe {
        let mut hkey: HKEY = null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        ) != ERROR_SUCCESS
        {
            return false;
        }

        let ok = if enable {
            if let Ok(exe_path) = std::env::current_exe() {
                let quoted = format!("\"{}\"", exe_path.display());
                let wide = to_wide_null(&quoted);
                let byte_len = (wide.len() * std::mem::size_of::<u16>()) as u32;
                RegSetValueExW(
                    hkey,
                    value_name.as_ptr(),
                    0,
                    REG_SZ,
                    wide.as_ptr() as *const u8,
                    byte_len,
                ) == ERROR_SUCCESS
            } else {
                false
            }
        } else {
            RegDeleteValueW(hkey, value_name.as_ptr()) == ERROR_SUCCESS
        };

        RegCloseKey(hkey);
        ok
    }
}

#[allow(dead_code)]
pub fn copy_to_clipboard(text: &str) -> bool {
    let wide = to_wide_null(text);
    let byte_len = wide.len() * std::mem::size_of::<u16>();

    unsafe {
        if OpenClipboard(null_mut()) == 0 {
            return false;
        }
        let _ = EmptyClipboard();

        let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
        if hmem.is_null() {
            let _ = CloseClipboard();
            return false;
        }

        let dst = GlobalLock(hmem) as *mut u16;
        if !dst.is_null() {
            std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
            let _ = GlobalUnlock(hmem);
            let ok = !SetClipboardData(CF_UNICODETEXT, hmem).is_null();
            let _ = CloseClipboard();
            ok
        } else {
            let _ = CloseClipboard();
            false
        }
    }
}
