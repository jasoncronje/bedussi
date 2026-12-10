#!/usr/bin/env bash
# Give the bed back to Eight Sleep's software: bedussi-hub returns to shadow
# mode and dac.service is unmasked and started. frank keeps the bed as it is
# during the switch, then follows the Eight Sleep app again.
set -euo pipefail
source "$(dirname "$0")/_hub.sh"
refuse_if_free_sleep
ssh_hub 'set -e
  echo shadow > /persistent/bedussi/mode
  sync
  if systemctl is-enabled --quiet bedussi-hub.service 2>/dev/null; then systemctl restart bedussi-hub.service; fi
  rm -f /persistent/deviceinfo/dac.sock
  systemctl unmask dac.service >/dev/null 2>&1
  systemctl start dac.service
  for i in $(seq 1 90); do
    if journalctl -u dac --since "-100s" --no-pager -o cat | grep -q "franken connected"; then
      echo "Eight Sleep is in control again: frank connected to dac after ${i}s"; exit 0
    fi
    sleep 1
  done
  echo "dac started but frank has not connected yet; check: journalctl -u dac"; exit 1'
