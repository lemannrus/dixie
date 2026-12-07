//! Language of the few core messages people read directly: key errors in the
//! panel and the phone pairing page. Prompts to Gemini don't depend on it.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiLang {
    #[default]
    En,
    Ru,
}

impl UiLang {
    pub fn t(self, en: &'static str, ru: &'static str) -> &'static str {
        match self {
            UiLang::En => en,
            UiLang::Ru => ru,
        }
    }

    /// From a browser's `Accept-Language`: Russian if that's its first choice.
    pub fn from_accept_language(header: Option<&str>) -> Self {
        let first = header.and_then(|h| h.split(',').next()).unwrap_or("").trim().to_ascii_lowercase();
        if first.starts_with("ru") {
            UiLang::Ru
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
        assert_eq!(UiLang::from_accept_language(Some("ru-RU,ru;q=0.9,en;q=0.8")), UiLang::Ru);
        assert_eq!(UiLang::from_accept_language(Some("en-US,ru;q=0.9")), UiLang::En);
        assert_eq!(UiLang::from_accept_language(None), UiLang::En);
    }
}
