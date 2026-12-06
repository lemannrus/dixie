#!/usr/bin/env bash
# Launch Dixie on the Steam Deck. Put your key in .env next to this script.
set -euo pipefail
cd "$(dirname "$0")"
if [ ! -f .env ]; then
  cp .env.example .env
  echo "Created .env — put GEMINI_API_KEY into $(pwd)/.env and run again."
  exit 1
fi
export DIXIE_UI_DIR="${DIXIE_UI_DIR:-ui}"
exec ./dixie
