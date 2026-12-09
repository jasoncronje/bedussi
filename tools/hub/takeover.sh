#!/usr/bin/env bash
# Hand the bed to Bedussi: stop Eight Sleep's dac (its drop-in keeps it off
# across reboots while the mode is control) and run bedussi-hub in control mode, serving frank's
# dac.sock. frank keeps the bed as it is during the switch.
# Undo with tools/hub/restore.sh.
#
# While in control mode the Eight Sleep app cannot control the Pod, and
# Capybara (audio, cloud agent) loses its link to dac.
set -euo pipefail
source "$(dirname "$0")/_hub.sh"
ssh_hub 'set -e
  test -x /persistent/bedussi/bin/bedussi-hub || { echo "bedussi-hub is not installed; run tools/hub/install.sh"; exit 1; }
  mountpoint -q /persistent/bedussi || { echo "Bedussi is not on the card yet; run tools/hub/install.sh"; exit 1; }
  echo control > /persistent/bedussi/mode
  sync
  systemctl stop dac.service
  systemctl restart bedussi-hub.service
  for i in $(seq 1 60); do
    if journalctl -u bedussi-hub --since "-70s" --no-pager -o cat | grep -q "frank connected"; then
      echo "Bedussi is in control: frank connected after ${i}s"; exit 0
    fi
    sleep 1
  done
  echo "frank has not connected yet (it retries every 20-30 s); check: journalctl -u bedussi-hub"; exit 1'
