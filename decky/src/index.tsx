import {
  ButtonItem,
  ConfirmModal,
  DropdownItem,
  Navigation,
  PanelSection,
  PanelSectionRow,
  TextField,
  ToggleField,
  showModal,
  staticClasses,
} from "@decky/ui";
import { callable, definePlugin } from "@decky/api";
import { useEffect, useRef, useState } from "react";
import { Avatar } from "./shared/avatar";
import type { AvatarState, Corner, Language, Spoilers, TalkMode } from "./shared/protocol";
import { DixieStore, GameStats, KeyStatus, MemoryStatus, PairingStatus, Snapshot } from "./store";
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

/** Gemini Live prebuilt voices, female first (Dixie is a she). "" = model default. */
const VOICES: { data: string; label: string }[] = [
  { data: "", label: "По умолчанию" },
  ...(
    [
      ["Zephyr", "яркий"],
      ["Kore", "уверенный"],
      ["Leda", "юный"],
      ["Aoede", "лёгкий"],
      ["Callirrhoe", "спокойный"],
      ["Autonoe", "звонкий"],
      ["Despina", "плавный"],
      ["Erinome", "чёткий"],
      ["Laomedeia", "бодрый"],
      ["Achernar", "мягкий"],
      ["Gacrux", "зрелый"],
      ["Pulcherrima", "напористый"],
      ["Vindemiatrix", "нежный"],
      ["Sulafat", "тёплый"],
    ] as const
  ).map(([data, mood]) => ({ data, label: `♀ ${data} · ${mood}` })),
  ...(
    [
      ["Puck", "бодрый"],
      ["Charon", "деловой"],
      ["Fenrir", "азартный"],
      ["Orus", "уверенный"],
      ["Enceladus", "с придыханием"],
      ["Iapetus", "чёткий"],
      ["Umbriel", "спокойный"],
      ["Algieba", "плавный"],
      ["Algenib", "хрипловатый"],
      ["Rasalgethi", "рассказчик"],
      ["Alnilam", "твёрдый"],
      ["Schedar", "ровный"],
      ["Achird", "дружелюбный"],
      ["Zubenelgenubi", "небрежный"],
      ["Sadachbia", "живой"],
      ["Sadaltager", "знающий"],
    ] as const
  ).map(([data, mood]) => ({ data, label: `♂ ${data} · ${mood}` })),
];

const settings = {
  get voice(): string {
    const v = localStorage.getItem("dixie.voice") ?? "";
    return VOICES.some((x) => x.data === v) ? v : "";
  },
  set voice(v: string) {
    localStorage.setItem("dixie.voice", v);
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

const AI_STUDIO_URL = "https://aistudio.google.com/apikey";
const AVATAR_PX = 96;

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
      style={{ width: AVATAR_PX, height: AVATAR_PX, flexShrink: 0, display: "block", borderRadius: "10px" }}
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
  // Unknown (old core / not connected yet) counts as "has a key": don't nag.
  const hasKey = snap.key?.set ?? true;

  return (
    <>
      <PanelSection>
        <PanelSectionRow>
          <div style={{ display: "flex", alignItems: "center", gap: "12px" }}>
            <AvatarView s={s} state={snap.state} />
            <div style={{ display: "flex", flexDirection: "column", gap: "4px", minWidth: 0 }}>
              <div style={{ fontSize: "15px" }}>{statusText(snap, button)}</div>
              {snap.connected && hasKey && (
                <div style={{ fontSize: "12px", opacity: 0.6, wordBreak: "break-word" }}>
                  {snap.game ? `🎮 ${snap.game}` : "игра не найдена"}
                  {snap.game && statsText(snap.stats)}
                </div>
              )}
            </div>
          </div>
        </PanelSectionRow>
        {!snap.connected && <CoreProblem />}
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

      {snap.connected && snap.key && !snap.key.set && <KeySection s={s} status={snap.key} pairing={snap.pairing} />}

      <PanelSection title="Управление">
        <PanelSectionRow>
          <ButtonItem layout="below" disabled={!snap.connected || !hasKey} onClick={() => s.send({ type: "screenshot" })}>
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
          <DropdownItem
            label="Голос"
            description="Сменится после текущего ответа, Дикси скажет фразу новым голосом"
            rgOptions={VOICES}
            selectedOption={snap.voice ?? settings.voice}
            disabled={!snap.connected}
            onChange={(o) => {
              const voice = o.data as string;
              settings.voice = voice;
              s.setVoice(voice);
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

      {snap.connected && hasKey && snap.memory && <MemorySection s={s} memory={snap.memory} />}

      {snap.connected && snap.key?.set && <KeySection s={s} status={snap.key} pairing={snap.pairing} />}
    </>
  );
}

function statsText(stats: GameStats | null): string {
  if (!stats) return "";
  const parts: string[] = [];
  if (stats.playtimeMin) {
    parts.push(stats.playtimeMin < 60 ? `${stats.playtimeMin} мин` : `${Math.round(stats.playtimeMin / 60)} ч`);
  }
  if (stats.achievements) parts.push(`🏆 ${stats.achievements.unlocked}/${stats.achievements.total}`);
  return parts.length ? ` · ${parts.join(" · ")}` : "";
}

function daysAgo(unix: number): string {
  const days = Math.floor((Date.now() / 1000 - unix) / 86400);
  return days <= 0 ? "сегодня" : days === 1 ? "вчера" : `${days} дн. назад`;
}

/** Notes Dixie keeps between sessions, per game: on/off, what she remembers, forget. */
function MemorySection({ s, memory }: { s: DixieStore; memory: MemoryStatus }) {
  const [open, setOpen] = useState(false);
  const about = memory.game ? `про «${memory.game}»` : "вне игр";
  const forget = () =>
    showModal(
      <ConfirmModal
        strTitle="Забыть заметки?"
        strDescription={`Дикси забудет всё, что помнит ${about}.`}
        strOKButtonText="Забыть"
        strCancelButtonText="Отмена"
        bDestructiveWarning
        onOK={() => s.forgetMemory()}
      />,
    );
  return (
    <PanelSection title="Память">
      <PanelSectionRow>
        <ToggleField
          label="Помнить разговоры"
          description="Заметки по каждой игре: где ты, на чём застрял, какие подсказки уже были"
          checked={memory.enabled}
          onChange={(on) => s.setMemory(on)}
        />
      </PanelSectionRow>
      {memory.enabled && !memory.text && (
        <PanelSectionRow>
          <div style={{ fontSize: "12px", opacity: 0.6 }}>
            Пока пусто {about}. Заметки появятся через пару минут после разговора.
          </div>
        </PanelSectionRow>
      )}
      {memory.enabled && memory.text && (
        <>
          <PanelSectionRow>
            <ButtonItem layout="below" onClick={() => setOpen(!open)}>
              {open ? "Скрыть заметки" : `🧠 Что Дикси помнит ${about}`}
            </ButtonItem>
          </PanelSectionRow>
          {open && (
            <PanelSectionRow>
              <div style={{ fontSize: "12px", opacity: 0.85, whiteSpace: "pre-wrap", lineHeight: 1.4 }}>
                {memory.text}
                {memory.updated && (
                  <div style={{ opacity: 0.6, marginTop: "4px" }}>обновлено {daysAgo(memory.updated)}</div>
                )}
              </div>
            </PanelSectionRow>
          )}
          <PanelSectionRow>
            <ButtonItem layout="below" onClick={forget}>
              Забыть {about}
            </ButtonItem>
          </PanelSectionRow>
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
          {external
            ? "Порт 7777 занят другим ядром Дикси (старый сервис?). Останови его: systemctl --user disable --now dixie"
            : st.running
              ? "Ядро запущено, подключаюсь…"
              : `Ядро остановилось (${st.status}). Лог: ${st.log}`}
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
            Перезапустить ядро
          </ButtonItem>
        </PanelSectionRow>
      )}
    </>
  );
}

function statusText(snap: Snapshot, button: PttButton): string {
  if (!snap.connected) return "ядро Дикси не запущено";
  if (snap.key && !snap.key.set) return "нужен ключ Gemini";
  let text = STATUS[snap.state];
  if (snap.state === "idle" && snap.mode === "ptt") text += ` · держи ${button}`;
  if (snap.state === "idle" && snap.mode === "wake") text += " · скажи «Дикси»";
  return text;
}

/**
 * Gemini API key: a setup form when there is none, a compact "change / forget" row otherwise.
 * The key goes to the core, which checks it with Google before saving; it never comes back.
 */
function KeySection({ s, status, pairing }: { s: DixieStore; status: KeyStatus; pairing: PairingStatus | null }) {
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
        strTitle="Забыть ключ Gemini?"
        strDescription="Дикси замолчит, пока не введёшь ключ снова."
        strOKButtonText="Забыть"
        strCancelButtonText="Отмена"
        bDestructiveWarning
        onOK={() => s.clearApiKey()}
      />,
    );

  return (
    <PanelSection title="Ключ Gemini">
      {!status.set && (
        <PanelSectionRow>
          <div style={{ fontSize: "12px", opacity: 0.8, lineHeight: 1.4 }}>
            Дикси говорит через Google Gemini. Нужен свой ключ: бесплатный, создаётся за минуту в Google AI
            Studio под твоим Google-аккаунтом.
          </div>
        </PanelSectionRow>
      )}
      {status.set && !editing && (
        <PanelSectionRow>
          <div style={{ fontSize: "13px", opacity: 0.8 }}>✓ ключ {status.hint} работает</div>
        </PanelSectionRow>
      )}
      {showForm && pairing && <PairingView s={s} pairing={pairing} />}
      {showForm && !pairing && (
        <>
          <PanelSectionRow>
            <ButtonItem layout="below" onClick={() => s.startPairing()}>
              📱 Ввести с телефона
            </ButtonItem>
          </PanelSectionRow>
          <PanelSectionRow>
            <div style={{ fontSize: "12px", opacity: 0.6, textAlign: "center" }}>или здесь, на Deck</div>
          </PanelSectionRow>
          <PanelSectionRow>
            <ButtonItem layout="below" onClick={() => Navigation.NavigateToExternalWeb(AI_STUDIO_URL)}>
              Получить ключ: aistudio.google.com
            </ButtonItem>
          </PanelSectionRow>
          <PanelSectionRow>
            <TextField
              label="Вставь ключ"
              description="Из Google AI Studio: AIza… или AQ.…"
              bIsPassword
              bShowClearAction
              value={draft}
              disabled={status.checking}
              onChange={(e) => setDraft(e.target.value)}
            />
          </PanelSectionRow>
          <PanelSectionRow>
            <ButtonItem layout="below" disabled={status.checking || draft.trim() === ""} onClick={() => s.setApiKey(draft)}>
              {status.checking ? "Проверяю…" : "Сохранить"}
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
          <ButtonItem layout="below" onClick={() => setEditing(true)}>
            Сменить ключ
          </ButtonItem>
        </PanelSectionRow>
      )}
      {status.set && (
        <PanelSectionRow>
          <ButtonItem
            layout="below"
            onClick={
              editing
                ? () => {
                    setEditing(false);
                    if (pairing) s.stopPairing();
                  }
                : forget
            }
          >
            {editing ? "Отмена" : "Забыть ключ"}
          </ButtonItem>
        </PanelSectionRow>
      )}
    </PanelSection>
  );
}

/** QR code with a one-time LAN link: the phone opens a form and sends the key to the core. */
function PairingView({ s, pairing }: { s: DixieStore; pairing: PairingStatus }) {
  return (
    <>
      {pairing.starting && (
        <PanelSectionRow>
          <div style={{ fontSize: "13px", opacity: 0.8 }}>Готовлю ссылку…</div>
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
            Наведи камеру телефона на код, открой ссылку, вставь ключ и нажми «Отправить на Deck». Телефон должен
            быть в той же Wi-Fi сети. Ссылка работает 10 минут.
            <div style={{ opacity: 0.6, marginTop: "4px", wordBreak: "break-all" }}>{pairing.url}</div>
          </div>
        </PanelSectionRow>
      )}
      {pairing.url && (
        <PanelSectionRow>
          <div style={{ fontSize: "12px", opacity: 0.6, lineHeight: 1.4 }}>
            Не открывается? Включи на телефоне Wi-Fi (не мобильный интернет) и выключи VPN. В гостевых и
            публичных сетях устройства не видят друг друга: тогда нажми «Отмена» и введи ключ на Deck.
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
          {pairing.error ? "Назад" : "Отмена"}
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
