# Changelog

All notable changes to Dixie are documented here.

## [0.3.0] - 2026-12-18

### Added
- A separate `Dixie-Brave.zip` with the optional Brave extension, installer and setup guide. Each release archive has a matching SHA-256 file.
- Voice navigation, tab and media controls, search and on-demand page reading in Brave and Chrome. [Browser setup](brave/README.md) covers Brave pairing and Chrome accessibility.
- [SteamOS controls](docs/deck-controls.md) for battery, storage, temperature, Wi-Fi and FPS readings, audio, display, performance limits, Bluetooth headphones and sleep.
- Endurance and video presets with restore per Steam performance profile.
- Separate spoken confirmation for shutdown, reboot and Wi-Fi off in English, Ukrainian, German, Spanish, French, Polish and Russian. Auto detects the conversation language per request and a fixed reply language overrides it. The request survives a separate Gemini tool turn or introductory speech before the actual question.

### Changed
- Core logs omit tool arguments. A browser reading result blocks subsequent non-reading actions until new user input.

## [0.2.1] - 2026-12-07

### Added
- **Assistant personality:** new *Personality* setting in the panel (*Match avatar*, *Friendly*, *Sarcastic*, *Tactical*, *Cozy*) and optional `personality` field in `avatar.json` for built-in and community avatar packs.
- **Automatic grammatical gender:** Dixie automatically matches grammatical gender (masculine/feminine) to the selected Gemini voice.
- **6 UI languages:** panel automatically follows Steam's UI language in English, Ukrainian, Simplified Chinese, Spanish, German, and Japanese.
- Real-world in-game and Steam usage examples in `README.md`.

### Fixed
- Silently recover from expired Gemini Live sessions (`1008`) without showing a stale error banner in the panel.
- Clear past errors automatically when Dixie returns to `online`, `listening`, or `speaking`.

## [0.2.0] - 2026-12-07

### Added
- **Community avatar packs** selectable in the panel, with 5 built-in packs: *Dixie*, *Neko Operator*, *Retro Hardcore*, *Lovecraft*, and *AI Core*.
- Avatar pack validator & preview strip generator (`tools/avatar/check.py`) and CI workflow.
- Colored pulsing status indicator dot in the panel header.
- Collapsible conversation history (collapsed by default) and transcript fragment joining / duplicate suppression.

### Changed
- Redesigned Quick Access panel layout: cleaner spacing, full-width dropdowns, compact Memory and Gemini Key button rows, larger 104 px avatar with continuous rounded border matching the overlay.
- Quiet voice restore on reconnect (Dixie no longer announces a voice change on startup/restart).

## [0.1.0] - 2026-12-07

- Initial public release: Gemini Live voice companion for Steam Deck with push-to-talk, offline wake word, in-game gamescope overlay, screenshots, Steam store search & game launch, per-game memory notes, and phone QR key pairing.
