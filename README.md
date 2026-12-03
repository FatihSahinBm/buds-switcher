# Buds Switcher — Windows + Android & iPhone Virtual Multipoint HUD

Çift cihaz (multipoint) desteği olmayan Bluetooth kulaklıklar (Redmi Buds 6 Active, AirPods, Galaxy Buds, JBL, Soundcore, Sony vb.) için **saf Rust** ile yazılmış ultra hafif Windows Liquid Glass HUD + **Android eşlikçi uygulaması (APK)** + **iPhone Kestirmeler (Shortcuts)** çözümü.

## Öne Çıkan Özellikler

- **Sanal Multipoint (Bluetooth A2DP Sink — Sıfır URL, Sıfır Kestirme):** Windows'un yerleşik WinRT `AudioPlaybackConnection` API'sini kullanarak eşli **Android veya iPhone** sesini doğrudan PC'ye aktarır ve kulaklığınıza miksler. Oyun (CS2 vb.) + telefon sesi aynı anda tek kulaklıktan gelir (`Ctrl + Alt + I`).
- **Doğrudan Win32 Bluetooth Kontrolü:** Harici araç olmadan `BluetoothSetServiceState` ile A2DP (yüksek kaliteli stereo) ve HFP (mikrofon) profillerini anında bağlar/keser (`Ctrl + Alt + B`). Varsayılan **Sadece A2DP** modu Windows'ta ses kalitesi düşüşünü engeller.
- **Sol / Sağ Tek ve Şarj Kutusu Pil Göstergesi (`L / R / K`):**
  - Windows ve Android tarafında pasif BLE tarama ile **Google Fast Pair (`0xFE2C`)**, **Apple AirPods/Beats (`0x004C`)**, **Xiaomi (`0x038F`)** ve OS pil metadatası desteği.
- **Akıllı Tam Ekran Gizleme & %0 CPU Derin Uyku:**
  - Küçük/orta boyutlu pencereler açıkken masaüstünde görünür kalır.
  - Tam ekran oyun, video veya ekranı kaplayan (`Maximize` / tam ekrana çok yakın) bir pencere açıldığında yumuşak animasyonla gizlenir ve çekirdek olay beklemesinde (`MsgWaitForMultipleObjectsEx`) **%0 CPU** derin uykuya geçer.
- **Tek Örnek (Single-Instance) Koruması:** `.exe` veya Android uygulaması arka arkaya tıklansa bile ikinci örnek açılmaz; mevcut pencere uyandırılır.
- **Evrensel & Taşınabilir:** Her marka Bluetooth kulaklığı ve telefonu otomatik bulur, tercihleri yanındaki `buds-switcher.ini` dosyasına kaydeder.

## Klasör Yapısı

- `src/` — Windows Rust uygulaması (`main.rs`, `hud.rs`, `bluetooth.rs`, `a2dp_sink.rs`, `battery.rs`, `audio.rs`, `desktop.rs`, `http_server.rs`, `config.rs`, `startup.rs`)
- `assets/buds.png` — Gömülü kulaklık ürün ikonu
- `android/` — Yerel Android uygulaması (Java + Android SDK, Gradle gerektirmez)
- `releases/` — Hazır taşınabilir paket (`BudsSwitcher-Portable-Win-Android.zip`)

## Kısayollar (Windows)

| Kısayol | İşlev |
|---|---|
| `Ctrl + Alt + B` | Seçili Bluetooth kulaklığa bağlan / bağlantıyı kes |
| `Ctrl + Alt + I` | Telefon Sesi (Sanal Multipoint — Android / iPhone) aç / kapat |
| `Ctrl + Alt + H` | Üst-orta Liquid Glass HUD panelini göster / gizle |

## Derleme (Windows — Rust)

```powershell
# MSVC ile:
cargo build --release

# Veya MinGW GNU toolchain ile:
cargo +stable-x86_64-pc-windows-gnu build --release
```

## iPhone Kestirmeler (Opsiyonel — PC'den Uzaklaşırken Kulaklığı iPhone'a Çekmek İçin)

Bilgisayar başındayken **Sanal Multipoint (`Ctrl + Alt + I`)** hiçbir URL/Kestirme gerektirmeden çalışır. PC'den uzaklaşıp kulaklığı tamamen iPhone'a devretmek isterseniz Apple Kestirmeler'de:

1. **URL İçeriğini Al:** `POST http://<PC-IP>:18765/disconnect` — Başlık: `Authorization: Bearer buds-switcher-2026`
2. **Bekle:** `2 saniye`
3. **Oynatma Hedefini Ayarla:** Kulaklığınızı seçin.

*(Windows Güvenlik Duvarı port izni için Yönetici PowerShell:)*
```powershell
New-NetFirewallRule -DisplayName "Buds Switcher" -Direction Inbound -Protocol TCP -LocalPort 18765 -Action Allow -Profile Private
```
