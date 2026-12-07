//! Orchestrator: mic -> Gemini -> speakers, tool calls, avatar state, reconnects.

use crate::audio::AudioHandle;
use crate::config::{Config, ScreenshotDelivery, TalkMode};
use crate::game::{self, Game, Spoilers};
use crate::language::Language;
use crate::gemini::{self, FunctionCall, LiveSession, ServerEvent, SCREENSHOT_TOOL};
use crate::protocol::{AvatarState, Role, UiCommand, UiEvent};
use crate::ptt_hid::{PttButton, PttSelection};
use crate::screenshot;
use crate::steam;
use crate::wake::Wake;
use anyhow::{bail, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::json;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, watch};

const SCREENSHOT_PROMPT: &str =
    "Вот скриншот моего экрана. Ответь на мой последний вопрос, опираясь на него.";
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
    pub game_rx: watch::Receiver<Option<Game>>,
    pub ptt_selection: PttSelection,
    pub overlay: crate::overlay::Control,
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
    game_rx: watch::Receiver<Option<Game>>,
    ptt_selection: PttSelection,
    overlay: crate::overlay::Control,
    commands: mpsc::Receiver<UiCommand>,
    mic: mpsc::Receiver<Vec<i16>>,
    last_sent: std::time::Instant,
    state: AvatarState,
    mode: TalkMode,
    spoilers: Spoilers,
    language: Language,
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
    ) -> Self {
        let Controls { mode_tx, spoilers_tx, language_tx, game_rx, ptt_selection, overlay } = controls;
        Self {
            ptt_selection,
            overlay,
            last_sent: std::time::Instant::now(),
            mode: cfg.mode,
            spoilers: cfg.spoilers,
            language: cfg.language,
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
            self.set_state(AvatarState::Connecting);
            self.ensure_wake();
            self.ensure_aec().await;
            // Mark the current game as seen: it goes into this session's prompt.
            let context = game::context_prompt(self.game_rx.borrow_and_update().as_ref(), self.spoilers)
                + &self.language.prompt();
            self.restart_pending = false;
            match LiveSession::connect(&self.cfg, self.mode, self.resume_handle.as_deref(), &context).await {
                Ok(mut live) => {
                    tracing::info!(
                        "connected to {} ({}, mode={})",
                        self.cfg.model,
                        if self.resume_handle.is_some() { "resumed" } else { "new session" },
                        self.mode.as_str()
                    );
                    backoff = Duration::from_secs(1);
                    self.set_state(AvatarState::Idle);
                    let result = self.drive(&mut live).await;
                    live.close().await;
                    self.reset_turn();
                    match result {
                        Ok(()) => continue, // goAway: reconnect right away with the resume handle
                        Err(e) => self.report_error(format!("{e:#}")),
                    }
                }
                Err(e) => {
                    self.report_error(format!("{e:#}"));
                    // A stale handle can itself be the reason; start fresh next time.
                    self.resume_handle = None;
                }
            }
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(Duration::from_secs(30));
        }
    }

    /// Returns Ok(()) when a reconnect is wanted (server goAway or talk-mode change).
    async fn drive(&mut self, live: &mut LiveSession) -> Result<()> {
        let mut tick = tokio::time::interval(Duration::from_millis(33));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        // Mic is open all the time only in auto mode; in PTT mode only while held.
        // Mic open all the time except in PTT mode (only while held).
        self.audio.set_mic(self.mode != TalkMode::PushToTalk);
        self.drain_mic();
        // Commands queued while offline (PTT presses etc.) are stale.
        while self.commands.try_recv().is_ok() {}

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
                Ok(()) = self.game_rx.changed() => {
                    let name = self.game_rx.borrow().as_ref().map(|g| g.name.clone());
                    self.emit(UiEvent::Game { name });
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
                self.report_error(format!("голосовой вызов недоступен: {e:#}"));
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

    async fn on_command(&mut self, live: &mut LiveSession, cmd: UiCommand) -> Result<Flow> {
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
                    self.language = l;
                    self.language_tx.send_replace(l);
                    self.emit(UiEvent::Language { language: l.as_str().into() });
                    self.restart_pending = true;
                }
                Some(_) => {}
                None => tracing::warn!("unknown language `{language}`"),
            },
            UiCommand::SetOverlay { enabled, corner } => match crate::overlay::Corner::parse(&corner) {
                Some(c) => {
                    tracing::info!("overlay -> {} {corner}", if enabled { "on" } else { "off" });
                    self.overlay.set(enabled, c);
                }
                None => tracing::warn!("unknown overlay corner `{corner}`"),
            },
            UiCommand::SetPttButton { button } => match PttButton::parse(&button) {
                Some(b) => {
                    tracing::info!("PTT button -> {b:?}");
                    self.ptt_selection.set(b);
                }
                None => tracing::warn!("unknown PTT button `{button}`"),
            },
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
                let text = text.trim().to_owned();
                if text.is_empty() {
                    return Ok(Flow::Continue);
                }
                self.audio.clear();
                self.emit(UiEvent::Transcript { role: Role::User, text: text.clone() });
                self.emit(UiEvent::TurnEnd);
                live.send(gemini::text_turn(&text)).await?;
                self.turn_done = false;
                self.set_state(AvatarState::Thinking);
            }
            UiCommand::Screenshot => {
                // Manual: attach to context without starting a turn.
                let prev = self.state;
                self.set_state(AvatarState::Looking);
                match self.capture().await {
                    Ok(jpeg) => {
                        live.send(gemini::image_turn(
                            &jpeg,
                            "Это скриншот моего экрана. Пока просто учти его, я сейчас спрошу.",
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
                self.audio.play(&pcm, rate); // queued (muted) while the user holds PTT
                if !self.ptt_down && self.release_at.is_none() {
                    self.set_state(AvatarState::Speaking);
                }
            }
            ServerEvent::InputTranscript(text) => {
                self.touch();
                self.emit(UiEvent::Transcript { role: Role::User, text });
                if self.state == AvatarState::Idle {
                    self.set_state(AvatarState::Listening);
                }
            }
            ServerEvent::OutputTranscript(text) | ServerEvent::Text(text) => {
                self.emit(UiEvent::Transcript { role: Role::Dixie, text });
            }
            ServerEvent::Interrupted => {
                self.generating = false;
                self.drop_reply = false;
                self.audio.clear();
                self.set_state(AvatarState::Listening);
            }
            ServerEvent::TurnComplete => {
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
            ServerEvent::ToolCallCancellation(ids) => tracing::debug!("tool calls cancelled: {ids:?}"),
            ServerEvent::GoAway(left) => {
                tracing::info!("server goAway (time left {left}), reconnecting");
                return Ok(Flow::Reconnect);
            }
            ServerEvent::ResumptionHandle(h) => self.resume_handle = Some(h),
        }
        Ok(Flow::Continue)
    }

    async fn on_tool_call(&mut self, live: &mut LiveSession, call: FunctionCall) -> Result<()> {
        tracing::info!("tool call {} {}", call.name, call.args);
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
        if call.name != SCREENSHOT_TOOL {
            let resp = json!({ "error": format!("unknown tool {}", call.name) });
            return live.send(gemini::tool_response(&call.id, &call.name, resp)).await;
        }

        self.set_state(AvatarState::Looking);
        match self.capture().await {
            Ok(jpeg) => match self.cfg.screenshot_delivery {
                ScreenshotDelivery::ClientContent => {
                    let resp = json!({ "result": "ok", "note": "Скриншот придёт следующим сообщением пользователя." });
                    live.send(gemini::tool_response(&call.id, &call.name, resp)).await?;
                    live.send(gemini::image_turn(&jpeg, SCREENSHOT_PROMPT, true)).await?;
                }
                ScreenshotDelivery::Realtime => {
                    live.send(gemini::image_frame(&jpeg)).await?;
                    let resp = json!({ "result": "ok", "note": "Скриншот отправлен как видеокадр." });
                    live.send(gemini::tool_response(&call.id, &call.name, resp)).await?;
                }
            },
            Err(e) => {
                self.report_error(format!("{e:#}"));
                let resp = json!({ "error": format!("Не удалось сделать скриншот: {e}") });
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
        let _ = self.events.send(ev);
    }
}

/// Next wake word hit, or never when wake mode was never started.
async fn recv_hit(rx: &mut Option<mpsc::Receiver<()>>) -> Option<()> {
    match rx {
        Some(rx) => rx.recv().await,
        None => std::future::pending().await,
    }
}
