import {
  ButtonItem,
  DropdownItem,
  PanelSection,
  PanelSectionRow,
  ToggleField,
  staticClasses,
} from "@decky/ui";
import { definePlugin } from "@decky/api";
import { useEffect, useRef, useState } from "react";
import { Avatar } from "./shared/avatar";
import type { AvatarState, Corner, Language, Spoilers, TalkMode } from "./shared/protocol";
import { DixieStore, Snapshot } from "./store";
import { PTT_BUTTONS, PttButton } from "./buttons";

const STATUS: Record<AvatarState, string> = {
  connecting: "подключаюсь…",
  idle: "на связи",
  listening: "слушаю",
  thinking: "думаю…",
  looking: "смотрю на экран…",
  speaking: "говорю",
  error: "ошибка",
};

const MODES: { data: TalkMode; label: string }[] = [
  { data: "ptt", label: "Кнопкой" },
  { data: "wake", label: "Голосом: «Дикси»" },
  { data: "auto", label: "Слушает всегда" },
];

const CORNERS: { data: Corner; label: string }[] = [
  { data: "top-right", label: "Справа сверху" },
  { data: "top-left", label: "Слева сверху" },
  { data: "bottom-right", label: "Справа снизу" },
  { data: "bottom-left", label: "Слева снизу" },
];

const LANGUAGES: { data: Language; label: string }[] = [
  { data: "auto", label: "Как я говорю" },
  { data: "ru", label: "Русский" },
  { data: "uk", label: "Українська" },
  { data: "en", label: "English" },
  { data: "de", label: "Deutsch" },
  { data: "es", label: "Español" },
  { data: "fr", label: "Français" },
  { data: "pl", label: "Polski" },
];

const settings = {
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
    return c && CORNERS.some((x) => x.data === c) ? c : "top-right";
  },
  set corner(v: Corner) {
    localStorage.setItem("dixie.corner", v);
  },
  get mode(): TalkMode {
    const m = localStorage.getItem("dixie.mode") as TalkMode | null;
    return m && MODES.some((x) => x.data === m) ? m : "ptt";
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

/** Portrait layers are served by the core (ui/public/avatar). */
const AVATAR_ASSETS = "http://127.0.0.1:7777/avatar/";

function AvatarView({ s, state }: { s: DixieStore; state: AvatarState }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const avatarRef = useRef<Avatar | null>(null);

  useEffect(() => {
    if (!canvasRef.current) return;
    const avatar = new Avatar(canvasRef.current, AVATAR_ASSETS);
    avatarRef.current = avatar;
    s.onLevel = (v) => avatar.setLevel(v);
    return () => {
      s.onLevel = null;
      avatar.destroy();
      avatarRef.current = null;
    };
  }, [s]);

  useEffect(() => avatarRef.current?.setState(state), [state]);

  return (
    <canvas
      ref={canvasRef}
      style={{ width: "100%", aspectRatio: "1", display: "block", borderRadius: "10px" }}
    />
  );
}

function Content({ s }: { s: DixieStore }) {
  const snap = useSnapshot(s);
  const [button, setButton] = useState(settings.button);
  const [overlay, setOverlay] = useState({ enabled: settings.overlay, corner: settings.corner });
  const applyOverlay = (enabled: boolean, corner: Corner) => {
    settings.overlay = enabled;
    settings.corner = corner;
    setOverlay({ enabled, corner });
    s.setOverlay(enabled, corner);
  };
  const ptt = snap.mode === "ptt";

  return (
    <>
      <PanelSection>
        <PanelSectionRow>
          <AvatarView s={s} state={snap.state} />
        </PanelSectionRow>
        <PanelSectionRow>
          <div style={{ textAlign: "center", opacity: 0.8 }}>
            {snap.connected ? STATUS[snap.state] : "ядро Дикси не запущено"}
            {snap.connected && ptt && snap.state === "idle" ? ` · держи ${button}` : ""}
            {snap.connected && snap.mode === "wake" && snap.state === "idle" ? " · скажи «Дикси»" : ""}
          </div>
        </PanelSectionRow>
        {snap.connected && (
          <PanelSectionRow>
            <div style={{ textAlign: "center", fontSize: "12px", opacity: 0.6 }}>
              {snap.game ? `🎮 ${snap.game}` : "игра не найдена"}
            </div>
          </PanelSectionRow>
        )}
        {snap.error && (
          <PanelSectionRow>
            <div style={{ color: "#ff8b97", fontSize: "12px", wordBreak: "break-word" }}>⚠ {snap.error}</div>
          </PanelSectionRow>
        )}
        {snap.lines.length > 0 && (
          <PanelSectionRow>
            <div style={{ display: "flex", flexDirection: "column", gap: "4px", fontSize: "13px" }}>
              {snap.lines.map((l, i) => (
                <div
                  key={i}
                  style={{
                    alignSelf: l.role === "user" ? "flex-end" : "flex-start",
                    background: l.role === "user" ? "#2a3350" : "#1f3a4d",
                    padding: "4px 8px",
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
        {snap.screenshot && (
          <PanelSectionRow>
            <img
              src={`data:image/jpeg;base64,${snap.screenshot}`}
              style={{ width: "100%", borderRadius: "6px", border: "2px solid #b07cff" }}
            />
          </PanelSectionRow>
        )}
      </PanelSection>

      <PanelSection title="Управление">
        <PanelSectionRow>
          <ButtonItem layout="below" disabled={!snap.connected} onClick={() => s.send({ type: "screenshot" })}>
            📸 Показать экран
          </ButtonItem>
        </PanelSectionRow>
        <PanelSectionRow>
          <DropdownItem
            label="Как звать Дикси"
            description={
              snap.mode === "wake"
                ? "Скажи «Дикси, …». Микрофон открыт всегда, около 2% CPU"
                : snap.mode === "auto"
                  ? "Дикси слышит всё, включая звук игры"
                  : `Держи ${button}, пока говоришь`
            }
            rgOptions={MODES}
            selectedOption={snap.mode ?? settings.mode}
            disabled={!snap.connected}
            onChange={(o) => {
              const mode = o.data as TalkMode;
              settings.mode = mode;
              s.setMode(mode);
            }}
          />
        </PanelSectionRow>
        <PanelSectionRow>
          <ToggleField
            label="Окно поверх игры"
            description="Дикси в углу экрана, пока слушает или говорит"
            checked={overlay.enabled}
            disabled={!snap.connected}
            onChange={(on) => applyOverlay(on, overlay.corner)}
          />
        </PanelSectionRow>
        {overlay.enabled && (
          <PanelSectionRow>
            <DropdownItem
              label="Угол"
              rgOptions={CORNERS}
              selectedOption={overlay.corner}
              disabled={!snap.connected}
              onChange={(o) => applyOverlay(true, o.data as Corner)}
            />
          </PanelSectionRow>
        )}
        <PanelSectionRow>
          <DropdownItem
            label="Язык ответов"
            description="Сменится после текущего ответа"
            rgOptions={LANGUAGES}
            selectedOption={snap.language ?? settings.language}
            disabled={!snap.connected}
            onChange={(o) => {
              const language = o.data as Language;
              settings.language = language;
              s.setLanguage(language);
            }}
          />
        </PanelSectionRow>
        <PanelSectionRow>
          <ToggleField
            label="Без спойлеров"
            description={
              snap.spoilers === "direct" ? "Дикси сразу говорит решение" : "Сначала намёк, решение — если попросишь"
            }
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
              label="Кнопка"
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
  const s = store;
  s.send({ type: "log", message: "plugin loaded" });

  return {
    name: "Dixie",
    titleView: <div className={staticClasses.Title}>Дикси</div>,
    content: <Content s={s} />,
    icon: <DixieIcon />,
    onDismount() {
      s.dispose();
      store = null;
    },
  };
});
