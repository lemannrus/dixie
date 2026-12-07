import type {
  AvatarEntry,
  AvatarSpec,
  AvatarState,
  Corner,
  Language,
  Personality,
  Role,
  Spoilers,
  TalkMode,
  UiCommand,
  UiEvent,
} from "./shared/protocol";
import type { PttButton } from "./buttons";

export const CORE_URL = "ws://127.0.0.1:7777/ws";
/** The core's HTTP server: avatar layers come from here. */
export const CORE_HTTP = "http://127.0.0.1:7777";
const MAX_LINES = 6;
export const DEDUP_WINDOW_MS = 3_000;

const ENDS_WORD_OR_PUNCT = /[\p{L}\p{N},.;:!?…]$/u;
const STARTS_LETTER = /^\p{L}/u;

/** Join two incremental transcript fragments, inserting a space at word/punctuation boundaries if missing. */
export function joinFragment(prev: string, next: string): string {
  if (!prev) return next;
  if (!next) return prev;
  if (ENDS_WORD_OR_PUNCT.test(prev) && STARTS_LETTER.test(next)) {
    return `${prev} ${next}`;
  }
  return prev + next;
}

export interface Line {
  role: Role;
  text: string;
}

export interface TranscriptState {
  lines: Line[];
  open: boolean;
  openedAt: number;
  lastClosed: { role: Role; text: string; at: number } | null;
}

export function createTranscriptState(): TranscriptState {
  return { lines: [], open: false, openedAt: 0, lastClosed: null };
}

export function pushTranscript(
  state: TranscriptState,
  role: Role,
  text: string,
  now = Date.now(),
  maxLines = MAX_LINES,
): TranscriptState {
  const lines = [...state.lines];
  const last = lines[lines.length - 1];
  if (state.open && last && last.role === role) {
    lines[lines.length - 1] = { role: last.role, text: joinFragment(last.text, text) };
    return { ...state, lines };
  }
  if (
    !state.open &&
    state.lastClosed &&
    state.lastClosed.role === role &&
    now - state.lastClosed.at < DEDUP_WINDOW_MS &&
    text.trim() !== "" &&
    text.trim() === state.lastClosed.text
  ) {
    return state;
  }
  lines.push({ role, text });
  return {
    lines: lines.slice(-maxLines),
    open: true,
    openedAt: now,
    lastClosed: state.lastClosed,
  };
}

export function endTranscriptTurn(state: TranscriptState, now = Date.now()): TranscriptState {
  if (!state.open) return state;
  const lines = [...state.lines];
  const last = lines[lines.length - 1];
  if (!last) return { ...state, open: false };
  const trimmed = last.text.trim();
  if (
    state.lastClosed &&
    state.lastClosed.role === last.role &&
    state.openedAt - state.lastClosed.at < DEDUP_WINDOW_MS &&
    trimmed !== "" &&
    trimmed === state.lastClosed.text
  ) {
    lines.pop();
    return { lines, open: false, openedAt: 0, lastClosed: { ...state.lastClosed, at: now } };
  }
  return {
    lines,
    open: false,
    openedAt: 0,
    lastClosed: { role: last.role, text: trimmed, at: now },
  };
}

export interface KeyStatus {
  set: boolean;
  /** Last 4 chars (`…abcd`), never the key. */
  hint: string | null;
  error: string | null;
  /** A key was sent and Gemini hasn't answered yet. */
  checking: boolean;
}

export interface PairingStatus {
  /** One-time LAN link the QR code encodes; null while starting or after an error. */
  url: string | null;
  qrSvg: string | null;
  error: string | null;
  starting: boolean;
}

export interface MemoryStatus {
  enabled: boolean;
  game: string | null;
  /** Notes about the current game; null = none yet. */
  text: string | null;
  updated: number | null;
}

/** What the Steam client says about the running game (shown under its name). */
export interface GameStats {
  appid: number;
  playtimeMin: number | null;
  achievements: { unlocked: number; total: number } | null;
}

export interface Snapshot {
  connected: boolean;
  state: AvatarState;
  mode: TalkMode | null;
  game: string | null;
  spoilers: Spoilers | null;
  language: Language | null;
  /** "" = model default, null = not reported yet. */
  voice: string | null;
  personality: Personality | null;
  lines: Line[];
  screenshot: string | null;
  error: string | null;
  /** Null until the core reports it. */
  key: KeyStatus | null;
  /** Null when no phone pairing is open. */
  pairing: PairingStatus | null;
  memory: MemoryStatus | null;
  stats: GameStats | null;
  /** Avatar pack in use (null = none / not reported yet) and the installed packs. */
  avatar: AvatarSpec | null;
  avatars: AvatarEntry[];
}

/**
 * Long-lived connection to the Dixie core. Lives for the whole plugin lifetime
 * (not just while the Quick Access panel is open), so push-to-talk keeps working in game.
 */
export class DixieStore {
  private ws: WebSocket | null = null;
  private retryMs = 1000;
  private retryTimer: ReturnType<typeof setTimeout> | null = null;
  private closed = false;
  private transcript: TranscriptState = createTranscriptState();
  private pendingLogs: UiCommand[] = [];
  private listeners = new Set<() => void>();
  /** Separate fast path: 30 Hz loudness shouldn't re-render React. */
  onLevel: ((v: number) => void) | null = null;
  /** Mode the core should be in; re-applied on every (re)connect. */
  desiredMode: TalkMode;
  desiredButton: PttButton;
  desiredSpoilers: Spoilers;
  desiredLanguage: Language;
  /** "" = model default. */
  desiredVoice = "";
  desiredPersonality: Personality = "avatar";
  uiLanguage: "en" | "uk" | "zh" | "es" | "de" | "ja" = "en";
  /** Avatar pack id; "" = whatever the core picked. */
  desiredAvatar = "";
  overlay: { enabled: boolean; corner: Corner } = { enabled: true, corner: "top-right" };

  snap: Snapshot = {
    connected: false,
    state: "connecting",
    mode: null,
    game: null,
    spoilers: null,
    language: null,
    voice: null,
    personality: null,
    lines: [],
    screenshot: null,
    error: null,
    key: null,
    pairing: null,
    memory: null,
    stats: null,
    avatar: null,
    avatars: [],
  };
  /** App id whose details the core already has (null = resend on next poll). */
  private infoSentFor: number | null = null;
  /** Achievements are re-read this often while a game runs; sent again only when changed. */
  private static readonly ACH_REFRESH_MS = 60_000;
  private achCheckedAt = 0;
  private achUnlocked: number | null = null;
  private infoTimer: ReturnType<typeof setInterval> | null = null;

  constructor(desiredMode: TalkMode, desiredButton: PttButton, desiredSpoilers: Spoilers, desiredLanguage: Language) {
    this.desiredMode = desiredMode;
    this.desiredButton = desiredButton;
    this.desiredSpoilers = desiredSpoilers;
    this.desiredLanguage = desiredLanguage;
    this.open();
    this.infoTimer = setInterval(() => void this.pollGame(), 5000);
  }

  subscribe(fn: () => void): () => void {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  send(cmd: UiCommand): void {
    if (this.ws?.readyState === WebSocket.OPEN) {
      this.ws.send(JSON.stringify(cmd));
    } else if (cmd.type === "log" && this.pendingLogs.length < 50) {
      this.pendingLogs.push(cmd); // diagnostics from before the core was reachable
    }
  }

  setButton(button: PttButton): void {
    this.desiredButton = button;
    this.send({ type: "set_ptt_button", button });
  }

  setOverlay(enabled: boolean, corner: Corner): void {
    this.overlay = { enabled, corner };
    this.send({ type: "set_overlay", enabled, corner });
  }

  setAvatar(id: string): void {
    this.desiredAvatar = id;
    this.send({ type: "set_avatar", id });
  }

  setSpoilers(level: Spoilers): void {
    this.desiredSpoilers = level;
    this.send({ type: "set_spoilers", level });
  }

  setLanguage(language: Language): void {
    this.desiredLanguage = language;
    this.send({ type: "set_language", language });
  }

  setApiKey(key: string): void {
    this.send({ type: "set_api_key", key });
    const prev = this.snap.key ?? { set: false, hint: null, error: null, checking: false };
    this.update({ key: { ...prev, error: null, checking: true } });
  }

  startPairing(): void {
    this.send({ type: "start_pairing" });
    this.update({ pairing: { url: null, qrSvg: null, error: null, starting: true } });
  }

  stopPairing(): void {
    this.send({ type: "stop_pairing" });
    this.update({ pairing: null });
  }

  clearApiKey(): void {
    this.send({ type: "clear_api_key" });
  }

  setUiLanguage(language: "en" | "uk" | "zh" | "es" | "de" | "ja"): void {
    this.uiLanguage = language;
    this.send({ type: "set_ui_language", language });
  }

  setVoice(voice: string): void {
    this.desiredVoice = voice;
    this.send({ type: "set_voice", voice });
  }

  setPersonality(personality: Personality): void {
    this.desiredPersonality = personality;
    this.send({ type: "set_personality", personality });
  }

  setMode(mode: TalkMode): void {
    this.desiredMode = mode;
    this.send({ type: "set_mode", mode });
  }

  setMemory(enabled: boolean): void {
    this.send({ type: "set_memory", enabled });
  }

  forgetMemory(): void {
    this.send({ type: "forget_memory" });
  }

  dispose(): void {
    this.closed = true;
    if (this.infoTimer) clearInterval(this.infoTimer);
    if (this.retryTimer) clearTimeout(this.retryTimer);
    this.ws?.close();
    this.listeners.clear();
  }

  /**
   * Running game details from the Steam client, sent once per game. Steam UI
   * internals are undocumented: every read is guarded, missing data is just left out.
   */
  private async pollGame(): Promise<void> {
    let appid: number | undefined;
    try {
      appid = SteamUIStore?.MainRunningAppID;
    } catch {
      return;
    }
    if (!appid) {
      if (this.snap.stats) this.update({ stats: null });
      this.infoSentFor = null;
      return;
    }
    if (!this.snap.connected) return;
    const newGame = appid !== this.infoSentFor;
    if (!newGame && Date.now() - this.achCheckedAt < DixieStore.ACH_REFRESH_MS) return;
    this.infoSentFor = appid;
    this.achCheckedAt = Date.now();

    let playtimeMin: number | null = null;
    try {
      playtimeMin = appStore?.GetAppOverviewByAppID(appid)?.minutes_playtime_forever ?? null;
    } catch {
      /* not available in this Steam build */
    }
    type Ach = NonNullable<Extract<UiCommand, { type: "game_info" }>["achievements"]>;
    let achievements: Ach | null = null;
    try {
      const all = (await SteamClient.Apps.GetMyAchievementsForApp(String(appid)))?.data?.rgAchievements ?? [];
      if (all.length > 0) {
        const got = all.filter((a) => a.bAchieved).sort((a, b) => b.rtUnlocked - a.rtUnlocked);
        achievements = {
          unlocked: got.length,
          total: all.length,
          recent: got.slice(0, 3).map((a) => a.strName),
          // Hidden locked ones stay out: their names are spoilers.
          list: all
            .filter((a) => a.bAchieved || !a.bHidden)
            .map((a) => ({
              name: a.strName,
              description: a.strDescription ?? "",
              unlocked: a.bAchieved,
              ...(a.bAchieved && a.rtUnlocked ? { when: a.rtUnlocked } : {}),
              ...(typeof a.flAchieved === "number" ? { rarity: a.flAchieved } : {}),
            })),
        };
      }
    } catch {
      /* game without achievements or API changed */
    }
    const unlocked = achievements?.unlocked ?? null;
    if (!newGame && unlocked === this.achUnlocked) return; // nothing new to tell the core
    this.achUnlocked = unlocked;
    this.update({
      stats: {
        appid,
        playtimeMin,
        achievements: achievements && { unlocked: achievements.unlocked, total: achievements.total },
      },
    });
    this.send({
      type: "game_info",
      appid,
      ...(playtimeMin != null ? { playtime_min: playtimeMin } : {}),
      achievements,
    });
  }

  private update(patch: Partial<Snapshot>): void {
    this.snap = { ...this.snap, ...patch };
    this.listeners.forEach((fn) => fn());
  }

  private open(): void {
    if (this.closed) return;
    let ws: WebSocket;
    try {
      ws = new WebSocket(CORE_URL);
    } catch (e) {
      this.update({ connected: false, error: String(e) });
      this.scheduleRetry();
      return;
    }
    this.ws = ws;
    ws.onopen = () => {
      this.retryMs = 1000;
      this.update({ connected: true, error: null });
      for (const cmd of this.pendingLogs.splice(0)) ws.send(JSON.stringify(cmd));
    };
    ws.onmessage = (m) => {
      try {
        this.onEvent(JSON.parse(m.data as string) as UiEvent);
      } catch (e) {
        console.warn("[Dixie] bad event", e);
      }
    };
    ws.onclose = () => {
      if (this.ws !== ws) return;
      this.update({ connected: false, state: "connecting", key: null, pairing: null });
      this.scheduleRetry();
    };
  }

  private scheduleRetry(): void {
    if (this.closed) return;
    this.retryTimer = setTimeout(() => this.open(), this.retryMs);
    this.retryMs = Math.min(this.retryMs * 2, 10_000);
  }

  private onEvent(ev: UiEvent): void {
    switch (ev.type) {
      case "hello":
        this.update({
          mode: ev.mode,
          game: ev.game,
          spoilers: ev.spoilers,
          language: ev.language,
          voice: ev.voice ?? "",
          personality: ev.personality ?? "avatar",
        });
        this.send({ type: "set_ui_language", language: this.uiLanguage });
        this.send({ type: "set_ptt_button", button: this.desiredButton });
        this.send({ type: "set_overlay", ...this.overlay });
        if (this.desiredAvatar) this.send({ type: "set_avatar", id: this.desiredAvatar });
        // Before set_mode: both restart the session, these only once it's idle.
        if (ev.spoilers !== this.desiredSpoilers) this.send({ type: "set_spoilers", level: this.desiredSpoilers });
        if (ev.language !== this.desiredLanguage) this.send({ type: "set_language", language: this.desiredLanguage });
        if ((ev.voice ?? "") !== this.desiredVoice) this.send({ type: "set_voice", voice: this.desiredVoice, quiet: true });
        if ((ev.personality ?? "avatar") !== this.desiredPersonality) {
          this.send({ type: "set_personality", personality: this.desiredPersonality });
        }
        this.send({ type: "get_memory" });
        this.infoSentFor = null; // a restarted core has forgotten it
        void this.pollGame();
        if (ev.mode !== this.desiredMode) this.send({ type: "set_mode", mode: this.desiredMode });
        break;
      case "mode":
        this.update({ mode: ev.mode });
        break;
      case "game":
        this.update({ game: ev.name });
        break;
      case "spoilers":
        this.update({ spoilers: ev.level });
        break;
      case "language":
        this.update({ language: ev.language });
        break;
      case "voice":
        this.update({ voice: ev.voice ?? "" });
        break;
      case "personality":
        this.update({ personality: ev.personality });
        break;
      case "state":
        this.update({
          state: ev.state,
          ...(ev.state === "idle" || ev.state === "listening" || ev.state === "speaking" ? { error: null } : {}),
        });
        break;
      case "level":
        this.onLevel?.(ev.value);
        break;
      case "transcript": {
        console.debug("[Dixie] transcript", ev.role, JSON.stringify(ev.text));
        const next = pushTranscript(this.transcript, ev.role, ev.text);
        if (next !== this.transcript) {
          this.transcript = next;
          this.update({ lines: next.lines });
        }
        break;
      }
      case "turn_end": {
        const next = endTranscriptTurn(this.transcript);
        const linesChanged = next.lines !== this.transcript.lines;
        this.transcript = next;
        if (linesChanged) this.update({ lines: next.lines });
        break;
      }
      case "screenshot":
        this.update({ screenshot: ev.data });
        break;
      case "error":
        this.update({ error: ev.message });
        break;
      case "avatar":
        this.update({ avatar: ev.current, avatars: ev.list });
        break;
      case "memory":
        this.update({ memory: { enabled: ev.enabled, game: ev.game, text: ev.text, updated: ev.updated } });
        break;
      case "pairing":
        this.update({
          pairing:
            ev.url || ev.error ? { url: ev.url, qrSvg: ev.qr_svg, error: ev.error, starting: false } : null,
        });
        break;
      case "api_key":
        // Clear a stale "no key" error once a working key is in.
        this.update({
          key: { set: ev.set, hint: ev.hint, error: ev.error, checking: false },
          ...(ev.set && !ev.error ? { error: null } : {}),
        });
        break;
    }
  }
}
