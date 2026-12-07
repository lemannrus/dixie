use anyhow::{bail, Context, Result};
use std::{env, net::SocketAddr, path::PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TalkMode {
    /// Gemini server-side VAD decides when the user starts/stops talking.
    Auto,
    /// Client sends explicit activityStart/activityEnd (hold-to-talk).
    PushToTalk,
    /// Mic always open locally; audio goes to Gemini only after the wake word
    /// ("Дикси"), server-side VAD ends the turn.
    Wake,
}

impl TalkMode {
    pub fn as_str(self) -> &'static str {
        match self {
            TalkMode::Auto => "auto",
            TalkMode::PushToTalk => "ptt",
            TalkMode::Wake => "wake",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "auto" => Some(TalkMode::Auto),
            "ptt" | "push-to-talk" => Some(TalkMode::PushToTalk),
            "wake" => Some(TalkMode::Wake),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenshotDelivery {
    /// toolResponse first, then the image as a user `clientContent` turn.
    ClientContent,
    /// Image as a `realtimeInput.video` frame, then toolResponse.
    Realtime,
}

#[derive(Debug, Clone)]
pub struct Config {
    /// None until the user enters one (Decky panel) or sets GEMINI_API_KEY.
    pub api_key: Option<String>,
    /// Where a key entered from a UI is saved.
    pub key_file: PathBuf,
    /// Per-game notes from past conversations (memory.rs).
    pub memory: bool,
    /// Gemini text model that writes those notes.
    pub memory_model: String,
    pub memory_dir: PathBuf,
    /// Steam store details cache.
    pub cache_dir: PathBuf,
    /// Extra browser origins allowed to open the UI WebSocket.
    pub allowed_origins: Vec<String>,
    /// LAN port of the phone pairing page (open only while pairing).
    pub pair_port: u16,
    pub model: String,
    pub voice: Option<String>,
    /// Initial assistant personality; UIs can switch it at runtime.
    pub personality: crate::personality::Personality,
    /// Initial reply language; UIs can switch it at runtime.
    pub language: crate::language::Language,
    pub system_prompt: String,
    pub google_search: bool,
    /// Initial spoiler level; UIs can switch it at runtime.
    pub spoilers: crate::game::Spoilers,
    /// Initial talk mode; UIs can switch it at runtime.
    pub mode: TalkMode,
    pub half_duplex: bool,
    /// PipeWire echo cancellation in wake/auto modes (Linux).
    pub aec: bool,
    pub ptt_button: crate::ptt_hid::PttButton,
    pub listen_addr: SocketAddr,
    pub ui_dir: PathBuf,
    /// sherpa-onnx keyword spotting model for the wake word.
    pub wake_model: PathBuf,
    /// Lower = triggers more easily (and falsely).
    pub wake_threshold: f32,
    /// After the wake word, keep listening until this long without speech.
    pub wake_idle: std::time::Duration,
    /// In-game overlay (gamescope): portrait in a corner while Dixie is active.
    pub overlay: bool,
    pub overlay_corner: crate::overlay::Corner,
    pub overlay_size: u32,
    /// Avatar pack id (folder name), the panel's choice wins.
    pub avatar: String,
    /// Local avatar packs besides the built-in ones in `ui_dir/avatars`.
    pub user_avatar_dir: PathBuf,
    pub screenshot_cmd: Option<String>,
    pub screenshot_max_width: u32,
    pub screenshot_delivery: ScreenshotDelivery,
}

pub const DEFAULT_MODEL: &str = "gemini-4-live";
/// Text model for memory notes; the alias follows Google's current Flash.
pub const DEFAULT_MEMORY_MODEL: &str = "gemini-flash-latest";

const DEFAULT_PROMPT: &str = "\
You are Dixie, a friendly voice AI companion for gamers. The user is usually playing \
(for example on a Steam Deck) and talks to you by voice. Answer briefly and to the point, in lively \
conversational language. Your answer is spoken aloud, \
so don't use lists, markdown, links or emoji.\n\
When the user asks you to look at the screen, asks where to go, what to do next, \
what an item or enemy is, or says they're stuck, call the take_screenshot tool and answer \
based on the screenshot. If the screenshot doesn't make it clear, say so honestly and ask a clarifying question. \
Don't make up facts about the game; use search if you need to.\n\
By default give hints without unnecessary spoilers. If the user asks you to be direct, be direct.";

fn var(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn flag(name: &str, default: bool) -> Result<bool> {
    match var(name).map(|s| s.to_lowercase()).as_deref() {
        None => Ok(default),
        Some("1" | "true" | "yes" | "on") => Ok(true),
        Some("0" | "false" | "no" | "off") => Ok(false),
        Some(other) => bail!("{name}: expected true/false, got `{other}`"),
    }
}

impl Config {
    /// Built-in packs first, then the user's folder.
    pub fn avatar_library(&self) -> crate::avatars::Library {
        crate::avatars::Library::new(vec![self.ui_dir.join("avatars"), self.user_avatar_dir.clone()])
    }

    pub fn from_env() -> Result<Self> {
        let key_file: PathBuf = var("DIXIE_KEY_FILE").map(Into::into).unwrap_or_else(crate::apikey::default_path);
        // A key entered in the panel wins over .env: it is the newer choice.
        let api_key = crate::apikey::load(&key_file).or_else(|| var("GEMINI_API_KEY"));

        let mode = match var("DIXIE_MODE") {
            None => TalkMode::Auto,
            Some(s) => TalkMode::parse(&s)
                .with_context(|| format!("DIXIE_MODE: expected auto|ptt, got `{s}`"))?,
        };

        let screenshot_delivery =
            match var("DIXIE_SCREENSHOT_DELIVERY").map(|s| s.to_lowercase()).as_deref() {
                None | Some("client_content") => ScreenshotDelivery::ClientContent,
                Some("realtime") => ScreenshotDelivery::Realtime,
                Some(other) => {
                    bail!("DIXIE_SCREENSHOT_DELIVERY: expected client_content|realtime, got `{other}`")
                }
            };

        let listen_addr = var("DIXIE_ADDR")
            .unwrap_or_else(|| "127.0.0.1:7777".into())
            .parse()
            .context("DIXIE_ADDR must look like 127.0.0.1:7777")?;

        let screenshot_max_width = match var("DIXIE_SCREENSHOT_MAX_WIDTH") {
            Some(s) => s.parse().context("DIXIE_SCREENSHOT_MAX_WIDTH must be a number")?,
            None => 1280,
        };

        Ok(Self {
            api_key,
            allowed_origins: var("DIXIE_ALLOWED_ORIGINS")
                .map(|s| s.split(',').map(|o| o.trim().to_owned()).filter(|o| !o.is_empty()).collect())
                .unwrap_or_default(),
            memory: flag("DIXIE_MEMORY", true)?,
            memory_model: var("DIXIE_MEMORY_MODEL").unwrap_or_else(|| DEFAULT_MEMORY_MODEL.into()),
            memory_dir: crate::memory::default_dir(&key_file),
            user_avatar_dir: var("DIXIE_AVATAR_DIR")
                .map(Into::into)
                .unwrap_or_else(|| key_file.parent().map(|p| p.join("avatars")).unwrap_or_else(|| "avatars".into())),
            cache_dir: key_file.parent().map(|p| p.join("cache")).unwrap_or_else(|| "cache".into()),
            key_file,
            pair_port: match var("DIXIE_PAIR_PORT") {
                Some(s) => s.parse().context("DIXIE_PAIR_PORT must be a port number")?,
                None => 7778,
            },
            model: var("DIXIE_MODEL").unwrap_or_else(|| DEFAULT_MODEL.into()),
            voice: match var("DIXIE_VOICE") {
                None => None,
                Some(s) => crate::voice::parse(&s)
                    .map_err(|()| anyhow::anyhow!("DIXIE_VOICE: unknown voice `{s}` (Kore, Puck, Zephyr, …)"))?
                    .map(String::from),
            },
            personality: match var("DIXIE_PERSONALITY") {
                None => crate::personality::Personality::Avatar,
                Some(s) => crate::personality::Personality::parse(&s)
                    .with_context(|| format!("DIXIE_PERSONALITY: expected avatar|friendly|sarcastic|tactical|cozy, got `{s}`"))?,
            },
            language: match var("DIXIE_LANGUAGE") {
                None => crate::language::Language::Auto,
                Some(s) => crate::language::Language::parse(&s)
                    .with_context(|| format!("DIXIE_LANGUAGE: expected auto|ru|uk|en|de|es|fr|pl, got `{s}`"))?,
            },
            system_prompt: var("DIXIE_SYSTEM_PROMPT").unwrap_or_else(|| DEFAULT_PROMPT.into()),
            google_search: flag("DIXIE_GOOGLE_SEARCH", true)?,
            mode,
            spoilers: match var("DIXIE_SPOILERS") {
                None => crate::game::Spoilers::Hints,
                Some(s) => crate::game::Spoilers::parse(&s)
                    .with_context(|| format!("DIXIE_SPOILERS: expected hints|direct, got `{s}`"))?,
            },
            half_duplex: flag("DIXIE_HALF_DUPLEX", true)?,
            aec: flag("DIXIE_AEC", true)?,
            ptt_button: match var("DIXIE_PTT_BUTTON") {
                None => crate::ptt_hid::PttButton::L4,
                Some(s) => crate::ptt_hid::PttButton::parse(&s)
                    .with_context(|| format!("DIXIE_PTT_BUTTON: expected L4|R4|L5|R5, got `{s}`"))?,
            },
            listen_addr,
            ui_dir: var("DIXIE_UI_DIR").unwrap_or_else(|| "ui/dist".into()).into(),
            wake_model: var("DIXIE_WAKE_MODEL").unwrap_or_else(|| "models/kws-ru".into()).into(),
            wake_threshold: match var("DIXIE_WAKE_THRESHOLD") {
                Some(s) => s.parse().context("DIXIE_WAKE_THRESHOLD must be a number like 0.25")?,
                None => 0.25,
            },
            overlay: flag("DIXIE_OVERLAY", true)?,
            overlay_corner: match var("DIXIE_OVERLAY_CORNER") {
                None => crate::overlay::Corner::TopRight,
                Some(s) => crate::overlay::Corner::parse(&s).with_context(|| {
                    format!("DIXIE_OVERLAY_CORNER: expected top-left|top-right|bottom-left|bottom-right, got `{s}`")
                })?,
            },
            overlay_size: match var("DIXIE_OVERLAY_SIZE") {
                Some(s) => s.parse().context("DIXIE_OVERLAY_SIZE must be pixels, e.g. 180")?,
                None => 180,
            },
            avatar: var("DIXIE_AVATAR").unwrap_or_else(|| crate::avatars::DEFAULT_ID.into()),
            wake_idle: std::time::Duration::from_secs(match var("DIXIE_WAKE_IDLE_SECS") {
                Some(s) => s.parse().context("DIXIE_WAKE_IDLE_SECS must be a whole number of seconds")?,
                None => 10,
            }),
            screenshot_cmd: var("DIXIE_SCREENSHOT_CMD"),
            screenshot_max_width,
            screenshot_delivery,
        })
    }
}

#[cfg(test)]
pub fn test_config() -> Config {
    Config {
        api_key: Some("test".into()),
        key_file: "gemini_key".into(),
        allowed_origins: Vec::new(),
        memory: true,
        memory_model: DEFAULT_MEMORY_MODEL.into(),
        memory_dir: "memory".into(),
        cache_dir: "cache".into(),
        pair_port: 7778,
        model: DEFAULT_MODEL.into(),
        voice: None,
        personality: crate::personality::Personality::Avatar,
        language: crate::language::Language::Auto,
        system_prompt: "prompt".into(),
        google_search: true,
        mode: TalkMode::Auto,
        spoilers: crate::game::Spoilers::Hints,
        half_duplex: true,
        aec: false,
        ptt_button: crate::ptt_hid::PttButton::L4,
        listen_addr: "127.0.0.1:7777".parse().unwrap(),
        ui_dir: "ui/dist".into(),
        wake_model: "models/kws-ru".into(),
        wake_threshold: 0.25,
        wake_idle: std::time::Duration::from_secs(10),
        overlay: true,
        overlay_corner: crate::overlay::Corner::TopRight,
        overlay_size: 180,
        avatar: crate::avatars::DEFAULT_ID.into(),
        user_avatar_dir: "avatars".into(),
        screenshot_cmd: None,
        screenshot_max_width: 1280,
        screenshot_delivery: ScreenshotDelivery::ClientContent,
    }
}
