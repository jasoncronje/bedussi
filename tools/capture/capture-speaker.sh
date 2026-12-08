#!/usr/bin/env bash
# Stage 2: Hub <-> Speaker capture.
# Like the Base, the speaker transport is unknown. This reports Stage 1 findings
# and picks a recorder (btmon / hcidump / tcpdump). On top of the link trace it
# also records, at the start, WHERE sound files live and HOW playback starts, so
# we can answer "how does audio reach the speaker".
#
# What it changes on the hub: writes trace + a few read-only listings under the
# hub working dir (pulled + removed in Stage 3). No service touched.
#
# Usage: tools/capture/capture-speaker.sh <hub-address>
# Run tools/capture/inventory.sh first.

LIB="$(dirname "$0")/_lib.sh"
# shellcheck source=_lib.sh
. "$LIB"
hub_resolve "${1:-}"

TAG="speaker"

banner "Stage 2: HUB <-> SPEAKER capture
Hub: ${SSH_USER}@${HUB}:${PORT}
Transport is unknown — method chosen from Stage 1 findings below.
Change on hub: trace + audio-file listings in ${HUB_WORKDIR}; no service touched."

hub_check
report_stage1_transport || exit 1

pick_bt_recorder "$TAG"
if [ "$RECORDER_KIND" = none ]; then
  echo "error: no recorder on the hub (need btmon, hcidump, or tcpdump)." >&2
  echo "  See capture-base.sh's note on providing one for the chosen transport." >&2
  exit 1
fi

hub_workdir_init
action_log_init "$TAG"

# Where do the sound files live, and what plays them? Read-only snapshot before
# we start, saved next to the trace.
note "snapshotting audio layout on the hub..."
hub_sh > "$(capture_dir "$TAG")/audio-layout.txt" <<'REMOTE'
set -u
echo "## audio devices (ALSA) ##"
command -v aplay >/dev/null 2>&1 && aplay -l 2>/dev/null || echo "[no aplay]"
cat /proc/asound/cards 2>/dev/null || echo "[no /proc/asound/cards]"
echo; echo "## pulseaudio/pipewire? ##"
for t in pulseaudio pipewire pw-cli pactl; do
  command -v "$t" >/dev/null 2>&1 && echo "[present] $t" || echo "[absent] $t"
done
echo; echo "## candidate sound-file locations ##"
for d in /opt/eight /persistent /home/dac /usr/share/sounds /opt/eight/sounds; do
  echo "--- $d (audio-ish files) ---"
  find "$d" -type f \( -name '*.wav' -o -name '*.mp3' -o -name '*.ogg' \
       -o -name '*.flac' -o -name '*.pcm' -o -name '*.raw' -o -name '*.opus' \) \
       2>/dev/null | head -n 100
done
echo; echo "## processes with 'sound'/'audio'/'speaker' in cmdline ##"
for p in /proc/[0-9]*; do
  [ -r "$p/cmdline" ] || continue
  cl=$(tr '\0' ' ' < "$p/cmdline")
  echo "$cl" | grep -Eiq 'sound|audio|speaker|alsa|pulse' && printf '%s  %s\n' "${p#/proc/}" "$cl"
done 2>/dev/null
REMOTE
note "audio layout saved to $(capture_dir "$TAG")/audio-layout.txt"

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
echo "Recording. Do these in the Eight Sleep app, ONE AT A TIME, listening for the"
echo "speaker to respond before pressing Enter."
echo

do_action "Set speaker VOLUME to a low level"
do_action "Raise VOLUME a step"
do_action "Raise VOLUME another step"
do_action "PLAY a soundscape"
do_action "Switch to a DIFFERENT soundscape"
do_action "Try each remaining soundscape in turn"
do_action "Set a SLEEP TIMER"
do_action "STOP playback"
do_action "Trigger an ALARM SOUND (set an alarm ~2 min out and let it fire), then stop it"

echo
note "stopping recorder..."
hub_bg_stop "$TAG" | sed 's/^/    /'

echo
echo "Done. Recording on the hub in ${HUB_WORKDIR} (tag: ${TAG})."
echo "Pull it with: tools/capture/pull.sh ${HUB}"
echo "Action timeline: ${CAPTURE_DIR}/${TAG}/actions.log"
echo "Audio layout:    ${CAPTURE_DIR}/${TAG}/audio-layout.txt"
