#!/usr/bin/env bash
# Move a free-sleep hub to Bedussi, or back. docs/migrating-from-free-sleep.md
#
#   tools/hub/migrate.sh [VERSION | latest | nightly | --dev]   move to Bedussi
#   tools/hub/migrate.sh --undo                                  back to free-sleep
#
# The release argument is install.sh's. IMPORT=yes or IMPORT=no answers the
# settings import question without asking, HISTORY=yes or HISTORY=no the
# health history one (no terminal: no).
#
# Moving:
#  1. Checks the hub: free-sleep is there, it's a Pod 4 (frank's socket is
#     /persistent/deviceinfo/dac.sock, from frank.sh or frank.service) and
#     frank is running. Changes nothing.
#  2. Copies free-sleep's settings and schedules to this Mac, and writes what
#     it is about to change to the hub, next to free-sleep's data
#     (free-sleep-data/bedussi-migration.json), once.
#  3. Installs Bedussi in shadow mode. free-sleep keeps running the bed.
#  4. Shows free-sleep's schedules as Bedussi profiles and asks to import them,
#     then counts its health history (sleep records, heart rate, breathing,
#     HRV) and asks to import that.
#  5. Switches: free-sleep stopped and disabled, the imports written (the
#     history from a copy of free-sleep's database, once free-sleep-stream has
#     stopped writing to it), Bedussi in control mode.
#     frank keeps the bed as it is for the few seconds in between. If frank
#     doesn't connect to Bedussi within 90 s, it switches back to free-sleep.
#
# free-sleep's files, data, firewall and SSH setup are left alone, so --undo
# can start it again: Bedussi stops, Eight Sleep's dac is masked again as
# free-sleep had it, and free-sleep is enabled and started.
set -euo pipefail
source "$(dirname "$0")/_hub.sh"
RECORD=/persistent/free-sleep-data/bedussi-migration.json
LOWDB=/persistent/free-sleep-data/lowdb
FS_DB=/persistent/free-sleep-data/free-sleep.db
STAGE=/persistent/bedussi/free-sleep-import
HUB_BIN=/persistent/bedussi/bin/bedussi-hub

# Back to free-sleep, as the record says it was.
undo() {
  ssh_hub 'set -e
    r='"$RECORD"'
    [ -e "$r" ] || { echo "No migration record ($r): this hub was not moved by migrate.sh, so nothing to undo." >&2; exit 4; }
    was() { grep -F "\"$1\": " "$r" | sed -n "s/.*\"$2\": \"\([^\"]*\)\".*/\1/p"; }
    # The rollback unit first: it may be waiting to start a failed hub again.
    systemctl stop bedussi-rollback.service 2>/dev/null || true
    systemctl stop bedussi-hub.service 2>/dev/null || true
    systemctl disable bedussi-hub.service 2>/dev/null || true
    [ -d /persistent/bedussi ] && echo shadow > /persistent/bedussi/mode
    if [ "$(was dac enabled)" = masked ]; then
      systemctl stop dac.service 2>/dev/null || true
      systemctl mask dac.service >/dev/null 2>&1
    fi
    sync
    for u in free-sleep free-sleep-stream; do
      if [ "$(was $u enabled)" = enabled ]; then systemctl enable $u.service >/dev/null 2>&1; fi
      if [ "$(was $u active)" = active ] || [ "$(was $u enabled)" = enabled ]; then systemctl start $u.service; fi
    done
    for i in $(seq 1 30); do
      if systemctl is-active --quiet free-sleep.service; then
        mv "$r" "$r.undone-$(date +%s)"; sync
        echo "free-sleep is running the bed again (after ${i}s). Bedussi is stopped; its files are still on the hub (tools/hub/remove.sh takes them off)."
        exit 0
      fi
      sleep 1
    done
    echo "free-sleep did not start; check: journalctl -u free-sleep" >&2; exit 1'
}

if [ "${1:-}" = --undo ]; then
  undo
  exit
fi

echo "Checking the hub (changes nothing)..."
rc=0
ssh_hub 'set -e
  if [ ! -e /etc/systemd/system/free-sleep.service ] && [ ! -d /home/dac/free-sleep ]; then
    echo "No free-sleep on this hub. To install Bedussi, run tools/hub/install.sh." >&2; exit 4
  fi
  if [ -e '"$RECORD"' ] && grep -qx control /persistent/bedussi/mode 2>/dev/null && ! systemctl is-active --quiet free-sleep.service; then
    echo "This hub has already moved to Bedussi. To go back: tools/hub/migrate.sh --undo"; exit 5
  fi
  # Where frank looks for dac.sock: frank.sh on older firmware, the unit
  # (Environment=DAC_SOCKET=) on newer, else what free-sleep found.
  # (set -e reaches into the pipeline: a missing frank.sh must not end it.)
  sock=$( { cat /opt/eight/bin/frank.sh || true; systemctl show -p Environment frank.service || true; } 2>/dev/null \
    | sed -n "s/.*DAC_SOCKET=\([^ \"]*dac\.sock\).*/\1/p" | head -n 1)
  [ -n "$sock" ] || sock=$(cat /persistent/free-sleep-data/dac_sock_path.txt 2>/dev/null || true)
  if [ "$sock" != /persistent/deviceinfo/dac.sock ]; then
    echo "frank uses ${sock:-an unknown socket}, not the Pod 4 socket /persistent/deviceinfo/dac.sock. Bedussi supports only the Pod 4. Nothing was changed." >&2; exit 6
  fi
  if ! pgrep -x frankenfirmware >/dev/null && ! pgrep -x frank >/dev/null && ! pgrep -x frank.sh >/dev/null; then
    echo "frank is not running, so Bedussi could not run the bed. Nothing was changed." >&2; exit 7
  fi
  echo "free-sleep: $(systemctl is-active free-sleep.service 2>/dev/null || true), Eight Sleep dac: $(systemctl is-enabled dac.service 2>/dev/null || true), frank running."' || rc=$?
case $rc in
  0) ;;
  5) exit 0 ;;
  *) exit "$rc" ;;
esac

# free-sleep's settings, on this Mac: a backup, and what the import reads.
backup="${XDG_CACHE_HOME:-$HOME/Library/Caches}/bedussi/free-sleep-backup/$(date +%Y%m%d-%H%M%S)"
mkdir -p "$backup"
for f in settingsDB.json schedulesDB.json; do
  ssh_hub "cat $LOWDB/$f 2>/dev/null" > "$backup/$f" || true
  [ -s "$backup/$f" ] || rm -f "$backup/$f"
done
echo "free-sleep's settings backed up to $backup"

# What is about to change, written once: a second run after a failed one
# keeps the state from before the first.
ssh_hub 'set -e
  r='"$RECORD"'
  [ -e "$r" ] && { echo "Migration record already there; keeping it."; exit 0; }
  {
    echo "{"
    echo "  \"at\": \"$(date -u +%Y-%m-%dT%H:%M:%SZ)\","
    for u in free-sleep free-sleep-stream dac frankenfirmware; do
      echo "  \"$u\": {\"enabled\": \"$(systemctl is-enabled $u.service 2>/dev/null)\", \"active\": \"$(systemctl is-active $u.service 2>/dev/null)\"},"
    done
    echo "  \"bedussi\": \"$(test -x '"$HUB_BIN"' && echo installed || echo new)\""
    echo "}"
  } > "$r.tmp"
  mv "$r.tmp" "$r"; sync
  echo "Wrote $r"'

echo "Installing Bedussi in shadow mode; free-sleep keeps running the bed..."
MIGRATING=1 "$ROOT/tools/hub/install.sh" "$@"

# The import: shown first, saved during the switch.
import_cmd=true
if [ -e "$backup/settingsDB.json" ] && [ -e "$backup/schedulesDB.json" ]; then
  ssh_hub "mkdir -p $STAGE"
  for f in settingsDB.json schedulesDB.json; do ssh_hub "cat > $STAGE/$f" < "$backup/$f"; done
  files="$STAGE/settingsDB.json $STAGE/schedulesDB.json"
  echo
  echo "free-sleep's settings as Bedussi profiles:"
  if ssh_hub "$HUB_BIN import-free-sleep --dir /persistent/bedussi $files" | sed 's/^/  /'; then
    answer="${IMPORT:-}"
    if [ -z "$answer" ] && [ -t 0 ]; then
      read -r -p "Import these into Bedussi? [y/N] " answer
    fi
    case "$answer" in
      y | Y | yes) import_cmd="$HUB_BIN import-free-sleep --write --dir /persistent/bedussi $files >/dev/null || [ \$? = 3 ]" ;;
      *) echo "Not importing. Set up profiles in the app." ;;
    esac
  else
    echo "Couldn't read free-sleep's settings; not importing. Set up profiles in the app."
  fi
else
  echo "free-sleep's settings weren't found; nothing to import. Set up profiles in the app."
fi

# Health history: counted now, written during the switch. Bedussi reads a
# copy of free-sleep's database and never changes the original.
history_cmd=true
if ssh_hub "test -s $FS_DB"; then
  echo
  echo "free-sleep's health history:"
  if ssh_hub "$HUB_BIN import-free-sleep-history --dir /persistent/bedussi $FS_DB" | sed 's/^/  /'; then
    answer="${HISTORY:-}"
    if [ -z "$answer" ] && [ -t 0 ]; then
      read -r -p "Import this history into Bedussi? [y/N] " answer
    fi
    case "$answer" in
      y | Y | yes) history_cmd="$HUB_BIN import-free-sleep-history --write --dir /persistent/bedussi $FS_DB" ;;
      *) echo "Not importing the history. You can import it later; see docs/migrating-from-free-sleep.md." ;;
    esac
  else
    echo "Couldn't read free-sleep's health history; not importing it."
  fi
else
  echo "free-sleep has no health history (no $FS_DB)."
fi

echo "Switching the bed from free-sleep to Bedussi..."
rc=0
ssh_hub 'set -e
  t0=$(date "+%Y-%m-%d %H:%M:%S")
  # The rollback unit first: it may be waiting to start a failed hub again.
  systemctl stop bedussi-rollback.service 2>/dev/null || true
  systemctl stop bedussi-hub.service
  if ! ( '"$import_cmd"' ); then echo "The import failed; nothing imported." >&2; fi
  echo control > /persistent/bedussi/mode
  sync
  # One at a time: systemctl stops at a unit that does not exist, and most
  # free-sleep hubs have no free-sleep-stream (biometrics off).
  for u in free-sleep-stream free-sleep; do systemctl disable --now $u.service >/dev/null 2>&1 || true; done
  systemctl stop free-sleep-update.service 2>/dev/null || true
  systemctl stop dac.service 2>/dev/null || true
  if systemctl is-active --quiet free-sleep.service; then echo "free-sleep did not stop." >&2; exit 9; fi
  # free-sleep-stream has stopped writing: the database and its WAL hold every reading.
  if ! ( '"$history_cmd"' ); then echo "The health history import failed; nothing of it imported." >&2; fi
  # free-sleep masked dac. With free-sleep stopped, the Bedussi drop-in keeps
  # dac off in control mode instead, as on any Bedussi hub; --undo masks it again.
  systemctl unmask dac.service >/dev/null 2>&1 || true
  systemctl reset-failed bedussi-hub.service 2>/dev/null || true
  systemctl enable bedussi-hub.service >/dev/null 2>&1 || true
  systemctl start bedussi-hub.service
  for i in $(seq 1 90); do
    if journalctl -u bedussi-hub --since "$t0" --no-pager -o cat | grep -q "frank connected"; then
      echo "Bedussi is in control: frank connected after ${i}s"; exit 0
    fi
    sleep 1
  done
  echo "frank did not connect to Bedussi within 90 s." >&2; exit 8' || rc=$?

if [ "$rc" != 0 ]; then
  echo "Going back to free-sleep..." >&2
  undo || true
  echo "Not migrated. Logs: journalctl -u bedussi-hub" >&2
  exit 1
fi

cat <<EOF

Done. Bedussi runs the bed; free-sleep is stopped and disabled, with its files and data kept.
- Pair the app if you haven't: docs/pair.md
- Back to free-sleep: tools/hub/migrate.sh --undo
- free-sleep's settings are backed up in $backup
EOF
