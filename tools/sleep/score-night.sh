#!/bin/zsh
# Replays a recorded night through the sleep detector (logger/sleepdetect.py)
# and scores its sleep onset and final wake against Eight Sleep. It runs
# inside the data logger's container on the Docker host, where the raw files,
# the state files and Eight Sleep's nights already are. Nothing is sent to
# the hub. About 10 s of one core.
#
#   tools/sleep/score-night.sh 2026-12-10            the night that began that evening
#   tools/sleep/score-night.sh 2026-12-10 --write    also save it as <data>/sleep/<night>.json
#   tools/sleep/score-night.sh 2026-12-10 --json
#   BEDUSSI_DEPLOY_HOST=homelab CONTAINER=bedussi-logger tools/sleep/score-night.sh ...
#
# Note the date: the evening the night began (as the logger's Nights page),
# not the morning it ended (as tools/vitals/compare-night.sh).
# The output is health data: keep it out of Git. zsh, not bash: the SSH agent
# refuses keys to bash on this Mac.
set -euo pipefail
night="${1:?usage: score-night.sh YYYY-MM-DD [--write] [--json] (the evening the night began)}"
shift
[[ "$night" =~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}$' ]] || { echo "not a date: $night" >&2; exit 2; }
for a in "$@"; do
  [[ "$a" == --write || "$a" == --json ]] || { echo "unknown option: $a" >&2; exit 2; }
done
host="${BEDUSSI_DEPLOY_HOST:-homelab}"  # not $HOST: zsh sets that to this machine
container="${CONTAINER:-bedussi-logger}"
ssh "$host" "docker exec $container nice python3 /app/sleepdetect.py replay $night $*"
