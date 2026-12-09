#!/usr/bin/env bash
# Builds bedussi-observe for the hub: a static aarch64 Linux binary (musl).
#
# Needs only rustup's aarch64-unknown-linux-musl target (the Rust standard
# library for it, which ships musl's C runtime) and rust-lld, which comes with
# every Rust toolchain. No C cross-compiler, Docker or Zig: the crate and its
# dependencies are pure Rust, so nothing needs a C compiler. See README.md.
#
# Usage: crates/bedussi-observe/scripts/build-hub.sh
#   JOBS=2 by default; don't run it while another build is running.
# Output: target/aarch64-unknown-linux-musl/release/bedussi-observe
set -euo pipefail

TARGET=aarch64-unknown-linux-musl
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
cd "$ROOT"

if ! rustup target list --installed | grep -qx "$TARGET"; then
  echo "error: the Rust target $TARGET is not installed." >&2
  echo "  Install it once with: rustup target add $TARGET" >&2
  exit 1
fi

# Link with the LLD that ships with Rust; musl's crt and libc come from the
# target's self-contained files. Size settings apply to this build only.
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS="-C target-feature=+crt-static"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=s
export CARGO_PROFILE_RELEASE_LTO=true
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
export CARGO_PROFILE_RELEASE_STRIP=true

cargo build -j "${JOBS:-2}" --release --locked -p bedussi-observe --target "$TARGET"

BIN="target/$TARGET/release/bedussi-observe"
echo
echo "built: $BIN"
if command -v file >/dev/null 2>&1; then file "$BIN"; fi
ls -l "$BIN"
if command -v shasum >/dev/null 2>&1; then shasum -a 256 "$BIN"; else sha256sum "$BIN"; fi
