#!/bin/zsh
# Checks the hub's vitals (crates/vitals) against Eight Sleep for one night:
# pulls Eight Sleep's figures, fetches that night's raw piezo data from the
# data logger's archive, replays it through vitals-replay and compares.
#
#   tools/vitals/compare-night.sh 2026-12-11        the night that ended that morning
#   SIDE=right RAW_HOST=homelab tools/vitals/compare-night.sh 2026-12-11
#   NO_PULL=1 CAPTURES=~/git/bedussi/captures ...   skip the pull; captures elsewhere
#
# Health data stays out of Git: everything goes to captures/vitals/<date>/
# (ignored), with the report in report.md. The raw files are picked by when
# the logger closed them (each hour's file closes at the end of its hour), so
# either archive naming works. The build waits for other builds (one heavy
# job at a time) and uses 2 jobs. zsh, not bash: the SSH agent refuses keys
# to bash on this Mac.
set -euo pipefail
date="${1:?usage: compare-night.sh YYYY-MM-DD (the morning the night ended)}"
side="${SIDE:-left}"
host="${RAW_HOST:-homelab}"
raw_dir="${RAW_DIR:-/Skystore/bedussi/raw}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
captures="${CAPTURES:-$root/captures}"
out="$captures/vitals/$date"
mkdir -p "$out/raw"

if [[ -z "${NO_PULL:-}" ]]; then
  prev="$(python3 -c 'import datetime,sys; print(datetime.date.fromisoformat(sys.argv[1]) - datetime.timedelta(days=1))' "$date")"
  "$root/tools/eightsleep/pull.sh" --from "$prev" --to "$date" >/dev/null
fi
es=( "$captures"/eightsleep/*/"$date".json(N) )
(( ${#es} )) || { echo "no Eight Sleep file for $date in captures/eightsleep" >&2; exit 1; }
es="${es[1]}"

# Session span, Unix seconds: from its start to an hour after presence ends.
read start end < <(python3 -I -c '
import json, sys, datetime as d
s = json.load(open(sys.argv[1]))["sessions"][0]
t = lambda x: int(d.datetime.fromisoformat(x.replace("Z", "+00:00")).timestamp())
print(t(s["ts"]), t(s.get("presenceEnd") or s["sleepEnd"]) + 3900)' "$es")

files=( ${(f)"$(ssh "$host" "cd $raw_dir && find . -maxdepth 1 -name 'night-*.txt.gz' -newermt @$start ! -newermt @$end -printf '%T@ %f\n' | sort -n | cut -d' ' -f2")"} )
(( ${#files} )) || { echo "no raw files on $host between the session's start and end" >&2; exit 1; }
for f in $files; do
  [[ -s "$out/raw/$f" ]] || scp -q "$host:$raw_dir/$f" "$out/raw/$f"
done
echo "$date: ${#files} raw files, $es" >&2

while pgrep -f "xcodebuild|bin/cargo|rustc" >/dev/null; do sleep 10; done
nice cargo build -q -j 2 --release -p vitals --bin vitals-replay --manifest-path "$root/Cargo.toml"
bin="$root/target/release/vitals-replay"

# Each file is gzip; a cut-off one still gives what came before.
for f in $files; do gzcat "$out/raw/$f" 2>/dev/null || true; done | nice "$bin" --csv --all - > "$out/replay.csv" 2> "$out/replay.log"
python3 -I "$root/tools/vitals/compare.py" "$es" "$out/replay.csv" --side "$side" | tee "$out/report.md"
