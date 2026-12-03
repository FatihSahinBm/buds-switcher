use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Devices::Bluetooth::Advertisement::{
    BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
    BluetoothLEScanningMode,
};
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::DataReader;

/// Kulaklık sol tek, sağ tek ve şarj kutusu pil seviyeleri
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DetailedBattery {
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub case_bat: Option<u8>,
    pub left_charging: bool,
    pub right_charging: bool,
    pub case_charging: bool,
    pub single: Option<u8>,
}

impl DetailedBattery {
    pub fn has_granular(&self) -> bool {
        self.left.is_some() || self.right.is_some() || self.case_bat.is_some()
    }
}

struct SharedBleState {
    battery: DetailedBattery,
    last_updated: Option<Instant>,
}

pub struct BleBatteryWatcher {
    watcher: Option<BluetoothLEAdvertisementWatcher>,
    running: bool,
    shared: Arc<Mutex<SharedBleState>>,
}

impl BleBatteryWatcher {
    pub fn new() -> Self {
        let shared = Arc::new(Mutex::new(SharedBleState {
            battery: DetailedBattery::default(),
            last_updated: None,
        }));

        let watcher = create_watcher(Arc::clone(&shared)).ok();

        Self {
            watcher,
            running: false,
            shared,
        }
    }

    pub fn set_active(&mut self, active: bool) {
        if let Some(ref w) = self.watcher {
            if active && !self.running {
                if w.Start().is_ok() {
                    self.running = true;
                }
            } else if !active && self.running {
                let _ = w.Stop();
                self.running = false;
            }
        }
    }

    pub fn get_ble_battery(&self) -> Option<DetailedBattery> {
        let guard = self.shared.lock().ok()?;
        let ts = guard.last_updated?;
        // 5 dakikadan eski BLE yayınlarını bayat sayma (kutu kapalıyken son bilinen değer kalsın)
        if ts.elapsed() > Duration::from_secs(300) {
            return None;
        }
        if guard.battery.has_granular() {
            Some(guard.battery)
        } else {
            None
        }
    }
}

impl Drop for BleBatteryWatcher {
    fn drop(&mut self) {
        self.set_active(false);
    }
}

fn read_ibuffer(buf: &windows::Storage::Streams::IBuffer) -> Option<Vec<u8>> {
    let len = buf.Length().ok()? as usize;
    if len == 0 || len > 512 {
        return None;
    }
    let reader = DataReader::FromBuffer(buf).ok()?;
    let mut bytes = vec![0u8; len];
    reader.ReadBytes(&mut bytes).ok()?;
    Some(bytes)
}

fn create_watcher(
    shared: Arc<Mutex<SharedBleState>>,
) -> windows::core::Result<BluetoothLEAdvertisementWatcher> {
    let watcher = BluetoothLEAdvertisementWatcher::new()?;
    let _ = watcher.SetScanningMode(BluetoothLEScanningMode::Passive);

    let handler = TypedEventHandler::<
        BluetoothLEAdvertisementWatcher,
        BluetoothLEAdvertisementReceivedEventArgs,
    >::new(move |_sender, args| {
        if let Some(args) = args {
            // Sadece yakın mesafedeki kendi kulaklığımızı dinle (komşu cihazları ele)
            let rssi = args.RawSignalStrengthInDBm().unwrap_or(-100);
            if rssi < -74 {
                return Ok(());
            }
            if let Ok(adv) = args.Advertisement() {
                if let Some(parsed) = parse_advertisement(&adv) {
                    if let Ok(mut guard) = shared.lock() {
                        // Bilinen alanları koruyarak yeni gelenleri güncelle
                        if parsed.left.is_some() {
                            guard.battery.left = parsed.left;
                            guard.battery.left_charging = parsed.left_charging;
                        }
                        if parsed.right.is_some() {
                            guard.battery.right = parsed.right;
                            guard.battery.right_charging = parsed.right_charging;
                        }
                        if parsed.case_bat.is_some() {
                            guard.battery.case_bat = parsed.case_bat;
                            guard.battery.case_charging = parsed.case_charging;
                        }
                        guard.last_updated = Some(Instant::now());
                    }
                }
            }
        }
        Ok(())
    });

    watcher.Received(&handler)?;
    Ok(watcher)
}

fn parse_advertisement(
    adv: &windows::Devices::Bluetooth::Advertisement::BluetoothLEAdvertisement,
) -> Option<DetailedBattery> {
    // 1) Google Fast Pair (Service Data 16-bit UUID 0xFE2C: Redmi Buds, Pixel, JBL, Sony, OnePlus vb.)
    if let Ok(sections) = adv.DataSections() {
        for sec in &sections {
            let dtype = sec.DataType().unwrap_or(0);
            if dtype == 0x16 {
                if let Ok(buf) = sec.Data() {
                    if let Some(bytes) = read_ibuffer(&buf) {
                        if bytes.len() >= 6 && bytes[0] == 0x2C && bytes[1] == 0xFE {
                            if let Some(b) = parse_fast_pair_battery(&bytes[2..]) {
                                return Some(b);
                            }
                        }
                    }
                }
            }
        }
    }

    // 2) Manufacturer Data: Apple AirPods / Beats (0x004C) ve Xiaomi / Redmi (0x038F)
    if let Ok(m_list) = adv.ManufacturerData() {
        for md in &m_list {
            let cid = md.CompanyId().unwrap_or(0);
            if let Ok(buf) = md.Data() {
                if let Some(bytes) = read_ibuffer(&buf) {
                    if cid == 0x004C {
                        if let Some(b) = parse_apple_airpods(&bytes) {
                            return Some(b);
                        }
                    } else if cid == 0x038F {
                        if let Some(b) = parse_xiaomi_popup(&bytes) {
                            return Some(b);
                        }
                    }
                }
            }
        }
    }

    None
}

/// Google Fast Pair (0xFE2C) pil bloğu: 0x33 (göster) veya 0x34 (gizle) + [Sol, Sağ, Kutu]
fn parse_fast_pair_battery(payload: &[u8]) -> Option<DetailedBattery> {
    if payload.len() < 4 {
        return None;
    }
    for i in 0..=(payload.len() - 4) {
        if payload[i] == 0x33 || payload[i] == 0x34 {
            let l_raw = payload[i + 1];
            let r_raw = payload[i + 2];
            let c_raw = payload[i + 3];

            let decode = |b: u8| -> (Option<u8>, bool) {
                let chg = (b & 0x80) != 0;
                let v = b & 0x7F;
                if v <= 100 {
                    (Some(v), chg)
                } else {
                    (None, false)
                }
            };

            let (left, l_chg) = decode(l_raw);
            let (right, r_chg) = decode(r_raw);
            let (case_bat, c_chg) = decode(c_raw);

            // Geçersiz rastgele eşleşmeleri önlemek için en az 1 geçerli değer ve diğerleri <=100 veya 0x7F olmalı
            let valid_byte = |b: u8| {
                let v = b & 0x7F;
                v <= 100 || v == 0x7F
            };
            if valid_byte(l_raw)
                && valid_byte(r_raw)
                && valid_byte(c_raw)
                && (left.is_some() || right.is_some() || case_bat.is_some())
            {
                return Some(DetailedBattery {
                    left,
                    right,
                    case_bat,
                    left_charging: l_chg,
                    right_charging: r_chg,
                    case_charging: c_chg,
                    single: None,
                });
            }
        }
    }
    None
}

/// Apple Continuity Proximity Pairing (0x004C, type 0x07, len >= 25) -> AirPods / Beats Sol, Sağ, Kutu
fn parse_apple_airpods(data: &[u8]) -> Option<DetailedBattery> {
    // ManufacturerData.Data() CompanyId'den sonraki baytlarla başlar: [0]=0x07 (type), [1]=0x19 (len=25)
    if data.len() < 25 || data[0] != 0x07 || data[1] < 0x19 {
        return None;
    }

    let flip = (data[5] & 0x20) == 0;
    let buds_byte = data[6];
    let case_chg_byte = data[7];

    let nib_to_pct = |n: u8| -> Option<u8> {
        match n {
            0..=9 => Some(n * 10),
            10..=14 => Some(100),
            _ => None, // 0x0F = bağlı değil / bilinmiyor
        }
    };

    let hi = (buds_byte >> 4) & 0x0F;
    let lo = buds_byte & 0x0F;
    let (left_nib, right_nib) = if flip { (lo, hi) } else { (hi, lo) };
    let case_nib = case_chg_byte & 0x0F;
    let chg_flags = (case_chg_byte >> 4) & 0x0F;

    let left = nib_to_pct(left_nib);
    let right = nib_to_pct(right_nib);
    let case_bat = nib_to_pct(case_nib);

    if left.is_none() && right.is_none() && case_bat.is_none() {
        return None;
    }

    let left_charging = if flip {
        (chg_flags & 0x01) != 0
    } else {
        (chg_flags & 0x02) != 0
    };
    let right_charging = if flip {
        (chg_flags & 0x02) != 0
    } else {
        (chg_flags & 0x01) != 0
    };
    let case_charging = (chg_flags & 0x04) != 0;

    Some(DetailedBattery {
        left,
        right,
        case_bat,
        left_charging,
        right_charging,
        case_charging,
        single: None,
    })
}

/// Xiaomi / Redmi MIUI BLE popup yayını (Company ID 0x038F)
fn parse_xiaomi_popup(data: &[u8]) -> Option<DetailedBattery> {
    // Fast Pair tarzı 0x33/0x34 gömülü blok veya MIUI popup pil baytları
    if let Some(fp) = parse_fast_pair_battery(data) {
        return Some(fp);
    }
    None
}
