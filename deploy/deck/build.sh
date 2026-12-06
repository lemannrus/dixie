#!/usr/bin/env bash
# Build a Steam Deck bundle on any machine with Docker: dist/dixie-deck.tar.gz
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

echo "==> Bundle"
STAGE="$ROOT/dist/dixie"
rm -rf "$STAGE" && mkdir -p "$STAGE"
cp target/deck/release/dixie "$STAGE/"
cp -R ui/dist "$STAGE/ui"
mkdir -p "$STAGE/models" && cp -R models/kws-ru "$STAGE/models/"
cp .env.example deploy/deck/run.sh deploy/deck/dixie.service deploy/deck/install-service.sh deploy/deck/install-plugin.sh "$STAGE/"
mkdir -p "$STAGE/decky-plugin"
cp -R decky/dist decky/plugin.json decky/package.json decky/LICENSE "$STAGE/decky-plugin/"
rm -f "$STAGE/decky-plugin/dist/index.js.map"
tar -C "$ROOT/dist" -czf "$ROOT/dist/dixie-deck.tar.gz" dixie
ls -lh "$ROOT/dist/dixie-deck.tar.gz"
