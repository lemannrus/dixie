// Push-to-talk on the Steam Deck back grips.
//
// Current Steam builds no longer expose SteamClient.Input.RegisterForControllerStateChanges
// (raw bitmasks); RegisterForControllerInputMessages delivers per-button press/release
// events instead. Codes are ControllerInputGamepadButton values, verified on a Deck
// (SteamOS 3.9): L4 = LBACK_UPPER, L5 = LBACK.

export type PttButton = "L4" | "R4" | "L5" | "R5";

export const PTT_BUTTONS: Record<PttButton, number> = {
  L4: 44, // GAMEPAD_BUTTON_LBACK_UPPER
  R4: 45, // GAMEPAD_BUTTON_RBACK_UPPER
  L5: 32, // GAMEPAD_BUTTON_LBACK
  R5: 33, // GAMEPAD_BUTTON_RBACK
};

declare const SteamClient: {
  Input?: {
    RegisterForControllerInputMessages?(
      cb: (controllerIndex: number, button: number, pressed: boolean) => void,
    ): { unregister(): void };
  };
};

/**
 * Calls `onChange(true/false)` when the chosen button is pressed/released.
 * Returns an unregister function.
 */
export function watchButton(
  getButton: () => PttButton,
  onChange: (down: boolean) => void,
  log: (msg: string) => void,
): () => void {
  const register = typeof SteamClient !== "undefined" ? SteamClient.Input?.RegisterForControllerInputMessages : undefined;
  if (!register) {
    log("SteamClient.Input.RegisterForControllerInputMessages is not available; PTT disabled");
    return () => {};
  }

  let held = false;
  const reg = register.call(SteamClient.Input, (_controller, button, pressed) => {
    if (button !== PTT_BUTTONS[getButton()] || pressed === held) return;
    held = pressed;
    onChange(pressed);
  });
  log("PTT listener registered");

  return () => {
    if (held) onChange(false);
    reg.unregister();
  };
}
