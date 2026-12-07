import "./style.css";
import { Avatar } from "./avatar";
import { Connection } from "./connection";
import type { AvatarState, Role, TalkMode, UiEvent } from "./protocol";

const $ = <T extends HTMLElement | SVGElement>(id: string) => document.getElementById(id) as unknown as T;

const avatar = new Avatar($<HTMLCanvasElement>("avatar"));
const statusEl = $<HTMLDivElement>("status");
const transcriptEl = $<HTMLElement>("transcript");
const shotEl = $<HTMLImageElement>("shot");
const pttBtn = $<HTMLButtonElement>("ptt");
const hintEl = $<HTMLDivElement>("hint");
const form = $<HTMLFormElement>("text-form");
const input = $<HTMLInputElement>("text");
const shotBtn = $<HTMLButtonElement>("shot-btn");

const STATUS: Record<AvatarState, string> = {
  connecting: "подключаюсь…",
  idle: "на связи",
  listening: "слушаю",
  thinking: "думаю…",
  looking: "смотрю на экран…",
  speaking: "говорю",
  error: "ошибка",
};

const MAX_LINES = 30;
let currentLine: { role: Role; el: HTMLParagraphElement } | null = null;

function appendTranscript(role: Role, text: string): void {
  if (!currentLine || currentLine.role !== role) {
    const p = document.createElement("p");
    p.className = `line ${role}`;
    transcriptEl.appendChild(p);
    currentLine = { role, el: p };
    while (transcriptEl.childElementCount > MAX_LINES) transcriptEl.firstElementChild?.remove();
  }
  currentLine.el.textContent = (currentLine.el.textContent ?? "") + text;
  transcriptEl.scrollTop = transcriptEl.scrollHeight;
}

function systemLine(text: string): void {
  currentLine = null;
  const p = document.createElement("p");
  p.className = "line system";
  p.textContent = text;
  transcriptEl.appendChild(p);
  transcriptEl.scrollTop = transcriptEl.scrollHeight;
}

let model = "";

function showGame(game: string | null): void {
  document.title = game ? `Дикси · 🎮 ${game}` : `Дикси · ${model}`;
}

function showMode(mode: TalkMode): void {
  pttBtn.hidden = mode !== "ptt";
  hintEl.hidden = mode === "ptt";
  hintEl.textContent = mode === "wake" ? "Скажи «Дикси», и я слушаю" : "Просто говори — я слушаю";
}

function onEvent(ev: UiEvent): void {
  switch (ev.type) {
    case "hello":
      model = ev.model;
      showGame(ev.game);
      showMode(ev.mode);
      break;
    case "game":
      showGame(ev.name);
      break;
    case "spoilers":
    case "language":
      break;
    case "mode":
      showMode(ev.mode);
      break;
    case "state":
      avatar.setState(ev.state);
      statusEl.textContent = STATUS[ev.state];
      statusEl.dataset.state = ev.state;
      break;
    case "level":
      avatar.setLevel(ev.value);
      break;
    case "transcript":
      appendTranscript(ev.role, ev.text);
      break;
    case "turn_end":
      currentLine = null;
      break;
    case "screenshot":
      shotEl.src = `data:image/jpeg;base64,${ev.data}`;
      shotEl.hidden = false;
      avatar.flashScreenshot();
      break;
    case "error":
      systemLine(`⚠ ${ev.message}`);
      break;
    case "api_key":
      if (ev.error) systemLine(`⚠ ${ev.error}`);
      if (!ev.set) {
        statusEl.textContent = "нужен ключ Gemini";
        systemLine("Нет ключа Gemini: введи его в панели Decky или впиши GEMINI_API_KEY в .env и перезапусти ядро");
      }
      break;
  }
}

const wsUrl = `${location.protocol === "https:" ? "wss" : "ws"}://${location.host}/ws`;
const conn = new Connection(wsUrl, onEvent, (up) => {
  if (!up) {
    avatar.setState("connecting");
    statusEl.textContent = "нет связи с ядром…";
  }
});

// Push-to-talk: button (mouse/touch) + Space.
let pttHeld = false;
const ptt = (down: boolean) => {
  if (pttHeld === down) return;
  pttHeld = down;
  pttBtn.classList.toggle("active", down);
  conn.send({ type: "ptt", down });
};
pttBtn.addEventListener("pointerdown", (e) => {
  pttBtn.setPointerCapture(e.pointerId);
  ptt(true);
});
for (const ev of ["pointerup", "pointercancel", "lostpointercapture"] as const) {
  pttBtn.addEventListener(ev, () => ptt(false));
}
window.addEventListener("keydown", (e) => {
  if (e.code === "Space" && document.activeElement !== input && !pttBtn.hidden) {
    e.preventDefault();
    ptt(true);
  }
});
window.addEventListener("keyup", (e) => {
  if (e.code === "Space") ptt(false);
});
window.addEventListener("blur", () => ptt(false));

form.addEventListener("submit", (e) => {
  e.preventDefault();
  const text = input.value.trim();
  if (!text) return;
  conn.send({ type: "text", text });
  input.value = "";
});

shotBtn.addEventListener("click", () => conn.send({ type: "screenshot" }));
shotEl.addEventListener("click", () => shotEl.classList.toggle("big"));
