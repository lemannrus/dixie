#!/usr/bin/env bash
# Launch Dixie on the Steam Deck. The Gemini key is entered in the Decky panel
# (saved to ~/.config/dixie/gemini_key) or put into .env next to this script.
set -euo pipefail
cd "$(dirname "$0")"
if [ ! -f .env ]; then
  cp .env.example .env
  echo "Created $(pwd)/.env with defaults. Enter the Gemini key in the Decky panel (or GEMINI_API_KEY in .env)."
fi
export DIXIE_UI_DIR="${DIXIE_UI_DIR:-ui}"
exec ./dixie
