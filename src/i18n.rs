//! Bilingual Japanese / English UI localization.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "ja")]
    Ja,
    #[serde(rename = "en")]
    En,
}

impl Language {
    pub fn toggle(self) -> Self {
        match self {
            Self::Ja => Self::En,
            Self::En => Self::Ja,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Ja => "JA",
            Self::En => "EN",
        }
    }

    /// Selects the Japanese or English string cleanly without runtime lookup overhead or missing keys.
    #[inline]
    pub fn pick<'a>(self, ja: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::Ja => ja,
            Self::En => en,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggles_language_and_picks_correctly() {
        let ja = Language::Ja;
        assert_eq!(ja.code(), "JA");
        assert_eq!(ja.pick("抵抗分圧", "Voltage Divider"), "抵抗分圧");
        let en = ja.toggle();
        assert_eq!(en, Language::En);
        assert_eq!(en.code(), "EN");
        assert_eq!(en.pick("抵抗分圧", "Voltage Divider"), "Voltage Divider");
    }
}
