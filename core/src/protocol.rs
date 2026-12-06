//! JSON messages between the core and UI clients (browser page, later Tauri / Decky).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AvatarState {
    Connecting,
    Idle,
    Listening,
    Thinking,
    Looking,
    Speaking,
    Error,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    User,
    Dixie,
}

/// Core -> UI.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiEvent {
    Hello { mode: String, model: String, game: Option<String>, spoilers: String, language: String },
    Mode { mode: String },
    /// Running game title, or null when none is detected.
    Game { name: Option<String> },
    /// "hints" | "direct".
    Spoilers { level: String },
    Language { language: String },
    State { state: AvatarState },
    /// Output voice loudness 0..1, ~30 Hz while it changes. Drives the mouth.
    Level { value: f32 },
    /// Incremental transcript fragment; UI concatenates fragments until `turn_end`.
    Transcript { role: Role, text: String },
    TurnEnd,
    /// Base64 JPEG of the screenshot just sent to Gemini.
    Screenshot { data: String },
    Error { message: String },
}

/// UI -> core.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiCommand {
    Ptt { down: bool },
    Text { text: String },
    Screenshot,
    /// "auto" | "ptt". Reconnects the Gemini session with the new turn-taking config.
    SetMode { mode: String },
    /// "L4" | "R4" | "L5" | "R5": back grip used for hardware push-to-talk.
    SetPttButton { button: String },
    /// "hints" | "direct". Restarts the Gemini session (new system prompt).
    SetSpoilers { level: String },
    SetLanguage { language: String },
    /// In-game overlay: on/off and corner ("top-left" | "top-right" | "bottom-left" | "bottom-right").
    SetOverlay { enabled: bool, corner: String },
    /// Diagnostics from a UI client, written to the core log.
    Log { message: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_json_shape() {
        let s = serde_json::to_string(&UiEvent::State { state: AvatarState::Speaking }).unwrap();
        assert_eq!(s, r#"{"type":"state","state":"speaking"}"#);
        let s = serde_json::to_string(&UiEvent::TurnEnd).unwrap();
        assert_eq!(s, r#"{"type":"turn_end"}"#);
    }

    #[test]
    fn command_parse() {
        let c: UiCommand = serde_json::from_str(r#"{"type":"ptt","down":true}"#).unwrap();
        assert!(matches!(c, UiCommand::Ptt { down: true }));
        let c: UiCommand = serde_json::from_str(r#"{"type":"screenshot"}"#).unwrap();
        assert!(matches!(c, UiCommand::Screenshot));
    }
}
