#!/usr/bin/env bash
# Stage 3: pull recordings from the hub to the Mac, verify, then remove from hub.
# Copies everything under the hub working dir into captures/<date>/pulled/ on the
# Mac. For each file it compares a hash computed on the hub against the copy on
# the Mac, and ONLY removes the hub file when they match. Mismatched or
# unverifiable files are kept on the hub and reported.
#
# What it changes on the hub: deletes the recording files it has safely copied
# (and nothing else). .pid files are left alone.
#
# Usage: tools/capture/pull.sh <hub-address>
#        tools/capture/pull.sh <hub-address> --keep   # copy + verify, delete nothing

LIB="$(dirname "$0")/_lib.sh"
# shellcheck source=_lib.sh
. "$LIB"

KEEP=no
for a in "$@"; do [ "$a" = "--keep" ] && KEEP=yes; done
# strip --keep so hub_resolve sees the address
set -- "${1:-}"

hub_resolve "${1:-}"

banner "Stage 3: PULL recordings
Hub:  ${SSH_USER}@${HUB}:${PORT}  dir: ${HUB_WORKDIR}
Copies -> ${CAPTURE_DIR}/pulled/ , verifies hashes, then removes verified files
from the hub$([ "$KEEP" = yes ] && echo ' (skipped: --keep)')."

hub_check

# Pick a hash tool the hub has; match it on the Mac.
HUB_HASH=$(hub_ssh '
  if command -v sha256sum >/dev/null 2>&1; then echo sha256sum
  elif command -v md5sum  >/dev/null 2>&1; then echo md5sum
  else echo cksum; fi')
note "hub hash tool: ${HUB_HASH}"

mac_hash() {   # $1 file -> bare hash, matching HUB_HASH
  case "$HUB_HASH" in
    sha256sum) shasum -a 256 "$1" | awk '{print $1}' ;;
    md5sum)    md5 -q "$1" 2>/dev/null || md5sum "$1" | awk '{print $1}' ;;
    cksum)     cksum "$1" | awk '{print $1" "$2}' ;;   # crc + size
  esac
}
# shellcheck disable=SC2016  # these strings are hub-side shell, $ must not expand here
hub_hash_expr() {   # remote: print "<hash> <path>" lines for files under wd
  case "$HUB_HASH" in
    cksum) echo 'cksum "$f" | awk "{print \$1\" \"\$2\" \"\$3}"' ;;
    *)     echo "$HUB_HASH \"\$f\"" ;;
  esac
}

DEST="$(capture_dir pulled)"
note "destination: ${DEST}"

# Is there anything to pull?
COUNT=$(hub_ssh "cd '$HUB_WORKDIR' 2>/dev/null && find . -type f ! -name '*.pid' ! -name '*.cmd' | wc -l | tr -d ' '" || echo 0)
if [ "${COUNT:-0}" = 0 ]; then
  echo "Nothing to pull: no recording files under ${HUB_WORKDIR}."
  echo "(Did a capture run? Is a recorder still going? Check: ssh -p ${PORT} ${SSH_USER}@${HUB} 'ls -l ${HUB_WORKDIR}')"
  exit 0
fi
note "${COUNT} file(s) to pull"

# Copy with tar over ssh (busybox tar is fine; no rsync dependency).
note "copying..."
hub_ssh "cd '$HUB_WORKDIR' && tar -cf - --exclude='*.pid' --exclude='*.cmd' ." | tar -C "$DEST" -xf -

# Build the hub manifest (path<space>hash) for files still present.
HEXPR="$(hub_hash_expr)"
hub_ssh "cd '$HUB_WORKDIR' && find . -type f ! -name '*.pid' ! -name '*.cmd' | sort | while read -r f; do h=\$($HEXPR); printf '%s\t%s\n' \"\$f\" \"\$h\"; done" > "${DEST}/.hub_manifest"

OK=0; BAD=0
VERIFIED_LIST="${DEST}/.verified"
: > "$VERIFIED_LIST"

while IFS=$'\t' read -r path hubhash; do
  # hubhash still has the filename on the end; keep only the hash field(s).
  case "$HUB_HASH" in
    cksum) hh=$(echo "$hubhash" | awk '{print $1" "$2}') ;;
    *)     hh=$(echo "$hubhash" | awk '{print $1}') ;;
  esac
  macfile="${DEST}/${path#./}"
  if [ ! -f "$macfile" ]; then
    echo "  MISSING on Mac (not copied?): $path"; BAD=$((BAD+1)); continue
  fi
  mh=$(mac_hash "$macfile")
  if [ "$hh" = "$mh" ]; then
    OK=$((OK+1)); echo "$path" >> "$VERIFIED_LIST"
  else
    echo "  MISMATCH, keeping on hub: $path"; echo "    hub=$hh mac=$mh"; BAD=$((BAD+1))
  fi
done < "${DEST}/.hub_manifest"

echo
note "verified ${OK} file(s); ${BAD} not verified"

if [ "$KEEP" = yes ]; then
  echo "--keep set: leaving all files on the hub."
elif [ "$OK" -gt 0 ]; then
  note "removing verified files from the hub..."
  # send the verified list and delete exactly those, nothing else.
  while IFS= read -r path; do printf '%s\n' "$path"; done < "$VERIFIED_LIST" \
    | hub_ssh "cd '$HUB_WORKDIR' && while IFS= read -r p; do rm -f \"\$p\" && echo \"  removed: \$p\"; done"
  # tidy empty subdirs and leftover .log; leave .pid for running recorders
  hub_ssh "cd '$HUB_WORKDIR' && find . -type d -empty -delete 2>/dev/null; true"
fi

echo
if [ "$BAD" -gt 0 ]; then
  echo "WARNING: ${BAD} file(s) were NOT verified and were left on the hub. Re-run pull.sh."
fi
echo "Recordings are in: ${DEST}"
echo "Remember: captures/ is git-ignored. Never commit recordings."
