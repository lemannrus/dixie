//! Assistant personality presets, plus "match avatar" using an avatar pack's
//! optional `personality` description.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Personality {
    /// Use the active avatar pack's `personality` field (falls back to Friendly).
    #[default]
    Avatar,
    Friendly,
    Sarcastic,
    Tactical,
    Cozy,
}

impl Personality {
    pub fn as_str(self) -> &'static str {
        match self {
            Personality::Avatar => "avatar",
            Personality::Friendly => "friendly",
            Personality::Sarcastic => "sarcastic",
            Personality::Tactical => "tactical",
            Personality::Cozy => "cozy",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "avatar" | "auto" | "match" => Some(Personality::Avatar),
            "friendly" => Some(Personality::Friendly),
            "sarcastic" => Some(Personality::Sarcastic),
            "tactical" => Some(Personality::Tactical),
            "cozy" => Some(Personality::Cozy),
            _ => None,
        }
    }

    /// System-prompt paragraph for this personality.
    pub fn prompt(self, avatar_personality: Option<&str>) -> String {
        let desc = match self {
            Personality::Avatar => avatar_personality
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(FRIENDLY_DESC),
            Personality::Friendly => FRIENDLY_DESC,
            Personality::Sarcastic => {
                "Dry, witty and mildly sarcastic (like a cheeky sci-fi AI) — still genuinely helpful, never mean or long-winded."
            }
            Personality::Tactical => {
                "Crisp, calm tactical operator — concise callouts, zero fluff, mission-focused."
            }
            Personality::Cozy => {
                "Calm, cozy and encouraging companion — gentle, patient and relaxed."
            }
        };
        format!("\n\nPersonality: {desc}")
    }
}

const FRIENDLY_DESC: &str = "Warm, friendly gaming buddy — supportive, upbeat and casual.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_prompt() {
        assert_eq!(Personality::parse("avatar"), Some(Personality::Avatar));
        assert_eq!(Personality::parse("Sarcastic"), Some(Personality::Sarcastic));
        assert_eq!(Personality::parse("unknown"), None);
        assert!(Personality::Avatar.prompt(Some("Tiny cosmic entity.")).contains("Tiny cosmic entity."));
        assert!(Personality::Avatar.prompt(None).contains("friendly gaming buddy"));
        assert!(Personality::Tactical.prompt(Some("ignored")).contains("tactical operator"));
    }
}
