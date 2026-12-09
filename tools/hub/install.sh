#!/usr/bin/env bash
# Build bedussi-hub and install or update it on the hub. Keeps the hub's mode
# (shadow or control), TLS identity and paired phones, all on the card so they
# survive a reboot (persist_hub in _hub.sh).
#
#   HUB=192.168.1.50 tools/hub/install.sh
set -euo pipefail
source "$(dirname "$0")/_hub.sh"
build_hub
persist_hub
# The hub's sshd has no SFTP, so copy through cat.
ssh_hub 'mkdir -p /persistent/bedussi/bin && cat > /persistent/bedussi/bin/bedussi-hub.new && chmod 755 /persistent/bedussi/bin/bedussi-hub.new' < "$BIN"
ssh_hub 'mv /persistent/bedussi/bin/bedussi-hub.new /persistent/bedussi/bin/bedussi-hub
  rm -f /persistent/bedussi/token   # v0.1 shared token, replaced by pairing
  sync
  systemctl restart bedussi-hub.service && sleep 2
  systemctl is-active bedussi-hub.service
  journalctl -u bedussi-hub -n 3 --no-pager -o cat'
