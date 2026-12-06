// Push-to-talk on the Steam Deck back grips via Steam's controller state stream.
// Bit layout from @decky/ui's ControllerStateChange typings.

export type PttButton = "L4" | "R4" | "L5" | "R5";

export const PTT_BUTTONS: Record<PttButton, { field: "ulUpperButtons" | "ulButtons"; bit: number }> = {
  L4: { field: "ulUpperButtons", bit: 9 },
  R4: { field: "ulUpperButtons", bit: 10 },
  L5: { field: "ulButtons", bit: 15 },
  R5: { field: "ulButtons", bit: 16 },
};

interface StateChange {
  ulButtons: number;
  ulUpperButtons: number;
}

declare const SteamClient: {
  Input: {
    RegisterForControllerStateChanges(cb: (changes: StateChange[]) => void): { unregister(): void };
  };
};

/**
 * Calls `onChange(true/false)` when the chosen button is pressed/released.
 * Returns an unregister function.
 */
export function watchButton(getButton: () => PttButton, onChange: (down: boolean) => void): () => void {
  let held = false;
  const reg = SteamClient.Input.RegisterForControllerStateChanges((changes) => {
    const { field, bit } = PTT_BUTTONS[getButton()];
    const mask = 1 << bit;
    for (const c of changes) {
      const down = ((c[field] >>> 0) & mask) !== 0;
      if (down !== held) {
        held = down;
        onChange(down);
      }
    }
  });
  return () => {
    if (held) onChange(false);
    reg.unregister();
  };
}
