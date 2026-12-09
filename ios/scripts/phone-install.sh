#!/usr/bin/env bash
# Build a signed debug app and install it on a connected iPhone.
#
#   scripts/phone-install.sh <device name or UDID>
#
# Xcode on the build Mac has no Apple account, so the build signs with an
# App Store Connect API key. `.env.signing` (not committed) names it, either as
# plain values or as 1Password `op://` references. See `.env.signing.example`.
set -euo pipefail

cd "$(dirname "$0")/.."
fail() { echo "phone-install: $*" >&2; exit 1; }

DEVICE="${1:-}"
[[ -n "$DEVICE" ]] || fail "usage: scripts/phone-install.sh <device name or UDID>"
ENV_FILE="${BEDUSSI_SIGNING_ENV:-.env.signing}"
[[ -f "$ENV_FILE" ]] || fail "missing $ENV_FILE (copy .env.signing.example)"

UDID="$(xcrun devicectl list devices 2>/dev/null | awk -v d="$DEVICE" '$0 ~ d && /physical/ && /available|connected/ { for (i = 1; i <= NF; i++) if ($i ~ /^[0-9A-F]{8}-[0-9A-F]{16}$/) print $i }' | head -1)"
[[ -n "$UDID" ]] || fail "$DEVICE isn't available: it must be unlocked, trusted, with Developer Mode on."

op="$HOME/.local/bin/op-agents"
[[ -x "$op" ]] || op="$(command -v op || true)"
env_value() { sed -n "s/^$1=//p" "$ENV_FILE" | tail -1 | sed -e 's/^["'\'']//' -e 's/["'\'']$//'; }
resolve() {
  local v; v="$(env_value "$1")"
  [[ -n "$v" ]] || fail "$1 is empty in $ENV_FILE"
  if [[ "$v" == op://* ]]; then
    [[ -n "$op" ]] || fail "missing command: op (1Password CLI)"
    v="$("$op" read "$v")" || fail "op could not read $1"
  fi
  printf '%s' "$v"
}

key_id="$(resolve ASC_KEY_ID)"
issuer="$(resolve ASC_ISSUER_ID)"
key_dir="$(mktemp -d)"
trap 'rm -rf "$key_dir"' EXIT
chmod 700 "$key_dir"
# xcodebuild accepts the key only under App Store Connect's own name.
key_file="$key_dir/AuthKey_$key_id.p8"
key_ref="$(resolve ASC_PRIVATE_KEY_OP_REF)"
if [[ "$key_ref" == op://* ]]; then "$op" read --force --out-file "$key_file" "$key_ref" >/dev/null; else printf '%s\n' "$key_ref" >"$key_file"; fi
chmod 600 "$key_file"
grep -q "BEGIN PRIVATE KEY" "$key_file" || fail "the App Store Connect key did not resolve to a .p8"

xcodegen generate >/dev/null
# -jobs 4: other services share this Mac.
xcodebuild -project Bedussi.xcodeproj -scheme Bedussi -configuration Debug \
  -destination "id=$UDID" -derivedDataPath build -jobs 4 -quiet \
  -allowProvisioningUpdates -allowProvisioningDeviceRegistration \
  -authenticationKeyPath "$key_file" -authenticationKeyID "$key_id" -authenticationKeyIssuerID "$issuer" \
  build

xcrun devicectl device install app --device "$UDID" build/Build/Products/Debug-iphoneos/Bedussi.app
xcrun devicectl device process launch --device "$UDID" io.cronje.bedussi >/dev/null || true
echo "phone-install: installed on $DEVICE ($UDID)."
