#![windows_subsystem = "windows"]

mod a2dp_sink;
mod audio;
mod battery;
mod bluetooth;
mod config;
mod desktop;
mod http_server;
mod hud;
mod startup;

use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU16};
use std::sync::{Arc, Mutex};

use global_hotkey::{
    hotkey::{Code, HotKey, Modifiers},
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
};
use tray_icon::menu::{
    CheckMenuItem, CheckMenuItemBuilder, Menu, MenuEvent, MenuItem, PredefinedMenuItem,
};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, FindWindowW, MsgWaitForMultipleObjectsEx, PeekMessageW, PostMessageW,
    TranslateMessage, MSG, PM_REMOVE, QS_ALLINPUT,
};

use crate::a2dp_sink::A2dpSinkController;
use crate::battery::DetailedBattery;
use crate::config::AppConfig;
use crate::desktop::DesktopEventHooks;
use crate::http_server::start_http_server;
use crate::hud::{HudController, HudShared, WM_APP_WAKE_HUD};
use crate::startup::{is_startup_enabled, set_startup_enabled, to_wide_null};

fn build_tray_icon() -> Icon {
    let width = 32u32;
    let height = 32u32;
    let mut rgba = vec![0u8; (width * height * 4) as usize];

    let cx = 15.5f32;
    let cy = 15.5f32;
    let r_outer = 14.5f32;
    let r_inner = 7.5f32;

    for y in 0..height {
        for x in 0..width {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = ((y * width + x) * 4) as usize;

            if dist <= r_outer {
                if dist <= r_inner && dist >= 4.0 {
                    rgba[idx] = 255;
                    rgba[idx + 1] = 255;
                    rgba[idx + 2] = 255;
                    rgba[idx + 3] = 255;
                } else {
                    rgba[idx] = 59;
                    rgba[idx + 1] = 130;
                    rgba[idx + 2] = 246;
                    rgba[idx + 3] = 255;
                }
            }
        }
    }

    Icon::from_rgba(rgba, width, height).expect("Tepsi ikonu oluşturulamadı")
}

fn pump_win32_messages() {
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--render-preview" {
        hud::render_preview_pngs(&args[2]);
        return;
    }

    // Tek örnek (Single-Instance) kilidi: Birden fazla kez tıklansa da ikinci örnek açılmaz,
    // bunun yerine zaten çalışan HUD penceresi yumuşakça uyandırılır.
    let mutex_name = to_wide_null("Local\\BudsSwitcherSingleInstance_v1");
    let instance_mutex = unsafe {
        let h = CreateMutexW(null(), 1, mutex_name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let cls = to_wide_null("RedmiBudsLiquidGlassHud");
            let existing = FindWindowW(cls.as_ptr(), null());
            if !existing.is_null() {
                let _ = PostMessageW(existing, WM_APP_WAKE_HUD, 0, 0);
            }
            if !h.is_null() {
                CloseHandle(h);
            }
            return;
        }
        h
    };

    let cfg = AppConfig::load();
    let bt_lock = Arc::new(Mutex::new(()));
    let selected_mac = Arc::new(Mutex::new(cfg.headset_mac.clone()));
    let hfp_enabled = Arc::new(AtomicBool::new(cfg.hfp_enabled));
    let ui_refresh_flag = Arc::new(AtomicBool::new(false));
    let active_port = Arc::new(AtomicU16::new(cfg.http_port));
    let shared_cfg = Arc::new(Mutex::new(cfg.clone()));
    let shared_battery = Arc::new(Mutex::new(DetailedBattery::default()));

    // 1. Windows Bluetooth A2DP Sink (Android & iPhone Sanal Multipoint — Sıfır URL, Sıfır Kurulum)
    let sink = Arc::new(A2dpSinkController::spawn(cfg.sink_device_id.clone()));

    // 2. İsteğe bağlı yerel HTTP sunucusu (Android APK / iPhone Kestirme uzaktan kontrolü için)
    start_http_server(
        Arc::clone(&bt_lock),
        Arc::clone(&selected_mac),
        Arc::clone(&hfp_enabled),
        Arc::clone(&ui_refresh_flag),
        Arc::clone(&sink),
        Arc::clone(&shared_battery),
        cfg.http_port,
        Arc::clone(&active_port),
        cfg.auth_token.clone(),
    );

    // 3. Pencere odak/boyut WinEvent kancaları (tam ekranda gizle, küçük pencerelerde görünür kal)
    let _desktop_hooks = DesktopEventHooks::install();

    // 4. Üst-orta Liquid Glass Dynamic Island HUD penceresini oluştur
    let hud = HudController::create(HudShared {
        bt_lock: Arc::clone(&bt_lock),
        selected_mac: Arc::clone(&selected_mac),
        hfp_enabled: Arc::clone(&hfp_enabled),
        ui_refresh_flag: Arc::clone(&ui_refresh_flag),
        sink: Arc::clone(&sink),
        shared_battery: Arc::clone(&shared_battery),
        config: Arc::clone(&shared_cfg),
        active_port: Arc::clone(&active_port),
    });

    // 5. Global klavye kısayolları
    let hotkey_manager = GlobalHotKeyManager::new().expect("GlobalHotKeyManager başlatılamadı");
    let toggle_bt_hotkey = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyB);
    let toggle_sink_hotkey = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyI);
    let toggle_hud_hotkey = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyH);
    let _ = hotkey_manager.register(toggle_bt_hotkey);
    let _ = hotkey_manager.register(toggle_sink_hotkey);
    let _ = hotkey_manager.register(toggle_hud_hotkey);

    // 6. Sistem tepsisi sağ tık menüsü
    let tray_menu = Menu::new();
    let toggle_panel_item = MenuItem::new("Paneli Göster / Gizle (Ctrl+Alt+H)", true, None);
    let desktop_only_item: CheckMenuItem = CheckMenuItemBuilder::new()
        .text("Tam Ekranda Otomatik Gizle (Oyun / Büyük Pencere)")
        .enabled(true)
        .checked(cfg.desktop_only)
        .build();
    let multipoint_item: CheckMenuItem = CheckMenuItemBuilder::new()
        .text("Telefon Sesi — Sanal Multipoint (Ctrl+Alt+I)")
        .enabled(true)
        .checked(false)
        .build();
    let cycle_source_item = MenuItem::new("Telefon Kaynağını Değiştir (Android / iPhone)", true, None);
    let cycle_headset_item = MenuItem::new("Bluetooth Kulaklığı Değiştir", true, None);
    let connect_item = MenuItem::new("Kulaklığa Bağlan (Ctrl+Alt+B)", true, None);
    let disconnect_item = MenuItem::new("Kulaklık Bağlantısını Kes", true, None);
    let startup_item: CheckMenuItem = CheckMenuItemBuilder::new()
        .text("Windows ile Başlat")
        .enabled(true)
        .checked(is_startup_enabled())
        .build();
    let quit_item = MenuItem::new("Çıkış", true, None);

    let _ = tray_menu.append_items(&[
        &toggle_panel_item,
        &desktop_only_item,
        &PredefinedMenuItem::separator(),
        &multipoint_item,
        &cycle_source_item,
        &PredefinedMenuItem::separator(),
        &cycle_headset_item,
        &connect_item,
        &disconnect_item,
        &PredefinedMenuItem::separator(),
        &startup_item,
        &PredefinedMenuItem::separator(),
        &quit_item,
    ]);

    let _tray_icon = TrayIconBuilder::new()
        .with_menu(Box::new(tray_menu))
        .with_tooltip("Buds Switcher • Sanal Multipoint HUD (Ctrl+Alt+I / B)")
        .with_icon(build_tray_icon())
        .build()
        .expect("Sistem tepsisi ikonu oluşturulamadı");

    let hotkey_rx = GlobalHotKeyEvent::receiver();
    let menu_rx = MenuEvent::receiver();
    let tray_rx = TrayIconEvent::receiver();

    // 7. Olay güdümlü, sıfır-CPU ana döngü (MsgWaitForMultipleObjectsEx)
    loop {
        pump_win32_messages();

        if let Some(ref h) = hud {
            h.tick();
            desktop_only_item.set_checked(h.is_desktop_only());
            multipoint_item.set_checked(h.is_sink_active());
        }

        while let Ok(event) = hotkey_rx.try_recv() {
            if event.state == HotKeyState::Pressed {
                if event.id == toggle_bt_hotkey.id() {
                    if let Some(ref h) = hud {
                        h.trigger_toggle();
                    }
                } else if event.id == toggle_sink_hotkey.id() {
                    if let Some(ref h) = hud {
                        h.trigger_sink_toggle();
                    }
                } else if event.id == toggle_hud_hotkey.id() {
                    if let Some(ref h) = hud {
                        h.toggle_visibility();
                    }
                }
            }
        }

        while let Ok(event) = tray_rx.try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                if let Some(ref h) = hud {
                    h.toggle_visibility();
                }
            }
        }

        while let Ok(event) = menu_rx.try_recv() {
            if event.id == toggle_panel_item.id() {
                if let Some(ref h) = hud {
                    h.toggle_visibility();
                }
            } else if event.id == desktop_only_item.id() {
                if let Some(ref h) = hud {
                    let next = !h.is_desktop_only();
                    h.set_desktop_only(next);
                    desktop_only_item.set_checked(next);
                }
            } else if event.id == multipoint_item.id() {
                if let Some(ref h) = hud {
                    h.trigger_sink_toggle();
                }
            } else if event.id == cycle_source_item.id() {
                if let Some(ref h) = hud {
                    h.trigger_sink_cycle();
                }
            } else if event.id == cycle_headset_item.id() {
                if let Some(ref h) = hud {
                    h.trigger_cycle_headset();
                }
            } else if event.id == connect_item.id() {
                if let Some(ref h) = hud {
                    h.trigger_connect();
                }
            } else if event.id == disconnect_item.id() {
                if let Some(ref h) = hud {
                    h.trigger_disconnect();
                }
            } else if event.id == startup_item.id() {
                let next_state = !is_startup_enabled();
                if set_startup_enabled(next_state) {
                    startup_item.set_checked(next_state);
                    if let Some(ref h) = hud {
                        h.sync_startup_state(next_state);
                    }
                }
            } else if event.id == quit_item.id() {
                sink.shutdown();
                if let Some(ref h) = hud {
                    h.destroy();
                }
                if !instance_mutex.is_null() {
                    unsafe {
                        CloseHandle(instance_mutex);
                    }
                }
                return;
            }
        }

        let wait_ms = hud.as_ref().map(|h| h.next_wait_ms()).unwrap_or(2000);
        unsafe {
            MsgWaitForMultipleObjectsEx(0, null(), wait_ms, QS_ALLINPUT, 0);
        }
    }
}
