# Buds Switcher

Donanımsal çift cihaz (**multipoint**) desteği bulunmayan Bluetooth kulaklıklar için Windows ve Android/iPhone arasında tek tuşla hızlı geçiş ve **Sanal Multipoint** sağlayan, saf **Rust** ile geliştirilmiş hafif masaüstü aracı.

Harici bir çalışma zamanı (WebView2, .NET, Python vb.) gerektirmez; tek bir bağımsız `.exe` (~1.5 MB) olarak çalışır.

## Özellikler

- **Doğrudan Win32 Bluetooth Kontrolü:** `BluetoothSetServiceState` üzerinden eşleştirilmiş herhangi bir Bluetooth kulaklığa anında bağlanır veya bağlantıyı keser.
- **Sadece A2DP Stereo Modu:** İsteğe bağlı olarak HFP (Hands-Free / mikrofon) profilini kapalı tutarak Windows'ta ses kalitesinin düşmesini engeller.
- **Sanal Multipoint (Bluetooth A2DP Sink):** Windows WinRT `AudioPlaybackConnection` API'si ile iPhone veya Android telefonunuzun sesini Bluetooth üzerinden Windows'a aktarır; telefon ve PC seslerini aynı anda tek kulaklıktan duymanızı sağlar.
- **Liquid Glass Dynamic Island HUD:** `tiny-skia` + `ab_glyph` + Win32 `UpdateLayeredWindow` ile çizilen, canlı pil yüzdesi ve Windows ana ses kaydırıcısı içeren yarı saydam üst-orta panel.
- **Oyun / Tam Ekran Akıllı Gizleme & Sıfır-CPU Uyku:** `SetWinEventHook` ve `SHQueryUserNotificationState` ile oyun veya uygulama açıkken otomatik gizlenir ve `MsgWaitForMultipleObjectsEx` ile %0 CPU derin uykuya geçer; masaüstüne (`Win + D`) dönüldüğünde yumuşak animasyonla geri açılır.
- **Android Yardımcı Uygulaması (`BudsSwitcher-Android.apk`):** Aynı Wi-Fi ağı üzerinden PC bağlantısını kesip kulaklığı tek dokunuşla telefona alır veya PC'ye geri verir.
- **Yerel HTTP API & Kestirmeler Desteği:** `/status`, `/connect`, `/disconnect`, `/toggle` ve `/sink/toggle` uç noktaları (`Bearer` token korumalı, varsayılan port `18765`).

## Kısayollar

| Kısayol | İşlev |
| :--- | :--- |
| `Ctrl + Alt + B` | Seçili Bluetooth kulaklığa bağlan / bağlantıyı kes |
| `Ctrl + Alt + I` | Sanal Multipoint (Telefon Sesi -> PC) aç / kapat |
| `Ctrl + Alt + H` | Liquid Glass HUD panelini göster / gizle |

## Kurulum ve Derleme

### Windows (.exe)
```powershell
cargo build --release
```
*(MinGW `gnu` hedefiyle derlemek için: `cargo +stable-x86_64-pc-windows-gnu build --release`)*

Çıktı dosyası `target/release/buds-switcher.exe` konumunda oluşturulur. Ayarlar çalıştırılan klasörde `buds-switcher.ini` dosyasında saklanır.

### Windows Güvenlik Duvarı (Mobil Uygulama / Kestirmeler İçin)
Aynı Wi-Fi ağındaki telefonun yerel HTTP sunucusuna erişebilmesi için:
```powershell
New-NetFirewallRule -DisplayName "Buds Switcher HTTP" -Direction Inbound -Protocol TCP -LocalPort 18765 -Action Allow -Profile Private
```
