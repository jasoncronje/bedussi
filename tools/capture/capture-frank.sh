#!/usr/bin/env bash
# Stage 2: Hub <-> frank capture.
# Records the dac.sock traffic between the stock `dac` (server) and `frank`
# (client) by tracing frank's socket reads and writes with strace — the method
# PHASE-1.md prefers. Fallback (a relay socket) is documented at the bottom and
# in the README; it is NOT run by this script.
#
# What it changes on the hub:
#   - writes trace files under the hub working dir (pulled + removed in Stage 3)
#   - attaches strace to the running frank process for the duration (ptrace).
#     This does NOT stop or replace frank; frank keeps driving the bed. strace
#     adds a little latency while attached, and detaches cleanly on stop.
#   - does NOT touch dac, the socket, or any service.
#
# Usage: tools/capture/capture-frank.sh <hub-address>

LIB="$(dirname "$0")/_lib.sh"
# shellcheck source=_lib.sh
. "$LIB"
hub_resolve "${1:-}"

TAG="frank"

banner "Stage 2: HUB <-> FRANK (dac.sock) capture
Hub:    ${SSH_USER}@${HUB}:${PORT}
Method: strace on frank's socket read/write syscalls (PHASE-1 preferred).
Change on hub: trace files in ${HUB_WORKDIR}; strace attached to frank while
recording (no service stopped, bed keeps working).
Saves action log to: ${CAPTURE_DIR}/${TAG}/actions.log"

hub_check

# Prefer a strace staged in the work dir (what we ship — a static aarch64 build),
# fall back to one on PATH.
if hub_ssh "test -x '${HUB_WORKDIR}/strace'"; then
  STRACE="${HUB_WORKDIR}/strace"
elif hub_has strace; then
  STRACE="strace"
else
  echo "error: strace is not on the hub." >&2
  echo "  The preferred method needs it. Options:" >&2
  echo "   1. Build a static strace for aarch64 and copy it to ${HUB_WORKDIR}/strace" >&2
  echo "      (ssh ... 'cat > ${HUB_WORKDIR}/strace' < strace; chmod +x it)." >&2
  echo "   2. Use the relay fallback (see the comment block at the end of this" >&2
  echo "      script and tools/capture/README.md). The relay is more invasive," >&2
  echo "      so only use it if strace cannot be provided." >&2
  exit 1
fi
note "using strace: ${STRACE}"

hub_workdir_init
action_log_init "$TAG"

# Find frank's pid and the socket path, for the record.
note "locating frank and dac.sock..."
hub_ssh '
  echo "DAC_SOCKET line:"; grep -i DAC_SOCKET /opt/eight/bin/frank.sh 2>/dev/null || echo "  [none]"
  echo "frank pids:"; (pgrep -f "[f]rank" 2>/dev/null || echo "  [frank not found]")
' | sed 's/^/    /'

# Start strace attached to every frank pid. -f follows threads/children,
# -tt gives microsecond wall-clock timestamps to line up with the action log,
# -xx renders bytes as hex (binary-safe), -s large to avoid truncation.
# -yy annotates each fd with its socket/file path, so dac.sock reads/writes are
# distinguishable from the ttyS1/ttyS2 STM32 UARTs in the same trace.
# shellcheck disable=SC2016  # $ expands on the hub, intentionally
START_CMD='
  pids=$(pgrep -f "[f]rank" 2>/dev/null)
  if [ -z "$pids" ]; then echo "frank not running" >&2; exit 1; fi
  pargs=""
  for p in $pids; do pargs="$pargs -p $p"; done
  exec '"$STRACE"' -f -tt -yy -xx -s 65535 \
    -e trace=read,write,recv,recvfrom,recvmsg,send,sendto,sendmsg \
    $pargs
'
note "starting strace on frank (trace -> ${HUB_WORKDIR}/${TAG}.log)"
PID=$(hub_bg_start "$TAG" "$START_CMD")
note "recorder pid on hub: ${PID}"
sleep 2
# sanity: did it attach, or die immediately?
if ! hub_ssh "kill -0 ${PID} 2>/dev/null"; then
  echo "error: strace did not stay running. Check ${HUB_WORKDIR}/${TAG}.log on the hub:" >&2
  hub_ssh "tail -n 20 '${HUB_WORKDIR}/${TAG}.log'" >&2 || true
  exit 1
fi

echo
echo "Recording. Now do these in the Eight Sleep app, ONE AT A TIME."
echo "Wait for each to visibly take effect on the bed before pressing Enter."
echo

do_action "LEFT side ON"
do_action "LEFT temperature UP a few steps"
do_action "LEFT temperature DOWN a few steps"
do_action "LEFT side OFF"
do_action "RIGHT side ON"
do_action "RIGHT temperature UP a few steps"
do_action "RIGHT temperature DOWN a few steps"
do_action "RIGHT side OFF"
do_action "PRIME the bed"
do_action "Set an ALARM for ~2 minutes from now (note the exact time)"
do_action "Wait for the ALARM to FIRE"
do_action "SNOOZE the alarm"
do_action "Wait for it to fire again, then STOP the alarm"
do_action "Change a SETTING if available (LED brightness / gain)"

echo
note "stopping recorder..."
hub_bg_stop "$TAG" | sed 's/^/    /'

echo
echo "Done. Trace is on the hub at ${HUB_WORKDIR}/${TAG}.log"
echo "Pull it with: tools/capture/pull.sh ${HUB}"
echo "Action timeline: ${CAPTURE_DIR}/${TAG}/actions.log"

: <<'FALLBACK_RELAY'
FALLBACK (document only, not run here) — if strace cannot be put on the hub:
  frank connects to the server socket named by DAC_SOCKET in /opt/eight/bin/frank.sh
  (e.g. /persistent/deviceinfo/dac.sock). dac is the server. To tee that stream:
    1. Stop nothing; instead insert a relay. Move the real socket aside is NOT
       possible while dac holds it, so the clean route is:
         - Have dac keep its socket, and run a socat relay that frank talks to
           instead, by pointing frank at a new socket. That means restarting
           frank with a changed DAC_SOCKET, which Phase 1 forbids (don't stop
           Eight Sleep's programs). So the relay is only viable if you accept a
           brief frank restart.
    2. If you accept it:
         socat -x -v UNIX-LISTEN:/tmp/relay.sock,fork UNIX-CONNECT:<real dac.sock> 2>relay.hex
       then point frank's DAC_SOCKET at /tmp/relay.sock and restart frank once.
       socat -x logs both directions as hex with timestamps.
  Prefer strace. Use the relay only as a last resort, and note in the capture
  that frank was restarted.
FALLBACK_RELAY
