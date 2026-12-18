# Security Policy

## Reporting a vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.
Use [GitHub Security Advisories](https://github.com/lemannrus/dixie/security/advisories/new) to report them privately.

## Security model

Dixie runs locally on your Steam Deck and handles sensitive data (your Gemini API key, microphone audio, and on-demand screenshots):

- **API key storage:** saved locally at `~/.config/dixie/gemini_key` with `0600` permissions; never echoed back in full (only the last 4 characters `…abcd`).
- **Local WebSocket & HTTP (`127.0.0.1:7777`):** bound to loopback only with origin checks (`core/src/server.rs`), so arbitrary websites cannot connect to the core or read screenshots/transcripts.
- **Phone pairing server (port `7778`):** started only while the QR code is open, uses a random single-use token, and shuts down automatically after the key is submitted or after 10 minutes. Note that it runs over plain HTTP on your local Wi-Fi — on untrusted networks, enter the key directly on the Deck instead.
- **Audio & screenshots:** in wake-word mode, keyword detection runs offline on the Deck; audio is sent to Google's Gemini Live API only after activation. Screenshots are captured on request through the panel or the `take_screenshot` tool.

## Browser and device controls

- **Brave.** The optional extension can read ordinary HTTP and HTTPS tabs. The core registers `/brave` on loopback when paired. It checks the extension origin and both sides authenticate with HMAC. The manifest includes a public key for a stable extension ID. Never publish `pair.json` or `brave.json`. If either leaks, remove both files, repeat [pairing](brave/README.md#brave) and restart both applications.
- **Chrome.** The embedded adapter uses the session accessibility bus to inspect the foreground regular Chrome window and send input. This requires browser accessibility access. It does not open a remote debugging port.
- **Web content.** Page text, titles and links can contain personal data or misleading instructions. Dixie treats reading results as untrusted and restricts further actions until fresh user input. This cannot guarantee that every sensitive page, redirect or link is safe. Avoid private documents and account pages.
- **SteamOS.** Device commands run as the Deck user. The helper uses Decky’s existing loopback Steam UI interface for display, performance and power commands. Keep this interface private. Requested device data, including an active Wi-Fi network name, can go to Gemini Live.
- **Confirmation.** Shutdown, restart and Wi-Fi off require a [separate spoken response](docs/deck-controls.md#shutdown-restart-and-wi-fi-off). Dixie binds the request to one action and one of seven languages. The core checks the spoken reply against a local phrase for that language. This check cannot authenticate the speaker. Nearby voices may be picked up. Sleep and ordinary setting changes do not have this extra step.
