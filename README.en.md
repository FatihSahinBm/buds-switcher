<div align="center">

**🌐 Language / Dil:** [🇹🇷 **Türkçe**](README.md) · **🇺🇸 English**

<br/>

<img src="assets/app-icon.svg" alt="Buds Switcher" width="112" />

# Buds Switcher

**Liquid Glass Dynamic Island HUD & Virtual Multipoint for Windows, Android, and iPhone**

Manage Bluetooth earbuds without hardware multipoint (Redmi Buds 6 Active, AirPods, Galaxy Buds, JBL, Soundcore, Sony, etc.) with one click — stream your phone audio (Android & iPhone) directly to your PC headset simultaneously.

[![Windows](https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/FatihSahinBm/buds-switcher/releases)
[![Android](https://img.shields.io/badge/Android-8.0%2B%20APK-3DDC84?style=for-the-badge&logo=android&logoColor=black)](https://github.com/FatihSahinBm/buds-switcher/releases)
[![iPhone](https://img.shields.io/badge/iPhone-A2DP%20Sink%20%26%20Shortcuts-000000?style=for-the-badge&logo=apple&logoColor=white)](#iphone-usage)
[![Rust](https://img.shields.io/badge/Built%20with-Rust-DEA584?style=for-the-badge&logo=rust&logoColor=black)](Cargo.toml)
[![VirusTotal](https://img.shields.io/badge/VirusTotal-0%2F67%20Clean-10B981?style=for-the-badge&logo=virustotal&logoColor=white)](https://www.virustotal.com/gui/file/713ca11ae7ec284d5dfe8d4740f5c247a707a5943280a3106008e18df87b9382)
[![Portable](https://img.shields.io/badge/Portable-~2.6%20MB%20Single%20EXE-2563EB?style=for-the-badge)](#download--installation-releases)

<br/>

<img src="docs/hud-main.png" alt="Buds Switcher Liquid Glass HUD" width="760" />

</div>

---

## Download & Installation (Releases)

No extra runtime, Rust, .NET, Python, or Store app is required. Just download the portable package and run it directly:

<div align="center">

[![Download Full Package](https://img.shields.io/badge/⭐%20MAIN%20PACKAGE%20(Recommended)%20—%20Win%20%2B%20iPhone%20%2B%20Android-2563EB?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/FatihSahinBm/buds-switcher/raw/main/releases/BudsSwitcher-Windows-iPhone-Android.zip)
[![Download Windows + iPhone](https://img.shields.io/badge/⬇%20Win%20%2B%20iPhone%20Only%20(ZIP)-000000?style=for-the-badge&logo=apple&logoColor=white)](https://github.com/FatihSahinBm/buds-switcher/raw/main/releases/BudsSwitcher-Windows-iPhone.zip)
[![Download Android APK](https://img.shields.io/badge/⬇%20Android%20APK-059669?style=for-the-badge&logo=android&logoColor=white)](https://github.com/FatihSahinBm/buds-switcher/raw/main/releases/BudsSwitcher-Android.apk)
[![GitHub Releases](https://img.shields.io/badge/📦%20Releases-1E293B?style=for-the-badge)](https://github.com/FatihSahinBm/buds-switcher/releases)

</div>

| Download File | Platform | Size | Description |
| :--- | :--- | :---: | :--- |
| ⭐ **[`BudsSwitcher-Windows-iPhone-Android.zip`](https://github.com/FatihSahinBm/buds-switcher/raw/main/releases/BudsSwitcher-Windows-iPhone-Android.zip)** | Windows + iPhone + Android | ~1.33 MB | **Main Package (Recommended):** Portable `BudsSwitcher.exe` + optional `BudsSwitcher-Android.apk` + guides. |
| **[`BudsSwitcher-Windows-iPhone.zip`](https://github.com/FatihSahinBm/buds-switcher/raw/main/releases/BudsSwitcher-Windows-iPhone.zip)** | Windows + iPhone | ~1.26 MB | Windows `.exe` + iPhone Virtual Multipoint & Apple Shortcuts guide only. |
| **[`BudsSwitcher-Android.apk`](https://github.com/FatihSahinBm/buds-switcher/raw/main/releases/BudsSwitcher-Android.apk)** | Android 8.0 – 15 | ~80 KB | *(Optional)* Signed native Android companion app for one-tap switching & L/R/Case battery. |

### Do I Need to Install the Phone App (APK)? Is It Safe?

> **Short answer: No — you don't need to install anything on your phone (Android or iPhone)!**

- **`BudsSwitcher.exe` Alone Is Enough:** To use **Virtual Multipoint** (`Ctrl + Alt + I` or the green phone icon on the HUD), simply pair your Android or iPhone with Windows Bluetooth as usual. Phone audio plays through your PC headset with zero phone apps installed.
- **Why Is `BudsSwitcher-Android.apk` Included? (100% Optional):** It is purely an optional convenience for Android users who want to walk away from their PC and tap *"Disconnect PC → Connect to Phone"* from their phone screen, toggle PC Virtual Multipoint remotely, or view L/R/Case battery on their phone. If you don't need it, simply skip/delete the `.apk`.
- **100% Open Source & VirusTotal Verified (`0 / 67 Clean`):**
  - Full Windows ([`src/`](src/)) and Android ([`android/src/`](android/src/com/budsswitcher/app/MainActivity.java)) source code is open in this repository; no telemetry or external network calls are made (HTTP API is strictly local LAN).
  - **VirusTotal Report (`BudsSwitcher-Windows-iPhone-Android.zip`):** [**0 / 67 Clean — View Report**](https://www.virustotal.com/gui/file/713ca11ae7ec284d5dfe8d4740f5c247a707a5943280a3106008e18df87b9382)
  - **SHA-256:** `713ca11ae7ec284d5dfe8d4740f5c247a707a5943280a3106008e18df87b9382`
- **If Windows SmartScreen Shows "Unknown Publisher":**
  - Because this open-source app does not use a paid Microsoft Authenticode certificate, Windows may show *"Windows protected your PC / Unknown publisher"* on first launch. This is completely normal: click **More info → Run anyway** (or right-click the `.zip` / `.exe` → **Properties → Unblock**).

---

## UI Previews

<table>
  <tr>
    <td align="center" width="66%">
      <b>Settings Drawer & Device Switcher</b><br/><br/>
      <img src="docs/hud-settings.png" alt="Settings Drawer" width="100%" />
    </td>
    <td align="center" width="34%">
      <b>Collapsed Mini Pill</b><br/><br/>
      <img src="docs/hud-collapsed.png" alt="Collapsed Pill" width="100%" />
      <br/><br/>
      <sub>Click the top <code>^</code> notch to collapse the HUD into a sleek Dynamic Island pill.</sub>
    </td>
  </tr>
</table>

---

## Key Features

- **System-Wide AI Microphone Noise Suppression (`Off | Med | High`)**
  Krisp-style real-time microphone noise cancellation across Discord, Valorant, CS2, Zoom, Chrome, and OBS powered by pure-Rust **RNNoise** + smooth VAD noise gate (-24 dB Medium / -37 dB High). Uses `0% CPU` when Off and `~1–2% CPU` when active; automatically sets up the free WHQL-signed VB-CABLE driver with your approval on first use and always restores your original microphone on exit.
- **Virtual Multipoint (Bluetooth A2DP Sink — Zero URLs, Zero Shortcuts)**
  Uses Windows' built-in WinRT `AudioPlaybackConnection` API to stream audio from your paired **Android or iPhone** directly into Windows and mix it into your headset. Hear phone audio (Reels, YouTube, WhatsApp voice notes, notifications) **at the same time** as PC games (CS2, Valorant, etc.) and Discord.
- **Left (`L`), Right (`R`), and Case (`K`) Battery Levels**
  Passive BLE scanning on both Windows and Android reads individual Left, Right, and Charging Case percentages (+ charging state) via **Google Fast Pair (`0xFE2C`)**, **Apple AirPods/Beats (`0x004C`)**, **Xiaomi (`0x038F`)**, and OS battery metadata.
- **Live Media Controls & Equalizer (Spotify / YouTube / Chrome — Windows SMTC)**
  Displays an animated equalizer, track/artist title, and one-click **Previous / Play-Pause / Next** controls right on the HUD and collapsed mini pill, automatically hiding when no media is active.
- **Real Mic Mute & Collapsed Slashed-Mic Indicator**
  The HUD mic button directly toggles Windows default microphone mute (WASAPI). Even when collapsed into the mini pill, a red slashed-mic indicator lights up whenever your mic is muted.
- **Game-Safe 4s Auto-Popup & 20% Low-Battery Alert**
  Automatically pops up for 4 seconds on headset connect or when battery drops to 20% or below — never interrupts fullscreen games or apps.
- **ANC / Transparency Control (Supported Models)**
  Switch between **ANC ↔ Transparency ↔ Off** directly from Settings on supported headsets (AirPods Pro/Max/4 ANC, Galaxy Buds Pro/2/3/FE, Sony WF/WH-1000XM, Soundcore, Redmi/Xiaomi Buds Pro); automatically hidden on unsupported models.
- **Multi-Monitor Support, Fast Audio Output Switcher & Brand-Aware Icons**
  Choose which monitor hosts the HUD, switch **Headset ↔ Speakers** with one click, and see automatic brand/type icons (AirPods, Galaxy Buds, Redmi Buds, Over-Ear, etc.).
- **Direct Win32 Bluetooth Control & Stereo Quality Protection**
  Manages **Music Mode** (high-quality stereo) and **Call Mode** via native `BluetoothSetServiceState` with zero external tools.
- **Smart Fullscreen Auto-Hide & 0% CPU Deep Sleep**
  - Stays visible on the desktop even when **one or more small/medium windows** are open.
  - Smoothly fades and glides away only when a game/video enters **fullscreen** or a window is **maximized / covers ~80%+ of the screen**, then enters **0% CPU** kernel sleep (`MsgWaitForMultipleObjectsEx`).
- **Built-in Auto-Updater & Bilingual UI (`v1.3.0`)**
  Automatically opens in your Windows system language (**English / Türkçe**) with an instant switcher inside `⚙ Settings`. Checks GitHub Releases for updates with one-click self-update; clicking `×` cleanly exits the app with no lingering background process.
- **Single-Instance Protection**
  Clicking `.exe` or the Android app multiple times never spawns duplicate instances — it smoothly wakes the existing HUD instead.
- **Universal Device Support**
  Automatically discovers all paired Bluetooth headsets and phones; switch anytime via **`⚙ Settings → Kulaklık Değiş / Telefon Değiş`** and preferences are saved to `buds-switcher.ini`.

---

## Keyboard Shortcuts (Windows)

| Shortcut | Action |
| :--- | :--- |
| **`Ctrl + Alt + B`** | Connect / Disconnect selected Bluetooth headset |
| **`Ctrl + Alt + I`** | Toggle Phone Audio — Virtual Multipoint (Android / iPhone) |
| **`Ctrl + Alt + H`** | Show / Hide Liquid Glass HUD |

---

## Quick Start

### 1. Virtual Multipoint (Android & iPhone — Easiest)
1. Keep your earbuds connected to Windows.
2. Pair your Android or iPhone in Windows **Settings → Bluetooth & devices**.
3. Click the middle **green Phone + Audio icon** on the HUD (or press **`Ctrl + Alt + I`**).
4. All phone audio now plays through your PC earbuds alongside your PC audio.

### 2. Android App (`BudsSwitcher-Android.apk` — Optional)
1. Install `BudsSwitcher-Android.apk` on your Android phone and grant **Nearby Devices (Bluetooth)** permission.
2. Select your headset — `L`, `R`, and `Case` battery levels appear automatically.
3. Enter your PC's local Wi-Fi IP (`ipconfig`) into the Android app *(Port: `18765`, Token: `buds-switcher-2026`)*.

### 3. iPhone Usage
- **At your desk:** Use **Virtual Multipoint (`Ctrl + Alt + I`)** with zero setup on iOS.
- **Walking away from PC (Apple Shortcuts — Optional):**
  1. **Get Contents of URL:** `POST http://<PC-IP>:18765/disconnect` — Header: `Authorization: Bearer buds-switcher-2026`
  2. **Wait:** `2 seconds`
  3. **Set Playback Destination:** Select your earbuds.

> **Windows Firewall Rule (Only needed for remote Android APK / iPhone Shortcuts control):**
> Run once in Administrator PowerShell:
> ```powershell
> New-NetFirewallRule -DisplayName "Buds Switcher" -Direction Inbound -Protocol TCP -LocalPort 18765 -Action Allow -Profile Private
> ```

---

## Building from Source

```powershell
# With MSVC toolchain:
cargo build --release

# Or with MinGW GNU toolchain (standalone single .exe, zero external DLLs):
cargo +stable-x86_64-pc-windows-gnu build --release
```
