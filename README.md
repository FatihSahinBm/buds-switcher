<div align="center">

**🌐 Dil / Language:** **🇹🇷 Türkçe** · [🇺🇸 **English**](README.en.md)

<br/>

<img src="assets/app-icon.svg" alt="Buds Switcher" width="112" />

# Buds Switcher

**Windows, Android ve iPhone için Liquid Glass Dynamic Island HUD & Sanal Multipoint Aracı**

Çift cihaz (multipoint) desteği olmayan Bluetooth kulaklıklarınızı (Redmi Buds 6 Active, AirPods, Galaxy Buds, JBL, Soundcore, Sony vb.) tek tıkla yönetin — telefon sesini (Android & iPhone) aynı anda PC kulaklığınıza aktarın.

[![Windows](https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/FatihSahinBm/buds-switcher/releases)
[![Android](https://img.shields.io/badge/Android-8.0%2B%20APK-3DDC84?style=for-the-badge&logo=android&logoColor=black)](https://github.com/FatihSahinBm/buds-switcher/releases)
[![iPhone](https://img.shields.io/badge/iPhone-A2DP%20Sink%20%26%20Shortcuts-000000?style=for-the-badge&logo=apple&logoColor=white)](#iphone-kullanımı)
[![Rust](https://img.shields.io/badge/Built%20with-Rust-DEA584?style=for-the-badge&logo=rust&logoColor=black)](Cargo.toml)
[![VirusTotal](https://img.shields.io/badge/VirusTotal-0%2F67%20Temiz-10B981?style=for-the-badge&logo=virustotal&logoColor=white)](https://www.virustotal.com/gui/file/713ca11ae7ec284d5dfe8d4740f5c247a707a5943280a3106008e18df87b9382)
[![Portable](https://img.shields.io/badge/Kurulumsuz-~2.6%20MB%20Tek%20EXE-2563EB?style=for-the-badge)](#indirme-ve-kurulum-releases)

<br/>

<img src="docs/hud-main.png" alt="Buds Switcher Liquid Glass HUD" width="760" />

</div>

---

## İndirme ve Kurulum (Releases)

Hiçbir ek program, Rust, .NET, Python veya mağaza uygulaması kurmanıza gerek yoktur. Taşınabilir paketi indirip doğrudan çalıştırabilirsiniz:

<div align="center">

[![Tam Paket İndir](https://img.shields.io/badge/⭐%20ANA%20PAKET%20(Önerilen)%20—%20Win%20%2B%20iPhone%20%2B%20Android-2563EB?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/FatihSahinBm/buds-switcher/raw/main/releases/BudsSwitcher-Windows-iPhone-Android.zip)
[![Windows + iPhone İndir](https://img.shields.io/badge/⬇%20Sadece%20Win%20%2B%20iPhone%20(ZIP)-000000?style=for-the-badge&logo=apple&logoColor=white)](https://github.com/FatihSahinBm/buds-switcher/raw/main/releases/BudsSwitcher-Windows-iPhone.zip)
[![Android APK İndir](https://img.shields.io/badge/⬇%20Android%20APK-059669?style=for-the-badge&logo=android&logoColor=white)](https://github.com/FatihSahinBm/buds-switcher/raw/main/releases/BudsSwitcher-Android.apk)
[![GitHub Releases](https://img.shields.io/badge/📦%20Releases-1E293B?style=for-the-badge)](https://github.com/FatihSahinBm/buds-switcher/releases)

</div>

| İndirme Dosyası | Platform | Boyut | Açıklama |
| :--- | :--- | :---: | :--- |
| ⭐ **[`BudsSwitcher-Windows-iPhone-Android.zip`](https://github.com/FatihSahinBm/buds-switcher/raw/main/releases/BudsSwitcher-Windows-iPhone-Android.zip)** | Windows + iPhone + Android | ~1.33 MB | **Ana Paket (Önerilen):** Kurulumsuz `BudsSwitcher.exe` + opsiyonel `BudsSwitcher-Android.apk` + rehberler. |
| **[`BudsSwitcher-Windows-iPhone.zip`](https://github.com/FatihSahinBm/buds-switcher/raw/main/releases/BudsSwitcher-Windows-iPhone.zip)** | Windows + iPhone | ~1.26 MB | Sadece Windows `.exe` + iPhone Sanal Multipoint & Apple Kestirmeler rehberi. |
| **[`BudsSwitcher-Android.apk`](https://github.com/FatihSahinBm/buds-switcher/raw/main/releases/BudsSwitcher-Android.apk)** | Android 8.0 – 15 | ~80 KB | *(Tamamen opsiyonel)* Doğrudan Android telefonunuza indirip kurabileceğiniz imzalı eşlikçi uygulama. |

### Telefona Uygulama (APK) Yüklemek Zorunlu mu? Güvenli mi?

> **Kısa Cevap: Hayır, telefona (Android veya iPhone) hiçbir uygulama yüklemeniz gerekmez!**

- **Sadece `BudsSwitcher.exe` Yeterlidir:** Bilgisayar başındayken **Sanal Multipoint** (`Ctrl + Alt + I` veya HUD'daki yeşil telefon ikonu) özelliğini kullanmak için telefonunuzu Windows Bluetooth ayarlarından normal şekilde eşleştirmeniz yeterlidir. Telefona hiçbir uygulama kurmadan hem Android hem iPhone sesi PC üzerinden kulaklığınıza gelir.
- **Neden `BudsSwitcher-Android.apk` Eklendi? (Tamamen Opsiyonel):** Bilgisayar başından kalkıp başka odaya giderken PC'ye dokunmadan telefon ekranından tek dokunuşla *"PC'den kes → telefona bağla"* yapmak, uzaktan PC Sanal Multipoint'i açıp kapatmak veya telefon ekranından Sol/Sağ/Kutu şarjına bakmak isteyen Android kullanıcıları için isteğe bağlı kolaylık olarak eklenmiştir. İhtiyacınız yoksa `.apk` dosyasını hiç kurmadan silebilirsiniz.
- **%100 Açık Kaynak & VirusTotal Doğrulaması (`0 / 67 Temiz`):**
  - Hem Windows ([`src/`](src/)) hem Android ([`android/src/`](android/src/com/budsswitcher/app/MainActivity.java)) kaynak kodlarının tamamı bu repoda açıktır; dışarıya hiçbir veri/telemetri gönderilmez (ağ trafiği yalnızca yerel Wi-Fi içindedir).
  - **VirusTotal Raporu (`BudsSwitcher-Windows-iPhone-Android.zip`):** [**0 / 67 Temiz — Raporu Görüntüle**](https://www.virustotal.com/gui/file/713ca11ae7ec284d5dfe8d4740f5c247a707a5943280a3106008e18df87b9382)
  - **SHA-256:** `713ca11ae7ec284d5dfe8d4740f5c247a707a5943280a3106008e18df87b9382`
- **Windows SmartScreen ("Bilinmeyen yayıncı") Uyarısı Çıkarsa:**
  - Uygulama ücretli bir Microsoft kod imzalama sertifikasıyla imzalanmadığı için Windows ilk açılışta *"Windows kişisel bilgisayarınızı korudu / Bilinmeyen yayıncı"* uyarısı gösterebilir. Bu durum tamamen normaldir: pencerede **Ek bilgi → Yine de çalıştır** butonuna tıklayın (veya `.exe` / `.zip` dosyasına sağ tıklayıp **Özellikler → Engellemeyi Kaldır** seçeneğini işaretleyin).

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

- **Sistem Çapında AI Mikrofon Gürültü Engelleme (`Yok | Orta | Yüksek`)**
  Discord, Valorant, CS2, Zoom, Chrome ve OBS dahil tüm Windows uygulamalarında çalışan Krisp benzeri saf Rust **RNNoise** motoru + yumuşak VAD gürültü kapısı (-24 dB Orta / -37 dB Yüksek). Kapalıyken `%0 CPU`, açıkken yalnızca `~%1–2 CPU` kullanır; ilk kullanımda ücretsiz Microsoft imzalı VB-CABLE sürücüsünü onayınızla otomatik kurar ve uygulamadan çıkıldığında orijinal mikrofonunuzu otomatik geri yükler.
- **Sanal Multipoint (Bluetooth A2DP Sink — Sıfır URL, Sıfır Kestirme)**
  Windows'un yerleşik WinRT `AudioPlaybackConnection` API'si ile eşli **Android veya iPhone** sesini Bluetooth üzerinden doğrudan PC'ye aktarır ve kulaklığınıza miksler. Oyun (CS2, Valorant vb.), YouTube ve Discord sesleriyle **aynı anda** telefonunuzdan gelen sesleri tek kulaklıktan duyarsınız.
- **Sol Tek (`L`), Sağ Tek (`R`) ve Şarj Kutusu (`K`) Pil Göstergesi**
  Hem Windows hem Android tarafında pasif BLE tarama ile **Google Fast Pair (`0xFE2C`)**, **Apple AirPods/Beats (`0x004C`)**, **Xiaomi (`0x038F`)** ve sistem pil metadatası üzerinden ayrı ayrı şarj durumu (ve şarj olma göstergesi) okunur.
- **Canlı Medya Kontrolü & Equalizer (Spotify / YouTube / Chrome — Windows SMTC)**
  PC'de müzik veya video çalarken HUD'da ve küçültülmüş mini kapsülde canlı animasyonlu ses dalgası, şarkı/sanatçı adı ve tek tıkla **Önceki / Oynat-Duraklat / Sonraki** kontrolü sunar; medya durduğunda çubuk otomatik gizlenir.
- **Gerçek Mikrofon Susturma & Mini Kapsül Uyarı İkonu**
  HUD'daki mikrofon tuşu Windows varsayılan mikrofonunu (WASAPI) anında susturur/açar. Panel küçültülmüşken bile mikrofon kapalıysa kapsülün sağında kırmızı üstü çizili mikrofon ikonu yanar.
- **Oyun Güvenli Otomatik Pop-up & %20 Düşük Pil Uyarısı**
  Kulaklık PC'ye bağlandığında veya pil %20 altına düştüğünde HUD 4 saniyeliğine otomatik açılıp geri küçülür — tam ekran oyun/uygulama açıkken asla araya girmez.
- **ANC / Şeffaf Mod (Transparency) Kontrolü**
  Destekleyen modellerde (AirPods Pro/Max/4 ANC, Galaxy Buds Pro/2/3/FE, Sony WF/WH-1000XM, Soundcore, Redmi/Xiaomi Buds Pro) Ayarlar'dan tek tıkla **ANC ↔ Şeffaf ↔ Kapalı** geçişi yapar; desteklemeyen modellerde bu satır otomatik gizlenir.
- **Çoklu Monitör, Hızlı Ses Çıkışı Değiştirici & Akıllı Marka İkonları**
  Ayarlar'dan HUD'un hangi monitörde görüneceğini seçebilir, tek tıkla **Kulaklık ↔ Hoparlör** arası geçiş yapabilir ve bağlı modele göre otomatik değişen marka/tip ikonları (AirPods, Galaxy Buds, Redmi Buds, Kafa Üstü vb.) görebilirsiniz.
- **Doğrudan Win32 Bluetooth Kontrolü & Stereo Kalite Koruması**
  Harici araç olmadan `BluetoothSetServiceState` ile **Müzik Modu** (yüksek kaliteli stereo) ve **Arama Modu** profilleri arasında tek tıkla geçiş yapar.
- **Akıllı Tam Ekran Gizleme & %0 CPU Derin Uyku**
  - Masaüstünde **bir veya birden fazla küçük/orta pencere açıkken HUD görünür kalır**.
  - Yalnızca bir oyun/video **tam ekran** açıldığında veya bir pencere **ekranı kapladığında (`Maximize` / %80+ ekran alanı)** yumuşak fade+glide animasyonuyla gizlenir ve `MsgWaitForMultipleObjectsEx` çekirdek beklemesinde **%0 CPU** derin uykuya geçer.
- **Otomatik Güncelleme & Çoklu Dil Desteği (`v1.3.0`)**
  Windows sistem dilini otomatik algılar (**Türkçe / English**) ve `⚙ Ayarlar` içinden anlık dil değiştirme sunar. Dahili GitHub Releases güncelleyici sayesinde yeni sürümler tek tıkla indirilir ve güncellenir; `×` kapatma butonu uygulamayı arka planda kalmadan tamamen sonlandırır.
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
3. Aynı Wi-Fi ağındayken bilgisayarınızın yerel IP adresini (`ipconfig`) Android uygulamasına girin *(Port: `18765`, Token: `buds-switcher-2026`)*.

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
│   ├── audio.rs         # Win32 Core Audio COM (ses seviyesi, gerçek mikrofon mute, hızlı çıkış değiştirici)
│   ├── media.rs         # WinRT SMTC (Spotify / YouTube / Chrome) canlı medya kontrolü
│   ├── anc.rs           # Winsock2 Bluetooth RFCOMM ANC / Şeffaf Mod kontrolü (AirPods, Buds, Sony vb.)
│   ├── desktop.rs       # Çoklu monitör + oyun güvenli tam ekran / maximize algılama (WinEventHook + DWM)
│   ├── updater.rs       # Dahili GitHub Releases otomatik güncelleyici
│   ├── http_server.rs   # Yerel ağ HTTP API (/status, /connect, /disconnect, /toggle, /sink/toggle)
│   ├── config.rs        # buds-switcher.ini otomatik yapılandırma kaydı
│   └── startup.rs       # Windows başlangıç (HKCU\...\Run) & pano yardımcıları
├── android/             # Yerel Android eşlikçi uygulaması (Java + Android SDK)
├── assets/buds.png      # Gömülü kulaklık ürün ikonu
├── docs/                # README ekran görüntüleri
└── releases/            # Hazır taşınabilir ZIP paketi
```
