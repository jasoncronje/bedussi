#!/usr/bin/env bash
# Deploys the committed logger to the Docker host and rebuilds it there.
#
# Ships logger/Dockerfile*, logger/run.py, logger/bedussi_logger.py, logger/webserver.py,
# logger/dashboard.py, logger/hubadmin.py, logger/sleepdetect.py, logger/webapp/.keep
# and tools/eightsleep/pull.py
# from git (a commit, not the working tree), plus the Expo web export built
# here from expo/ (`npx expo export -p web`) into logger/webapp/, into the
# host's build folder; runs `docker compose up -d --build bedussi-logger`, and
# waits for the web server and, by default, recording.
#
# The web export is built from the working tree, so it is built only when
# deploying HEAD with expo/ and hub-client/ clean (no changes, no untracked
# files); otherwise the deploy stops. It needs expo/node_modules (npm ci in
# expo/). BEDUSSI_DEPLOY_NO_WEB=1 skips it: the image then has no web app and
# / only says so (unless BEDUSSI_WEB_ROOT points at a mounted one).
# The image is built on the host. The logger resumes from its cursor, so a
# quick restart loses no records.
#
# Usage: logger/deploy.sh [git ref]        (default HEAD)
# Settings (environment; defaults fit the reference homelab):
#   BEDUSSI_DEPLOY_HOST   ssh host                      (homelab)
#   BEDUSSI_DEPLOY_DIR    build folder on the host      (/opt/docker/apps/bedussi-logger)
#   BEDUSSI_COMPOSE_FILE  compose file on the host: the project's main entry
#                         point, so labels and networks stay intact
#                                                       (/opt/docker/compose/compose.yaml)
#   BEDUSSI_DEPLOY_NO_WEB 1: ship without building the web app   (unset)
#   BEDUSSI_DEPLOY_POD_OFFLINE 1: skip waiting for recording when the Pod is unplugged
#   BEDUSSI_DEPLOY_WORKERS Metro workers for the web build         (2)
#   BEDUSSI_DEPLOY_WRAP   command prefix on the host for the restart, e.g. one
#                         that pauses monitoring alerts ("<runner> run bedussi-logger --");
#                         run from the compose file's folder (default none)
# The compose service builds with context BEDUSSI_DEPLOY_DIR and
# dockerfile logger/Dockerfile (see logger/README.md).
set -euo pipefail
ref="${1:-HEAD}"
host="${BEDUSSI_DEPLOY_HOST:-homelab}"
dir="${BEDUSSI_DEPLOY_DIR:-/opt/docker/apps/bedussi-logger}"
compose="${BEDUSSI_COMPOSE_FILE:-/opt/docker/compose/compose.yaml}"
wrap="${BEDUSSI_DEPLOY_WRAP:-}"
no_web="${BEDUSSI_DEPLOY_NO_WEB:-}"
files=(logger/Dockerfile logger/Dockerfile.dockerignore logger/run.py logger/bedussi_logger.py logger/webserver.py logger/dashboard.py logger/hubadmin.py logger/sleepdetect.py logger/webapp/.keep tools/eightsleep/pull.py)
web_sources=(expo hub-client)

cd "$(git rev-parse --show-toplevel)"
rev="$(git rev-parse --short "$ref")"
if [[ "$ref" == HEAD ]] && ! git diff --quiet HEAD -- "${files[@]}"; then
  echo "deploy: note: uncommitted changes in ${files[*]} are not deployed" >&2
fi

if [[ "$no_web" != 1 ]]; then
  if [[ "$(git rev-parse "$ref^{commit}")" != "$(git rev-parse HEAD)" ]]; then
    echo "deploy: the web app is built from the working tree, so it can only ship with HEAD, not $ref." >&2
    echo "deploy: check out $ref first, or set BEDUSSI_DEPLOY_NO_WEB=1 to deploy without the web app." >&2
    exit 1
  fi
  if [[ -n "$(git status --porcelain -- "${web_sources[@]}")" ]]; then
    echo "deploy: expo/ or hub-client/ has uncommitted or untracked changes; the web app must match the commit:" >&2
    git status --short -- "${web_sources[@]}" >&2
    echo "deploy: commit or stash them, or set BEDUSSI_DEPLOY_NO_WEB=1 to deploy without the web app." >&2
    exit 1
  fi
  if [[ ! -d expo/node_modules ]]; then
    echo "deploy: expo/node_modules is missing; run npm ci in expo/ first (or BEDUSSI_DEPLOY_NO_WEB=1)." >&2
    exit 1
  fi
fi

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/build"
git archive --format=tar "$ref" "${files[@]}" | tar -x -C "$stage/build"
if [[ "$no_web" != 1 ]]; then
  echo "deploy: building the web app (expo export -p web)"
  # No mock hub in a shipped build, whatever this shell has set.
  # Two Metro workers: this Mac runs other builds, and must not be maxed out.
  (cd expo && env -u EXPO_PUBLIC_MOCK_HUB nice npx expo export -p web --max-workers "${BEDUSSI_DEPLOY_WORKERS:-2}" --output-dir "$stage/web" >&2)
  if [[ ! -f "$stage/web/index.html" ]]; then
    echo "deploy: the web export has no index.html; not deploying." >&2
    exit 1
  fi
  cp -R "$stage/web/." "$stage/build/logger/webapp/"
else
  echo "deploy: BEDUSSI_DEPLOY_NO_WEB=1: no web app in this image"
fi

echo "deploy: $rev to $host:$dir"
tar -C "$stage/build" -cf - . | ssh "$host" "set -euo pipefail
  tmp=\$(mktemp -d); trap 'rm -rf \"\$tmp\"' EXIT
  tar -x -C \"\$tmp\"
  echo '$rev' > \"\$tmp/REVISION\"
  mkdir -p '$dir'
  rsync -a --delete \"\$tmp/\" '$dir/'
  cd \"\$(dirname '$compose')\"
  docker compose -f '$compose' build bedussi-logger
  $wrap docker compose -f '$compose' up -d --wait --wait-timeout 120 bedussi-logger"

echo "deploy: web server ready"
if [[ "${BEDUSSI_DEPLOY_POD_OFFLINE:-}" == 1 ]]; then
  echo "deploy: Pod offline mode, recording not verified" >&2
  exit 0
fi

echo "deploy: waiting for recording (/health)"
for _ in $(seq 1 24); do
  sleep 5
  if body="$(ssh "$host" "docker exec bedussi-logger python3 -c \"import urllib.request as u; print(u.urlopen('http://127.0.0.1:8080/health', timeout=4).read().decode())\"" 2>/dev/null)"; then
    echo "deploy: healthy: $body"
    exit 0
  fi
done
echo "deploy: not healthy after 2 minutes; see: ssh $host docker logs --tail 50 bedussi-logger" >&2
exit 1
