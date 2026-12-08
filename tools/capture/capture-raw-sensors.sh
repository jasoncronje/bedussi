#!/usr/bin/env bash
# Stage 2: Raw sensor capture (whole nights).
# Two possible sources, depending on firmware (see RESEARCH.md §6):
#   - Files: /persistent/*.RAW  (per RESEARCH, these may only appear when the hub
#     cannot reach the internet; with internet on you may see none).
#   - NATS JetStream at nats://127.0.0.1:4222, stream `raw`.
# This picks whichever Stage 1 / the live hub shows, starts a long-running
# recorder DETACHED on the hub, and returns. You leave it overnight, then stop it
# and pull in the morning.
#
# What it changes on the hub:
#   - .RAW mode: COPIES .RAW files into the working dir (originals untouched).
#   - NATS mode: subscribes read-only to raw.> and writes a dump file.
#   No service touched; this is a passive reader. A night of data can be large —
#   check free space in the Stage 1 inventory first.
#
# Usage:
#   tools/capture/capture-raw-sensors.sh <hub-address>         # start (detached)
#   tools/capture/capture-raw-sensors.sh <hub-address> stop    # stop + report
#
# After stop: tools/capture/pull.sh <hub-address>

LIB="$(dirname "$0")/_lib.sh"
# shellcheck source=_lib.sh
. "$LIB"

ACTION="start"
# allow: script.sh <hub> stop   OR   script.sh stop (hub from env)
if [ "${1:-}" = "stop" ]; then ACTION="stop"; set --
elif [ "${2:-}" = "stop" ]; then ACTION="stop"; set -- "${1:-}"
fi
hub_resolve "${1:-}"

TAG="raw-sensors"

if [ "$ACTION" = "stop" ]; then
  banner "Stage 2: RAW SENSORS — STOP
  Hub: ${SSH_USER}@${HUB}:${PORT}
  Stops the overnight recorder and reports what was captured."
  hub_check
  hub_bg_stop "$TAG" | sed 's/^/    /'
  echo
  echo "Now pull: tools/capture/pull.sh ${HUB}"
  exit 0
fi

banner "Stage 2: RAW SENSORS — START (runs overnight, detached on the hub)
Hub: ${SSH_USER}@${HUB}:${PORT}
Source is chosen from the live hub (.RAW files vs NATS).
Change on hub: copies .RAW (originals kept) OR reads the NATS raw stream, into
${HUB_WORKDIR}. No service touched. A night can be large — check free space."

hub_check
report_stage1_transport >/dev/null 2>&1 || true   # not required, just context

# Decide source live on the hub.
note "checking raw-data source on the hub..."
SRC=$(hub_ssh '
  if ls /persistent/*.RAW >/dev/null 2>&1; then echo raw; exit; fi
  if command -v ss >/dev/null 2>&1 && ss -tln 2>/dev/null | grep -q 4222; then echo nats; exit; fi
  if command -v netstat >/dev/null 2>&1 && netstat -tln 2>/dev/null | grep -q 4222; then echo nats; exit; fi
  echo none
')
note "source: ${SRC}"

hub_workdir_init

case "$SRC" in
  raw)
    note "will copy new /persistent/*.RAW every 60s into ${HUB_WORKDIR}/raw/"
# shellcheck disable=SC2016
    CMD='
      mkdir -p raw
      while true; do
        for f in /persistent/*.RAW; do
          [ -e "$f" ] || continue
          cp -p "$f" raw/ 2>/dev/null
        done
        sleep 60
      done
    '
    ;;
  nats)
    if hub_has nats; then
      note "will subscribe to raw.> with the nats CLI (best-effort dump)"
      CMD="exec nats -s nats://127.0.0.1:4222 sub 'raw.>' 2>&1"
    else
      echo "error: NATS is the source but the 'nats' CLI is not on the hub." >&2
      echo "  The real capture tool is crates/bedussi-observe (built later), which" >&2
      echo "  subscribes to raw.> properly. For Phase 1 you can instead cross-compile" >&2
      echo "  the nats CLI for aarch64, scp it to ${HUB_WORKDIR}, and re-run; or wait" >&2
      echo "  for bedussi-observe. See README." >&2
      exit 1
    fi
    ;;
  none)
    echo "error: found neither /persistent/*.RAW nor NATS on :4222." >&2
    echo "  Per RESEARCH.md, .RAW files may only appear when the hub is offline." >&2
    echo "  Options to confirm which this firmware does (open question #6):" >&2
    echo "   - Re-run the Stage 1 inventory and read 'RAW SENSOR DATA PRESENCE'." >&2
    echo "   - Briefly block internet (firewall) and see if .RAW files appear." >&2
    echo "   - Check for a jetstream dir: ls /persistent/jetstream" >&2
    exit 1
    ;;
esac

note "starting detached recorder..."
PID=$(hub_bg_start "$TAG" "$CMD")
note "recorder pid on hub: ${PID}"
sleep 2
if ! hub_ssh "kill -0 ${PID} 2>/dev/null"; then
  echo "error: recorder did not stay running. Check ${HUB_WORKDIR}/${TAG}.log:" >&2
  hub_ssh "tail -n 20 '${HUB_WORKDIR}/${TAG}.log'" >&2 || true
  exit 1
fi

echo
echo "Running overnight, detached on the hub. Nothing to keep open on the Mac."
echo "In the morning:"
echo "  1. tools/capture/capture-raw-sensors.sh ${HUB} stop"
echo "  2. tools/capture/pull.sh ${HUB}"
echo
echo "Check it's still going any time:"
echo "  ssh -p ${PORT} ${SSH_USER}@${HUB} 'ls -l ${HUB_WORKDIR}'"
