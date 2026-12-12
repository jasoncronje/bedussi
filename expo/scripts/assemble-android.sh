#!/usr/bin/env bash
set -euo pipefail
export CI=1 EXPO_NO_TELEMETRY=1
variant=${1:?Missing Android variant}
case "$variant" in
  debug) export NODE_ENV=development ;;
  release) export NODE_ENV=production ;;
  *) exit 2 ;;
esac

# Keep the generated project and native intermediates between source edits.
dependencies=$(sha256sum package*.json ../hub-client/package.json)
if [[ $(cat node_modules/.bedussi-deps 2>/dev/null) != "$dependencies" ]]; then
  npm ci --include=dev --no-audit --no-fund
  echo "$dependencies" > node_modules/.bedussi-deps
fi
native=$(sha256sum node_modules/.bedussi-deps app.json plugins/*.js assets/* modules/*/*.json)
if [[ $(cat android/.bedussi-native 2>/dev/null) != "$native" ]]; then
  npx expo prebuild --clean --platform android --no-install
  echo "$native" > android/.bedussi-native
fi

cd android
./gradlew ":app:assemble${variant^}" --build-cache --no-daemon --max-workers=1 \
  -Pkotlin.compiler.execution.strategy=in-process -PreactNativeArchitectures=arm64-v8a
apk="app/build/outputs/apk/$variant/app-$variant.apk"
apksigner verify "$apk"
if [[ $variant == release ]]; then
  unzip -tq "$apk" assets/index.android.bundle
fi
