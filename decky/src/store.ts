import type { AvatarState, Corner, Language, Role, Spoilers, TalkMode, UiCommand, UiEvent } from "./shared/protocol";
import type { PttButton } from "./buttons";

export const CORE_URL = "ws://127.0.0.1:7777/ws";
const MAX_LINES = 6;

export interface Line {
  role: Role;
  text: string;
}

export interface Snapshot {
  connected: boolean;
  state: AvatarState;
  mode: TalkMode | null;
  game: string | null;
  spoilers: Spoilers | null;
  language: Language | null;
  lines: Line[];
  screenshot: string | null;
  error: string | null;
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
  private lineOpen = false;
  private pendingLogs: UiCommand[] = [];
  private listeners = new Set<() => void>();
  /** Separate fast path: 30 Hz loudness shouldn't re-render React. */
  onLevel: ((v: number) => void) | null = null;
  /** Mode the core should be in; re-applied on every (re)connect. */
  desiredMode: TalkMode;
  desiredButton: PttButton;
  desiredSpoilers: Spoilers;
  desiredLanguage: Language;
  overlay: { enabled: boolean; corner: Corner } = { enabled: true, corner: "top-right" };

  snap: Snapshot = {
    connected: false,
    state: "connecting",
    mode: null,
    game: null,
    spoilers: null,
    language: null,
    lines: [],
    screenshot: null,
    error: null,
  };

  constructor(desiredMode: TalkMode, desiredButton: PttButton, desiredSpoilers: Spoilers, desiredLanguage: Language) {
    this.desiredMode = desiredMode;
    this.desiredButton = desiredButton;
    this.desiredSpoilers = desiredSpoilers;
    this.desiredLanguage = desiredLanguage;
    this.open();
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

  setSpoilers(level: Spoilers): void {
    this.desiredSpoilers = level;
    this.send({ type: "set_spoilers", level });
  }

  setLanguage(language: Language): void {
    this.desiredLanguage = language;
    this.send({ type: "set_language", language });
  }

  setMode(mode: TalkMode): void {
    this.desiredMode = mode;
    this.send({ type: "set_mode", mode });
  }

  dispose(): void {
    this.closed = true;
    if (this.retryTimer) clearTimeout(this.retryTimer);
    this.ws?.close();
    this.listeners.clear();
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
      this.update({ connected: false, state: "connecting" });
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
        this.update({ mode: ev.mode, game: ev.game, spoilers: ev.spoilers, language: ev.language });
        this.send({ type: "set_ptt_button", button: this.desiredButton });
        this.send({ type: "set_overlay", ...this.overlay });
        // Before set_mode: both restart the session, these only once it's idle.
        if (ev.spoilers !== this.desiredSpoilers) this.send({ type: "set_spoilers", level: this.desiredSpoilers });
        if (ev.language !== this.desiredLanguage) this.send({ type: "set_language", language: this.desiredLanguage });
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
      case "state":
        this.update({ state: ev.state });
        break;
      case "level":
        this.onLevel?.(ev.value);
        break;
      case "transcript": {
        const lines = [...this.snap.lines];
        const last = lines[lines.length - 1];
        if (this.lineOpen && last && last.role === ev.role) {
          lines[lines.length - 1] = { role: last.role, text: last.text + ev.text };
        } else {
          lines.push({ role: ev.role, text: ev.text });
        }
        this.lineOpen = true;
        this.update({ lines: lines.slice(-MAX_LINES) });
        break;
      }
      case "turn_end":
        this.lineOpen = false;
        break;
      case "screenshot":
        this.update({ screenshot: ev.data });
        break;
      case "error":
        this.update({ error: ev.message });
        break;
    }
  }
}
