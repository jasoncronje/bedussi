#!/usr/bin/env bash
# Stop and remove bedussi-hub from the hub. Keeps the API token unless
# KEEP_TOKEN=0, so paired phones keep working after a reinstall.
#
#   HUB=192.168.1.50 tools/hub/remove-shadow.sh
set -euo pipefail
HUB="${HUB:-192.168.1.50}"
KEY="${KEY:-$HOME/.ssh/bedussi_pod}"
ssh -i "$KEY" -p 8822 -o ConnectTimeout=10 "root@$HUB" "
  systemctl disable --now bedussi-hub.service 2>/dev/null || true
  rm -f /etc/systemd/system/bedussi-hub.service
  systemctl daemon-reload
  rm -rf /persistent/bedussi/bin
  [ '${KEEP_TOKEN:-1}' = 0 ] && rm -f /persistent/bedussi/token || true
  echo removed"
