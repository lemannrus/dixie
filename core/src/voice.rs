//! Gemini Live prebuilt voices. The voice goes into the session setup, so
//! switching it needs a fresh session.

/// All prebuilt voice names Gemini Live accepts (case matters on the wire).
pub const VOICES: [&str; 30] = [
    "Zephyr", "Puck", "Charon", "Kore", "Fenrir", "Leda", "Orus", "Aoede", "Callirrhoe", "Autonoe",
    "Enceladus", "Iapetus", "Umbriel", "Algieba", "Despina", "Erinome", "Algenib", "Rasalgethi",
    "Laomedeia", "Achernar", "Alnilam", "Schedar", "Gacrux", "Pulcherrima", "Achird",
    "Zubenelgenubi", "Vindemiatrix", "Sadachbia", "Sadaltager", "Sulafat",
];

/// Phrase Dixie answers right after a voice switch, so the user hears the new voice.
pub const GREETING_PROMPT: &str =
    "Я только что сменил тебе голос. Скажи одну короткую весёлую фразу новым голосом, без вопросов.";

/// `Ok(None)` = model default (empty / "default"), `Ok(Some(name))` = canonical name.
pub fn parse(s: &str) -> Result<Option<&'static str>, ()> {
    let s = s.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("default") {
        return Ok(None);
    }
    VOICES.iter().find(|v| v.eq_ignore_ascii_case(s)).map(|v| Some(*v)).ok_or(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_is_case_insensitive() {
        assert_eq!(parse("kore"), Ok(Some("Kore")));
        assert_eq!(parse(" Sulafat "), Ok(Some("Sulafat")));
        assert_eq!(parse(""), Ok(None));
        assert_eq!(parse("default"), Ok(None));
        assert_eq!(parse("Siri"), Err(()));
    }
}
