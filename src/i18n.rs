use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Tr,
    En,
}

impl Lang {
    pub fn detect_system() -> Self {
        let lang_id = unsafe { GetUserDefaultUILanguage() };
        let primary = lang_id & 0x03FF;
        if primary == 0x1F {
            // LANG_TURKISH = 0x1F
            Lang::Tr
        } else {
            Lang::En
        }
    }

    pub fn from_code(code: Option<&str>) -> Self {
        match code.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            Some("tr") => Lang::Tr,
            Some("en") => Lang::En,
            _ => Self::detect_system(),
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::Tr => "tr",
            Lang::En => "en",
        }
    }

    pub fn t(self, tr: &'static str, en: &'static str) -> &'static str {
        match self {
            Lang::Tr => tr,
            Lang::En => en,
        }
    }
}
