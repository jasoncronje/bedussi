#!/usr/bin/env bash
# Show a one-time pairing QR code (valid 10 minutes) for a new phone.
# Prints the URL too; with qrencode installed (brew install qrencode) the QR
# is drawn in the terminal.
set -euo pipefail
source "$(dirname "$0")/_hub.sh"
out="$(ssh_hub /persistent/bedussi/bin/bedussi-hub pair --host "$HUB")"
url="$(printf '%s' "$out" | python3 -c 'import json,sys; print(json.load(sys.stdin)["url"])')"
if command -v qrencode >/dev/null; then qrencode -t ansiutf8 "$url"; fi
echo "$url"
