//! Language of the few core messages people read directly: key errors in the
//! panel and the phone pairing page. Prompts to Gemini don't depend on it.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiLang {
    Uk,
    Zh,
    Es,
    De,
    Ja,
    #[default]
    #[serde(other)]
    En,
}

impl UiLang {
    /// Returns Ukrainian when `Uk`, English otherwise.
    pub fn t(self, en: &'static str, uk: &'static str) -> &'static str {
        match self {
            UiLang::Uk => uk,
            _ => en,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            UiLang::En => "en",
            UiLang::Uk => "uk",
            UiLang::Zh => "zh",
            UiLang::Es => "es",
            UiLang::De => "de",
            UiLang::Ja => "ja",
        }
    }

    pub fn english_name(self) -> &'static str {
        match self {
            UiLang::En => "English",
            UiLang::Uk => "Ukrainian",
            UiLang::Zh => "Chinese",
            UiLang::Es => "Spanish",
            UiLang::De => "German",
            UiLang::Ja => "Japanese",
        }
    }

    /// From a browser's `Accept-Language`: picks a supported UI language if it's first.
    pub fn from_accept_language(header: Option<&str>) -> Self {
        let first = header.and_then(|h| h.split(',').next()).unwrap_or("").trim().to_ascii_lowercase();
        if first.starts_with("uk") {
            UiLang::Uk
        } else if first.starts_with("zh") {
            UiLang::Zh
        } else if first.starts_with("es") {
            UiLang::Es
        } else if first.starts_with("de") {
            UiLang::De
        } else if first.starts_with("ja") {
            UiLang::Ja
        } else {
            UiLang::En
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_language() {
        assert_eq!(UiLang::from_accept_language(Some("uk-UA,uk;q=0.9,en;q=0.8")), UiLang::Uk);
        assert_eq!(UiLang::from_accept_language(Some("zh-CN,zh;q=0.9")), UiLang::Zh);
        assert_eq!(UiLang::from_accept_language(Some("ja-JP,ja;q=0.9")), UiLang::Ja);
        assert_eq!(UiLang::from_accept_language(Some("en-US,uk;q=0.9")), UiLang::En);
        assert_eq!(UiLang::from_accept_language(None), UiLang::En);
    }
}
