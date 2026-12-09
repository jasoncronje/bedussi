#!/usr/bin/env bash
# Show a one-time pairing QR code (valid 10 minutes) for a new phone.
# Prints the URL, and the short code plus certificate check value for typing
# the hub in by hand. With qrencode installed (brew install qrencode) the QR
# is drawn in the terminal.
set -euo pipefail
source "$(dirname "$0")/_hub.sh"
out="$(ssh_hub /persistent/bedussi/bin/bedussi-hub pair --host "$HUB")"
field() { printf '%s' "$out" | python3 -c 'import json,sys; print(json.load(sys.stdin)[sys.argv[1]])' "$1"; }
url="$(field url)"
fp="$(field fingerprint | tr 'a-f' 'A-F')"
if command -v qrencode >/dev/null; then qrencode -t ansiutf8 "$url"; fi
echo "$url"
echo "Address $(field host):$(field port) · code $(field shortCode) · check ${fp:0:4} ${fp:4:4}"
