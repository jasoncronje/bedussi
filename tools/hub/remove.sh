#!/usr/bin/env bash
# Remove bedussi-hub from the hub, restoring Eight Sleep's dac first.
# Keeps the TLS identity and paired phones unless PURGE=1.
set -euo pipefail
source "$(dirname "$0")/_hub.sh"
"$(dirname "$0")/restore.sh" || true
ssh_hub "
  systemctl disable --now bedussi-hub.service 2>/dev/null || true
  rm -f /etc/systemd/system/bedussi-hub.service
  systemctl daemon-reload
  rm -rf /persistent/bedussi/bin /persistent/bedussi/mode
  [ '${PURGE:-0}' = 1 ] && rm -rf /persistent/bedussi || true
  echo removed"
