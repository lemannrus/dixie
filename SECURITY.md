# Security Policy

## Reporting a vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.
Use [GitHub Security Advisories](https://github.com/lemannrus/dixie/security/advisories/new) to report them privately.

## Security model

Dixie runs locally on your Steam Deck and handles sensitive data (your Gemini API key, microphone audio, and on-demand screenshots):

- **API key storage:** saved locally at `~/.config/dixie/gemini_key` with `0600` permissions; never echoed back in full (only the last 4 characters `…abcd`).
- **Local WebSocket & HTTP (`127.0.0.1:7777`):** bound to loopback only with origin checks (`core/src/server.rs`), so arbitrary websites cannot connect to the core or read screenshots/transcripts.
- **Phone pairing server (port `7778`):** started only while the QR code is open, uses a random single-use token, and shuts down automatically after the key is submitted or after 10 minutes. Note that it runs over plain HTTP on your local Wi-Fi — on untrusted networks, enter the key directly on the Deck instead.
- **Audio & screenshots:** in wake-word mode, keyword detection runs offline on the Deck; audio is sent to Google's Gemini Live API only after activation. Screenshots are captured only when Dixie calls `take_screenshot`.
