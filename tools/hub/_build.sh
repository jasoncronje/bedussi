# shellcheck shell=bash
# Builds the hub binary. Sourced by _hub.sh and by CI
# (.github/workflows/hub-release.yml), so both build the same way.
ROOT="${ROOT:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)}"

# Static aarch64 build. The C parts (ring, bundled SQLite) are compiled with
# zig cc against musl (tools/hub/zigcc) and archived with llvm-ar
# (`rustup component add llvm-tools`). zig comes from PATH, else from nixpkgs
# (brew installs don't last here: nix-darwin's brew cleanup removes them).
#
# BEDUSSI_VERSION is the version the binary reports. CI sets the release
# version; a local build is `<crate version>-dev.g<commit>`, which sorts
# before that release. CARGO_JOBS defaults to 2 (don't max out the Mac).
build_hub() {
  local sysroot ar
  sysroot="$(rustc --print sysroot)"
  for ar in "$sysroot"/lib/rustlib/*/bin/llvm-ar ""; do [ -x "$ar" ] && break; done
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
  if [ -z "${BEDUSSI_VERSION:-}" ]; then
    local crate
    crate="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$ROOT/crates/bedussi-hub/Cargo.toml" | head -1)"
    BEDUSSI_VERSION="$crate-dev.g$(git -C "$ROOT" rev-parse --short=7 HEAD)"
  fi
  export BEDUSSI_VERSION
  CC_aarch64_unknown_linux_musl="$ROOT/tools/hub/zigcc" \
  AR_aarch64_unknown_linux_musl="$ar" \
    cargo build -p bedussi-hub --release --target aarch64-unknown-linux-musl -j "${CARGO_JOBS:-2}" \
      --manifest-path "$ROOT/Cargo.toml"
  BIN="$ROOT/target/aarch64-unknown-linux-musl/release/bedussi-hub"
}
