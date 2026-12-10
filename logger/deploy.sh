#!/usr/bin/env bash
# Deploys the committed logger to the Docker host and rebuilds it there.
#
# Ships logger/Dockerfile*, logger/run.py, logger/bedussi_logger.py, logger/webserver.py,
# logger/dashboard.py, logger/hubadmin.py, logger/web/
# and tools/eightsleep/pull.py
# from git (a commit, not the working tree) into the host's build folder, runs
# `docker compose up -d --build bedussi-logger`, and waits for /health.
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
files=(logger/Dockerfile logger/Dockerfile.dockerignore logger/run.py logger/bedussi_logger.py logger/webserver.py logger/dashboard.py logger/hubadmin.py logger/web tools/eightsleep/pull.py)

cd "$(git rev-parse --show-toplevel)"
rev="$(git rev-parse --short "$ref")"
if [[ "$ref" == HEAD ]] && ! git diff --quiet HEAD -- "${files[@]}"; then
  echo "deploy: note: uncommitted changes in ${files[*]} are not deployed" >&2
fi
echo "deploy: $rev to $host:$dir"
git archive --format=tar "$ref" "${files[@]}" | ssh "$host" "set -euo pipefail
  tmp=\$(mktemp -d); trap 'rm -rf \"\$tmp\"' EXIT
  tar -x -C \"\$tmp\"
  echo '$rev' > \"\$tmp/REVISION\"
  mkdir -p '$dir'
  rsync -a --delete \"\$tmp/\" '$dir/'
  cd \"\$(dirname '$compose')\"
  docker compose -f '$compose' build bedussi-logger
  $wrap docker compose -f '$compose' up -d bedussi-logger"

echo "deploy: waiting for /health"
for _ in $(seq 1 24); do
  sleep 5
  if body="$(ssh "$host" "docker exec bedussi-logger python3 -c \"import urllib.request as u; print(u.urlopen('http://127.0.0.1:8080/health', timeout=4).read().decode())\"" 2>/dev/null)"; then
    echo "deploy: healthy: $body"
    exit 0
  fi
done
echo "deploy: not healthy after 2 minutes; see: ssh $host docker logs --tail 50 bedussi-logger" >&2
exit 1
