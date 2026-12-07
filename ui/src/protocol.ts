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

export type Personality = "avatar" | "friendly" | "sarcastic" | "tactical" | "cozy";

export type Corner = "top-left" | "top-right" | "bottom-left" | "bottom-right";

/** An avatar pack as the core describes it (core/src/avatars.rs, docs/avatars.md). */
export interface AvatarSpec {
  id: string;
  name: string;
  author: string;
  /** Path prefix of the layer files on the core's server, ends with "/". */
  base_url: string;
  layers: {
    base: string;
    mouth_half?: string;
    mouth_open?: string;
    eyes_closed?: string;
    glow?: string;
  };
  /** Glowing eye centres in layer pixels (640×640). */
  eyes: [number, number][];
  max_open: number;
  /** Per-state colour overrides ("#rrggbb"). */
  tint: Partial<Record<AvatarState, string>>;
}

export interface AvatarEntry {
  id: string;
  name: string;
  author: string;
  url?: string;
}

export type UiEvent =
  | {
      type: "hello";
      mode: TalkMode;
      model: string;
      game: string | null;
      spoilers: Spoilers;
      language: Language;
      /** Null = model default. Older cores omit it. */
      voice?: string | null;
      personality?: Personality;
    }
  | { type: "mode"; mode: TalkMode }
  | { type: "game"; name: string | null }
  | { type: "spoilers"; level: Spoilers }
  | { type: "language"; language: Language }
  | { type: "voice"; voice: string | null }
  | { type: "personality"; personality: Personality }
  | { type: "state"; state: AvatarState }
  | { type: "level"; value: number }
  | { type: "transcript"; role: Role; text: string }
  | { type: "turn_end" }
  | { type: "screenshot"; data: string }
  | { type: "error"; message: string }
  | { type: "api_key"; set: boolean; hint: string | null; error: string | null }
  | { type: "avatar"; current: AvatarSpec | null; list: AvatarEntry[] }
  | { type: "pairing"; url: string | null; qr_svg: string | null; error: string | null }
  | { type: "memory"; enabled: boolean; game: string | null; text: string | null; updated: number | null };

export type UiCommand =
  | { type: "ptt"; down: boolean }
  | { type: "text"; text: string }
  | { type: "screenshot" }
  | { type: "set_mode"; mode: TalkMode }
  | { type: "set_ptt_button"; button: "L4" | "R4" | "L5" | "R5" }
  | { type: "set_spoilers"; level: Spoilers }
  | { type: "set_language"; language: Language }
  | { type: "set_voice"; voice: string; quiet?: boolean }
  | { type: "set_personality"; personality: Personality }
  | { type: "set_overlay"; enabled: boolean; corner: Corner }
  | { type: "set_avatar"; id: string }
  | { type: "set_api_key"; key: string }
  | { type: "clear_api_key" }
  | {
      type: "game_info";
      appid: number;
      playtime_min?: number;
      achievements?: {
        unlocked: number;
        total: number;
        recent: string[];
        /** Unlocked + locked-but-not-hidden. */
        list: { name: string; description: string; unlocked: boolean; when?: number; rarity?: number }[];
      } | null;
    }
  | { type: "get_memory" }
  | { type: "set_memory"; enabled: boolean }
  | { type: "forget_memory" }
  | { type: "start_pairing" }
  | { type: "stop_pairing" }
  /** Language of core messages shown verbatim (key errors). */
  | { type: "set_ui_language"; language: "en" | "uk" | "zh" | "es" | "de" | "ja" }
  | { type: "log"; message: string };
