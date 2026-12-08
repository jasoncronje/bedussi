#!/usr/bin/env bash
# Shared helpers for the Mac-side capture scripts. Sourced, not run.
# Nothing here changes anything on the hub.

set -euo pipefail

# --- Hub address --------------------------------------------------------------
# Address comes from arg 1 or $BEDUSSI_HUB. SSH port from $BEDUSSI_PORT (default
# 8822). Key from $BEDUSSI_KEY if set. User from $BEDUSSI_USER (default root).
# No address, password or key is ever stored in the repo.

hub_resolve() {
  HUB="${1:-${BEDUSSI_HUB:-}}"
  if [ -z "$HUB" ]; then
    echo "error: no hub address. Pass it as the first argument or set BEDUSSI_HUB." >&2
    echo "  usage: $0 <hub-address>" >&2
    exit 2
  fi
  PORT="${BEDUSSI_PORT:-8822}"
  SSH_USER="${BEDUSSI_USER:-root}"
  SSH_OPTS=(-p "$PORT" -o ConnectTimeout=10 -o BatchMode=yes)
  [ -n "${BEDUSSI_KEY:-}" ] && SSH_OPTS+=(-i "$BEDUSSI_KEY")
}

hub_ssh() {       # run a command on the hub
  # SC2029: we intend the composed command to expand on the client; that's how
  # these helpers build hub-side scripts.
  # shellcheck disable=SC2029
  ssh "${SSH_OPTS[@]}" "${SSH_USER}@${HUB}" "$@"
}

hub_sh() {        # pipe a POSIX sh script (stdin) to the hub and run it
  ssh "${SSH_OPTS[@]}" "${SSH_USER}@${HUB}" sh -s
}

hub_check() {     # confirm we can reach the hub before doing anything
  if ! hub_ssh true 2>/dev/null; then
    echo "error: cannot SSH to ${SSH_USER}@${HUB}:${PORT}." >&2
    echo "  Check the hub is on, the address is right, and your key is authorized." >&2
    echo "  (BEDUSSI_KEY=${BEDUSSI_KEY:-<none, using ssh defaults>})" >&2
    exit 1
  fi
}

# --- Capture folder on the Mac ------------------------------------------------
# captures/<date>/ — captures/ is git-ignored. Never commit recordings.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TODAY="$(date +%Y-%m-%d)"
CAPTURE_DIR="${REPO_ROOT}/captures/${TODAY}"

capture_dir() {   # $1 = subfolder name; echoes the full path, makes it
  local sub="${CAPTURE_DIR}/$1"
  mkdir -p "$sub"
  echo "$sub"
}

# --- UI -----------------------------------------------------------------------
banner() {        # print what this script does / changes, up front
  echo "============================================================"
  echo "$1"
  echo "============================================================"
}

pause_for() {     # prompt the operator; records nothing, just gates timing
  printf '\n>>> %s\n    Press Enter when done (Ctrl-C to abort)... ' "$1"
  read -r _ || { echo; echo "aborted."; exit 130; }
}

note() { printf -- '--- %s\n' "$1"; }

# --- Working dir on the hub ---------------------------------------------------
# Recordings land here on the hub, then pull.sh copies them to the Mac and
# removes them. /persistent is the microSD and has room for whole nights of raw
# data; /tmp is usually a small tmpfs. Override with BEDUSSI_HUB_WORKDIR.
HUB_WORKDIR="${BEDUSSI_HUB_WORKDIR:-/persistent/bedussi-captures}"

hub_workdir_init() {   # create the working dir on the hub (the only thing we write there)
  hub_ssh "mkdir -p '$HUB_WORKDIR' && echo ok" >/dev/null
  note "hub working dir: ${HUB_WORKDIR} (created if missing; removed by pull.sh after copy)"
}

# --- Tool presence on the hub -------------------------------------------------
hub_has() { hub_ssh "command -v '$1' >/dev/null 2>&1"; }   # returns 0 if present

# --- Background recorder on the hub -------------------------------------------
# hub_bg_start <tag> <remote-shell-command>
#   Runs the command detached on the hub, writing its own output file. Saves the
#   pid to $HUB_WORKDIR/<tag>.pid so we can stop it cleanly later. The command is
#   base64-encoded for transport so any quoting inside it survives intact.
hub_bg_start() {
  local tag="$1" cmd="$2" b64
  b64="$(printf '%s' "$cmd" | base64 | tr -d '\n')"
  hub_ssh "cd '$HUB_WORKDIR' || exit 1
echo '$b64' | base64 -d > '.${tag}.cmd'
nohup sh '.${tag}.cmd' >'${tag}.log' 2>&1 &
echo \$! > '${tag}.pid'
cat '${tag}.pid'"
}

# hub_bg_stop <tag>  — stop the recorder gently (TERM, then KILL), report size.
hub_bg_stop() {
  local tag="$1"
  hub_ssh "
    cd '$HUB_WORKDIR' || exit 0
    if [ -f '${tag}.pid' ]; then
      pid=\$(cat '${tag}.pid')
      kill -TERM \"\$pid\" 2>/dev/null
      i=0; while kill -0 \"\$pid\" 2>/dev/null && [ \$i -lt 10 ]; do sleep 1; i=\$((i+1)); done
      kill -KILL \"\$pid\" 2>/dev/null
      rm -f '${tag}.pid' '.${tag}.cmd'
    fi
    echo '-- files for ${tag}: --'
    ls -l ${tag}* 2>/dev/null || echo '[no files]'
  "
}

# --- Action log (ties app actions to recording timestamps) --------------------
# Both sides use wall-clock time, so lining up later needs the clocks close.
# This prints the hub vs Mac clock at start so any skew is on record.
action_log_init() {   # $1 = capture tag; sets ACTION_LOG
  local tag="$1" dir
  dir="$(capture_dir "$tag")"
  ACTION_LOG="${dir}/actions.log"
  : > "$ACTION_LOG"
  {
    echo "# action log for capture: $tag"
    echo "# mac_time_start=$(date '+%Y-%m-%d %H:%M:%S %z')"
    echo "# hub_time_start=$(hub_ssh 'date "+%Y-%m-%d %H:%M:%S %z"' 2>/dev/null || echo '?')"
    echo "# columns: ISO8601(mac)  epoch  action"
  } >> "$ACTION_LOG"
  note "action log: $ACTION_LOG"
}

do_action() {   # $1 = description shown to operator and written with a timestamp
  local ts epoch
  ts="$(date '+%Y-%m-%dT%H:%M:%S%z')"
  epoch="$(date +%s)"
  printf '%s  %s  %s\n' "$ts" "$epoch" "$1" >> "$ACTION_LOG"
  pause_for "$1"
  # mark the END of the action too, so the window is bounded
  printf '%s  %s  (done) %s\n' "$(date '+%Y-%m-%dT%H:%M:%S%z')" "$(date +%s)" "$1" >> "$ACTION_LOG"
}

# --- Stage 1 findings ---------------------------------------------------------
# Scripts that depend on "what stage 1 found" use this to locate and show the
# most recent inventory, then decide a method from it.
find_latest_inventory() {   # echoes the path, or empty
  # SC2012: our capture paths are date-stamped and well-behaved; ls -t is fine.
  # shellcheck disable=SC2012
  ls -t "${REPO_ROOT}"/captures/*/inventory/inventory.txt 2>/dev/null | head -n1
}

report_stage1_transport() {   # print the BT/Wi-Fi/tool parts of the inventory
  local inv; inv="$(find_latest_inventory)"
  if [ -z "$inv" ]; then
    echo "!! No Stage 1 inventory found under captures/*/inventory/."
    echo "!! Run tools/capture/inventory.sh ${HUB} first — the transport method"
    echo "!! for the Base/speaker is decided from it."
    return 1
  fi
  note "Stage 1 inventory: $inv"
  echo "---- what Stage 1 found (Bluetooth / Wi-Fi / tools) ----"
  awk '/^########## (BLUETOOTH|WIFI|USB|SERIAL|CAPTURE TOOLS)/{p=1}
       /^########## /{if(seen && $0!~/BLUETOOTH|WIFI|USB|SERIAL|CAPTURE TOOLS/)p=0}
       p{print} /^########## /{seen=1}' "$inv" | sed 's/^/  /'
  echo "-------------------------------------------------------"
  return 0
}

# pick_bt_recorder — decide how to record a Bluetooth link, live on the hub.
# Sets RECORDER_KIND (btmon|hcidump|tcpdump|none) and RECORDER_CMD (remote cmd,
# writing to <tag>.bin / <tag>.txt in the working dir). $1 = tag.
# shellcheck disable=SC2034  # RECORDER_KIND/RECORDER_CMD are read by the callers
pick_bt_recorder() {
  local tag="$1"
  if hub_has btmon; then
    RECORDER_KIND=btmon
    # btmon -w writes a btsnoop file (decode later with wireshark/btmon -r).
    RECORDER_CMD="exec btmon -w '${tag}.btsnoop'"
  elif hub_has hcidump; then
    RECORDER_KIND=hcidump
    RECORDER_CMD="exec hcidump -R -t > '${tag}.hcidump.txt'"
  elif hub_has tcpdump; then
    RECORDER_KIND=tcpdump
    # Not Bluetooth, but if the Base turns out to be Wi-Fi this catches it.
    RECORDER_CMD="exec tcpdump -i any -w '${tag}.pcap' -s 0"
  else
    RECORDER_KIND=none
    RECORDER_CMD=""
  fi
  note "chosen recorder: ${RECORDER_KIND}"
}
