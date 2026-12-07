//! Reply language. Native-audio Live models pick the spoken language themselves
//! (speechConfig.languageCode is not supported there), so the choice goes into
//! the system prompt.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    /// Reply in whatever language the user speaks.
    Auto,
    Ru,
    Uk,
    En,
    De,
    Es,
    Fr,
    Pl,
}

impl Language {
    pub const ALL: [Language; 8] = [
        Language::Auto,
        Language::Ru,
        Language::Uk,
        Language::En,
        Language::De,
        Language::Es,
        Language::Fr,
        Language::Pl,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Language::Auto => "auto",
            Language::Ru => "ru",
            Language::Uk => "uk",
            Language::En => "en",
            Language::De => "de",
            Language::Es => "es",
            Language::Fr => "fr",
            Language::Pl => "pl",
        }
    }

    /// English name, for the prompt.
    fn english(self) -> &'static str {
        match self {
            Language::Auto => "",
            Language::Ru => "Russian",
            Language::Uk => "Ukrainian",
            Language::En => "English",
            Language::De => "German",
            Language::Es => "Spanish",
            Language::Fr => "French",
            Language::Pl => "Polish",
        }
    }

    /// Accepts `en`, `EN`, and BCP-47 like `en-US` (older DIXIE_LANGUAGE values).
    pub fn parse(s: &str) -> Option<Self> {
        let code = s.trim().to_lowercase();
        let code = code.split(['-', '_']).next().unwrap_or_default();
        Self::ALL.into_iter().find(|l| l.as_str() == code)
    }

    /// Appended to the system prompt.
    /// `fallback`: the language when Auto can't tell (the panel's interface language).
    pub fn prompt(self, fallback: crate::i18n::UiLang) -> String {
        match self {
            Language::Auto => format!(
                "\n\nLanguage: reply in the language the user speaks. If it's unclear, speak {}.",
                fallback.t("English", "Russian")
            ),
            l => format!(
                "\n\nLanguage: always speak {name} ({code}) in every reply, whatever language the \
                 user speaks, the game uses or these instructions are written in. \
                 Game titles and item names may stay as they are in the game.",
                name = l.english(),
                code = l.as_str()
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_codes() {
        assert_eq!(Language::parse("en"), Some(Language::En));
        assert_eq!(Language::parse("ru-RU"), Some(Language::Ru));
        assert_eq!(Language::parse("UK_ua"), Some(Language::Uk));
        assert_eq!(Language::parse("auto"), Some(Language::Auto));
        assert_eq!(Language::parse("xx"), None);
        for l in Language::ALL {
            assert_eq!(Language::parse(l.as_str()), Some(l));
        }
    }

    #[test]
    fn prompt_names_language() {
        use crate::i18n::UiLang;
        assert!(Language::En.prompt(UiLang::Ru).contains("English"));
        assert!(Language::Auto.prompt(UiLang::En).contains("unclear, speak English"));
        assert!(Language::Auto.prompt(UiLang::Ru).contains("unclear, speak Russian"));
    }
}
