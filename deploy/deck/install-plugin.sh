#!/usr/bin/env bash
# Install the Dixie Decky plugin. Run once with sudo:  sudo ~/dixie/install-plugin.sh
# Afterwards the plugin folder belongs to `deck`, so updates don't need sudo.
set -euo pipefail
SRC="$(cd "$(dirname "$0")" && pwd)/decky-plugin"
DEST="/home/deck/homebrew/plugins/Dixie"
if [ "$(id -u)" -ne 0 ]; then
  echo "Run with sudo: sudo $0"; exit 1
fi
mkdir -p "$DEST"
cp -R "$SRC"/. "$DEST"/
chown -R deck:deck "$DEST"
systemctl restart plugin_loader
echo "Dixie plugin installed to $DEST, Decky restarted."
