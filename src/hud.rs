use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ab_glyph::{point, Font, FontVec, Glyph, PxScale, ScaleFont};
use tiny_skia::{
    Color, FillRule, FilterQuality, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint,
    Path, PathBuilder, Pixmap, PixmapPaint, Point, RadialGradient, SpreadMode, Stroke, Transform,
};
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForSystem, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_QUERYENDSESSION: u32 = 0x0011;
const WM_ENDSESSION: u32 = 0x0016;
pub const WM_APP_WAKE_HUD: u32 = 0x8001;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect,
    LoadCursorW, PostQuitMessage, RegisterClassExW, SetCursor, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, UpdateLayeredWindow, GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, IDC_HAND, SM_CXSCREEN,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA,
    WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_SETCURSOR,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::a2dp_sink::{A2dpSinkController, SinkStateSnapshot};
use crate::anc::{self, AncMode};
use crate::audio;
use crate::battery::{BleBatteryWatcher, DetailedBattery};
use crate::bluetooth::{
    apply_hfp_mode, connect_buds, disconnect_buds, get_bt_status, get_bt_status_with_follow,
    list_paired_headsets, toggle_buds, BtStatus,
};
use crate::config::{AppConfig, DenoiseLevel};
use crate::denoise::{DenoiseController, DenoiseSnapshot};
use crate::desktop::{
    is_fullscreen_or_game_active, list_monitors, should_show_hud_in_smart_mode, DesktopEventHooks,
};
use crate::i18n::Lang;
use crate::media::{MediaController, MediaSnapshot};
use crate::startup::{is_startup_enabled, set_startup_enabled, to_wide_null};
use crate::updater::{AutoUpdater, UpdateState, APP_VERSION};

static BUDS_PNG: &[u8] = include_bytes!("../assets/buds.png");

// ============================================================================
// MANTIKSAL PİKSEL GEOMETRİSİ (DPI ölçeklenir)
// ============================================================================

const PAD_X: f32 = 16.0;
const PAD_TOP: f32 = 8.0;
const NOTCH_H: f32 = 16.0;
const CARD_W: f32 = 578.0;
const CARD_BASE_H: f32 = 110.0;
const MEDIA_STRIP_H: f32 = 42.0;
const ANC_ROW_H: f32 = 36.0;
const DENOISE_EXTRA_H: f32 = 36.0;
const SETTINGS_EXTRA_H: f32 = 396.0 + DENOISE_EXTRA_H;
const PAD_BOTTOM: f32 = 18.0;

const CANVAS_W: f32 = CARD_W + PAD_X * 2.0; // 610
const CANVAS_H: f32 =
    PAD_TOP + NOTCH_H + CARD_BASE_H + MEDIA_STRIP_H + SETTINGS_EXTRA_H + ANC_ROW_H + PAD_BOTTOM;

const CARD_X: f32 = PAD_X;
const CARD_Y: f32 = PAD_TOP + NOTCH_H; // 24.0
const CARD_R: f32 = 26.0;

const COLLAPSED_W: f32 = 272.0;
const COLLAPSED_W_MEDIA: f32 = 336.0;
const COLLAPSED_H: f32 = 38.0;

// Kontrol bölgeleri (kart içi koordinatlar: CARD_X, CARD_Y ofseti eklenir)
const SLIDER_X1: f32 = CARD_X + 340.0;
const SLIDER_X2: f32 = CARD_X + 436.0;
const SLIDER_Y: f32 = CARD_Y + 34.0;

const SPEAKER_CX: f32 = CARD_X + 320.0;
const SPEAKER_CY: f32 = CARD_Y + 34.0;

const BTN1_CX: f32 = CARD_X + 346.0; // Bluetooth Bağlan / Kes
const BTN2_CX: f32 = CARD_X + 400.0; // Telefon Sesi (Sanal Multipoint / A2DP Sink)
const BTN3_CX: f32 = CARD_X + 454.0; // Gerçek Mikrofon Sustur / Aç
const BTNS_CY: f32 = CARD_Y + 73.0;
const BTN_R: f32 = 18.0;

const CLOSE_CX: f32 = CARD_X + 540.0;
const CLOSE_CY: f32 = CARD_Y + 31.0;

const GEAR_CX: f32 = CARD_X + 540.0;
const GEAR_CY: f32 = CARD_Y + 73.0;
const GEAR_R: f32 = 15.5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum HitZone {
    None,
    Notch,
    CollapsedPill,
    Speaker,
    Slider,
    BtnConnect,
    BtnMultipoint,
    BtnHfp,
    Close,
    Settings,
    CycleHeadset,
    SinkCycleSource,
    SinkToggle,
    CycleAudioOutput,
    DenoiseOff,
    DenoiseMedium,
    DenoiseHigh,
    AncOn,
    AncTransparency,
    AncOff,
    GlassToggle,
    DesktopOnlyToggle,
    StartupToggle,
    CycleMonitor,
    ProfileA2dp,
    ProfileHfp,
    LangTr,
    LangEn,
    UpdateAction,
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    CardBody,
}

pub struct HudShared {
    pub bt_lock: Arc<Mutex<()>>,
    pub selected_mac: Arc<Mutex<Option<String>>>,
    pub hfp_enabled: Arc<AtomicBool>,
    pub ui_refresh_flag: Arc<AtomicBool>,
    pub quit_flag: Arc<AtomicBool>,
    pub sink: Arc<A2dpSinkController>,
    pub media: Arc<MediaController>,
    pub denoise: Arc<DenoiseController>,
    pub updater: Arc<AutoUpdater>,
    pub shared_battery: Arc<Mutex<DetailedBattery>>,
    pub config: Arc<Mutex<AppConfig>>,
}

struct AsyncResult {
    status: Option<BtStatus>,
    toast: Option<String>,
    done: bool,
}

struct HudState {
    hwnd: HWND,
    shared: HudShared,
    dpi_scale: f32,
    want_visible: bool,
    hwnd_shown: bool,
    vis_anim: f32,
    last_frame: Instant,
    dirty: bool,
    is_animating: bool,

    // Masaüstü modu (oyun/uygulama açıkken otomatik gizleme ve derin uyku)
    desktop_only: bool,
    desktop_only_anim: f32,
    user_dismissed: bool,
    manual_peek: bool,
    last_desktop_check: Instant,

    // Görünüm, dil, monitör ve animasyonlar
    lang: Lang,
    monitor_index: usize,
    monitor_count: usize,
    liquid_glass: bool,
    glass_anim: f32,
    collapsed: bool,
    collapse_anim: f32,
    settings_open: bool,
    settings_anim: f32,
    startup_enabled: bool,
    startup_anim: f32,

    // Bağlanınca 4 sn otomatik pop-up & düşük pil (%20) uyarısı (oyunda tetiklenmez)
    prev_connected: bool,
    manual_headset_override_until: Option<Instant>,
    auto_popup_until: Option<Instant>,
    auto_popup_restore_collapsed: bool,
    low_bat_alerted: bool,

    // Canlı Bluetooth, Sol/Sağ/Kutu pil, Sanal Multipoint, güncelleme ve ses durumu
    bt_status: BtStatus,
    detailed_bat: DetailedBattery,
    ble_watcher: BleBatteryWatcher,
    sink_snap: SinkStateSnapshot,
    media_snap: MediaSnapshot,
    denoise_snap: DenoiseSnapshot,
    media_bar_anim: f32,
    eq_phase: f32,
    update_state: UpdateState,
    volume: f32,
    muted: bool,
    mic_muted: bool,
    anc_mode: AncMode,
    output_name: String,
    busy_label: Option<String>,
    toast: Option<(String, Instant)>,

    // Arka plan görev iletişimi
    async_res: Arc<Mutex<AsyncResult>>,
    poll_in_flight: Arc<AtomicBool>,
    last_bt_poll: Instant,
    last_vol_poll: Instant,

    // Fare / sürükleme durumu
    base_pos: (i32, i32),
    hover: HitZone,
    tracking_mouse: bool,
    dragging_slider: bool,
    dragging_window: bool,
    drag_start_screen: (i32, i32),
    drag_start_win: (i32, i32),

    // Kaynaklar (fontlar & kulaklık resmi)
    font_regular: Option<FontVec>,
    font_semibold: Option<FontVec>,
    buds_img: Option<Pixmap>,
}

pub struct HudController {
    hwnd: HWND,
    state_ptr: *mut HudState,
}

fn load_font_file(candidates: &[&str]) -> Option<FontVec> {
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(font) = FontVec::try_from_vec(bytes) {
                return Some(font);
            }
        }
    }
    None
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smoothstep(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn step_anim_dt(current: &mut f32, target: f32, speed: f32, dt: f32) -> bool {
    let diff = target - *current;
    if diff.abs() < 0.003 {
        if (*current - target).abs() > f32::EPSILON {
            *current = target;
            return true;
        }
        return false;
    }
    let factor = 1.0 - (-speed * dt).exp();
    *current += diff * factor;
    true
}

impl HudController {
    pub fn create(shared: HudShared) -> Option<Self> {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

            let hinstance = GetModuleHandleW(null());
            let class_name = to_wide_null("RedmiBudsLiquidGlassHud");

            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0x0008, // CS_DBLCLKS
                lpfnWndProc: Some(hud_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: null_mut(),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
                hIconSm: null_mut(),
            };
            RegisterClassExW(&wc);

            let sys_dpi = GetDpiForSystem();
            let dpi_scale = if sys_dpi >= 96 {
                sys_dpi as f32 / 96.0
            } else {
                1.0
            };

            let win_w = (CANVAS_W * dpi_scale).ceil() as i32;
            let win_h = (CANVAS_H * dpi_scale).ceil() as i32;
            let cfg_init = shared.config.lock().unwrap().clone();
            let monitors = list_monitors();
            let mon_count = monitors.len().max(1);
            let mon_idx = if monitors.is_empty() {
                0
            } else {
                cfg_init.monitor_index.min(monitors.len() - 1)
            };
            let (x, y) = if let Some(m) = monitors.get(mon_idx) {
                (m.work_left + (m.work_width - win_w) / 2, m.work_top + 2)
            } else {
                let screen_w = GetSystemMetrics(SM_CXSCREEN);
                ((screen_w - win_w) / 2, 2)
            };

            let title = to_wide_null("Redmi Buds 6 Active HUD");
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                x,
                y,
                win_w,
                win_h,
                null_mut(),
                null_mut(),
                hinstance,
                null_mut(),
            );
            if hwnd.is_null() {
                return None;
            }

            let win_dpi = GetDpiForWindow(hwnd);
            let final_scale = if win_dpi >= 96 {
                win_dpi as f32 / 96.0
            } else {
                dpi_scale
            };

            let pref_mac = shared.selected_mac.lock().unwrap().clone();
            let initial_bt = get_bt_status(&shared.bt_lock, pref_mac.as_deref());
            if initial_bt.found && !initial_bt.mac.is_empty() {
                let mac_changed = pref_mac
                    .as_deref()
                    .map(|m| !m.eq_ignore_ascii_case(&initial_bt.mac))
                    .unwrap_or(true);
                if pref_mac.is_none() || (initial_bt.connected && mac_changed) {
                    *shared.selected_mac.lock().unwrap() = Some(initial_bt.mac.clone());
                    if let Ok(mut cfg) = shared.config.lock() {
                        cfg.headset_mac = Some(initial_bt.mac.clone());
                        cfg.save();
                    }
                }
            }
            // Başlangıçta varsayılan hoparlör/kulaklık VB-CABLE sanal girişine kaydıysa hemen kurtar
            let _ = audio::rescue_hijacked_default_output(if initial_bt.connected {
                Some(initial_bt.name.as_str())
            } else {
                None
            });
            let initial_audio = audio::get_audio_state().unwrap_or(audio::AudioState {
                volume: 0.70,
                muted: false,
            });
            let initial_sink = shared.sink.snapshot();
            let cfg_snap = shared.config.lock().unwrap().clone();
            let startup_on = is_startup_enabled();

            let font_regular = load_font_file(&[
                r"C:\Windows\Fonts\segoeui.ttf",
                r"C:\Windows\Fonts\arial.ttf",
            ]);
            let font_semibold = load_font_file(&[
                r"C:\Windows\Fonts\seguisb.ttf",
                r"C:\Windows\Fonts\segoeuib.ttf",
                r"C:\Windows\Fonts\arialbd.ttf",
            ]);
            let buds_img = Pixmap::decode_png(BUDS_PNG).ok();

            let initial_can_show = !cfg_snap.desktop_only || should_show_hud_in_smart_mode(hwnd);
            let mut ble_watcher = BleBatteryWatcher::new();
            ble_watcher.set_active(initial_can_show);
            let initial_det = DetailedBattery {
                single: initial_bt.battery,
                ..Default::default()
            };
            let initial_lang = Lang::from_code(cfg_snap.language.as_deref());
            let initial_upd = shared.updater.state();
            let initial_media = shared.media.snapshot();
            let initial_denoise = shared.denoise.snapshot();
            shared.media.set_active(initial_can_show);

            let state = Box::new(HudState {
                hwnd,
                shared,
                dpi_scale: final_scale,
                want_visible: initial_can_show,
                hwnd_shown: initial_can_show,
                vis_anim: if initial_can_show { 0.01 } else { 0.0 },
                last_frame: Instant::now(),
                dirty: true,
                is_animating: initial_can_show,
                desktop_only: cfg_snap.desktop_only,
                desktop_only_anim: if cfg_snap.desktop_only { 1.0 } else { 0.0 },
                user_dismissed: false,
                manual_peek: false,
                last_desktop_check: Instant::now(),
                lang: initial_lang,
                monitor_index: mon_idx,
                monitor_count: mon_count,
                liquid_glass: cfg_snap.liquid_glass,
                glass_anim: if cfg_snap.liquid_glass { 1.0 } else { 0.0 },
                collapsed: false,
                collapse_anim: 0.0,
                settings_open: false,
                settings_anim: 0.0,
                startup_enabled: startup_on,
                startup_anim: if startup_on { 1.0 } else { 0.0 },
                prev_connected: initial_bt.connected,
                manual_headset_override_until: None,
                auto_popup_until: None,
                auto_popup_restore_collapsed: false,
                low_bat_alerted: false,
                bt_status: initial_bt,
                detailed_bat: initial_det,
                ble_watcher,
                sink_snap: initial_sink,
                media_snap: initial_media.clone(),
                denoise_snap: initial_denoise,
                media_bar_anim: if initial_media.has_session { 1.0 } else { 0.0 },
                eq_phase: 0.0,
                update_state: initial_upd,
                volume: initial_audio.volume,
                muted: initial_audio.muted,
                mic_muted: audio::get_mic_muted().unwrap_or(false),
                anc_mode: AncMode::Off,
                output_name: audio::get_default_output_name().unwrap_or_default(),
                busy_label: None,
                toast: None,
                async_res: Arc::new(Mutex::new(AsyncResult {
                    status: None,
                    toast: None,
                    done: false,
                })),
                poll_in_flight: Arc::new(AtomicBool::new(false)),
                last_bt_poll: Instant::now(),
                last_vol_poll: Instant::now(),
                base_pos: (x, y),
                hover: HitZone::None,
                tracking_mouse: false,
                dragging_slider: false,
                dragging_window: false,
                drag_start_screen: (0, 0),
                drag_start_win: (0, 0),
                font_regular,
                font_semibold,
                buds_img,
            });

            let state_ptr = Box::into_raw(state);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);

            if initial_can_show {
                (*state_ptr).render_and_present();
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            } else {
                ShowWindow(hwnd, SW_HIDE);
            }

            Some(Self { hwnd, state_ptr })
        }
    }

    pub fn tick(&self) {
        unsafe {
            let st = &mut *self.state_ptr;
            st.tick();
        }
    }

    pub fn next_wait_ms(&self) -> u32 {
        unsafe {
            let st = &*self.state_ptr;
            if !st.hwnd_shown && !st.want_visible {
                2000 // Tamamen gizliyken derin uyku (WinEvent / hotkey anında uyandırır)
            } else if st.is_animating || st.dragging_slider || st.dragging_window {
                12 // Yumuşak animasyon / sürükleme sırasında yüksek akıcılık
            } else if st.media_snap.has_session && st.media_snap.is_playing {
                55 // Canlı medya equalizer animasyonu (~18 FPS, çok düşük CPU)
            } else {
                300 // Masaüstünde beklemede düşük kaynak kullanımı
            }
        }
    }

    pub fn toggle_visibility(&self) {
        unsafe {
            let st = &mut *self.state_ptr;
            let smart_ok = should_show_hud_in_smart_mode(st.hwnd);
            if st.want_visible {
                st.manual_peek = false;
                if smart_ok {
                    st.user_dismissed = true;
                }
                st.sleep_and_hide();
            } else {
                st.user_dismissed = false;
                st.manual_peek = !smart_ok;
                st.wake_and_show();
            }
        }
    }

    pub fn set_desktop_only(&self, enabled: bool) {
        unsafe {
            let st = &mut *self.state_ptr;
            st.desktop_only = enabled;
            st.user_dismissed = false;
            st.manual_peek = false;
            if enabled {
                st.evaluate_desktop_visibility(false);
            } else {
                st.wake_and_show();
            }
            st.dirty = true;
        }
    }

    pub fn is_desktop_only(&self) -> bool {
        unsafe { (*self.state_ptr).desktop_only }
    }

    pub fn is_sink_active(&self) -> bool {
        unsafe { (*self.state_ptr).sink_snap.active }
    }

    pub fn trigger_sink_toggle(&self) {
        unsafe {
            let st = &mut *self.state_ptr;
            st.shared.sink.toggle();
            st.dirty = true;
        }
    }

    pub fn trigger_sink_cycle(&self) {
        unsafe {
            let st = &mut *self.state_ptr;
            st.shared.sink.cycle_source();
            st.dirty = true;
        }
    }

    pub fn trigger_cycle_headset(&self) {
        unsafe {
            (*self.state_ptr).cycle_headset();
        }
    }

    pub fn trigger_connect(&self) {
        unsafe {
            let st = &mut *self.state_ptr;
            if !st.desktop_only || should_show_hud_in_smart_mode(st.hwnd) {
                st.user_dismissed = false;
                st.wake_and_show();
            }
            st.spawn_bt_action(BtAction::Connect);
        }
    }

    pub fn trigger_disconnect(&self) {
        unsafe {
            let st = &mut *self.state_ptr;
            if !st.desktop_only || should_show_hud_in_smart_mode(st.hwnd) {
                st.user_dismissed = false;
                st.wake_and_show();
            }
            st.spawn_bt_action(BtAction::Disconnect);
        }
    }

    pub fn trigger_toggle(&self) {
        unsafe {
            let st = &mut *self.state_ptr;
            if !st.desktop_only || should_show_hud_in_smart_mode(st.hwnd) {
                st.user_dismissed = false;
                st.wake_and_show();
            }
            st.spawn_bt_action(BtAction::Toggle);
        }
    }

    pub fn sync_startup_state(&self, enabled: bool) {
        unsafe {
            let st = &mut *self.state_ptr;
            st.startup_enabled = enabled;
            st.dirty = true;
        }
    }

    pub fn destroy(&self) {
        unsafe {
            if !self.state_ptr.is_null() {
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = Box::from_raw(self.state_ptr);
            }
        }
    }
}

#[derive(Clone, Copy)]
enum BtAction {
    Connect,
    Disconnect,
    Toggle,
    ApplyHfp(bool),
}

impl HudState {
    fn wake_and_show(&mut self) {
        let was_sleeping = !self.hwnd_shown;
        self.want_visible = true;
        self.dirty = true;
        self.is_animating = true;
        self.last_frame = Instant::now();

        if was_sleeping {
            // Uyanınca ses ve Bluetooth durumunu bir kez tazele
            if let Some(a) = audio::get_audio_state() {
                self.volume = a.volume;
                self.muted = a.muted;
            }
            if let Some(mm) = audio::get_mic_muted() {
                self.mic_muted = mm;
                self.shared.denoise.set_mic_muted(mm);
            }
            if let Some(out) = audio::get_default_output_name() {
                self.output_name = out;
            }
            self.last_vol_poll = Instant::now();
            self.last_bt_poll = Instant::now();
            self.ble_watcher.set_active(true);
            self.shared.media.set_active(true);
            self.spawn_bg_poll();

            self.hwnd_shown = true;
            if self.vis_anim < 0.01 {
                self.vis_anim = 0.01;
            }
            self.render_and_present();
            unsafe {
                ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }

    fn sleep_and_hide(&mut self) {
        self.want_visible = false;
        self.hover = HitZone::None;
        self.dragging_slider = false;
        self.dragging_window = false;
        self.tracking_mouse = false;
        if self.hwnd_shown {
            self.is_animating = true;
            self.dirty = true;
            self.last_frame = Instant::now();
        }
    }

    fn finish_hide_now(&mut self) {
        self.hwnd_shown = false;
        self.vis_anim = 0.0;
        self.is_animating = false;
        self.dirty = false;
        self.ble_watcher.set_active(false);
        self.shared.media.set_active(false);
        unsafe {
            ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    fn evaluate_desktop_visibility(&mut self, from_hook: bool) {
        if !self.desktop_only {
            return;
        }
        let allow_show = should_show_hud_in_smart_mode(self.hwnd);
        if allow_show {
            self.manual_peek = false;
            if !self.user_dismissed && !self.want_visible {
                self.wake_and_show();
            }
        } else {
            if from_hook {
                self.manual_peek = false;
            }
            if !self.manual_peek && self.want_visible {
                self.sleep_and_hide();
            }
        }
    }

    fn center_at_top(&mut self) {
        unsafe {
            let monitors = list_monitors();
            self.monitor_count = monitors.len().max(1);
            if !monitors.is_empty() && self.monitor_index >= monitors.len() {
                self.monitor_index = 0;
            }
            let win_w = (CANVAS_W * self.dpi_scale).ceil() as i32;
            let (x, y) = if let Some(m) = monitors.get(self.monitor_index) {
                (m.work_left + (m.work_width - win_w) / 2, m.work_top + 2)
            } else {
                let screen_w = GetSystemMetrics(SM_CXSCREEN);
                ((screen_w - win_w) / 2, 2)
            };
            self.base_pos = (x, y);
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE,
            );
            // Farklı DPI'lı monitöre geçildiyse ölçeği tazele
            let win_dpi = GetDpiForWindow(self.hwnd);
            if win_dpi >= 96 {
                let new_scale = win_dpi as f32 / 96.0;
                if (new_scale - self.dpi_scale).abs() > 0.01 {
                    self.dpi_scale = new_scale;
                    let new_w = (CANVAS_W * self.dpi_scale).ceil() as i32;
                    let new_h = (CANVAS_H * self.dpi_scale).ceil() as i32;
                    if let Some(m) = monitors.get(self.monitor_index) {
                        let nx = m.work_left + (m.work_width - new_w) / 2;
                        self.base_pos = (nx, m.work_top + 2);
                        SetWindowPos(
                            self.hwnd,
                            HWND_TOPMOST,
                            nx,
                            m.work_top + 2,
                            new_w,
                            new_h,
                            SWP_NOACTIVATE,
                        );
                    }
                }
            }
            self.dirty = true;
        }
    }

    fn cycle_monitor(&mut self) {
        let monitors = list_monitors();
        self.monitor_count = monitors.len().max(1);
        if monitors.len() <= 1 {
            self.monitor_index = 0;
            self.center_at_top();
            self.set_toast(
                self.lang
                    .t("Tek monitör algılandı", "Single display detected")
                    .to_string(),
            );
            return;
        }
        self.monitor_index = (self.monitor_index + 1) % monitors.len();
        self.center_at_top();
        self.save_config();
        let num = self.monitor_index + 1;
        let msg = if monitors[self.monitor_index].is_primary {
            format!(
                "{} {num} ({})",
                self.lang.t("Monitör", "Display"),
                self.lang.t("Ana", "Primary")
            )
        } else {
            format!("{} {num}", self.lang.t("Monitör", "Display"))
        };
        self.set_toast(msg);
    }

    /// Oyun veya tam ekran uygulama aktif değilse 4 sn otomatik pop-up başlatır.
    fn trigger_auto_popup(&mut self, msg: String, duration_secs: u64) {
        if is_fullscreen_or_game_active(self.hwnd) {
            return;
        }
        if self.desktop_only && !should_show_hud_in_smart_mode(self.hwnd) {
            return;
        }
        let now = Instant::now();
        if self.collapsed {
            self.auto_popup_restore_collapsed = true;
            self.collapsed = false;
        }
        self.want_visible = true;
        self.user_dismissed = false;
        self.wake_and_show();
        self.toast = Some((msg, now + Duration::from_secs(duration_secs)));
        self.auto_popup_until = Some(now + Duration::from_secs(duration_secs));
        self.dirty = true;
    }

    /// Kulaklıklardan şarjda olmayan en düşük pil yüzdesini döndürür.
    fn lowest_active_earbud_battery(&self) -> Option<u8> {
        let mut min_pct: Option<u8> = None;
        for (opt, charging) in [
            (self.detailed_bat.left, self.detailed_bat.left_charging),
            (self.detailed_bat.right, self.detailed_bat.right_charging),
        ] {
            if let Some(p) = opt {
                if !charging && (1..=100).contains(&p) {
                    min_pct = Some(min_pct.map_or(p, |cur| cur.min(p)));
                }
            }
        }
        if min_pct.is_none() {
            if let Some(p) = self.detailed_bat.single {
                if (1..=100).contains(&p) {
                    min_pct = Some(p);
                }
            }
        }
        min_pct
    }

    fn set_toast(&mut self, msg: String) {
        self.toast = Some((msg, Instant::now() + Duration::from_secs(2)));
        self.dirty = true;
    }

    fn save_config(&self) {
        if let Ok(mut cfg) = self.shared.config.lock() {
            cfg.headset_mac = self.shared.selected_mac.lock().unwrap().clone();
            cfg.sink_device_id = self.sink_snap.selected_id();
            cfg.hfp_enabled = self.shared.hfp_enabled.load(Ordering::Relaxed);
            cfg.desktop_only = self.desktop_only;
            cfg.liquid_glass = self.liquid_glass;
            cfg.monitor_index = self.monitor_index;
            cfg.language = Some(self.lang.code().to_string());
            cfg.save();
        }
    }

    fn cycle_headset(&mut self) {
        let list = list_paired_headsets(&self.shared.bt_lock);
        if list.is_empty() {
            self.set_toast("Eşleştirilmiş Bluetooth kulaklık yok".to_string());
            return;
        }
        let cur_mac = self
            .shared
            .selected_mac
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| self.bt_status.mac.clone());
        let cur_idx = list
            .iter()
            .position(|d| d.mac.eq_ignore_ascii_case(&cur_mac))
            .unwrap_or(0);
        let next = &list[(cur_idx + 1) % list.len()];
        *self.shared.selected_mac.lock().unwrap() = Some(next.mac.clone());
        self.manual_headset_override_until = Some(Instant::now() + Duration::from_secs(20));
        self.bt_status = get_bt_status_with_follow(&self.shared.bt_lock, Some(&next.mac), false);
        if !self.bt_status.connected {
            self.detailed_bat = DetailedBattery::default();
        }
        self.save_config();
        self.set_toast(format!("Kulaklık: {}", next.name));
    }

    fn spawn_bt_action(&mut self, action: BtAction) {
        if self.busy_label.is_some() {
            return;
        }
        self.busy_label = Some(match action {
            BtAction::Connect => "Bağlanıyor...".to_string(),
            BtAction::Disconnect => "Kesiliyor...".to_string(),
            BtAction::Toggle => {
                if self.bt_status.connected {
                    "Kesiliyor...".to_string()
                } else {
                    "Bağlanıyor...".to_string()
                }
            }
            BtAction::ApplyHfp(en) => {
                if en {
                    self.lang
                        .t("Arama Modu açılıyor...", "Switching to Call Mode...")
                        .to_string()
                } else {
                    self.lang
                        .t("Müzik Modu açılıyor...", "Switching to Music Mode...")
                        .to_string()
                }
            }
        });
        self.dirty = true;

        let bt_lock = Arc::clone(&self.shared.bt_lock);
        let selected_mac = Arc::clone(&self.shared.selected_mac);
        let hfp_flag = Arc::clone(&self.shared.hfp_enabled);
        let async_res = Arc::clone(&self.async_res);

        thread::spawn(move || {
            let use_hfp = hfp_flag.load(Ordering::Relaxed);
            let pref = selected_mac.lock().unwrap().clone();
            let outcome = match action {
                BtAction::Connect => connect_buds(&bt_lock, pref.as_deref(), use_hfp),
                BtAction::Disconnect => disconnect_buds(&bt_lock, pref.as_deref()),
                BtAction::Toggle => toggle_buds(&bt_lock, pref.as_deref(), use_hfp).map(|(_, m)| m),
                BtAction::ApplyHfp(en) => apply_hfp_mode(&bt_lock, pref.as_deref(), en),
            };
            let st = get_bt_status(&bt_lock, pref.as_deref());
            let toast = match outcome {
                Ok(m) => Some(m),
                Err(e) => Some(e),
            };
            if let Ok(mut guard) = async_res.lock() {
                guard.status = Some(st);
                guard.toast = toast;
                guard.done = true;
            }
        });
    }

    fn spawn_bg_poll(&mut self) {
        if self.busy_label.is_some() || self.poll_in_flight.swap(true, Ordering::AcqRel) {
            return;
        }
        let bt_lock = Arc::clone(&self.shared.bt_lock);
        let selected_mac = Arc::clone(&self.shared.selected_mac);
        let async_res = Arc::clone(&self.async_res);
        let in_flight = Arc::clone(&self.poll_in_flight);
        let allow_auto_follow = self
            .manual_headset_override_until
            .map(|t| Instant::now() >= t)
            .unwrap_or(true);

        thread::spawn(move || {
            let pref = selected_mac.lock().unwrap().clone();
            let st = get_bt_status_with_follow(&bt_lock, pref.as_deref(), allow_auto_follow);
            if let Ok(mut guard) = async_res.lock() {
                guard.status = Some(st);
                guard.done = true;
            }
            in_flight.store(false, Ordering::Release);
        });
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_frame)
            .as_secs_f32()
            .clamp(0.004, 0.045);
        self.last_frame = now;

        // 1. Odak/pencere değişikliği olduysa masaüstü durumunu anında kontrol et
        let hook_fired = DesktopEventHooks::take_dirty();
        if hook_fired
            || (self.desktop_only
                && now.duration_since(self.last_desktop_check) >= Duration::from_millis(1500))
        {
            self.last_desktop_check = now;
            self.evaluate_desktop_visibility(hook_fired);
        }

        // 2. Arka plan BT görevi tamamlandıysa sonucu al
        let mut newly_connected_popup: Option<String> = None;
        let mut auto_followed_mac: Option<String> = None;
        if let Ok(mut guard) = self.async_res.lock() {
            if guard.done {
                if let Some(st) = guard.status.take() {
                    let mac_changed = !st.mac.is_empty()
                        && !st.mac.eq_ignore_ascii_case(&self.bt_status.mac);
                    let newly_connected = (st.connected && !self.prev_connected)
                        || (st.connected && mac_changed);
                    let newly_disconnected = !st.connected && self.prev_connected;
                    if st.connected && mac_changed {
                        auto_followed_mac = Some(st.mac.clone());
                    }
                    if st.connected != self.bt_status.connected
                        || st.battery != self.bt_status.battery
                        || st.found != self.bt_status.found
                        || st.name != self.bt_status.name
                        || mac_changed
                    {
                        self.bt_status = st;
                        if !self.bt_status.connected {
                            self.detailed_bat = DetailedBattery::default();
                        }
                        self.dirty = true;
                    }
                    self.prev_connected = self.bt_status.connected;
                    if newly_disconnected {
                        self.low_bat_alerted = false;
                    }
                    if newly_connected && self.busy_label.is_none() {
                        newly_connected_popup = Some(format!(
                            "{} {}",
                            truncate_chars(&self.bt_status.name, 18),
                            self.lang.t("bağlandı", "connected")
                        ));
                    }
                }
                if let Some(t) = guard.toast.take() {
                    if self.want_visible {
                        self.toast = Some((t, now + Duration::from_secs(2)));
                    }
                    self.busy_label = None;
                    self.dirty = true;
                } else if self.busy_label.is_some() {
                    self.busy_label = None;
                    self.dirty = true;
                }
                guard.done = false;
            }
        }
        if let Some(new_mac) = auto_followed_mac {
            *self.shared.selected_mac.lock().unwrap() = Some(new_mac);
            self.manual_headset_override_until = None;
            self.save_config();
        }
        if let Some(msg) = newly_connected_popup {
            self.trigger_auto_popup(msg, 4);
        }

        // 2b. Sanal Multipoint (A2DP Sink) durum değiştiyse senkronize et
        let latest_sink = self.shared.sink.snapshot();
        if latest_sink.version != self.sink_snap.version {
            let source_changed = latest_sink.selected_id() != self.sink_snap.selected_id();
            if let Some(ref msg) = latest_sink.last_message {
                if self.want_visible && latest_sink.last_message != self.sink_snap.last_message {
                    self.toast = Some((msg.clone(), now + Duration::from_secs(2)));
                }
            }
            self.sink_snap = latest_sink;
            if source_changed {
                self.save_config();
            }
            self.dirty = true;
        }

        // 3. HTTP sunucusu üzerinden bağlantı değiştiyse (yalnızca görünürse tazele)
        if self.shared.ui_refresh_flag.swap(false, Ordering::AcqRel) && self.want_visible {
            self.spawn_bg_poll();
        }

        // 4. DERİN UYKU: Pencere tamamen gizlendiyse hiçbir yoklama ve çizim yapma!
        if !self.hwnd_shown && !self.want_visible {
            self.is_animating = false;
            return;
        }

        // BLE Sol/Sağ/Kutu pil verilerini senkronize et (yalnızca aktif bağlı kulaklıkta göster)
        let mut new_det = if self.bt_status.connected {
            self.ble_watcher.get_ble_battery().unwrap_or_default()
        } else {
            DetailedBattery::default()
        };
        new_det.single = if self.bt_status.connected {
            self.bt_status.battery
        } else {
            None
        };
        if new_det != self.detailed_bat {
            self.detailed_bat = new_det;
            if let Ok(mut sb) = self.shared.shared_battery.lock() {
                *sb = new_det;
            }
            self.dirty = true;
        }

        // Düşük pil (%20 ve altı) nazik uyarısı — tam ekran oyundayken kesinlikle tetiklenmez
        if self.bt_status.connected {
            if let Some(low_pct) = self.lowest_active_earbud_battery() {
                if low_pct <= 20 && !self.low_bat_alerted {
                    if !is_fullscreen_or_game_active(self.hwnd)
                        && (!self.desktop_only || should_show_hud_in_smart_mode(self.hwnd))
                    {
                        self.low_bat_alerted = true;
                        let msg = match self.lang {
                            Lang::Tr => format!("Düşük pil: %{low_pct} • Şarj etmeyi unutma"),
                            Lang::En => format!("Low battery: {low_pct}% • Plug in soon"),
                        };
                        self.trigger_auto_popup(msg, 4);
                    }
                } else if low_pct >= 25 {
                    self.low_bat_alerted = false;
                }
            }
        }

        // 4 saniyelik otomatik pop-up süresi bittiyse (kullanıcı dokunmuyorsa) geri küçült
        if let Some(until) = self.auto_popup_until {
            if now >= until {
                if self.hover == HitZone::None
                    && !self.settings_open
                    && !self.dragging_slider
                    && !self.dragging_window
                {
                    if self.auto_popup_restore_collapsed {
                        self.collapsed = true;
                    }
                    self.auto_popup_until = None;
                    self.auto_popup_restore_collapsed = false;
                    self.dirty = true;
                } else {
                    self.auto_popup_until = None;
                    self.auto_popup_restore_collapsed = false;
                }
            }
        }

        // Güncelleme durumunu senkronize et
        let latest_upd = self.shared.updater.state();
        if latest_upd != self.update_state {
            if let UpdateState::Available { ref version, .. } = latest_upd {
                let msg = format!(
                    "{}: {version}",
                    self.lang.t("Yeni sürüm hazır", "Update available")
                );
                self.toast = Some((msg, now + Duration::from_secs(3)));
            }
            self.update_state = latest_upd;
            self.dirty = true;
        }

        // Canlı medya (SMTC - Spotify / YouTube / Chrome) durumunu senkronize et
        let latest_media = self.shared.media.snapshot();
        if latest_media.version != self.media_snap.version {
            self.media_snap = latest_media;
            self.dirty = true;
        }
        let latest_denoise = self.shared.denoise.snapshot();
        if latest_denoise.version != self.denoise_snap.version {
            if let Some(ref msg) = latest_denoise.last_toast {
                if self.want_visible && latest_denoise.last_toast != self.denoise_snap.last_toast {
                    self.toast = Some((msg.clone(), now + Duration::from_secs(3)));
                }
            }
            self.denoise_snap = latest_denoise;
            self.dirty = true;
        }
        if self.media_snap.has_session && self.media_snap.is_playing && self.want_visible {
            self.eq_phase = (self.eq_phase + dt * 5.2) % std::f32::consts::TAU;
            self.dirty = true;
        }

        // Toast süresi doldu mu?
        if let Some((_, expiry)) = &self.toast {
            if now >= *expiry {
                self.toast = None;
                self.dirty = true;
            }
        }

        // Masaüstünde aktifken ekonomik ses & Bluetooth yoklamaları (kapanma animasyonunda yoklama yapma)
        if self.want_visible {
            if !self.dragging_slider
                && now.duration_since(self.last_vol_poll) >= Duration::from_millis(800)
            {
                self.last_vol_poll = now;
                // Varsayılan hoparlör/kulaklık VB-CABLE sanal girişine kaydıysa otomatik kurtar
                if let Some(rescued) = audio::rescue_hijacked_default_output(
                    if self.bt_status.connected {
                        Some(self.bt_status.name.as_str())
                    } else {
                        None
                    },
                ) {
                    self.output_name = rescued.name;
                    self.dirty = true;
                }
                if let Some(a) = audio::get_audio_state() {
                    if (a.volume - self.volume).abs() > 0.005 || a.muted != self.muted {
                        self.volume = a.volume;
                        self.muted = a.muted;
                        self.dirty = true;
                    }
                }
                if let Some(mm) = audio::get_mic_muted() {
                    if mm != self.mic_muted {
                        self.mic_muted = mm;
                        self.shared.denoise.set_mic_muted(mm);
                        self.dirty = true;
                    }
                }
                if self.settings_open {
                    if let Some(out) = audio::get_default_output_name() {
                        if out != self.output_name {
                            self.output_name = out;
                            self.dirty = true;
                        }
                    }
                }
            }

            if now.duration_since(self.last_bt_poll) >= Duration::from_millis(5000) {
                self.last_bt_poll = now;
                self.spawn_bg_poll();
                if self.sink_snap.active {
                    self.shared.sink.check_alive();
                }
            }
        }

        // Zaman tabanlı (dt) yumuşak animasyon adımları
        let mut animated = false;
        let vis_speed = if self.want_visible { 10.5 } else { 13.0 };
        animated |= step_anim_dt(
            &mut self.vis_anim,
            if self.want_visible { 1.0 } else { 0.0 },
            vis_speed,
            dt,
        );
        animated |= step_anim_dt(
            &mut self.glass_anim,
            if self.liquid_glass { 1.0 } else { 0.0 },
            15.0,
            dt,
        );
        animated |= step_anim_dt(
            &mut self.collapse_anim,
            if self.collapsed { 1.0 } else { 0.0 },
            11.5,
            dt,
        );
        animated |= step_anim_dt(
            &mut self.settings_anim,
            if self.settings_open && !self.collapsed {
                1.0
            } else {
                0.0
            },
            11.5,
            dt,
        );
        animated |= step_anim_dt(
            &mut self.desktop_only_anim,
            if self.desktop_only { 1.0 } else { 0.0 },
            15.0,
            dt,
        );
        animated |= step_anim_dt(
            &mut self.startup_anim,
            if self.startup_enabled { 1.0 } else { 0.0 },
            15.0,
            dt,
        );
        animated |= step_anim_dt(
            &mut self.media_bar_anim,
            if self.media_snap.has_session { 1.0 } else { 0.0 },
            13.0,
            dt,
        );

        // Kapanma animasyonu tamamlandıysa pencereyi tamamen gizleyip derin uykuya geç
        if !self.want_visible && self.vis_anim <= 0.004 {
            self.finish_hide_now();
            return;
        }

        self.is_animating = animated;
        if animated {
            self.dirty = true;
        }

        if self.hwnd_shown && self.dirty {
            self.render_and_present();
            self.dirty = false;
        }
    }

    fn denoise_indicator_active(&self) -> bool {
        self.denoise_snap.active
    }

    fn collapsed_pill_w(&self) -> f32 {
        let base = if self.media_snap.has_session {
            COLLAPSED_W_MEDIA
        } else {
            COLLAPSED_W
        };
        let denoise_on = self.denoise_indicator_active();
        if self.mic_muted && denoise_on {
            base + 24.0
        } else if denoise_on {
            base + 12.0
        } else {
            base
        }
    }

    fn collapsed_media_play_x(&self, px: f32, pw: f32) -> f32 {
        let vx = px + pw - 18.0;
        let mut slot_x = vx - 18.0;
        if self.mic_muted {
            slot_x -= 23.0;
        }
        if self.denoise_indicator_active() {
            slot_x -= 24.0;
        }
        slot_x - 2.0
    }

    fn spawn_anc_action(&mut self, mode: AncMode) {
        let name = self.bt_status.name.clone();
        let mac = self.bt_status.mac.clone();
        let lang = self.lang;
        let async_res = Arc::clone(&self.async_res);
        self.anc_mode = mode;
        self.dirty = true;
        thread::spawn(move || {
            let msg = match anc::apply_anc_mode(&name, &mac, mode) {
                Ok(()) => match mode {
                    AncMode::Anc => lang.t("Gürültü Engelleme (ANC) açıldı", "ANC enabled"),
                    AncMode::Transparency => lang.t("Şeffaf Mod açıldı", "Transparency enabled"),
                    AncMode::Off => lang.t("Gürültü Kontrolü kapatıldı", "Noise Control off"),
                },
                Err(_) => lang.t(
                    "ANC komutu gönderilemedi (cihaz meşgul/desteksiz)",
                    "ANC command failed (device busy/unsupported)",
                ),
            };
            if let Ok(mut guard) = async_res.lock() {
                guard.toast = Some(msg.to_string());
                guard.done = true;
            }
        });
    }

    fn anc_supported(&self) -> bool {
        self.bt_status.connected && anc::detect_protocol(&self.bt_status.name).is_some()
    }

    fn anc_offset(&self) -> f32 {
        if self.anc_supported() {
            ANC_ROW_H
        } else {
            0.0
        }
    }

    fn media_extra_h(&self) -> f32 {
        MEDIA_STRIP_H * self.media_bar_anim
    }

    fn hit_test(&self, lx: f32, ly: f32) -> HitZone {
        // Küçültülmüş mini kapsül modu
        if self.collapse_anim > 0.5 {
            let pw = self.collapsed_pill_w();
            let px = (CANVAS_W - pw) / 2.0;
            let py = PAD_TOP;
            if lx >= px && lx <= px + pw && ly >= py && ly <= py + COLLAPSED_H {
                if self.media_snap.has_session {
                    let pp_cx = self.collapsed_media_play_x(px, pw);
                    let pp_cy = py + COLLAPSED_H / 2.0;
                    if dist(lx, ly, pp_cx, pp_cy) <= 11.5 {
                        return HitZone::MediaPlayPause;
                    }
                }
                return HitZone::CollapsedPill;
            }
            return HitZone::None;
        }

        let cx = CARD_X + CARD_W / 2.0;
        // Üst çentik (^)
        if lx >= cx - 34.0 && lx <= cx + 34.0 && ly >= PAD_TOP - 2.0 && ly <= CARD_Y + 4.0 {
            return HitZone::Notch;
        }

        let m_extra = self.media_extra_h();
        let ao = self.anc_offset();
        let card_h = CARD_BASE_H + m_extra + (SETTINGS_EXTRA_H + ao) * self.settings_anim;
        if lx < CARD_X || lx > CARD_X + CARD_W || ly < CARD_Y || ly > CARD_Y + card_h {
            return HitZone::None;
        }

        // Kapat (X)
        if dist(lx, ly, CLOSE_CX, CLOSE_CY) <= 14.0 {
            return HitZone::Close;
        }
        // Ayarlar (dişli)
        if dist(lx, ly, GEAR_CX, GEAR_CY) <= GEAR_R + 3.0 {
            return HitZone::Settings;
        }
        // Hoparlör ikonu
        if dist(lx, ly, SPEAKER_CX, SPEAKER_CY) <= 13.0 {
            return HitZone::Speaker;
        }
        // Ses kaydırıcısı
        if lx >= SLIDER_X1 - 8.0
            && lx <= SLIDER_X2 + 8.0
            && ly >= SLIDER_Y - 12.0
            && ly <= SLIDER_Y + 12.0
        {
            return HitZone::Slider;
        }
        // 3 yuvarlak buton
        if dist(lx, ly, BTN1_CX, BTNS_CY) <= BTN_R + 2.0 {
            return HitZone::BtnConnect;
        }
        if dist(lx, ly, BTN2_CX, BTNS_CY) <= BTN_R + 2.0 {
            return HitZone::BtnMultipoint;
        }
        if dist(lx, ly, BTN3_CX, BTNS_CY) <= BTN_R + 2.0 {
            return HitZone::BtnHfp;
        }

        // Canlı medya kontrol şeridi butonları (Spotify / YouTube / Chrome)
        if self.media_bar_anim > 0.65 {
            let m_cy = CARD_Y + CARD_BASE_H + MEDIA_STRIP_H / 2.0;
            let prev_cx = CARD_X + CARD_W - 92.0;
            let play_cx = CARD_X + CARD_W - 60.0;
            let next_cx = CARD_X + CARD_W - 28.0;
            if dist(lx, ly, prev_cx, m_cy) <= 13.0 {
                return HitZone::MediaPrev;
            }
            if dist(lx, ly, play_cx, m_cy) <= 14.0 {
                return HitZone::MediaPlayPause;
            }
            if dist(lx, ly, next_cx, m_cy) <= 13.0 {
                return HitZone::MediaNext;
            }
        }

        // Ayarlar çekmecesi elemanları
        if self.settings_open && self.settings_anim > 0.7 {
            let s_top = CARD_Y + CARD_BASE_H + m_extra;
            let toggle_x = CARD_X + CARD_W - 22.0 - 46.0;
            let btn_r_x = CARD_X + CARD_W - 22.0 - 100.0;
            let btn_l_x = btn_r_x - 106.0;
            let wide_x = btn_r_x - 32.0; // 132 px geniş tek buton

            // Satır 1: Seçili Kulaklık (Değiş)
            let r1_y = s_top + 13.0;
            if ly >= r1_y && ly <= r1_y + 26.0 && lx >= wide_x && lx <= wide_x + 132.0 {
                return HitZone::CycleHeadset;
            }
            // Satır 2: Telefon Sesi (Değiş | Başlat/Kapat)
            let r2_y = s_top + 49.0;
            if ly >= r2_y && ly <= r2_y + 26.0 {
                if lx >= btn_l_x && lx <= btn_l_x + 100.0 {
                    return HitZone::SinkCycleSource;
                }
                if lx >= btn_r_x && lx <= btn_r_x + 100.0 {
                    return HitZone::SinkToggle;
                }
            }
            // Satır 3: Hızlı Ses Çıkışı Değiştirici (Kulaklık <-> Hoparlör)
            let r3_y = s_top + 85.0;
            if ly >= r3_y && ly <= r3_y + 26.0 && lx >= wide_x && lx <= wide_x + 132.0 {
                return HitZone::CycleAudioOutput;
            }
            // Satır 3b: AI Mikrofon Gürültü Engelleme (Yok | Orta | Yüksek)
            let rd_y = s_top + 121.0;
            if ly >= rd_y && ly <= rd_y + 26.0 {
                let b1 = btn_l_x;
                let b2 = btn_l_x + 70.5;
                let b3 = btn_l_x + 141.0;
                if lx >= b1 && lx <= b1 + 65.0 {
                    return HitZone::DenoiseOff;
                }
                if lx >= b2 && lx <= b2 + 65.0 {
                    return HitZone::DenoiseMedium;
                }
                if lx >= b3 && lx <= b3 + 65.0 {
                    return HitZone::DenoiseHigh;
                }
            }
            let dn = DENOISE_EXTRA_H;
            // İsteğe bağlı Satır (yalnızca ANC destekleyen uyumlu kulaklıklarda görünür)
            if self.anc_supported() {
                let ra_y = s_top + 121.0 + dn;
                if ly >= ra_y && ly <= ra_y + 26.0 {
                    let b1 = btn_l_x;
                    let b2 = btn_l_x + 70.5;
                    let b3 = btn_l_x + 141.0;
                    if lx >= b1 && lx <= b1 + 65.0 {
                        return HitZone::AncOn;
                    }
                    if lx >= b2 && lx <= b2 + 65.0 {
                        return HitZone::AncTransparency;
                    }
                    if lx >= b3 && lx <= b3 + 65.0 {
                        return HitZone::AncOff;
                    }
                }
            }
            // Satır 4: Liquid Glass toggle
            let r4_y = s_top + 121.0 + dn + ao;
            if lx >= toggle_x - 4.0 && lx <= toggle_x + 50.0 && ly >= r4_y - 4.0 && ly <= r4_y + 30.0
            {
                return HitZone::GlassToggle;
            }
            // Satır 5: Tam Ekranda Otomatik Gizle toggle
            let r5_y = s_top + 157.0 + dn + ao;
            if lx >= toggle_x - 4.0 && lx <= toggle_x + 50.0 && ly >= r5_y - 4.0 && ly <= r5_y + 30.0
            {
                return HitZone::DesktopOnlyToggle;
            }
            // Satır 6: Windows ile Başlat toggle
            let r6_y = s_top + 193.0 + dn + ao;
            if lx >= toggle_x - 4.0 && lx <= toggle_x + 50.0 && ly >= r6_y - 4.0 && ly <= r6_y + 30.0
            {
                return HitZone::StartupToggle;
            }
            // Satır 7: Çoklu Monitör seçici
            let r7_y = s_top + 229.0 + dn + ao;
            if ly >= r7_y && ly <= r7_y + 26.0 && lx >= wide_x && lx <= wide_x + 132.0 {
                return HitZone::CycleMonitor;
            }
            // Satır 8: Ses Profili (Müzik Modu | Arama Modu)
            let r8_y = s_top + 265.0 + dn + ao;
            if ly >= r8_y && ly <= r8_y + 26.0 {
                if lx >= btn_l_x && lx <= btn_l_x + 100.0 {
                    return HitZone::ProfileA2dp;
                }
                if lx >= btn_r_x && lx <= btn_r_x + 100.0 {
                    return HitZone::ProfileHfp;
                }
            }
            // Satır 9: Dil / Language (Türkçe | English)
            let r9_y = s_top + 301.0 + dn + ao;
            if ly >= r9_y && ly <= r9_y + 26.0 {
                if lx >= btn_l_x && lx <= btn_l_x + 100.0 {
                    return HitZone::LangTr;
                }
                if lx >= btn_r_x && lx <= btn_r_x + 100.0 {
                    return HitZone::LangEn;
                }
            }
            // Satır 10: Güncelleme (Kontrol Et / Güncelle)
            let r10_y = s_top + 337.0 + dn + ao;
            if ly >= r10_y && ly <= r10_y + 26.0 && lx >= wide_x && lx <= wide_x + 132.0 {
                return HitZone::UpdateAction;
            }
        }

        HitZone::CardBody
    }

    fn update_volume_from_x(&mut self, lx: f32) {
        let ratio = ((lx - SLIDER_X1) / (SLIDER_X2 - SLIDER_X1)).clamp(0.0, 1.0);
        if (ratio - self.volume).abs() > 0.005 || self.muted {
            self.volume = ratio;
            if self.muted && ratio > 0.01 {
                self.muted = false;
                let _ = audio::set_master_mute(false);
            }
            let _ = audio::set_master_volume(ratio);
            self.dirty = true;
        }
    }

    fn handle_click(&mut self, zone: HitZone, lx: f32, screen_pt: (i32, i32)) {
        match zone {
            HitZone::Notch => {
                self.collapsed = true;
                self.settings_open = false;
                self.dirty = true;
            }
            HitZone::CollapsedPill => {
                self.collapsed = false;
                self.dirty = true;
            }
            HitZone::Close => {
                // Çarpıya basınca uygulamayı tamamen kapat (Görev Yöneticisi'nde arkada kalmaz)
                self.shared.quit_flag.store(true, Ordering::Release);
            }
            HitZone::Settings => {
                self.settings_open = !self.settings_open;
                if self.settings_open {
                    if let Some(out) = audio::get_default_output_name() {
                        self.output_name = out;
                    }
                    self.denoise_snap = self.shared.denoise.snapshot();
                }
                self.dirty = true;
            }
            HitZone::DenoiseOff | HitZone::DenoiseMedium | HitZone::DenoiseHigh => {
                let target = match zone {
                    HitZone::DenoiseMedium => DenoiseLevel::Medium,
                    HitZone::DenoiseHigh => DenoiseLevel::High,
                    _ => DenoiseLevel::Off,
                };
                self.shared.denoise.request_level(target, self.lang);
                self.denoise_snap = self.shared.denoise.snapshot();
                if let Some(ref msg) = self.denoise_snap.last_toast {
                    self.set_toast(msg.clone());
                } else {
                    self.dirty = true;
                }
            }
            HitZone::CycleAudioOutput => {
                if let Some(next) = audio::cycle_audio_output() {
                    self.output_name = next.name.clone();
                    if let Some(a) = audio::get_audio_state() {
                        self.volume = a.volume;
                        self.muted = a.muted;
                    }
                    self.set_toast(format!(
                        "{}: {}",
                        self.lang.t("Çıkış", "Output"),
                        truncate_chars(&next.name, 22)
                    ));
                } else {
                    self.set_toast(
                        self.lang
                            .t("Başka aktif ses çıkışı yok", "No other audio output")
                            .to_string(),
                    );
                }
            }
            HitZone::AncOn => {
                self.spawn_anc_action(AncMode::Anc);
            }
            HitZone::AncTransparency => {
                self.spawn_anc_action(AncMode::Transparency);
            }
            HitZone::AncOff => {
                self.spawn_anc_action(AncMode::Off);
            }
            HitZone::GlassToggle => {
                self.liquid_glass = !self.liquid_glass;
                self.save_config();
                self.dirty = true;
            }
            HitZone::Speaker => {
                let next = !self.muted;
                if audio::set_master_mute(next) {
                    self.muted = next;
                    self.dirty = true;
                }
            }
            HitZone::Slider => {
                self.dragging_slider = true;
                self.update_volume_from_x(lx);
                unsafe {
                    SetCapture(self.hwnd);
                }
            }
            HitZone::BtnConnect => {
                self.spawn_bt_action(BtAction::Toggle);
            }
            HitZone::CycleHeadset => {
                self.cycle_headset();
            }
            HitZone::BtnMultipoint | HitZone::SinkToggle => {
                self.shared.sink.toggle();
                self.dirty = true;
            }
            HitZone::SinkCycleSource => {
                self.shared.sink.cycle_source();
                self.dirty = true;
            }
            HitZone::BtnHfp => {
                // Gerçek Windows mikrofonunu sustur / aç
                let next = !self.mic_muted;
                if audio::set_mic_mute(next) {
                    self.mic_muted = next;
                    self.shared.denoise.set_mic_muted(next);
                    self.set_toast(
                        if next {
                            self.lang.t("Mikrofon susturuldu", "Microphone muted")
                        } else {
                            self.lang.t("Mikrofon açıldı", "Microphone unmuted")
                        }
                        .to_string(),
                    );
                } else {
                    self.set_toast(
                        self.lang
                            .t("Aktif mikrofon bulunamadı", "No active microphone")
                            .to_string(),
                    );
                }
            }
            HitZone::DesktopOnlyToggle => {
                self.desktop_only = !self.desktop_only;
                self.manual_peek = false;
                self.user_dismissed = false;
                self.save_config();
                self.set_toast(if self.desktop_only {
                    "Tam ekranda otomatik gizlenecek".to_string()
                } else {
                    "Her zaman üstte modu açıldı".to_string()
                });
            }
            HitZone::StartupToggle => {
                let next = !self.startup_enabled;
                if set_startup_enabled(next) {
                    self.startup_enabled = next;
                    self.set_toast(if next {
                        "Windows ile başlatma açıldı".to_string()
                    } else {
                        "Windows ile başlatma kapatıldı".to_string()
                    });
                }
            }
            HitZone::CycleMonitor => {
                self.cycle_monitor();
            }
            HitZone::ProfileA2dp => {
                self.shared.hfp_enabled.store(false, Ordering::Relaxed);
                self.save_config();
                self.spawn_bt_action(BtAction::ApplyHfp(false));
            }
            HitZone::ProfileHfp => {
                self.shared.hfp_enabled.store(true, Ordering::Relaxed);
                self.save_config();
                self.spawn_bt_action(BtAction::ApplyHfp(true));
            }
            HitZone::LangTr => {
                self.lang = Lang::Tr;
                self.save_config();
                self.set_toast("Dil: Türkçe".to_string());
            }
            HitZone::LangEn => {
                self.lang = Lang::En;
                self.save_config();
                self.set_toast("Language: English".to_string());
            }
            HitZone::UpdateAction => match self.update_state {
                UpdateState::Available { .. } => {
                    self.set_toast(
                        self.lang
                            .t("Güncelleme indiriliyor...", "Downloading update...")
                            .to_string(),
                    );
                    self.shared.updater.download_and_install();
                }
                _ => {
                    self.set_toast(
                        self.lang
                            .t("Güncelleme kontrol ediliyor...", "Checking for updates...")
                            .to_string(),
                    );
                    self.shared.updater.check_now();
                }
            },
            HitZone::MediaPrev => {
                self.shared.media.prev_track();
            }
            HitZone::MediaPlayPause => {
                self.shared.media.toggle_play_pause();
            }
            HitZone::MediaNext => {
                self.shared.media.next_track();
            }
            HitZone::CardBody => {
                self.dragging_window = true;
                self.drag_start_screen = screen_pt;
                unsafe {
                    let mut rect = std::mem::zeroed();
                    GetWindowRect(self.hwnd, &mut rect);
                    self.drag_start_win = (rect.left, rect.top);
                    SetCapture(self.hwnd);
                }
            }
            HitZone::None => {}
        }
    }

    fn hover_hint(&self) -> Option<&'static str> {
        let l = self.lang;
        match self.hover {
            HitZone::Notch => Some(l.t("Üst banda küçült", "Collapse to mini pill")),
            HitZone::BtnConnect => {
                if self.bt_status.connected {
                    Some(l.t("Kulaklık bağlantısını kes", "Disconnect headset"))
                } else {
                    Some(l.t("Kulaklığa bağlan (Ctrl+Alt+B)", "Connect headset (Ctrl+Alt+B)"))
                }
            }
            HitZone::BtnMultipoint => {
                if self.sink_snap.active {
                    Some(l.t(
                        "Telefon Sesi (Multipoint) Açık • Kapat",
                        "Phone Audio (Multipoint) On • Stop",
                    ))
                } else {
                    Some(l.t(
                        "Telefon Sesini PC'ye Aktar (Ctrl+Alt+I)",
                        "Stream Phone Audio to PC (Ctrl+Alt+I)",
                    ))
                }
            }
            HitZone::BtnHfp => {
                if self.mic_muted {
                    Some(l.t("Mikrofon Kapalı • Aç", "Mic Muted • Unmute"))
                } else if self.denoise_indicator_active() {
                    Some(l.t("Mikrofon Açık (AI Aktif) • Sustur", "Mic Active (AI On) • Mute"))
                } else {
                    Some(l.t("Mikrofon Açık • Sustur", "Mic Active • Mute"))
                }
            }
            HitZone::Speaker => {
                if self.muted {
                    Some(l.t("Sesi Aç", "Unmute"))
                } else {
                    Some(l.t("Sessize Al", "Mute"))
                }
            }
            HitZone::Settings => Some(l.t("Ayarlar", "Settings")),
            HitZone::Close => Some(l.t("Uygulamadan tamamen çık", "Quit application")),
            HitZone::MediaPrev => Some(l.t("Önceki parça", "Previous track")),
            HitZone::MediaPlayPause => {
                if self.media_snap.is_playing {
                    Some(l.t("Duraklat", "Pause"))
                } else {
                    Some(l.t("Oynat", "Play"))
                }
            }
            HitZone::MediaNext => Some(l.t("Sonraki parça", "Next track")),
            _ => None,
        }
    }

    fn render_and_present(&self) {
        let scale = self.dpi_scale;
        let phys_w = (CANVAS_W * scale).ceil() as u32;
        let phys_h = (CANVAS_H * scale).ceil() as u32;

        let mut pixmap = match Pixmap::new(phys_w, phys_h) {
            Some(p) => p,
            None => return,
        };

        let ts = Transform::from_scale(scale, scale);

        let morph = smoothstep(self.collapse_anim);
        if morph >= 0.995 {
            self.draw_collapsed_pill(&mut pixmap, ts, scale);
        } else if morph <= 0.005 {
            self.draw_expanded_hud(&mut pixmap, ts, scale);
        } else {
            self.draw_morphing_hud(&mut pixmap, ts, morph);
        }

        // Yumuşak açılış/kapanış: donanım hızlandırmalı saydamlık + yukarıdan yumuşak süzülme
        let vis_eased = smoothstep(self.vis_anim);
        let slide_px = ((1.0 - vis_eased) * -14.0 * scale).round() as i32;
        let dst_pt = POINT {
            x: self.base_pos.0,
            y: self.base_pos.1 + slide_px,
        };
        let const_alpha = (vis_eased * 255.0).round().clamp(0.0, 255.0) as u8;
        present_layered_pixmap(self.hwnd, &pixmap, dst_pt, const_alpha);
    }

    /// Geniş panel ile üst mini kapsül arasındaki kesintisiz Dynamic Island biçim geçişi
    fn draw_morphing_hud(&self, pixmap: &mut Pixmap, ts: Transform, t: f32) {
        let glass = self.glass_anim;
        let w = lerp(CARD_W, COLLAPSED_W, t);
        let h = lerp(CARD_BASE_H, COLLAPSED_H, t);
        let x = (CANVAS_W - w) / 2.0;
        let y = lerp(CARD_Y, PAD_TOP, t);
        let r = lerp(CARD_R, COLLAPSED_H / 2.0, t);
        let notch_h = lerp(NOTCH_H, 0.0, (t * 1.8).min(1.0));

        let make_path = |ox: f32, oy: f32| {
            if notch_h > 1.2 {
                build_notched_hud_path(ox, oy, w, h, r, notch_h)
            } else {
                rounded_rect_path(ox, oy, w, h, r)
            }
        };

        for (dy, alpha) in [(3.0, 0.22), (7.0, 0.12)] {
            if let Some(sp) = make_path(x, y + dy) {
                let mut paint = Paint::default();
                paint.set_color_rgba8(0, 0, 0, (alpha * 255.0) as u8);
                paint.anti_alias = true;
                pixmap.fill_path(&sp, &paint, FillRule::Winding, ts, None);
            }
        }

        if let Some(body) = make_path(x, y) {
            let top_a = lerp(245.0, 198.0, glass) as u8;
            let bot_a = lerp(248.0, 220.0, glass) as u8;
            if let Some(shader) = LinearGradient::new(
                Point::from_xy(x, y - notch_h),
                Point::from_xy(x, y + h),
                vec![
                    GradientStop::new(0.0, Color::from_rgba8(32, 36, 46, top_a)),
                    GradientStop::new(1.0, Color::from_rgba8(14, 16, 21, bot_a)),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            ) {
                let mut paint = Paint::default();
                paint.shader = shader;
                paint.anti_alias = true;
                pixmap.fill_path(&body, &paint, FillRule::Winding, ts, None);
            }

            if glass > 0.02 {
                if let Some(mut mask) = Mask::new(pixmap.width(), pixmap.height()) {
                    mask.fill_path(&body, FillRule::Winding, true, ts);
                    if let Some(sheen) = LinearGradient::new(
                        Point::from_xy(x, y - notch_h),
                        Point::from_xy(x, y + h * 0.55),
                        vec![
                            GradientStop::new(
                                0.0,
                                Color::from_rgba8(255, 255, 255, (34.0 * glass) as u8),
                            ),
                            GradientStop::new(1.0, Color::from_rgba8(255, 255, 255, 0)),
                        ],
                        SpreadMode::Pad,
                        Transform::identity(),
                    ) {
                        let mut p = Paint::default();
                        p.shader = sheen;
                        pixmap.fill_path(&body, &p, FillRule::Winding, ts, Some(&mask));
                    }
                }
            }

            stroke_path(
                pixmap,
                &body,
                Color::from_rgba8(255, 255, 255, lerp(30.0, 62.0, glass) as u8),
                1.15,
                ts,
            );
        }

        // Geçiş ortasında zarif canlı durum noktası
        let dot_x = lerp(CARD_X + 120.0, x + 18.0, t);
        let dot_y = y + h * 0.5;
        let dot_col = if self.bt_status.connected {
            Color::from_rgba8(52, 211, 153, 210)
        } else {
            Color::from_rgba8(107, 114, 128, 190)
        };
        fill_circle(pixmap, dot_x, dot_y, 3.4, dot_col, ts);
    }

    fn draw_collapsed_pill(&self, pixmap: &mut Pixmap, ts: Transform, scale: f32) {
        let pw = self.collapsed_pill_w();
        let px = (CANVAS_W - pw) / 2.0;
        let py = PAD_TOP;
        let r = COLLAPSED_H / 2.0;
        let glass = self.glass_anim;

        // Yumuşak gölge
        for (dy, alpha) in [(3.0, 0.24), (7.0, 0.12)] {
            if let Some(p) = rounded_rect_path(px, py + dy, pw, COLLAPSED_H, r) {
                let mut paint = Paint::default();
                paint.set_color_rgba8(0, 0, 0, (alpha * 255.0) as u8);
                paint.anti_alias = true;
                pixmap.fill_path(&p, &paint, FillRule::Winding, ts, None);
            }
        }

        // Ana kapsül gövde
        if let Some(pill) = rounded_rect_path(px, py, pw, COLLAPSED_H, r) {
            let top_a = lerp(244.0, 198.0, glass) as u8;
            let bot_a = lerp(246.0, 214.0, glass) as u8;
            if let Some(shader) = LinearGradient::new(
                Point::from_xy(px, py),
                Point::from_xy(px, py + COLLAPSED_H),
                vec![
                    GradientStop::new(0.0, Color::from_rgba8(30, 34, 44, top_a)),
                    GradientStop::new(1.0, Color::from_rgba8(16, 18, 24, bot_a)),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            ) {
                let mut paint = Paint::default();
                paint.shader = shader;
                paint.anti_alias = true;
                pixmap.fill_path(&pill, &paint, FillRule::Winding, ts, None);
            }

            // Kenar parlaması
            let border_a = if self.hover == HitZone::CollapsedPill {
                72
            } else {
                lerp(30.0, 56.0, glass) as u8
            };
            stroke_path(
                pixmap,
                &pill,
                Color::from_rgba8(255, 255, 255, border_a),
                1.1,
                ts,
            );
        }

        let mid_y = py + COLLAPSED_H / 2.0;
        let vx = px + pw - 18.0;
        let denoise_on = self.denoise_indicator_active();
        let badge_count = (self.mic_muted as usize) + (denoise_on as usize);

        if self.media_snap.has_session {
            // Canlı Equalizer barları (Dynamic Island hissi)
            draw_equalizer_bars(
                pixmap,
                px + 14.0,
                mid_y,
                self.media_snap.is_playing,
                self.eq_phase,
                ts,
            );
            let max_chars = match badge_count {
                0 => 23,
                1 => 21,
                _ => 19,
            };
            let title_lbl = truncate_chars(&self.media_snap.title, max_chars);
            if let Some(font) = self.font_semibold.as_ref().or(self.font_regular.as_ref()) {
                draw_text(
                    pixmap,
                    font,
                    &title_lbl,
                    px + 33.0,
                    py + 24.2,
                    15.4,
                    [241, 245, 249, 255],
                    scale,
                );
            }

            // Mini Oynat / Duraklat butonu
            let pp_cx = self.collapsed_media_play_x(px, pw);
            if self.hover == HitZone::MediaPlayPause {
                fill_circle(pixmap, pp_cx, mid_y, 9.5, Color::from_rgba8(255, 255, 255, 36), ts);
            }
            draw_play_pause_icon(
                pixmap,
                pp_cx,
                mid_y,
                self.media_snap.is_playing,
                Color::from_rgba8(241, 245, 249, 245),
                0.82,
                ts,
            );
        } else {
            // Durum noktası
            let dot_x = px + 18.0;
            let dot_col = if self.bt_status.connected {
                Color::from_rgba8(34, 197, 94, 255)
            } else {
                Color::from_rgba8(107, 114, 128, 255)
            };
            if self.bt_status.connected {
                fill_circle(pixmap, dot_x, mid_y, 6.0, Color::from_rgba8(34, 197, 94, 70), ts);
            }
            fill_circle(pixmap, dot_x, mid_y, 3.4, dot_col, ts);

            // Başlık
            let short_name = truncate_chars(
                &self.bt_status.name,
                match badge_count {
                    0 => 14,
                    1 => 12,
                    _ => 11,
                },
            );
            let label = if let Some(b) = self.bt_status.battery {
                format!("{short_name}  •  %{b}")
            } else if self.sink_snap.active {
                format!("{short_name}  •  {}", self.lang.t("Telefon", "Phone"))
            } else if self.bt_status.connected {
                format!("{short_name}  •  {}", self.lang.t("Bağlı", "Connected"))
            } else {
                short_name
            };
            if let Some(font) = self.font_semibold.as_ref().or(self.font_regular.as_ref()) {
                draw_text(
                    pixmap,
                    font,
                    &label,
                    px + 30.0,
                    py + 24.2,
                    15.4,
                    [241, 245, 249, 255],
                    scale,
                );
            }
        }

        // Sağ göstergeler (mikrofon kapalı & AI gürültü engelleme dalgası birbirinden ayrı!)
        let mut slot_x = vx - 18.0;
        if self.mic_muted {
            fill_circle(pixmap, slot_x, mid_y, 9.2, Color::from_rgba8(239, 68, 68, 42), ts);
            draw_mini_mic_muted_icon(pixmap, slot_x, mid_y, Color::from_rgba8(248, 113, 113, 255), ts);
            slot_x -= 23.0;
        }
        if denoise_on {
            let (halo_col, wave_col) = if self.denoise_snap.level == DenoiseLevel::High {
                (
                    Color::from_rgba8(45, 212, 191, 40),
                    Color::from_rgba8(94, 234, 212, 255),
                )
            } else {
                (
                    Color::from_rgba8(56, 189, 248, 38),
                    Color::from_rgba8(125, 211, 252, 255),
                )
            };
            if let Some(badge) = rounded_rect_path(slot_x - 10.5, mid_y - 8.5, 21.0, 17.0, 8.5) {
                let mut p = Paint::default();
                p.set_color(halo_col);
                p.anti_alias = true;
                pixmap.fill_path(&badge, &p, FillRule::Winding, ts, None);
            }
            draw_mini_denoise_wave_icon(pixmap, slot_x, mid_y, wave_col, ts);
        }

        // Aşağı ok (v)
        let vy = mid_y - 1.5;
        let mut pb = PathBuilder::new();
        pb.move_to(vx - 4.0, vy);
        pb.line_to(vx, vy + 4.0);
        pb.line_to(vx + 4.0, vy);
        if let Some(p) = pb.finish() {
            stroke_path(pixmap, &p, Color::from_rgba8(209, 213, 219, 235), 1.6, ts);
        }
    }

    fn draw_expanded_hud(&self, pixmap: &mut Pixmap, ts: Transform, scale: f32) {
        let card_h = CARD_BASE_H
            + self.media_extra_h()
            + (SETTINGS_EXTRA_H + self.anc_offset()) * self.settings_anim;
        let glass = self.glass_anim;

        // 1. Yumuşak dış gölge katmanları
        for (dy, alpha) in [(3.0, 0.24), (7.0, 0.14), (11.0, 0.07)] {
            if let Some(shadow_path) =
                build_notched_hud_path(CARD_X, CARD_Y + dy, CARD_W, card_h, CARD_R, NOTCH_H)
            {
                let mut paint = Paint::default();
                paint.set_color_rgba8(0, 0, 0, (alpha * 255.0) as u8);
                paint.anti_alias = true;
                pixmap.fill_path(&shadow_path, &paint, FillRule::Winding, ts, None);
            }
        }

        // 2. Birleşik çentikli cam gövde
        let hud_path = match build_notched_hud_path(CARD_X, CARD_Y, CARD_W, card_h, CARD_R, NOTCH_H)
        {
            Some(p) => p,
            None => return,
        };

        // Gövde dolgusu (Liquid Glass vs Mat Koyu)
        let top_a = lerp(246.0, 198.0, glass) as u8;
        let mid_a = lerp(246.0, 212.0, glass) as u8;
        let bot_a = lerp(248.0, 224.0, glass) as u8;
        if let Some(shader) = LinearGradient::new(
            Point::from_xy(CARD_X, CARD_Y - NOTCH_H),
            Point::from_xy(CARD_X, CARD_Y + card_h),
            vec![
                GradientStop::new(0.0, Color::from_rgba8(32, 36, 46, top_a)),
                GradientStop::new(0.35, Color::from_rgba8(21, 24, 31, mid_a)),
                GradientStop::new(1.0, Color::from_rgba8(14, 16, 21, bot_a)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            let mut paint = Paint::default();
            paint.shader = shader;
            paint.anti_alias = true;
            pixmap.fill_path(&hud_path, &paint, FillRule::Winding, ts, None);
        }

        // Liquid Glass üst yansıma parlaklığı ve mavi kırılma ışıltısı
        if glass > 0.02 {
            let mut clip_mask = Mask::new(pixmap.width(), pixmap.height());
            if let Some(ref mut mask) = clip_mask {
                mask.fill_path(&hud_path, FillRule::Winding, true, ts);

                // Üst cam parlaması
                if let Some(sheen) = LinearGradient::new(
                    Point::from_xy(CARD_X, CARD_Y - NOTCH_H),
                    Point::from_xy(CARD_X, CARD_Y + 54.0),
                    vec![
                        GradientStop::new(
                            0.0,
                            Color::from_rgba8(255, 255, 255, (36.0 * glass) as u8),
                        ),
                        GradientStop::new(
                            0.45,
                            Color::from_rgba8(255, 255, 255, (10.0 * glass) as u8),
                        ),
                        GradientStop::new(1.0, Color::from_rgba8(255, 255, 255, 0)),
                    ],
                    SpreadMode::Pad,
                    Transform::identity(),
                ) {
                    let mut paint = Paint::default();
                    paint.shader = sheen;
                    pixmap.fill_path(&hud_path, &paint, FillRule::Winding, ts, Some(mask));
                }

                // Liquid Glass ses kaydırıcı & buton arkası hafif mavi cam parıltısı
                if let Some(glow) = RadialGradient::new(
                    Point::from_xy(CARD_X + 360.0, CARD_Y + 52.0),
                    Point::from_xy(CARD_X + 360.0, CARD_Y + 52.0),
                    105.0,
                    vec![
                        GradientStop::new(
                            0.0,
                            Color::from_rgba8(59, 130, 246, (34.0 * glass) as u8),
                        ),
                        GradientStop::new(1.0, Color::from_rgba8(59, 130, 246, 0)),
                    ],
                    SpreadMode::Pad,
                    Transform::identity(),
                ) {
                    let mut paint = Paint::default();
                    paint.shader = glow;
                    pixmap.fill_path(&hud_path, &paint, FillRule::Winding, ts, Some(mask));
                }
            }
        }

        // Dış cam kenarlık (üstte daha parlak, altta zarif)
        if let Some(border_grad) = LinearGradient::new(
            Point::from_xy(CARD_X, CARD_Y - NOTCH_H),
            Point::from_xy(CARD_X, CARD_Y + card_h),
            vec![
                GradientStop::new(
                    0.0,
                    Color::from_rgba8(255, 255, 255, lerp(34.0, 74.0, glass) as u8),
                ),
                GradientStop::new(
                    0.35,
                    Color::from_rgba8(255, 255, 255, lerp(24.0, 42.0, glass) as u8),
                ),
                GradientStop::new(
                    1.0,
                    Color::from_rgba8(255, 255, 255, lerp(18.0, 26.0, glass) as u8),
                ),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            let mut paint = Paint::default();
            paint.shader = border_grad;
            paint.anti_alias = true;
            let mut stroke = Stroke::default();
            stroke.width = 1.15;
            pixmap.stroke_path(&hud_path, &paint, &stroke, ts, None);
        }

        // 3. Üst çentik oku (^)
        let cx = CARD_X + CARD_W / 2.0;
        let chev_y = CARD_Y - 5.5;
        let chev_col = if self.hover == HitZone::Notch {
            Color::from_rgba8(255, 255, 255, 255)
        } else {
            Color::from_rgba8(180, 188, 200, 215)
        };
        let mut pb = PathBuilder::new();
        pb.move_to(cx - 4.2, chev_y + 2.0);
        pb.line_to(cx, chev_y - 2.2);
        pb.line_to(cx + 4.2, chev_y + 2.0);
        if let Some(p) = pb.finish() {
            stroke_path(pixmap, &p, chev_col, 1.6, ts);
        }

        // 4. Dikey ayırıcı çizgiler
        for dx in [CARD_X + 304.0, CARD_X + 502.0] {
            let mut lpb = PathBuilder::new();
            lpb.move_to(dx, CARD_Y + 18.0);
            lpb.line_to(dx, CARD_Y + CARD_BASE_H - 18.0);
            if let Some(lp) = lpb.finish() {
                stroke_path(
                    pixmap,
                    &lp,
                    Color::from_rgba8(255, 255, 255, lerp(18.0, 26.0, glass) as u8),
                    1.0,
                    ts,
                );
            }
        }

        // ====================================================================
        // SOL BÖLÜM: KULAKLIK GÖRSELİ, İSİM, DURUM VE PİL
        // ====================================================================
        let img_x = CARD_X + 18.0;
        let img_y = CARD_Y + 19.0;
        let img_size = 70.0;
        let img_r = 16.0;

        if let Some(card_p) = rounded_rect_path(img_x, img_y, img_size, img_size, img_r) {
            let kind = detect_headset_visual_kind(&self.bt_status.name);
            draw_headset_avatar(
                pixmap,
                &card_p,
                img_x,
                img_y,
                img_size,
                kind,
                self.buds_img.as_ref(),
                self.bt_status.connected,
                ts,
                scale,
            );
            stroke_path(
                pixmap,
                &card_p,
                Color::from_rgba8(255, 255, 255, 58),
                1.0,
                ts,
            );
        }

        // Cihaz adı + canlı yeşil durum noktası
        let text_x = CARD_X + 100.0;
        let title_owned = if self.bt_status.name.is_empty() {
            "Bluetooth Kulaklık".to_string()
        } else {
            truncate_chars(&self.bt_status.name, 20)
        };
        let title_str = title_owned.as_str();
        let title_font = self.font_semibold.as_ref().or(self.font_regular.as_ref());
        let reg_font = self.font_regular.as_ref().or(self.font_semibold.as_ref());

        let mut dot_x = text_x + 168.0;
        if let Some(f) = title_font {
            let tw = measure_text_width(f, title_str, 18.0);
            dot_x = (text_x + tw + 9.0).min(CARD_X + 294.0);
            draw_text(
                pixmap,
                f,
                title_str,
                text_x,
                CARD_Y + 38.0,
                18.0,
                [248, 250, 252, 255],
                scale,
            );
        }

        let dot_y = CARD_Y + 33.0;
        if self.busy_label.is_some() {
            fill_circle(pixmap, dot_x, dot_y, 6.0, Color::from_rgba8(245, 158, 11, 70), ts);
            fill_circle(pixmap, dot_x, dot_y, 3.5, Color::from_rgba8(251, 191, 36, 255), ts);
        } else if self.bt_status.connected {
            fill_circle(pixmap, dot_x, dot_y, 6.2, Color::from_rgba8(34, 197, 94, 72), ts);
            fill_circle(pixmap, dot_x, dot_y, 3.5, Color::from_rgba8(52, 211, 153, 255), ts);
        } else {
            fill_circle(pixmap, dot_x, dot_y, 3.5, Color::from_rgba8(107, 114, 128, 220), ts);
        }

        // Alt başlık (Bağlı / Sanal Multipoint / Hover ipucu / Toast)
        let l = self.lang;
        let (subtitle, sub_color) = if let Some(ref busy) = self.busy_label {
            (busy.as_str(), [251, 191, 36, 255])
        } else if self.sink_snap.busy {
            (l.t("Telefon sesi bağlanıyor...", "Connecting phone audio..."), [251, 191, 36, 255])
        } else if let Some((ref t, _)) = self.toast {
            (t.as_str(), [110, 231, 183, 255])
        } else if let Some(hint) = self.hover_hint() {
            (hint, [147, 197, 253, 255])
        } else if !self.bt_status.found {
            (l.t("Eşli kulaklık yok", "No paired headset"), [248, 113, 113, 255])
        } else if self.bt_status.connected && self.sink_snap.active {
            (l.t("Bağlı • Telefon Sesi Açık", "Connected • Phone Audio On"), [110, 231, 183, 255])
        } else if self.bt_status.connected {
            (l.t("Bağlı", "Connected"), [156, 163, 175, 255])
        } else if self.sink_snap.active {
            (l.t("Telefon Sesi PC'de Açık", "Phone Audio Active"), [110, 231, 183, 255])
        } else {
            (l.t("Bağlı Değil", "Disconnected"), [156, 163, 175, 255])
        };

        if let Some(f) = reg_font {
            draw_text(
                pixmap,
                f,
                subtitle,
                text_x,
                CARD_Y + 59.0,
                15.0,
                sub_color,
                scale,
            );
        }

        // Sol / Sağ / Kutu (L / R / K) şarj satırı (bağlı olmayan kulaklıkta başka cihazın BLE pilini gösterme)
        let bat_y = CARD_Y + 76.0;
        if self.bt_status.connected {
            let l_pct = self.detailed_bat.left.or(self.detailed_bat.single);
            let r_pct = self.detailed_bat.right.or(self.detailed_bat.single);
            let c_pct = self.detailed_bat.case_bat;

            draw_mini_battery_slot(
                pixmap,
                reg_font,
                title_font,
                text_x,
                bat_y,
                "L",
                l_pct,
                self.detailed_bat.left_charging,
                ts,
                scale,
            );
            draw_mini_battery_slot(
                pixmap,
                reg_font,
                title_font,
                text_x + 65.0,
                bat_y,
                "R",
                r_pct,
                self.detailed_bat.right_charging,
                ts,
                scale,
            );
            draw_mini_battery_slot(
                pixmap,
                reg_font,
                title_font,
                text_x + 130.0,
                bat_y,
                l.t("K", "C"),
                c_pct,
                self.detailed_bat.case_charging,
                ts,
                scale,
            );
        } else if let Some(f) = reg_font {
            draw_text(
                pixmap,
                f,
                l.t("Ctrl+Alt+B ile bağlan", "Ctrl+Alt+B to connect"),
                text_x,
                bat_y + 11.0,
                14.0,
                [120, 128, 142, 255],
                scale,
            );
        }

        // ====================================================================
        // ORTA BÖLÜM: SES KAYDIRICISI VE 3 YUVARLAK KONTROL BUTONU
        // ====================================================================
        let spk_col = if self.muted {
            Color::from_rgba8(248, 113, 113, 240)
        } else if self.hover == HitZone::Speaker {
            Color::from_rgba8(255, 255, 255, 255)
        } else {
            Color::from_rgba8(226, 232, 240, 235)
        };
        draw_speaker_icon(pixmap, SPEAKER_CX, SPEAKER_CY, self.muted, spk_col, ts);

        // Ses kaydırıcı kanalı
        let track_h = 5.0;
        let track_w = SLIDER_X2 - SLIDER_X1;
        let track_y = SLIDER_Y - track_h / 2.0;
        if let Some(bg_track) = rounded_rect_path(SLIDER_X1, track_y, track_w, track_h, 2.5) {
            let mut p = Paint::default();
            p.set_color_rgba8(255, 255, 255, 38);
            p.anti_alias = true;
            pixmap.fill_path(&bg_track, &p, FillRule::Winding, ts, None);
        }

        let effective_vol = if self.muted { 0.0 } else { self.volume };
        let fill_w = (track_w * effective_vol).max(0.0);
        if fill_w > 1.0 {
            if let Some(fg_track) = rounded_rect_path(SLIDER_X1, track_y, fill_w, track_h, 2.5) {
                if let Some(grad) = LinearGradient::new(
                    Point::from_xy(SLIDER_X1, SLIDER_Y),
                    Point::from_xy(SLIDER_X2, SLIDER_Y),
                    vec![
                        GradientStop::new(0.0, Color::from_rgba8(37, 99, 235, 255)),
                        GradientStop::new(1.0, Color::from_rgba8(96, 165, 250, 255)),
                    ],
                    SpreadMode::Pad,
                    Transform::identity(),
                ) {
                    let mut p = Paint::default();
                    p.shader = grad;
                    p.anti_alias = true;
                    pixmap.fill_path(&fg_track, &p, FillRule::Winding, ts, None);
                }
            }
        }

        // Kaydırıcı beyaz topuzu
        let knob_x = SLIDER_X1 + track_w * effective_vol;
        let knob_r = if self.dragging_slider || self.hover == HitZone::Slider {
            7.6
        } else {
            6.8
        };
        fill_circle(pixmap, knob_x, SLIDER_Y + 1.2, knob_r + 1.0, Color::from_rgba8(0, 0, 0, 75), ts);
        fill_circle(pixmap, knob_x, SLIDER_Y, knob_r, Color::from_rgba8(255, 255, 255, 255), ts);

        // Yüzde metni (%70)
        if let Some(f) = reg_font {
            let vol_pct = (self.volume * 100.0).round() as u32;
            let vol_txt = if self.muted {
                self.lang.t("Sessiz", "Muted").to_string()
            } else {
                format!("%{vol_pct}")
            };
            draw_text(
                pixmap,
                f,
                &vol_txt,
                SLIDER_X2 + 10.0,
                SLIDER_Y + 5.2,
                15.0,
                [209, 213, 219, 245],
                scale,
            );
        }

        // 3 Yuvarlak Cam Buton
        // Buton 1: Bluetooth Bağlan / Kes
        draw_round_button(
            pixmap,
            BTN1_CX,
            BTNS_CY,
            BTN_R,
            self.bt_status.connected,
            self.hover == HitZone::BtnConnect,
            ButtonAccent::Blue,
            ts,
        );
        draw_bluetooth_icon(
            pixmap,
            BTN1_CX,
            BTNS_CY,
            if self.bt_status.connected {
                Color::from_rgba8(147, 197, 253, 255)
            } else {
                Color::from_rgba8(209, 213, 219, 230)
            },
            ts,
        );

        // Buton 2: Sanal Multipoint (iPhone Sesi -> PC -> Kulaklık)
        draw_round_button(
            pixmap,
            BTN2_CX,
            BTNS_CY,
            BTN_R,
            self.sink_snap.active,
            self.hover == HitZone::BtnMultipoint,
            ButtonAccent::Green,
            ts,
        );
        draw_phone_audio_icon(
            pixmap,
            BTN2_CX,
            BTNS_CY,
            self.sink_snap.active,
            if self.sink_snap.active {
                Color::from_rgba8(110, 231, 183, 255)
            } else if self.sink_snap.busy {
                Color::from_rgba8(251, 191, 36, 240)
            } else {
                Color::from_rgba8(226, 232, 240, 235)
            },
            ts,
        );

        // Buton 3: Gerçek Sistem Mikrofonu Sustur / Aç
        draw_round_button(
            pixmap,
            BTN3_CX,
            BTNS_CY,
            BTN_R,
            self.mic_muted,
            self.hover == HitZone::BtnHfp,
            ButtonAccent::Red,
            ts,
        );
        draw_mic_icon(
            pixmap,
            BTN3_CX,
            BTNS_CY,
            self.mic_muted,
            if self.mic_muted {
                Color::from_rgba8(252, 165, 165, 255)
            } else if self.denoise_indicator_active() {
                Color::from_rgba8(125, 211, 252, 255)
            } else {
                Color::from_rgba8(226, 232, 240, 235)
            },
            ts,
        );
        // AI gürültü engelleme aktifken ve mikrofon açıkken zarif turkuaz durum noktası
        if self.denoise_indicator_active() && !self.mic_muted {
            fill_circle(
                pixmap,
                BTN3_CX + 11.5,
                BTNS_CY - 11.5,
                3.4,
                Color::from_rgba8(56, 189, 248, 255),
                ts,
            );
        }

        // ====================================================================
        // SAĞ BÖLÜM: KAPAT (X — TAM ÇIKIŞ) VE AYARLAR (DİŞLİ)
        // ====================================================================
        if self.hover == HitZone::Close {
            fill_circle(
                pixmap,
                CLOSE_CX,
                CLOSE_CY,
                12.5,
                Color::from_rgba8(239, 68, 68, 72),
                ts,
            );
        }
        let x_col = if self.hover == HitZone::Close {
            Color::from_rgba8(254, 202, 202, 255)
        } else {
            Color::from_rgba8(168, 176, 188, 220)
        };
        let mut xpb = PathBuilder::new();
        xpb.move_to(CLOSE_CX - 4.2, CLOSE_CY - 4.2);
        xpb.line_to(CLOSE_CX + 4.2, CLOSE_CY + 4.2);
        xpb.move_to(CLOSE_CX + 4.2, CLOSE_CY - 4.2);
        xpb.line_to(CLOSE_CX - 4.2, CLOSE_CY + 4.2);
        if let Some(xp) = xpb.finish() {
            stroke_path(pixmap, &xp, x_col, 1.55, ts);
        }

        // Ayarlar (Dişli) dairesel butonu
        draw_round_button(
            pixmap,
            GEAR_CX,
            GEAR_CY,
            GEAR_R,
            self.settings_open,
            self.hover == HitZone::Settings,
            ButtonAccent::Blue,
            ts,
        );
        draw_gear_icon(
            pixmap,
            GEAR_CX,
            GEAR_CY,
            if self.settings_open {
                Color::from_rgba8(147, 197, 253, 255)
            } else {
                Color::from_rgba8(209, 213, 219, 235)
            },
            ts,
        );
        // Yeni sürüm varsa dişli simgesinde zarif yeşil bildirim noktası
        if matches!(self.update_state, UpdateState::Available { .. }) {
            fill_circle(
                pixmap,
                GEAR_CX + 10.5,
                GEAR_CY - 10.5,
                3.6,
                Color::from_rgba8(52, 211, 153, 255),
                ts,
            );
        }

        // ====================================================================
        // CANLI MEDYA ŞERİDİ (Spotify / YouTube / Chrome — SMTC)
        // ====================================================================
        if self.media_bar_anim > 0.25 {
            self.draw_media_strip(pixmap, ts, scale, self.media_bar_anim);
        }

        // ====================================================================
        // AÇILIR AYARLAR PANELİ (settings_anim > 0.05)
        // ====================================================================
        if self.settings_anim > 0.15 {
            self.draw_settings_drawer(pixmap, ts, scale, self.settings_anim);
        }
    }

    fn draw_media_strip(&self, pixmap: &mut Pixmap, ts: Transform, scale: f32, alpha_f: f32) {
        let m_top = CARD_Y + CARD_BASE_H;
        let m_cy = m_top + MEDIA_STRIP_H / 2.0;
        let a_u8 = (alpha_f.clamp(0.0, 1.0) * 255.0) as u8;

        // İnce yatay ayırıcı
        let mut lpb = PathBuilder::new();
        lpb.move_to(CARD_X + 20.0, m_top + 1.0);
        lpb.line_to(CARD_X + CARD_W - 20.0, m_top + 1.0);
        if let Some(lp) = lpb.finish() {
            stroke_path(
                pixmap,
                &lp,
                Color::from_rgba8(255, 255, 255, (20.0 * alpha_f) as u8),
                1.0,
                ts,
            );
        }

        // Sol: Canlı equalizer barları + Parça Adı & Sanatçı
        draw_equalizer_bars(
            pixmap,
            CARD_X + 22.0,
            m_cy,
            self.media_snap.is_playing,
            self.eq_phase,
            ts,
        );

        let semi = self.font_semibold.as_ref().or(self.font_regular.as_ref());
        let reg = self.font_regular.as_ref().or(self.font_semibold.as_ref());
        let title = truncate_chars(&self.media_snap.title, 26);
        let mut tx = CARD_X + 42.0;
        if let Some(f) = semi {
            draw_text(
                pixmap,
                f,
                &title,
                tx,
                m_cy + 5.2,
                15.2,
                [241, 245, 249, a_u8],
                scale,
            );
            tx += measure_text_width(f, &title, 15.2) + 8.0;
        }
        if !self.media_snap.artist.is_empty() && tx < CARD_X + CARD_W - 145.0 {
            let max_artist = ((CARD_X + CARD_W - 132.0 - tx) / 7.8).max(6.0) as usize;
            let artist = format!("•  {}", truncate_chars(&self.media_snap.artist, max_artist));
            if let Some(f) = reg {
                draw_text(
                    pixmap,
                    f,
                    &artist,
                    tx,
                    m_cy + 5.2,
                    14.0,
                    [148, 163, 184, a_u8],
                    scale,
                );
            }
        }

        // Sağ: Önceki / Oynat-Duraklat / Sonraki butonları
        let prev_cx = CARD_X + CARD_W - 92.0;
        let play_cx = CARD_X + CARD_W - 60.0;
        let next_cx = CARD_X + CARD_W - 28.0;

        if self.hover == HitZone::MediaPrev {
            fill_circle(pixmap, prev_cx, m_cy, 12.0, Color::from_rgba8(255, 255, 255, 32), ts);
        }
        draw_skip_icon(pixmap, prev_cx, m_cy, false, Color::from_rgba8(226, 232, 240, a_u8), ts);

        let pp_fill = if self.hover == HitZone::MediaPlayPause {
            Color::from_rgba8(52, 211, 153, 82)
        } else if self.media_snap.is_playing {
            Color::from_rgba8(52, 211, 153, 48)
        } else {
            Color::from_rgba8(255, 255, 255, 26)
        };
        fill_circle(pixmap, play_cx, m_cy, 13.0, pp_fill, ts);
        draw_play_pause_icon(
            pixmap,
            play_cx,
            m_cy,
            self.media_snap.is_playing,
            Color::from_rgba8(248, 250, 252, a_u8),
            1.0,
            ts,
        );

        if self.hover == HitZone::MediaNext {
            fill_circle(pixmap, next_cx, m_cy, 12.0, Color::from_rgba8(255, 255, 255, 32), ts);
        }
        draw_skip_icon(pixmap, next_cx, m_cy, true, Color::from_rgba8(226, 232, 240, a_u8), ts);
    }

    fn draw_settings_drawer(
        &self,
        pixmap: &mut Pixmap,
        ts: Transform,
        scale: f32,
        alpha_f: f32,
    ) {
        let s_top = CARD_Y + CARD_BASE_H + self.media_extra_h();
        let a_u8 = (alpha_f.clamp(0.0, 1.0) * 255.0) as u8;

        // Yatay ince ayırıcı
        let mut lpb = PathBuilder::new();
        lpb.move_to(CARD_X + 20.0, s_top + 1.0);
        lpb.line_to(CARD_X + CARD_W - 20.0, s_top + 1.0);
        if let Some(lp) = lpb.finish() {
            stroke_path(
                pixmap,
                &lp,
                Color::from_rgba8(255, 255, 255, (24.0 * alpha_f) as u8),
                1.0,
                ts,
            );
        }

        if alpha_f < 0.45 {
            return;
        }

        let reg = self.font_regular.as_ref().or(self.font_semibold.as_ref());
        let semi = self.font_semibold.as_ref().or(self.font_regular.as_ref());
        let l = self.lang;

        let toggle_x = CARD_X + CARD_W - 22.0 - 46.0;
        let btn_r_x = CARD_X + CARD_W - 22.0 - 100.0;
        let btn_l_x = btn_r_x - 106.0;
        let wide_x = btn_r_x - 32.0; // 132 px geniş tek buton

        // Satır 1: Kulaklık
        let hs_label = format!(
            "{}:  {}",
            l.t("Kulaklık", "Headset"),
            truncate_chars(&self.bt_status.name, 22)
        );
        if let Some(f) = semi {
            draw_text(pixmap, f, &hs_label, CARD_X + 22.0, s_top + 31.0, 15.2, [235, 240, 248, a_u8], scale);
        }
        draw_pill_button(
            pixmap,
            reg,
            wide_x,
            s_top + 13.0,
            132.0,
            26.0,
            l.t("Kulaklık Değiş", "Switch Headset"),
            false,
            self.hover == HitZone::CycleHeadset,
            ts,
            scale,
        );

        // Satır 2: Telefon Sesi (Sanal Multipoint)
        let sink_label = format!(
            "{}:  {}",
            l.t("Telefon", "Phone"),
            truncate_chars(&self.sink_snap.selected_name(), 18)
        );
        if let Some(f) = semi {
            draw_text(
                pixmap,
                f,
                &sink_label,
                CARD_X + 22.0,
                s_top + 67.0,
                15.2,
                if self.sink_snap.active {
                    [110, 231, 183, a_u8]
                } else {
                    [235, 240, 248, a_u8]
                },
                scale,
            );
        }
        draw_pill_button(
            pixmap,
            reg,
            btn_l_x,
            s_top + 49.0,
            100.0,
            26.0,
            l.t("Telefon Değiş", "Switch Phone"),
            false,
            self.hover == HitZone::SinkCycleSource,
            ts,
            scale,
        );
        draw_pill_button(
            pixmap,
            reg,
            btn_r_x,
            s_top + 49.0,
            100.0,
            26.0,
            if self.sink_snap.active {
                l.t("Aktif (Kapat)", "Active (Stop)")
            } else if self.sink_snap.busy {
                l.t("Bağlanıyor...", "Connecting...")
            } else {
                l.t("Sesi Başlat", "Start Audio")
            },
            self.sink_snap.active,
            self.hover == HitZone::SinkToggle,
            ts,
            scale,
        );

        // Satır 3: Hızlı Ses Çıkışı Değiştirici (Kulaklık <-> Hoparlör)
        let out_disp = if self.output_name.is_empty() {
            l.t("Varsayılan", "Default").to_string()
        } else {
            truncate_chars(&self.output_name, 26)
        };
        if let Some(f) = semi {
            draw_text(
                pixmap,
                f,
                &format!("{}: {out_disp}", l.t("Ses Çıkışı", "Output")),
                CARD_X + 22.0,
                s_top + 103.0,
                15.2,
                [235, 240, 248, a_u8],
                scale,
            );
        }
        draw_pill_button(
            pixmap,
            reg,
            wide_x,
            s_top + 85.0,
            132.0,
            26.0,
            l.t("Çıkış Değiş", "Switch Output"),
            false,
            self.hover == HitZone::CycleAudioOutput,
            ts,
            scale,
        );

        // Satır 3b: AI Mikrofon Gürültü Engelleme (Yok | Orta | Yüksek)
        let dn_active = self.denoise_indicator_active();
        let (dn_lbl, dn_col) = if let Some(ref st) = self.denoise_snap.install_status {
            (truncate_chars(st, 30), [251, 191, 36, a_u8])
        } else if dn_active {
            (
                l.t("Gürültü Engelleme", "Noise Suppression").to_string(),
                [125, 211, 252, a_u8],
            )
        } else {
            (
                l.t("Gürültü Engelleme", "Noise Suppression").to_string(),
                [235, 240, 248, a_u8],
            )
        };
        if let Some(f) = semi {
            draw_text(
                pixmap,
                f,
                &dn_lbl,
                CARD_X + 22.0,
                s_top + 139.0,
                if self.denoise_snap.installing { 13.8 } else { 15.2 },
                dn_col,
                scale,
            );
        }
        draw_pill_button(
            pixmap,
            reg,
            btn_l_x,
            s_top + 121.0,
            65.0,
            26.0,
            l.t("Yok", "Off"),
            self.denoise_snap.level == DenoiseLevel::Off,
            self.hover == HitZone::DenoiseOff,
            ts,
            scale,
        );
        draw_pill_button(
            pixmap,
            reg,
            btn_l_x + 70.5,
            s_top + 121.0,
            65.0,
            26.0,
            l.t("Orta", "Med"),
            self.denoise_snap.level == DenoiseLevel::Medium,
            self.hover == HitZone::DenoiseMedium,
            ts,
            scale,
        );
        draw_pill_button(
            pixmap,
            reg,
            btn_l_x + 141.0,
            s_top + 121.0,
            65.0,
            26.0,
            l.t("Yüksek", "High"),
            self.denoise_snap.level == DenoiseLevel::High,
            self.hover == HitZone::DenoiseHigh,
            ts,
            scale,
        );

        // İsteğe bağlı Satır: ANC / Şeffaf Mod (yalnızca destekleyen modellerde görünür!)
        let dn = DENOISE_EXTRA_H;
        let ao = self.anc_offset();
        if self.anc_supported() {
            if let Some(f) = semi {
                draw_text(
                    pixmap,
                    f,
                    l.t("Gürültü Kontrolü", "Noise Control"),
                    CARD_X + 22.0,
                    s_top + 139.0 + dn,
                    15.2,
                    [235, 240, 248, a_u8],
                    scale,
                );
            }
            draw_pill_button(
                pixmap,
                reg,
                btn_l_x,
                s_top + 121.0 + dn,
                65.0,
                26.0,
                "ANC",
                self.anc_mode == AncMode::Anc,
                self.hover == HitZone::AncOn,
                ts,
                scale,
            );
            draw_pill_button(
                pixmap,
                reg,
                btn_l_x + 70.5,
                s_top + 121.0 + dn,
                65.0,
                26.0,
                l.t("Şeffaf", "Aware"),
                self.anc_mode == AncMode::Transparency,
                self.hover == HitZone::AncTransparency,
                ts,
                scale,
            );
            draw_pill_button(
                pixmap,
                reg,
                btn_l_x + 141.0,
                s_top + 121.0 + dn,
                65.0,
                26.0,
                l.t("Kapalı", "Off"),
                self.anc_mode == AncMode::Off,
                self.hover == HitZone::AncOff,
                ts,
                scale,
            );
        }

        // Satır 4: Liquid Glass (Ayarlar içine taşındı)
        draw_sparkle_icon(
            pixmap,
            CARD_X + 28.0,
            s_top + 134.0 + dn + ao,
            if self.liquid_glass {
                Color::from_rgba8(224, 242, 254, a_u8)
            } else {
                Color::from_rgba8(156, 163, 175, a_u8)
            },
            ts,
        );
        if let Some(f) = semi {
            draw_text(
                pixmap,
                f,
                "Liquid Glass",
                CARD_X + 42.0,
                s_top + 139.0 + dn + ao,
                15.2,
                [235, 240, 248, a_u8],
                scale,
            );
        }
        draw_ios_toggle(
            pixmap,
            toggle_x,
            s_top + 121.0 + dn + ao,
            46.0,
            26.0,
            self.glass_anim,
            self.hover == HitZone::GlassToggle,
            ts,
        );

        // Satır 5: Tam Ekranda Otomatik Gizle
        if let Some(f) = semi {
            draw_text(
                pixmap,
                f,
                l.t("Tam Ekranda Otomatik Gizle", "Auto-Hide in Fullscreen"),
                CARD_X + 22.0,
                s_top + 175.0 + dn + ao,
                15.2,
                [235, 240, 248, a_u8],
                scale,
            );
        }
        draw_ios_toggle(
            pixmap,
            toggle_x,
            s_top + 157.0 + dn + ao,
            46.0,
            26.0,
            self.desktop_only_anim,
            self.hover == HitZone::DesktopOnlyToggle,
            ts,
        );

        // Satır 6: Windows ile Başlat
        if let Some(f) = semi {
            draw_text(
                pixmap,
                f,
                l.t("Windows ile Başlat", "Start with Windows"),
                CARD_X + 22.0,
                s_top + 211.0 + dn + ao,
                15.2,
                [235, 240, 248, a_u8],
                scale,
            );
        }
        draw_ios_toggle(
            pixmap,
            toggle_x,
            s_top + 193.0 + dn + ao,
            46.0,
            26.0,
            self.startup_anim,
            self.hover == HitZone::StartupToggle,
            ts,
        );

        // Satır 7: Çoklu Monitör
        if let Some(f) = semi {
            draw_text(
                pixmap,
                f,
                l.t("Monitör", "Display"),
                CARD_X + 22.0,
                s_top + 247.0 + dn + ao,
                15.2,
                [235, 240, 248, a_u8],
                scale,
            );
        }
        let mon_label = if self.monitor_index == 0 {
            format!("{} 1 ({})", l.t("Monitör", "Display"), l.t("Ana", "Primary"))
        } else {
            format!("{} {}", l.t("Monitör", "Display"), self.monitor_index + 1)
        };
        draw_pill_button(
            pixmap,
            reg,
            wide_x,
            s_top + 229.0 + dn + ao,
            132.0,
            26.0,
            &mon_label,
            self.monitor_count > 1,
            self.hover == HitZone::CycleMonitor,
            ts,
            scale,
        );

        // Satır 8: Bağlantı Ses Profili (Müzik Modu | Arama Modu)
        if let Some(f) = semi {
            draw_text(
                pixmap,
                f,
                l.t("Ses Profili", "Audio Profile"),
                CARD_X + 22.0,
                s_top + 283.0 + dn + ao,
                15.2,
                [235, 240, 248, a_u8],
                scale,
            );
        }
        let hfp_on = self.shared.hfp_enabled.load(Ordering::Relaxed);
        draw_pill_button(
            pixmap,
            reg,
            btn_l_x,
            s_top + 265.0 + dn + ao,
            100.0,
            26.0,
            l.t("Müzik Modu", "Music Mode"),
            !hfp_on,
            self.hover == HitZone::ProfileA2dp,
            ts,
            scale,
        );
        draw_pill_button(
            pixmap,
            reg,
            btn_r_x,
            s_top + 265.0 + dn + ao,
            100.0,
            26.0,
            l.t("Arama Modu", "Call Mode"),
            hfp_on,
            self.hover == HitZone::ProfileHfp,
            ts,
            scale,
        );

        // Satır 9: Dil / Language
        if let Some(f) = semi {
            draw_text(
                pixmap,
                f,
                l.t("Dil / Language", "Language / Dil"),
                CARD_X + 22.0,
                s_top + 319.0 + dn + ao,
                15.2,
                [235, 240, 248, a_u8],
                scale,
            );
        }
        draw_pill_button(
            pixmap,
            reg,
            btn_l_x,
            s_top + 301.0 + dn + ao,
            100.0,
            26.0,
            "Türkçe",
            self.lang == Lang::Tr,
            self.hover == HitZone::LangTr,
            ts,
            scale,
        );
        draw_pill_button(
            pixmap,
            reg,
            btn_r_x,
            s_top + 301.0 + dn + ao,
            100.0,
            26.0,
            "English",
            self.lang == Lang::En,
            self.hover == HitZone::LangEn,
            ts,
            scale,
        );

        // Satır 10: Otomatik Güncelleme
        let upd_label = format!("{} (v{})", l.t("Güncelleme", "Updates"), APP_VERSION);
        if let Some(f) = semi {
            draw_text(
                pixmap,
                f,
                &upd_label,
                CARD_X + 22.0,
                s_top + 355.0 + dn + ao,
                15.2,
                [235, 240, 248, a_u8],
                scale,
            );
        }
        let (upd_btn_txt, upd_active) = match &self.update_state {
            UpdateState::Checking => (l.t("Kontrol ediliyor...", "Checking...").to_string(), false),
            UpdateState::Downloading => (l.t("İndiriliyor...", "Downloading...").to_string(), true),
            UpdateState::UpToDate => (l.t("Güncel", "Up to date").to_string(), false),
            UpdateState::Available { version, .. } => (
                format!("{} {version}", l.t("Güncelle", "Update")),
                true,
            ),
            UpdateState::Failed(_) => (l.t("Tekrar Dene", "Retry").to_string(), false),
            UpdateState::Idle => (l.t("Kontrol Et", "Check Now").to_string(), false),
        };
        draw_pill_button(
            pixmap,
            reg,
            wide_x,
            s_top + 337.0 + dn + ao,
            132.0,
            26.0,
            &upd_btn_txt,
            upd_active,
            self.hover == HitZone::UpdateAction,
            ts,
            scale,
        );

        // Temiz alt bilgi satırı (IP adresi yok)
        if let Some(f) = reg {
            draw_text(
                pixmap,
                f,
                l.t(
                    "Kısayollar:  Ctrl+Alt+B (Kulaklık)  •  Ctrl+Alt+I (Telefon)  •  Ctrl+Alt+H (HUD)",
                    "Shortcuts:  Ctrl+Alt+B (Headset)  •  Ctrl+Alt+I (Phone)  •  Ctrl+Alt+H (HUD)",
                ),
                CARD_X + 22.0,
                s_top + 382.0 + dn + ao,
                13.2,
                [148, 163, 184, a_u8],
                scale,
            );
        }
    }
}

// ============================================================================
// WIN32 PENCERE MESAJ İŞLEYİCİSİ
// ============================================================================

unsafe extern "system" fn hud_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut HudState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_MOUSEMOVE => {
            if !st.tracking_mouse {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tme);
                st.tracking_mouse = true;
            }

            let px = (lparam & 0xFFFF) as i16 as f32;
            let py = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            let lx = px / st.dpi_scale;
            let ly = py / st.dpi_scale;

            if st.dragging_slider {
                st.update_volume_from_x(lx);
                return 0;
            }

            if st.dragging_window {
                let mut cur_pt = POINT { x: 0, y: 0 };
                windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut cur_pt);
                let nx = st.drag_start_win.0 + (cur_pt.x - st.drag_start_screen.0);
                let ny = st.drag_start_win.1 + (cur_pt.y - st.drag_start_screen.1);
                st.base_pos = (nx, ny);
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    nx,
                    ny,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE,
                );
                return 0;
            }

            let new_hover = st.hit_test(lx, ly);
            if new_hover != st.hover {
                st.hover = new_hover;
                st.dirty = true;
            }
            0
        }
        WM_MOUSELEAVE => {
            st.tracking_mouse = false;
            if st.hover != HitZone::None {
                st.hover = HitZone::None;
                st.dirty = true;
            }
            0
        }
        WM_SETCURSOR => {
            let interactive = !matches!(st.hover, HitZone::None | HitZone::CardBody);
            let cursor_id = if interactive { IDC_HAND } else { IDC_ARROW };
            SetCursor(LoadCursorW(null_mut(), cursor_id));
            1
        }
        WM_LBUTTONDOWN => {
            let px = (lparam & 0xFFFF) as i16 as f32;
            let py = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            let lx = px / st.dpi_scale;
            let ly = py / st.dpi_scale;
            let zone = st.hit_test(lx, ly);

            let mut cur_pt = POINT { x: 0, y: 0 };
            windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut cur_pt);
            st.handle_click(zone, lx, (cur_pt.x, cur_pt.y));
            0
        }
        WM_LBUTTONDBLCLK => {
            let px = (lparam & 0xFFFF) as i16 as f32;
            let py = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            let zone = st.hit_test(px / st.dpi_scale, py / st.dpi_scale);
            if matches!(zone, HitZone::CardBody | HitZone::Notch | HitZone::CollapsedPill) {
                st.center_at_top();
            }
            0
        }
        WM_LBUTTONUP => {
            if st.dragging_slider || st.dragging_window {
                st.dragging_slider = false;
                st.dragging_window = false;
                ReleaseCapture();
            }
            0
        }
        WM_APP_WAKE_HUD => {
            // İkinci kez .exe'ye tıklandığında yeni örnek açmak yerine mevcut HUD'ı uyandır
            st.user_dismissed = false;
            st.manual_peek = !should_show_hud_in_smart_mode(hwnd);
            st.wake_and_show();
            0
        }
        WM_QUERYENDSESSION => {
            // Windows kapanırken / oturum kapatılırken orijinal fiziksel mikrofonu geri yükle
            st.shared.denoise.shutdown();
            1
        }
        WM_ENDSESSION => {
            if wparam != 0 {
                st.shared.denoise.shutdown();
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ============================================================================
// WIN32 KATMANLI PENCERE SUNUMU (Premultiplied BGRA -> UpdateLayeredWindow)
// ============================================================================

fn present_layered_pixmap(hwnd: HWND, pixmap: &Pixmap, dst_pt: POINT, const_alpha: u8) {
    let w = pixmap.width() as i32;
    let h = pixmap.height() as i32;
    let src = pixmap.data();

    unsafe {
        let screen_dc = GetDC(null_mut());
        let mem_dc = CreateCompatibleDC(screen_dc);

        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h; // Top-down DIB
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;

        let mut bits_ptr: *mut c_void = null_mut();
        let hbmp = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, null_mut(), 0);

        if !hbmp.is_null() && !bits_ptr.is_null() {
            let dst = std::slice::from_raw_parts_mut(bits_ptr as *mut u8, src.len());
            // tiny-skia premultiplied RGBA -> Win32 premultiplied BGRA
            for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = s[3];
            }

            let old_obj = SelectObject(mem_dc, hbmp);
            let pt_src = POINT { x: 0, y: 0 };
            let sz = SIZE { cx: w, cy: h };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: const_alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };

            UpdateLayeredWindow(
                hwnd,
                screen_dc,
                &dst_pt,
                &sz,
                mem_dc,
                &pt_src,
                0 as COLORREF,
                &blend,
                ULW_ALPHA,
            );

            SelectObject(mem_dc, old_obj);
            DeleteObject(hbmp);
        }

        DeleteDC(mem_dc);
        ReleaseDC(null_mut(), screen_dc);
    }
}

// ============================================================================
// VEKTÖR ŞEKİLLER, İKONLAR VE METİN ÇİZİM YARDIMCILARI
// ============================================================================

fn dist(x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    ((x1 - x2).powi(2) + (y1 - y2).powi(2)).sqrt()
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let k = 0.552_284_8 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

/// Ekran görüntüsündeki gibi üst ortada organik kavisli çentiğe sahip birleşik HUD yolu
fn build_notched_hud_path(x: f32, y: f32, w: f32, h: f32, r: f32, notch_h: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let k = 0.552_284_8 * r;
    let cx = x + w / 2.0;
    let ny = y - notch_h;

    let mut pb = PathBuilder::new();
    // Sol üst köşeden başla
    pb.move_to(x + r, y);
    // Üst sol düz kenar -> çentik başlangıcı
    pb.line_to(cx - 38.0, y);
    // Çentiğe yumuşak içbükey S-kavisiyle çık
    pb.cubic_to(cx - 24.0, y, cx - 22.0, ny, cx - 11.0, ny);
    // Çentik tepe yuvarlaması
    pb.quad_to(cx, ny - 1.5, cx + 11.0, ny);
    // Çentikten sağ üst kenara yumuşak içbükey S-kavisiyle in
    pb.cubic_to(cx + 22.0, ny, cx + 24.0, y, cx + 38.0, y);
    // Sağ üst kenar ve köşeler
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

fn fill_circle(pixmap: &mut Pixmap, cx: f32, cy: f32, r: f32, color: Color, ts: Transform) {
    if let Some(p) = PathBuilder::from_circle(cx, cy, r) {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        pixmap.fill_path(&p, &paint, FillRule::Winding, ts, None);
    }
}

fn stroke_path(pixmap: &mut Pixmap, path: &Path, color: Color, width: f32, ts: Transform) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let mut stroke = Stroke::default();
    stroke.width = width;
    stroke.line_cap = LineCap::Round;
    stroke.line_join = LineJoin::Round;
    pixmap.stroke_path(path, &paint, &stroke, ts, None);
}

#[derive(Clone, Copy)]
enum ButtonAccent {
    Blue,
    Green,
    Red,
}

fn draw_round_button(
    pixmap: &mut Pixmap,
    cx: f32,
    cy: f32,
    r: f32,
    active: bool,
    hovered: bool,
    accent: ButtonAccent,
    ts: Transform,
) {
    let (fill, border) = match (active, hovered, accent) {
        (true, true, ButtonAccent::Blue) => (
            Color::from_rgba8(59, 130, 246, 78),
            Color::from_rgba8(96, 165, 250, 185),
        ),
        (true, false, ButtonAccent::Blue) => (
            Color::from_rgba8(59, 130, 246, 52),
            Color::from_rgba8(96, 165, 250, 135),
        ),
        (true, true, ButtonAccent::Green) => (
            Color::from_rgba8(16, 185, 129, 82),
            Color::from_rgba8(52, 211, 153, 195),
        ),
        (true, false, ButtonAccent::Green) => (
            Color::from_rgba8(16, 185, 129, 54),
            Color::from_rgba8(52, 211, 153, 145),
        ),
        (true, true, ButtonAccent::Red) => (
            Color::from_rgba8(239, 68, 68, 88),
            Color::from_rgba8(248, 113, 113, 210),
        ),
        (true, false, ButtonAccent::Red) => (
            Color::from_rgba8(239, 68, 68, 58),
            Color::from_rgba8(248, 113, 113, 155),
        ),
        (false, true, _) => (
            Color::from_rgba8(255, 255, 255, 34),
            Color::from_rgba8(255, 255, 255, 76),
        ),
        (false, false, _) => (
            Color::from_rgba8(255, 255, 255, 16),
            Color::from_rgba8(255, 255, 255, 38),
        ),
    };

    if let Some(p) = PathBuilder::from_circle(cx, cy, r) {
        let mut paint = Paint::default();
        paint.set_color(fill);
        paint.anti_alias = true;
        pixmap.fill_path(&p, &paint, FillRule::Winding, ts, None);
        stroke_path(pixmap, &p, border, 1.0, ts);
    }
}

fn draw_ios_toggle(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    t: f32,
    hovered: bool,
    ts: Transform,
) {
    let r = h / 2.0;
    if let Some(track) = rounded_rect_path(x, y, w, h, r) {
        let cr = lerp(52.0, 52.0, t) as u8;
        let cg = lerp(56.0, 130.0, t) as u8;
        let cb = lerp(66.0, 246.0, t) as u8;
        let ca = if hovered { 255 } else { 242 };
        let mut p = Paint::default();
        p.set_color_rgba8(cr, cg, cb, ca);
        p.anti_alias = true;
        pixmap.fill_path(&track, &p, FillRule::Winding, ts, None);
        stroke_path(
            pixmap,
            &track,
            Color::from_rgba8(255, 255, 255, if hovered { 68 } else { 36 }),
            0.9,
            ts,
        );
    }

    let pad = 3.0;
    let kr = (h - pad * 2.0) / 2.0;
    let kx = lerp(x + pad + kr, x + w - pad - kr, t);
    let ky = y + h / 2.0;
    fill_circle(pixmap, kx, ky + 1.0, kr + 0.5, Color::from_rgba8(0, 0, 0, 65), ts);
    fill_circle(pixmap, kx, ky, kr, Color::from_rgba8(255, 255, 255, 255), ts);
}

fn draw_pill_button(
    pixmap: &mut Pixmap,
    font: Option<&FontVec>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    text: &str,
    active: bool,
    hovered: bool,
    ts: Transform,
    scale: f32,
) {
    let (fill, border, txt_col) = match (active, hovered) {
        (true, _) => (
            Color::from_rgba8(59, 130, 246, 75),
            Color::from_rgba8(96, 165, 250, 180),
            [239, 246, 255, 255],
        ),
        (false, true) => (
            Color::from_rgba8(255, 255, 255, 34),
            Color::from_rgba8(255, 255, 255, 76),
            [248, 250, 252, 255],
        ),
        (false, false) => (
            Color::from_rgba8(255, 255, 255, 16),
            Color::from_rgba8(255, 255, 255, 38),
            [209, 213, 219, 245],
        ),
    };

    if let Some(p) = rounded_rect_path(x, y, w, h, 8.0) {
        let mut paint = Paint::default();
        paint.set_color(fill);
        paint.anti_alias = true;
        pixmap.fill_path(&p, &paint, FillRule::Winding, ts, None);
        stroke_path(pixmap, &p, border, 1.0, ts);
    }

    if let Some(f) = font {
        let tw = measure_text_width(f, text, 14.2);
        let tx = x + (w - tw) / 2.0;
        draw_text(pixmap, f, text, tx, y + h * 0.5 + 4.8, 14.2, txt_col, scale);
    }
}

fn draw_mini_battery_slot(
    pixmap: &mut Pixmap,
    reg_font: Option<&FontVec>,
    semi_font: Option<&FontVec>,
    x: f32,
    y: f32,
    label: &str,
    pct: Option<u8>,
    charging: bool,
    ts: Transform,
    scale: f32,
) {
    // Etiket (L / R / K)
    if let Some(f) = reg_font {
        draw_text(
            pixmap,
            f,
            label,
            x,
            y + 11.4,
            13.4,
            [148, 163, 184, 245],
            scale,
        );
    }

    // Mini pil simgesi
    let bx = x + 11.5;
    let bw = 14.5;
    let bh = 9.2;
    let by = y + 2.0;
    let outline_col = if pct.is_some() {
        Color::from_rgba8(160, 168, 180, 200)
    } else {
        Color::from_rgba8(120, 128, 142, 130)
    };
    if let Some(body) = rounded_rect_path(bx, by, bw, bh, 2.0) {
        stroke_path(pixmap, &body, outline_col, 1.0, ts);
    }
    if let Some(nub) = rounded_rect_path(bx + bw + 1.0, by + 2.2, 1.5, 3.8, 0.7) {
        let mut p = Paint::default();
        p.set_color(outline_col);
        p.anti_alias = true;
        pixmap.fill_path(&nub, &p, FillRule::Winding, ts, None);
    }

    if let Some(val) = pct {
        let fill_max = bw - 3.0;
        let fill_w = (fill_max * (val.min(100) as f32 / 100.0)).max(1.8);
        if let Some(bar) = rounded_rect_path(bx + 1.5, by + 1.5, fill_w, bh - 3.0, 1.0) {
            let mut p = Paint::default();
            if charging {
                p.set_color_rgba8(251, 191, 36, 255);
            } else if val <= 20 {
                p.set_color_rgba8(239, 68, 68, 255);
            } else {
                p.set_color_rgba8(34, 197, 94, 255);
            }
            p.anti_alias = true;
            pixmap.fill_path(&bar, &p, FillRule::Winding, ts, None);
        }
    }

    // Yüzde metni (örn. %92 veya --)
    if let Some(f) = semi_font {
        let txt = match pct {
            Some(v) => format!("{v}%"),
            None => "--".to_string(),
        };
        let col = if charging {
            [253, 224, 71, 255]
        } else if pct.is_some() {
            [229, 231, 235, 255]
        } else {
            [120, 128, 142, 210]
        };
        draw_text(pixmap, f, &txt, bx + bw + 5.0, y + 11.4, 13.8, col, scale);
    }
}

fn draw_speaker_icon(
    pixmap: &mut Pixmap,
    cx: f32,
    cy: f32,
    muted: bool,
    color: Color,
    ts: Transform,
) {
    // Hoparlör gövdesi
    let mut pb = PathBuilder::new();
    pb.move_to(cx - 6.5, cy - 2.6);
    pb.line_to(cx - 3.5, cy - 2.6);
    pb.line_to(cx + 0.5, cy - 5.6);
    pb.line_to(cx + 0.5, cy + 5.6);
    pb.line_to(cx - 3.5, cy + 2.6);
    pb.line_to(cx - 6.5, cy + 2.6);
    pb.close();
    if let Some(p) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        pixmap.fill_path(&p, &paint, FillRule::Winding, ts, None);
    }

    if muted {
        let mut xpb = PathBuilder::new();
        xpb.move_to(cx + 3.2, cy - 2.8);
        xpb.line_to(cx + 7.6, cy + 2.8);
        xpb.move_to(cx + 7.6, cy - 2.8);
        xpb.line_to(cx + 3.2, cy + 2.8);
        if let Some(xp) = xpb.finish() {
            stroke_path(pixmap, &xp, color, 1.5, ts);
        }
    } else {
        // İki ses dalgası yayı
        let mut w1 = PathBuilder::new();
        w1.move_to(cx + 3.0, cy - 2.8);
        w1.quad_to(cx + 5.2, cy, cx + 3.0, cy + 2.8);
        if let Some(p) = w1.finish() {
            stroke_path(pixmap, &p, color, 1.4, ts);
        }
        let mut w2 = PathBuilder::new();
        w2.move_to(cx + 5.4, cy - 4.8);
        w2.quad_to(cx + 8.6, cy, cx + 5.4, cy + 4.8);
        if let Some(p) = w2.finish() {
            stroke_path(pixmap, &p, color, 1.4, ts);
        }
    }
}

/// Bağlı kulaklık adına göre otomatik ikon tarzı seçer (sıfır ekstra PNG boyutu).
#[derive(Clone, Copy, PartialEq, Eq)]
enum HeadsetVisualKind {
    RedmiBudsPhoto,
    AirPodsWhite,
    GalaxyBuds,
    OverEarHeadphones,
    InEarDarkTws,
}

fn detect_headset_visual_kind(name: &str) -> HeadsetVisualKind {
    let n = name.to_lowercase();
    if n.contains("redmi") || n.contains("xiaomi") || n.contains("mi true") || n.contains("poco") {
        return HeadsetVisualKind::RedmiBudsPhoto;
    }
    if n.contains("airpods max")
        || n.contains("wh-")
        || n.contains("headphone")
        || n.contains("over-ear")
        || n.contains("major")
        || n.contains("marshall")
        || n.contains("studio")
        || n.contains("solo")
        || n.contains("tune 7")
        || n.contains("tune 5")
        || n.contains("live 6")
        || n.contains("space q")
        || n.contains("life q")
        || n.contains("q30")
        || n.contains("q35")
        || n.contains("q45")
        || n.contains("hyperx")
        || n.contains("cloud")
        || n.contains("logitech")
        || n.contains("g435")
        || n.contains("g733")
        || n.contains("arctis")
        || n.contains("steelseries")
        || n.contains("razer")
        || n.contains("kraken")
        || n.contains("barracuda")
        || n.contains("corsair")
        || n.contains("bose")
        || n.contains("qc")
        || n.contains("sennheiser")
        || n.contains("momentum")
    {
        return HeadsetVisualKind::OverEarHeadphones;
    }
    if n.contains("airpods") || n.contains("earpods") {
        return HeadsetVisualKind::AirPodsWhite;
    }
    if n.contains("galaxy") || n.contains("samsung") || n.contains("buds2") || n.contains("buds3") || n.contains("buds fe") || n.contains("buds live") {
        return HeadsetVisualKind::GalaxyBuds;
    }
    HeadsetVisualKind::InEarDarkTws
}

#[allow(clippy::too_many_arguments)]
fn draw_headset_avatar(
    pixmap: &mut Pixmap,
    card_p: &Path,
    x: f32,
    y: f32,
    size: f32,
    kind: HeadsetVisualKind,
    buds_img: Option<&Pixmap>,
    connected: bool,
    ts: Transform,
    scale: f32,
) {
    let cx = x + size / 2.0;
    let cy = y + size / 2.0;

    if kind == HeadsetVisualKind::RedmiBudsPhoto {
        let mut bg = Paint::default();
        bg.set_color_rgba8(234, 236, 239, 255);
        bg.anti_alias = true;
        pixmap.fill_path(card_p, &bg, FillRule::Winding, ts, None);

        if let Some(buds) = buds_img {
            if let Some(mut mask) = Mask::new(pixmap.width(), pixmap.height()) {
                mask.fill_path(card_p, FillRule::Winding, true, ts);
                let sx = (size * scale) / (buds.width() as f32);
                let sy = (size * scale) / (buds.height() as f32);
                let img_ts = Transform::from_scale(sx, sy).post_translate(x * scale, y * scale);
                pixmap.draw_pixmap(
                    0,
                    0,
                    buds.as_ref(),
                    &PixmapPaint {
                        opacity: 1.0,
                        blend_mode: tiny_skia::BlendMode::SourceOver,
                        quality: FilterQuality::Bilinear,
                    },
                    img_ts,
                    Some(&mask),
                );
            }
        }
        return;
    }

    // Stüdyo gradyan zemin (her marka için şık derinlik)
    let (g_top, g_bot) = match kind {
        HeadsetVisualKind::AirPodsWhite => (
            Color::from_rgba8(32, 37, 49, 255),
            Color::from_rgba8(18, 21, 29, 255),
        ),
        HeadsetVisualKind::GalaxyBuds => (
            Color::from_rgba8(34, 32, 52, 255),
            Color::from_rgba8(18, 17, 29, 255),
        ),
        HeadsetVisualKind::OverEarHeadphones => (
            Color::from_rgba8(36, 30, 26, 255),
            Color::from_rgba8(18, 16, 16, 255),
        ),
        _ => (
            Color::from_rgba8(28, 34, 46, 255),
            Color::from_rgba8(15, 18, 26, 255),
        ),
    };
    if let Some(grad) = LinearGradient::new(
        Point::from_xy(x, y),
        Point::from_xy(x, y + size),
        vec![GradientStop::new(0.0, g_top), GradientStop::new(1.0, g_bot)],
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        let mut paint = Paint::default();
        paint.shader = grad;
        paint.anti_alias = true;
        pixmap.fill_path(card_p, &paint, FillRule::Winding, ts, None);
    }

    let led_col = if connected {
        Color::from_rgba8(52, 211, 153, 255)
    } else {
        Color::from_rgba8(251, 146, 60, 255)
    };

    match kind {
        HeadsetVisualKind::AirPodsWhite => {
            // Gerçek saplı AirPods çifti silueti (sol & sağ, gölgeli stüdyo görünümü)
            let draw_airpod = |pixmap: &mut Pixmap, bx: f32, dir: f32| {
                // Dikey ince sap (stem)
                let sx = if dir > 0.0 { bx - 2.2 } else { bx - 2.6 };
                if let Some(stem) = rounded_rect_path(sx, cy - 6.0, 4.8, 23.0, 2.4) {
                    let mut p = Paint::default();
                    p.set_color_rgba8(236, 240, 246, 255);
                    p.anti_alias = true;
                    pixmap.fill_path(&stem, &p, FillRule::Winding, ts, None);
                }
                // Kulaklık başlığı (hafif içe bakan oval)
                let hx = bx + dir * 2.4;
                if let Some(head) = rounded_rect_path(hx - 6.8, cy - 17.5, 13.6, 12.8, 6.2) {
                    let mut p = Paint::default();
                    p.set_color_rgba8(250, 252, 255, 255);
                    p.anti_alias = true;
                    pixmap.fill_path(&head, &p, FillRule::Winding, ts, None);
                }
                // Küçük yan ızgara çizgisi (göz değil, yatay akustik ızgara)
                let gx = hx + dir * 2.2;
                if let Some(grille) = rounded_rect_path(gx - 2.2, cy - 12.2, 4.4, 2.2, 1.1) {
                    let mut p = Paint::default();
                    p.set_color_rgba8(48, 54, 66, 210);
                    p.anti_alias = true;
                    pixmap.fill_path(&grille, &p, FillRule::Winding, ts, None);
                }
            };
            draw_airpod(pixmap, cx - 12.5, 1.0);
            draw_airpod(pixmap, cx + 12.5, -1.0);
            fill_circle(pixmap, cx, cy + 23.0, 2.0, led_col, ts);
        }
        HeadsetVisualKind::GalaxyBuds => {
            // Galaxy Buds3 / Buds Pro: zarif bıçak saplı (blade-light) çift kulaklık silueti
            for (bx, dir) in [(cx - 12.0, 1.0f32), (cx + 12.0, -1.0f32)] {
                let sx = if dir > 0.0 { bx - 2.3 } else { bx - 2.5 };
                if let Some(stem) = rounded_rect_path(sx, cy - 5.5, 4.8, 22.0, 2.0) {
                    let mut p = Paint::default();
                    p.set_color_rgba8(206, 212, 232, 255);
                    p.anti_alias = true;
                    pixmap.fill_path(&stem, &p, FillRule::Winding, ts, None);
                }
                // İmza LED şerit (Blade Light)
                let lx = if dir > 0.0 { sx + 1.4 } else { sx + 1.8 };
                if let Some(blade) = rounded_rect_path(lx, cy - 1.5, 1.6, 13.5, 0.8) {
                    let mut p = Paint::default();
                    p.set_color_rgba8(129, 140, 248, 240);
                    p.anti_alias = true;
                    pixmap.fill_path(&blade, &p, FillRule::Winding, ts, None);
                }
                let hx = bx + dir * 2.4;
                if let Some(head) = rounded_rect_path(hx - 6.6, cy - 17.0, 13.2, 12.4, 5.8) {
                    let mut p = Paint::default();
                    p.set_color_rgba8(232, 236, 248, 255);
                    p.anti_alias = true;
                    pixmap.fill_path(&head, &p, FillRule::Winding, ts, None);
                }
            }
            fill_circle(pixmap, cx, cy + 23.0, 2.0, led_col, ts);
        }
        HeadsetVisualKind::OverEarHeadphones => {
            // Kafa üstü stüdyo kulaklık (yay + yastıklı iki kapsül)
            let mut band = PathBuilder::new();
            band.move_to(cx - 19.5, cy + 4.0);
            band.cubic_to(cx - 21.0, cy - 23.0, cx + 21.0, cy - 23.0, cx + 19.5, cy + 4.0);
            if let Some(bp) = band.finish() {
                stroke_path(pixmap, &bp, Color::from_rgba8(226, 232, 240, 245), 4.2, ts);
                stroke_path(pixmap, &bp, Color::from_rgba8(255, 138, 61, 180), 1.4, ts);
            }
            // Sol & Sağ kulak kapsülleri
            if let Some(l_cup) = rounded_rect_path(cx - 23.5, cy - 2.0, 11.0, 22.0, 5.2) {
                let mut p = Paint::default();
                p.set_color_rgba8(232, 236, 242, 255);
                p.anti_alias = true;
                pixmap.fill_path(&l_cup, &p, FillRule::Winding, ts, None);
            }
            if let Some(l_pad) = rounded_rect_path(cx - 15.0, cy, 4.5, 18.0, 2.2) {
                let mut p = Paint::default();
                p.set_color_rgba8(68, 74, 88, 255);
                p.anti_alias = true;
                pixmap.fill_path(&l_pad, &p, FillRule::Winding, ts, None);
            }
            if let Some(r_cup) = rounded_rect_path(cx + 12.5, cy - 2.0, 11.0, 22.0, 5.2) {
                let mut p = Paint::default();
                p.set_color_rgba8(232, 236, 242, 255);
                p.anti_alias = true;
                pixmap.fill_path(&r_cup, &p, FillRule::Winding, ts, None);
            }
            if let Some(r_pad) = rounded_rect_path(cx + 10.5, cy, 4.5, 18.0, 2.2) {
                let mut p = Paint::default();
                p.set_color_rgba8(68, 74, 88, 255);
                p.anti_alias = true;
                pixmap.fill_path(&r_pad, &p, FillRule::Winding, ts, None);
            }
            fill_circle(pixmap, cx + 18.0, cy + 14.0, 2.0, led_col, ts);
        }
        HeadsetVisualKind::InEarDarkTws => {
            // Modern saplı koyu TWS kulaklık çifti (JBL / Soundcore / Sony WF vb.)
            for (bx, dir) in [(cx - 12.0, 1.0f32), (cx + 12.0, -1.0f32)] {
                let sx = if dir > 0.0 { bx - 2.2 } else { bx - 2.6 };
                if let Some(stem) = rounded_rect_path(sx, cy - 5.0, 4.8, 21.0, 2.4) {
                    let mut p = Paint::default();
                    p.set_color_rgba8(148, 163, 184, 240);
                    p.anti_alias = true;
                    pixmap.fill_path(&stem, &p, FillRule::Winding, ts, None);
                }
                let hx = bx + dir * 2.2;
                if let Some(head) = rounded_rect_path(hx - 6.6, cy - 16.5, 13.2, 12.5, 6.0) {
                    let mut p = Paint::default();
                    p.set_color_rgba8(203, 213, 225, 255);
                    p.anti_alias = true;
                    pixmap.fill_path(&head, &p, FillRule::Winding, ts, None);
                }
            }
            fill_circle(pixmap, cx, cy + 22.0, 2.1, led_col, ts);
        }
        HeadsetVisualKind::RedmiBudsPhoto => {}
    }
}

/// 3 çubuklu canlı ses dalgası (equalizer) ikonu
fn draw_equalizer_bars(
    pixmap: &mut Pixmap,
    x: f32,
    cy: f32,
    playing: bool,
    phase: f32,
    ts: Transform,
) {
    let heights = if playing {
        [
            4.5 + 4.5 * (phase).sin().abs(),
            5.5 + 5.5 * (phase + 1.4).sin().abs(),
            4.0 + 5.0 * (phase + 2.7).sin().abs(),
        ]
    } else {
        [4.0, 6.5, 4.0]
    };
    let col = if playing {
        Color::from_rgba8(52, 211, 153, 255)
    } else {
        Color::from_rgba8(148, 163, 184, 210)
    };
    for (i, h) in heights.iter().enumerate() {
        let bx = x + i as f32 * 4.2;
        if let Some(bar) = rounded_rect_path(bx, cy - h / 2.0, 2.4, *h, 1.2) {
            let mut p = Paint::default();
            p.set_color(col);
            p.anti_alias = true;
            pixmap.fill_path(&bar, &p, FillRule::Winding, ts, None);
        }
    }
}

fn draw_play_pause_icon(
    pixmap: &mut Pixmap,
    cx: f32,
    cy: f32,
    is_playing: bool,
    color: Color,
    s: f32,
    ts: Transform,
) {
    let mut p = Paint::default();
    p.set_color(color);
    p.anti_alias = true;
    if is_playing {
        for dx in [-2.8 * s, 1.0 * s] {
            if let Some(r) = rounded_rect_path(cx + dx, cy - 4.6 * s, 2.0 * s, 9.2 * s, 0.9 * s) {
                pixmap.fill_path(&r, &p, FillRule::Winding, ts, None);
            }
        }
    } else {
        let mut pb = PathBuilder::new();
        pb.move_to(cx - 3.0 * s, cy - 4.8 * s);
        pb.line_to(cx + 4.8 * s, cy);
        pb.line_to(cx - 3.0 * s, cy + 4.8 * s);
        pb.close();
        if let Some(tri) = pb.finish() {
            pixmap.fill_path(&tri, &p, FillRule::Winding, ts, None);
        }
    }
}

fn draw_skip_icon(
    pixmap: &mut Pixmap,
    cx: f32,
    cy: f32,
    next: bool,
    color: Color,
    ts: Transform,
) {
    let mut p = Paint::default();
    p.set_color(color);
    p.anti_alias = true;
    let dir = if next { 1.0f32 } else { -1.0f32 };
    let mut pb = PathBuilder::new();
    pb.move_to(cx - 4.2 * dir, cy - 4.2);
    pb.line_to(cx + 2.2 * dir, cy);
    pb.line_to(cx - 4.2 * dir, cy + 4.2);
    pb.close();
    if let Some(tri) = pb.finish() {
        pixmap.fill_path(&tri, &p, FillRule::Winding, ts, None);
    }
    let bar_x = if next { cx + 2.8 } else { cx - 4.4 };
    if let Some(bar) = rounded_rect_path(bar_x, cy - 4.2, 1.6, 8.4, 0.7) {
        pixmap.fill_path(&bar, &p, FillRule::Winding, ts, None);
    }
}

fn draw_bluetooth_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, color: Color, ts: Transform) {
    let mut pb = PathBuilder::new();
    pb.move_to(cx - 4.0, cy - 3.6);
    pb.line_to(cx + 4.2, cy + 3.6);
    pb.line_to(cx, cy + 7.2);
    pb.line_to(cx, cy - 7.2);
    pb.line_to(cx + 4.2, cy - 3.6);
    pb.line_to(cx - 4.0, cy + 3.6);
    if let Some(p) = pb.finish() {
        stroke_path(pixmap, &p, color, 1.55, ts);
    }
}

fn draw_mic_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, slashed: bool, color: Color, ts: Transform) {
    // Mikrofon kapsülü
    if let Some(cap) = rounded_rect_path(cx - 2.6, cy - 7.0, 5.2, 8.2, 2.6) {
        stroke_path(pixmap, &cap, color, 1.45, ts);
    }
    // Alt yay ve ayak
    let mut pb = PathBuilder::new();
    pb.move_to(cx - 5.2, cy - 1.2);
    pb.cubic_to(cx - 5.2, cy + 4.2, cx + 5.2, cy + 4.2, cx + 5.2, cy - 1.2);
    pb.move_to(cx, cy + 3.3);
    pb.line_to(cx, cy + 6.8);
    pb.move_to(cx - 3.0, cy + 6.8);
    pb.line_to(cx + 3.0, cy + 6.8);
    if let Some(p) = pb.finish() {
        stroke_path(pixmap, &p, color, 1.45, ts);
    }

    if slashed {
        let mut spb = PathBuilder::new();
        spb.move_to(cx - 6.6, cy - 6.2);
        spb.line_to(cx + 6.6, cy + 6.2);
        if let Some(sp) = spb.finish() {
            stroke_path(pixmap, &sp, color, 1.55, ts);
        }
    }
}

/// Mini kapsül için net, üstü çizili kırmızı mikrofon ikonu (kayıt noktasıyla karışmaz)
fn draw_mini_mic_muted_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, color: Color, ts: Transform) {
    if let Some(cap) = rounded_rect_path(cx - 1.9, cy - 5.2, 3.8, 6.0, 1.9) {
        stroke_path(pixmap, &cap, color, 1.25, ts);
    }
    let mut pb = PathBuilder::new();
    pb.move_to(cx - 3.9, cy - 0.8);
    pb.cubic_to(cx - 3.9, cy + 3.2, cx + 3.9, cy + 3.2, cx + 3.9, cy - 0.8);
    pb.move_to(cx, cy + 2.4);
    pb.line_to(cx, cy + 5.0);
    pb.move_to(cx - 2.3, cy + 5.0);
    pb.line_to(cx + 2.3, cy + 5.0);
    if let Some(p) = pb.finish() {
        stroke_path(pixmap, &p, color, 1.25, ts);
    }
    let mut spb = PathBuilder::new();
    spb.move_to(cx - 5.2, cy - 4.8);
    spb.line_to(cx + 5.2, cy + 4.8);
    if let Some(sp) = spb.finish() {
        stroke_path(pixmap, &sp, color, 1.45, ts);
    }
}

/// Mini kapsül için AI gürültü engelleme ses dalgası ikonu (yuvarlatılmış dikey dalga barları).
fn draw_mini_denoise_wave_icon(
    pixmap: &mut Pixmap,
    cx: f32,
    cy: f32,
    color: Color,
    ts: Transform,
) {
    // 9 simetrik-organik dikey ses dalgası barı (kenarlarda noktalar, ortada uzun pik)
    const HEIGHTS: [f32; 9] = [1.5, 4.0, 7.0, 5.2, 11.2, 8.2, 5.8, 3.6, 1.5];
    let bar_w = 1.25f32;
    let pitch = 1.95f32;
    let start_x = cx - ((HEIGHTS.len() as f32 - 1.0) * pitch) * 0.5 - bar_w * 0.5;
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    for (i, &h) in HEIGHTS.iter().enumerate() {
        let bx = start_x + i as f32 * pitch;
        let by = cy - h * 0.5;
        let r = (bar_w * 0.5).min(h * 0.5);
        if let Some(bar) = rounded_rect_path(bx, by, bar_w, h, r) {
            pixmap.fill_path(&bar, &paint, FillRule::Winding, ts, None);
        }
    }
}

fn draw_phone_audio_icon(
    pixmap: &mut Pixmap,
    cx: f32,
    cy: f32,
    active: bool,
    color: Color,
    ts: Transform,
) {
    // Minimalist akıllı telefon gövdesi (hafif sola kaydırılmış ki sağda ses dalgası parlasın)
    let px = cx - 5.2;
    let py = cy - 7.0;
    if let Some(frame) = rounded_rect_path(px, py, 8.6, 14.0, 2.0) {
        stroke_path(pixmap, &frame, color, 1.4, ts);
    }
    // Alt home çizgisi
    let mut pb = PathBuilder::new();
    pb.move_to(px + 2.8, py + 11.4);
    pb.line_to(px + 5.8, py + 11.4);
    if let Some(p) = pb.finish() {
        stroke_path(pixmap, &p, color, 1.3, ts);
    }
    // Sağda Bluetooth/ses aktarım yayları
    let wave_col = if active {
        color
    } else {
        Color::from_rgba8(180, 188, 200, 175)
    };
    let mut w1 = PathBuilder::new();
    w1.move_to(cx + 5.0, cy - 2.6);
    w1.quad_to(cx + 7.2, cy, cx + 5.0, cy + 2.6);
    if let Some(p) = w1.finish() {
        stroke_path(pixmap, &p, wave_col, 1.35, ts);
    }
    let mut w2 = PathBuilder::new();
    w2.move_to(cx + 6.9, cy - 4.8);
    w2.quad_to(cx + 10.0, cy, cx + 6.9, cy + 4.8);
    if let Some(p) = w2.finish() {
        stroke_path(pixmap, &p, wave_col, 1.35, ts);
    }
}

fn draw_sparkle_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, color: Color, ts: Transform) {
    let r = 5.4;
    let m = 1.4;
    let mut pb = PathBuilder::new();
    pb.move_to(cx, cy - r);
    pb.quad_to(cx + m * 0.4, cy - m * 0.4, cx + r, cy);
    pb.quad_to(cx + m * 0.4, cy + m * 0.4, cx, cy + r);
    pb.quad_to(cx - m * 0.4, cy + m * 0.4, cx - r, cy);
    pb.quad_to(cx - m * 0.4, cy - m * 0.4, cx, cy - r);
    pb.close();
    if let Some(p) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        pixmap.fill_path(&p, &paint, FillRule::Winding, ts, None);
    }
    fill_circle(pixmap, cx + 5.2, cy - 4.2, 1.2, color, ts);
}

fn draw_gear_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, color: Color, ts: Transform) {
    if let Some(inner) = PathBuilder::from_circle(cx, cy, 2.8) {
        stroke_path(pixmap, &inner, color, 1.4, ts);
    }
    if let Some(ring) = PathBuilder::from_circle(cx, cy, 5.4) {
        stroke_path(pixmap, &ring, color, 1.35, ts);
    }
    let mut pb = PathBuilder::new();
    for i in 0..8 {
        let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
        let (s, c) = ang.sin_cos();
        pb.move_to(cx + c * 5.6, cy + s * 5.6);
        pb.line_to(cx + c * 7.5, cy + s * 7.5);
    }
    if let Some(p) = pb.finish() {
        stroke_path(pixmap, &p, color, 1.7, ts);
    }
}

fn measure_text_width(font: &FontVec, text: &str, size_logical: f32) -> f32 {
    let scaled = font.as_scaled(PxScale::from(size_logical));
    let mut width = 0.0f32;
    let mut prev = None;
    for ch in text.chars() {
        let id = scaled.glyph_id(ch);
        if let Some(p) = prev {
            width += scaled.kern(p, id);
        }
        width += scaled.h_advance(id);
        prev = Some(id);
    }
    width
}

fn draw_text(
    pixmap: &mut Pixmap,
    font: &FontVec,
    text: &str,
    x_logical: f32,
    baseline_y_logical: f32,
    size_logical: f32,
    rgba: [u8; 4],
    scale: f32,
) {
    let px_scale = PxScale::from(size_logical * scale);
    let scaled = font.as_scaled(px_scale);
    let mut caret_x = x_logical * scale;
    let baseline_y = baseline_y_logical * scale;
    let mut prev = None;

    let pw_u32 = pixmap.width();
    let pw = pw_u32 as i32;
    let ph = pixmap.height() as i32;
    let data = pixmap.data_mut();

    let src_r = rgba[0] as f32 / 255.0;
    let src_g = rgba[1] as f32 / 255.0;
    let src_b = rgba[2] as f32 / 255.0;
    let src_a_base = rgba[3] as f32 / 255.0;

    for ch in text.chars() {
        let id = scaled.glyph_id(ch);
        if let Some(p) = prev {
            caret_x += scaled.kern(p, id);
        }
        let glyph = Glyph {
            id,
            scale: px_scale,
            position: point(caret_x, baseline_y),
        };
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            let bx = bounds.min.x.floor() as i32;
            let by = bounds.min.y.floor() as i32;

            outlined.draw(|gx, gy, cov| {
                let alpha = (cov * src_a_base).clamp(0.0, 1.0);
                if alpha <= 0.002 {
                    return;
                }
                let px = bx + gx as i32;
                let py = by + gy as i32;
                if px < 0 || py < 0 || px >= pw || py >= ph {
                    return;
                }
                let idx = ((py as u32 * pw_u32 + px as u32) * 4) as usize;
                let inv_a = 1.0 - alpha;

                // Premultiplied SrcOver
                let dst_r = data[idx] as f32 / 255.0;
                let dst_g = data[idx + 1] as f32 / 255.0;
                let dst_b = data[idx + 2] as f32 / 255.0;
                let dst_a = data[idx + 3] as f32 / 255.0;

                let out_r = (src_r * alpha + dst_r * inv_a).clamp(0.0, 1.0);
                let out_g = (src_g * alpha + dst_g * inv_a).clamp(0.0, 1.0);
                let out_b = (src_b * alpha + dst_b * inv_a).clamp(0.0, 1.0);
                let out_a = (alpha + dst_a * inv_a).clamp(0.0, 1.0);

                data[idx] = (out_r * 255.0 + 0.5) as u8;
                data[idx + 1] = (out_g * 255.0 + 0.5) as u8;
                data[idx + 2] = (out_b * 255.0 + 0.5) as u8;
                data[idx + 3] = (out_a * 255.0 + 0.5) as u8;
            });
        }
        caret_x += scaled.h_advance(id);
        prev = Some(id);
    }
}

/// Görsel doğrulama için HUD durumlarını PNG olarak dışa aktarır (--render-preview <klasör>).
pub fn render_preview_pngs(out_dir: &str) {
    let scale = 2.0f32;
    let sink = Arc::new(A2dpSinkController::spawn(None));
    let quit_flag = Arc::new(AtomicBool::new(false));
    let updater = Arc::new(AutoUpdater::new(Arc::clone(&quit_flag)));
    let media = Arc::new(MediaController::spawn());
    let preview_cfg = Arc::new(Mutex::new(AppConfig::default()));
    let denoise = Arc::new(DenoiseController::new_preview(
        Arc::clone(&preview_cfg),
        DenoiseLevel::High,
    ));
    let denoise_snap = denoise.snapshot();
    let mut st = HudState {
        hwnd: null_mut(),
        shared: HudShared {
            bt_lock: Arc::new(Mutex::new(())),
            selected_mac: Arc::new(Mutex::new(None)),
            hfp_enabled: Arc::new(AtomicBool::new(false)),
            ui_refresh_flag: Arc::new(AtomicBool::new(false)),
            quit_flag,
            sink: Arc::clone(&sink),
            media: Arc::clone(&media),
            denoise: Arc::clone(&denoise),
            updater,
            shared_battery: Arc::new(Mutex::new(DetailedBattery::default())),
            config: preview_cfg,
        },
        dpi_scale: scale,
        want_visible: true,
        hwnd_shown: true,
        vis_anim: 1.0,
        last_frame: Instant::now(),
        dirty: false,
        is_animating: false,
        desktop_only: true,
        desktop_only_anim: 1.0,
        user_dismissed: false,
        manual_peek: false,
        last_desktop_check: Instant::now(),
        lang: Lang::Tr,
        monitor_index: 0,
        monitor_count: 2,
        liquid_glass: true,
        glass_anim: 1.0,
        collapsed: false,
        collapse_anim: 0.0,
        settings_open: false,
        settings_anim: 0.0,
        startup_enabled: true,
        startup_anim: 1.0,
        prev_connected: true,
        manual_headset_override_until: None,
        auto_popup_until: None,
        auto_popup_restore_collapsed: false,
        low_bat_alerted: false,
        bt_status: BtStatus {
            found: true,
            name: "Redmi Buds 6 Active".to_string(),
            mac: "AA:BB:CC:DD:EE:FF".to_string(),
            connected: true,
            battery: Some(92),
        },
        detailed_bat: DetailedBattery {
            left: Some(92),
            right: Some(88),
            case_bat: Some(75),
            left_charging: false,
            right_charging: false,
            case_charging: true,
            single: Some(92),
        },
        ble_watcher: BleBatteryWatcher::new(),
        sink_snap: SinkStateSnapshot {
            sources: vec![crate::a2dp_sink::SinkSourceDevice {
                name: "Redmi Note 13 Pro 5G".to_string(),
                id: "preview".to_string(),
            }],
            selected_idx: 0,
            active: true,
            busy: false,
            active_device_name: Some("Redmi Note 13 Pro 5G".to_string()),
            last_message: None,
            version: 1,
        },
        media_snap: MediaSnapshot {
            has_session: true,
            title: "Starboy (feat. Daft Punk)".to_string(),
            artist: "The Weeknd".to_string(),
            is_playing: true,
            version: 1,
        },
        denoise_snap,
        media_bar_anim: 1.0,
        eq_phase: 1.1,
        update_state: UpdateState::UpToDate,
        volume: 0.70,
        muted: false,
        mic_muted: true,
        anc_mode: AncMode::Anc,
        output_name: "Redmi Buds 6 Active Stereo".to_string(),
        busy_label: None,
        toast: None,
        async_res: Arc::new(Mutex::new(AsyncResult {
            status: None,
            toast: None,
            done: false,
        })),
        poll_in_flight: Arc::new(AtomicBool::new(false)),
        last_bt_poll: Instant::now(),
        last_vol_poll: Instant::now(),
        base_pos: (0, 2),
        hover: HitZone::None,
        tracking_mouse: false,
        dragging_slider: false,
        dragging_window: false,
        drag_start_screen: (0, 0),
        drag_start_win: (0, 0),
        font_regular: load_font_file(&[
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\arial.ttf",
        ]),
        font_semibold: load_font_file(&[
            r"C:\Windows\Fonts\seguisb.ttf",
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\arialbd.ttf",
        ]),
        buds_img: Pixmap::decode_png(BUDS_PNG).ok(),
    };

    let render_one = |st: &HudState, h_logical: f32, file_name: &str| {
        let pw = (CANVAS_W * scale).ceil() as u32;
        let ph = (h_logical * scale).ceil() as u32;
        let mut pixmap = Pixmap::new(pw, ph).unwrap();
        pixmap.fill(Color::from_rgba8(6, 7, 10, 255));
        let ts = Transform::from_scale(scale, scale);
        if st.collapsed {
            st.draw_collapsed_pill(&mut pixmap, ts, scale);
        } else {
            st.draw_expanded_hud(&mut pixmap, ts, scale);
        }
        let path = std::path::Path::new(out_dir).join(file_name);
        let _ = pixmap.save_png(path);
    };

    render_one(&st, 190.0, "hud_main.png");

    // 1. Ayarlar (Varsayılan: Yok, tek temiz satır)
    st.settings_open = true;
    st.settings_anim = 1.0;
    st.denoise_snap.level = DenoiseLevel::Off;
    st.denoise_snap.active = false;
    render_one(&st, CANVAS_H - ANC_ROW_H, "hud_settings_clean.png");

    // 2. Ayarlar (Yüksek aktif + ANC destekli AirPods Pro 2)
    st.bt_status.name = "AirPods Pro 2".to_string();
    st.denoise_snap.level = DenoiseLevel::High;
    st.denoise_snap.active = true;
    render_one(&st, CANVAS_H, "hud_settings_vbcable_anc.png");

    // 3. Mini kapsül: Medya + Kırmızı çizili mikrofon + AI ses dalgası ikonu birlikte
    st.bt_status.name = "Redmi Buds 6 Active".to_string();
    st.settings_open = false;
    st.settings_anim = 0.0;
    st.collapsed = true;
    st.collapse_anim = 1.0;
    render_one(&st, 64.0, "hud_collapsed_both.png");

    // 4. Mini kapsül: Medya yok, mikrofon açık, sadece AI ses dalgası ikonu
    st.media_snap.has_session = false;
    st.mic_muted = false;
    render_one(&st, 64.0, "hud_collapsed_ai_only.png");

    media.shutdown();
    sink.shutdown();
}
