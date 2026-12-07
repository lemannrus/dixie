# Dixie

**English** · [Русский](README.ru.md)

A voice AI companion for games on the Steam Deck, built on the Google Gemini Live API.
Hold a back button or say "Dixie", ask out loud, and she answers out loud, while you keep playing.

<p>
  <img src="docs/screenshots/panel-status.png" width="32%" alt="Panel: status, current game, playtime and achievements">
  <img src="docs/screenshots/panel-settings.png" width="32%" alt="Panel: overlay, answer language, voice, spoilers">
  <img src="docs/screenshots/panel-memory-key.png" width="32%" alt="Panel: memory and Gemini key">
</p>

- **Talks, not types.** Native speech both ways through Gemini Live, no separate speech-to-text or text-to-speech.
- **Sees your screen.** "Dixie, I'm stuck, where do I go?" She takes a screenshot herself and looks.
- **Knows your game.** The running game, your playtime and achievements (unlocked, locked and how rare they are). Hidden achievements you haven't unlocked are never sent, so no spoilers.
- **Searches for you.** Google Search for walkthroughs, Steam store search with prices, discounts and Deck compatibility, "find games like Silent Hill that run on the Deck".
- **Launches games.** "Dixie, launch Hades."
- **Remembers.** After a conversation she writes a short note per game (where you are, what you're stuck on) and picks it up next time. Stored locally; can be turned off or wiped in the panel.
- **Stays out of the way.** A small portrait in the corner while she's active, hidden after a few seconds of silence. Spoiler-free hints by default.

## Requirements

- Steam Deck (or another SteamOS / Linux PC with gamescope) with [Decky Loader](https://decky.xyz)
- A Google Gemini API key from [Google AI Studio](https://aistudio.google.com/apikey). Usage is billed by Google under your key's plan; see [Gemini API pricing](https://ai.google.dev/pricing)
- Wi-Fi

**Language note:** the panel is in Russian for now, and the "Dixie" wake word uses a Russian speech model. Dixie answers in your language (or a fixed one picked in the panel); push-to-talk works the same in any language.

## Install

Dixie is not in the Decky plugin store, which doesn't accept LLM-based plugins. Install it by URL:

1. Decky → ⚙ Settings → turn on **Developer mode**
2. **Developer** → **Install Plugin from URL**:
   ```
   https://github.com/lemannrus/dixie/releases/latest/download/Dixie.zip
   ```
3. Open Dixie in the Quick Access menu (`…` → Decky → Dixie)
4. Enter your Gemini key: **📱 Enter from phone** shows a QR code. Scan it with a phone on the same Wi-Fi, paste the key on the page that opens and send it to the Deck. Or paste it into the field in the panel directly

The plugin runs Dixie's core (`bin/dixie`) in the background while Decky is loaded, in both Gaming and Desktop Mode, and restarts it if it crashes.

## Use

- **Call her** (panel → how to call Dixie): by **button** (hold L4, or R4 / L5 / R5), by **voice** ("Dixie, …"), or **always listening**
- **By voice:** a high beep means she's listening. Keep talking without her name; after 10 s of silence a low beep and she goes to sleep. Say "Dixie" to interrupt her while she's talking
- **By button:** hold it, wait for the short beep, talk, release
- **Panel:** status, the last lines of the conversation, screenshot preview, settings: voice (30 Gemini voices), answer language, spoilers, overlay corner, memory, key

## Privacy

- While Dixie listens, your microphone audio goes to Google's Gemini API under your key. In voice mode the wake word is detected **on the Deck, offline**; nothing leaves the Deck until she hears "Dixie". In "always listening" mode the microphone streams continuously
- Screenshots are taken only when she decides she needs to look (or you press the button), and go to the same Gemini session
- The key is stored in `~/.config/dixie/gemini_key` (permissions 0600) and only shown back as `…abcd`
- Game notes are in `~/.config/dixie/memory/`, Steam store data is cached in `~/.config/dixie/cache/`
- The core listens on `127.0.0.1:7777` and only accepts the Decky panel and its own page. The phone page (port `7778`) opens on your network only while the QR code is shown, with a one-time random link, and closes after 10 minutes. The key travels over your home Wi-Fi unencrypted, so on public Wi-Fi type it on the Deck instead

## Files and settings

- Core log: `~/homebrew/logs/Dixie/dixie.log`. If the core doesn't start, the panel shows why, the last log lines and a restart button
- Advanced settings: `DIXIE_*` variables (listed in [README.ru.md](README.ru.md#настройки-env)) go into `~/homebrew/settings/Dixie/.env`; restart the core from the panel afterwards
- Uninstalling the plugin keeps `~/.config/dixie/` (key, notes, cache)

## Build from source

Needs Docker (the core is built for x86_64 SteamOS in a Debian container), Node.js 22 and pnpm.

```bash
./deploy/deck/build.sh      # -> dist/Dixie.zip
```

Copy it to the Deck and use **Developer** → **Install Plugin from ZIP**. Tagging `vX.Y.Z` (matching `decky/package.json`) builds the zip in GitHub Actions and attaches it to a release.

The core also runs on macOS / desktop Linux with a browser UI:

```bash
cp .env.example .env              # GEMINI_API_KEY=...
./deploy/fetch-wake-model.sh      # optional, for the wake word
(cd ui && npm install && npm run build)
cargo run --release               # then open http://127.0.0.1:7777
```

## How it works

```
Decky panel (React) ──ws://127.0.0.1:7777──► core (Rust) ◄──WebSocket──► Gemini Live
decky/main.py starts the core               mic, speakers, wake word, screenshots,
                                            back buttons (hidraw), overlay (gamescope),
                                            Steam game info, memory
```

The core does all the work: audio in and out (PipeWire, with echo cancellation), offline wake word (sherpa-onnx), push-to-talk straight from the controller's back buttons, the overlay window, and the Gemini tool calls (screenshot, Steam search and launch, achievements). The panel shows state and settings. Details in [README.ru.md](README.ru.md#как-это-устроено-на-deck).

## License

MIT, see [LICENSE](LICENSE). Third-party components: [THIRD_PARTY.md](THIRD_PARTY.md).
