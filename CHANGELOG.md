# Changelog

All notable changes to Dixie are documented here.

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
