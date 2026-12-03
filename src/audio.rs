use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows_sys::core::{GUID, HRESULT};
use windows_sys::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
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

// CLSID_CPolicyConfigClient: {870AF99C-171D-4F9E-AF0D-E63DF40C2BC9}
const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID {
    data1: 0x870A_F99C,
    data2: 0x171D,
    data3: 0x4F9E,
    data4: [0xAF, 0x0D, 0xE6, 0x3D, 0xF4, 0x0C, 0x2B, 0xC9],
};

// IID_IPolicyConfig (Win7/10/11): {F8679F50-850A-41CF-9C72-430F290290C8}
const IID_IPOLICY_CONFIG: GUID = GUID {
    data1: 0xF867_9F50,
    data2: 0x850A,
    data3: 0x41CF,
    data4: [0x9C, 0x72, 0x43, 0x0F, 0x29, 0x02, 0x90, 0xC8],
};

// PKEY_Device_FriendlyName: {A45C254E-DF1C-4EFD-8020-67D146A850E0}, pid = 14
#[repr(C)]
struct PropertyKey {
    fmtid: GUID,
    pid: u32,
}

const PKEY_DEVICE_FRIENDLY_NAME: PropertyKey = PropertyKey {
    fmtid: GUID {
        data1: 0xA45C_254E,
        data2: 0xDF1C,
        data3: 0x4EFD,
        data4: [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0],
    },
    pid: 14,
};

#[repr(C)]
struct PropVariantRaw {
    vt: u16,
    w_reserved1: u16,
    w_reserved2: u16,
    w_reserved3: u16,
    ptr: *mut u16,
    pad: usize,
}

const VT_LPWSTR: u16 = 31;
const DEVICE_STATE_ACTIVE: u32 = 0x0000_0001;
const STGM_READ: u32 = 0;

const E_RENDER: u32 = 0;
const E_CAPTURE: u32 = 1;
const E_CONSOLE: u32 = 0;
const E_MULTIMEDIA: u32 = 1;
const E_COMMUNICATIONS: u32 = 2;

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
struct IMMDeviceCollectionVtbl {
    base: IUnknownVtbl,
    get_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    item: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
struct IMMDeviceVtbl {
    base: IUnknownVtbl,
    activate: unsafe extern "system" fn(*mut c_void, *const GUID, u32, *mut c_void, *mut *mut c_void) -> HRESULT,
    open_property_store: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT,
    get_id: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> HRESULT,
}

#[repr(C)]
struct IPropertyStoreVtbl {
    base: IUnknownVtbl,
    get_count: *const c_void,
    get_at: *const c_void,
    get_value: unsafe extern "system" fn(*mut c_void, *const PropertyKey, *mut PropVariantRaw) -> HRESULT,
}

#[repr(C)]
struct IPolicyConfigVtbl {
    base: IUnknownVtbl,
    get_mix_format: *const c_void,
    get_device_format: *const c_void,
    reset_device_format: *const c_void,
    set_device_format: *const c_void,
    get_processing_period: *const c_void,
    set_processing_period: *const c_void,
    get_share_mode: *const c_void,
    set_share_mode: *const c_void,
    get_property_value: *const c_void,
    set_property_value: *const c_void,
    set_default_endpoint: unsafe extern "system" fn(*mut c_void, *const u16, u32) -> HRESULT,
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

fn with_endpoint_volume<F, R>(data_flow: u32, role: u32, f: F) -> Option<R>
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
            data_flow,
            role,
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
    with_endpoint_volume(E_RENDER, E_MULTIMEDIA, |ptr, vtbl| unsafe {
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
    with_endpoint_volume(E_RENDER, E_MULTIMEDIA, |ptr, vtbl| unsafe {
        let hr = (vtbl.set_master_volume_level_scalar)(ptr, clamped, null());
        Some(hr >= 0)
    })
    .unwrap_or(false)
}

pub fn set_master_mute(muted: bool) -> bool {
    with_endpoint_volume(E_RENDER, E_MULTIMEDIA, |ptr, vtbl| unsafe {
        let hr = (vtbl.set_mute)(ptr, if muted { 1 } else { 0 }, null());
        Some(hr >= 0)
    })
    .unwrap_or(false)
}

/// Varsayılan iletişim/sistem mikrofonunun sessiz (mute) durumunu okur.
pub fn get_mic_muted() -> Option<bool> {
    let read = |role: u32| {
        with_endpoint_volume(E_CAPTURE, role, |ptr, vtbl| unsafe {
            let mut muted = 0i32;
            let hr = (vtbl.get_mute)(ptr, &mut muted);
            if hr >= 0 {
                Some(muted != 0)
            } else {
                None
            }
        })
    };
    read(E_COMMUNICATIONS).or_else(|| read(E_MULTIMEDIA))
}

/// Varsayılan iletişim ve multimedya mikrofonunu gerçek anlamda susturur veya açar.
pub fn set_mic_mute(muted: bool) -> bool {
    let flag = if muted { 1 } else { 0 };
    let mut ok = false;
    for role in [E_COMMUNICATIONS, E_MULTIMEDIA] {
        if with_endpoint_volume(E_CAPTURE, role, |ptr, vtbl| unsafe {
            Some((vtbl.set_mute)(ptr, flag, null()) >= 0)
        })
        .unwrap_or(false)
        {
            ok = true;
        }
    }
    ok
}

#[derive(Clone, Debug)]
pub struct AudioOutputDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

unsafe fn pwstr_to_string_and_free(ptr: *mut u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while len < 512 && *ptr.add(len) != 0 {
        len += 1;
    }
    let slice = std::slice::from_raw_parts(ptr, len);
    let s = String::from_utf16_lossy(slice);
    CoTaskMemFree(ptr as *const c_void);
    s
}

unsafe fn read_device_id(dev: *mut c_void) -> String {
    let dev_vtbl = &*(*(dev as *const *const IMMDeviceVtbl));
    let mut id_ptr: *mut u16 = null_mut();
    if (dev_vtbl.get_id)(dev, &mut id_ptr) >= 0 && !id_ptr.is_null() {
        pwstr_to_string_and_free(id_ptr)
    } else {
        String::new()
    }
}

unsafe fn read_device_friendly_name(dev: *mut c_void) -> String {
    let dev_vtbl = &*(*(dev as *const *const IMMDeviceVtbl));
    let mut store: *mut c_void = null_mut();
    if (dev_vtbl.open_property_store)(dev, STGM_READ, &mut store) < 0 || store.is_null() {
        return String::new();
    }
    let store_vtbl = &*(*(store as *const *const IPropertyStoreVtbl));
    let mut pv = PropVariantRaw {
        vt: 0,
        w_reserved1: 0,
        w_reserved2: 0,
        w_reserved3: 0,
        ptr: null_mut(),
        pad: 0,
    };
    let name = if (store_vtbl.get_value)(store, &PKEY_DEVICE_FRIENDLY_NAME, &mut pv) >= 0
        && pv.vt == VT_LPWSTR
        && !pv.ptr.is_null()
    {
        pwstr_to_string_and_free(pv.ptr)
    } else {
        String::new()
    };
    release_com(store);
    name
}

/// Windows'ta aktif tüm ses çıkış cihazlarını (Kulaklık, Hoparlör, Monitör) listeler.
pub fn list_audio_outputs() -> Vec<AudioOutputDevice> {
    let mut out = Vec::new();
    unsafe {
        let _ = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32);

        let mut enumerator: *mut c_void = null_mut();
        if CoCreateInstance(
            &CLSID_MM_DEVICE_ENUMERATOR,
            null_mut(),
            CLSCTX_ALL,
            &IID_IMM_DEVICE_ENUMERATOR,
            &mut enumerator,
        ) < 0
            || enumerator.is_null()
        {
            return out;
        }

        let enum_vtbl = &*(*(enumerator as *const *const IMMDeviceEnumeratorVtbl));

        let mut default_id = String::new();
        let mut def_dev: *mut c_void = null_mut();
        if (enum_vtbl.get_default_audio_endpoint)(enumerator, E_RENDER, E_MULTIMEDIA, &mut def_dev)
            >= 0
            && !def_dev.is_null()
        {
            default_id = read_device_id(def_dev);
            release_com(def_dev);
        }

        let mut coll: *mut c_void = null_mut();
        if (enum_vtbl.enum_audio_endpoints)(enumerator, E_RENDER, DEVICE_STATE_ACTIVE, &mut coll)
            >= 0
            && !coll.is_null()
        {
            let coll_vtbl = &*(*(coll as *const *const IMMDeviceCollectionVtbl));
            let mut count = 0u32;
            if (coll_vtbl.get_count)(coll, &mut count) >= 0 {
                for i in 0..count.min(32) {
                    let mut dev: *mut c_void = null_mut();
                    if (coll_vtbl.item)(coll, i, &mut dev) >= 0 && !dev.is_null() {
                        let id = read_device_id(dev);
                        let name = read_device_friendly_name(dev);
                        release_com(dev);
                        if !id.is_empty() && !name.is_empty() {
                            let is_default = id.eq_ignore_ascii_case(&default_id);
                            out.push(AudioOutputDevice {
                                id,
                                name,
                                is_default,
                            });
                        }
                    }
                }
            }
            release_com(coll);
        }

        release_com(enumerator);
    }
    out
}

pub fn get_default_output_name() -> Option<String> {
    list_audio_outputs()
        .into_iter()
        .find(|d| d.is_default)
        .map(|d| d.name)
}

/// Windows varsayılan ses çıkış cihazını (Kulaklık <-> Hoparlör) doğrudan COM IPolicyConfig ile değiştirir.
pub fn set_default_audio_output(device_id: &str) -> bool {
    if device_id.is_empty() {
        return false;
    }
    let wide: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32);
        let mut policy: *mut c_void = null_mut();
        let hr = CoCreateInstance(
            &CLSID_POLICY_CONFIG_CLIENT,
            null_mut(),
            CLSCTX_ALL,
            &IID_IPOLICY_CONFIG,
            &mut policy,
        );
        if hr < 0 || policy.is_null() {
            return false;
        }
        let vtbl = &*(*(policy as *const *const IPolicyConfigVtbl));
        let mut ok = false;
        for role in [E_CONSOLE, E_MULTIMEDIA, E_COMMUNICATIONS] {
            if (vtbl.set_default_endpoint)(policy, wide.as_ptr(), role) >= 0 {
                ok = true;
            }
        }
        release_com(policy);
        ok
    }
}

/// Bir sonraki aktif ses çıkışına (Kulaklık <-> Hoparlör / Monitör) geçer.
pub fn cycle_audio_output() -> Option<AudioOutputDevice> {
    let list = list_audio_outputs();
    if list.len() < 2 {
        return None;
    }
    let cur = list.iter().position(|d| d.is_default).unwrap_or(0);
    let next = &list[(cur + 1) % list.len()];
    if set_default_audio_output(&next.id) {
        Some(next.clone())
    } else {
        None
    }
}
