// Mirrors core/src/protocol.rs

export type AvatarState =
  | "connecting"
  | "idle"
  | "listening"
  | "thinking"
  | "looking"
  | "speaking"
  | "error";

export type Role = "user" | "dixie";

export type TalkMode = "auto" | "ptt" | "wake";

export type Spoilers = "hints" | "direct";

export type Language = "auto" | "ru" | "uk" | "en" | "de" | "es" | "fr" | "pl";

export type Corner = "top-left" | "top-right" | "bottom-left" | "bottom-right";

export type UiEvent =
  | { type: "hello"; mode: TalkMode; model: string; game: string | null; spoilers: Spoilers; language: Language }
  | { type: "mode"; mode: TalkMode }
  | { type: "game"; name: string | null }
  | { type: "spoilers"; level: Spoilers }
  | { type: "language"; language: Language }
  | { type: "state"; state: AvatarState }
  | { type: "level"; value: number }
  | { type: "transcript"; role: Role; text: string }
  | { type: "turn_end" }
  | { type: "screenshot"; data: string }
  | { type: "error"; message: string };

export type UiCommand =
  | { type: "ptt"; down: boolean }
  | { type: "text"; text: string }
  | { type: "screenshot" }
  | { type: "set_mode"; mode: TalkMode }
  | { type: "set_ptt_button"; button: "L4" | "R4" | "L5" | "R5" }
  | { type: "set_spoilers"; level: Spoilers }
  | { type: "set_language"; language: Language }
  | { type: "set_overlay"; enabled: boolean; corner: Corner }
  | { type: "log"; message: string };
