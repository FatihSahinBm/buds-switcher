use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DenoiseLevel {
    #[default]
    Off,
    Medium,
    High,
}

impl DenoiseLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            DenoiseLevel::Off => "off",
            DenoiseLevel::Medium => "medium",
            DenoiseLevel::High => "high",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "medium" | "orta" | "1" => DenoiseLevel::Medium,
            "high" | "yuksek" | "yüksek" | "2" => DenoiseLevel::High,
            _ => DenoiseLevel::Off,
        }
    }

    pub fn is_enabled(self) -> bool {
        !matches!(self, DenoiseLevel::Off)
    }
}

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub headset_mac: Option<String>,
    pub sink_device_id: Option<String>,
    pub hfp_enabled: bool,
    pub desktop_only: bool,
    pub liquid_glass: bool,
    pub monitor_index: usize,
    pub denoise_level: DenoiseLevel,
    pub saved_physical_mic_id: Option<String>,
    pub language: Option<String>,
    pub auth_token: String,
    pub http_port: u16,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            headset_mac: None,
            sink_device_id: None,
            hfp_enabled: false,
            desktop_only: true,
            liquid_glass: true,
            monitor_index: 0,
            denoise_level: DenoiseLevel::Off,
            saved_physical_mic_id: None,
            language: None, // İlk açılışta Windows sistem dili otomatik algılanır
            auth_token: "buds-switcher-2026".to_string(),
            http_port: 18765,
        }
    }
}

fn config_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    Some(dir.join("buds-switcher.ini"))
}

impl AppConfig {
    pub fn load() -> Self {
        let mut cfg = Self::default();
        let path = match config_path() {
            Some(p) => p,
            None => return cfg,
        };
        let content = match fs::read_to_string(path) {
            Ok(c) => c,
            Err(_) => return cfg,
        };

        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                let key = k.trim();
                let val = v.trim();
                match key {
                    "headset_mac" if !val.is_empty() => cfg.headset_mac = Some(val.to_string()),
                    "sink_device_id" if !val.is_empty() => {
                        cfg.sink_device_id = Some(val.to_string())
                    }
                    "hfp_enabled" => cfg.hfp_enabled = val.eq_ignore_ascii_case("true") || val == "1",
                    "desktop_only" => {
                        cfg.desktop_only = val.eq_ignore_ascii_case("true") || val == "1"
                    }
                    "liquid_glass" => {
                        cfg.liquid_glass = val.eq_ignore_ascii_case("true") || val == "1"
                    }
                    "monitor_index" => {
                        if let Ok(idx) = val.parse::<usize>() {
                            cfg.monitor_index = idx;
                        }
                    }
                    "denoise_level" => {
                        cfg.denoise_level = DenoiseLevel::from_str_lossy(val);
                    }
                    "saved_physical_mic_id" if !val.is_empty() => {
                        cfg.saved_physical_mic_id = Some(val.to_string());
                    }
                    "language" if !val.is_empty() && !val.eq_ignore_ascii_case("auto") => {
                        cfg.language = Some(val.to_string())
                    }
                    "auth_token" if !val.is_empty() => cfg.auth_token = val.to_string(),
                    "http_port" => {
                        if let Ok(p) = val.parse::<u16>() {
                            if p >= 1024 {
                                cfg.http_port = p;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        cfg
    }

    pub fn save(&self) {
        let path = match config_path() {
            Some(p) => p,
            None => return,
        };
        let mut out = String::new();
        out.push_str("# Buds Switcher config\n");
        out.push_str(&format!(
            "headset_mac={}\n",
            self.headset_mac.as_deref().unwrap_or("")
        ));
        out.push_str(&format!(
            "sink_device_id={}\n",
            self.sink_device_id.as_deref().unwrap_or("")
        ));
        out.push_str(&format!("hfp_enabled={}\n", self.hfp_enabled));
        out.push_str(&format!("desktop_only={}\n", self.desktop_only));
        out.push_str(&format!("liquid_glass={}\n", self.liquid_glass));
        out.push_str(&format!("monitor_index={}\n", self.monitor_index));
        out.push_str(&format!("denoise_level={}\n", self.denoise_level.as_str()));
        out.push_str(&format!(
            "saved_physical_mic_id={}\n",
            self.saved_physical_mic_id.as_deref().unwrap_or("")
        ));
        out.push_str(&format!(
            "language={}\n",
            self.language.as_deref().unwrap_or("auto")
        ));
        out.push_str(&format!("auth_token={}\n", self.auth_token));
        out.push_str(&format!("http_port={}\n", self.http_port));
        let _ = fs::write(path, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denoise_level_roundtrip_and_default() {
        assert_eq!(DenoiseLevel::default(), DenoiseLevel::Off);
        assert!(!DenoiseLevel::Off.is_enabled());
        assert!(DenoiseLevel::Medium.is_enabled());
        assert!(DenoiseLevel::High.is_enabled());
        assert_eq!(DenoiseLevel::from_str_lossy("off"), DenoiseLevel::Off);
        assert_eq!(DenoiseLevel::from_str_lossy("orta"), DenoiseLevel::Medium);
        assert_eq!(DenoiseLevel::from_str_lossy("medium"), DenoiseLevel::Medium);
        assert_eq!(DenoiseLevel::from_str_lossy("yüksek"), DenoiseLevel::High);
        assert_eq!(DenoiseLevel::from_str_lossy("high"), DenoiseLevel::High);
        assert_eq!(DenoiseLevel::from_str_lossy("unknown"), DenoiseLevel::Off);
    }
}
