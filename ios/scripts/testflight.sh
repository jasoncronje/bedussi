#!/usr/bin/env bash
# An iPhone build for internal TestFlight, the way Mailussi's
# scripts/release-ios.sh does it: archive the Bedussi scheme in Release,
# export it with the App Store Connect method, upload it, wait for Apple to
# process it, set What to Test, add it to the TestFlight group and tag it.
#
#   scripts/testflight.sh                    release this checkout (ios/ must be committed)
#   scripts/testflight.sh --skip-upload      archive and export only: a dry run that uploads nothing
#   scripts/testflight.sh --notes "text"     What to Test (default: subjects of commits under ios/
#                                            since the last testflight-ios-build-* tag)
#   scripts/testflight.sh --build-number 7   CFBundleVersion (default: latest TestFlight build + 1)
#   scripts/testflight.sh --fresh            delete the previous archive for this build first
#
# Credentials: the App Store Connect API key named in the gitignored
# .env.signing (.env.signing.example), plain or as 1Password references; the
# private key is written to a mode-600 temp file deleted on exit. Optional
# there: BEDUSSI_IOS_APP_ID (else looked up by bundle ID) and
# BEDUSSI_IOS_TESTFLIGHT_GROUP (default Household). The build number is
# passed to xcodebuild, so project.yml's CURRENT_PROJECT_VERSION is not bumped.
# Builds Release into build/ios-release/ and installs nothing.
set -euo pipefail

IOS="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ROOT="$(cd "$IOS/.." && pwd)"
cd "$IOS"

SCHEME=Bedussi
BUNDLE_ID=io.cronje.bedussi
TEAM_ID=44BZWUR5K9
OUT="$IOS/build/ios-release"
ENV_FILE="${BEDUSSI_SIGNING_ENV:-$IOS/.env.signing}"
TAG_PREFIX=testflight-ios-build-

SKIP_UPLOAD=0 FRESH=0 NOTES="" BUILD_NUMBER=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --skip-upload) SKIP_UPLOAD=1 ;;
    --fresh) FRESH=1 ;;
    --notes) NOTES="${2:?--notes needs text}"; shift ;;
    --build-number) BUILD_NUMBER="${2:?--build-number needs a number}"; shift ;;
    -h | --help) sed -n 2,21p "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "usage: scripts/testflight.sh [--skip-upload] [--notes <text>] [--build-number <n>] [--fresh]" >&2; exit 64 ;;
  esac
  shift
done

log() { printf '%s %s\n' "$(date '+%F %T')" "$*"; }
fail() { echo "testflight: $*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || fail "missing command: $1"; }

# Agents reach 1Password through op-agents; the user's own shell uses op.
OP="$HOME/.local/bin/op-agents"
[[ -x "$OP" ]] || OP="$(command -v op || true)"
need asc; need xcodegen; need xcodebuild; need python3
[[ -f "$ENV_FILE" ]] || fail "missing $ENV_FILE (copy .env.signing.example)"

# A release is built from committed source, so the notes and the tag match it.
# Only the iPhone app's inputs count; other work in the repo may be in progress.
[[ -z "$(git -C "$ROOT" status --porcelain --untracked-files=no -- ios)" ]] || fail "uncommitted changes under ios/; commit first"

# Read without sourcing so nothing in it can run.
env_value() { sed -n "s/^$1=//p" "$ENV_FILE" | tail -1 | sed -e 's/^["'\'']//' -e 's/["'\'']$//'; }
resolve() {
  local v; v="$(env_value "$1")"
  [[ -n "$v" ]] || fail "$1 is empty in $ENV_FILE"
  if [[ "$v" == op://* ]]; then
    [[ -n "$OP" ]] || fail "missing command: op (1Password CLI)"
    v="$("$OP" read "$v")" || fail "op could not read the reference for $1"
  fi
  printf '%s' "$v"
}

mkdir -p "$OUT"
KEY_ID="$(resolve ASC_KEY_ID)"
ISSUER_ID="$(resolve ASC_ISSUER_ID)"
# xcodebuild only authenticates with a key file named AuthKey_<KEYID>.p8.
KEY_DIR="$(mktemp -d "$OUT/authkey.XXXXXX")"
trap 'rm -rf "$KEY_DIR"' EXIT
chmod 700 "$KEY_DIR"
KEY_FILE="$KEY_DIR/AuthKey_$KEY_ID.p8"
# The key field is itself a reference to the .p8 in 1Password.
KEY_REF="$(resolve ASC_PRIVATE_KEY_OP_REF)"
if [[ "$KEY_REF" == op://* ]]; then "$OP" read --force --out-file "$KEY_FILE" "$KEY_REF" >/dev/null; else printf '%s\n' "$KEY_REF" >"$KEY_FILE"; fi
chmod 600 "$KEY_FILE"
grep -q "BEGIN PRIVATE KEY" "$KEY_FILE" || fail "the App Store Connect key did not resolve to a .p8"

# asc reads the key from the environment.
export ASC_KEY_ID="$KEY_ID" ASC_ISSUER_ID="$ISSUER_ID" ASC_PRIVATE_KEY_PATH="$KEY_FILE"
AUTH=(-authenticationKeyPath "$KEY_FILE" -authenticationKeyID "$KEY_ID" -authenticationKeyIssuerID "$ISSUER_ID")

APP_ID="$(env_value BEDUSSI_IOS_APP_ID)"
if [[ -z "$APP_ID" ]]; then
  APP_ID="$(asc apps list --bundle-id "$BUNDLE_ID" | python3 -c 'import json,sys; print(json.load(sys.stdin)["data"][0]["id"])')" ||
    fail "could not find the App Store Connect app for $BUNDLE_ID"
fi
GROUP="$(env_value BEDUSSI_IOS_TESTFLIGHT_GROUP)"; GROUP="${GROUP:-Household}"

if [[ -z "$BUILD_NUMBER" ]]; then
  BUILD_NUMBER="$(asc builds next-build-number --app "$APP_ID" --platform IOS |
    python3 -c 'import json,sys; print(json.load(sys.stdin)["nextBuildNumber"])')" ||
    fail "could not ask App Store Connect for the next build number"
fi
[[ "$BUILD_NUMBER" =~ ^[0-9]+$ ]] || fail "build number must be a number, got '$BUILD_NUMBER'"
log "building $SCHEME build $BUILD_NUMBER from $(git rev-parse --short HEAD)"

# What to Test: the iPhone app's commit subjects since the last TestFlight build.
if [[ -z "$NOTES" ]]; then
  LAST_TAG="$(git tag --merged HEAD --list "${TAG_PREFIX}*" --sort=-version:refname | sed -n 1p)"
  [[ -n "$LAST_TAG" ]] || fail "no ${TAG_PREFIX}* tag yet; pass --notes"
  NOTES="$(git log --no-merges -n 40 --format='- %s' "$LAST_TAG..HEAD" -- "$IOS")"
  [[ -n "$NOTES" ]] || fail "no iPhone app changes since $LAST_TAG; pass --notes to release anyway"
fi
printf 'What to Test:\n%s\n' "$NOTES"

ARCHIVE="$OUT/$SCHEME-$BUILD_NUMBER.xcarchive"
EXPORT="$OUT/$SCHEME-$BUILD_NUMBER-export"
LOG="$OUT/$SCHEME-$BUILD_NUMBER.log"
if [[ $FRESH == 1 ]]; then rm -rf "$ARCHIVE"; fi
rm -rf "$EXPORT"

xcodegen generate >/dev/null
if [[ -d "$ARCHIVE" ]]; then
  log "reusing $ARCHIVE (--fresh rebuilds it)"
else
  log "archiving (log: $LOG)"
  # -jobs 4: other services share this Mac.
  if ! xcodebuild archive -project "$IOS/Bedussi.xcodeproj" -scheme "$SCHEME" -configuration Release \
       -destination 'generic/platform=iOS' -derivedDataPath "$OUT/DerivedData" -archivePath "$ARCHIVE" \
       -jobs 4 -allowProvisioningUpdates "${AUTH[@]}" \
       CURRENT_PROJECT_VERSION="$BUILD_NUMBER" >"$LOG" 2>&1; then
    { grep -E "error:|\*\* ARCHIVE FAILED" "$LOG" | sort -u | sed -n 1,30p >&2; } || true
    fail "archive failed; full log: $LOG"
  fi
fi

APP="$ARCHIVE/Products/Applications/Bedussi.app"
plist() { /usr/libexec/PlistBuddy -c "Print :$1" "$APP/Info.plist" 2>/dev/null || true; }
[[ "$(plist CFBundleIdentifier)" == "$BUNDLE_ID" ]] || fail "archived bundle ID is '$(plist CFBundleIdentifier)', expected $BUNDLE_ID"
[[ "$(plist CFBundleVersion)" == "$BUILD_NUMBER" ]] || fail "archived build number is '$(plist CFBundleVersion)', expected $BUILD_NUMBER"
VERSION="$(plist CFBundleShortVersionString)"
log "archived $VERSION ($BUILD_NUMBER)"

cat >"$OUT/export-options.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>destination</key><string>export</string>
	<key>manageAppVersionAndBuildNumber</key><false/>
	<key>method</key><string>app-store-connect</string>
	<key>signingStyle</key><string>automatic</string>
	<key>stripSwiftSymbols</key><true/>
	<key>teamID</key><string>$TEAM_ID</string>
	<key>uploadSymbols</key><true/>
</dict>
</plist>
PLIST
log "exporting"
xcodebuild -exportArchive -archivePath "$ARCHIVE" -exportPath "$EXPORT" \
  -exportOptionsPlist "$OUT/export-options.plist" -allowProvisioningUpdates "${AUTH[@]}" >>"$LOG" 2>&1 ||
  { grep -E "error:|EXPORT FAILED" "$LOG" | sort -u | sed -n 1,30p >&2; fail "export failed; full log: $LOG"; }
IPA="$(find "$EXPORT" -maxdepth 1 -name '*.ipa' -print -quit)"
[[ -n "$IPA" ]] || fail "no .ipa under $EXPORT"
log "exported $IPA"

if [[ $SKIP_UPLOAD == 1 ]]; then
  log "--skip-upload: stopping before the upload. Archive: $ARCHIVE"
  exit 0
fi

since="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
log "uploading build $BUILD_NUMBER"
asc builds upload --app "$APP_ID" --ipa "$IPA" --build-number "$BUILD_NUMBER" --output json >/dev/null
log "waiting for Apple to process it (a few minutes)"
# The upload is committed by now: a dropped connection retries the wait, never the upload.
for attempt in 1 2 3; do
  if asc builds wait --app "$APP_ID" --build-number "$BUILD_NUMBER" --platform IOS --since "$since" \
       --timeout "${BEDUSSI_ASC_PROCESSING_TIMEOUT:-20m}" --poll-interval 20s --fail-on-invalid >/dev/null; then break; fi
  [[ $attempt == 3 ]] && fail "processing didn't finish; check App Store Connect, then finish by hand (notes, group, tag $TAG_PREFIX$BUILD_NUMBER); don't rerun, that uploads again"
  log "waiting failed (attempt $attempt); retrying in 30s"; sleep 30
done

selector=(--app "$APP_ID" --build-number "$BUILD_NUMBER" --platform IOS)
selector_notes=("${selector[@]}" --locale en-US)
if asc builds test-notes view "${selector_notes[@]}" >/dev/null 2>&1; then
  asc builds test-notes update "${selector_notes[@]}" --whats-new "$NOTES" >/dev/null
else
  asc builds test-notes create "${selector_notes[@]}" --whats-new "$NOTES" >/dev/null
fi
log "What to Test set"

# An internal group with access to all builds gets it anyway.
if asc builds add-groups "${selector[@]}" --group "$GROUP" >/dev/null 2>&1; then
  log "added to $GROUP"
else
  log "note: could not add the build to '$GROUP' (an internal group with access to all builds already has it)"
fi

TAG="$TAG_PREFIX$BUILD_NUMBER"
git tag -a "$TAG" -m "TestFlight build $BUILD_NUMBER" -m "$NOTES"
# The tag is a bookmark: a failed push is reported, never fatal.
if GIT_TERMINAL_PROMPT=0 timeout 60 git push origin "refs/tags/$TAG" >"$OUT/tag-push-$BUILD_NUMBER.log" 2>&1; then
  log "pushed tag $TAG"
else
  log "note: tag $TAG is local only; push it with: git push origin refs/tags/$TAG"
fi
log "done: Bedussi $VERSION ($BUILD_NUMBER) is on TestFlight, tagged $TAG"
