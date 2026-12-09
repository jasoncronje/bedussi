#!/usr/bin/env bash
# Build bedussi-hub for the hub and run it there in shadow mode.
# Shadow mode only reads the hub's NATS bus; Eight Sleep's software keeps
# running the bed. Undo with tools/hub/remove-shadow.sh.
#
#   HUB=192.168.1.50 tools/hub/install-shadow.sh
set -euo pipefail
HUB="${HUB:-192.168.1.50}"
KEY="${KEY:-$HOME/.ssh/bedussi_pod}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
ssh_hub() { ssh -i "$KEY" -p 8822 -o ConnectTimeout=10 "root@$HUB" "$@"; }

cargo build -p bedussi-hub --release --target aarch64-unknown-linux-musl -j 2 \
  --manifest-path "$ROOT/Cargo.toml"
BIN="$ROOT/target/aarch64-unknown-linux-musl/release/bedussi-hub"

# The hub's sshd has no SFTP, so copy through cat.
ssh_hub 'mkdir -p /persistent/bedussi/bin && cat > /persistent/bedussi/bin/bedussi-hub.new && chmod 755 /persistent/bedussi/bin/bedussi-hub.new' < "$BIN"
ssh_hub 'cat > /etc/systemd/system/bedussi-hub.service' < "$ROOT/tools/hub/bedussi-hub.service"
ssh_hub 'mv /persistent/bedussi/bin/bedussi-hub.new /persistent/bedussi/bin/bedussi-hub &&
  systemctl daemon-reload && systemctl enable bedussi-hub.service >/dev/null 2>&1 &&
  systemctl restart bedussi-hub.service && sleep 2 &&
  systemctl is-active bedussi-hub.service'
echo "Health: curl http://$HUB:8790/v1/health"
echo "Token:  ssh -i $KEY -p 8822 root@$HUB cat /persistent/bedussi/token"
