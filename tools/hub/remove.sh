#!/usr/bin/env bash
# Remove bedussi-hub from the hub, restoring Eight Sleep's dac first.
# Keeps the TLS identity and paired phones unless PURGE=1.
set -euo pipefail
source "$(dirname "$0")/_hub.sh"
"$(dirname "$0")/restore.sh" || true
ssh_hub "
  set -e
  # The rollback unit first: it may be waiting to start a failed hub again.
  systemctl stop bedussi-rollback.service 2>/dev/null || true
  systemctl stop bedussi-hub.service 2>/dev/null || true
  rm -rf /persistent/bedussi/bin /persistent/bedussi/mode
  [ '${PURGE:-0}' = 1 ] && rm -rf /persistent/bedussi/* || true
  sync
  systemctl stop persistent-bedussi.mount 2>/dev/null || true
  units='bedussi-hub.service bedussi-rollback.service bedussi-recover.sh bedussi-dir.service persistent-bedussi.mount dac.service.d/bedussi.conf multi-user.target.wants/bedussi-hub.service multi-user.target.wants/persistent-bedussi.mount'
  LOWER=/overlay/lower/root
  if [ -e \$LOWER/etc/systemd/system/bedussi-hub.service ]; then
    dev=\$(awk -v m=\$LOWER '\$5 == m {print \$3}' /proc/self/mountinfo)
    part=/dev/\$(sed -n 's/^DEVNAME=//p' /sys/dev/block/\$dev/uevent)
$LOCK_ROOT
    trap \"lock_root \$part\" EXIT  # relock even if a removal fails
    blockdev --setrw \$part; mount -o remount,rw \$LOWER
    for u in \$units; do rm -f \$LOWER/etc/systemd/system/\$u; done
    trap - EXIT; lock_root \$part
  fi
  for u in \$units; do rm -f /etc/systemd/system/\$u; done
  systemctl daemon-reload
  echo removed"
