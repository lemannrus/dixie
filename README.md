# Дикси

Голосовой ИИ-компаньон для игр (Steam Deck и не только) на Gemini Live API.

```
┌──────────── dixie (Rust) ────────────┐        ┌──── UI (TypeScript) ────┐
│ mic ─► 16 kHz PCM ─┐                 │        │ SVG-аватар (рот по       │
│                    ▼                 │  ws    │ громкости), транскрипт,  │
│        Gemini Live WebSocket ◄──────►│◄──────►│ push-to-talk, текст, 📸  │
│                    │  toolCall       │ /ws    └──────────────────────────┘
│ speakers ◄─ 24 kHz ┘  take_screenshot│        браузер / позже Tauri / Decky
│ screenshot (screencapture/spectacle) │
└──────────────────────────────────────┘
```

- **Голос:** Gemini Live, нативный звук в обе стороны, отдельных STT/TTS нет.
- **Скриншот голосом:** у модели есть инструмент `take_screenshot`. Скажи «Дикси, я застрял, посмотри куда идти»: Gemini сам вызовет инструмент, ядро снимет экран и отправит картинку в ту же сессию.
- **Поиск Google:** включён, чтобы Дикси могла найти прохождение.
- **Длинные сессии:** sliding window compression плюс session resumption, переподключение по `goAway`.

## Запуск (macOS / Linux)

```bash
cp .env.example .env        # вписать GEMINI_API_KEY
(cd ui && npm install && npm run build)
cargo run --release
```

Открыть http://127.0.0.1:7777.

Разработка UI с hot reload: `cd ui && npm run dev` (проксирует `/ws` на ядро), открыть http://localhost:5173.

macOS: терминалу нужны права на **Микрофон** и **Запись экрана** (System Settings → Privacy & Security). Иначе будет тишина и скриншот одних обоев.

## Настройки (.env)

| Переменная | По умолчанию | Что делает |
|---|---|---|
| `DIXIE_MODEL` | `gemini-4-live` | Модель. Если нет звука: `gemini-3.8-live`, `gemini-2.5-flash-native-audio-preview-12-2025` |
| `DIXIE_MODE` | `auto` | `auto`: Gemini сам слышит фразы. `ptt`: держать кнопку или пробел |
| `DIXIE_HALF_DUPLEX` | `true` | Глушит микрофон, пока Дикси говорит. С наушниками ставь `false`, тогда её можно перебивать голосом |
| `DIXIE_VOICE` / `DIXIE_LANGUAGE` | пусто | Голос (`Kore`, `Puck`, …) и `ru-RU` |
| `DIXIE_SCREENSHOT_CMD` | авто | Своя команда, `{out}` = путь PNG |
| `DIXIE_SCREENSHOT_DELIVERY` | `client_content` | Как картинка попадает в Gemini; `realtime`, если первый способ глючит |

## Steam Deck

### Сборка (на Mac/Linux с Docker)

```bash
./deploy/deck/build.sh      # -> dist/dixie-deck.tar.gz
```

### Установка на Deck (Desktop Mode)

1. На Deck включить SSH (один раз): в Konsole выполнить `passwd`, затем `sudo systemctl enable --now sshd`. IP посмотреть через `ip -4 addr`
2. Скопировать: `scp dist/dixie-deck.tar.gz deck@<IP>:~`
3. На Deck: `tar xzf dixie-deck.tar.gz && ~/dixie/run.sh` (первый запуск создаст `~/dixie/.env`, вписать ключ, запустить снова)
4. Открыть http://127.0.0.1:7777 в браузере на Deck

### Режимы

- **Desktop Mode:** работает как есть. Скриншот через `spectacle`, UI в браузере.
- **Gaming Mode:** пока не проверено, нужно на железе:
  - скриншот через PipeWire-поток gamescope (`DIXIE_SCREENSHOT_CMD`, кандидат: `gst-launch-1.0 pipewiresrc … ! pngenc snapshot=true ! filesink location={out}`);
  - UI внутри игры: плагин Decky Loader (панель Quick Access), подключается к тому же `ws://127.0.0.1:7777/ws`;
  - push-to-talk на L4/R4 через Steam Input.

## Структура

```
core/src/
  main.rs        запуск, каналы
  session.rs     оркестратор: mic → Gemini → speakers, tool calls, состояния аватара, реконнект
  gemini.rs      протокол Live API (setup, realtimeInput, toolResponse, парсинг)
  audio.rs       cpal: захват/воспроизведение, громкость для рта
  resample.rs    ресемплинг 48k→16k / 24k→48k
  screenshot.rs  захват экрана → JPEG ≤1280px
  server.rs      HTTP (статика UI) + WebSocket событий
  protocol.rs    JSON-протокол ядро ↔ UI
ui/src/          аватар (SVG), WebSocket-клиент, интерфейс
```

## Roadmap

1. Проверить на реальном ключе: голос, `take_screenshot`, переподключение
2. Gaming Mode: скриншот gamescope + плагин Decky
3. Wake word «Дикси» (openWakeWord, локально)
4. Аватар на Live2D / VRM вместо SVG
5. Контекст игры (Steam appid → название в промпт), уровень спойлеров
