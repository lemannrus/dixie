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

export type UiEvent =
  | { type: "hello"; mode: "auto" | "ptt"; model: string }
  | { type: "state"; state: AvatarState }
  | { type: "level"; value: number }
  | { type: "transcript"; role: Role; text: string }
  | { type: "turn_end" }
  | { type: "screenshot"; data: string }
  | { type: "error"; message: string };

export type UiCommand =
  | { type: "ptt"; down: boolean }
  | { type: "text"; text: string }
  | { type: "screenshot" };
