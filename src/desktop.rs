use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::UI::Accessibility::{
    SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK,
};
use windows_sys::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, IsIconic,
    IsWindowVisible, IsZoomed, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
    EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND, GWL_EXSTYLE, WINEVENT_OUTOFCONTEXT,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

static DESKTOP_DIRTY: AtomicBool = AtomicBool::new(true);

unsafe extern "system" fn win_event_callback(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    DESKTOP_DIRTY.store(true, Ordering::Release);
}

pub struct DesktopEventHooks {
    h_fg: HWINEVENTHOOK,
    h_min: HWINEVENTHOOK,
    h_size: HWINEVENTHOOK,
}

impl DesktopEventHooks {
    pub fn install() -> Self {
        unsafe {
            let h_fg = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                null_mut(),
                Some(win_event_callback),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            let h_min = SetWinEventHook(
                EVENT_SYSTEM_MINIMIZESTART,
                EVENT_SYSTEM_MINIMIZEEND,
                null_mut(),
                Some(win_event_callback),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            let h_size = SetWinEventHook(
                EVENT_SYSTEM_MOVESIZEEND,
                EVENT_SYSTEM_MOVESIZEEND,
                null_mut(),
                Some(win_event_callback),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            Self { h_fg, h_min, h_size }
        }
    }

    pub fn take_dirty() -> bool {
        DESKTOP_DIRTY.swap(false, Ordering::AcqRel)
    }
}

impl Drop for DesktopEventHooks {
    fn drop(&mut self) {
        unsafe {
            if !self.h_fg.is_null() {
                let _ = UnhookWinEvent(self.h_fg);
            }
            if !self.h_min.is_null() {
                let _ = UnhookWinEvent(self.h_min);
            }
            if !self.h_size.is_null() {
                let _ = UnhookWinEvent(self.h_size);
            }
        }
    }
}

fn window_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn is_shell_or_desktop_class(cls: &str) -> bool {
    matches!(
        cls,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "Windows.UI.Core.CoreWindow"
            | "EdgeUiInputTopWndClass"
            | "ForegroundStaging"
            | "TaskListThumbnailWnd"
    )
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            &mut cloaked as *mut u32 as *mut c_void,
            std::mem::size_of::<u32>() as u32,
        )
    };
    hr == 0 && cloaked != 0
}

fn get_visual_rect(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            &mut rect as *mut RECT as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        )
    };
    if hr == 0 {
        return Some(rect);
    }
    if unsafe { GetWindowRect(hwnd, &mut rect) } != 0 {
        Some(rect)
    } else {
        None
    }
}

struct FullscreenCtx {
    hud_hwnd: HWND,
    mon_rect: RECT,
    work_rect: RECT,
    found_fullscreen: bool,
}

unsafe extern "system" fn enum_fullscreen_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam as *mut FullscreenCtx);
    if hwnd == ctx.hud_hwnd {
        return 1;
    }
    if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
        return 1;
    }
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & WS_EX_TOOLWINDOW) != 0 || (ex_style & WS_EX_NOACTIVATE) != 0 {
        return 1;
    }
    if is_cloaked(hwnd) {
        return 1;
    }

    let cls = window_class_name(hwnd);
    if cls.is_empty() || is_shell_or_desktop_class(&cls) {
        return 1;
    }

    let rect = match get_visual_rect(hwnd) {
        Some(r) => r,
        None => return 1,
    };

    // Bu pencere HUD'ın bulunduğu monitörle kesişiyor mu?
    let inter_w = (rect.right.min(ctx.mon_rect.right) - rect.left.max(ctx.mon_rect.left)).max(0);
    let inter_h = (rect.bottom.min(ctx.mon_rect.bottom) - rect.top.max(ctx.mon_rect.top)).max(0);
    if inter_w < 200 || inter_h < 200 {
        return 1;
    }

    let work_w = (ctx.work_rect.right - ctx.work_rect.left).max(1) as f32;
    let work_h = (ctx.work_rect.bottom - ctx.work_rect.top).max(1) as f32;
    let w_ratio = inter_w as f32 / work_w;
    let h_ratio = inter_h as f32 / work_h;
    let area_ratio = (inter_w as f32 * inter_h as f32) / (work_w * work_h);

    // 1) Ekranı kaplamış (Maximize) pencere -> Gizle
    // 2) Tam ekran / çerçevesiz tam ekran oyun (CS2 vb.) veya tam ekrana çok yakın (%88 genişlik & %85 yükseklik veya >=%80 alan) -> Gizle
    // 3) Küçük / orta boyutlu pencereler (ekranın ortasındaki IDE, sohbet, klasör vb.) -> GİZLEME!
    if IsZoomed(hwnd) != 0 || (w_ratio >= 0.88 && h_ratio >= 0.85) || area_ratio >= 0.80 {
        ctx.found_fullscreen = true;
        return 0;
    }

    1
}

/// HUD'ın görünür olması gerekip gerekmediğini döndürür.
/// - Tam ekran oyun / sunum / ekranı kaplayan (maximize) veya tam ekrana çok yakın pencere varsa `false` (gizle).
/// - Masaüstünde hiç pencere yoksa VEYA yalnızca küçük/orta boyutlu pencereler açıksa `true` (göster).
pub fn should_show_hud_in_smart_mode(hud_hwnd: HWND) -> bool {
    unsafe {
        // 1) Kullanıcı Win+D ile masaüstüne döndüyse doğrudan göster
        let fg = GetForegroundWindow();
        if !fg.is_null() {
            let cls = window_class_name(fg);
            if cls == "Progman" || cls == "WorkerW" {
                return true;
            }
        }

        // 2) Özel tam ekran Direct3D/Vulkan oyun veya sunum modu açıksa kesinlikle gizle
        let mut quns: i32 = 0;
        if SHQueryUserNotificationState(&mut quns) == 0 {
            if quns == QUNS_RUNNING_D3D_FULL_SCREEN
                || quns == QUNS_PRESENTATION_MODE
                || quns == QUNS_BUSY
            {
                return false;
            }
        }

        // 3) HUD'ın bulunduğu monitörde tam ekran / maximize / tam ekrana çok yakın pencere var mı?
        let hmon = MonitorFromWindow(hud_hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut mi) == 0 {
            return true;
        }

        let mut ctx = FullscreenCtx {
            hud_hwnd,
            mon_rect: mi.rcMonitor,
            work_rect: mi.rcWork,
            found_fullscreen: false,
        };
        EnumWindows(
            Some(enum_fullscreen_proc),
            &mut ctx as *mut FullscreenCtx as LPARAM,
        );

        !ctx.found_fullscreen
    }
}

/// Tam ekran oyun (Direct3D/Vulkan/OpenGL veya çerçevesiz tam ekran) ya da sunum modu aktif mi?
/// Otomatik bağlanma pop-up'ı ve düşük pil uyarısı oyundayken kullanıcıyı kesinlikle bölmez.
pub fn is_fullscreen_or_game_active(hud_hwnd: HWND) -> bool {
    unsafe {
        let mut quns: i32 = 0;
        if SHQueryUserNotificationState(&mut quns) == 0 {
            if quns == QUNS_RUNNING_D3D_FULL_SCREEN
                || quns == QUNS_PRESENTATION_MODE
                || quns == QUNS_BUSY
            {
                return true;
            }
        }

        let fg = GetForegroundWindow();
        if fg.is_null() || fg == hud_hwnd || IsIconic(fg) != 0 {
            return false;
        }
        let cls = window_class_name(fg);
        if cls.is_empty() || is_shell_or_desktop_class(&cls) {
            return false;
        }

        let hmon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut mi) == 0 {
            return false;
        }
        let rect = match get_visual_rect(fg) {
            Some(r) => r,
            None => return false,
        };

        let mon_w = (mi.rcMonitor.right - mi.rcMonitor.left).max(1);
        let mon_h = (mi.rcMonitor.bottom - mi.rcMonitor.top).max(1);
        let win_w = (rect.right - rect.left).max(0);
        let win_h = (rect.bottom - rect.top).max(0);

        // Görev çubuğu dahil monitörün neredeyse tamamını kaplayan çerçevesiz tam ekran oyun/video
        win_w >= (mon_w as f32 * 0.96) as i32 && win_h >= (mon_h as f32 * 0.96) as i32
    }
}

#[derive(Clone, Debug)]
pub struct MonitorInfo {
    pub work_left: i32,
    pub work_top: i32,
    pub work_width: i32,
    pub is_primary: bool,
}

unsafe extern "system" fn enum_monitors_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = &mut *(lparam as *mut Vec<MonitorInfo>);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(hmon, &mut mi) != 0 {
        let is_primary = (mi.dwFlags & 1) != 0; // MONITORINFOF_PRIMARY
        list.push(MonitorInfo {
            work_left: mi.rcWork.left,
            work_top: mi.rcWork.top,
            work_width: (mi.rcWork.right - mi.rcWork.left).max(320),
            is_primary,
        });
    }
    1
}

/// Bağlı tüm monitörleri döndürür (Ana monitör her zaman 0. indekstedir).
pub fn list_monitors() -> Vec<MonitorInfo> {
    let mut list: Vec<MonitorInfo> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            null_mut(),
            std::ptr::null(),
            Some(enum_monitors_proc),
            &mut list as *mut Vec<MonitorInfo> as LPARAM,
        );
    }
    list.sort_by(|a, b| {
        b.is_primary
            .cmp(&a.is_primary)
            .then_with(|| a.work_left.cmp(&b.work_left))
    });
    list
}
