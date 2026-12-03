use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows_sys::core::{GUID, HRESULT};
use windows_sys::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};

// CLSID_MMDeviceEnumerator: {BCDE0395-E52F-467C-8E3D-C4579291692E}
const CLSID_MM_DEVICE_ENUMERATOR: GUID = GUID {
    data1: 0xBCDE_0395,
    data2: 0xE52F,
    data3: 0x467C,
    data4: [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E],
};

// IID_IMMDeviceEnumerator: {A95664D2-9614-4F35-A746-DE8DB63617E6}
const IID_IMM_DEVICE_ENUMERATOR: GUID = GUID {
    data1: 0xA956_64D2,
    data2: 0x9614,
    data3: 0x4F35,
    data4: [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6],
};

// IID_IAudioEndpointVolume: {5CDF2C82-841E-4546-9722-0CF74078229A}
const IID_IAUDIO_ENDPOINT_VOLUME: GUID = GUID {
    data1: 0x5CDF_2C82,
    data2: 0x841E,
    data3: 0x4546,
    data4: [0x97, 0x22, 0x0C, 0xF7, 0x40, 0x78, 0x22, 0x9A],
};

const E_RENDER: u32 = 0;
const E_MULTIMEDIA: u32 = 1;

#[repr(C)]
struct IUnknownVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct IMMDeviceEnumeratorVtbl {
    base: IUnknownVtbl,
    enum_audio_endpoints: unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> HRESULT,
    get_default_audio_endpoint: unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
struct IMMDeviceVtbl {
    base: IUnknownVtbl,
    activate: unsafe extern "system" fn(*mut c_void, *const GUID, u32, *mut c_void, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
struct IAudioEndpointVolumeVtbl {
    base: IUnknownVtbl,
    register_control_change_notify: *const c_void,
    unregister_control_change_notify: *const c_void,
    get_channel_count: *const c_void,
    set_master_volume_level: *const c_void,
    set_master_volume_level_scalar: unsafe extern "system" fn(*mut c_void, f32, *const GUID) -> HRESULT,
    get_master_volume_level: *const c_void,
    get_master_volume_level_scalar: unsafe extern "system" fn(*mut c_void, *mut f32) -> HRESULT,
    set_channel_volume_level: *const c_void,
    set_channel_volume_level_scalar: *const c_void,
    get_channel_volume_level: *const c_void,
    get_channel_volume_level_scalar: *const c_void,
    set_mute: unsafe extern "system" fn(*mut c_void, i32, *const GUID) -> HRESULT,
    get_mute: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
}

#[derive(Clone, Copy, Debug)]
pub struct AudioState {
    pub volume: f32,
    pub muted: bool,
}

unsafe fn release_com(ptr: *mut c_void) {
    if !ptr.is_null() {
        let vtbl = *(ptr as *const *const IUnknownVtbl);
        ((*vtbl).release)(ptr);
    }
}

fn with_endpoint_volume<F, R>(f: F) -> Option<R>
where
    F: FnOnce(*mut c_void, &IAudioEndpointVolumeVtbl) -> Option<R>,
{
    unsafe {
        let _ = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32);

        let mut enumerator: *mut c_void = null_mut();
        let hr = CoCreateInstance(
            &CLSID_MM_DEVICE_ENUMERATOR,
            null_mut(),
            CLSCTX_ALL,
            &IID_IMM_DEVICE_ENUMERATOR,
            &mut enumerator,
        );
        if hr < 0 || enumerator.is_null() {
            return None;
        }

        let enum_vtbl = &*(*(enumerator as *const *const IMMDeviceEnumeratorVtbl));
        let mut device: *mut c_void = null_mut();
        let hr = (enum_vtbl.get_default_audio_endpoint)(
            enumerator,
            E_RENDER,
            E_MULTIMEDIA,
            &mut device,
        );
        if hr < 0 || device.is_null() {
            release_com(enumerator);
            return None;
        }

        let dev_vtbl = &*(*(device as *const *const IMMDeviceVtbl));
        let mut endpoint_vol: *mut c_void = null_mut();
        let hr = (dev_vtbl.activate)(
            device,
            &IID_IAUDIO_ENDPOINT_VOLUME,
            CLSCTX_ALL,
            null_mut(),
            &mut endpoint_vol,
        );

        let result = if hr >= 0 && !endpoint_vol.is_null() {
            let vol_vtbl = &*(*(endpoint_vol as *const *const IAudioEndpointVolumeVtbl));
            let res = f(endpoint_vol, vol_vtbl);
            release_com(endpoint_vol);
            res
        } else {
            None
        };

        release_com(device);
        release_com(enumerator);
        result
    }
}

pub fn get_audio_state() -> Option<AudioState> {
    with_endpoint_volume(|ptr, vtbl| unsafe {
        let mut vol = 0.0f32;
        let mut muted = 0i32;
        let hr1 = (vtbl.get_master_volume_level_scalar)(ptr, &mut vol);
        let hr2 = (vtbl.get_mute)(ptr, &mut muted);
        if hr1 >= 0 && hr2 >= 0 {
            Some(AudioState {
                volume: vol.clamp(0.0, 1.0),
                muted: muted != 0,
            })
        } else {
            None
        }
    })
}

pub fn set_master_volume(level: f32) -> bool {
    let clamped = level.clamp(0.0, 1.0);
    with_endpoint_volume(|ptr, vtbl| unsafe {
        let hr = (vtbl.set_master_volume_level_scalar)(ptr, clamped, null());
        Some(hr >= 0)
    })
    .unwrap_or(false)
}

pub fn set_master_mute(muted: bool) -> bool {
    with_endpoint_volume(|ptr, vtbl| unsafe {
        let hr = (vtbl.set_mute)(ptr, if muted { 1 } else { 0 }, null());
        Some(hr >= 0)
    })
    .unwrap_or(false)
}
