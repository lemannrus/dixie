# Third-party components

Dixie itself is MIT-licensed (see `LICENSE`). The plugin zip also contains:

| Component | Where | License | Source |
|---|---|---|---|
| Vosk small streaming Russian model (zipformer, int8, converted by sherpa-onnx) | `bin/models/kws-ru` | Apache-2.0 | [alphacep/vosk-model-small-streaming-ru](https://huggingface.co/alphacep/vosk-model-small-streaming-ru), [k2-fsa/sherpa-onnx releases](https://github.com/k2-fsa/sherpa-onnx/releases/tag/asr-models) |
| sherpa-onnx | linked into `bin/dixie` | Apache-2.0 | [k2-fsa/sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) |
| ONNX Runtime | linked into `bin/dixie` | MIT | [microsoft/onnxruntime](https://github.com/microsoft/onnxruntime) |
| Rust crates (tokio, axum, rustls, ring, image, …) | linked into `bin/dixie` | MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0, CDLA-Permissive-2.0 and similar permissive licenses | `cargo tree` / `Cargo.lock`; each crate's license is in its `Cargo.toml` |
| @decky/ui, @decky/api | bundled into `dist/index.js` | LGPL-2.1 | [SteamDeckHomebrew/decky-frontend-lib](https://github.com/SteamDeckHomebrew/decky-frontend-lib), [SteamDeckHomebrew/decky-api](https://github.com/SteamDeckHomebrew/decky-api) |
| tslib | bundled into `dist/index.js` | 0BSD | [microsoft/tslib](https://github.com/microsoft/tslib) |

At runtime Dixie talks to Google's Gemini API with the user's own API key, under
[Google's terms](https://ai.google.dev/gemini-api/terms). Nothing is sent anywhere else
except Steam's public store API (game details, prices).
