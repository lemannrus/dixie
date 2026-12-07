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
    Hello { mode: String, model: String, game: Option<String>, spoilers: String, language: String, voice: Option<String>, personality: String },
    Mode { mode: String },
    /// Running game title, or null when none is detected.
    Game { name: Option<String> },
    /// "hints" | "direct".
    Spoilers { level: String },
    Language { language: String },
    /// Prebuilt voice name, null = model default.
    Voice { voice: Option<String> },
    /// "avatar" | "friendly" | "sarcastic" | "tactical" | "cozy".
    Personality { personality: String },
    State { state: AvatarState },
    /// Output voice loudness 0..1, ~30 Hz while it changes. Drives the mouth.
    Level { value: f32 },
    /// Incremental transcript fragment; UI concatenates fragments until `turn_end`.
    Transcript { role: Role, text: String },
    TurnEnd,
    /// Base64 JPEG of the screenshot just sent to Gemini.
    Screenshot { data: String },
    Error { message: String },
    /// Whether a Gemini key is configured. `hint` = last 4 chars, never the key.
    /// `error` is set when a key from a UI was rejected (the old state stays).
    ApiKey { set: bool, hint: Option<String>, error: Option<String> },
    /// Notes Dixie keeps about the current game (or general talk when `game` is null).
    Memory { enabled: bool, game: Option<String>, text: Option<String>, updated: Option<u64> },
    /// Selected avatar pack (None = no valid pack installed) and the packs to pick from.
    Avatar { current: Option<crate::avatars::Spec>, list: Vec<crate::avatars::Entry> },
    /// Phone pairing: `url` + QR (SVG) while open, all None once closed.
    Pairing { url: Option<String>, qr_svg: Option<String>, error: Option<String> },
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
    /// Prebuilt voice name ("Kore", …), "" = model default. Restarts the session.
    /// `quiet`: skip the sample phrase (used when re-applying saved settings on reconnect).
    SetVoice {
        voice: String,
        #[serde(default)]
        quiet: bool,
    },
    /// "avatar" | "friendly" | "sarcastic" | "tactical" | "cozy". Restarts the session.
    SetPersonality { personality: String },
    /// In-game overlay: on/off and corner ("top-left" | "top-right" | "bottom-left" | "bottom-right").
    SetOverlay { enabled: bool, corner: String },
    /// Avatar pack id (folder name). Answer: `avatar` event.
    SetAvatar { id: String },
    /// Checks the key against Gemini, then saves and uses it. Answer: `api_key` event.
    SetApiKey { key: String },
    /// Forgets the saved key; Dixie goes offline until a new one arrives.
    ClearApiKey,
    /// Running game details from the Steam client (playtime, achievements).
    GameInfo(crate::gameinfo::ClientInfo),
    /// Answer: `memory` event for the current game.
    GetMemory,
    SetMemory { enabled: bool },
    /// Deletes the notes about the current game.
    ForgetMemory,
    /// Opens a one-time LAN page for entering the key from a phone (answer: `pairing`).
    StartPairing,
    StopPairing,
    /// Language of core messages shown in this UI (key errors): "en" | "ru".
    SetUiLanguage { language: crate::i18n::UiLang },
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
        let c: UiCommand = serde_json::from_str(r#"{"type":"set_api_key","key":"AIza"}"#).unwrap();
        assert!(matches!(c, UiCommand::SetApiKey { key } if key == "AIza"));
        let s = serde_json::to_string(&UiEvent::ApiKey { set: true, hint: Some("…abcd".into()), error: None }).unwrap();
        assert_eq!(s, r#"{"type":"api_key","set":true,"hint":"…abcd","error":null}"#);
    }
}
