import {
  ButtonItem,
  ConfirmModal,
  DialogButton,
  Dropdown,
  DropdownItem,
  Field,
  Focusable,
  Navigation,
  PanelSection,
  PanelSectionRow,
  TextField,
  ToggleField,
  showModal,
  staticClasses,
} from "@decky/ui";
import { callable, definePlugin } from "@decky/api";
import { createContext, useContext, useEffect, useRef, useState } from "react";
import { Avatar } from "./shared/avatar";
import type { AvatarSpec, AvatarState, Corner, Language, Personality, Spoilers, TalkMode } from "./shared/protocol";
import { CORE_HTTP, DixieStore, GameStats, KeyStatus, MemoryStatus, PairingStatus, Snapshot } from "./store";
import { PTT_BUTTONS, PttButton } from "./buttons";
import { Strings, steamLang, strings } from "./i18n";

const MODES: TalkMode[] = ["ptt", "wake", "auto"];
const CORNERS: Corner[] = ["top-right", "top-left", "bottom-right", "bottom-left"];
const PERSONALITIES: Personality[] = ["avatar", "friendly", "sarcastic", "tactical", "cozy"];

/** Answer languages; "auto" is labelled per interface language. */
const LANGUAGES: { data: Language; label: string }[] = [
  { data: "auto", label: "" },
  { data: "ru", label: "Русский" },
  { data: "uk", label: "Українська" },
  { data: "en", label: "English" },
  { data: "de", label: "Deutsch" },
  { data: "es", label: "Español" },
  { data: "fr", label: "Français" },
  { data: "pl", label: "Polski" },
];

/** Gemini Live prebuilt voices, female first (Dixie is a she). "" = model default. */
const FEMALE_VOICES = [
  "Zephyr", "Kore", "Leda", "Aoede", "Callirrhoe", "Autonoe", "Despina",
  "Erinome", "Laomedeia", "Achernar", "Gacrux", "Pulcherrima", "Vindemiatrix", "Sulafat",
];
const MALE_VOICES = [
  "Puck", "Charon", "Fenrir", "Orus", "Enceladus", "Iapetus", "Umbriel", "Algieba",
  "Algenib", "Rasalgethi", "Alnilam", "Schedar", "Achird", "Zubenelgenubi", "Sadachbia", "Sadaltager",
];
const VOICE_NAMES = ["", ...FEMALE_VOICES, ...MALE_VOICES];

function voiceOptions(T: Strings): { data: string; label: string }[] {
  const label = (sign: string) => (v: string) => ({ data: v, label: `${sign} ${v} · ${T.moods[v] ?? ""}` });
  return [{ data: "", label: T.voiceDefault }, ...FEMALE_VOICES.map(label("♀")), ...MALE_VOICES.map(label("♂"))];
}

/** Strings of the current interface language, set by Content. */
const TContext = createContext<Strings>(strings("en"));
const useT = () => useContext(TContext);

const settings = {
  get voice(): string {
    const v = localStorage.getItem("dixie.voice") ?? "";
    return VOICE_NAMES.includes(v) ? v : "";
  },
  set voice(v: string) {
    localStorage.setItem("dixie.voice", v);
  },
  get personality(): Personality {
    const p = localStorage.getItem("dixie.personality") as Personality | null;
    return p && PERSONALITIES.includes(p) ? p : "avatar";
  },
  set personality(v: Personality) {
    localStorage.setItem("dixie.personality", v);
  },
  get language(): Language {
    const l = localStorage.getItem("dixie.language") as Language | null;
    return l && LANGUAGES.some((x) => x.data === l) ? l : "auto";
  },
  set language(v: Language) {
    localStorage.setItem("dixie.language", v);
  },
  get overlay(): boolean {
    return localStorage.getItem("dixie.overlay") !== "0";
  },
  set overlay(v: boolean) {
    localStorage.setItem("dixie.overlay", v ? "1" : "0");
  },
  get corner(): Corner {
    const c = localStorage.getItem("dixie.corner") as Corner | null;
    return c && CORNERS.includes(c) ? c : "top-right";
  },
  set corner(v: Corner) {
    localStorage.setItem("dixie.corner", v);
  },
  /** Avatar pack id; "" = the core's default. */
  get avatar(): string {
    return localStorage.getItem("dixie.avatar") ?? "";
  },
  set avatar(v: string) {
    localStorage.setItem("dixie.avatar", v);
  },
  get mode(): TalkMode {
    const m = localStorage.getItem("dixie.mode") as TalkMode | null;
    return m && MODES.includes(m) ? m : "ptt";
  },
  set mode(v: TalkMode) {
    localStorage.setItem("dixie.mode", v);
  },
  get button(): PttButton {
    const b = localStorage.getItem("dixie.button") as PttButton | null;
    return b && PTT_BUTTONS.includes(b) ? b : "L4";
  },
  set button(v: PttButton) {
    localStorage.setItem("dixie.button", v);
  },
  get spoilers(): Spoilers {
    return localStorage.getItem("dixie.spoilers") === "direct" ? "direct" : "hints";
  },
  set spoilers(v: Spoilers) {
    localStorage.setItem("dixie.spoilers", v);
  },
};

let store: DixieStore | null = null;

function useSnapshot(s: DixieStore): Snapshot {
  const [snap, setSnap] = useState(s.snap);
  useEffect(() => s.subscribe(() => setSnap(s.snap)), [s]);
  return snap;
}

const AI_STUDIO_URL = "https://aistudio.google.com/apikey";
const AVATAR_PX = 104;
const SP = { xs: 4, sm: 8, md: 12 } as const;
const ELLIPSIS = { whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" } as const;

function AvatarView({ s, state, pack }: { s: DixieStore; state: AvatarState; pack: AvatarSpec | null }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const avatarRef = useRef<Avatar | null>(null);

  useEffect(() => {
    if (!canvasRef.current) return;
    // Layers are served by the core (avatar packs, docs/avatars.md).
    const avatar = new Avatar(canvasRef.current, CORE_HTTP);
    avatarRef.current = avatar;
    s.onLevel = (v) => avatar.setLevel(v);
    return () => {
      s.onLevel = null;
      avatar.destroy();
      avatarRef.current = null;
    };
  }, [s]);

  useEffect(() => avatarRef.current?.setState(state), [state]);
  useEffect(() => avatarRef.current?.setPack(pack), [pack]);

  return (
    <canvas
      ref={canvasRef}
      style={{ width: AVATAR_PX, height: AVATAR_PX, flexShrink: 0, display: "block", borderRadius: "8%" }}
    />
  );
}

function Content({ s }: { s: DixieStore }) {
  const snap = useSnapshot(s);
  const T = strings(steamLang());
  const [button, setButton] = useState(settings.button);
  const [chatOpen, setChatOpen] = useState(false);
  const [overlay, setOverlay] = useState({ enabled: settings.overlay, corner: settings.corner });
  const applyOverlay = (enabled: boolean, corner: Corner) => {
    settings.overlay = enabled;
    settings.corner = corner;
    setOverlay({ enabled, corner });
    s.setOverlay(enabled, corner);
  };
  const ptt = snap.mode === "ptt";
  // Unknown (old core / not connected yet) counts as "has a key": don't nag.
  const hasKey = snap.key?.set ?? true;
  const tone = statusTone(snap);
  const label = statusText(T, snap);
  const hint = statusHint(T, snap, button);
  const stats = snap.game ? statsText(T, snap.stats) : "";

  return (
    <TContext.Provider value={T}>
      <style>{`@keyframes dixie-pulse { 0%, 100% { opacity: 1; } 50% { opacity: 0.4; } }`}</style>
      <PanelSection>
        <PanelSectionRow>
          <div style={{ display: "flex", alignItems: "center", gap: SP.md, paddingBottom: SP.md }}>
            <AvatarView s={s} state={snap.state} pack={snap.avatar} />
            <div style={{ display: "flex", flexDirection: "column", gap: SP.xs, minWidth: 0, flex: 1 }}>
              <div
                title={snap.game && hint ? `${label} · ${hint}` : label}
                style={{ display: "flex", alignItems: "center", gap: 6, fontSize: "15px", minWidth: 0 }}
              >
                <span
                  aria-hidden="true"
                  style={{
                    width: 8,
                    height: 8,
                    borderRadius: "50%",
                    background: tone.color,
                    flexShrink: 0,
                    animation: tone.pulse ? "dixie-pulse 1.2s ease-in-out infinite" : undefined,
                  }}
                />
                <span style={{ ...ELLIPSIS, minWidth: 0 }}>{label}</span>
              </div>
              {snap.connected && hasKey && snap.game && (
                <>
                  <div title={snap.game} style={{ fontSize: "12px", opacity: 0.6, ...ELLIPSIS }}>
                    🎮 {snap.game}
                  </div>
                  {stats && <div style={{ fontSize: "12px", opacity: 0.6, ...ELLIPSIS }}>{stats}</div>}
                </>
              )}
              {snap.connected && hasKey && !snap.game && (
                <>
                  {hint && <div style={{ fontSize: "12px", opacity: 0.75, ...ELLIPSIS }}>{hint}</div>}
                  <div style={{ fontSize: "12px", opacity: 0.6, ...ELLIPSIS }}>{T.noGame}</div>
                </>
              )}
            </div>
          </div>
        </PanelSectionRow>
        {!snap.connected && <CoreProblem />}
        {snap.error && (
          <PanelSectionRow>
            <div style={{ color: "#ff8b97", fontSize: "12px", wordBreak: "break-word", marginTop: SP.sm }}>
              ⚠ {snap.error}
            </div>
          </PanelSectionRow>
        )}
        {snap.lines.length > 0 && (
          <>
            <PanelSectionRow>
              <div style={{ marginTop: SP.sm, width: "100%" }}>
                <DialogButton style={{ width: "100%" }} onClick={() => setChatOpen(!chatOpen)}>
                  {chatOpen ? T.chatHide : T.chatShow(snap.lines.length)}
                </DialogButton>
              </div>
            </PanelSectionRow>
            {chatOpen && (
              <PanelSectionRow>
                <div style={{ display: "flex", flexDirection: "column", gap: 6, fontSize: "13px", marginTop: SP.sm }}>
                  {snap.lines.map((l, i) => (
                    <div
                      key={i}
                      style={{
                        alignSelf: l.role === "user" ? "flex-end" : "flex-start",
                        background: l.role === "user" ? "#2a3350" : "#1f3a4d",
                        padding: "6px 10px",
                        lineHeight: 1.35,
                        borderRadius: "10px",
                        maxWidth: "90%",
                      }}
                    >
                      {l.text}
                    </div>
                  ))}
                </div>
              </PanelSectionRow>
            )}
          </>
        )}
        {snap.screenshot && (
          <PanelSectionRow>
            <img
              src={`data:image/jpeg;base64,${snap.screenshot}`}
              style={{ width: "100%", borderRadius: "6px", border: "2px solid #b07cff", marginTop: SP.sm }}
            />
          </PanelSectionRow>
        )}
      </PanelSection>

      {snap.connected && snap.key && !snap.key.set && <KeySection s={s} status={snap.key} pairing={snap.pairing} />}

      <PanelSection>
        {snap.avatars.length > 0 && (
          <PanelSectionRow>
            <Field
              label={T.avatar}
              description={
                snap.avatar && snap.avatar.author ? `${T.avatarBy(snap.avatar.author)}. ${T.avatarDesc}` : T.avatarDesc
              }
              childrenLayout="below"
              childrenContainerWidth="max"
            >
              <Dropdown
                rgOptions={snap.avatars.map((a) => ({ data: a.id, label: a.name }))}
                selectedOption={snap.avatar?.id ?? null}
                disabled={!snap.connected}
                onChange={(o) => {
                  const id = o.data as string;
                  settings.avatar = id;
                  s.setAvatar(id);
                }}
              />
            </Field>
          </PanelSectionRow>
        )}
        <PanelSectionRow>
          <Field label={T.voice} description={T.voiceDesc} childrenLayout="below" childrenContainerWidth="max">
            <Dropdown
              rgOptions={voiceOptions(T)}
              selectedOption={snap.voice ?? settings.voice}
              disabled={!snap.connected}
              renderButtonValue={(v) => (typeof v === "string" ? v.split(" · ")[0] : v)}
              onChange={(o) => {
                const voice = o.data as string;
                settings.voice = voice;
                s.setVoice(voice);
              }}
            />
          </Field>
        </PanelSectionRow>
        <PanelSectionRow>
          <Field label={T.personality} description={T.personalityDesc} childrenLayout="below" childrenContainerWidth="max">
            <Dropdown
              rgOptions={PERSONALITIES.map((p) => ({ data: p, label: T.personalities[p] }))}
              selectedOption={snap.personality ?? settings.personality}
              disabled={!snap.connected}
              onChange={(o) => {
                const p = o.data as Personality;
                settings.personality = p;
                s.setPersonality(p);
              }}
            />
          </Field>
        </PanelSectionRow>
        <PanelSectionRow>
          <Field
            label={T.callHow}
            description={snap.mode === "wake" ? T.modeWake : snap.mode === "auto" ? T.modeAuto : T.modePtt(button)}
            childrenLayout="below"
            childrenContainerWidth="max"
          >
            <Dropdown
              rgOptions={MODES.map((m) => ({ data: m, label: T.modes[m] }))}
              selectedOption={snap.mode ?? settings.mode}
              disabled={!snap.connected}
              onChange={(o) => {
                const mode = o.data as TalkMode;
                settings.mode = mode;
                s.setMode(mode);
              }}
            />
          </Field>
        </PanelSectionRow>
        <PanelSectionRow>
          <ToggleField
            label={T.overlay}
            description={T.overlayDesc}
            checked={overlay.enabled}
            disabled={!snap.connected}
            onChange={(on) => applyOverlay(on, overlay.corner)}
          />
        </PanelSectionRow>
        {overlay.enabled && (
          <PanelSectionRow>
            <DropdownItem
              label={T.corner}
              rgOptions={CORNERS.map((c) => ({ data: c, label: T.corners[c] }))}
              selectedOption={overlay.corner}
              disabled={!snap.connected}
              onChange={(o) => applyOverlay(true, o.data as Corner)}
            />
          </PanelSectionRow>
        )}
        <PanelSectionRow>
          <Field label={T.answerLang} description={T.answerLangDesc} childrenLayout="below" childrenContainerWidth="max">
            <Dropdown
              rgOptions={LANGUAGES.map((l) => (l.data === "auto" ? { ...l, label: T.answerAuto } : l))}
              selectedOption={snap.language ?? settings.language}
              disabled={!snap.connected}
              onChange={(o) => {
                const language = o.data as Language;
                settings.language = language;
                s.setLanguage(language);
              }}
            />
          </Field>
        </PanelSectionRow>
        <PanelSectionRow>
          <ToggleField
            label={T.noSpoilers}
            description={snap.spoilers === "direct" ? T.spoilersDirect : T.spoilersHints}
            checked={snap.spoilers !== "direct"}
            disabled={!snap.connected}
            onChange={(on) => {
              const level: Spoilers = on ? "hints" : "direct";
              settings.spoilers = level;
              s.setSpoilers(level);
            }}
          />
        </PanelSectionRow>
        {ptt && (
          <PanelSectionRow>
            <DropdownItem
              label={T.button}
              rgOptions={PTT_BUTTONS.map((b) => ({ data: b, label: b }))}
              selectedOption={button}
              onChange={(o) => {
                settings.button = o.data as PttButton;
                setButton(o.data as PttButton);
                s.setButton(o.data as PttButton);
              }}
            />
          </PanelSectionRow>
        )}
      </PanelSection>

      {snap.connected && hasKey && snap.memory && <MemorySection s={s} memory={snap.memory} />}

      {snap.connected && snap.key?.set && <KeySection s={s} status={snap.key} pairing={snap.pairing} />}
    </TContext.Provider>
  );
}

function statsText(T: Strings, stats: GameStats | null): string {
  if (!stats) return "";
  const parts: string[] = [];
  if (stats.playtimeMin) {
    parts.push(stats.playtimeMin < 60 ? T.minutes(stats.playtimeMin) : T.hours(Math.round(stats.playtimeMin / 60)));
  }
  if (stats.achievements) parts.push(`🏆 ${stats.achievements.unlocked}/${stats.achievements.total}`);
  return parts.join(" · ");
}

function daysAgo(T: Strings, unix: number): string {
  const days = Math.floor((Date.now() / 1000 - unix) / 86400);
  return days <= 0 ? T.today : days === 1 ? T.yesterday : T.daysAgo(days);
}

/** Notes Dixie keeps between sessions, per game: on/off, what she remembers, forget. */
function MemorySection({ s, memory }: { s: DixieStore; memory: MemoryStatus }) {
  const T = useT();
  const [open, setOpen] = useState(false);
  const about = T.about(memory.game);
  const forget = () =>
    showModal(
      <ConfirmModal
        strTitle={T.forgetNotesTitle}
        strDescription={T.forgetNotesDesc(about)}
        strOKButtonText={T.forget}
        strCancelButtonText={T.cancel}
        bDestructiveWarning
        onOK={() => s.forgetMemory()}
      />,
    );
  return (
    <PanelSection title={T.memory}>
      <PanelSectionRow>
        <ToggleField
          label={T.remember}
          description={T.rememberDesc}
          checked={memory.enabled}
          onChange={(on) => s.setMemory(on)}
        />
      </PanelSectionRow>
      {memory.enabled && !memory.text && (
        <PanelSectionRow>
          <div style={{ fontSize: "12px", opacity: 0.6 }}>
            {T.memoryEmpty(about)}
          </div>
        </PanelSectionRow>
      )}
      {memory.enabled && memory.text && (
        <>
          <PanelSectionRow>
            <div title={memory.game ?? undefined} style={{ fontSize: "12px", opacity: 0.6, ...ELLIPSIS }}>
              {memory.game ?? T.about(null)}
            </div>
          </PanelSectionRow>
          <PanelSectionRow>
            <Focusable
              flow-children="horizontal"
              style={{ display: "flex", flexDirection: "row", gap: SP.sm, width: "100%", marginTop: SP.md }}
            >
              <DialogButton style={{ flex: 1, minWidth: 0 }} onClick={() => setOpen(!open)}>
                {open ? T.memoryHide : T.memoryShow}
              </DialogButton>
              <DialogButton style={{ flex: 1, minWidth: 0 }} onClick={forget}>
                {T.forgetAbout}
              </DialogButton>
            </Focusable>
          </PanelSectionRow>
          {open && (
            <PanelSectionRow>
              <div style={{ fontSize: "12px", opacity: 0.85, whiteSpace: "pre-wrap", lineHeight: 1.4, marginTop: SP.sm }}>
                {memory.text}
                {memory.updated && (
                  <div style={{ opacity: 0.6, marginTop: SP.xs }}>
                    {T.updated} {daysAgo(T, memory.updated)}
                  </div>
                )}
              </div>
            </PanelSectionRow>
          )}
        </>
      )}
    </PanelSection>
  );
}

type CoreStatus = { status: string; running: boolean; log: string; tail: string[] };
const coreStatus = callable<[], CoreStatus>("core_status");
const restartCore = callable<[], boolean>("restart_core");

/** While the panel can't reach the core: what the plugin backend knows about it. */
function CoreProblem() {
  const T = useT();
  const [st, setSt] = useState<CoreStatus | null>(null);
  useEffect(() => {
    let alive = true;
    const poll = () => coreStatus().then((v) => alive && setSt(v)).catch(() => alive && setSt(null));
    poll();
    const t = setInterval(poll, 3000);
    return () => {
      alive = false;
      clearInterval(t);
    };
  }, []);
  // Backend unreachable (plugin installed without it) or core simply booting.
  if (!st || st.status === "starting" || (st.running && st.tail.length === 0)) return null;
  const external = st.status === "external";
  return (
    <>
      <PanelSectionRow>
        <div style={{ fontSize: "12px", opacity: 0.8, wordBreak: "break-word" }}>
          {external ? T.portBusy : st.running ? T.coreStarting : T.coreStopped(st.status, st.log)}
        </div>
      </PanelSectionRow>
      {!external && !st.running && st.tail.length > 0 && (
        <PanelSectionRow>
          <div style={{ fontSize: "11px", opacity: 0.6, fontFamily: "monospace", wordBreak: "break-all" }}>
            {st.tail.map((l, i) => (
              <div key={i}>{l}</div>
            ))}
          </div>
        </PanelSectionRow>
      )}
      {!external && (
        <PanelSectionRow>
          <ButtonItem layout="below" onClick={() => restartCore()}>
            {T.restartCore}
          </ButtonItem>
        </PanelSectionRow>
      )}
    </>
  );
}

interface StatusTone {
  color: string;
  pulse: boolean;
}

function statusTone(snap: Snapshot): StatusTone {
  if (!snap.connected || (snap.key && !snap.key.set)) return { color: "#ff5b6b", pulse: false };
  switch (snap.state) {
    case "idle":
      return { color: "#4cd964", pulse: false };
    case "listening":
      return { color: "#4aa8ff", pulse: true };
    case "thinking":
    case "looking":
      return { color: "#ffb340", pulse: true };
    case "speaking":
      return { color: "#b07cff", pulse: true };
    case "connecting":
      return { color: "#8a8f98", pulse: true };
    case "error":
      return { color: "#ff5b6b", pulse: false };
  }
}

function statusText(T: Strings, snap: Snapshot): string {
  if (!snap.connected) return T.coreDown;
  if (snap.key && !snap.key.set) return T.needKey;
  return T.status[snap.state];
}

function statusHint(T: Strings, snap: Snapshot, button: PttButton): string {
  if (!snap.connected || (snap.key && !snap.key.set) || snap.state !== "idle") return "";
  if (snap.mode === "ptt") return T.holdButton(button);
  if (snap.mode === "wake") return T.sayName;
  return "";
}

/**
 * Gemini API key: a setup form when there is none, a compact "change / forget" row otherwise.
 * The key goes to the core, which checks it with Google before saving; it never comes back.
 */
function KeySection({ s, status, pairing }: { s: DixieStore; status: KeyStatus; pairing: PairingStatus | null }) {
  const T = useT();
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");
  const showForm = !status.set || editing;

  // Accepted: close the form and drop the draft.
  useEffect(() => {
    if (status.set && !status.checking && !status.error) {
      setEditing(false);
      setDraft("");
    }
  }, [status.set, status.hint, status.checking, status.error]);

  const forget = () =>
    showModal(
      <ConfirmModal
        strTitle={T.forgetKeyTitle}
        strDescription={T.forgetKeyDesc}
        strOKButtonText={T.forget}
        strCancelButtonText={T.cancel}
        bDestructiveWarning
        onOK={() => s.clearApiKey()}
      />,
    );

  return (
    <PanelSection title={T.key}>
      {!status.set && (
        <PanelSectionRow>
          <div style={{ fontSize: "12px", opacity: 0.8, lineHeight: 1.4 }}>
            {T.keyIntro}
          </div>
        </PanelSectionRow>
      )}
      {status.set && !editing && (
        <PanelSectionRow>
          <div style={{ fontSize: "13px", opacity: 0.8 }}>{T.keyWorks(status.hint ?? "")}</div>
        </PanelSectionRow>
      )}
      {showForm && pairing && <PairingView s={s} pairing={pairing} />}
      {showForm && !pairing && (
        <>
          <PanelSectionRow>
            <ButtonItem layout="below" onClick={() => s.startPairing()}>
              {T.fromPhone}
            </ButtonItem>
          </PanelSectionRow>
          <PanelSectionRow>
            <div style={{ fontSize: "12px", opacity: 0.6, textAlign: "center" }}>{T.orHere}</div>
          </PanelSectionRow>
          <PanelSectionRow>
            <ButtonItem layout="below" onClick={() => Navigation.NavigateToExternalWeb(AI_STUDIO_URL)}>
              {T.getKey}
            </ButtonItem>
          </PanelSectionRow>
          <PanelSectionRow>
            <TextField
              label={T.pasteKey}
              description={T.pasteKeyDesc}
              bIsPassword
              bShowClearAction
              value={draft}
              disabled={status.checking}
              onChange={(e) => setDraft(e.target.value)}
            />
          </PanelSectionRow>
          <PanelSectionRow>
            <ButtonItem layout="below" disabled={status.checking || draft.trim() === ""} onClick={() => s.setApiKey(draft)}>
              {status.checking ? T.checking : T.save}
            </ButtonItem>
          </PanelSectionRow>
        </>
      )}
      {status.error && (
        <PanelSectionRow>
          <div style={{ color: "#ff8b97", fontSize: "12px", wordBreak: "break-word" }}>⚠ {status.error}</div>
        </PanelSectionRow>
      )}
      {status.set && !editing && (
        <PanelSectionRow>
          <Focusable
            flow-children="horizontal"
            style={{ display: "flex", flexDirection: "row", gap: SP.sm, width: "100%", marginTop: SP.md }}
          >
            <DialogButton style={{ flex: 1, minWidth: 0 }} onClick={() => setEditing(true)}>
              {T.changeKey}
            </DialogButton>
            <DialogButton style={{ flex: 1, minWidth: 0 }} onClick={forget}>
              {T.forgetKey}
            </DialogButton>
          </Focusable>
        </PanelSectionRow>
      )}
      {status.set && editing && (
        <PanelSectionRow>
          <ButtonItem
            layout="below"
            onClick={() => {
              setEditing(false);
              if (pairing) s.stopPairing();
            }}
          >
            {T.cancel}
          </ButtonItem>
        </PanelSectionRow>
      )}
    </PanelSection>
  );
}

/** QR code with a one-time LAN link: the phone opens a form and sends the key to the core. */
function PairingView({ s, pairing }: { s: DixieStore; pairing: PairingStatus }) {
  const T = useT();
  return (
    <>
      {pairing.starting && (
        <PanelSectionRow>
          <div style={{ fontSize: "13px", opacity: 0.8 }}>{T.pairingStarting}</div>
        </PanelSectionRow>
      )}
      {pairing.qrSvg && (
        <PanelSectionRow>
          <div style={{ display: "flex", justifyContent: "center" }}>
            <img
              src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(pairing.qrSvg)}`}
              style={{ width: 180, height: 180, background: "#fff", borderRadius: "8px" }}
            />
          </div>
        </PanelSectionRow>
      )}
      {pairing.url && (
        <PanelSectionRow>
          <div style={{ fontSize: "12px", opacity: 0.8, lineHeight: 1.4 }}>
            {T.pairingHelp}
            <div style={{ opacity: 0.6, marginTop: "4px", wordBreak: "break-all" }}>{pairing.url}</div>
          </div>
        </PanelSectionRow>
      )}
      {pairing.url && (
        <PanelSectionRow>
          <div style={{ fontSize: "12px", opacity: 0.6, lineHeight: 1.4 }}>
            {T.pairingTrouble}
          </div>
        </PanelSectionRow>
      )}
      {pairing.error && (
        <PanelSectionRow>
          <div style={{ color: "#ff8b97", fontSize: "12px", wordBreak: "break-word" }}>⚠ {pairing.error}</div>
        </PanelSectionRow>
      )}
      <PanelSectionRow>
        <ButtonItem layout="below" onClick={() => s.stopPairing()}>
          {pairing.error ? T.back : T.cancel}
        </ButtonItem>
      </PanelSectionRow>
    </>
  );
}

function DixieIcon() {
  return (
    <svg viewBox="0 0 24 24" width="1em" height="1em" fill="currentColor">
      <rect x="3" y="6" width="18" height="15" rx="7" />
      <circle cx="9" cy="13" r="1.8" fill="#1d2333" />
      <circle cx="15" cy="13" r="1.8" fill="#1d2333" />
      <rect x="11.2" y="1" width="1.6" height="5" rx="0.8" />
    </svg>
  );
}

export default definePlugin(() => {
  store = new DixieStore(settings.mode, settings.button, settings.spoilers, settings.language);
  store.overlay = { enabled: settings.overlay, corner: settings.corner };
  store.desiredVoice = settings.voice;
  store.desiredPersonality = settings.personality;
  store.desiredAvatar = settings.avatar;
  store.uiLanguage = steamLang();
  const s = store;
  s.send({ type: "log", message: "plugin loaded" });

  return {
    name: "Dixie",
    titleView: <div className={staticClasses.Title}>{strings(steamLang()).name}</div>,
    content: <Content s={s} />,
    icon: <DixieIcon />,
    onDismount() {
      s.dispose();
      store = null;
    },
  };
});
