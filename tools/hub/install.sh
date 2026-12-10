#!/usr/bin/env bash
# Install or update Bedussi on the hub from this Mac, over SSH. The hub needs
# no internet. Keeps the hub's mode (shadow or control), TLS identity and
# paired phones, all on the card so they survive a reboot (persist_hub in
# _hub.sh).
#
#   tools/hub/install.sh 0.2.0            a signed release, from GitHub
#   tools/hub/install.sh latest           the newest stable release
#   tools/hub/install.sh nightly          the newest nightly (or stable, if newer)
#   RELEASE_DIR=dir tools/hub/install.sh  manifest.json and binary already here
#   tools/hub/install.sh --dev            build this checkout (unsigned, for work
#                                         on the hub; also what no argument does)
#
# A release is checked twice: here (bedussi-release verify: signature and
# SHA-256) before anything is copied, and on the hub by the new binary's
# `install`. The hub keeps the previous binary and goes back to it by itself
# if the new one does not confirm within 90 s (docs/RELEASES.md). Installing a
# nightly puts the hub on the nightly channel; a stable puts it back on stable.
# Shows a pairing QR when no phone is paired yet.
#
#   HUB=192.168.1.50 tools/hub/install.sh 0.2.0
set -euo pipefail
source "$(dirname "$0")/_hub.sh"
REPO="${BEDUSSI_REPO:-jasoncronje/bedussi}"
want="${1:---dev}"
refuse_if_free_sleep

# Shows a pairing QR when no phone is paired.
pair_if_needed() {
  if ! ssh_hub 'grep -qs "\"id\"" /persistent/bedussi/devices.json'; then
    echo "No phone paired yet. Scan this with the Bedussi app:"
    "$ROOT/tools/hub/pair.sh"
  fi
}

if [ "$want" = --dev ]; then
  echo "Dev build of this checkout ($(git -C "$ROOT" rev-parse --short HEAD)), unsigned."
  build_hub
  persist_hub
  # The hub's sshd has no SFTP, so copy through cat.
  ssh_hub 'mkdir -p /persistent/bedussi/bin && cat > /persistent/bedussi/bin/bedussi-hub.new && chmod 755 /persistent/bedussi/bin/bedussi-hub.new' < "$BIN"
  ssh_hub 'mv /persistent/bedussi/bin/bedussi-hub.new /persistent/bedussi/bin/bedussi-hub
    rm -f /persistent/bedussi/token   # v0.1 shared token, replaced by pairing
    sync
    systemctl reset-failed bedussi-hub.service 2>/dev/null || true
    systemctl restart bedussi-hub.service && sleep 2
    systemctl is-active bedussi-hub.service
    journalctl -u bedussi-hub -n 3 --no-pager -o cat'
  pair_if_needed
  exit 0
fi

# The release tool, built for this Mac.
tool="$ROOT/target/release/bedussi-release"
echo "Building the release checker..."
cargo build -q -p bedussi-release --release -j "${CARGO_JOBS:-2}" --manifest-path "$ROOT/Cargo.toml"

json_field() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))[sys.argv[2]])' "$1" "$2"; }

if [ -n "${RELEASE_DIR:-}" ]; then
  dir="$RELEASE_DIR"
else
  case "$want" in
    latest | nightly)
      channel=stable; [ "$want" = nightly ] && channel=nightly
      # shellcheck disable=SC2046
      version="$("$tool" newest "$channel" $(curl -fsSL "https://api.github.com/repos/$REPO/releases?per_page=50" \
        | python3 -c 'import json,sys; print(" ".join(r["tag_name"] for r in json.load(sys.stdin) if not r["draft"]))'))"
      ;;
    *) version="${want#v}" ;;
  esac
  dir="${XDG_CACHE_HOME:-$HOME/Library/Caches}/bedussi/releases/$version"
  mkdir -p "$dir"
  base="https://github.com/$REPO/releases/download/v$version"
  echo "Downloading $version..."
  curl -fsSL -o "$dir/manifest.json" "$base/manifest.json"
  curl -fsSL -o "$dir/$(json_field "$dir/manifest.json" file)" "$base/$(json_field "$dir/manifest.json" file)"
fi
manifest="$dir/manifest.json"
pkg="$dir/$(json_field "$manifest" file)"
version="$("$tool" verify "$manifest" "$pkg")"
echo "Signature and checksum good: bedussi-hub $version ($(json_field "$manifest" channel))."

persist_hub
ssh_hub 'mkdir -p /persistent/bedussi/update && cat > /persistent/bedussi/update/package && chmod 755 /persistent/bedussi/update/package' < "$pkg"
ssh_hub 'cat > /persistent/bedussi/update/manifest.json' < "$manifest"
ssh_hub 'rm -f /persistent/bedussi/token   # v0.1 shared token, replaced by pairing
  /persistent/bedussi/update/package install --dir /persistent/bedussi /persistent/bedussi/update/manifest.json'

# Wait for the new binary to confirm itself, or the guard to roll it back.
echo "Waiting for the hub to confirm $version (up to 2 minutes)..."
state=pending
for _ in $(seq 1 24); do
  sleep 5
  state="$(ssh_hub 'if [ -e /persistent/bedussi/update/pending.json ]; then echo pending; else cat /persistent/bedussi/update/last.json; fi')"
  [ "$state" != pending ] && break
done
ssh_hub 'journalctl -u bedussi-hub -n 3 --no-pager -o cat'
case "$state" in
  *'"result":"installed"'*"\"to\":\"$version\""*) echo "Installed $version." ;;
  pending) echo "Still unconfirmed after 2 minutes; check: journalctl -u 'bedussi-*'" >&2; exit 1 ;;
  *) echo "Not installed: $state" >&2; exit 1 ;;
esac
pair_if_needed
