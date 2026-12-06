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

export type TalkMode = "auto" | "ptt";

export type UiEvent =
  | { type: "hello"; mode: TalkMode; model: string }
  | { type: "mode"; mode: TalkMode }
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
  | { type: "log"; message: string };
