#!/usr/bin/env bash
# Stage 2: Hub <-> Base capture.
# The transport to the Base is NOT known yet. This script first reports what
# Stage 1 found (Bluetooth / Wi-Fi / tools) and picks the recorder from that:
#   - Bluetooth present + btmon   -> HCI trace (btsnoop)   [preferred]
#   - Bluetooth present + hcidump -> HCI trace (text)
#   - else tcpdump                -> packet capture (if the Base is Wi-Fi)
#   - none of these               -> stop and say what to install
#
# What it changes on the hub: writes a trace file under the hub working dir
# (pulled + removed in Stage 3). Starts no/stops no services; the stock app must
# stay up to drive the Base. btmon/hcidump/tcpdump only read.
#
# Usage: tools/capture/capture-base.sh <hub-address>
# Run tools/capture/inventory.sh first.

LIB="$(dirname "$0")/_lib.sh"
# shellcheck source=_lib.sh
. "$LIB"
hub_resolve "${1:-}"

TAG="base"

banner "Stage 2: HUB <-> BASE capture
Hub: ${SSH_USER}@${HUB}:${PORT}
Transport is unknown — method is chosen from Stage 1 findings below.
Change on hub: one trace file in ${HUB_WORKDIR}; no service touched."

hub_check
report_stage1_transport || exit 1

pick_bt_recorder "$TAG"
if [ "$RECORDER_KIND" = none ]; then
  echo "error: no recorder on the hub (need btmon, hcidump, or tcpdump)." >&2
  echo "  From Stage 1, decide the Base transport, then provide a tool:" >&2
  echo "   - Bluetooth: cross-compile btmon (bluez) or hcidump for aarch64." >&2
  echo "   - Wi-Fi:     cross-compile a static tcpdump." >&2
  echo "  scp it to ${HUB_WORKDIR}, put it on PATH, and re-run." >&2
  exit 1
fi
if [ "$RECORDER_KIND" = tcpdump ]; then
  echo "NOTE: only tcpdump is available, so this records IP traffic, not Bluetooth."
  echo "      Use this only if Stage 1 shows the Base is reached over Wi-Fi, not BT."
  pause_for "Confirm the Base is Wi-Fi (Ctrl-C if it's Bluetooth and you need btmon)"
fi

hub_workdir_init
action_log_init "$TAG"

note "starting ${RECORDER_KIND} (-> ${HUB_WORKDIR}/${TAG}.*)"
PID=$(hub_bg_start "$TAG" "$RECORDER_CMD")
note "recorder pid on hub: ${PID}"
sleep 2
if ! hub_ssh "kill -0 ${PID} 2>/dev/null"; then
  echo "error: recorder did not stay running. Check ${HUB_WORKDIR}/${TAG}.log:" >&2
  hub_ssh "tail -n 20 '${HUB_WORKDIR}/${TAG}.log'" >&2 || true
  exit 1
fi

echo
echo "Recording. Do these in the Eight Sleep app, ONE AT A TIME, waiting for the"
echo "Base to physically move/settle before pressing Enter."
echo

do_action "Base HEAD up"
do_action "Base HEAD down"
do_action "Base FEET up"
do_action "Base FEET down"
do_action "Base to FLAT"
do_action "Apply PRESET 1"
do_action "Apply PRESET 2 (if you have one)"
do_action "Apply any other saved PRESET"
do_action "Return Base to FLAT"

echo
note "stopping recorder..."
hub_bg_stop "$TAG" | sed 's/^/    /'

echo
echo "Done. Recording on the hub in ${HUB_WORKDIR} (tag: ${TAG})."
echo "Pull it with: tools/capture/pull.sh ${HUB}"
echo "Action timeline: ${CAPTURE_DIR}/${TAG}/actions.log"
echo
echo "Decode later: btsnoop/pcap open in Wireshark; hcidump text is already readable."
