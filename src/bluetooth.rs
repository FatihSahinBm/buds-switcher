use std::ptr::{null, null_mut};
use std::sync::Mutex;

use windows_sys::core::GUID;
use windows_sys::Win32::Devices::Bluetooth::{
    BluetoothEnumerateInstalledServices, BluetoothFindDeviceClose, BluetoothFindFirstDevice,
    BluetoothFindNextDevice, BluetoothSetServiceState, BLUETOOTH_DEVICE_INFO,
    BLUETOOTH_DEVICE_SEARCH_PARAMS, BLUETOOTH_SERVICE_DISABLE, BLUETOOTH_SERVICE_ENABLE,
};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceInstanceIdW, SetupDiGetDevicePropertyW, DIGCF_ALLCLASSES, DIGCF_PRESENT,
    SP_DEVINFO_DATA,
};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_FriendlyName, DEVPROPKEY, DEVPROP_TYPE_BYTE,
};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, FALSE, INVALID_HANDLE_VALUE};

use crate::audio;
use crate::startup::to_wide_null;

/// A2DP Audio Sink (Kulaklık / Hoparlör): {0000110B-0000-1000-8000-00805F9B34FB}
const GUID_A2DP_SINK: GUID = GUID {
    data1: 0x0000_110B,
    data2: 0x0000,
    data3: 0x1000,
    data4: [0x80, 0x00, 0x00, 0x80, 0x5F, 0x9B, 0x34, 0xFB],
};

/// Hands-Free Profile (HFP): {0000111E-0000-1000-8000-00805F9B34FB}
const GUID_HFP: GUID = GUID {
    data1: 0x0000_111E,
    data2: 0x0000,
    data3: 0x1000,
    data4: [0x80, 0x00, 0x00, 0x80, 0x5F, 0x9B, 0x34, 0xFB],
};

/// Headset Profile (HSP): {00001108-0000-1000-8000-00805F9B34FB}
const GUID_HSP: GUID = GUID {
    data1: 0x0000_1108,
    data2: 0x0000,
    data3: 0x1000,
    data4: [0x80, 0x00, 0x00, 0x80, 0x5F, 0x9B, 0x34, 0xFB],
};

/// Windows PnP Bluetooth Battery Property Key: {104EA319-6EE2-4701-BD47-8DDBF425BBE5}, pid 2
const DEVPKEY_BLUETOOTH_BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID {
        data1: 0x104E_A319,
        data2: 0x6EE2,
        data3: 0x4701,
        data4: [0xBD, 0x47, 0x8D, 0xDB, 0xF4, 0x25, 0xBB, 0xE5],
    },
    pid: 2,
};

#[derive(Clone, Debug)]
pub struct PairedHeadset {
    pub name: String,
    pub mac: String,
    pub connected: bool,
}

#[derive(Clone, Debug)]
pub struct BtStatus {
    pub found: bool,
    pub name: String,
    pub mac: String,
    pub connected: bool,
    pub battery: Option<u8>,
}

fn format_mac(bytes: &[u8; 6]) -> String {
    format!(
        "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
        bytes[5], bytes[4], bytes[3], bytes[2], bytes[1], bytes[0]
    )
}

fn utf16_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

fn guid_eq(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

fn device_supports_a2dp_sink(info: &BLUETOOTH_DEVICE_INFO) -> bool {
    unsafe {
        let mut count: u32 = 32;
        let mut guids: [GUID; 32] = std::mem::zeroed();
        let res = BluetoothEnumerateInstalledServices(
            null_mut(),
            info,
            &mut count,
            guids.as_mut_ptr(),
        );
        if res != ERROR_SUCCESS {
            return false;
        }
        let n = (count as usize).min(guids.len());
        guids[..n]
            .iter()
            .any(|g| guid_eq(g, &GUID_A2DP_SINK) || guid_eq(g, &GUID_HFP))
    }
}

fn enumerate_all_classic_devices() -> Vec<BLUETOOTH_DEVICE_INFO> {
    let mut devices = Vec::new();
    unsafe {
        let mut search_params: BLUETOOTH_DEVICE_SEARCH_PARAMS = std::mem::zeroed();
        search_params.dwSize = std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32;
        search_params.fReturnAuthenticated = 1;
        search_params.fReturnRemembered = 1;
        search_params.fReturnUnknown = 0;
        search_params.fReturnConnected = 1;
        search_params.fIssueInquiry = 0;
        search_params.cTimeoutMultiplier = 0;
        search_params.hRadio = null_mut();

        let mut device_info: BLUETOOTH_DEVICE_INFO = std::mem::zeroed();
        device_info.dwSize = std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32;

        let find_handle = BluetoothFindFirstDevice(&search_params, &mut device_info);
        if find_handle.is_null() {
            return devices;
        }

        loop {
            devices.push(device_info);
            let mut next_info: BLUETOOTH_DEVICE_INFO = std::mem::zeroed();
            next_info.dwSize = std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32;
            if BluetoothFindNextDevice(find_handle, &mut next_info) == FALSE {
                break;
            }
            device_info = next_info;
        }

        let _ = BluetoothFindDeviceClose(find_handle);
    }
    devices
}

/// Bilgisayarda eşleştirilmiş TÜM Bluetooth kulaklık / ses aygıtlarını listeler.
pub fn list_paired_headsets(lock: &Mutex<()>) -> Vec<PairedHeadset> {
    let _guard = lock.lock().unwrap();
    let all = enumerate_all_classic_devices();

    let mut audio_devs: Vec<PairedHeadset> = all
        .iter()
        .filter(|d| device_supports_a2dp_sink(d))
        .map(|d| PairedHeadset {
            name: utf16_to_string(&d.szName),
            mac: unsafe { format_mac(&d.Address.Anonymous.rgBytes) },
            connected: d.fConnected != 0,
        })
        .collect();

    // Hiç A2DP sink servisi dönmediyse, eşli tüm cihazları yedek olarak sun
    if audio_devs.is_empty() {
        audio_devs = all
            .iter()
            .map(|d| PairedHeadset {
                name: utf16_to_string(&d.szName),
                mac: unsafe { format_mac(&d.Address.Anonymous.rgBytes) },
                connected: d.fConnected != 0,
            })
            .collect();
    }

    // Bağlı olanları ve kulaklık isimlerini öne sırala
    audio_devs.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    audio_devs
}

fn find_device_by_mac_or_first(
    preferred_mac: Option<&str>,
    auto_follow_connected: bool,
) -> Option<BLUETOOTH_DEVICE_INFO> {
    let all = enumerate_all_classic_devices();
    if all.is_empty() {
        return None;
    }

    // 1) Seçili MAC adresi varsa önce onu ara
    let pref_dev = preferred_mac.and_then(|target_mac| {
        let clean = target_mac.trim();
        if clean.is_empty() {
            return None;
        }
        all.iter()
            .find(|d| {
                let mac = unsafe { format_mac(&d.Address.Anonymous.rgBytes) };
                mac.eq_ignore_ascii_case(clean)
            })
            .copied()
    });

    // Seçili kulaklık zaten bağlıysa doğrudan onu döndür
    if let Some(dev) = pref_dev {
        if dev.fConnected != 0 {
            return Some(dev);
        }
    }

    // 2) Seçili kulaklık bağlı değilse (veya seçilmemişse) ve başka bir eşli kulaklık
    //    şu an Windows'a aktif bağlıysa OTOMATİK olarak bağlı kulaklığı takip et!
    if auto_follow_connected {
        if let Some(conn_audio) = all
            .iter()
            .find(|d| d.fConnected != 0 && device_supports_a2dp_sink(d))
        {
            return Some(*conn_audio);
        }
    }

    // 3) Hiçbir kulaklık bağlı değilse (veya kullanıcı elle seçtiyse) seçili kulaklığı koru
    if let Some(dev) = pref_dev {
        return Some(dev);
    }

    // 4) Yoksa ilk eşleştirilmiş Bluetooth kulaklık (A2DP Sink)
    if let Some(any_audio) = all.iter().find(|d| device_supports_a2dp_sink(d)) {
        return Some(*any_audio);
    }

    // 5) Son çare: ilk eşli cihaz
    all.into_iter().next()
}

fn read_bt_battery_for_enumerator(enumerator: &str, name_lc: &str, mac_plain_uc: &str) -> Option<u8> {
    let enum_w = to_wide_null(enumerator);
    unsafe {
        let dev_info_set = SetupDiGetClassDevsW(
            null(),
            enum_w.as_ptr(),
            null_mut(),
            DIGCF_PRESENT | DIGCF_ALLCLASSES,
        );
        if dev_info_set == INVALID_HANDLE_VALUE as isize || dev_info_set == 0 {
            return None;
        }

        let mut found_pct: Option<u8> = None;
        let mut index = 0u32;

        loop {
            let mut dev_data: SP_DEVINFO_DATA = std::mem::zeroed();
            dev_data.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
            if SetupDiEnumDeviceInfo(dev_info_set, index, &mut dev_data) == FALSE {
                break;
            }
            index += 1;

            let mut id_buf = [0u16; 512];
            let mut id_matches = false;
            if SetupDiGetDeviceInstanceIdW(
                dev_info_set,
                &dev_data,
                id_buf.as_mut_ptr(),
                id_buf.len() as u32,
                null_mut(),
            ) != FALSE
            {
                let id_str = utf16_to_string(&id_buf).to_uppercase();
                if !mac_plain_uc.is_empty() && id_str.contains(mac_plain_uc) {
                    id_matches = true;
                }
            }

            let mut name_matches = false;
            if !id_matches {
                let mut prop_type = 0u32;
                let mut name_buf = [0u8; 512];
                let mut req_size = 0u32;
                if SetupDiGetDevicePropertyW(
                    dev_info_set,
                    &dev_data,
                    &DEVPKEY_Device_FriendlyName,
                    &mut prop_type,
                    name_buf.as_mut_ptr(),
                    name_buf.len() as u32,
                    &mut req_size,
                    0,
                ) != FALSE
                {
                    let u16_slice = std::slice::from_raw_parts(
                        name_buf.as_ptr() as *const u16,
                        (req_size as usize) / 2,
                    );
                    let friendly = utf16_to_string(u16_slice).to_lowercase();
                    if !name_lc.is_empty() && friendly.contains(name_lc) {
                        name_matches = true;
                    }
                }
            }

            if !id_matches && !name_matches {
                continue;
            }

            let mut prop_type = 0u32;
            let mut bat_buf = [0u8; 4];
            let mut req_size = 0u32;
            if SetupDiGetDevicePropertyW(
                dev_info_set,
                &dev_data,
                &DEVPKEY_BLUETOOTH_BATTERY,
                &mut prop_type,
                bat_buf.as_mut_ptr(),
                bat_buf.len() as u32,
                &mut req_size,
                0,
            ) != FALSE
                && prop_type == DEVPROP_TYPE_BYTE
                && req_size >= 1
            {
                let val = bat_buf[0];
                if val <= 100 {
                    found_pct = Some(val);
                    break;
                }
            }
        }

        let _ = SetupDiDestroyDeviceInfoList(dev_info_set);
        found_pct
    }
}

pub fn read_bt_battery(device_name: &str, mac: &str) -> Option<u8> {
    let name_lc = device_name.to_lowercase();
    let mac_plain = mac.replace(':', "").to_uppercase();
    read_bt_battery_for_enumerator("BTHHFENUM", &name_lc, &mac_plain)
        .or_else(|| read_bt_battery_for_enumerator("BTHENUM", &name_lc, &mac_plain))
        .or_else(|| read_bt_battery_for_enumerator("BTHLE", &name_lc, &mac_plain))
}

pub fn get_bt_status_with_follow(
    lock: &Mutex<()>,
    preferred_mac: Option<&str>,
    auto_follow_connected: bool,
) -> BtStatus {
    let _guard = lock.lock().unwrap();
    match find_device_by_mac_or_first(preferred_mac, auto_follow_connected) {
        Some(info) => {
            let mac = unsafe { format_mac(&info.Address.Anonymous.rgBytes) };
            let name = utf16_to_string(&info.szName);
            let connected = info.fConnected != 0;
            let battery = if connected {
                read_bt_battery(&name, &mac)
            } else {
                None
            };
            BtStatus {
                found: true,
                name,
                mac,
                connected,
                battery,
            }
        }
        None => BtStatus {
            found: false,
            name: "Bluetooth Kulaklık".to_string(),
            mac: String::new(),
            connected: false,
            battery: None,
        },
    }
}

pub fn get_bt_status(lock: &Mutex<()>, preferred_mac: Option<&str>) -> BtStatus {
    get_bt_status_with_follow(lock, preferred_mac, true)
}

fn set_service(info: &BLUETOOTH_DEVICE_INFO, guid: &GUID, enable: bool) -> u32 {
    let flags = if enable {
        BLUETOOTH_SERVICE_ENABLE
    } else {
        BLUETOOTH_SERVICE_DISABLE
    };
    unsafe { BluetoothSetServiceState(null_mut(), info, guid, flags) }
}

pub fn connect_buds(
    lock: &Mutex<()>,
    preferred_mac: Option<&str>,
    enable_hfp: bool,
) -> Result<String, String> {
    let _guard = lock.lock().unwrap();
    let info = find_device_by_mac_or_first(preferred_mac, false)
        .ok_or_else(|| "Windows'ta eşleştirilmiş Bluetooth kulaklık bulunamadı.".to_string())?;
    let name = utf16_to_string(&info.szName);

    if !enable_hfp {
        let _ = set_service(&info, &GUID_HFP, false);
        let _ = set_service(&info, &GUID_HSP, false);
    }

    let a2dp_res = set_service(&info, &GUID_A2DP_SINK, true);
    let hfp_res = if enable_hfp {
        set_service(&info, &GUID_HFP, true)
    } else {
        ERROR_SUCCESS
    };

    if a2dp_res == ERROR_SUCCESS && hfp_res == ERROR_SUCCESS {
        // Windows A2DP ses çıkışının kulaklığa geçmesini sağla (sanal kabloda veya hoparlörde takılmasın)
        std::thread::sleep(std::time::Duration::from_millis(450));
        let _ = audio::set_default_output_matching_name(&name);
        let mode = if enable_hfp {
            "Arama Modu"
        } else {
            "Müzik Modu"
        };
        Ok(format!("Bağlandı ({mode})"))
    } else {
        Err(format!("Bağlantı hatası (A2DP: {a2dp_res}, HFP: {hfp_res})"))
    }
}

pub fn apply_hfp_mode(
    lock: &Mutex<()>,
    preferred_mac: Option<&str>,
    enable_hfp: bool,
) -> Result<String, String> {
    let _guard = lock.lock().unwrap();
    let info = find_device_by_mac_or_first(preferred_mac, true)
        .ok_or_else(|| "Eşli kulaklık bulunamadı.".to_string())?;
    let name = utf16_to_string(&info.szName);
    if info.fConnected == 0 {
        return Ok(if enable_hfp {
            "Arama Modu seçildi".to_string()
        } else {
            "Müzik Modu seçildi".to_string()
        });
    }
    let res = set_service(&info, &GUID_HFP, enable_hfp);
    if !enable_hfp {
        let _ = set_service(&info, &GUID_HSP, false);
    }
    // MediaTek/Realtek Bluetooth yongalarında HFP değişirken A2DP düşmesin diye A2DP'yi tazele
    let _ = set_service(&info, &GUID_A2DP_SINK, true);
    std::thread::sleep(std::time::Duration::from_millis(300));
    let _ = audio::set_default_output_matching_name(&name);

    if res == ERROR_SUCCESS || !enable_hfp {
        Ok(if enable_hfp {
            "Arama Modu açıldı".to_string()
        } else {
            "Müzik Modu (Yüksek Kalite)".to_string()
        })
    } else {
        Err(format!("Ses profili değiştirilemedi (kod: {res})"))
    }
}

pub fn disconnect_buds(lock: &Mutex<()>, preferred_mac: Option<&str>) -> Result<String, String> {
    let _guard = lock.lock().unwrap();
    let info = find_device_by_mac_or_first(preferred_mac, true)
        .ok_or_else(|| "Windows'ta eşleştirilmiş Bluetooth kulaklık bulunamadı.".to_string())?;

    let a2dp_res = set_service(&info, &GUID_A2DP_SINK, false);
    let hfp_res = set_service(&info, &GUID_HFP, false);
    let hsp_res = set_service(&info, &GUID_HSP, false);

    if a2dp_res == ERROR_SUCCESS
        || hfp_res == ERROR_SUCCESS
        || hsp_res == ERROR_SUCCESS
        || info.fConnected == 0
    {
        Ok("Bağlantı kesildi; telefon geçişine hazır.".to_string())
    } else {
        Err(format!(
            "Bağlantı kesilemedi (A2DP: {a2dp_res}, HFP: {hfp_res})"
        ))
    }
}

pub fn toggle_buds(
    lock: &Mutex<()>,
    preferred_mac: Option<&str>,
    enable_hfp: bool,
) -> Result<(bool, String), String> {
    let status = get_bt_status(lock, preferred_mac);
    if !status.found {
        return Err("Eşleştirilmiş Bluetooth kulaklık bulunamadı.".to_string());
    }
    if status.connected {
        let msg = disconnect_buds(lock, preferred_mac)?;
        Ok((false, msg))
    } else {
        let msg = connect_buds(lock, preferred_mac, enable_hfp)?;
        Ok((true, msg))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_follow_prefers_connected_headset_over_disconnected_saved_mac() {
        let lock = Mutex::new(());
        let paired = list_paired_headsets(&lock);
        let any_connected = paired.iter().find(|d| d.connected);
        let any_disconnected = paired.iter().find(|d| !d.connected);
        if let (Some(conn), Some(disc)) = (any_connected, any_disconnected) {
            // Eski/bağlı olmayan kulaklık MAC'i kayıtlı olsa bile aktif bağlı kulaklığı otomatik seçmeli!
            let st_auto = get_bt_status_with_follow(&lock, Some(&disc.mac), true);
            assert!(st_auto.connected, "Bağlı kulaklık otomatik algılanmalı");
            assert!(
                st_auto.mac.eq_ignore_ascii_case(&conn.mac),
                "Bağlı kulaklık ({}) yerine {} döndü",
                conn.name,
                st_auto.name
            );
            // Manuel seçimde (auto_follow = false) seçilen kulaklık korunmalı
            let st_manual = get_bt_status_with_follow(&lock, Some(&disc.mac), false);
            assert!(st_manual.mac.eq_ignore_ascii_case(&disc.mac));
        }
    }
}
