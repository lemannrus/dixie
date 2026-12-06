#!/usr/bin/env bash
# Download the Russian keyword-spotting model for the "Дикси" wake word into
# models/kws-ru (default) or the directory given as $1.
set -euo pipefail
DEST="${1:-$(cd "$(dirname "$0")/.." && pwd)/models/kws-ru}"
NAME=sherpa-onnx-streaming-zipformer-small-ru-vosk-int8-2025-08-16
URL="https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/$NAME.tar.bz2"
if [[ -f "$DEST/encoder.int8.onnx" ]]; then
  echo "wake model already in $DEST"; exit 0
fi
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
echo "==> $URL"
curl -fL --progress-bar -o "$TMP/m.tar.bz2" "$URL"
tar xjf "$TMP/m.tar.bz2" -C "$TMP"
mkdir -p "$DEST"
cp "$TMP/$NAME"/{encoder.int8.onnx,decoder.onnx,joiner.int8.onnx,tokens.txt} "$DEST/"
echo "wake model -> $DEST"
