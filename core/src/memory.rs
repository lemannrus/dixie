//! Per-game memory: what was talked about, so tomorrow Dixie continues where
//! the player left off instead of starting from zero.
//!
//! The live transcript is collected during play. After a pause (or when the game
//! changes) it is folded into a short note by a Gemini text model, together with
//! the previous note. The note goes into the next session's system prompt.
//! Notes live in `~/.config/dixie/memory/<appid>.json` (0600); nothing else is kept.

use crate::protocol::Role;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const GENERATE: &str = "https://generativelanguage.googleapis.com/v1beta/models";
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);
/// Silence after which the conversation so far is folded into the note.
pub const IDLE_FLUSH: Duration = Duration::from_secs(90);
/// Transcript cap per flush; older lines are dropped first.
const MAX_LOG_CHARS: usize = 12_000;
const MAX_NOTE_CHARS: usize = 1_200;

/// Which note a conversation belongs to: a Steam app, or talk outside games.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Game(u32),
    General,
}

impl Key {
    pub fn from_appid(appid: Option<u32>) -> Self {
        appid.map_or(Key::General, Key::Game)
    }

    fn file(self) -> String {
        match self {
            Key::Game(id) => format!("{id}.json"),
            Key::General => "general.json".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Note {
    /// Game title when it was written (for humans reading the file).
    pub name: Option<String>,
    pub text: String,
    /// Unix seconds.
    pub updated: u64,
}

#[derive(Clone)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn load(&self, key: Key) -> Option<Note> {
        let s = std::fs::read_to_string(self.dir.join(key.file())).ok()?;
        serde_json::from_str(&s).ok()
    }

    pub fn save(&self, key: Key, note: &Note) -> Result<()> {
        let json = serde_json::to_string_pretty(note)?;
        crate::apikey::save(&self.dir.join(key.file()), &json)
    }

    pub fn forget(&self, key: Key) -> Result<()> {
        crate::apikey::clear(&self.dir.join(key.file()))
    }
}

/// Prompt text for a stored note. Empty when there is none.
pub fn prompt(note: Option<&Note>) -> String {
    let Some(n) = note.filter(|n| !n.text.trim().is_empty()) else { return String::new() };
    let when = ago(n.updated);
    format!(
        "\n\nYour notes from earlier conversations with the user about this ({when}). Use them to \
         pick up where you left off and not repeat hints you already gave. Don't retell the notes on your own, \
         but you may briefly remind the user when it fits:\n{}",
        n.text.trim()
    )
}

fn ago(unix: u64) -> String {
    let days = now().saturating_sub(unix) / 86_400;
    match days {
        0 => "today".into(),
        1 => "yesterday".into(),
        n => format!("{n} days ago"),
    }
}

/// Transcript of the conversation since the last flush.
#[derive(Debug, Default)]
pub struct Transcript {
    key: Option<Key>,
    /// Game title while this conversation happened.
    name: Option<String>,
    lines: Vec<(Role, String)>,
    open: bool,
    last: Option<Instant>,
}

impl Transcript {
    /// Appends a fragment; consecutive fragments of one turn join into a line.
    pub fn push(&mut self, key: Key, name: Option<&str>, role: Role, text: &str) {
        if self.key.is_some_and(|k| k != key) {
            // Shouldn't happen (flushed on game change), but never mix games.
            self.lines.clear();
        }
        self.key = Some(key);
        if let Some(n) = name {
            self.name = Some(n.to_owned());
        }
        match self.lines.last_mut() {
            Some((r, line)) if self.open && same(*r, role) => line.push_str(text),
            _ => self.lines.push((role, text.to_owned())),
        }
        self.open = true;
        self.last = Some(Instant::now());
        self.trim();
    }

    pub fn turn_end(&mut self) {
        self.open = false;
    }

    pub fn is_empty(&self) -> bool {
        self.lines.iter().all(|(_, l)| l.trim().is_empty())
    }

    pub fn idle_for(&self) -> Option<Duration> {
        self.last.map(|t| t.elapsed())
    }

    /// Hands over everything collected and starts empty.
    pub fn take(&mut self) -> Option<(Key, Option<String>, Vec<(Role, String)>)> {
        let key = self.key.take()?;
        let name = self.name.take();
        self.open = false;
        self.last = None;
        let lines = std::mem::take(&mut self.lines);
        (!lines.is_empty()).then_some((key, name, lines))
    }

    pub fn clear(&mut self) {
        let _ = self.take();
    }

    fn trim(&mut self) {
        let mut total: usize = self.lines.iter().map(|(_, l)| l.len()).sum();
        while total > MAX_LOG_CHARS && self.lines.len() > 1 {
            total -= self.lines.remove(0).1.len();
        }
    }
}

fn same(a: Role, b: Role) -> bool {
    matches!((a, b), (Role::User, Role::User) | (Role::Dixie, Role::Dixie))
}

/// Folds `lines` into `previous` with a Gemini text model. Blocking.
pub fn summarize(
    api_key: &str,
    model: &str,
    game: Option<&str>,
    previous: Option<&Note>,
    lines: &[(Role, String)],
) -> Result<String> {
    let transcript: String = lines
        .iter()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(r, l)| format!("{}: {}\n", if matches!(r, Role::User) { "Player" } else { "Dixie" }, l.trim()))
        .collect();
    if transcript.is_empty() {
        bail!("empty transcript");
    }
    let about = game.map(|g| format!("about the game \"{g}\"")).unwrap_or_else(|| "not about a particular game".into());
    let old = previous.map(|n| n.text.as_str()).unwrap_or("(none yet)");
    let instruction = format!(
        "You keep short notes for the voice assistant Dixie on her conversations with a player {about}.\n\
Update the notes with what's new from the latest conversation. Write in the language the conversation was in, briefly, as bullet points, \
at most {MAX_NOTE_CHARS} characters. Keep only what will help next time: where the player is now \
in the game, what they've finished, what they're stuck on, which hints they've had and whether they worked, their goals, \
preferences and how to address them. Drop what's outdated. Don't make things up. No preamble, only the notes.\n\n\
Old notes:\n{old}\n\nLatest conversation:\n{transcript}"
    );
    let body = json!({
        "contents": [{ "role": "user", "parts": [{ "text": instruction }] }],
        // maxOutputTokens counts thinking too; notes need little of it.
        "generationConfig": {
            "maxOutputTokens": 2048,
            "temperature": 0.2,
            "thinkingConfig": { "thinkingLevel": "low" },
        },
    });
    let url = format!("{GENERATE}/{model}:generateContent");
    let resp = ureq::post(&url)
        .timeout(HTTP_TIMEOUT)
        .set("x-goog-api-key", api_key)
        .set("content-type", "application/json")
        .send_string(&body.to_string())
        .map_err(|e| match e {
            // Body carries Google's reason (bad model name, quota) — useful in the log.
            ureq::Error::Status(code, r) => anyhow::anyhow!("HTTP {code}: {}", r.into_string().unwrap_or_default()),
            other => anyhow::anyhow!(other),
        })
        .context("Gemini generateContent")?
        .into_string()
        .context("bad generateContent response")?;
    let resp: Value = serde_json::from_str(&resp).context("bad generateContent JSON")?;
    let text: String = resp["candidates"][0]["content"]["parts"]
        .as_array()
        .map(|parts| parts.iter().filter_map(|p| p["text"].as_str()).collect())
        .unwrap_or_default();
    let text = text.trim();
    if text.is_empty() {
        bail!("no text in generateContent response: {resp}");
    }
    Ok(text.chars().take(MAX_NOTE_CHARS * 2).collect())
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// `dir` may not exist yet; created on first save.
pub fn default_dir(key_file: &Path) -> PathBuf {
    key_file.parent().map(|p| p.join("memory")).unwrap_or_else(|| PathBuf::from("memory"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transcript_joins_fragments_per_turn() {
        let mut t = Transcript::default();
        let k = Key::Game(1);
        t.push(k, Some("SOMA"), Role::User, "где ");
        t.push(k, Some("SOMA"), Role::User, "ключ?");
        t.turn_end();
        t.push(k, Some("SOMA"), Role::Dixie, "Посмотри ");
        t.push(k, Some("SOMA"), Role::Dixie, "под столом.");
        t.turn_end();
        t.push(k, Some("SOMA"), Role::User, "нашёл");
        let (key, name, lines) = t.take().unwrap();
        assert_eq!(key, k);
        assert_eq!(name.as_deref(), Some("SOMA"));
        let texts: Vec<_> = lines.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(texts, ["где ключ?", "Посмотри под столом.", "нашёл"]);
        assert!(t.take().is_none());
    }

    #[test]
    fn transcript_caps_size() {
        let mut t = Transcript::default();
        for _ in 0..100 {
            t.push(Key::General, None, Role::User, &"x".repeat(500));
            t.turn_end();
        }
        let (_, _, lines) = t.take().unwrap();
        assert!(lines.iter().map(|(_, l)| l.len()).sum::<usize>() <= MAX_LOG_CHARS);
    }

    #[test]
    fn store_roundtrip_and_prompt() {
        let dir = std::env::temp_dir().join(format!("dixie-mem-test-{}", std::process::id()));
        let store = Store::new(dir.clone());
        assert!(store.load(Key::Game(7)).is_none());
        let note = Note { name: Some("SOMA".into()), text: "- застрял у шлюза".into(), updated: now() };
        store.save(Key::Game(7), &note).unwrap();
        assert_eq!(store.load(Key::Game(7)), Some(note.clone()));
        assert!(prompt(Some(&note)).contains("застрял у шлюза") && prompt(Some(&note)).contains("today"));
        assert_eq!(prompt(None), "");
        store.forget(Key::Game(7)).unwrap();
        assert!(store.load(Key::Game(7)).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
