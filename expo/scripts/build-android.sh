#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."

profile=${1-development}
case "$profile" in
  development) variant=debug ;;
  preview|production)
    variant=release
    if [[ ! -r ${BEDUSSI_CREDENTIALS:-expo/credentials.json} ]]; then
      echo "Set BEDUSSI_CREDENTIALS to the absolute path of the EAS credentials.json file." >&2
      exit 1
    fi
    ;;
  *) echo "Choose development, preview or production." >&2; exit 2 ;;
esac
mkdir -p expo/.expo
transport=ssh
if [[ -x "$HOME/.local/bin/ssh-agents" ]]; then
  transport="$HOME/.local/bin/ssh-agents"
fi
apk="expo/.expo/bedussi-$profile.apk"
tmp=$(mktemp -d "$apk.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

# Send only the app and its local dependency. Keep stdout for the verified APK.
# The remote shell expands the variables in the SSH command.
# shellcheck disable=SC2016
COPYFILE_DISABLE=1 tar --no-xattrs -cf - --exclude='._*' --exclude=node_modules --exclude=.DS_Store --exclude=build \
  expo/{app.json,package*.json,metro.config.js,tsconfig.json,assets,modules,plugins,src,scripts} \
  hub-client/{package.json,src} |
"$transport" -T -o ForwardAgent=no homelab "variant=$variant" '
  set -eu
  root="$HOME/.cache/bedussi-android"
  mkdir -p "$root/work" "$root/home"
  exec 9>"$root/build.lock"
  flock 9
  incoming=$(mktemp -d "$root/input.XXXXXX")
  trap "rm -rf \"$incoming\"" EXIT
  tar -xf - -C "$incoming"
  rsync -ac --delete --exclude=/expo/android --exclude=/expo/node_modules --exclude=/expo/.expo \
    --exclude="/expo/modules/*/android/build" \
    "$incoming/" "$root/work/"
  docker build -q -t bedussi-android - < "$root/work/expo/scripts/android.Dockerfile" >&2
  docker run --rm --cpus=6 --memory=8g --memory-swap=8g \
    -v "$root/work:/work" -v "$root/home:/home/node" -w /work/expo \
    bedussi-android bash scripts/assemble-android.sh "$variant" >&2
  cat "$root/work/expo/android/app/build/outputs/apk/$variant/app-$variant.apk"
' > "$tmp/build.apk"
unzip -tq "$tmp/build.apk" >/dev/null
if [[ $variant == release ]]; then
  node expo/scripts/sign-android.mjs "$tmp" "$transport"
fi
mv "$tmp/build.apk" "$apk"
echo "Built $PWD/$apk"
