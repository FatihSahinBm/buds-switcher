use std::mem::{size_of, zeroed};

use windows_sys::core::GUID;
use windows_sys::Win32::Networking::WinSock::{
    closesocket, connect, send, setsockopt, socket, WSACleanup, WSAStartup, INVALID_SOCKET,
    SOCKADDR, SOCK_STREAM, SOL_SOCKET, SO_RCVTIMEO, SO_SNDTIMEO, WSADATA,
};

const AF_BTH: i32 = 32;
const BTHPROTO_RFCOMM: i32 = 3;

#[repr(C, packed)]
struct SockAddrBth {
    address_family: u16,
    bt_addr: u64,
    service_class_id: GUID,
    port: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AncMode {
    Off,
    Anc,
    Transparency,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AncProtocol {
    AppleAap,
    SamsungBuds,
    Soundcore,
    SonyMdr,
    XiaomiPro,
}

/// Yalnızca donanımsal ANC + Şeffaf Mod destekleyen modellerde `Some(protocol)` döndürür.
/// ANC desteği olmayan modellerde (ör. Redmi Buds 6 Active) `None` döner ve UI'da hiç gösterilmez.
pub fn detect_protocol(device_name: &str) -> Option<AncProtocol> {
    let n = device_name.to_lowercase();
    if n.is_empty() {
        return None;
    }

    // Apple AirPods Pro / Max / AirPods 4 (ANC)
    if n.contains("airpods pro") || n.contains("airpods max") || n.contains("airpods 4") {
        return Some(AncProtocol::AppleAap);
    }

    // Samsung Galaxy Buds ANC serisi
    if (n.contains("galaxy buds") || n.contains("buds2") || n.contains("buds3"))
        && (n.contains("pro")
            || n.contains("buds2")
            || n.contains("buds3")
            || n.contains("fe")
            || n.contains("live"))
    {
        return Some(AncProtocol::SamsungBuds);
    }

    // Sony 1000XM / LinkBuds S / ULT Wear
    if n.contains("wf-1000xm")
        || n.contains("wh-1000xm")
        || n.contains("linkbuds s")
        || n.contains("ult wear")
        || n.contains("wh-ch720")
    {
        return Some(AncProtocol::SonyMdr);
    }

    // Anker Soundcore ANC serisi
    if n.contains("soundcore")
        && (n.contains("liberty")
            || n.contains("space")
            || n.contains("q30")
            || n.contains("q35")
            || n.contains("q45")
            || n.contains("q20")
            || n.contains("p3")
            || n.contains("p40")
            || n.contains("a40")
            || n.contains("nc"))
    {
        return Some(AncProtocol::Soundcore);
    }

    // Xiaomi / Redmi Buds ANC destekli modeller (Active / Lite / Play hariç!)
    if (n.contains("redmi buds") || n.contains("xiaomi buds"))
        && !n.contains("active")
        && !n.contains("lite")
        && !n.contains("play")
        && (n.contains("pro")
            || n.contains("buds 5")
            || n.contains("buds 6")
            || n.contains("xiaomi buds"))
    {
        return Some(AncProtocol::XiaomiPro);
    }

    None
}

fn parse_bt_addr(mac: &str) -> Option<u64> {
    let mut val = 0u64;
    let mut count = 0usize;
    for part in mac.split(':') {
        if part.len() != 2 {
            return None;
        }
        let b = u8::from_str_radix(part, 16).ok()?;
        val = (val << 8) | (b as u64);
        count += 1;
    }
    if count == 6 && val != 0 {
        Some(val)
    } else {
        None
    }
}

fn crc16_ccitt(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

fn protocol_uuids(proto: AncProtocol) -> &'static [GUID] {
    const SPP_UUID: GUID = GUID {
        data1: 0x0000_1101,
        data2: 0x0000,
        data3: 0x1000,
        data4: [0x80, 0x00, 0x00, 0x80, 0x5F, 0x9B, 0x34, 0xFB],
    };
    const APPLE_AAP_UUID: GUID = GUID {
        data1: 0x74EC_2172,
        data2: 0x0BAD,
        data3: 0x4D01,
        data4: [0x8F, 0x77, 0x99, 0x7B, 0x2B, 0xE0, 0x72, 0x2A],
    };
    const SAMSUNG_BUDS_UUID: GUID = GUID {
        data1: 0x2E73_A4AD,
        data2: 0x332D,
        data3: 0x41FC,
        data4: [0x90, 0xE2, 0x16, 0xBE, 0xF0, 0x65, 0x23, 0xF2],
    };
    const SONY_MDR_UUID: GUID = GUID {
        data1: 0x96CC_203E,
        data2: 0x5068,
        data3: 0x46AD,
        data4: [0xB3, 0x2D, 0xE3, 0x16, 0xF5, 0xE0, 0x69, 0xBA],
    };
    const SOUNDCORE_UUID: GUID = GUID {
        data1: 0x011C_F5DA,
        data2: 0x0000,
        data3: 0x1000,
        data4: [0x80, 0x00, 0x00, 0x80, 0x5F, 0x9B, 0x34, 0xFB],
    };

    match proto {
        AncProtocol::AppleAap => &[APPLE_AAP_UUID, SPP_UUID],
        AncProtocol::SamsungBuds => &[SAMSUNG_BUDS_UUID, SPP_UUID],
        AncProtocol::SonyMdr => &[SONY_MDR_UUID, SPP_UUID],
        AncProtocol::Soundcore => &[SOUNDCORE_UUID, SPP_UUID],
        AncProtocol::XiaomiPro => &[SPP_UUID],
    }
}

fn build_packets(proto: AncProtocol, mode: AncMode) -> Vec<Vec<u8>> {
    match proto {
        AncProtocol::AppleAap => {
            let handshake = vec![
                0x00, 0x00, 0x04, 0x00, 0x01, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
                0x00, 0x00,
            ];
            let m = match mode {
                AncMode::Off => 0x01,
                AncMode::Anc => 0x02,
                AncMode::Transparency => 0x03,
            };
            let cmd = vec![0x04, 0x00, 0x04, 0x00, 0x09, 0x00, 0x0D, m, 0x00, 0x00, 0x00];
            vec![handshake, cmd]
        }
        AncProtocol::SamsungBuds => {
            // Samsung Galaxy Buds framed packet: SOM(0xFD) + header(len) + id(0x78) + payload + CRC16 + EOM(0xDD)
            let m = match mode {
                AncMode::Off => 0x00,
                AncMode::Anc => 0x01,
                AncMode::Transparency => 0x02,
            };
            let body = [0x78u8, m];
            let crc = crc16_ccitt(&body);
            let len = (body.len() + 2) as u16;
            vec![vec![
                0xFD,
                (len & 0xFF) as u8,
                ((len >> 8) & 0xFF) as u8,
                body[0],
                body[1],
                (crc & 0xFF) as u8,
                ((crc >> 8) & 0xFF) as u8,
                0xDD,
            ]]
        }
        AncProtocol::Soundcore => {
            let m = match mode {
                AncMode::Anc => 0x00,
                AncMode::Transparency => 0x01,
                AncMode::Off => 0x02,
            };
            let mut pkt = vec![
                0x08, 0xEE, 0x00, 0x00, 0x00, 0x06, 0x81, 0x0E, 0x00, m, 0x00, 0x01, 0x00,
            ];
            let sum: u8 = pkt.iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
            pkt.push(sum);
            vec![pkt]
        }
        AncProtocol::SonyMdr => {
            // Sony MDR NCASM_SET_PARAM (0x68): [0x3E, 0x0C, seq=0, len=8, 0x68, 0x17, enable, nc_val, asm_type, asm_level, chk, 0x3C]
            let (enable, nc_val, asm_level) = match mode {
                AncMode::Off => (0x00u8, 0x00u8, 0x00u8),
                AncMode::Anc => (0x01u8, 0x02u8, 0x00u8),
                AncMode::Transparency => (0x01u8, 0x00u8, 0x14u8),
            };
            let payload = [0x0C, 0x00, 0x00, 0x00, 0x00, 0x06, 0x68, 0x17, enable, nc_val, 0x00, asm_level];
            let chk: u8 = payload.iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
            let mut pkt = Vec::with_capacity(payload.len() + 3);
            pkt.push(0x3E);
            pkt.extend_from_slice(&payload);
            pkt.push(chk);
            pkt.push(0x3C);
            vec![pkt]
        }
        AncProtocol::XiaomiPro => {
            // Xiaomi/Redmi Buds Pro SPP ANC mode frame
            let m = match mode {
                AncMode::Off => 0x00,
                AncMode::Anc => 0x01,
                AncMode::Transparency => 0x02,
            };
            vec![vec![0xFF, 0xFC, 0x01, 0x04, 0x00, 0x02, 0x01, m, 0xFF]]
        }
    }
}

/// Uyumlu kulaklığa Bluetooth RFCOMM üzerinden ANC / Şeffaf / Kapalı komutu gönderir.
/// Zaman aşımı korumalıdır (asla kilitlenmez).
pub fn apply_anc_mode(device_name: &str, mac: &str, mode: AncMode) -> Result<(), &'static str> {
    let proto = detect_protocol(device_name).ok_or("unsupported")?;
    let bt_addr = parse_bt_addr(mac).ok_or("invalid_mac")?;
    let packets = build_packets(proto, mode);
    let uuids = protocol_uuids(proto);

    unsafe {
        let mut wsa: WSADATA = zeroed();
        if WSAStartup(0x0202, &mut wsa) != 0 {
            return Err("wsa_init");
        }

        let mut sent_ok = false;
        for &guid in uuids {
            let sock = socket(AF_BTH, SOCK_STREAM, BTHPROTO_RFCOMM);
            if sock == INVALID_SOCKET {
                continue;
            }

            let snd_to: i32 = 1600;
            let rcv_to: i32 = 1000;
            let _ = setsockopt(
                sock,
                SOL_SOCKET,
                SO_SNDTIMEO,
                &snd_to as *const i32 as *const u8,
                size_of::<i32>() as i32,
            );
            let _ = setsockopt(
                sock,
                SOL_SOCKET,
                SO_RCVTIMEO,
                &rcv_to as *const i32 as *const u8,
                size_of::<i32>() as i32,
            );

            let addr = SockAddrBth {
                address_family: AF_BTH as u16,
                bt_addr,
                service_class_id: guid,
                port: 0, // SDP ile RFCOMM kanalını otomatik bul
            };

            if connect(
                sock,
                &addr as *const SockAddrBth as *const SOCKADDR,
                size_of::<SockAddrBth>() as i32,
            ) == 0
            {
                let mut all_ok = true;
                for pkt in &packets {
                    let n = send(sock, pkt.as_ptr(), pkt.len() as i32, 0);
                    if n <= 0 {
                        all_ok = false;
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(40));
                }
                let _ = closesocket(sock);
                if all_ok {
                    sent_ok = true;
                    break;
                }
            } else {
                let _ = closesocket(sock);
            }
        }

        WSACleanup();
        if sent_ok {
            Ok(())
        } else {
            Err("rfcomm_connect")
        }
    }
}
