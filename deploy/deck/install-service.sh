#!/usr/bin/env bash
# Run Dixie in the background in both Desktop and Gaming Mode (systemd user service).
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p ~/.config/systemd/user
cp dixie.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now dixie.service
echo "Dixie service started. Logs: journalctl --user -u dixie -f"
