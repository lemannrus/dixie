//! Orchestrator: mic -> Gemini -> speakers, tool calls, avatar state, reconnects.

use crate::apikey;
use crate::audio::AudioHandle;
use crate::config::{Config, ScreenshotDelivery, TalkMode};
use crate::game::{self, Game, Spoilers};
use crate::language::Language;
use crate::personality::Personality;
use crate::gemini::{self, FunctionCall, LiveSession, ServerEvent, SCREENSHOT_TOOL};
use crate::protocol::{AvatarState, Role, UiCommand, UiEvent};
use crate::ptt_hid::{PttButton, PttSelection};
use crate::screenshot;
use crate::steam;
use crate::memory::{self, Key as MemoryKey};
use crate::wake::Wake;
use anyhow::{bail, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::json;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, watch};

const SCREENSHOT_PROMPT: &str =
    "Here is a screenshot of my screen. Answer my last question based on it.";
const ECHO_TAIL_MS: u64 = 400;
/// Gemini drops sessions after ~60 s without client messages (close 1008).
const KEEPALIVE: Duration = Duration::from_secs(20);
/// Keep recording briefly after PTT release so the last word isn't clipped.
const RELEASE_TAIL: Duration = Duration::from_millis(300);
/// Audio sent from before the wake word fires. The detector fires ~0.2-0.5 s
/// after the word, so this keeps the start of "Дикси, где я?" said in one breath
/// but not the name itself: Gemini doesn't hear a lone "Дикси" during a pause
/// and has nothing to answer with a greeting (the beep is the acknowledgment).
const WAKE_PREROLL: usize = crate::audio::MIC_RATE as usize / 2;

/// Runtime-switchable settings shared with the UI server and watchers.
pub struct Controls {
    pub mode_tx: watch::Sender<TalkMode>,
    pub spoilers_tx: watch::Sender<Spoilers>,
    pub language_tx: watch::Sender<Language>,
    pub voice_tx: watch::Sender<Option<String>>,
    pub personality_tx: watch::Sender<Personality>,
    /// Hint of the key in use (see `apikey::hint`), None = no key.
    pub key_tx: watch::Sender<Option<String>>,
    pub game_rx: watch::Receiver<Option<Game>>,
    pub ptt_selection: PttSelection,
    pub overlay: crate::overlay::Control,
    /// Selected avatar pack id (None = no pack installed).
    pub avatar_tx: watch::Sender<Option<String>>,
    pub avatars: crate::avatars::Library,
}

/// Ways a Gemini key arrives besides the UI WebSocket: the phone pairing page.
pub struct KeySources {
    pub pairing: crate::pairing::Pairing,
    pub requests: mpsc::Receiver<crate::pairing::KeyRequest>,
}

enum Flow {
    Continue,
    Reconnect,
}

pub struct Session {
    cfg: Arc<Config>,
    audio: AudioHandle,
    events: broadcast::Sender<UiEvent>,
    state_tx: watch::Sender<AvatarState>,
    mode_tx: watch::Sender<TalkMode>,
    spoilers_tx: watch::Sender<Spoilers>,
    language_tx: watch::Sender<Language>,
    key_tx: watch::Sender<Option<String>>,
    voice_tx: watch::Sender<Option<String>>,
    personality_tx: watch::Sender<Personality>,
    /// Voice just switched: have Dixie say something in it once reconnected.
    greet_pending: bool,
    /// Language of key errors and other messages the panel shows verbatim.
    ui_lang: crate::i18n::UiLang,
    memory: memory::Store,
    memory_on: bool,
    /// Conversation since the last memory flush. Mutex: filled from `emit(&self)`.
    transcript: std::sync::Mutex<memory::Transcript>,
    /// One summarization at a time, so two flushes don't overwrite each other's note.
    summarizing: Arc<tokio::sync::Mutex<()>>,
    /// Per-game details from the plugin and the Steam store.
    client_infos: std::collections::HashMap<u32, crate::gameinfo::ClientInfo>,
    store_infos: std::collections::HashMap<u32, crate::gameinfo::StoreInfo>,
    api_key: Option<String>,
    pairing: crate::pairing::Pairing,
    key_requests: mpsc::Receiver<crate::pairing::KeyRequest>,
    game_rx: watch::Receiver<Option<Game>>,
    ptt_selection: PttSelection,
    overlay: crate::overlay::Control,
    avatar_tx: watch::Sender<Option<String>>,
    avatars: crate::avatars::Library,
    commands: mpsc::Receiver<UiCommand>,
    mic: mpsc::Receiver<Vec<i16>>,
    last_sent: std::time::Instant,
    state: AvatarState,
    mode: TalkMode,
    spoilers: Spoilers,
    language: Language,
    personality: Personality,
    /// Game or spoiler level changed: start a fresh session once the turn is over.
    restart_pending: bool,
    resume_handle: Option<String>,
    ptt_down: bool,
    /// PTT released, still recording until this instant.
    release_at: Option<std::time::Instant>,
    beeped: bool,
    wake: Option<Wake>,
    wake_hits: Option<mpsc::Receiver<()>>,
    /// Wake word heard: the mic streams to Gemini until `cfg.wake_idle` passes
    /// without anyone talking.
    engaged_at: Option<std::time::Instant>,
    last_activity: std::time::Instant,
    preroll: VecDeque<i16>,
    turn_done: bool,
    web_content_received: bool,
    deck_gate: crate::deck::Gate,
    last_level: f32,
    /// Echo canceller (wake/auto modes); lets "Дикси" interrupt Dixie.
    aec: Option<crate::aec::Aec>,
    aec_failed: bool,
    /// Gemini is still sending the current reply (audio or tool calls).
    generating: bool,
    /// Interrupted by the wake word: discard the rest of the reply until Gemini
    /// confirms (interrupted / turnComplete).
    drop_reply: bool,
}

impl Session {
    pub fn new(
        cfg: Arc<Config>,
        audio: AudioHandle,
        events: broadcast::Sender<UiEvent>,
        state_tx: watch::Sender<AvatarState>,
        controls: Controls,
        commands: mpsc::Receiver<UiCommand>,
        mic: mpsc::Receiver<Vec<i16>>,
        keys: KeySources,
    ) -> Self {
        let Controls {
            mode_tx,
            spoilers_tx,
            language_tx,
            voice_tx,
            personality_tx,
            key_tx,
            game_rx,
            ptt_selection,
            overlay,
            avatar_tx,
            avatars,
        } = controls;
        Self {
            voice_tx,
            personality_tx,
            greet_pending: false,
            ui_lang: crate::i18n::UiLang::default(),
            memory: memory::Store::new(cfg.memory_dir.clone()),
            memory_on: cfg.memory,
            transcript: Default::default(),
            summarizing: Default::default(),
            client_infos: Default::default(),
            store_infos: Default::default(),
            api_key: cfg.api_key.clone(),
            pairing: keys.pairing,
            key_requests: keys.requests,
            key_tx,
            ptt_selection,
            overlay,
            avatar_tx,
            avatars,
            last_sent: std::time::Instant::now(),
            mode: cfg.mode,
            spoilers: cfg.spoilers,
            language: cfg.language,
            personality: cfg.personality,
            restart_pending: false,
            mode_tx,
            spoilers_tx,
            language_tx,
            game_rx,
            cfg,
            audio,
            events,
            state_tx,
            commands,
            mic,
            state: AvatarState::Connecting,
            resume_handle: None,
            ptt_down: false,
            release_at: None,
            beeped: false,
            wake: None,
            wake_hits: None,
            engaged_at: None,
            last_activity: std::time::Instant::now(),
            preroll: VecDeque::with_capacity(WAKE_PREROLL + 1600),
            turn_done: true,
            web_content_received: false,
            deck_gate: Default::default(),
            last_level: 0.0,
            aec: None,
            aec_failed: false,
            generating: false,
            drop_reply: false,
        }
    }

    pub async fn run(mut self) {
        let mut backoff = Duration::from_secs(1);
        loop {
            let Some(key) = self.api_key.clone() else {
                self.wait_for_key().await;
                continue;
            };
            self.set_state(AvatarState::Connecting);
            self.ensure_wake();
            self.ensure_aec().await;
            // Mark the current game as seen: it goes into this session's prompt.
            let game = self.game_rx.borrow_and_update().clone();
            let context = self.build_context(game.as_ref()).await;
            self.restart_pending = false;
            match LiveSession::connect(&self.cfg, &key, self.mode, self.resume_handle.as_deref(), &context).await {
                Ok(mut live) => {
                    tracing::info!(
                        "connected to {} ({}, mode={})",
                        self.cfg.model,
                        if self.resume_handle.is_some() { "resumed" } else { "new session" },
                        self.mode.as_str()
                    );
                    backoff = Duration::from_secs(1);
                    self.set_state(AvatarState::Idle);
                    if std::mem::take(&mut self.greet_pending) {
                        if live.send(gemini::text_turn(crate::voice::GREETING_PROMPT)).await.is_ok() {
                            self.turn_done = false;
                            self.set_state(AvatarState::Thinking);
                        }
                    }
                    let result = self.drive(&mut live).await;
                    live.close().await;
                    self.reset_turn();
                    match result {
                        Ok(()) => continue, // goAway: reconnect right away with the resume handle
                        Err(e) => {
                            let message = format!("{e:#}");
                            if Self::is_session_expired(&message) {
                                tracing::info!("Gemini session expired, reconnecting fresh");
                                self.resume_handle = None;
                                continue;
                            }
                            self.report_error(message);
                        }
                    }
                }
                Err(e) => {
                    let message = format!("{e:#}");
                    if apikey::is_rejected(&message) {
                        // Retrying won't help: wait for a new key from the panel.
                        tracing::error!("{message}");
                        self.api_key = None;
                        self.publish_key(apikey::explain_error(&message, self.ui_lang).map(Into::into));
                        continue;
                    }
                    if self.resume_handle.is_some() && Self::is_session_expired(&message) {
                        tracing::info!("resume handle expired, starting a fresh session");
                        self.resume_handle = None;
                        continue;
                    }
                    self.report_error(apikey::explain_error(&message, self.ui_lang).map(Into::into).unwrap_or(message));
                    // A stale handle can itself be the reason; start fresh next time.
                    self.resume_handle = None;
                }
            }
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(Duration::from_secs(30));
        }
    }

    /// Gemini Live closes expired/evicted sessions with 1008; silently start a fresh one.
fn is_session_expired(msg: &str) -> bool {
    msg.contains("1008") && msg.contains("session not found or expired")
}

/// Returns Ok(()) when a reconnect is wanted (server goAway or talk-mode change).
    async fn drive(&mut self, live: &mut LiveSession) -> Result<()> {
        self.deck_gate.clear();
        let mut tick = tokio::time::interval(Duration::from_millis(33));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        // Wake detection also uses the mic. Push-to-talk opens it only while held.
        self.audio.set_mic(self.mode != TalkMode::PushToTalk);
        self.drain_mic();
        // Commands queued while offline: PTT presses, text and screenshots are
        // stale by now; settings, game details and keys still apply.
        let queued: Vec<UiCommand> = std::iter::from_fn(|| self.commands.try_recv().ok()).collect();
        for cmd in queued {
            if matches!(cmd, UiCommand::Ptt { .. } | UiCommand::Text { .. } | UiCommand::Screenshot) {
                continue;
            }
            if let Flow::Reconnect = self.on_command(live, cmd).await? {
                return Ok(());
            }
        }

        loop {
            tokio::select! {
                batch = live.next_events() => {
                    let Some(events) = batch? else { bail!("Gemini closed the connection") };
                    for ev in events {
                        if let Flow::Reconnect = self.on_server_event(live, ev).await? {
                            return Ok(());
                        }
                    }
                }
                Some(()) = recv_hit(&mut self.wake_hits) => self.on_wake(live).await?,
                Some(chunk) = self.mic.recv() => {
                    if self.mode == TalkMode::Wake {
                        self.on_wake_chunk(live, chunk).await?;
                    } else if self.mic_open() {
                        live.send(gemini::audio_chunk(&chunk)).await?;
                        self.last_sent = std::time::Instant::now();
                    }
                }
                Some(cmd) = self.commands.recv() => {
                    if let Flow::Reconnect = self.on_command(live, cmd).await? {
                        return Ok(());
                    }
                }
                Some(req) = self.key_requests.recv() => {
                    let result = self.try_key(&req.key, req.lang).await;
                    let adopted = result.is_ok();
                    let _ = req.reply.send(result);
                    if adopted {
                        return Ok(());
                    }
                }
                Ok(()) = self.game_rx.changed() => {
                    // What was said so far belongs to the previous game.
                    self.flush_memory();
                    let name = self.game_rx.borrow().as_ref().map(|g| g.name.clone());
                    self.emit(UiEvent::Game { name });
                    self.emit_memory();
                    self.restart_pending = true;
                }
                _ = tick.tick() => {
                    self.on_tick();
                    self.finish_release(live).await?;
                    if self.audio.is_playing() {
                        // Replies arrive faster than they play: count idle time from the end.
                        self.touch();
                    } else if self.engaged_at.is_some() && self.last_activity.elapsed() > self.cfg.wake_idle {
                        self.end_engagement(live).await?;
                        if self.state == AvatarState::Listening {
                            self.set_state(AvatarState::Idle);
                        }
                    }
                    if self.memory_on && self.is_quiet() && self.transcript_idle() {
                        self.flush_memory();
                    }
                    if self.restart_pending && self.is_quiet() {
                        // New system prompt needs a new session (resuming keeps the old one).
                        tracing::info!("context changed, starting a fresh session");
                        self.resume_handle = None;
                        return Ok(());
                    }
                    if self.last_sent.elapsed() > KEEPALIVE {
                        // 20 ms of silence keeps an idle (push-to-talk) session alive.
                        live.send(gemini::audio_chunk(&[0i16; 320])).await?;
                        self.last_sent = std::time::Instant::now();
                    }
                }
            }
        }
    }

    /// No turn in progress: user not talking, Dixie not answering.
    fn is_quiet(&self) -> bool {
        !self.ptt_down
            && self.release_at.is_none()
            && self.engaged_at.is_none()
            && self.turn_done
            && !self.audio.is_playing()
    }

    fn mic_open(&self) -> bool {
        match self.mode {
            TalkMode::PushToTalk => self.ptt_down || self.release_at.is_some(),
            TalkMode::Auto => !self.echo_blocked(),
            TalkMode::Wake => self.engaged_at.is_some(),
        }
    }

    /// Half duplex: Dixie's own voice must not reach Gemini. With echo
    /// cancellation only while she plays (no reverb tail to wait out).
    fn echo_blocked(&self) -> bool {
        self.cfg.half_duplex
            && if self.aec.is_some() { self.audio.is_playing() } else { self.audio.recently_played(ECHO_TAIL_MS) }
    }

    /// Echo canceller on in wake/auto modes, off in PTT (Dixie is silent while
    /// the button is held). The mic reopens on the right node at the next drive().
    async fn ensure_aec(&mut self) {
        let want = self.cfg.aec && self.mode != TalkMode::PushToTalk;
        if want == self.aec.is_some() || (want && self.aec_failed) {
            return;
        }
        self.audio.set_mic(false);
        if !want {
            crate::audio::set_mic_target(None);
            self.aec = None;
            return;
        }
        match tokio::task::spawn_blocking(crate::aec::Aec::start).await {
            Ok(Ok(aec)) => {
                crate::audio::set_mic_target(Some(crate::aec::SOURCE));
                self.aec = Some(aec);
            }
            Ok(Err(e)) => {
                tracing::warn!("echo cancellation unavailable: {e:#}");
                self.aec_failed = true;
            }
            Err(e) => tracing::warn!("echo cancellation: {e}"),
        }
    }

    /// Load the wake word model on first use; fall back to PTT if it can't load.
    fn ensure_wake(&mut self) {
        if self.mode != TalkMode::Wake || self.wake.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel(4);
        match Wake::spawn(&self.cfg.wake_model, self.cfg.wake_threshold, tx) {
            Ok(w) => {
                self.wake = Some(w);
                self.wake_hits = Some(rx);
            }
            Err(e) => {
                let what = self.ui_lang.t("voice call is unavailable", "голосовий виклик недоступний");
                self.report_error(format!("{what}: {e:#}"));
                self.mode = TalkMode::PushToTalk;
                self.mode_tx.send_replace(self.mode);
                self.emit(UiEvent::Mode { mode: self.mode.as_str().into() });
            }
        }
    }

    async fn on_wake_chunk(&mut self, live: &mut LiveSession, chunk: Vec<i16>) -> Result<()> {
        if self.engaged_at.is_some() && !self.echo_blocked() {
            live.send(gemini::audio_chunk(&chunk)).await?;
            self.last_sent = std::time::Instant::now();
            return Ok(());
        }
        // Waiting for "Дикси", or Dixie is talking (half duplex): then the wake
        // word interrupts her.
        self.preroll.extend(&chunk);
        let extra = self.preroll.len().saturating_sub(WAKE_PREROLL);
        self.preroll.drain(..extra);
        // Without echo cancellation not while Dixie talks: her own voice saying
        // "Дикси" would trigger it.
        if self.aec.is_some() || !self.audio.recently_played(ECHO_TAIL_MS) {
            if let Some(w) = &self.wake {
                w.feed(&chunk);
            }
        }
        Ok(())
    }

    async fn on_wake(&mut self, live: &mut LiveSession) -> Result<()> {
        if self.mode != TalkMode::Wake
            || (self.engaged_at.is_some() && !self.echo_blocked())
            || (self.aec.is_none() && self.audio.recently_played(ECHO_TAIL_MS))
        {
            return Ok(());
        }
        if self.audio.is_playing() || self.generating {
            // Barge-in: silence her now. Gemini stops once its VAD hears the user
            // (preroll below); until then the rest of the reply is discarded.
            tracing::info!("wake word: interrupting");
            self.drop_reply = self.generating;
        } else {
            tracing::info!("wake word");
        }
        self.audio.clear();
        self.audio.beep();
        self.engaged_at = Some(std::time::Instant::now());
        self.last_activity = std::time::Instant::now();
        self.set_state(AvatarState::Listening);
        let preroll: Vec<i16> = self.preroll.drain(..).collect();
        for c in preroll.chunks(1600) {
            live.send(gemini::audio_chunk(c)).await?;
        }
        self.last_sent = std::time::Instant::now();
        Ok(())
    }

    /// Conversation went quiet: stop streaming the mic, wait for "Дикси" again.
    async fn end_engagement(&mut self, live: &mut LiveSession) -> Result<()> {
        if let Some(since) = self.engaged_at.take() {
            tracing::info!("wake: asleep after {:.0} s", since.elapsed().as_secs_f32());
            live.send(gemini::audio_stream_end()).await?;
            self.audio.beep_low();
            self.preroll.clear();
        }
        Ok(())
    }

    /// Someone is talking (user or Dixie): keep the wake-word conversation open.
    fn touch(&mut self) {
        self.last_activity = std::time::Instant::now();
    }

    /// Offline until the user enters a Gemini key; settings still apply meanwhile.
    async fn wait_for_key(&mut self) {
        self.set_state(AvatarState::Connecting);
        self.audio.set_mic(false);
        self.publish_key(None);
        while self.api_key.is_none() {
            let cmd = tokio::select! {
                Some(req) = self.key_requests.recv() => {
                    let result = self.try_key(&req.key, req.lang).await;
                    let _ = req.reply.send(result);
                    continue;
                }
                cmd = self.commands.recv() => match cmd {
                    Some(cmd) => cmd,
                    // Every command sender is gone: nothing can ever bring a key.
                    None => return std::future::pending().await,
                },
            };
            match self.apply_setting(cmd) {
                Ok(_) => {}
                Err(UiCommand::SetApiKey { key }) => {
                    let _ = self.try_key(&key, self.ui_lang).await; // outcome goes to UIs as an api_key event
                }
                Err(UiCommand::ClearApiKey) => self.forget_key(),
                Err(other) => tracing::debug!("no Gemini key yet, ignoring {other:?}"),
            }
        }
    }

    /// Validates `raw` with a throwaway Gemini session, then saves and adopts it.
    /// Ok = hint of the adopted key, Err = why it was refused, in `reply_lang`
    /// (UIs get it in theirs).
    async fn try_key(&mut self, raw: &str, reply_lang: crate::i18n::UiLang) -> std::result::Result<String, String> {
        let key = match apikey::normalize(raw, self.ui_lang) {
            Ok(k) => k,
            Err(e) => {
                self.publish_key(Some(format!("{e}")));
                return Err(apikey::normalize(raw, reply_lang).err().map(|e| format!("{e}")).unwrap_or_default());
            }
        };
        tracing::info!("checking new Gemini key {}", apikey::hint(&key));
        match LiveSession::connect(&self.cfg, &key, self.mode, None, "").await {
            Ok(test) => test.close().await,
            Err(e) => {
                let message = format!("{e:#}");
                tracing::warn!("new Gemini key rejected: {message}");
                let why = |lang| apikey::explain_error(&message, lang).map(String::from).unwrap_or(message.clone());
                self.publish_key(Some(why(self.ui_lang)));
                return Err(why(reply_lang));
            }
        }
        if let Err(e) = apikey::save(&self.cfg.key_file, &key) {
            // Still usable for this run; say why it won't survive a restart.
            tracing::error!("{e:#}");
            let what = self.ui_lang.t("The key works but wasn't saved", "Ключ працює, але не зберігся");
            self.emit(UiEvent::Error { message: format!("{what}: {e:#}") });
        } else {
            tracing::info!("Gemini key saved to {}", self.cfg.key_file.display());
        }
        let hint = apikey::hint(&key);
        self.api_key = Some(key);
        self.resume_handle = None;
        self.publish_key(None);
        self.pairing.stop();
        Ok(hint)
    }

    fn forget_key(&mut self) {
        if let Err(e) = apikey::clear(&self.cfg.key_file) {
            self.report_error(format!("{e:#}"));
        }
        tracing::info!("Gemini key forgotten");
        self.api_key = None;
        self.resume_handle = None;
        self.publish_key(None);
    }

    fn publish_key(&self, error: Option<String>) {
        let hint = self.api_key.as_deref().map(apikey::hint);
        self.key_tx.send_replace(hint.clone());
        self.emit(UiEvent::ApiKey { set: hint.is_some(), hint, error });
    }

    /// Settings that don't need a live Gemini session. `Err` hands back anything else.
    fn apply_setting(&mut self, cmd: UiCommand) -> std::result::Result<Flow, UiCommand> {
        match cmd {
            UiCommand::SetMode { mode } => match TalkMode::parse(&mode) {
                Some(m) if m != self.mode => {
                    tracing::info!("talk mode -> {}", m.as_str());
                    self.mode = m;
                    self.mode_tx.send_replace(m);
                    self.emit(UiEvent::Mode { mode: m.as_str().into() });
                    // A resumed session keeps its original realtimeInputConfig, so
                    // switching auto -> ptt by resuming leaves server-side VAD on: the
                    // turn then ends only on trailing silence, not on activityEnd.
                    self.resume_handle = None;
                    return Ok(Flow::Reconnect);
                }
                Some(_) => {}
                None => tracing::warn!("unknown mode `{mode}`"),
            },
            UiCommand::Log { message } => tracing::info!("[ui] {message}"),
            UiCommand::SetSpoilers { level } => match Spoilers::parse(&level) {
                Some(s) if s != self.spoilers => {
                    tracing::info!("spoilers -> {}", s.as_str());
                    self.spoilers = s;
                    self.spoilers_tx.send_replace(s);
                    self.emit(UiEvent::Spoilers { level: s.as_str().into() });
                    self.restart_pending = true;
                }
                Some(_) => {}
                None => tracing::warn!("unknown spoiler level `{level}`"),
            },
            UiCommand::SetLanguage { language } => match Language::parse(&language) {
                Some(l) if l != self.language => {
                    tracing::info!("language -> {}", l.as_str());
                    self.deck_gate.clear();
                    self.language = l;
                    self.language_tx.send_replace(l);
                    self.emit(UiEvent::Language { language: l.as_str().into() });
                    self.restart_pending = true;
                }
                Some(_) => {}
                None => tracing::warn!("unknown language `{language}`"),
            },
            UiCommand::SetVoice { voice, quiet } => match crate::voice::parse(&voice) {
                Ok(v) if v != self.cfg.voice.as_deref() => {
                    tracing::info!("voice -> {}", v.unwrap_or("default"));
                    let v = v.map(String::from);
                    // Voice lives in the session setup: fresh session, then an optional sample phrase.
                    Arc::make_mut(&mut self.cfg).voice = v.clone();
                    self.voice_tx.send_replace(v.clone());
                    self.emit(UiEvent::Voice { voice: v });
                    self.restart_pending = true;
                    if !quiet {
                        self.greet_pending = true;
                    }
                }
                Ok(_) => {}
                Err(()) => tracing::warn!("unknown voice `{voice}`"),
            },
            UiCommand::SetPersonality { personality } => match Personality::parse(&personality) {
                Some(p) if p != self.personality => {
                    tracing::info!("personality -> {}", p.as_str());
                    self.personality = p;
                    self.personality_tx.send_replace(p);
                    self.emit(UiEvent::Personality { personality: p.as_str().into() });
                    self.restart_pending = true;
                }
                Some(_) => {}
                None => tracing::warn!("unknown personality `{personality}`"),
            },
            UiCommand::SetOverlay { enabled, corner } => match crate::overlay::Corner::parse(&corner) {
                Some(c) => {
                    tracing::info!("overlay -> {} {corner}", if enabled { "on" } else { "off" });
                    self.overlay.set(enabled, c);
                }
                None => tracing::warn!("unknown overlay corner `{corner}`"),
            },
            UiCommand::SetAvatar { id } => {
                match self.avatars.find(&id) {
                    Some(pack) if self.avatar_tx.borrow().as_deref() != Some(id.as_str()) => {
                        tracing::info!("avatar -> {id}");
                        self.overlay.set_avatar(Some(pack));
                        self.avatar_tx.send_replace(Some(id));
                        if self.personality == Personality::Avatar {
                            self.restart_pending = true;
                        }
                    }
                    Some(_) => {}
                    None => tracing::warn!("unknown or broken avatar `{id}`"),
                }
                // Always answer: the list may have changed, and the asker learns what's in use.
                let current = self.avatar_tx.borrow().clone();
                self.emit(self.avatars.event(current.as_deref()));
            }
            UiCommand::SetPttButton { button } => match PttButton::parse(&button) {
                Some(b) => {
                    tracing::info!("PTT button -> {b:?}");
                    self.ptt_selection.set(b);
                }
                None => tracing::warn!("unknown PTT button `{button}`"),
            },
            UiCommand::StartPairing => {
                let (pairing, lang) = (self.pairing.clone(), self.ui_lang);
                tokio::spawn(async move { pairing.start(lang).await });
            }
            UiCommand::StopPairing => self.pairing.stop(),
            UiCommand::SetUiLanguage { language } => self.ui_lang = language,
            UiCommand::GameInfo(info) => {
                let current = self.game_rx.borrow().as_ref().map(|g| g.appid);
                // Only the first report per game reshapes the prompt; later ones (plugin
                // reconnects, playtime ticking up) must not reset a conversation.
                let first = !self.client_infos.contains_key(&info.appid);
                tracing::info!(
                    "game info: appid={} playtime={:?} achievements={}",
                    info.appid,
                    info.playtime_min,
                    info.achievements.as_ref().map_or("none".into(), |a| a.to_string())
                );
                if first && current == Some(info.appid) {
                    self.restart_pending = true;
                }
                self.client_infos.insert(info.appid, info);
            }
            UiCommand::GetMemory => self.emit_memory(),
            UiCommand::SetMemory { enabled } => {
                if enabled != self.memory_on {
                    tracing::info!("memory -> {}", if enabled { "on" } else { "off" });
                    self.memory_on = enabled;
                    self.transcript.lock().unwrap().clear();
                    self.restart_pending = true; // notes in or out of the prompt
                }
                self.emit_memory();
            }
            UiCommand::ForgetMemory => {
                let key = self.memory_key();
                tracing::info!("forgetting memory for {key:?}");
                self.transcript.lock().unwrap().clear();
                if let Err(e) = self.memory.forget(key) {
                    self.report_error(format!("{e:#}"));
                }
                self.restart_pending = true; // the live session still has the notes
                self.emit_memory();
            }
            other => return Err(other),
        }
        Ok(Flow::Continue)
    }

    async fn on_command(&mut self, live: &mut LiveSession, cmd: UiCommand) -> Result<Flow> {
        let cmd = match self.apply_setting(cmd) {
            Ok(flow) => return Ok(flow),
            Err(cmd) => cmd,
        };
        match cmd {
            UiCommand::SetApiKey { key } => {
                if self.try_key(&key, self.ui_lang).await.is_ok() {
                    return Ok(Flow::Reconnect);
                }
            }
            UiCommand::ClearApiKey => {
                self.forget_key();
                return Ok(Flow::Reconnect);
            }
            // Already handled by apply_setting.
            UiCommand::SetMode { .. }
            | UiCommand::SetPttButton { .. }
            | UiCommand::SetSpoilers { .. }
            | UiCommand::SetLanguage { .. }
            | UiCommand::SetVoice { .. }
            | UiCommand::SetPersonality { .. }
            | UiCommand::SetOverlay { .. }
            | UiCommand::SetAvatar { .. }
            | UiCommand::StartPairing
            | UiCommand::StopPairing
            | UiCommand::SetUiLanguage { .. }
            | UiCommand::GameInfo(_)
            | UiCommand::GetMemory
            | UiCommand::SetMemory { .. }
            | UiCommand::ForgetMemory
            | UiCommand::Log { .. } => {}
            UiCommand::Ptt { down } if self.mode == TalkMode::PushToTalk => {
                tracing::info!("PTT {}", if down { "down" } else { "up" });
                if down && !self.ptt_down {
                    self.ptt_down = true;
                    if self.release_at.take().is_some() {
                        // Pressed again within the release tail: same utterance continues.
                        return Ok(Flow::Continue);
                    }
                    self.audio.set_mic(true);
                    self.audio.clear(); // barge-in
                    self.audio.set_muted(true); // don't talk over the user
                    self.beeped = false;
                    live.send(gemini::activity_start()).await?;
                    self.set_state(AvatarState::Listening);
                } else if !down && self.ptt_down {
                    self.ptt_down = false;
                    self.release_at = Some(std::time::Instant::now() + RELEASE_TAIL);
                }
            }
            UiCommand::Ptt { .. } => tracing::debug!("PTT ignored: DIXIE_MODE=auto"),
            UiCommand::Text { text } => {
                self.deck_gate.clear();
                let text = text.trim().to_owned();
                if text.is_empty() {
                    return Ok(Flow::Continue);
                }
                self.audio.clear();
                self.emit(UiEvent::Transcript { role: Role::User, text: text.clone() });
                self.emit(UiEvent::TurnEnd);
                self.web_content_received = false;
                live.send(gemini::text_turn(&text)).await?;
                self.turn_done = false;
                self.set_state(AvatarState::Thinking);
            }
            UiCommand::Screenshot => {
                self.deck_gate.clear();
                // Manual: attach to context without starting a turn.
                let prev = self.state;
                self.set_state(AvatarState::Looking);
                match self.capture().await {
                    Ok(jpeg) => {
                        live.send(gemini::image_turn(
                            &jpeg,
                            "This is a screenshot of my screen. Just take it into account for now, I'm about to ask.",
                            false,
                        ))
                        .await?
                    }
                    Err(e) => self.report_error(format!("{e:#}")),
                }
                self.set_state(prev);
            }
        }
        Ok(Flow::Continue)
    }

    async fn on_server_event(&mut self, live: &mut LiveSession, ev: ServerEvent) -> Result<Flow> {
        match ev {
            ServerEvent::SetupComplete | ServerEvent::GenerationComplete => {}
            ServerEvent::Audio { pcm, rate } => {
                self.touch();
                self.generating = true;
                if self.drop_reply {
                    return Ok(Flow::Continue);
                }
                self.deck_gate.audio_out();
                self.audio.play(&pcm, rate); // queued (muted) while the user holds PTT
                if !self.ptt_down && self.release_at.is_none() {
                    self.set_state(AvatarState::Speaking);
                }
            }
            ServerEvent::InputTranscript(text) => {
                self.deck_gate.input(&text, self.audio.recently_played(250));
                if !text.trim().is_empty() {
                    self.web_content_received = false;
                }
                self.touch();
                self.emit(UiEvent::Transcript { role: Role::User, text });
                if self.state == AvatarState::Idle {
                    self.set_state(AvatarState::Listening);
                }
            }
            ServerEvent::OutputTranscript(text) => {
                self.deck_gate.output_transcript(&text);
                self.emit(UiEvent::Transcript { role: Role::Dixie, text });
            }
            ServerEvent::Text(text) => {
                self.emit(UiEvent::Transcript { role: Role::Dixie, text });
            }
            ServerEvent::Interrupted => {
                self.deck_gate.clear();
                self.generating = false;
                self.drop_reply = false;
                self.audio.clear();
                self.set_state(AvatarState::Listening);
            }
            ServerEvent::TurnComplete => {
                self.deck_gate.turn_end();
                self.generating = false;
                self.drop_reply = false;
                self.turn_done = true;
                self.emit(UiEvent::TurnEnd);
                if !self.audio.is_playing() && !self.ptt_down {
                    self.set_state(AvatarState::Idle);
                }
            }
            ServerEvent::ToolCall(calls) => {
                self.touch();
                self.generating = true;
                for call in calls {
                    self.on_tool_call(live, call).await?;
                }
            }
            ServerEvent::ToolCallCancellation(ids) => {
                self.deck_gate.clear();
                tracing::debug!("tool calls cancelled: {ids:?}");
            }
            ServerEvent::GoAway(left) => {
                tracing::info!("server goAway (time left {left}), reconnecting");
                return Ok(Flow::Reconnect);
            }
            ServerEvent::ResumptionHandle(h) => self.resume_handle = Some(h),
        }
        Ok(Flow::Continue)
    }

    async fn on_tool_call(&mut self, live: &mut LiveSession, call: FunctionCall) -> Result<()> {
        tracing::info!("tool call {}", call.name);
        // A page cannot authorize further actions. Only a new user command can.
        let reading = call.name == crate::brave::TOOL && crate::brave::returns_content(&call.args);
        if self.web_content_received && !reading {
            let response = json!({"error":"Stop here and answer. Further actions need a new user request."});
            return live.send(gemini::tool_response(&call.id, &call.name, response)).await;
        }
        if call.name == crate::deck::TOOL {
            self.set_state(AvatarState::Thinking);
            let result = self.deck_gate.call(call.args, self.language).await;
            tracing::info!(
                "deck tool: error={}, awaiting_voice={}",
                result.get("error").is_some(),
                result.get("awaiting_voice").is_some()
            );
            live.send(gemini::tool_response(&call.id, &call.name, result)).await?;
            self.turn_done = false;
            return Ok(());
        }
        self.deck_gate.clear();
        if call.name == crate::brave::TOOL {
            self.set_state(AvatarState::Thinking);
            let result = crate::brave::call(call.args).await;
            if reading && result.get("error").is_none() {
                self.web_content_received = true;
            }
            live.send(gemini::tool_response(&call.id, &call.name, result)).await?;
            self.turn_done = false;
            return Ok(());
        }
        if steam::is_tool(&call.name) {
            self.set_state(AvatarState::Thinking);
            let (name, args) = (call.name.clone(), call.args.clone());
            let resp = tokio::task::spawn_blocking(move || steam::call(&name, &args))
                .await
                .unwrap_or_else(|e| json!({ "error": format!("{e}") }));
            live.send(gemini::tool_response(&call.id, &call.name, resp)).await?;
            self.turn_done = false;
            return Ok(());
        }
        if call.name == crate::gameinfo::ACHIEVEMENTS_TOOL {
            let game = self.game_rx.borrow().clone();
            let info = game.as_ref().and_then(|g| self.client_infos.get(&g.appid));
            let resp = crate::gameinfo::achievements_response(game.as_ref().map(|g| g.name.as_str()), info, &call.args);
            live.send(gemini::tool_response(&call.id, &call.name, resp)).await?;
            self.turn_done = false;
            return Ok(());
        }
        if call.name != SCREENSHOT_TOOL {
            let resp = json!({ "error": format!("unknown tool {}", call.name) });
            return live.send(gemini::tool_response(&call.id, &call.name, resp)).await;
        }

        self.set_state(AvatarState::Looking);
        match self.capture().await {
            Ok(jpeg) => match self.cfg.screenshot_delivery {
                ScreenshotDelivery::ClientContent => {
                    let resp = json!({ "result": "ok", "note": "The screenshot comes in the user's next message." });
                    live.send(gemini::tool_response(&call.id, &call.name, resp)).await?;
                    live.send(gemini::image_turn(&jpeg, SCREENSHOT_PROMPT, true)).await?;
                }
                ScreenshotDelivery::Realtime => {
                    live.send(gemini::image_frame(&jpeg)).await?;
                    let resp = json!({ "result": "ok", "note": "The screenshot was sent as a video frame." });
                    live.send(gemini::tool_response(&call.id, &call.name, resp)).await?;
                }
            },
            Err(e) => {
                self.report_error(format!("{e:#}"));
                let resp = json!({ "error": format!("Couldn't take a screenshot: {e}") });
                live.send(gemini::tool_response(&call.id, &call.name, resp)).await?;
            }
        }
        // Audio captured while we were busy is stale.
        self.drain_mic();
        self.turn_done = false;
        self.set_state(AvatarState::Thinking);
        Ok(())
    }

    async fn capture(&mut self) -> Result<Vec<u8>> {
        let cfg = self.cfg.clone();
        let jpeg = tokio::task::spawn_blocking(move || screenshot::capture(&cfg)).await??;
        tracing::info!("screenshot: {} KB", jpeg.len() / 1024);
        self.emit(UiEvent::Screenshot { data: B64.encode(&jpeg) });
        Ok(jpeg)
    }

    /// End the user's turn once the PTT release tail has elapsed.
    async fn finish_release(&mut self, live: &mut LiveSession) -> Result<()> {
        let Some(at) = self.release_at else { return Ok(()) };
        if std::time::Instant::now() < at {
            return Ok(());
        }
        self.release_at = None;
        live.send(gemini::activity_end()).await?;
        self.audio.set_mic(false);
        self.audio.set_muted(false);
        self.turn_done = false;
        self.set_state(if self.audio.is_playing() { AvatarState::Speaking } else { AvatarState::Thinking });
        Ok(())
    }

    fn on_tick(&mut self) {
        self.audio.maintain();
        if self.ptt_down && !self.beeped && self.audio.mic_live() {
            self.beeped = true;
            self.audio.beep();
        }
        let level = self.audio.level();
        if (level - self.last_level).abs() > 0.01 || (level < 0.01 && self.last_level >= 0.01) {
            self.last_level = level;
            self.emit(UiEvent::Level { value: level });
        }
        if self.state == AvatarState::Speaking && self.turn_done && !self.audio.is_playing() {
            self.set_state(AvatarState::Idle);
        }
    }

    fn drain_mic(&mut self) {
        while self.mic.try_recv().is_ok() {}
    }

    fn reset_turn(&mut self) {
        self.audio.clear();
        self.audio.set_muted(false);
        self.release_at = None;
        self.ptt_down = false;
        self.engaged_at = None;
        self.preroll.clear();
        self.turn_done = true;
        self.generating = false;
        self.drop_reply = false;
    }

    fn set_state(&mut self, state: AvatarState) {
        if self.state != state {
            self.state = state;
            self.state_tx.send_replace(state);
            self.emit(UiEvent::State { state });
        }
    }

    fn report_error(&mut self, message: String) {
        tracing::error!("{message}");
        self.emit(UiEvent::Error { message });
        self.set_state(AvatarState::Error);
    }

    fn emit(&self, ev: UiEvent) {
        if self.memory_on {
            match &ev {
                UiEvent::Transcript { role, text } => {
                    let game = self.game_rx.borrow();
                    let (key, name) = (
                        MemoryKey::from_appid(game.as_ref().map(|g| g.appid)),
                        game.as_ref().map(|g| g.name.as_str()),
                    );
                    self.transcript.lock().unwrap().push(key, name, *role, text)
                }
                UiEvent::TurnEnd => self.transcript.lock().unwrap().turn_end(),
                _ => {}
            }
        }
        let _ = self.events.send(ev);
    }

    /// System prompt additions: personality, voice gender, game, spoilers, language, game details, memory notes.
    async fn build_context(&mut self, game: Option<&Game>) -> String {
        let avatar_personality = self
            .avatar_tx
            .borrow()
            .as_deref()
            .and_then(|id| self.avatars.find(id))
            .and_then(|p| p.manifest.personality);
        let mut context = self.personality.prompt(avatar_personality.as_deref())
            + crate::voice::gender_prompt(self.cfg.voice.as_deref())
            + &game::context_prompt(game, self.spoilers)
            + &self.language.prompt(self.ui_lang);
        if let Some(g) = game {
            let store = self.store_info(g.appid).await;
            context += &crate::gameinfo::prompt(self.client_infos.get(&g.appid), store.as_ref());
        }
        if self.memory_on {
            context += &memory::prompt(self.memory.load(MemoryKey::from_appid(game.map(|g| g.appid))).as_ref());
        }
        if crate::brave::enabled() { context += crate::brave::PROMPT; }
        if crate::deck::enabled() { context += crate::deck::PROMPT; }
        context
    }

    /// Steam store details: memory, disk cache, then the store (bounded wait).
    async fn store_info(&mut self, appid: u32) -> Option<crate::gameinfo::StoreInfo> {
        if let Some(s) = self.store_infos.get(&appid) {
            return Some(s.clone());
        }
        let dir = self.cfg.cache_dir.clone();
        let lookup = tokio::task::spawn_blocking(move || crate::gameinfo::store_info(&dir, appid));
        let info = tokio::time::timeout(Duration::from_secs(5), lookup).await.ok()?.ok()??;
        self.store_infos.insert(appid, info.clone());
        Some(info)
    }

    fn memory_key(&self) -> MemoryKey {
        MemoryKey::from_appid(self.game_rx.borrow().as_ref().map(|g| g.appid))
    }

    fn current_game_name(&self) -> Option<String> {
        self.game_rx.borrow().as_ref().map(|g| g.name.clone())
    }

    fn transcript_idle(&self) -> bool {
        let t = self.transcript.lock().unwrap();
        !t.is_empty() && t.idle_for().is_some_and(|d| d >= memory::IDLE_FLUSH)
    }

    /// Folds the collected conversation into the game's note, in the background.
    fn flush_memory(&self) {
        let Some((key, game_name, lines)) = self.transcript.lock().unwrap().take() else { return };
        let Some(api_key) = self.api_key.clone() else { return };
        let store = self.memory.clone();
        let model = self.cfg.memory_model.clone();
        let lock = self.summarizing.clone();
        let events = self.events.clone();
        let game_rx = self.game_rx.clone();
        tokio::spawn(async move {
            let _guard = lock.lock().await;
            let result = tokio::task::spawn_blocking(move || {
                let previous = store.load(key);
                let name = game_name.or_else(|| previous.as_ref().and_then(|n| n.name.clone()));
                let text = memory::summarize(&api_key, &model, name.as_deref(), previous.as_ref(), &lines)?;
                let note = memory::Note { name, text, updated: memory::now() };
                store.save(key, &note)?;
                anyhow::Ok(note)
            })
            .await;
            match result {
                Ok(Ok(note)) => {
                    tracing::info!("memory updated for {key:?} ({} chars)", note.text.chars().count());
                    let current = MemoryKey::from_appid(game_rx.borrow().as_ref().map(|g| g.appid));
                    if current == key {
                        let _ = events.send(UiEvent::Memory {
                            enabled: true,
                            game: note.name.clone(),
                            text: Some(note.text),
                            updated: Some(note.updated),
                        });
                    }
                }
                Ok(Err(e)) => tracing::warn!("memory not updated for {key:?}: {e:#}"),
                Err(e) => tracing::warn!("memory task failed: {e}"),
            }
        });
    }

    fn emit_memory(&self) {
        let note = if self.memory_on { self.memory.load(self.memory_key()) } else { None };
        self.emit(UiEvent::Memory {
            enabled: self.memory_on,
            game: self.current_game_name(),
            text: note.as_ref().map(|n| n.text.clone()),
            updated: note.map(|n| n.updated),
        });
    }
}

/// Next wake word hit, or never when wake mode was never started.
async fn recv_hit(rx: &mut Option<mpsc::Receiver<()>>) -> Option<()> {
    match rx {
        Some(rx) => rx.recv().await,
        None => std::future::pending().await,
    }
}
