#!/usr/bin/env bash
# Stage 2: Cloud traffic capture — HOSTNAMES AND TIMING ONLY.
# Records which hosts the hub talks to and when, with NO payload decryption:
#   - DNS queries (the hostnames), and
#   - TCP connection attempts (SYN: dst IP:port, timing),
#   - periodic ss snapshots mapping connections to processes.
# It deliberately does not capture packet bodies.
#
# What it changes on the hub: writes capture files under the hub working dir
# (pulled + removed in Stage 3). No service touched.
#
# Usage: tools/capture/capture-cloud.sh <hub-address>

LIB="$(dirname "$0")/_lib.sh"
# shellcheck source=_lib.sh
. "$LIB"
hub_resolve "${1:-}"

TAG="cloud"

banner "Stage 2: CLOUD TRAFFIC (hostnames + timing only, no payloads)
Hub: ${SSH_USER}@${HUB}:${PORT}
Records DNS queries + TCP SYNs + periodic connection snapshots.
Change on hub: capture files in ${HUB_WORKDIR}; no service touched."

hub_check
hub_workdir_init
action_log_init "$TAG"

USE_TCPDUMP=no
if hub_has tcpdump; then USE_TCPDUMP=yes; fi

if [ "$USE_TCPDUMP" = yes ]; then
  note "tcpdump present: capturing DNS + TCP SYNs (headers only, snaplen limited)"
  # udp/53 = DNS names; tcp-syn = connection openings. -s 200 keeps DNS answers
  # but not payload bodies. -n no reverse lookups. -tttt wall-clock timestamps.
  CMD="exec tcpdump -i any -n -tttt -s 200 '(udp port 53) or (tcp[tcpflags] & tcp-syn != 0)' > '${TAG}.tcpdump.txt' 2>&1"
else
  note "tcpdump absent: falling back to periodic ss/netstat snapshots (coarser timing)"
# shellcheck disable=SC2016
  CMD='
    while true; do
      echo "=== $(date "+%Y-%m-%dT%H:%M:%S%z") ==="
      if command -v ss >/dev/null 2>&1; then ss -tnp 2>/dev/null
      else netstat -tnp 2>/dev/null || netstat -tn; fi
      sleep 5
    done > '"'${TAG}.snapshots.txt'"' 2>&1
  '
fi

note "starting cloud capture..."
PID=$(hub_bg_start "$TAG" "$CMD")
note "recorder pid on hub: ${PID}"
sleep 2
if ! hub_ssh "kill -0 ${PID} 2>/dev/null"; then
  echo "error: capture did not stay running. Check ${HUB_WORKDIR}/${TAG}.log:" >&2
  hub_ssh "tail -n 20 '${HUB_WORKDIR}/${TAG}.log'" >&2 || true
  echo "  (tcpdump/ss may need root — you are root, but confirm.)" >&2
  exit 1
fi

echo
echo "Recording. Exercise the app so the hub talks to the cloud, ONE step at a time:"
echo

do_action "Open the Eight Sleep app fresh (force-close and reopen it)"
do_action "Change a temperature so it syncs to the cloud"
do_action "Open the sleep/history screen"
do_action "Just wait ~60s with the app idle (catch background sync)"

echo
note "stopping capture..."
hub_bg_stop "$TAG" | sed 's/^/    /'

echo
echo "Done. Capture on the hub in ${HUB_WORKDIR} (tag: ${TAG})."
echo "Pull it with: tools/capture/pull.sh ${HUB}"
echo "Action timeline: ${CAPTURE_DIR}/${TAG}/actions.log"
echo
echo "To extract just the hostnames later:"
echo "  grep -Eo '[A-Za-z0-9.-]+\\.(net|com|io|8slp[^ ]*)' captures/*/${TAG}/* | sort -u"
