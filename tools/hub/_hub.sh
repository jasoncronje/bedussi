# Shared by the tools/hub scripts. Source it.
# The hub's address: $HUB, else tools/hub/.hub-address (git-ignored, one line).
HUB="${HUB:-$(cat "$(dirname "${BASH_SOURCE[0]}")/.hub-address" 2>/dev/null)}"
: "${HUB:?set HUB or write the hub address to tools/hub/.hub-address}"
KEY="${KEY:-$HOME/.ssh/bedussi_pod}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
ssh_hub() { ssh -i "$KEY" -p 8822 -o ConnectTimeout=10 "root@$HUB" "$@"; }

# Static aarch64 build. The C parts (ring, bundled SQLite) are compiled with
# zig cc against musl (tools/hub/zigcc) and archived with llvm-ar
# (`rustup component add llvm-tools`). zig comes from PATH, else from nixpkgs
# (brew installs don't last here: nix-darwin's brew cleanup removes them).
build_hub() {
  local sysroot ar
  sysroot="$(rustc --print sysroot)"
  ar="$(ls "$sysroot"/lib/rustlib/*/bin/llvm-ar 2>/dev/null | head -1)"
  if [ -z "$ar" ]; then
    echo "llvm-ar missing: run 'rustup component add llvm-tools'" >&2
    return 1
  fi
  ZIG="$(command -v zig || true)"
  if [ -z "$ZIG" ]; then
    ZIG="$(nix build --no-link --print-out-paths nixpkgs#zig)/bin/zig" \
      || { echo "zig missing: install it or nix" >&2; return 1; }
  fi
  export ZIG
  CC_aarch64_unknown_linux_musl="$ROOT/tools/hub/zigcc" \
  AR_aarch64_unknown_linux_musl="$ar" \
    cargo build -p bedussi-hub --release --target aarch64-unknown-linux-musl -j 2 \
      --manifest-path "$ROOT/Cargo.toml"
  BIN="$ROOT/target/aarch64-unknown-linux-musl/release/bedussi-hub"
}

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
      cp "$src"/bedussi-hub.service "$src"/bedussi-dir.service "$src"/persistent-bedussi.mount "$1/"
      cp "$src"/dac.service.d/bedussi.conf "$1/dac.service.d/"
      ln -sfn ../bedussi-hub.service "$1/multi-user.target.wants/bedussi-hub.service"
      ln -sfn ../persistent-bedussi.mount "$1/multi-user.target.wants/persistent-bedussi.mount"
    }
    same() {  # $1: a systemd/system directory
      for f in bedussi-hub.service bedussi-dir.service persistent-bedussi.mount dac.service.d/bedussi.conf; do
        cmp -s "$src/$f" "$1/$f" || return 1
      done
      [ -L "$1/multi-user.target.wants/bedussi-hub.service" ] && [ -L "$1/multi-user.target.wants/persistent-bedussi.mount" ]
    }
    LOWER=/overlay/lower/root
    if [ -d $LOWER/etc/systemd/system ] && ! same $LOWER/etc/systemd/system; then
      dev=$(awk -v m=$LOWER "\$5 == m {print \$3}" /proc/self/mountinfo)
      part=/dev/$(sed -n "s/^DEVNAME=//p" /sys/dev/block/$dev/uevent)
      blockdev --setrw "$part"; mount -o remount,rw $LOWER
      put $LOWER/etc/systemd/system; sync
      mount -o remount,ro $LOWER; blockdev --setro "$part"
      echo "boot units written to the eMMC root ($part)"
    fi
    put /etc/systemd/system
    # The old RAM-only dac mask; the drop-in replaces it.
    [ "$(readlink /etc/systemd/system/dac.service 2>/dev/null)" = /dev/null ] && rm -f /etc/systemd/system/dac.service
    systemctl daemon-reload
    if ! mountpoint -q /persistent/bedussi; then
      systemctl stop bedussi-hub.service 2>/dev/null || true
      mkdir -p /overlay/lower/persistent/bedussi
      if [ -d /persistent/bedussi ]; then cp -a /persistent/bedussi/. /overlay/lower/persistent/bedussi/; fi
      sync
      systemctl start persistent-bedussi.mount
      echo "/persistent/bedussi now on the card"
      if [ -x /persistent/bedussi/bin/bedussi-hub ]; then systemctl start bedussi-hub.service; fi
    fi
    mountpoint -q /persistent/bedussi
    rm -rf "$src"'
}
