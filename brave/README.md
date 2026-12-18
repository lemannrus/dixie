# Voice control for Brave and Google Chrome on Steam Deck

[Install Dixie v0.3.0 or later](https://github.com/lemannrus/dixie#install) and configure the browsers you use. Chrome uses the SteamOS accessibility interface. Brave uses the extension in this directory. The installer and extension are separate from `Dixie.zip`.

## Which browser opens?

1. Name Brave or Chrome to choose it for this command.
2. Otherwise Dixie checks Gamescope input and graphics focus, including while Steam’s keyboard is open. A single open browser wins.
3. When neither browser is open or both are in the background, Dixie defaults to Brave. If you configured only Chrome, ask for Chrome by name to launch it.

“Search Google” selects the search engine. If a browser cannot handle a request, Dixie reports the failure without sending the request to the other profile.

## Find the shortcut ID

Add the regular Flatpak browser to Steam as a non-Steam game. Launch that shortcut in Game Mode. While the browser is in front, run this command as the Deck user in a terminal connected to that session, for example via SSH.

```sh
DISPLAY=:0 xprop -root GAMESCOPE_FOCUSED_APP_GFX
```

Use the decimal number after `=` in place of `APP_ID` below. A non-Steam shortcut ID is between 2147483648 and 4294967295. If you see `769`, return to the browser from the Steam menu. Use a separate ID for each browser. Do not use a site-specific shortcut such as X or YouTube TV. Repeat setup after recreating a shortcut.

## Brave

1. Download [Dixie-Brave.zip](https://github.com/lemannrus/dixie/releases/latest/download/Dixie-Brave.zip) and extract it on the Deck, or use the `brave/` directory from the source tree. From the extracted `brave/` directory run `python3 install.py APP_ID` as the Deck user.
2. In the Brave shortcut’s Steam properties, add the printed `--load-extension=...` argument after `com.brave.Browser` and before any file-forwarding markers. Preserve existing Flatpak arguments.
3. Fully exit Brave, restart the Dixie core from the panel and relaunch Brave from Steam. Ask “Dixie, open example.org in Brave.” Then ask “What does this page say?”

To update the extension, repeat the installer with the same ID and relaunch Brave. The installer reuses the pairing key. Keep `~/.config/dixie/brave.json` and `~/.var/app/com.brave.Browser/config/dixie-brave/pair.json` private. The Manifest V3 worker uses the default `ws://127.0.0.1:7777/brave` endpoint. Both sides verify an HMAC challenge. The manifest’s public key fixes the extension ID. It is safe to distribute the manifest.

## Google Chrome

1. Install the regular `com.google.Chrome` Flatpak. Add `--force-renderer-accessibility` after the app ID in the Steam shortcut’s launch options, before file-forwarding markers. The adapter requires the session accessibility bus, PyGObject with AT-SPI, `xdotool` and `xprop`.
2. Save the **Chrome** shortcut ID as the Deck user. Replace `APP_ID` before running these commands.

   ```sh
   mkdir -p ~/.config/dixie
   printf '%s\n' APP_ID > ~/.config/dixie/chrome-appid
   ```

3. Fully exit Chrome, restart Dixie and launch Chrome again. Ask “Dixie, open example.org in Chrome.” Then ask “Summarize this page.”

Chrome needs no extension or developer mode. The adapter expects Gamescope on `:0` and the game window on `:1`. Opening a tab in a background browser can leave Steam focus unchanged. To read a page or control a tab, bring a regular Chrome window to the foreground and close any dialogs. Reading by tab number selects that tab. If navigation works but reading fails, check the accessibility bus and the launch flag.

## Disable browser control

- **Brave** — remove the added launch argument, exit Brave and move `~/.config/dixie/brave.json` out of the configuration directory. Remove the `dixie-brave` extension directory if you no longer need it.
- **Chrome** — move `~/.config/dixie/chrome-appid` out of the configuration directory and remove the accessibility flag if nothing else uses it.

Restart Dixie after changing the files. Browser profiles and bookmarks stay in place.

## Using it

- “Дикси, открой Reddit в Brave.” Sites and searches open in new tabs.
- “Дикси, покажи в Google обзоры Steam Deck OLED.” For spoken answers without opening a tab, ask a factual question.
- “Какие ссылки на странице?” Then “Открой вторую ссылку.” Google results are selected by linked headings. On other pages article and main links come first. A page that changes between commands may change the numbering.
- “Кратко перескажи статью по-русски.” “Прочитай дальше.” “Что сейчас видно на странице?” Text is returned in chunks of up to 12,000 characters.
- “Найди на странице слово Linux.” “Прокрути вниз.” “Вернись назад.” “Увеличь масштаб.”
- “Какие вкладки открыты?” “Переключись на третью вкладку.” “Сравни статьи в первой и второй вкладке.” “Закрой текущую вкладку.”
- “Поставь видео на паузу.” “Выключи звук вкладки.” Some players require a tap.

## Privacy and limits

The user can ask the assistant to send text, headings, link labels or tab titles to Gemini Live. A signed-in site can include personal information in ordinary page text. Keep sensitive pages out of these requests. The extension skips form values and editable regions. It cannot use private windows. It filters internal pages, common local address forms and some account screens. These filters cannot detect all sensitive content, downloads, redirects or side effects of visiting a URL. There is no general form submission, arbitrary script, payment or password entry command. The normal Dixie transcript and conversation memory settings still apply to spoken answers.

For security, a web reading result cannot authorize further non-reading tool calls in the same user turn. Request the next action separately. Documents rendered as canvas, embedded frames, native PDF viewers, protected browser pages and captchas may need manual interaction. Public pages must have a readable DOM. Voice navigation controls the most recently focused ordinary Brave window. The extension does not take over Chrome shortcuts for X or YouTube.

## Verification

From the source checkout’s `brave/` directory, run `node --test test.cjs` for URL and behavior tests. Run `python3 smoke.py` on SteamOS with Brave installed for a disposable headless test profile, synthetic site and local authenticated test server. Add `--online` for a Google query that checks for organic results or a manual verification screen. Neither test needs a Gemini key.
