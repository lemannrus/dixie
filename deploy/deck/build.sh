#!/usr/bin/env bash
# Build the Decky plugin zip on any machine with Docker: dist/Dixie.zip
# Install it on the Deck: Decky settings -> Developer -> Install Plugin from ZIP.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

echo "==> UI"
(cd ui && npm ci --silent && npm run build --silent)

echo "==> Decky plugin"
(cd decky && pnpm install --frozen-lockfile --silent && pnpm run build >/dev/null)

echo "==> Rust (linux/amd64 in Docker; first run is slow under emulation)"
docker build --platform linux/amd64 -t dixie-deck-builder deploy/deck
docker run --rm --platform linux/amd64 \
  -v "$ROOT":/src \
  -v dixie-cargo-registry:/usr/local/cargo/registry \
  -e CARGO_TARGET_DIR=/src/target/deck \
  dixie-deck-builder cargo build --release --locked

echo "==> Wake word model"
./deploy/fetch-wake-model.sh

echo "==> Plugin zip"
STAGE="$ROOT/dist/Dixie"
rm -rf "$STAGE" "$ROOT/dist/Dixie.zip" && mkdir -p "$STAGE/bin/models"
cp -R decky/dist decky/main.py decky/plugin.json decky/package.json decky/LICENSE "$STAGE/"
rm -f "$STAGE/dist/index.js.map"
cp target/deck/release/dixie "$STAGE/bin/"
cp -R ui/dist "$STAGE/bin/ui"
cp -R models/kws-ru "$STAGE/bin/models/"
(cd "$ROOT/dist" && zip -qr -X Dixie.zip Dixie)
ls -lh "$ROOT/dist/Dixie.zip"
