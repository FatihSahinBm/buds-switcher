use std::collections::VecDeque;
use std::ffi::c_void;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use flate2::read::DeflateDecoder;
use nnnoiseless::DenoiseState;
use windows_sys::core::{GUID, HRESULT};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Com::{
    CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_MULTITHREADED,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentThread, GetExitCodeProcess, SetThreadPriority, WaitForSingleObject,
    THREAD_PRIORITY_HIGHEST,
};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDOK, MB_ICONINFORMATION, MB_OKCANCEL, MB_SETFOREGROUND, MB_TOPMOST, SW_HIDE,
};

use crate::audio::{self, VirtualCablePair};
use crate::config::{AppConfig, DenoiseLevel};
use crate::i18n::Lang;
use crate::startup::to_wide_null;
use crate::updater;

/// RNNoise yerel çalışma frekansı (48 kHz, 10 ms = 480 örnek).
pub const ENGINE_SAMPLE_RATE: u32 = 48_000;
pub const ENGINE_FRAME_SIZE: usize = DenoiseState::FRAME_SIZE; // 480

/// Resmi ücretsiz WHQL imzalı VB-CABLE indirme sayfası ve yedek paket bağlantısı.
const VBCABLE_PAGE_URL: &str = "https://vb-audio.com/Cable/";
const VBCABLE_FALLBACK_ZIP_URL: &str =
    "https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip";

// ============================================================================
// MODÜLER AI GÜRÜLTÜ ENGELLEME ARAYÜZÜ & SAF RUST RNNOISE MOTORU
// ============================================================================

/// İleride isteğe bağlı Pro AI (ör. DeepFilterNet3) motorlarının da
/// aynı WASAPI ses köprüsüne takılabilmesi için modüler arayüz.
pub trait NoiseSuppressor: Send {
    /// 48 kHz mono 480 örneklik çerçeveyi `[-1.0, 1.0]` aralığında yerinde işler.
    /// Dönüş değeri: sinir ağının hesapladığı konuşma olasılığı (VAD, `0.0..=1.0`).
    fn process_48k(&mut self, frame: &mut [f32; ENGINE_FRAME_SIZE], level: DenoiseLevel) -> f32;

    /// Dahili filtre/durum belleğini sıfırlar (cihaz değişiminde veya yeniden başlangıçta).
    fn reset(&mut self);
}

/// Hafif 1-kutuplu Yüksek Geçiren Filtre (masa vurması, rüzgar, 50/60 Hz dip uğultusu keser).
#[derive(Clone, Copy, Debug)]
struct OnePoleHpf {
    prev_x: f32,
    prev_y: f32,
}

impl OnePoleHpf {
    fn new() -> Self {
        Self {
            prev_x: 0.0,
            prev_y: 0.0,
        }
    }

    fn reset(&mut self) {
        self.prev_x = 0.0;
        self.prev_y = 0.0;
    }

    #[inline]
    fn process(&mut self, x: f32, cutoff_hz: f32) -> f32 {
        let dt = 1.0 / ENGINE_SAMPLE_RATE as f32;
        let rc = 1.0 / (2.0 * std::f32::consts::PI * cutoff_hz);
        let alpha = rc / (rc + dt);
        let y = alpha * (self.prev_y + x - self.prev_x);
        self.prev_x = x;
        self.prev_y = y;
        y
    }
}

/// Saf Rust RNNoise (`nnnoiseless`) tabanlı AI gürültü engelleyici.
///
/// - `DenoiseLevel::Off`: Pasif (doğrudan geçiş, %0 işleme).
/// - `DenoiseLevel::Medium` ("Orta"): 70 Hz HPF + RNNoise + konuşma anında %15 doğal ses harmanı.
/// - `DenoiseLevel::High` ("Yüksek"): 90 Hz HPF + RNNoise + 180 ms tutmalı yumuşak VAD gürültü kapısı
///   (-42 dB bastırma) + yumuşak `tanh` limiter.
pub struct RnNoiseSuppressor {
    state: Box<DenoiseState<'static>>,
    hpf: OnePoleHpf,
    first_frame: bool,
    gate_gain: f32,
    hold_frames: u32,
    in_buf: [f32; ENGINE_FRAME_SIZE],
    out_buf: [f32; ENGINE_FRAME_SIZE],
}

impl RnNoiseSuppressor {
    pub fn new() -> Self {
        Self {
            state: DenoiseState::new(),
            hpf: OnePoleHpf::new(),
            first_frame: true,
            gate_gain: 1.0,
            hold_frames: 0,
            in_buf: [0.0; ENGINE_FRAME_SIZE],
            out_buf: [0.0; ENGINE_FRAME_SIZE],
        }
    }
}

impl Default for RnNoiseSuppressor {
    fn default() -> Self {
        Self::new()
    }
}

impl NoiseSuppressor for RnNoiseSuppressor {
    fn process_48k(&mut self, frame: &mut [f32; ENGINE_FRAME_SIZE], level: DenoiseLevel) -> f32 {
        if level == DenoiseLevel::Off {
            return 1.0;
        }

        const PCM_SCALE: f32 = 32768.0;
        const INV_PCM_SCALE: f32 = 1.0 / 32768.0;

        let hpf_cutoff = match level {
            DenoiseLevel::Medium => 70.0,
            DenoiseLevel::High => 90.0,
            DenoiseLevel::Off => 70.0,
        };

        let mut dry_hpf = [0.0f32; ENGINE_FRAME_SIZE];
        for i in 0..ENGINE_FRAME_SIZE {
            let s = if frame[i].is_finite() {
                frame[i].clamp(-1.0, 1.0)
            } else {
                0.0
            };
            let hp = self.hpf.process(s, hpf_cutoff);
            dry_hpf[i] = hp;
            self.in_buf[i] = hp * PCM_SCALE;
        }

        let vad = self
            .state
            .process_frame(&mut self.out_buf, &self.in_buf)
            .clamp(0.0, 1.0);

        if self.first_frame {
            self.first_frame = false;
            frame.fill(0.0);
            return 0.0;
        }

        match level {
            DenoiseLevel::Medium => {
                let dry_mix = if vad >= 0.35 {
                    ((vad - 0.35) / 0.65).clamp(0.0, 1.0) * 0.15
                } else {
                    0.0
                };
                let wet_mix = 1.0 - dry_mix;
                for i in 0..ENGINE_FRAME_SIZE {
                    let wet = self.out_buf[i] * INV_PCM_SCALE;
                    frame[i] = (wet * wet_mix + dry_hpf[i] * dry_mix).clamp(-1.0, 1.0);
                }
            }
            DenoiseLevel::High => {
                const VAD_THRESHOLD: f32 = 0.45;
                const HOLD_FRAMES_MAX: u32 = 18; // 180 ms
                const FLOOR_GAIN: f32 = 0.008; // ~ -42 dB

                let target_gain = if vad >= VAD_THRESHOLD {
                    self.hold_frames = HOLD_FRAMES_MAX;
                    1.0
                } else if self.hold_frames > 0 {
                    self.hold_frames -= 1;
                    1.0
                } else {
                    let partial = (vad / VAD_THRESHOLD).powi(2);
                    FLOOR_GAIN + (0.20 * partial)
                };

                let start_gain = self.gate_gain;
                let coeff = if target_gain > start_gain { 0.65 } else { 0.18 };
                let end_gain = start_gain + (target_gain - start_gain) * coeff;
                self.gate_gain = end_gain;

                let inv_n = 1.0 / ENGINE_FRAME_SIZE as f32;
                for i in 0..ENGINE_FRAME_SIZE {
                    let g = start_gain + (end_gain - start_gain) * (i as f32 * inv_n);
                    let wet = self.out_buf[i] * INV_PCM_SCALE * g;
                    let limited = if wet.abs() > 0.92 { wet.tanh() } else { wet };
                    frame[i] = limited.clamp(-1.0, 1.0);
                }
            }
            DenoiseLevel::Off => {}
        }

        vad
    }

    fn reset(&mut self) {
        self.state = DenoiseState::new();
        self.hpf.reset();
        self.first_frame = true;
        self.gate_gain = 1.0;
        self.hold_frames = 0;
        self.in_buf.fill(0.0);
        self.out_buf.fill(0.0);
    }
}

/// Hafif akış (streaming) örnek hızı dönüştürücü (16 / 44.1 / 48 / 96 kHz).
pub struct LinearResampler {
    in_rate: u32,
    out_rate: u32,
    phase: f64,
    prev_sample: f32,
    has_prev: bool,
}

impl LinearResampler {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        Self {
            in_rate: in_rate.max(8_000),
            out_rate: out_rate.max(8_000),
            phase: 0.0,
            prev_sample: 0.0,
            has_prev: false,
        }
    }

    pub fn process(&mut self, input: &[f32], output: &mut Vec<f32>) {
        if input.is_empty() {
            return;
        }
        if self.in_rate == self.out_rate {
            output.extend_from_slice(input);
            self.prev_sample = *input.last().unwrap_or(&0.0);
            self.has_prev = true;
            return;
        }

        let step = self.in_rate as f64 / self.out_rate as f64;
        let len = input.len();
        let prev = if self.has_prev {
            self.prev_sample
        } else {
            input[0]
        };

        while self.phase < len as f64 {
            let idx_floor = self.phase.floor() as isize;
            let frac = (self.phase - idx_floor as f64) as f32;
            let s0 = if idx_floor < 0 {
                prev
            } else {
                input[idx_floor as usize]
            };
            let s1_idx = (idx_floor + 1).clamp(0, (len as isize) - 1) as usize;
            let s1 = input[s1_idx];
            output.push(s0 + (s1 - s0) * frac);
            self.phase += step;
        }

        self.phase -= len as f64;
        self.prev_sample = input[len - 1];
        self.has_prev = true;
    }
}

// ============================================================================
// WASAPI COM ARAYÜZLERİ (audioclient.h — Windows 10/11 24H2 Uyumlu)
// ============================================================================

// IID_IAudioClient: {1CB9AD4C-DBFA-4C32-B178-C2F568A703B2}
const IID_IAUDIO_CLIENT: GUID = GUID {
    data1: 0x1CB9_AD4C,
    data2: 0xDBFA,
    data3: 0x4C32,
    data4: [0xB1, 0x78, 0xC2, 0xF5, 0x68, 0xA7, 0x03, 0xB2],
};

// IID_IAudioCaptureClient: {C8ADBD64-E71E-48A0-A4DE-185C395CD317}
const IID_IAUDIO_CAPTURE_CLIENT: GUID = GUID {
    data1: 0xC8AD_BD64,
    data2: 0xE71E,
    data3: 0x48A0,
    data4: [0xA4, 0xDE, 0x18, 0x5C, 0x39, 0x5C, 0xD3, 0x17],
};

// IID_IAudioRenderClient: {F294ACFC-3146-4483-A7BF-ADDCA7C260E2}
const IID_IAUDIO_RENDER_CLIENT: GUID = GUID {
    data1: 0xF294_ACFC,
    data2: 0x3146,
    data3: 0x4483,
    data4: [0xA7, 0xBF, 0xAD, 0xDC, 0xA7, 0xC2, 0x60, 0xE2],
};

// KSDATAFORMAT_SUBFORMAT_PCM: {00000001-0000-0010-8000-00AA00389B71}
const SUBFORMAT_PCM: GUID = GUID {
    data1: 0x0000_0001,
    data2: 0x0000,
    data3: 0x0010,
    data4: [0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71],
};

// KSDATAFORMAT_SUBFORMAT_IEEE_FLOAT: {00000003-0000-0010-8000-00AA00389B71}
const SUBFORMAT_IEEE_FLOAT: GUID = GUID {
    data1: 0x0000_0003,
    data2: 0x0000,
    data3: 0x0010,
    data4: [0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71],
};

const WAVE_FORMAT_PCM: u16 = 0x0001;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 0x0003;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

const AUDCLNT_SHAREMODE_SHARED: u32 = 0;
const AUDCLNT_STREAMFLAGS_EVENTCALLBACK: u32 = 0x0004_0000;
const AUDCLNT_BUFFERFLAGS_SILENT: u32 = 0x2;

#[repr(C, packed(1))]
#[derive(Clone, Copy)]
struct WaveFormatEx {
    w_format_tag: u16,
    n_channels: u16,
    n_samples_per_sec: u32,
    n_avg_bytes_per_sec: u32,
    n_block_align: u16,
    w_bits_per_sample: u16,
    cb_size: u16,
}

#[repr(C, packed(1))]
#[derive(Clone, Copy)]
struct WaveFormatExtensible {
    format: WaveFormatEx,
    w_valid_bits_per_sample: u16,
    dw_channel_mask: u32,
    sub_format: GUID,
}

#[repr(C)]
struct IUnknownVtbl {
    query_interface: *const c_void,
    add_ref: *const c_void,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct IAudioClientVtbl {
    base: IUnknownVtbl,
    initialize: unsafe extern "system" fn(
        *mut c_void,
        u32,
        u32,
        i64,
        i64,
        *const c_void,
        *const GUID,
    ) -> HRESULT,
    get_buffer_size: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    get_stream_latency: *const c_void,
    get_current_padding: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    is_format_supported: *const c_void,
    get_mix_format: unsafe extern "system" fn(*mut c_void, *mut *mut WaveFormatEx) -> HRESULT,
    get_device_period: *const c_void,
    start: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    stop: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    reset: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    set_event_handle: unsafe extern "system" fn(*mut c_void, HANDLE) -> HRESULT,
    get_service: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
struct IAudioCaptureClientVtbl {
    base: IUnknownVtbl,
    get_buffer: unsafe extern "system" fn(
        *mut c_void,
        *mut *mut u8,
        *mut u32,
        *mut u32,
        *mut u64,
        *mut u64,
    ) -> HRESULT,
    release_buffer: unsafe extern "system" fn(*mut c_void, u32) -> HRESULT,
    get_next_packet_size: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
}

#[repr(C)]
struct IAudioRenderClientVtbl {
    base: IUnknownVtbl,
    get_buffer: unsafe extern "system" fn(*mut c_void, u32, *mut *mut u8) -> HRESULT,
    release_buffer: unsafe extern "system" fn(*mut c_void, u32, u32) -> HRESULT,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SampleKind {
    F32,
    I16,
    I32,
}

#[derive(Clone, Copy, Debug)]
struct MixFormatInfo {
    sample_rate: u32,
    channels: usize,
    kind: SampleKind,
}

fn guid_eq(a: GUID, b: GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

unsafe fn parse_mix_format(ptr: *const WaveFormatEx) -> Option<MixFormatInfo> {
    if ptr.is_null() {
        return None;
    }
    let wf = std::ptr::read_unaligned(ptr);
    let tag = wf.w_format_tag;
    let channels = wf.n_channels as usize;
    let sample_rate = wf.n_samples_per_sec;
    let bits = wf.w_bits_per_sample;
    let cb = wf.cb_size;

    if channels == 0 || sample_rate < 8_000 {
        return None;
    }

    let kind = if tag == WAVE_FORMAT_IEEE_FLOAT && bits == 32 {
        SampleKind::F32
    } else if tag == WAVE_FORMAT_PCM && bits == 16 {
        SampleKind::I16
    } else if tag == WAVE_FORMAT_PCM && bits == 32 {
        SampleKind::I32
    } else if tag == WAVE_FORMAT_EXTENSIBLE && cb >= 22 {
        let ext = std::ptr::read_unaligned(ptr as *const WaveFormatExtensible);
        if guid_eq(ext.sub_format, SUBFORMAT_IEEE_FLOAT) && bits == 32 {
            SampleKind::F32
        } else if guid_eq(ext.sub_format, SUBFORMAT_PCM) && bits == 16 {
            SampleKind::I16
        } else if guid_eq(ext.sub_format, SUBFORMAT_PCM) && bits == 32 {
            SampleKind::I32
        } else {
            return None;
        }
    } else {
        return None;
    };

    Some(MixFormatInfo {
        sample_rate,
        channels,
        kind,
    })
}

unsafe fn decode_capture_to_mono(
    data: *const u8,
    frames: usize,
    fmt: MixFormatInfo,
    silent: bool,
    out: &mut Vec<f32>,
) {
    out.clear();
    if frames == 0 {
        return;
    }
    if silent || data.is_null() {
        out.resize(frames, 0.0);
        return;
    }
    let ch = fmt.channels;
    let inv_ch = 1.0 / ch as f32;
    out.reserve(frames);
    match fmt.kind {
        SampleKind::F32 => {
            for f in 0..frames {
                let mut sum = 0.0f32;
                let base = data.add(f * ch * 4);
                for c in 0..ch {
                    let v = std::ptr::read_unaligned(base.add(c * 4) as *const f32);
                    sum += if v.is_finite() { v } else { 0.0 };
                }
                out.push((sum * inv_ch).clamp(-1.0, 1.0));
            }
        }
        SampleKind::I16 => {
            for f in 0..frames {
                let mut sum = 0.0f32;
                let base = data.add(f * ch * 2);
                for c in 0..ch {
                    let v = std::ptr::read_unaligned(base.add(c * 2) as *const i16);
                    sum += v as f32 / 32768.0;
                }
                out.push((sum * inv_ch).clamp(-1.0, 1.0));
            }
        }
        SampleKind::I32 => {
            for f in 0..frames {
                let mut sum = 0.0f32;
                let base = data.add(f * ch * 4);
                for c in 0..ch {
                    let v = std::ptr::read_unaligned(base.add(c * 4) as *const i32);
                    sum += v as f32 / 2_147_483_648.0;
                }
                out.push((sum * inv_ch).clamp(-1.0, 1.0));
            }
        }
    }
}

unsafe fn encode_mono_to_render(
    samples: &mut VecDeque<f32>,
    frames: usize,
    dst: *mut u8,
    fmt: MixFormatInfo,
) {
    let ch = fmt.channels;
    match fmt.kind {
        SampleKind::F32 => {
            for f in 0..frames {
                let s = samples.pop_front().unwrap_or(0.0).clamp(-1.0, 1.0);
                let base = dst.add(f * ch * 4);
                for c in 0..ch {
                    std::ptr::write_unaligned(base.add(c * 4) as *mut f32, s);
                }
            }
        }
        SampleKind::I16 => {
            for f in 0..frames {
                let s = samples.pop_front().unwrap_or(0.0).clamp(-1.0, 1.0);
                let v = (s * 32767.0).round() as i16;
                let base = dst.add(f * ch * 2);
                for c in 0..ch {
                    std::ptr::write_unaligned(base.add(c * 2) as *mut i16, v);
                }
            }
        }
        SampleKind::I32 => {
            for f in 0..frames {
                let s = samples.pop_front().unwrap_or(0.0).clamp(-1.0, 1.0);
                let v = (s * 2_147_483_520.0).round() as i32;
                let base = dst.add(f * ch * 4);
                for c in 0..ch {
                    std::ptr::write_unaligned(base.add(c * 4) as *mut i32, v);
                }
            }
        }
    }
}

struct BridgeTargets {
    capture_id: String,
    render_id: String,
}

/// Gerçek zamanlı WASAPI Yakalama -> AI Gürültü Engelleme -> Sanal Kablo / Kulaklık Aktarım döngüsü.
fn run_audio_bridge_loop(
    targets: BridgeTargets,
    stop_flag: Arc<AtomicBool>,
    level_atom: Arc<AtomicU8>,
    mic_muted_atom: Arc<AtomicBool>,
    vad_bits: Arc<AtomicU32>,
    stream_ready: Arc<AtomicBool>,
) {
    unsafe {
        let _ = CoInitializeEx(null_mut(), COINIT_MULTITHREADED as u32);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }

    let mut suppressor: Box<dyn NoiseSuppressor> = Box::new(RnNoiseSuppressor::new());

    while !stop_flag.load(Ordering::Acquire) {
        let ok = unsafe {
            run_single_wasapi_session(
                &targets,
                &stop_flag,
                &level_atom,
                &mic_muted_atom,
                &vad_bits,
                &stream_ready,
                suppressor.as_mut(),
            )
        };
        if stop_flag.load(Ordering::Acquire) {
            break;
        }
        // Cihaz geçici olarak koptuysa (ör. Bluetooth yeniden bağlanıyor) kısa bekle ve kurtar
        suppressor.reset();
        let wait_ms = if ok { 120 } else { 350 };
        for _ in 0..(wait_ms / 25) {
            if stop_flag.load(Ordering::Acquire) {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
    }

    vad_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
    unsafe {
        CoUninitialize();
    }
}

unsafe fn run_single_wasapi_session(
    targets: &BridgeTargets,
    stop_flag: &AtomicBool,
    level_atom: &AtomicU8,
    mic_muted_atom: &AtomicBool,
    vad_bits: &AtomicU32,
    stream_ready: &AtomicBool,
    suppressor: &mut dyn NoiseSuppressor,
) -> bool {
    let cap_dev = audio::open_mmdevice_by_id(&targets.capture_id);
    if cap_dev.is_null() {
        return false;
    }
    let ren_dev = audio::open_mmdevice_by_id(&targets.render_id);
    if ren_dev.is_null() {
        audio::release_com(cap_dev);
        return false;
    }

    let cap_client = audio::activate_mmdevice(cap_dev, &IID_IAUDIO_CLIENT);
    let ren_client = audio::activate_mmdevice(ren_dev, &IID_IAUDIO_CLIENT);
    audio::release_com(cap_dev);
    audio::release_com(ren_dev);

    if cap_client.is_null() || ren_client.is_null() {
        audio::release_com(cap_client);
        audio::release_com(ren_client);
        return false;
    }

    let cap_vtbl = &*(*(cap_client as *const *const IAudioClientVtbl));
    let ren_vtbl = &*(*(ren_client as *const *const IAudioClientVtbl));

    let mut cap_fmt_ptr: *mut WaveFormatEx = null_mut();
    let mut ren_fmt_ptr: *mut WaveFormatEx = null_mut();
    let hr_cf = (cap_vtbl.get_mix_format)(cap_client, &mut cap_fmt_ptr);
    let hr_rf = (ren_vtbl.get_mix_format)(ren_client, &mut ren_fmt_ptr);
    if hr_cf < 0 || hr_rf < 0 || cap_fmt_ptr.is_null() || ren_fmt_ptr.is_null() {
        if !cap_fmt_ptr.is_null() {
            CoTaskMemFree(cap_fmt_ptr as *const c_void);
        }
        if !ren_fmt_ptr.is_null() {
            CoTaskMemFree(ren_fmt_ptr as *const c_void);
        }
        audio::release_com(cap_client);
        audio::release_com(ren_client);
        return false;
    }

    let cap_info = match parse_mix_format(cap_fmt_ptr) {
        Some(v) => v,
        None => {
            CoTaskMemFree(cap_fmt_ptr as *const c_void);
            CoTaskMemFree(ren_fmt_ptr as *const c_void);
            audio::release_com(cap_client);
            audio::release_com(ren_client);
            return false;
        }
    };
    let ren_info = match parse_mix_format(ren_fmt_ptr) {
        Some(v) => v,
        None => {
            CoTaskMemFree(cap_fmt_ptr as *const c_void);
            CoTaskMemFree(ren_fmt_ptr as *const c_void);
            audio::release_com(cap_client);
            audio::release_com(ren_client);
            return false;
        }
    };

    // 30 ms capture / 40 ms render paylaşımlı tampon (100ns biriminde: 1 ms = 10_000)
    let hr_ci = (cap_vtbl.initialize)(
        cap_client,
        AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
        300_000,
        0,
        cap_fmt_ptr as *const c_void,
        null(),
    );
    let hr_ri = (ren_vtbl.initialize)(
        ren_client,
        AUDCLNT_SHAREMODE_SHARED,
        0,
        400_000,
        0,
        ren_fmt_ptr as *const c_void,
        null(),
    );
    CoTaskMemFree(cap_fmt_ptr as *const c_void);
    CoTaskMemFree(ren_fmt_ptr as *const c_void);

    if hr_ci < 0 || hr_ri < 0 {
        audio::release_com(cap_client);
        audio::release_com(ren_client);
        return false;
    }

    let h_event = CreateEventW(null(), 0, 0, null());
    if h_event.is_null() || (cap_vtbl.set_event_handle)(cap_client, h_event) < 0 {
        if !h_event.is_null() {
            CloseHandle(h_event);
        }
        audio::release_com(cap_client);
        audio::release_com(ren_client);
        return false;
    }

    let mut cap_svc: *mut c_void = null_mut();
    let mut ren_svc: *mut c_void = null_mut();
    let hr_cs = (cap_vtbl.get_service)(cap_client, &IID_IAUDIO_CAPTURE_CLIENT, &mut cap_svc);
    let hr_rs = (ren_vtbl.get_service)(ren_client, &IID_IAUDIO_RENDER_CLIENT, &mut ren_svc);

    let mut ren_buf_frames = 0u32;
    let hr_rb = (ren_vtbl.get_buffer_size)(ren_client, &mut ren_buf_frames);

    if hr_cs < 0
        || hr_rs < 0
        || hr_rb < 0
        || cap_svc.is_null()
        || ren_svc.is_null()
        || ren_buf_frames == 0
    {
        audio::release_com(cap_svc);
        audio::release_com(ren_svc);
        CloseHandle(h_event);
        audio::release_com(cap_client);
        audio::release_com(ren_client);
        return false;
    }

    let cap_svc_vtbl = &*(*(cap_svc as *const *const IAudioCaptureClientVtbl));
    let ren_svc_vtbl = &*(*(ren_svc as *const *const IAudioRenderClientVtbl));

    // İlk paketler gelene kadar ~12 ms sessizlik ön dolgusu (başlangıç çıtırtısını önler)
    let prefill = ((ren_info.sample_rate as usize * 12) / 1000)
        .min(ren_buf_frames as usize / 2)
        .max(1) as u32;
    let mut pre_ptr: *mut u8 = null_mut();
    if (ren_svc_vtbl.get_buffer)(ren_svc, prefill, &mut pre_ptr) >= 0 && !pre_ptr.is_null() {
        let _ = (ren_svc_vtbl.release_buffer)(ren_svc, prefill, AUDCLNT_BUFFERFLAGS_SILENT);
    }

    if (cap_vtbl.start)(cap_client) < 0 || (ren_vtbl.start)(ren_client) < 0 {
        let _ = (cap_vtbl.stop)(cap_client);
        let _ = (ren_vtbl.stop)(ren_client);
        audio::release_com(cap_svc);
        audio::release_com(ren_svc);
        CloseHandle(h_event);
        audio::release_com(cap_client);
        audio::release_com(ren_client);
        return false;
    }

    stream_ready.store(true, Ordering::Release);

    let mut in_resampler = LinearResampler::new(cap_info.sample_rate, ENGINE_SAMPLE_RATE);
    let mut out_resampler = LinearResampler::new(ENGINE_SAMPLE_RATE, ren_info.sample_rate);
    let mut cap_mono_tmp: Vec<f32> = Vec::with_capacity(2048);
    let mut resamp_48k_tmp: Vec<f32> = Vec::with_capacity(2048);
    let mut resamp_out_tmp: Vec<f32> = Vec::with_capacity(2048);
    let mut in_48k_queue: VecDeque<f32> = VecDeque::with_capacity(4096);
    let mut out_ren_queue: VecDeque<f32> = VecDeque::with_capacity(4096);
    let mut frame_48k = [0.0f32; ENGINE_FRAME_SIZE];

    // Saat kayması (clock drift) koruması: çıkış tamponunu en fazla ~45 ms tut
    let max_out_queue = ((ren_info.sample_rate as usize * 45) / 1000).max(ENGINE_FRAME_SIZE * 2);
    let trim_target = ((ren_info.sample_rate as usize * 20) / 1000).max(ENGINE_FRAME_SIZE);

    let mut session_ok = true;

    while !stop_flag.load(Ordering::Acquire) {
        let _ = WaitForSingleObject(h_event, 25);
        if stop_flag.load(Ordering::Acquire) {
            break;
        }

        // 1. Tüm gelen yakalama paketlerini boşalt
        loop {
            let mut pkt_frames = 0u32;
            if (cap_svc_vtbl.get_next_packet_size)(cap_svc, &mut pkt_frames) < 0 {
                session_ok = false;
                break;
            }
            if pkt_frames == 0 {
                break;
            }
            let mut data_ptr: *mut u8 = null_mut();
            let mut num_frames = 0u32;
            let mut flags = 0u32;
            let mut dev_pos = 0u64;
            let mut qpc_pos = 0u64;
            if (cap_svc_vtbl.get_buffer)(
                cap_svc,
                &mut data_ptr,
                &mut num_frames,
                &mut flags,
                &mut dev_pos,
                &mut qpc_pos,
            ) < 0
            {
                session_ok = false;
                break;
            }

            let silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT) != 0;
            decode_capture_to_mono(
                data_ptr as *const u8,
                num_frames as usize,
                cap_info,
                silent,
                &mut cap_mono_tmp,
            );
            let _ = (cap_svc_vtbl.release_buffer)(cap_svc, num_frames);

            resamp_48k_tmp.clear();
            in_resampler.process(&cap_mono_tmp, &mut resamp_48k_tmp);
            in_48k_queue.extend(resamp_48k_tmp.iter().copied());
        }

        if !session_ok {
            break;
        }

        // 2. 48 kHz 480 örneklik (10 ms) kareleri AI gürültü engelleyiciden geçir
        let cur_level = decode_level_u8(level_atom.load(Ordering::Relaxed));
        let muted = mic_muted_atom.load(Ordering::Relaxed);

        while in_48k_queue.len() >= ENGINE_FRAME_SIZE {
            for s in frame_48k.iter_mut() {
                *s = in_48k_queue.pop_front().unwrap_or(0.0);
            }
            if muted {
                frame_48k.fill(0.0);
                vad_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
            } else {
                let vad = suppressor.process_48k(&mut frame_48k, cur_level);
                vad_bits.store(vad.to_bits(), Ordering::Relaxed);
            }

            resamp_out_tmp.clear();
            out_resampler.process(&frame_48k, &mut resamp_out_tmp);
            out_ren_queue.extend(resamp_out_tmp.iter().copied());
        }

        // 3. Saat kayması varsa gecikme birikmesini engelle
        if out_ren_queue.len() > max_out_queue {
            let excess = out_ren_queue.len() - trim_target;
            out_ren_queue.drain(..excess);
        }

        // 4. Temizlenmiş sesi hedef Render uç noktasına (VB-CABLE Input veya test hoparlörü) yaz
        if !out_ren_queue.is_empty() {
            let mut padding = 0u32;
            if (ren_vtbl.get_current_padding)(ren_client, &mut padding) < 0 {
                session_ok = false;
                break;
            }
            let avail = ren_buf_frames.saturating_sub(padding) as usize;
            let to_write = avail.min(out_ren_queue.len());
            if to_write > 0 {
                let mut dst_ptr: *mut u8 = null_mut();
                if (ren_svc_vtbl.get_buffer)(ren_svc, to_write as u32, &mut dst_ptr) < 0 {
                    session_ok = false;
                    break;
                }
                if !dst_ptr.is_null() {
                    encode_mono_to_render(&mut out_ren_queue, to_write, dst_ptr, ren_info);
                }
                if (ren_svc_vtbl.release_buffer)(ren_svc, to_write as u32, 0) < 0 {
                    session_ok = false;
                    break;
                }
            }
        }
    }

    let _ = (cap_vtbl.stop)(cap_client);
    let _ = (ren_vtbl.stop)(ren_client);
    let _ = (cap_vtbl.reset)(cap_client);
    let _ = (ren_vtbl.reset)(ren_client);
    audio::release_com(cap_svc);
    audio::release_com(ren_svc);
    CloseHandle(h_event);
    audio::release_com(cap_client);
    audio::release_com(ren_client);

    session_ok
}

fn encode_level_u8(level: DenoiseLevel) -> u8 {
    match level {
        DenoiseLevel::Off => 0,
        DenoiseLevel::Medium => 1,
        DenoiseLevel::High => 2,
    }
}

fn decode_level_u8(v: u8) -> DenoiseLevel {
    match v {
        1 => DenoiseLevel::Medium,
        2 => DenoiseLevel::High,
        _ => DenoiseLevel::Off,
    }
}

// ============================================================================
// İLK SEFERE MAHSUS OTOMATİK VB-CABLE KURULUMU (Saf Rust ZIP + WinHTTP + UAC)
// ============================================================================

fn resolve_vbcable_zip_url() -> String {
    if let Ok(html_bytes) = updater::winhttp_get_bytes(VBCABLE_PAGE_URL) {
        let html = String::from_utf8_lossy(&html_bytes);
        let prefix = "https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack";
        if let Some(start) = html.find(prefix) {
            let rest = &html[start..];
            if let Some(end) = rest.find(".zip") {
                let candidate = &rest[..end + 4];
                if candidate.len() <= 128
                    && candidate
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || ":/._-".contains(c))
                {
                    return candidate.to_string();
                }
            }
        }
    }
    VBCABLE_FALLBACK_ZIP_URL.to_string()
}

fn read_u16_le(data: &[u8], off: usize) -> Option<u16> {
    let b = data.get(off..off + 2)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

fn read_u32_le(data: &[u8], off: usize) -> Option<u32> {
    let b = data.get(off..off + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Saf Rust ZIP açıcı (Store=0 ve Deflate=8, Central Directory tabanlı, Zip-Slip korumalı).
/// PowerShell veya harici araç çağırmadan `flate2` ile düz klasöre çıkarır.
fn extract_zip_flat_safe(zip_bytes: &[u8], dest_dir: &Path) -> Result<(), String> {
    if zip_bytes.len() < 22 || &zip_bytes[..2] != b"PK" {
        return Err("Geçersiz ZIP arşivi".to_string());
    }

    // End of Central Directory (EOCD) imzasını (0x06054b50) sondan ara
    let search_start = zip_bytes.len().saturating_sub(65_557);
    let mut eocd_off = None;
    for i in (search_start..=zip_bytes.len() - 22).rev() {
        if read_u32_le(zip_bytes, i) == Some(0x0605_4b50) {
            eocd_off = Some(i);
            break;
        }
    }
    let eocd = eocd_off.ok_or_else(|| "ZIP dizini bulunamadı".to_string())?;
    let total_entries = read_u16_le(zip_bytes, eocd + 10).unwrap_or(0) as usize;
    let cd_size = read_u32_le(zip_bytes, eocd + 12).unwrap_or(0) as usize;
    let cd_offset = read_u32_le(zip_bytes, eocd + 16).unwrap_or(0) as usize;

    if cd_offset + cd_size > zip_bytes.len() || total_entries == 0 || total_entries > 256 {
        return Err("ZIP giriş sayısı geçersiz".to_string());
    }

    fs::create_dir_all(dest_dir).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;

    let mut pos = cd_offset;
    for _ in 0..total_entries {
        if read_u32_le(zip_bytes, pos) != Some(0x0201_4b50) {
            return Err("ZIP merkezi kayıt bozuk".to_string());
        }
        let method = read_u16_le(zip_bytes, pos + 10).unwrap_or(99);
        let comp_size = read_u32_le(zip_bytes, pos + 20).unwrap_or(0) as usize;
        let uncomp_size = read_u32_le(zip_bytes, pos + 24).unwrap_or(0) as usize;
        let name_len = read_u16_le(zip_bytes, pos + 28).unwrap_or(0) as usize;
        let extra_len = read_u16_le(zip_bytes, pos + 30).unwrap_or(0) as usize;
        let comment_len = read_u16_le(zip_bytes, pos + 32).unwrap_or(0) as usize;
        let local_off = read_u32_le(zip_bytes, pos + 42).unwrap_or(0) as usize;

        let name_bytes = zip_bytes
            .get(pos + 46..pos + 46 + name_len)
            .ok_or_else(|| "ZIP dosya adı eksik".to_string())?;
        let name = String::from_utf8_lossy(name_bytes).to_string();
        pos += 46 + name_len + extra_len + comment_len;

        // Dizin girişlerini atla
        if name.ends_with('/') || name.ends_with('\\') {
            continue;
        }
        // Zip-Slip güvenlik kontrolü: yalnızca düz dosya adları kabul edilir
        if name.is_empty()
            || name.contains("..")
            || name.contains('/')
            || name.contains('\\')
            || name.contains(':')
        {
            return Err("Güvenli olmayan ZIP dosya yolu".to_string());
        }
        if uncomp_size > 16 * 1024 * 1024 {
            return Err("Beklenmeyen dosya boyutu".to_string());
        }

        if read_u32_le(zip_bytes, local_off) != Some(0x0403_4b50) {
            return Err("Yerel ZIP başlığı bozuk".to_string());
        }
        let l_name_len = read_u16_le(zip_bytes, local_off + 26).unwrap_or(0) as usize;
        let l_extra_len = read_u16_le(zip_bytes, local_off + 28).unwrap_or(0) as usize;
        let data_start = local_off + 30 + l_name_len + l_extra_len;
        let comp_slice = zip_bytes
            .get(data_start..data_start + comp_size)
            .ok_or_else(|| "ZIP veri aralığı taşması".to_string())?;

        let content = match method {
            0 => comp_slice.to_vec(),
            8 => {
                let mut dec = DeflateDecoder::new(comp_slice);
                let mut buf = Vec::with_capacity(uncomp_size);
                dec.read_to_end(&mut buf)
                    .map_err(|e| format!("ZIP açma hatası: {e}"))?;
                buf
            }
            _ => return Err(format!("Desteklenmeyen sıkıştırma: {method}")),
        };

        let out_path = dest_dir.join(&name);
        fs::write(&out_path, &content).map_err(|e| format!("Dosya yazılamadı: {e}"))?;
    }

    Ok(())
}

/// `VBCABLE_Setup_x64.exe -i -h` kurulumunu resmi Windows UAC ("runas") üzerinden sessizce çalıştırır.
/// Dönüş: `Ok(exit_code)` veya kullanıcı UAC'ı iptal ettiyse `Err("cancelled")`.
fn run_elevated_vbcable_setup(setup_exe: &Path, work_dir: &Path) -> Result<u32, &'static str> {
    let verb = to_wide_null("runas");
    let file = to_wide_null(&setup_exe.to_string_lossy());
    let params = to_wide_null("-i -h");
    let dir = to_wide_null(&work_dir.to_string_lossy());

    unsafe {
        let mut sei: SHELLEXECUTEINFOW = std::mem::zeroed();
        sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        sei.fMask = SEE_MASK_NOCLOSEPROCESS;
        sei.lpVerb = verb.as_ptr();
        sei.lpFile = file.as_ptr();
        sei.lpParameters = params.as_ptr();
        sei.lpDirectory = dir.as_ptr();
        sei.nShow = SW_HIDE;

        if ShellExecuteExW(&mut sei) == 0 {
            return Err("cancelled");
        }
        let mut exit_code = 0u32;
        if !sei.hProcess.is_null() {
            let _ = WaitForSingleObject(sei.hProcess, 60_000);
            let _ = GetExitCodeProcess(sei.hProcess, &mut exit_code);
            CloseHandle(sei.hProcess);
        }
        Ok(exit_code)
    }
}

// ============================================================================
// SİSTEM ÇAPINDA DENOISE CONTROLLER (Otomatik İlk Kurulum & Çökme Koruması)
// ============================================================================

#[derive(Clone, Debug)]
pub struct DenoiseSnapshot {
    pub level: DenoiseLevel,
    pub active: bool,
    pub installing: bool,
    pub install_status: Option<String>,
    pub last_toast: Option<String>,
    pub version: u64,
}

struct WorkerHandle {
    stop: Arc<AtomicBool>,
    handle: JoinHandle<()>,
}

struct ControllerInner {
    level: DenoiseLevel,
    active: bool,
    installing: bool,
    install_status: Option<String>,
    last_toast: Option<String>,
    cable: Option<VirtualCablePair>,
    switched_default_to_cable: bool,
    worker: Option<WorkerHandle>,
}

pub struct DenoiseController {
    config: Arc<Mutex<AppConfig>>,
    level_atom: Arc<AtomicU8>,
    mic_muted_atom: Arc<AtomicBool>,
    vad_bits: Arc<AtomicU32>,
    version: AtomicU64,
    inner: Mutex<ControllerInner>,
}

impl DenoiseController {
    /// Denetleyiciyi başlatır, çökme sonrası yetim kalan sanal mikrofon varsa fiziksel mikrofona
    /// geri yükler ve kullanıcı daha önce `Orta`/`Yüksek` seçtiyse aynı seviyeden otomatik devam eder.
    pub fn new(config: Arc<Mutex<AppConfig>>) -> Self {
        let initial_cfg = config.lock().unwrap().clone();
        let cable = audio::find_virtual_cable_pair();

        // Çökme / VB-CABLE PnP kurtarma:
        // 1) Varsayılan hoparlör/kulaklık çıkışı VB-CABLE sanal girişine kaydıysa anında gerçek ses çıkışına kurtar!
        let _ = audio::rescue_hijacked_default_output(None);

        // 2) Önceki oturum sanal mikrofonda takılı kaldıysa önce fiziksel mikrofonu kurtar
        if let Some(def_cap) = audio::get_default_capture_device() {
            if audio::is_virtual_audio_name(&def_cap.name) {
                if let Some(ref saved) = initial_cfg.saved_physical_mic_id {
                    let _ = audio::set_default_capture_device(saved);
                } else if let Some(phys) = audio::find_best_physical_mic(None) {
                    let _ = audio::set_default_capture_device(&phys.id);
                }
            }
        }

        let ctrl = Self {
            config,
            level_atom: Arc::new(AtomicU8::new(encode_level_u8(DenoiseLevel::Off))),
            mic_muted_atom: Arc::new(AtomicBool::new(audio::get_mic_muted().unwrap_or(false))),
            vad_bits: Arc::new(AtomicU32::new(0.0f32.to_bits())),
            version: AtomicU64::new(1),
            inner: Mutex::new(ControllerInner {
                level: DenoiseLevel::Off,
                active: false,
                installing: false,
                install_status: None,
                last_toast: None,
                cable,
                switched_default_to_cable: false,
                worker: None,
            }),
        };

        // Kullanıcı daha önce Orta veya Yüksek seçtiyse ve sanal kablo hazırsa aynı seviyeden devam et
        if initial_cfg.denoise_level.is_enabled() {
            let has_cable = ctrl.inner.lock().unwrap().cable.is_some();
            if has_cable {
                let _ = ctrl.set_level_direct(initial_cfg.denoise_level);
            } else {
                // Sanal kablo kaldırıldıysa güvenli şekilde Yok'a sıfırla
                if let Ok(mut cfg) = ctrl.config.lock() {
                    cfg.denoise_level = DenoiseLevel::Off;
                    cfg.saved_physical_mic_id = None;
                    cfg.save();
                }
            }
        } else if initial_cfg.saved_physical_mic_id.is_some() {
            if let Ok(mut cfg) = ctrl.config.lock() {
                cfg.saved_physical_mic_id = None;
                cfg.save();
            }
        }

        ctrl
    }

    /// Önizleme (`--render-preview`) modu için ses donanımına dokunmayan boş denetleyici.
    pub fn new_preview(config: Arc<Mutex<AppConfig>>, level: DenoiseLevel) -> Self {
        Self {
            config,
            level_atom: Arc::new(AtomicU8::new(encode_level_u8(level))),
            mic_muted_atom: Arc::new(AtomicBool::new(false)),
            vad_bits: Arc::new(AtomicU32::new(0.0f32.to_bits())),
            version: AtomicU64::new(1),
            inner: Mutex::new(ControllerInner {
                level,
                active: level.is_enabled(),
                installing: false,
                install_status: None,
                last_toast: None,
                cable: None,
                switched_default_to_cable: false,
                worker: None,
            }),
        }
    }

    pub fn set_mic_muted(&self, muted: bool) {
        self.mic_muted_atom.store(muted, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> DenoiseSnapshot {
        let g = self.inner.lock().unwrap();
        DenoiseSnapshot {
            level: g.level,
            active: g.active,
            installing: g.installing,
            install_status: g.install_status.clone(),
            last_toast: g.last_toast.clone(),
            version: self.version.load(Ordering::Acquire),
        }
    }

    fn set_install_progress(&self, status: Option<String>, toast: Option<String>) {
        let mut g = self.inner.lock().unwrap();
        g.install_status = status;
        if let Some(t) = toast {
            g.last_toast = Some(t);
        }
        self.version.fetch_add(1, Ordering::Release);
    }

    /// Kullanıcı `Yok` / `Orta` / `Yüksek` seçtiğinde çağrılır.
    /// Sanal ses sürücüsü (VB-CABLE) kurulu değilse ilk sefere mahsus kullanıcıyı bilgilendirir,
    /// onay verilirse arka planda indirip sessizce kurar ve seçilen seviyeyi otomatik açar.
    pub fn request_level(self: &Arc<Self>, target: DenoiseLevel, lang: Lang) {
        if target == DenoiseLevel::Off {
            let _ = self.set_level_direct(DenoiseLevel::Off);
            let mut g = self.inner.lock().unwrap();
            g.last_toast = Some(
                lang.t("Gürültü engelleme kapatıldı", "Noise suppression off")
                    .to_string(),
            );
            self.version.fetch_add(1, Ordering::Release);
            return;
        }

        // Halihazırda ilk kurulum devam ediyorsa tekrar başlatma
        {
            let g = self.inner.lock().unwrap();
            if g.installing {
                return;
            }
        }

        // Sanal kablo zaten kuruluysa anında uygula (sıfır bekleme, sıfır pencere)
        if audio::find_virtual_cable_pair().is_some() {
            match self.set_level_direct(target) {
                Ok(true) => {
                    let msg = match target {
                        DenoiseLevel::Medium => {
                            lang.t("Gürültü engelleme: Orta", "Noise suppression: Medium")
                        }
                        DenoiseLevel::High => {
                            lang.t("Gürültü engelleme: Yüksek", "Noise suppression: High")
                        }
                        DenoiseLevel::Off => {
                            lang.t("Gürültü engelleme kapatıldı", "Noise suppression off")
                        }
                    };
                    let mut g = self.inner.lock().unwrap();
                    g.last_toast = Some(msg.to_string());
                    self.version.fetch_add(1, Ordering::Release);
                }
                Err(code) => {
                    let msg = if code == "no_mic" {
                        lang.t("Fiziksel mikrofon bulunamadı", "No physical microphone found")
                    } else {
                        lang.t("Ses akışı başlatılamadı", "Failed to start audio stream")
                    };
                    let mut g = self.inner.lock().unwrap();
                    g.last_toast = Some(msg.to_string());
                    self.version.fetch_add(1, Ordering::Release);
                }
                Ok(false) => {}
            }
            return;
        }

        // İlk sefere mahsus arka planda bilgilendirme + otomatik kurulum akışı
        {
            let mut g = self.inner.lock().unwrap();
            g.installing = true;
            g.install_status = Some(
                lang.t("İlk kurulum onayı bekleniyor...", "Awaiting setup confirmation...")
                    .to_string(),
            );
            self.version.fetch_add(1, Ordering::Release);
        }

        let this = Arc::clone(self);
        thread::spawn(move || {
            this.run_first_time_setup(target, lang);
        });
    }

    fn run_first_time_setup(&self, target: DenoiseLevel, lang: Lang) {
        // 1. Kullanıcıya ilk sefere mahsus ne kurulacağını açıkça bildir
        let title_w = to_wide_null(lang.t(
            "Buds Switcher — İlk Kurulum",
            "Buds Switcher — One-Time Setup",
        ));
        let body_w = to_wide_null(lang.t(
            "Gürültü engellemenin Discord, oyunlar ve tüm uygulamalarda çalışması için ilk sefere mahsus ücretsiz ve Microsoft imzalı sanal ses sürücüsü (VB-CABLE) arka planda indirilecek ve kurulacaktır.\n\nÇıkacak Windows yönetici iznine \"Evet\" demeniz yeterlidir. Sonraki kullanımlarda tekrar sorulmaz.\n\nDevam edilsin mi?",
            "For noise suppression to work across Discord, games, and all apps, the free WHQL-signed virtual audio driver (VB-CABLE) will be downloaded and installed in the background (one-time setup).\n\nSimply click \"Yes\" on the Windows permission prompt. You won't be asked again.\n\nContinue?",
        ));
        let choice = unsafe {
            MessageBoxW(
                null_mut(),
                body_w.as_ptr(),
                title_w.as_ptr(),
                MB_OKCANCEL | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND,
            )
        };
        if choice != IDOK {
            let mut g = self.inner.lock().unwrap();
            g.installing = false;
            g.install_status = None;
            g.last_toast = Some(
                lang.t("İlk kurulum iptal edildi", "One-time setup cancelled")
                    .to_string(),
            );
            self.version.fetch_add(1, Ordering::Release);
            return;
        }

        // Kurulum öncesi mevcut hoparlör/kulaklık ve fiziksel mikrofonu kaydet
        // (Windows PnP VB-CABLE kurunca varsayılan hoparlörü CABLE Input yaparsa anında geri alacağız!)
        let prev_speaker_id = audio::get_default_physical_output_device().map(|d| d.id);
        let prev_mic_id = audio::find_best_physical_mic(None).map(|d| d.id);

        // 2. Resmi VB-CABLE paketini WinHTTP ile indir
        self.set_install_progress(
            Some(
                lang.t("İlk kurulum: İndiriliyor...", "Setup: Downloading...")
                    .to_string(),
            ),
            Some(
                lang.t(
                    "İlk kurulum: Sürücü arka planda indiriliyor...",
                    "One-time setup: Downloading driver...",
                )
                .to_string(),
            ),
        );

        let zip_url = resolve_vbcable_zip_url();
        let zip_bytes = match updater::winhttp_get_bytes(&zip_url) {
            Ok(b) if b.len() > 100_000 => b,
            _ => {
                let mut g = self.inner.lock().unwrap();
                g.installing = false;
                g.install_status = None;
                g.last_toast = Some(
                    lang.t(
                        "İndirme başarısız (internet bağlantısını kontrol edin)",
                        "Download failed (check internet connection)",
                    )
                    .to_string(),
                );
                self.version.fetch_add(1, Ordering::Release);
                return;
            }
        };

        // 3. Geçici klasöre saf Rust flate2 ile çıkar (sıfır PowerShell)
        let temp_dir = std::env::temp_dir().join("BudsSwitcher_VBCable");
        let _ = fs::remove_dir_all(&temp_dir);
        if extract_zip_flat_safe(&zip_bytes, &temp_dir).is_err() {
            let _ = fs::remove_dir_all(&temp_dir);
            let mut g = self.inner.lock().unwrap();
            g.installing = false;
            g.install_status = None;
            g.last_toast = Some(
                lang.t("Kurulum paketi açılamadı", "Failed to extract driver package")
                    .to_string(),
            );
            self.version.fetch_add(1, Ordering::Release);
            return;
        }

        let setup_exe = temp_dir.join("VBCABLE_Setup_x64.exe");
        let exe_ok = fs::read(&setup_exe)
            .map(|b| b.len() > 200_000 && b.len() < 5_000_000 && b.starts_with(b"MZ"))
            .unwrap_or(false);
        if !exe_ok {
            let _ = fs::remove_dir_all(&temp_dir);
            let mut g = self.inner.lock().unwrap();
            g.installing = false;
            g.install_status = None;
            g.last_toast = Some(
                lang.t("Kurulum dosyası doğrulanamadı", "Driver installer verification failed")
                    .to_string(),
            );
            self.version.fetch_add(1, Ordering::Release);
            return;
        }

        // 4. Resmi Windows UAC ile sessiz kurulumu çalıştır (-i -h)
        self.set_install_progress(
            Some(
                lang.t("İlk kurulum: Kuruluyor...", "Setup: Installing...")
                    .to_string(),
            ),
            Some(
                lang.t(
                    "İlk kurulum: Windows iznine Evet deyin...",
                    "One-time setup: Approve Windows prompt...",
                )
                .to_string(),
            ),
        );

        let install_res = run_elevated_vbcable_setup(&setup_exe, &temp_dir);
        let _ = fs::remove_dir_all(&temp_dir);

        if install_res.is_err() {
            let mut g = self.inner.lock().unwrap();
            g.installing = false;
            g.install_status = None;
            g.last_toast = Some(
                lang.t("Yönetici izni verilmedi (kurulum iptal)", "Admin permission cancelled")
                    .to_string(),
            );
            self.version.fetch_add(1, Ordering::Release);
            return;
        }

        // 5. Windows PnP'nin CABLE Input / CABLE Output uç noktalarını kaydetmesini bekle (en fazla 8 sn)
        self.set_install_progress(
            Some(
                lang.t("İlk kurulum: Etkinleştiriliyor...", "Setup: Activating...")
                    .to_string(),
            ),
            None,
        );

        let mut detected = None;
        for _ in 0..16 {
            // Windows PnP yeni VB-CABLE kurulumu sırasında varsayılan hoparlörü CABLE Input'a çekerse anında geri al
            if let Some(ref spk_id) = prev_speaker_id {
                if let Some(cur_out) = audio::get_default_output_name() {
                    if audio::is_virtual_cable_sink(&cur_out) {
                        let _ = audio::set_default_audio_output(spk_id);
                    }
                }
            }
            if detected.is_none() {
                if let Some(pair) = audio::find_virtual_cable_pair() {
                    detected = Some(pair);
                    // PnP bazen cihaz kaydından ~1 sn sonra hoparlörü tekrar CABLE Input'a çekebilir; kısa koruma yap
                    for _ in 0..3 {
                        thread::sleep(Duration::from_millis(400));
                        if let Some(ref spk_id) = prev_speaker_id {
                            if let Some(cur_out) = audio::get_default_output_name() {
                                if audio::is_virtual_cable_sink(&cur_out) {
                                    let _ = audio::set_default_audio_output(spk_id);
                                }
                            }
                        }
                    }
                    break;
                }
            }
            thread::sleep(Duration::from_millis(500));
        }

        // Son güvenlik kontrolü: hoparlör/kulaklık çıkışı kesinlikle gerçek cihazda kalsın
        if let Some(ref spk_id) = prev_speaker_id {
            if let Some(cur_out) = audio::get_default_output_name() {
                if audio::is_virtual_cable_sink(&cur_out) {
                    let _ = audio::set_default_audio_output(spk_id);
                }
            }
        } else {
            let _ = audio::rescue_hijacked_default_output(None);
        }
        // Kurulum sırasında kaydettiğimiz gerçek fiziksel mikrofonu garanti altına al
        if let Some(ref mic_id) = prev_mic_id {
            if let Ok(mut cfg) = self.config.lock() {
                if cfg.saved_physical_mic_id.is_none() {
                    cfg.saved_physical_mic_id = Some(mic_id.clone());
                    cfg.save();
                }
            }
        }

        {
            let mut g = self.inner.lock().unwrap();
            g.installing = false;
            g.install_status = None;
            g.cable = detected.clone();
            self.version.fetch_add(1, Ordering::Release);
        }

        if detected.is_some() {
            // 6. Sanal kablo hazır: tıklanan Orta / Yüksek seviyesini anında etkinleştir!
            match self.set_level_direct(target) {
                Ok(true) => {
                    let mut g = self.inner.lock().unwrap();
                    g.last_toast = Some(
                        lang.t(
                            "Kurulum tamamlandı • Gürültü engelleme aktif",
                            "Setup complete • Noise suppression active",
                        )
                        .to_string(),
                    );
                    self.version.fetch_add(1, Ordering::Release);
                }
                _ => {
                    let mut g = self.inner.lock().unwrap();
                    g.last_toast = Some(
                        lang.t(
                            "Sürücü kuruldu • Tekrar seçerek etkinleştirin",
                            "Driver installed • Click level again to enable",
                        )
                        .to_string(),
                    );
                    self.version.fetch_add(1, Ordering::Release);
                }
            }
        } else {
            // Sürücü kuruldu ama Windows yeni ses cihazı için yeniden başlatma istiyor
            if let Ok(mut cfg) = self.config.lock() {
                cfg.denoise_level = target;
                cfg.save();
            }
            let mut g = self.inner.lock().unwrap();
            g.last_toast = Some(
                lang.t(
                    "Sürücü kuruldu • Aktif olması için PC'yi yeniden başlatın",
                    "Driver installed • Reboot PC once to activate",
                )
                .to_string(),
            );
            self.version.fetch_add(1, Ordering::Release);
        }
    }

    fn set_level_direct(&self, new_level: DenoiseLevel) -> Result<bool, &'static str> {
        self.level_atom
            .store(encode_level_u8(new_level), Ordering::Release);

        let mut g = self.inner.lock().unwrap();

        if new_level == DenoiseLevel::Off {
            g.level = DenoiseLevel::Off;
            self.stop_worker_and_restore_locked(&mut g, true);
            self.save_level_config(DenoiseLevel::Off);
            self.version.fetch_add(1, Ordering::Release);
            return Ok(true);
        }

        // Sistem çapında Orta/Yüksek zaten aktifse sadece atomic seviyeyi değiştirmek yeterli (sıfır kesinti!)
        if g.active && g.worker.is_some() {
            g.level = new_level;
            self.save_level_config(new_level);
            self.version.fetch_add(1, Ordering::Release);
            return Ok(true);
        }

        g.cable = audio::find_virtual_cable_pair();
        let cable = match g.cable.clone() {
            Some(c) => c,
            None => {
                g.level = DenoiseLevel::Off;
                g.active = false;
                self.version.fetch_add(1, Ordering::Release);
                return Ok(false);
            }
        };

        let saved_id = self.config.lock().unwrap().saved_physical_mic_id.clone();
        let phys_mic = match audio::find_best_physical_mic(saved_id.as_deref()) {
            Some(m) => m,
            None => {
                g.level = DenoiseLevel::Off;
                g.active = false;
                self.version.fetch_add(1, Ordering::Release);
                return Err("no_mic");
            }
        };

        // Çökme koruması: varsayılan mikrofonu değiştirmeden ÖNCE fiziksel mikrofon ID'sini diske yaz
        if let Ok(mut cfg) = self.config.lock() {
            cfg.saved_physical_mic_id = Some(phys_mic.id.clone());
            cfg.denoise_level = new_level;
            cfg.save();
        }

        let ready = self.spawn_worker_locked(
            &mut g,
            BridgeTargets {
                capture_id: phys_mic.id.clone(),
                render_id: cable.render_id.clone(),
            },
        );
        if !ready {
            g.level = DenoiseLevel::Off;
            self.stop_worker_and_restore_locked(&mut g, true);
            self.version.fetch_add(1, Ordering::Release);
            return Err("stream_failed");
        }

        if audio::set_default_capture_device(&cable.capture_id) {
            g.switched_default_to_cable = true;
        }
        // Sanal kablo açılırken varsayılan hoparlörün asla CABLE Input'a kaymadığını garanti et
        let _ = audio::rescue_hijacked_default_output(None);
        g.level = new_level;
        g.active = true;
        self.version.fetch_add(1, Ordering::Release);
        Ok(true)
    }

    /// Çıkışta veya Windows kapanırken (`WM_QUERYENDSESSION`) ses thread'ini durdurur ve
    /// orijinal fiziksel mikrofonu eksiksiz geri yükler (seçilen seviyeyi korur).
    pub fn shutdown(&self) {
        let mut g = self.inner.lock().unwrap();
        self.stop_worker_and_restore_locked(&mut g, true);
        self.version.fetch_add(1, Ordering::Release);
    }

    fn save_level_config(&self, level: DenoiseLevel) {
        if let Ok(mut cfg) = self.config.lock() {
            cfg.denoise_level = level;
            if level == DenoiseLevel::Off {
                cfg.saved_physical_mic_id = None;
            }
            cfg.save();
        }
    }

    fn spawn_worker_locked(&self, g: &mut ControllerInner, targets: BridgeTargets) -> bool {
        if let Some(prev) = g.worker.take() {
            prev.stop.store(true, Ordering::Release);
            let _ = prev.handle.join();
        }
        let stop = Arc::new(AtomicBool::new(false));
        let ready = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let ready_bg = Arc::clone(&ready);
        let level_bg = Arc::clone(&self.level_atom);
        let muted_bg = Arc::clone(&self.mic_muted_atom);
        let vad_bg = Arc::clone(&self.vad_bits);

        let handle = thread::spawn(move || {
            run_audio_bridge_loop(targets, stop_bg, level_bg, muted_bg, vad_bg, ready_bg);
        });

        for _ in 0..15 {
            if ready.load(Ordering::Acquire) {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let started = ready.load(Ordering::Acquire);
        g.worker = Some(WorkerHandle { stop, handle });
        started
    }

    fn stop_worker_and_restore_locked(&self, g: &mut ControllerInner, clear_saved_id: bool) {
        if let Some(w) = g.worker.take() {
            w.stop.store(true, Ordering::Release);
            let _ = w.handle.join();
        }
        g.active = false;

        let saved_id = self.config.lock().unwrap().saved_physical_mic_id.clone();
        let need_restore = g.switched_default_to_cable
            || audio::get_default_capture_device()
                .map(|d| audio::is_virtual_audio_name(&d.name))
                .unwrap_or(false);

        if need_restore {
            if let Some(ref sid) = saved_id {
                let _ = audio::set_default_capture_device(sid);
            } else if let Some(phys) = audio::find_best_physical_mic(None) {
                let _ = audio::set_default_capture_device(&phys.id);
            }
        }
        g.switched_default_to_cable = false;

        if clear_saved_id && saved_id.is_some() {
            if let Ok(mut cfg) = self.config.lock() {
                cfg.saved_physical_mic_id = None;
                cfg.save();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(samples: &[f32]) -> f32 {
        let sum_sq: f32 = samples.iter().map(|&x| x * x).sum();
        (sum_sq / samples.len().max(1) as f32).sqrt()
    }

    #[test]
    fn waveformat_abi_sizes_match_windows_mmreg() {
        assert_eq!(std::mem::size_of::<WaveFormatEx>(), 18);
        assert_eq!(std::mem::size_of::<WaveFormatExtensible>(), 40);
    }

    #[test]
    fn pure_rust_zip_extractor_handles_deflate_and_rejects_zip_slip() {
        use flate2::{write::DeflateEncoder, Compression};
        use std::io::Write;

        let build_zip = |entry_name: &str, payload: &[u8]| -> Vec<u8> {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            enc.write_all(payload).unwrap();
            let comp = enc.finish().unwrap();
            let mut zip = Vec::new();
            // Local file header
            zip.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            zip.extend_from_slice(&20u16.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&8u16.to_le_bytes()); // Deflate
            zip.extend_from_slice(&0u32.to_le_bytes());
            zip.extend_from_slice(&0u32.to_le_bytes());
            zip.extend_from_slice(&(comp.len() as u32).to_le_bytes());
            zip.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            zip.extend_from_slice(&(entry_name.len() as u16).to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(entry_name.as_bytes());
            zip.extend_from_slice(&comp);

            let cd_off = zip.len() as u32;
            // Central directory header
            zip.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            zip.extend_from_slice(&20u16.to_le_bytes());
            zip.extend_from_slice(&20u16.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&8u16.to_le_bytes());
            zip.extend_from_slice(&0u32.to_le_bytes());
            zip.extend_from_slice(&0u32.to_le_bytes());
            zip.extend_from_slice(&(comp.len() as u32).to_le_bytes());
            zip.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            zip.extend_from_slice(&(entry_name.len() as u16).to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&0u32.to_le_bytes());
            zip.extend_from_slice(&0u32.to_le_bytes());
            zip.extend_from_slice(entry_name.as_bytes());
            let cd_size = zip.len() as u32 - cd_off;

            // EOCD
            zip.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&1u16.to_le_bytes());
            zip.extend_from_slice(&1u16.to_le_bytes());
            zip.extend_from_slice(&cd_size.to_le_bytes());
            zip.extend_from_slice(&cd_off.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip
        };

        let tmp = std::env::temp_dir().join("buds_switcher_zip_unit_test");
        let _ = fs::remove_dir_all(&tmp);
        let good = build_zip("hello.txt", b"Buds Switcher AI Denoise OK!");
        extract_zip_flat_safe(&good, &tmp).expect("valid zip should extract");
        assert_eq!(
            fs::read(tmp.join("hello.txt")).unwrap(),
            b"Buds Switcher AI Denoise OK!"
        );

        let evil = build_zip("../evil.txt", b"nope");
        assert!(extract_zip_flat_safe(&evil, &tmp).is_err());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rnnoise_suppresses_realistic_fan_and_room_noise_medium_and_high() {
        let mut seed: u32 = 0x1234_5678;
        let mut lp = 0.0f32;
        let mut sample_idx = 0usize;
        let mut next_fan_noise = || -> f32 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let white = ((seed >> 8) as f32 / ((1u32 << 24) as f32)) * 2.0 - 1.0;
            lp = lp * 0.85 + white * 0.15;
            let t = sample_idx as f32 / ENGINE_SAMPLE_RATE as f32;
            sample_idx += 1;
            let hum = 0.025 * (2.0 * std::f32::consts::PI * 110.0 * t).sin()
                + 0.015 * (2.0 * std::f32::consts::PI * 220.0 * t).sin();
            (lp * 0.14 + hum).clamp(-1.0, 1.0)
        };

        let mut med_sup = RnNoiseSuppressor::new();
        let mut high_sup = RnNoiseSuppressor::new();

        let mut raw_energy = 0.0f32;
        let mut med_energy = 0.0f32;
        let mut high_energy = 0.0f32;
        let mut avg_vad = 0.0f32;
        let mut counted = 0usize;

        for frame_idx in 0..100 {
            let mut raw = [0.0f32; ENGINE_FRAME_SIZE];
            for s in raw.iter_mut() {
                *s = next_fan_noise();
            }
            let mut f_med = raw;
            let mut f_high = raw;

            let vad_m = med_sup.process_48k(&mut f_med, DenoiseLevel::Medium);
            let _vad_h = high_sup.process_48k(&mut f_high, DenoiseLevel::High);

            assert!(f_med.iter().all(|x| x.is_finite()));
            assert!(f_high.iter().all(|x| x.is_finite()));

            if frame_idx >= 40 {
                raw_energy += rms(&raw);
                med_energy += rms(&f_med);
                high_energy += rms(&f_high);
                avg_vad += vad_m;
                counted += 1;
            }
        }

        let avg_raw = raw_energy / counted as f32;
        let avg_med = med_energy / counted as f32;
        let avg_high = high_energy / counted as f32;
        let mean_vad = avg_vad / counted as f32;
        println!(
            "Fan noise benchmark: raw={avg_raw:.5}, med={avg_med:.5} (-{:.1} dB), high={avg_high:.5} (-{:.1} dB), vad={mean_vad:.3}",
            20.0 * (avg_raw / avg_med.max(1e-7)).log10(),
            20.0 * (avg_raw / avg_high.max(1e-7)).log10(),
        );

        assert!(avg_med < avg_raw * 0.45);
        assert!(avg_high < avg_med * 0.65);
    }

    #[test]
    fn off_level_is_bit_exact_passthrough() {
        let mut sup = RnNoiseSuppressor::new();
        let orig = [0.25f32; ENGINE_FRAME_SIZE];
        let mut frame = orig;
        let vad = sup.process_48k(&mut frame, DenoiseLevel::Off);
        assert_eq!(vad, 1.0);
        assert_eq!(frame, orig);
    }

    #[test]
    fn resampler_16k_and_44k1_to_48k_preserves_length_and_signal() {
        let mut r16 = LinearResampler::new(16_000, 48_000);
        let src16: Vec<f32> = (0..16_000)
            .map(|i| (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 16_000.0).sin() * 0.5)
            .collect();
        let mut out48 = Vec::new();
        for chunk in src16.chunks(320) {
            r16.process(chunk, &mut out48);
        }
        assert!((out48.len() as isize - 48_000).abs() <= 4);
        assert!(rms(&out48) > 0.30);

        let mut r44 = LinearResampler::new(44_100, 48_000);
        let src44: Vec<f32> = (0..44_100)
            .map(|i| (2.0 * std::f32::consts::PI * 300.0 * i as f32 / 44_100.0).sin() * 0.5)
            .collect();
        let mut out48b = Vec::new();
        for chunk in src44.chunks(441) {
            r44.process(chunk, &mut out48b);
        }
        assert!((out48b.len() as isize - 48_000).abs() <= 4);
        assert!(rms(&out48b) > 0.30);
    }
}
