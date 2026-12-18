# Dixie

[![Release](https://img.shields.io/github/v/release/lemannrus/dixie)](https://github.com/lemannrus/dixie/releases/latest)
[![CI](https://github.com/lemannrus/dixie/actions/workflows/ci.yml/badge.svg)](https://github.com/lemannrus/dixie/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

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
- **[Steam Deck controls](docs/deck-controls.md)** in Game Mode. Check battery life and temperatures, change brightness or volume, and set performance limits by voice.
- **[Brave and Chrome voice control](brave/README.md)** (optional). Open sites, browse results, switch tabs and ask for an article summary. Reading a page sends its extracted text to Gemini Live.
- **Searches for you.** Google Search for walkthroughs, Steam store search with prices, discounts and Deck compatibility, "find games like Silent Hill that run on the Deck".
- **Launches games.** "Dixie, launch Hades."
- **Remembers.** After a conversation she writes a short note per game (where you are, what you're stuck on) and picks it up next time. Stored locally; can be turned off or wiped in the panel.
- **Stays out of the way.** A small portrait in the corner while she's active, hidden after a few seconds of silence. Spoiler-free hints by default.

## What you can ask

**In-game**
- *"Dixie, look at my inventory — which of these two weapons is better for my build?"* — takes a screenshot, reads the stats on screen and compares them.
- *"I'm stuck on this puzzle, give me a hint without spoiling the answer."* — looks at the screen and gives a nudge first (spoiler-free by default).
- *"How do I beat this boss? What's its weakness?"* — checks the running game and searches guides if needed.
- *"What achievements am I close to unlocking here?"* — reads your unlocked and locked achievements (never spoiling hidden ones).
- *"Remind me what I was doing last time I played this."* — recalls her per-game notes from previous sessions.

**In Steam**
- *"Dixie, launch Hades."* — finds the installed game and starts it.
- *"Find co-op roguelikes under $15 that run well on Steam Deck."* — searches the Steam store with prices, discounts and Deck compatibility.
- *"What's on sale right now similar to Hollow Knight?"* — checks store tags, reviews and current discounts, and can open the store page on your Deck.
- *"How many hours do I have in Path of Exile 2?"* — reads your playtime from Steam.

**On the Deck**
- *“How much battery time do I have left?”*
- *“Set brightness to 40 percent.”*
- *“I want to play longer.”* Apply the endurance preset. *“Restore my previous settings.”* Restore the saved values for the active Steam profile.
- *“Limit this game to 40 FPS.”* Then *“How many FPS am I getting?”*

For shutdown, restart and Wi-Fi off, wait for Dixie’s question and reply in the same language. For example, say **“Yes, I confirm”** in English or **«Да, подтверждаю»** in Russian. With **Auto**, Dixie detects the language on each request. A fixed reply language takes precedence. Sleep takes effect immediately. See [all seven confirmation phrases](docs/deck-controls.md#shutdown-restart-and-wi-fi-off).

**In the browser**
- *“Open example.org in Chrome.”* Then *“Summarize this page.”*
- *“Show me Google results for Steam Deck OLED.”* Then *“Open the first link.”*

Dixie uses the active browser and defaults to Brave when both are closed. An explicit browser name takes precedence. Follow the [browser setup guide](brave/README.md) for each shortcut.

## Requirements

- Steam Deck (or another SteamOS / Linux PC with gamescope) with [Decky Loader](https://decky.xyz)
- A Google Gemini API key from [Google AI Studio](https://aistudio.google.com/apikey). Usage is billed by Google under your key's plan; see [Gemini API pricing](https://ai.google.dev/pricing)
- Wi-Fi

**Languages:** the panel automatically follows Steam's UI language (English, Ukrainian, Simplified Chinese, Spanish, German, Japanese; defaults to English). Dixie answers in the language you speak, or one you pick: English, Ukrainian, German, Spanish, French, Polish, Russian. The "Dixie" wake word is detected by a speech model, so say it as "DIK-see"; push-to-talk works the same in any language.

## Install

> **Dixie v0.3.0** includes [Steam Deck controls](docs/deck-controls.md). For browser control, complete the [Brave or Chrome setup](brave/README.md) after installing the plugin.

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

- **Call her** (panel → *Activation*): by **button** (hold L4, or R4 / L5 / R5), by **voice** ("Dixie, …"), or **always listening**
- **By voice:** a high beep means she's listening. Keep talking without her name; after 10 s of silence a low beep and she goes to sleep. Say "Dixie" to interrupt her while she's talking
- **By button:** hold it, wait for the short beep, talk, release
- **Panel:** status, collapsible conversation history, screenshot preview, settings: avatar, voice (30 Gemini voices, automatic grammatical gender), personality (*Match avatar*, Friendly, Sarcastic, Tactical, Cozy), activation, overlay & corner, answer language, spoilers, memory, key
- **Avatars:** pick from 5 built-in portraits under *Avatar* (Dixie, Neko Operator, Retro Hardcore, Lovecraft, AI Core). Community packs are welcome: make one and send a pull request, see [docs/avatars.md](docs/avatars.md)

## Privacy

- While Dixie listens, your microphone audio goes to Google's Gemini API under your key. In voice mode the wake word is detected **on the Deck, offline**; microphone streaming starts on activation and includes a short audio buffer. In "always listening" mode the microphone streams continuously
- Screenshots are taken only when she decides she needs to look (or you press the button), and go to the same Gemini session
- The key is stored in `~/.config/dixie/gemini_key` (permissions 0600) and only shown back as `…abcd`
- Game notes are in `~/.config/dixie/memory/`, Steam store data is cached in `~/.config/dixie/cache/`
- Browser requests can send page text, link labels and tab titles to Gemini Live. Signed-in pages can contain private information. Device queries can send readings such as battery status and the current Wi-Fi name. Spoken answers can appear in history and game notes.
- The core listens on `127.0.0.1:7777`. The optional Brave extension uses a separate authenticated path at `/brave`. The phone page (port `7778`) opens on your network only while the QR code is shown, with a one-time random link, and closes after 10 minutes. The key travels over your home Wi-Fi unencrypted, so on public Wi-Fi type it on the Deck instead

## Files and settings

- Core log: `~/homebrew/logs/Dixie/dixie.log`. If the core doesn't start, the panel shows why, the last log lines and a restart button
- Advanced settings: `DIXIE_*` variables (below) go into `~/homebrew/settings/Dixie/.env`; restart the core from the panel afterwards
- Uninstalling the plugin keeps `~/.config/dixie/` (key, notes, cache, browser configuration and preset snapshots). [Remove browser integration separately](brave/README.md#disable-browser-control)

Most of these are also in the panel; the panel's choice wins over `.env`.

| Variable | Default | What it does |
|---|---|---|
| `GEMINI_API_KEY` | empty | Key from [Google AI Studio](https://aistudio.google.com/apikey), used when the panel hasn't saved one. Without a key the core starts and waits for one from the panel |
| `DIXIE_KEY_FILE` | `~/.config/dixie/gemini_key` | Where the panel saves the key (0600) |
| `DIXIE_MODEL` | `gemini-4-live` | Gemini Live model. If there's no sound: `gemini-3.8-live`, `gemini-2.5-flash-native-audio-preview-12-2025` |
| `DIXIE_MODE` | `auto` | `ptt`: hold a button. `wake`: say "Dixie". `auto`: Gemini hears everything |
| `DIXIE_PTT_BUTTON` | `L4` | Back button for push-to-talk: `L4`, `R4`, `L5`, `R5` |
| `DIXIE_WAKE_IDLE_SECS` | `10` | `wake` mode: seconds of silence before Dixie goes to sleep |
| `DIXIE_WAKE_THRESHOLD` | `0.25` | `wake` mode: detection threshold. Lower = more sensitive, more false triggers |
| `DIXIE_HALF_DUPLEX` | `true` | Don't send the mic to Gemini while Dixie talks; "Dixie" still interrupts her. `false`: any speech interrupts (headphones or echo cancellation) |
| `DIXIE_AEC` | `true` | PipeWire echo cancellation in `wake` / `auto` modes (Linux) |
| `DIXIE_SPOILERS` | `hints` | `hints`: a hint first, the solution on request. `direct`: the solution right away |
| `DIXIE_LANGUAGE` | `auto` | Answer language: `auto` (as the user speaks), `ru`, `uk`, `en`, `de`, `es`, `fr`, `pl` |
| `DIXIE_VOICE` | empty | Voice (`Kore`, `Puck`, `Zephyr`, … 30 in total); empty = model default |
| `DIXIE_MEMORY` | `true` | After 90 s of quiet the conversation is summarized into a per-game note (`~/.config/dixie/memory/<appid>.json`) that goes into the next session |
| `DIXIE_MEMORY_MODEL` | `gemini-flash-latest` | Gemini text model that writes the notes |
| `DIXIE_OVERLAY` | `true` | Portrait in a screen corner while Dixie is active |
| `DIXIE_OVERLAY_CORNER` | `top-right` | `top-left`, `top-right`, `bottom-left`, `bottom-right` |
| `DIXIE_OVERLAY_SIZE` | `180` | Portrait size in pixels |
| `DIXIE_OVERLAY_DISPLAY` | `:0` | gamescope's X display |
| `DIXIE_AVATAR` | `dixie` | Avatar pack id (folder name under `ui/public/avatars/` or the local folder) |
| `DIXIE_AVATAR_DIR` | `~/.config/dixie/avatars` | Local avatar packs, besides the built-in ones ([format](docs/avatars.md)) |
| `DIXIE_STEAM_COUNTRY` | auto | Steam store country for search (`US`, `DE`, …): currency and availability. By default the one Steam picks by IP |
| `DIXIE_SCREENSHOT_CMD` | auto | Custom screenshot command, `{out}` = PNG path |
| `DIXIE_SCREENSHOT_DELIVERY` | `client_content` | How the picture reaches Gemini; `realtime` if the default misbehaves |
| `DIXIE_MIC_TARGET` | default source | PipeWire node to record from |
| `DIXIE_MIC_BACKEND` | `pw-record` | `alsa` to capture through ALSA (cpal) instead |
| `DIXIE_PAIR_PORT` | `7778` | Port of the phone key page (open on the LAN only while the QR code is shown) |
| `DIXIE_ALLOWED_ORIGINS` | empty | Comma-separated extra web origins allowed to connect to the core. Always allowed: the Decky panel, the core's own page and the Vite dev server |

## Build from source

Needs Docker (the core is built for x86_64 SteamOS in a Debian container), Node.js 22 and pnpm.

```bash
./deploy/deck/build.sh      # -> dist/Dixie.zip and dist/Dixie-Brave.zip
```

Install `Dixie.zip` on the Deck using **Developer** → **Install Plugin from ZIP**. For Brave, extract `Dixie-Brave.zip` separately and follow the [browser setup guide](brave/README.md). Tagging `vX.Y.Z` (matching `decky/package.json`) builds both archives in GitHub Actions and attaches them to the release with SHA-256 checksums.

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

The core does the work; the panel shows state and settings.

- **Gemini Live:** native audio both ways, Google Search grounding, tool calls (screenshot, Steam search and launch, achievements, browser and device controls). Long sessions use sliding-window compression and session resumption, reconnecting on `goAway`
- **Push-to-talk** is read straight from the controller (`/dev/hidraw*`, Valve 28de:1205; L4/R4/L5/R5 are bits 41/42/15/16). Steam passes controller events to its UI only while it has focus, so a plugin can't catch the button in-game
- **Microphone:** `pw-record` from the default source (with Valve's noise suppression) and a 100 ms buffer: about 10% of one core for PipeWire, and in push-to-talk mode only while the button is held
- **Wake word:** offline, no training: sherpa-onnx keyword spotting on the Russian streaming model `streaming-zipformer-small-ru-vosk-int8` (28 MB). It fires 0.2–0.5 s after the word, so the core sends Gemini only the last 0.5 s before the trigger: "Dixie, where am I?" said in one breath keeps its start, and Gemini never hears the name itself. Costs 5–9% of one core plus PipeWire
- **Echo cancellation:** in voice and always-listening modes the core runs its own `pipewire -c` with `module-echo-cancel` (WebRTC): the echo reference is everything going to the speakers, game audio included. Her voice in the mic drops by ~17 dB for ~3% of one core. Nothing is installed system-wide; the nodes go away with the core
- **Game context:** every 5 s the core looks for `reaper SteamLaunch AppId=<id>` and takes the name from `steamapps/appmanifest_<id>.acf` (all libraries, SD card included). The panel adds playtime and achievements from the Steam client; genres and description come from the Steam store API (cached for 7 days). All of it, plus spoiler level, language and memory, goes into the system prompt; when it changes and nobody is talking, a fresh session starts
- **Steam:** games launch through `steam steam://rungameid/<id>`, store pages through `steam://openurl/…`. Deck compatibility comes from the store's compatibility report, search from `store.steampowered.com/api/storesearch`, similar games from the store's tag search with the Deck Verified filter
- **Overlay:** the core opens its own X11 window on gamescope (`GAMESCOPE_EXTERNAL_OVERLAY`, `GAMESCOPE_NO_FOCUS`, like mangoapp) and draws the portrait on the CPU at 30 fps, only while visible. It never takes input from the game
- **Screenshots:** `gamescopectl screenshot` in Gaming Mode, `spectacle` in Desktop Mode, `screencapture` on macOS; scaled to ≤1280 px JPEG

```
core/src/
  main.rs        startup, channels
  session.rs     orchestrator: mic → Gemini → speakers, tool calls, avatar state, reconnects
  gemini.rs      Live API protocol (setup, realtimeInput, toolResponse)
  audio.rs       capture (pw-record / cpal) and playback, PTT beep, mouth level
  aec.rs         echo cancellation (PipeWire module-echo-cancel)
  wake.rs        "Dixie" wake word (sherpa-onnx, offline)
  ptt_hid.rs     push-to-talk from the Deck's back buttons via hidraw
  overlay.rs     portrait over the game (gamescope external overlay)
  screenshot.rs  screen capture → JPEG
  game.rs        which game is running, spoiler level
  gameinfo.rs    playtime, achievements, store details
  steam.rs       launching games, store search, store pages
  brave.rs       browser selection, Brave pairing and Chrome dispatch
  chrome.py      embedded Google Chrome accessibility adapter
  deck.rs        SteamOS tools and spoken confirmation
  deck.py        embedded SteamOS controls and sensor readings
brave/           optional Brave extension, installer and browser guide
  memory.rs      per-game notes from conversations
  apikey.rs      Gemini key: 0600 file, checks, …abcd hint
  pairing.rs     key entry from a phone (QR, one-time page)
  server.rs      HTTP (UI files) + WebSocket, Origin check
  protocol.rs    JSON protocol core ↔ UI
  avatars.rs     avatar packs: avatar.json, lookup, serving
ui/              browser UI and the layered avatar (shared with the panel)
ui/public/avatars/  avatar packs, one folder each (docs/avatars.md)
tools/avatar/    build_assets.py (Dixie's layers), check.py (pack checker)
decky/src/       Decky panel
decky/main.py    plugin backend: starts and supervises the core
deploy/deck/     Docker build (build.sh) and Dixie.zip packaging (package.sh)
```

## License

MIT, see [LICENSE](LICENSE). Third-party components: [THIRD_PARTY.md](THIRD_PARTY.md).
