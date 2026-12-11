#!/usr/bin/env bash
set -euo pipefail
export CI=1 NODE_ENV=development EXPO_NO_TELEMETRY=1

# Keep the generated project and native intermediates between source edits.
dependencies=$(sha256sum package*.json ../hub-client/package.json)
if [[ $(cat node_modules/.bedussi-deps 2>/dev/null) != "$dependencies" ]]; then
  npm ci --no-audit --no-fund
  echo "$dependencies" > node_modules/.bedussi-deps
fi
native=$(sha256sum node_modules/.bedussi-deps app.json plugins/*.js assets/* modules/*/*.json)
if [[ $(cat android/.bedussi-native 2>/dev/null) != "$native" ]]; then
  npx expo prebuild --clean --platform android --no-install
  echo "$native" > android/.bedussi-native
fi

cd android
./gradlew :app:assembleDebug --build-cache --no-daemon --max-workers=1 \
  -Pkotlin.compiler.execution.strategy=in-process -PreactNativeArchitectures=arm64-v8a
apksigner verify app/build/outputs/apk/debug/app-debug.apk
