//! Minimal Gemini Live API (BidiGenerateContent) WebSocket client.
//! Docs: https://ai.google.dev/api/live

use crate::config::{Config, TalkMode};
use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

const ENDPOINT: &str = "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";

pub const SCREENSHOT_TOOL: &str = "take_screenshot";
/// Wake mode: the name is mostly cut off before audio reaches Gemini, but a
/// fragment ("…кси") can slip through; don't greet over the user's request.
const WAKE_PROMPT: &str = "\n\nThe user calls you by voice, \"Dixie\", then a beep sounds. If an utterance contains \
nothing but your name or a fragment of it, answer with a single word, \"Yes?\", in the conversation's language. \
Don't greet and don't offer help.";
pub const MIC_MIME: &str = "audio/pcm;rate=16000";
const DEFAULT_OUTPUT_RATE: u32 = 24_000;

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionCall {
    pub id: String,
    pub name: String,
    pub args: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ServerEvent {
    SetupComplete,
    Audio { pcm: Vec<i16>, rate: u32 },
    InputTranscript(String),
    OutputTranscript(String),
    Text(String),
    Interrupted,
    GenerationComplete,
    TurnComplete,
    ToolCall(Vec<FunctionCall>),
    ToolCallCancellation(Vec<String>),
    GoAway(String),
    ResumptionHandle(String),
}

pub struct LiveSession {
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
}

impl LiveSession {
    pub async fn connect(
        cfg: &Config,
        api_key: &str,
        mode: TalkMode,
        resume: Option<&str>,
        context: &str,
    ) -> Result<Self> {
        let url = format!("{ENDPOINT}?key={api_key}");
        let (ws, _) = connect_async(url.as_str())
            .await
            .context("cannot open WebSocket to Gemini Live")?;
        let mut session = Self { ws };
        session.send(setup_message(cfg, mode, resume, context)).await?;

        tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                match session.next_events().await? {
                    None => bail!("Gemini closed the connection before setupComplete"),
                    Some(evs) if evs.contains(&ServerEvent::SetupComplete) => return Ok(()),
                    Some(_) => {}
                }
            }
        })
        .await
        .context("timed out waiting for setupComplete")??;
        Ok(session)
    }

    pub async fn send(&mut self, msg: Value) -> Result<()> {
        self.ws
            .send(Message::Text(msg.to_string().into()))
            .await
            .context("send to Gemini failed")
    }

    /// Next batch of parsed events. `Ok(None)` = clean close. Cancel-safe.
    pub async fn next_events(&mut self) -> Result<Option<Vec<ServerEvent>>> {
        loop {
            let Some(msg) = self.ws.next().await else {
                return Ok(None);
            };
            match msg.context("receive from Gemini failed")? {
                Message::Text(t) => return parse_server_message(t.as_str()).map(Some),
                Message::Binary(b) => {
                    let s = std::str::from_utf8(&b).context("non-UTF8 binary frame")?;
                    return parse_server_message(s).map(Some);
                }
                Message::Close(Some(frame)) => {
                    bail!("Gemini closed the connection: {} {}", u16::from(frame.code), frame.reason)
                }
                Message::Close(None) => return Ok(None),
                _ => continue, // ping/pong handled by tungstenite
            }
        }
    }

    pub async fn close(mut self) {
        let _ = self.ws.close(None).await;
    }
}

fn screenshot_declaration() -> Value {
    json!({
        "name": SCREENSHOT_TOOL,
        "description": "Takes a screenshot of the user's current screen (usually the game) and sends it to you as an image. \
Call it when the user asks you to look at the screen, asks where to go, what to do next, what an item/enemy/place is, or says they're stuck.",
        "parameters": {
            "type": "OBJECT",
            "properties": {
                "reason": {
                    "type": "STRING",
                    "description": "Briefly: what to look for in the screenshot."
                }
            }
        }
    })
}

/// `context` is appended to the system prompt (current game, spoiler level).
pub fn setup_message(cfg: &Config, mode: TalkMode, resume: Option<&str>, context: &str) -> Value {
    let mut speech = serde_json::Map::new();
    if let Some(voice) = &cfg.voice {
        speech.insert(
            "voiceConfig".into(),
            json!({ "prebuiltVoiceConfig": { "voiceName": voice } }),
        );
    }

    let mut generation = json!({ "responseModalities": ["AUDIO"] });
    if !speech.is_empty() {
        generation["speechConfig"] = Value::Object(speech);
    }

    let mut declarations = vec![screenshot_declaration()];
    declarations.extend(crate::steam::declarations());
    declarations.push(crate::gameinfo::declaration());
    if crate::brave::enabled() {
        declarations.push(crate::brave::declaration());
    }
    if crate::deck::enabled() {
        declarations.push(crate::deck::declaration());
    }
    let mut tools = vec![json!({ "functionDeclarations": declarations })];
    if cfg.google_search {
        tools.push(json!({ "googleSearch": {} }));
    }

    let model = if cfg.model.starts_with("models/") {
        cfg.model.clone()
    } else {
        format!("models/{}", cfg.model)
    };

    let mut setup = json!({
        "model": model,
        "generationConfig": generation,
        "systemInstruction": { "parts": [{ "text": format!("{}{context}", cfg.system_prompt) }] },
        "tools": tools,
        "inputAudioTranscription": {},
        "outputAudioTranscription": {},
        // Removes the 15 min (audio) / 2 min (audio+video) session limits.
        "contextWindowCompression": { "slidingWindow": {} },
        "sessionResumption": match resume {
            Some(handle) => json!({ "handle": handle }),
            None => json!({}),
        },
    });
    match mode {
        TalkMode::PushToTalk => {
            setup["realtimeInputConfig"] = json!({ "automaticActivityDetection": { "disabled": true } });
        }
        // "Дикси… где я?": tolerate a pause after the name instead of answering it alone.
        TalkMode::Wake => {
            setup["systemInstruction"]["parts"][0]["text"] =
                Value::from(format!("{}{context}{WAKE_PROMPT}", cfg.system_prompt));
            setup["realtimeInputConfig"] = json!({ "automaticActivityDetection": {
                "endOfSpeechSensitivity": "END_SENSITIVITY_LOW",
                "silenceDurationMs": 1000,
            } });
        }
        TalkMode::Auto => {}
    }
    json!({ "setup": setup })
}

pub fn audio_chunk(pcm: &[i16]) -> Value {
    let bytes: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
    json!({ "realtimeInput": { "audio": { "data": B64.encode(bytes), "mimeType": MIC_MIME } } })
}

pub fn image_frame(jpeg: &[u8]) -> Value {
    json!({ "realtimeInput": { "video": { "data": B64.encode(jpeg), "mimeType": "image/jpeg" } } })
}

pub fn activity_start() -> Value {
    json!({ "realtimeInput": { "activityStart": {} } })
}

pub fn activity_end() -> Value {
    json!({ "realtimeInput": { "activityEnd": {} } })
}

/// Mic stream paused (server VAD mode): flush buffered audio.
pub fn audio_stream_end() -> Value {
    json!({ "realtimeInput": { "audioStreamEnd": true } })
}

pub fn text_turn(text: &str) -> Value {
    json!({ "clientContent": {
        "turns": [{ "role": "user", "parts": [{ "text": text }] }],
        "turnComplete": true
    }})
}

pub fn image_turn(jpeg: &[u8], text: &str, turn_complete: bool) -> Value {
    json!({ "clientContent": {
        "turns": [{ "role": "user", "parts": [
            { "inlineData": { "mimeType": "image/jpeg", "data": B64.encode(jpeg) } },
            { "text": text }
        ]}],
        "turnComplete": turn_complete
    }})
}

pub fn tool_response(id: &str, name: &str, response: Value) -> Value {
    json!({ "toolResponse": { "functionResponses": [{ "id": id, "name": name, "response": response }] } })
}

fn rate_from_mime(mime: &str) -> u32 {
    mime.split(';')
        .filter_map(|p| p.trim().strip_prefix("rate="))
        .find_map(|r| r.parse().ok())
        .unwrap_or(DEFAULT_OUTPUT_RATE)
}

pub fn parse_server_message(raw: &str) -> Result<Vec<ServerEvent>> {
    let v: Value = serde_json::from_str(raw).context("invalid JSON from Gemini")?;
    let mut out = Vec::new();
    let text_at = |v: &Value, ptr: &str| {
        v.pointer(ptr)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };

    if v.get("setupComplete").is_some() {
        out.push(ServerEvent::SetupComplete);
    }

    if let Some(sc) = v.get("serverContent") {
        if let Some(t) = text_at(sc, "/inputTranscription/text") {
            out.push(ServerEvent::InputTranscript(t));
        }
        if let Some(parts) = sc.pointer("/modelTurn/parts").and_then(Value::as_array) {
            for part in parts {
                if let Some(data) = part.pointer("/inlineData/data").and_then(Value::as_str) {
                    let mime = part.pointer("/inlineData/mimeType").and_then(Value::as_str).unwrap_or("");
                    if mime.is_empty() || mime.starts_with("audio/") {
                        let bytes = B64.decode(data).context("bad base64 audio")?;
                        let pcm = bytes
                            .chunks_exact(2)
                            .map(|b| i16::from_le_bytes([b[0], b[1]]))
                            .collect();
                        out.push(ServerEvent::Audio { pcm, rate: rate_from_mime(mime) });
                    }
                } else if part.get("thought").and_then(Value::as_bool) != Some(true) {
                    if let Some(t) = text_at(part, "/text") {
                        out.push(ServerEvent::Text(t));
                    }
                }
            }
        }
        if let Some(t) = text_at(sc, "/outputTranscription/text") {
            out.push(ServerEvent::OutputTranscript(t));
        }
        let is_true = |k: &str| sc.get(k).and_then(Value::as_bool) == Some(true);
        if is_true("interrupted") {
            out.push(ServerEvent::Interrupted);
        }
        if is_true("generationComplete") {
            out.push(ServerEvent::GenerationComplete);
        }
        if is_true("turnComplete") {
            out.push(ServerEvent::TurnComplete);
        }
    }

    if let Some(calls) = v.pointer("/toolCall/functionCalls").and_then(Value::as_array) {
        let calls = calls
            .iter()
            .map(|c| FunctionCall {
                id: c.get("id").and_then(Value::as_str).unwrap_or_default().to_owned(),
                name: c.get("name").and_then(Value::as_str).unwrap_or_default().to_owned(),
                args: c.get("args").cloned().unwrap_or(Value::Null),
            })
            .collect();
        out.push(ServerEvent::ToolCall(calls));
    }

    if let Some(ids) = v.pointer("/toolCallCancellation/ids").and_then(Value::as_array) {
        let ids = ids.iter().filter_map(Value::as_str).map(str::to_owned).collect();
        out.push(ServerEvent::ToolCallCancellation(ids));
    }

    if let Some(go) = v.get("goAway") {
        let left = go.get("timeLeft").and_then(Value::as_str).unwrap_or("?").to_owned();
        out.push(ServerEvent::GoAway(left));
    }

    if let Some(upd) = v.get("sessionResumptionUpdate") {
        if upd.get("resumable").and_then(Value::as_bool) == Some(true) {
            if let Some(h) = text_at(upd, "/newHandle") {
                out.push(ServerEvent::ResumptionHandle(h));
            }
        }
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::test_config;

    #[test]
    fn setup_auto_mode() {
        let m = setup_message(&test_config(), TalkMode::Auto, None, "");
        let s = &m["setup"];
        assert_eq!(s["model"], "models/gemini-4-live");
        assert_eq!(s["generationConfig"]["responseModalities"][0], "AUDIO");
        assert!(s["generationConfig"].get("speechConfig").is_none());
        assert_eq!(s["tools"][0]["functionDeclarations"][0]["name"], SCREENSHOT_TOOL);
        assert_eq!(s["tools"][0]["functionDeclarations"][1]["name"], crate::steam::LAUNCH_TOOL);
        assert!(s["tools"][1].get("googleSearch").is_some());
        assert!(s.get("realtimeInputConfig").is_none());
        assert_eq!(s["sessionResumption"], json!({}));
    }

    #[test]
    fn setup_ptt_voice_resume() {
        let mut cfg = test_config();
        cfg.voice = Some("Kore".into());
        cfg.google_search = false;
        let m = setup_message(&cfg, TalkMode::PushToTalk, Some("h1"), "\nSOMA");
        let s = &m["setup"];
        assert_eq!(s["realtimeInputConfig"]["automaticActivityDetection"]["disabled"], true);
        assert_eq!(s["generationConfig"]["speechConfig"]["voiceConfig"]["prebuiltVoiceConfig"]["voiceName"], "Kore");
        assert_eq!(s["tools"].as_array().unwrap().len(), 1);
        assert_eq!(s["sessionResumption"]["handle"], "h1");
    }

    #[test]
    fn setup_wake_prompt() {
        let m = setup_message(&test_config(), TalkMode::Wake, None, "\nSOMA");
        let text = m["setup"]["systemInstruction"]["parts"][0]["text"].as_str().unwrap();
        assert!(text.starts_with("prompt\nSOMA") && text.ends_with(WAKE_PROMPT));
        assert_eq!(m["setup"]["realtimeInputConfig"]["automaticActivityDetection"]["silenceDurationMs"], 1000);
        let m = setup_message(&test_config(), TalkMode::Auto, None, "");
        assert_eq!(m["setup"]["systemInstruction"]["parts"][0]["text"], "prompt");
    }

    #[test]
    fn audio_chunk_encoding() {
        let m = audio_chunk(&[1, -1]);
        let data = m["realtimeInput"]["audio"]["data"].as_str().unwrap();
        assert_eq!(B64.decode(data).unwrap(), vec![1, 0, 0xff, 0xff]);
        assert_eq!(m["realtimeInput"]["audio"]["mimeType"], MIC_MIME);
    }

    #[test]
    fn parse_audio_and_transcripts() {
        let audio = B64.encode([0x10u8, 0x00, 0x00, 0x80]);
        let raw = json!({ "serverContent": {
            "inputTranscription": { "text": "привет" },
            "modelTurn": { "parts": [
                { "inlineData": { "mimeType": "audio/pcm;rate=24000", "data": audio } },
                { "text": "secret", "thought": true }
            ]},
            "outputTranscription": { "text": "Привет!" },
            "turnComplete": true
        }})
        .to_string();
        let evs = parse_server_message(&raw).unwrap();
        assert_eq!(
            evs,
            vec![
                ServerEvent::InputTranscript("привет".into()),
                ServerEvent::Audio { pcm: vec![16, i16::MIN], rate: 24_000 },
                ServerEvent::OutputTranscript("Привет!".into()),
                ServerEvent::TurnComplete,
            ]
        );
    }

    #[test]
    fn parse_tool_call_goaway_resumption() {
        let raw = json!({ "toolCall": { "functionCalls": [
            { "id": "c1", "name": "take_screenshot", "args": { "reason": "path" } }
        ]}})
        .to_string();
        let evs = parse_server_message(&raw).unwrap();
        assert_eq!(
            evs,
            vec![ServerEvent::ToolCall(vec![FunctionCall {
                id: "c1".into(),
                name: SCREENSHOT_TOOL.into(),
                args: json!({ "reason": "path" }),
            }])]
        );

        let evs = parse_server_message(r#"{"goAway":{"timeLeft":"10s"}}"#).unwrap();
        assert_eq!(evs, vec![ServerEvent::GoAway("10s".into())]);

        let evs = parse_server_message(
            r#"{"sessionResumptionUpdate":{"newHandle":"abc","resumable":true}}"#,
        )
        .unwrap();
        assert_eq!(evs, vec![ServerEvent::ResumptionHandle("abc".into())]);

        let evs = parse_server_message(r#"{"sessionResumptionUpdate":{"resumable":false}}"#).unwrap();
        assert!(evs.is_empty());

        let evs = parse_server_message(r#"{"setupComplete":{}}"#).unwrap();
        assert_eq!(evs, vec![ServerEvent::SetupComplete]);
    }
}
