# Voice controls in Steam Deck Game Mode

These commands ship in the SteamOS core on `main`. For a build that includes them, follow the [source build instructions](../README.md#build-from-source). The panel starts the core automatically. No browser extension is required for device controls.

## Try a command

| Ask Dixie | What happens |
| --- | --- |
| “How is my Deck doing?” | Reports battery, temperatures, free space, volume and performance information when available. |
| “How long can I keep playing?” | Estimates remaining time from the present discharge rate. Changing games or plugging in changes the estimate. |
| “What’s my CPU temperature?” | Reads CPU and GPU sensors. |
| “How much space is left?” | Reports free and total space on internal storage and mounted removable drives. |
| “Which Wi-Fi network am I on?” | Reads the active network name, signal and frequency. |
| “Connect my headphones.” | Connects a previously paired Bluetooth audio device. Specify a name if several match. |
| “Set volume to 35 percent.” | Adjusts the default output. You can also say “a bit quieter.” |
| “Lower brightness by ten points.” | Adjusts the built-in screen. You can also give an absolute percentage. |
| “How many FPS am I getting?” | Samples frames presented by the focused XWayland window for about 1.25 seconds. Steam menus, some games and native Wayland windows may have no reading. |
| “What’s my frame limit?” | Reads the configured FPS and TDP limits. |
| “Limit this game to 40 FPS.” | Sets a supported target for the built-in panel with Steam’s unified limiter enabled. |
| “Set TDP to 10 watts.” | Sets Steam’s power limit within the device range of 3–15 W. Battery draw includes other components and can be higher. |
| “Remove the FPS cap.” / “Reset the TDP limit.” | Disables the specified limit. |
| “Put the Deck to sleep.” | Requests sleep immediately. Save your work first. |

## Presets and restore

| Request | Brightness ceiling | FPS | TDP |
| --- | ---: | ---: | ---: |
| “I want to play longer.” / «Я хочу поиграть подольше» | 35% | Up to 40 | Up to 8 W |
| “Use the video preset.” / «Я смотрю YouTube» | 45% | 60 | 8 W |

Both presets preserve a dimmer screen. Endurance also keeps lower active FPS and TDP caps. The video preset changes settings only. Ask to open YouTube separately.

Steam applies performance changes to the **active profile**. This may be the global profile if per-game settings are off. Brightness affects the built-in screen. Before the first preset, Dixie saves the previous values in `~/.config/dixie/before-profile-<id>.json`. Switching presets keeps that snapshot.

Say **“Restore my previous settings”** or **«Верни прежние настройки»** while the same Steam profile is active. This also replaces manual adjustments made since the snapshot. Dixie removes the snapshot after verifying the restored values. Individual slider commands do not create snapshots.

## Shutdown, restart and Wi-Fi off

Wait for Dixie to finish asking about the action. Give the full spoken reply in the language of the question. In **Auto**, Gemini Live identifies the language of the current request from your speech and conversation. You can switch languages between requests without changing the panel. If you select a specific reply language, Dixie uses it for confirmations too.

| Language | Example restart question | Say to confirm | Say to cancel |
| --- | --- | --- | --- |
| English | Restart the Steam Deck? | Yes, I confirm | Cancel |
| Українська | Перезавантажити консоль? | Так, підтверджую | Скасувати |
| Deutsch | Das Steam Deck neu starten? | Ja, ich bestätige | Abbrechen |
| Español | ¿Reiniciar la consola? | Sí, confirmo | Cancelar |
| Français | Redémarrer la console ? | Oui, je confirme | Annuler |
| Polski | Uruchomić ponownie konsolę? | Tak, potwierdzam | Anuluj |
| Русский | Перезагрузить деку? | Да, подтверждаю | Отмена |

The same reply works for all three actions. The core checks the action and language of the question and the next spoken reply. A bare “yes”, a reply in a different language, a typed message, or confirmation in the original request cannot authorize the action. Changing the reply language cancels a pending request. If Dixie asks in the wrong language, cancel and repeat the command clearly or choose a fixed reply language.

The request expires after 35 seconds. In wake mode, if you hear the low sleep beep, wake Dixie again. In push-to-talk mode, press and hold the button again for the reply. The check uses the recognized words and cannot identify the speaker. If the question or reply is unclear, start a new request.

Turning off Wi-Fi affects the Deck. Without another internet connection, Gemini Live will be unavailable. Use Steam’s network settings to reconnect manually.

## Troubleshooting

- Start with a read-only question. If a value is unavailable, check Game Mode and the active display. Steam can keep its menu at a different rate from the game cap.
- Check Steam’s Performance panel after a failed change. For a failed preset, restore the saved settings with the same Steam profile active.
- Steam controls use Decky’s existing local Steam UI connection. Client updates can affect the available settings. Keep the debugging interface local.
- The embedded Python 3 helpers use SteamOS tools including `wpctl`, `nmcli`, `xprop`, BlueZ via PyGObject and XCB Present. They run as the Deck user. No extra daemon or root access is required.
- The core log at `~/homebrew/logs/Dixie/dixie.log` records confirmation state changes. Do not share full logs, pairing files or keys in public issues.

See [Privacy](../README.md#privacy) for data sent to Gemini Live.
