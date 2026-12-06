// Back grip used for push-to-talk. The core reads the button straight from the
// controller (hidraw), because Steam only forwards controller input to its own UI
// while the UI has focus, not while a game is running.

export type PttButton = "L4" | "R4" | "L5" | "R5";

export const PTT_BUTTONS: PttButton[] = ["L4", "R4", "L5", "R5"];
