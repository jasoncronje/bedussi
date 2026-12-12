# Shared by the tools/hub scripts. Source it.
# The hub's address: $HUB, else tools/hub/.hub-address (git-ignored, one line).
HUB="${HUB:-$(cat "$(dirname "${BASH_SOURCE[0]}")/.hub-address" 2>/dev/null)}"
: "${HUB:?set HUB or write the hub address to tools/hub/.hub-address}"
KEY="${KEY:-$HOME/.ssh/bedussi_pod}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
ssh_hub() { ssh -i "$KEY" -p 8822 -o ConnectTimeout=10 "root@$HUB" "$@"; }
source "$ROOT/tools/hub/_build.sh"

# Stops a script when free-sleep is running or enabled on the hub. free-sleep
# serves dac.sock too, and takes it back every time it starts, so Bedussi in
# control mode (or Eight Sleep's dac, which install and restore turn back on)
# would fight it over the bed. tools/hub/migrate.sh moves a free-sleep hub
# over (docs/migrating-from-free-sleep.md).
refuse_if_free_sleep() {
  [ -n "${MIGRATING:-}" ] && return 0  # migrate.sh switches free-sleep off itself
  ssh_hub 'if systemctl is-active --quiet free-sleep.service || systemctl is-enabled --quiet free-sleep.service 2>/dev/null; then
    echo "free-sleep is running or enabled on this hub (free-sleep.service)." >&2
    echo "Bedussi and free-sleep would both try to run the bed, so nothing was changed." >&2
    echo "To move from free-sleep to Bedussi: tools/hub/migrate.sh (docs/migrating-from-free-sleep.md)." >&2
    exit 3
  fi'
}

# Remote shell: lock_root PART puts the eMMC root at $LOWER back to read-only.
# Right after a write, `mount -o remount,ro` can fail with "mount point is
# busy" for a moment (seen 2026-12-12; it worked by hand later), so it retries
# for 10 s. If it still fails it warns and carries on: the root goes back to
# read-only at the next reboot. Never stops the calling script.
LOCK_ROOT='lock_root() {
  sync
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    if mount -o remount,ro $LOWER 2>/dev/null; then blockdev --setro "$1"; return 0; fi
    sleep 1
  done
  echo "warning: $LOWER is still read-write (busy); it goes back to read-only at the next reboot." >&2
  echo "  To retry: mount -o remount,ro $LOWER && blockdev --setro $1" >&2
  return 0
}'

# Make Bedussi survive a reboot (docs/notes/storage.md). The Pod's / and
# /persistent are overlays on a RAM pool, so:
# - /persistent/bedussi is bind-mounted from the card (persistent-bedussi.mount),
# - the units in tools/hub/boot go to the eMMC root (written only when they
#   differ, unlocked just for the copy) and to the live /etc,
# - on the first run, what is in the RAM copy of /persistent/bedussi moves to
#   the card, with the hub stopped for those few seconds.
# Idempotent; install.sh runs it every time.
persist_hub() {
  COPYFILE_DISABLE=1 tar --no-xattrs --no-mac-metadata -C "$ROOT/tools/hub/boot" -cf - . | ssh_hub 'set -e
    src=$(mktemp -d); tar -C "$src" -xf -
    put() {  # $1: a systemd/system directory
      mkdir -p "$1/dac.service.d" "$1/multi-user.target.wants"
      cp "$src"/bedussi-hub.service "$src"/bedussi-rollback.service "$src"/bedussi-recover.sh "$src"/bedussi-dir.service "$src"/persistent-bedussi.mount "$1/"
      cp "$src"/dac.service.d/bedussi.conf "$1/dac.service.d/"
      ln -sfn ../bedussi-hub.service "$1/multi-user.target.wants/bedussi-hub.service"
      ln -sfn ../persistent-bedussi.mount "$1/multi-user.target.wants/persistent-bedussi.mount"
    }
    same() {  # $1: a systemd/system directory
      for f in bedussi-hub.service bedussi-rollback.service bedussi-recover.sh bedussi-dir.service persistent-bedussi.mount dac.service.d/bedussi.conf; do
        cmp -s "$src/$f" "$1/$f" || return 1
      done
      [ -L "$1/multi-user.target.wants/bedussi-hub.service" ] && [ -L "$1/multi-user.target.wants/persistent-bedussi.mount" ]
    }
    LOWER=/overlay/lower/root
    if [ -d $LOWER/etc/systemd/system ] && ! same $LOWER/etc/systemd/system; then
      dev=$(awk -v m=$LOWER "\$5 == m {print \$3}" /proc/self/mountinfo)
      part=/dev/$(sed -n "s/^DEVNAME=//p" /sys/dev/block/$dev/uevent)
'"$LOCK_ROOT"'
      trap "lock_root $part" EXIT  # relock even if the copy fails
      blockdev --setrw "$part"; mount -o remount,rw $LOWER
      put $LOWER/etc/systemd/system
      trap - EXIT; lock_root "$part"
      echo "boot units written to the eMMC root ($part)"
    fi
    put /etc/systemd/system
    # The old RAM-only dac mask; the drop-in replaces it. Kept while
    # free-sleep is installed: free-sleep masks dac itself, and in shadow
    # mode the drop-in would let dac start next to free-sleep after a
    # reboot. migrate.sh lifts that mask once free-sleep is stopped.
    if [ ! -e /etc/systemd/system/free-sleep.service ] \
      && [ "$(readlink /etc/systemd/system/dac.service 2>/dev/null)" = /dev/null ]; then
      rm -f /etc/systemd/system/dac.service
    fi
    systemctl daemon-reload
    if ! mountpoint -q /overlay/lower/persistent; then
      # No RAM overlay (older firmware, as on many free-sleep hubs): / and
      # /persistent are the card already, so the units and folder written
      # above survive a reboot, and the two card units skip themselves.
      mkdir -p /persistent/bedussi
      sync
    elif ! mountpoint -q /persistent/bedussi; then
      systemctl stop bedussi-hub.service 2>/dev/null || true
      mkdir -p /overlay/lower/persistent/bedussi
      if [ -d /persistent/bedussi ]; then cp -a /persistent/bedussi/. /overlay/lower/persistent/bedussi/; fi
      sync
      systemctl start persistent-bedussi.mount
      echo "/persistent/bedussi now on the card"
      if [ -x /persistent/bedussi/bin/bedussi-hub ]; then systemctl start bedussi-hub.service; fi
    fi
    mountpoint -q /persistent/bedussi || ! mountpoint -q /overlay/lower/persistent
    rm -rf "$src"'
}

# On the hub: true when Bedussi's folder survives a reboot. With the RAM
# overlay that takes the bind mount from the card; without it, /persistent is
# the card.
ON_CARD='{ mountpoint -q /persistent/bedussi || ! mountpoint -q /overlay/lower/persistent; }'

