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
./deploy/fetch-wake-model.sh   # модель для «Дикси» голосом (28 МБ), можно пропустить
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
| `DIXIE_MODE` | `auto` | `auto`: Gemini сам слышит фразы. `ptt`: держать кнопку или пробел. `wake`: звать голосом «Дикси» |
| `DIXIE_WAKE_IDLE_SECS` | `10` | Режим `wake`: сколько секунд тишины, прежде чем Дикси заснёт |
| `DIXIE_WAKE_THRESHOLD` | `0.25` | Режим `wake`: порог срабатывания. Меньше = чувствительнее и больше ложных |
| `DIXIE_SPOILERS` | `hints` | `hints`: сначала намёк, решение по просьбе. `direct`: сразу решение. Меняется в панели Decky |
| `DIXIE_HALF_DUPLEX` | `true` | Глушит микрофон, пока Дикси говорит. С наушниками ставь `false`, тогда её можно перебивать голосом |
| `DIXIE_LANGUAGE` | `auto` | Язык ответов: `auto` (как говорит пользователь), `ru`, `uk`, `en`, `de`, `es`, `fr`, `pl`. Меняется в панели Decky |
| `DIXIE_VOICE` | пусто | Голос (`Kore`, `Puck`, …) |
| `DIXIE_OVERLAY` | `true` | Портрет в углу поверх игры, пока Дикси активна. Меняется в панели Decky |
| `DIXIE_OVERLAY_CORNER` | `top-right` | `top-left`, `top-right`, `bottom-left`, `bottom-right`. Меняется в панели Decky |
| `DIXIE_OVERLAY_SIZE` | `180` | Размер портрета в пикселях |
| `DIXIE_OVERLAY_DISPLAY` | `:0` | X-дисплей gamescope |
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

5. Фоновый сервис (работает в Desktop и Gaming Mode, стартует сам): `~/dixie/install-service.sh`
6. Плагин Decky (нужен [Decky Loader](https://decky.xyz)), один раз с паролем: `ssh -t deck@<IP> 'sudo ~/dixie/install-plugin.sh'`

### В игре (Gaming Mode)

- **Как звать** (панель → «Как звать Дикси»): «Кнопкой», «Голосом: «Дикси»» или «Слушает всегда»
- **Голосом:** скажи «Дикси, …». Высокий «пик» означает, что она слушает. Дальше говори без «Дикси», пока не замолчишь на 10 с: тогда низкий «пик», и она заснула. Пока Дикси говорит, она тебя не слышит
- **Кнопкой:** держи **L4**, дождись короткого «пик» (микрофон пишет) и говори; кнопку можно сменить в панели: R4/L5/R5. Пока кнопка зажата, Дикси молчит. После отпускания микрофон пишет ещё 0,3 с, чтобы не обрезать конец фразы
- **Панель:** `…` → Decky → **Дикси**: аватар (киберпанк-портрет: губы под голос, моргание, неон, глитч когда думает, сканер когда смотрит), статус, последние реплики, превью скриншота, переключатель «Говорить по кнопке»
- **Игра:** Дикси сама видит, во что ты играешь (Steam appid → название), и ищет прохождение по ней. В панели под статусом: «🎮 SOMA»
- **Окно поверх игры:** пока Дикси слушает, думает, смотрит или говорит, её портрет в углу экрана. Через 4 с тишины исчезает. В панели: «Окно поверх игры» и «Угол»
- **Язык:** «Язык ответов» в панели. «Как я говорю» = отвечает на языке вопроса. Слово «Дикси» для вызова то же на любом языке
- **Спойлеры:** переключатель «Без спойлеров» в панели. Включён: сначала намёк. Выключен: сразу решение
- **Скриншот:** «Дикси, посмотри куда идти» — кадр снимается через `gamescopectl screenshot`
- **Логи:** `journalctl --user -u dixie -f`

### Как это устроено на Deck

- **Push-to-talk** читает ядро напрямую из контроллера (`/dev/hidraw*`, Valve 28de:1205; L4/R4/L5/R5 = биты 41/42/15/16). Steam отдаёт события контроллера своему UI только когда тот в фокусе, поэтому через плагин кнопку в игре не поймать
- **Микрофон** открывается только на время нажатия. На Linux звук идёт через `pw-record` с источника по умолчанию (с шумодавом Valve) и буфером 100 мс: так PipeWire берёт около +10% CPU одного ядра и только пока кнопка зажата. Захват через ALSA/cpal с маленьким буфером давал +40–60%. `DIXIE_MIC_TARGET=<node.name>` задаёт другую ноду, `DIXIE_MIC_BACKEND=alsa` возвращает cpal. Сырой `alsa_input…Internal_Mic__source` не используется по умолчанию: после перезагрузки он может отдавать тишину
- **Wake word:** локально, офлайн, без обучения: sherpa-onnx keyword spotting на русской потоковой модели `streaming-zipformer-small-ru-vosk-int8` (28 МБ, `models/kws-ru`, качает `deploy/fetch-wake-model.sh`). Слово задано BPE-токенами модели (`▁д и к си`). Ядро держит 2 с звука до срабатывания, поэтому Gemini слышит фразу целиком. Конец фразы определяет VAD Gemini с паузой 1 с. Цена: микрофон открыт всегда, детектор 5–9% одного ядра плюс около 10% у PipeWire. Проверка детектора: `pw-record --rate 16000 --channels 1 --format s16 - | ./dixie --wake-test`
- **Контекст игры:** раз в 5 с ядро ищет процесс `reaper SteamLaunch AppId=<id>`, название берёт из `steamapps/appmanifest_<id>.acf` (все библиотеки из `libraryfolders.vdf`, включая SD-карту), без сети. Игра, уровень спойлеров и язык идут в системный промпт (у native-audio моделей `languageCode` не работает). При их смене, когда никто не говорит, открывается новая сессия: прежний разговор забывается
- **Оверлей:** ядро само открывает X11-окно на gamescope (`:0`, 32 бита, свойства `GAMESCOPE_EXTERNAL_OVERLAY` и `GAMESCOPE_NO_FOCUS`, как у mangoapp) и рисует портрет на CPU, 30 к/с, только пока он виден. Ввод в игру не перехватывает. gamescope держит последний кадр и после скрытия окна, поэтому перед скрытием рисуется пустой кадр. Вне gamescope оверлей выключен
- **Плагин** только показывает UI и выбирает кнопку, всё остальное в ядре по `ws://127.0.0.1:7777/ws`
- **Обновить плагин без sudo:** скопировать `dist/index.js` в `~/homebrew/plugins/Dixie/dist/` и перезагрузить плагин в Decky
- **Desktop Mode:** скриншот через `spectacle`, UI также в браузере на http://127.0.0.1:7777

## Структура

```
core/src/
  main.rs        запуск, каналы
  session.rs     оркестратор: mic → Gemini → speakers, tool calls, состояния аватара, реконнект
  gemini.rs      протокол Live API (setup, realtimeInput, toolResponse, парсинг)
  audio.rs       захват (cpal / pw-record) и воспроизведение по требованию, пик PTT, громкость для рта
  resample.rs    ресемплинг 48k→16k / 24k→48k
  screenshot.rs  захват экрана → JPEG ≤1280px (gamescope / spectacle / screencapture)
  wake.rs        wake word «Дикси» (sherpa-onnx, офлайн)
  overlay.rs     портрет поверх игры (окно gamescope external overlay)
  game.rs        какая игра запущена (Steam appid → название), уровень спойлеров
  language.rs    язык ответов
  ptt_hid.rs     push-to-talk с задних кнопок Deck через hidraw
  server.rs      HTTP (статика UI) + WebSocket событий
  protocol.rs    JSON-протокол ядро ↔ UI
ui/src/          аватар (canvas, слоёный портрет), WebSocket-клиент, интерфейс
ui/public/avatar слои портрета (собирает tools/avatar/build_assets.py)
decky/src/       плагин Decky: панель Quick Access, выбор кнопки PTT
deploy/deck/     сборка в Docker, сервис systemd, установка плагина
```

## Roadmap

1. Перебивать Дикси голосом в режиме wake (нужно эхоподавление)
