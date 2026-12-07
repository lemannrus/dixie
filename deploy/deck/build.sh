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
./deploy/deck/package.sh target/deck/release/dixie
