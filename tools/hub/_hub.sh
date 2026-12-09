# Shared by the tools/hub scripts. Source it.
HUB="${HUB:-192.168.1.50}"
KEY="${KEY:-$HOME/.ssh/bedussi_pod}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
ssh_hub() { ssh -i "$KEY" -p 8822 -o ConnectTimeout=10 "root@$HUB" "$@"; }

# Static aarch64 build. ring's C parts are compiled by the Mac's clang for
# aarch64 Linux and archived with llvm-ar (`rustup component add llvm-tools`).
build_hub() {
  local sysroot ar
  sysroot="$(rustc --print sysroot)"
  ar="$(ls "$sysroot"/lib/rustlib/*/bin/llvm-ar 2>/dev/null | head -1)"
  if [ -z "$ar" ]; then
    echo "llvm-ar missing: run 'rustup component add llvm-tools'" >&2
    return 1
  fi
  CC_aarch64_unknown_linux_musl=clang \
  CFLAGS_aarch64_unknown_linux_musl="--target=aarch64-unknown-linux-gnu" \
  AR_aarch64_unknown_linux_musl="$ar" \
    cargo build -p bedussi-hub --release --target aarch64-unknown-linux-musl -j 2 \
      --manifest-path "$ROOT/Cargo.toml"
  BIN="$ROOT/target/aarch64-unknown-linux-musl/release/bedussi-hub"
}
