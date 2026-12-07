//! Gemini Live prebuilt voices. The voice goes into the session setup, so
//! switching it needs a fresh session.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gender {
    Female,
    Male,
}

pub const FEMALE_VOICES: [&str; 14] = [
    "Zephyr", "Kore", "Leda", "Aoede", "Callirrhoe", "Autonoe", "Despina",
    "Erinome", "Laomedeia", "Achernar", "Gacrux", "Pulcherrima", "Vindemiatrix", "Sulafat",
];

pub const MALE_VOICES: [&str; 16] = [
    "Puck", "Charon", "Fenrir", "Orus", "Enceladus", "Iapetus", "Umbriel", "Algieba",
    "Algenib", "Rasalgethi", "Alnilam", "Schedar", "Achird", "Zubenelgenubi", "Sadachbia", "Sadaltager",
];

/// Phrase Dixie answers right after a voice switch, so the user hears the new voice.
pub const GREETING_PROMPT: &str =
    "I just changed your voice. Say one short, cheerful line in the new voice, no questions.";

/// `Ok(None)` = model default (empty / "default"), `Ok(Some(name))` = canonical name.
pub fn parse(s: &str) -> Result<Option<&'static str>, ()> {
    let s = s.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("default") {
        return Ok(None);
    }
    FEMALE_VOICES
        .iter()
        .chain(MALE_VOICES.iter())
        .find(|v| v.eq_ignore_ascii_case(s))
        .map(|v| Some(*v))
        .ok_or(())
}

/// Grammatical gender matching the selected voice; `None` for model default.
pub fn gender(voice: Option<&str>) -> Option<Gender> {
    let v = voice?;
    if FEMALE_VOICES.iter().any(|n| n.eq_ignore_ascii_case(v)) {
        Some(Gender::Female)
    } else if MALE_VOICES.iter().any(|n| n.eq_ignore_ascii_case(v)) {
        Some(Gender::Male)
    } else {
        None
    }
}

/// System-prompt instruction keeping self-reference gender aligned with the voice.
pub fn gender_prompt(voice: Option<&str>) -> &'static str {
    match gender(voice) {
        Some(Gender::Male) => {
            "\n\nGrammatical gender: you have a male voice. In gendered languages, refer to yourself in the masculine grammatical gender."
        }
        Some(Gender::Female) => {
            "\n\nGrammatical gender: you have a female voice. In gendered languages, refer to yourself in the feminine grammatical gender."
        }
        None => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_is_case_insensitive() {
        assert_eq!(parse("kore"), Ok(Some("Kore")));
        assert_eq!(parse(" Sulafat "), Ok(Some("Sulafat")));
        assert_eq!(parse("fenrir"), Ok(Some("Fenrir")));
        assert_eq!(parse(""), Ok(None));
        assert_eq!(parse("default"), Ok(None));
        assert_eq!(parse("Siri"), Err(()));
    }

    #[test]
    fn gender_matches_voice() {
        assert_eq!(gender(Some("Kore")), Some(Gender::Female));
        assert_eq!(gender(Some("Fenrir")), Some(Gender::Male));
        assert_eq!(gender(None), None);
        assert!(gender_prompt(Some("Fenrir")).contains("masculine"));
        assert!(gender_prompt(Some("Kore")).contains("feminine"));
        assert_eq!(gender_prompt(None), "");
    }
}
