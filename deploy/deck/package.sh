#!/usr/bin/env bash
# Assemble dist/Dixie.zip (the Decky plugin with the core inside) from built parts:
# ui/dist, decky/dist, models/kws-ru and the core binary given as $1.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
CORE="${1:?usage: package.sh path/to/dixie}"
cd "$ROOT"
STAGE="$ROOT/dist/Dixie"
rm -rf "$STAGE" "$ROOT/dist/Dixie.zip" && mkdir -p "$STAGE/bin/models"
cp -R decky/dist decky/main.py decky/plugin.json decky/package.json "$STAGE/"
cp LICENSE THIRD_PARTY.md "$STAGE/"
rm -f "$STAGE/dist/index.js.map"
cp "$CORE" "$STAGE/bin/dixie"
cp -R ui/dist "$STAGE/bin/ui"
cp -R models/kws-ru "$STAGE/bin/models/"
(cd "$ROOT/dist" && zip -qr -X Dixie.zip Dixie)
# Bundle only the files needed to install Brave. Pairing material stays on the Deck.
BRAVE_ZIP="$ROOT/dist/Dixie-Brave.zip"
rm -f "$BRAVE_ZIP"
zip -q -X "$BRAVE_ZIP" brave/{README.md,install.py,manifest.json,worker.js,actions.js} LICENSE
ls -lh "$ROOT/dist/Dixie.zip" "$BRAVE_ZIP"
