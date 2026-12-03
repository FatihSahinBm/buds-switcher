<div align="center">

<img src="assets/buds.png" alt="Buds Switcher" width="110" style="border-radius: 24px;" />

# Buds Switcher

**Windows, Android ve iPhone için Liquid Glass Dynamic Island HUD & Sanal Multipoint Aracı**

Çift cihaz (multipoint) desteği olmayan Bluetooth kulaklıklarınızı (Redmi Buds 6 Active, AirPods, Galaxy Buds, JBL, Soundcore, Sony vb.) tek tıkla yönetin — telefon sesini (Android & iPhone) aynı anda PC kulaklığınıza aktarın.

[![Windows](https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/FatihSahinBm/buds-switcher/releases)
[![Android](https://img.shields.io/badge/Android-8.0%2B%20APK-3DDC84?style=for-the-badge&logo=android&logoColor=black)](https://github.com/FatihSahinBm/buds-switcher/releases)
[![iPhone](https://img.shields.io/badge/iPhone-A2DP%20Sink%20%26%20Shortcuts-000000?style=for-the-badge&logo=apple&logoColor=white)](#iphone-kullanımı)
[![Rust](https://img.shields.io/badge/Built%20with-Rust-DEA584?style=for-the-badge&logo=rust&logoColor=black)](Cargo.toml)
[![Portable](https://img.shields.io/badge/Kurulumsuz-~1.4%20MB%20Tek%20EXE-2563EB?style=for-the-badge)](#indirme-ve-kurulum-releases)

<br/>

<img src="docs/hud-main.png" alt="Buds Switcher Liquid Glass HUD" width="760" />

</div>

---

## İndirme ve Kurulum (Releases)

Hiçbir ek program, Rust, .NET, Python veya mağaza uygulaması kurmanıza gerek yoktur. Taşınabilir paketi indirip doğrudan çalıştırabilirsiniz:

<div align="center">

[![Son Sürümü İndir (ZIP)](https://img.shields.io/badge/⬇%20İNDİR%20—%20BudsSwitcher--Portable--Win--Android.zip%20(v1.1.0)-2563EB?style=for-the-badge)](https://github.com/FatihSahinBm/buds-switcher/raw/main/releases/BudsSwitcher-Portable-Win-Android.zip)
[![GitHub Releases](https://img.shields.io/badge/📦%20Tüm%20Sürümler%20(GitHub%20Releases)-1E293B?style=for-the-badge)](https://github.com/FatihSahinBm/buds-switcher/releases)

</div>

| Paket İçeriği | Platform | Boyut | Açıklama |
| :--- | :--- | :---: | :--- |
| **`BudsSwitcher.exe`** | Windows 10 / 11 (x64) | ~1,4 MB | Kurulumsuz tek dosya. Çift tıklayın ve kullanın; ayarları `buds-switcher.ini` dosyasına kaydeder. |
| **`BudsSwitcher-Android.apk`** | Android 8.0 – 15 | ~53 KB | İmzalı yerli Android uygulaması. Sol/Sağ/Kutu pil göstergesi ve tek dokunuşla PC ↔ Android geçişi. |
| **`BENI_OKU.txt`** | Türkçe Rehber | ~2 KB | Arkadaşınızla paylaşabileceğiniz adım adım hızlı başlangıç kılavuzu. |

---

## Arayüz Önizlemeleri

<table>
  <tr>
    <td align="center" width="66%">
      <b>Ayarlar Çekmecesi & Cihaz Seçici</b><br/><br/>
      <img src="docs/hud-settings.png" alt="Ayarlar Çekmecesi" width="100%" />
    </td>
    <td align="center" width="34%">
      <b>Küçültülmüş Mini Kapsül</b><br/><br/>
      <img src="docs/hud-collapsed.png" alt="Mini Kapsül" width="100%" />
      <br/><br/>
      <sub>Üstteki <code>^</code> çentiğine tıklayarak paneli Dynamic Island benzeri ince kapsüle küçültebilirsiniz.</sub>
    </td>
  </tr>
</table>

---

## Öne Çıkan Özellikler

- **Sanal Multipoint (Bluetooth A2DP Sink — Sıfır URL, Sıfır Kestirme)**
  Windows'un yerleşik WinRT `AudioPlaybackConnection` API'si ile eşli **Android veya iPhone** sesini Bluetooth üzerinden doğrudan PC'ye aktarır ve kulaklığınıza miksler. Oyun (CS2, Valorant vb.), YouTube ve Discord sesleriyle **aynı anda** telefonunuzdan gelen sesleri tek kulaklıktan duyarsınız.
- **Sol Tek (`L`), Sağ Tek (`R`) ve Şarj Kutusu (`K`) Pil Göstergesi**
  Hem Windows hem Android tarafında pasif BLE tarama ile **Google Fast Pair (`0xFE2C`)**, **Apple AirPods/Beats (`0x004C`)**, **Xiaomi (`0x038F`)** ve sistem pil metadatası üzerinden ayrı ayrı şarj durumu (ve şarj olma göstergesi) okunur.
- **Doğrudan Win32 Bluetooth Kontrolü & Stereo Kalite Koruması**
  Harici araç olmadan `BluetoothSetServiceState` ile A2DP ve HFP profillerini yönetir. Varsayılan **Sadece A2DP** modu, Windows'ta kulaklığın düşük kaliteli Hands-Free mono moduna düşmesini engeller.
- **Akıllı Tam Ekran Gizleme & %0 CPU Derin Uyku**
  - Masaüstünde **bir veya birden fazla küçük/orta pencere açıkken HUD görünür kalır**.
  - Yalnızca bir oyun/video **tam ekran** açıldığında veya bir pencere **ekranı kapladığında (`Maximize` / %80+ ekran alanı)** yumuşak fade+glide animasyonuyla gizlenir ve `MsgWaitForMultipleObjectsEx` çekirdek beklemesinde **%0 CPU** derin uykuya geçer.
- **Tek Örnek (Single-Instance) Koruması**
  `.exe` veya Android uygulaması arka arkaya tıklansa bile ikinci örnek açılmaz; mevcut çalışan HUD yumuşakça uyandırılır.
- **Evrensel Cihaz Desteği**
  Her marka Bluetooth kulaklığı (Redmi Buds, AirPods, Galaxy Buds, JBL, Soundcore, Sony vb.) ve eşli telefonları otomatik algılar; **`⚙ Ayarlar → Kulaklık Değiş / Telefon Değiş`** ile tek tıkla geçiş yapılabilir.

---

## Klavye Kısayolları (Windows)

| Kısayol | İşlev |
| :--- | :--- |
| **`Ctrl + Alt + B`** | Seçili Bluetooth kulaklığa bağlan / bağlantıyı kes |
| **`Ctrl + Alt + I`** | Telefon Sesi — Sanal Multipoint (Android / iPhone) aç / kapat |
| **`Ctrl + Alt + H`** | Liquid Glass HUD panelini göster / gizle |

---

## Hızlı Kullanım

### 1. Sanal Multipoint (Android & iPhone — En Kolay Yöntem)
1. Kulaklığınız Windows'a bağlı olsun.
2. Android veya iPhone telefonunuzu Windows **Ayarlar → Bluetooth ve cihazlar** üzerinden bilgisayarınızla eşleştirin.
3. HUD üzerindeki ortadaki **yeşil Telefon + Ses ikonuna** tıklayın (veya **`Ctrl + Alt + I`** basın).
4. Telefonunuzda çalan her şey (Reels, YouTube, WhatsApp sesli mesajları, bildirimler) PC seslerinizle **aynı anda** kulaklığınıza aktarılır.

### 2. Android Uygulaması (`BudsSwitcher-Android.apk`)
PC'den uzaklaşırken kulaklığı tek dokunuşla telefonunuza çekmek veya telefondan PC Sanal Multipoint'i yönetmek için:
1. ZIP içindeki `BudsSwitcher-Android.apk` dosyasını Android telefonunuza kurun ve **Yakındaki Cihazlar (Bluetooth)** iznini verin.
2. **Kulaklık Değiş** ile kulaklığınızı seçin — `Sol Tek (L)`, `Sağ Tek (R)` ve `Kutu (K)` şarjları otomatik görünür.
3. Aynı Wi-Fi ağındayken Windows HUD **`⚙ Ayarlar`** altındaki `PC Ağ` IP adresini Android uygulamasına girin *(Port: `18765`, Token: `buds-switcher-2026`)*.

### 3. iPhone Kullanımı
- **PC Başındayken:** Hiçbir kestirme gerekmeden doğrudan **Sanal Multipoint (`Ctrl + Alt + I`)** kullanın.
- **PC'den Uzaklaşırken (Apple Kestirmeler — Opsiyonel):**
  1. **URL İçeriğini Al:** `POST http://<PC-IP>:18765/disconnect` — Başlık: `Authorization: Bearer buds-switcher-2026`
  2. **Bekle:** `2 saniye`
  3. **Oynatma Hedefini Ayarla:** Kulaklığınızı seçin.

> **Windows Güvenlik Duvarı Port İzni (Yalnızca Android APK / iPhone Kestirme uzaktan kontrolü için):**
> Yönetici PowerShell'de bir kez çalıştırın:
> ```powershell
> New-NetFirewallRule -DisplayName "Buds Switcher" -Direction Inbound -Protocol TCP -LocalPort 18765 -Action Allow -Profile Private
> ```

---

## Kaynak Koddan Derleme

### Windows (Rust)
```powershell
# MSVC toolchain ile:
cargo build --release

# Veya MinGW GNU toolchain ile (harici DLL olmadan tek .exe):
cargo +stable-x86_64-pc-windows-gnu build --release
```

### Proje Yapısı
```text
buds-switcher/
├── src/
│   ├── main.rs          # Tek örnek kilidi, sistem tepsisi, kısayollar, sıfır-CPU olay döngüsü
│   ├── hud.rs           # tiny-skia + ab_glyph Liquid Glass Dynamic Island HUD & animasyonlar
│   ├── bluetooth.rs     # Win32 BluetoothFindFirstDevice / BluetoothSetServiceState (A2DP / HFP)
│   ├── a2dp_sink.rs     # WinRT AudioPlaybackConnection (Android & iPhone Sanal Multipoint)
│   ├── battery.rs       # BLE Fast Pair (0xFE2C), AirPods (0x004C), Xiaomi (0x038F) L/R/K pil okuyucu
│   ├── audio.rs         # Win32 Core Audio COM (IAudioEndpointVolume) canlı ses kontrolü
│   ├── desktop.rs       # Akıllı tam ekran / maximize algılama (WinEventHook + DWM)
│   ├── http_server.rs   # Yerel ağ HTTP API (/status, /connect, /disconnect, /toggle, /sink/toggle)
│   ├── config.rs        # buds-switcher.ini otomatik yapılandırma kaydı
│   └── startup.rs       # Windows başlangıç (HKCU\...\Run) & pano yardımcıları
├── android/             # Yerel Android eşlikçi uygulaması (Java + Android SDK)
├── assets/buds.png      # Gömülü kulaklık ürün ikonu
├── docs/                # README ekran görüntüleri
└── releases/            # Hazır taşınabilir ZIP paketi
```
