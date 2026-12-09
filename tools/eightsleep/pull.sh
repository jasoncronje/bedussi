#!/usr/bin/env bash
# Pulls Eight Sleep's nights into captures/eightsleep/ (see pull.py).
# Credentials come from 1Password at run time and are never written to disk:
# tools/eightsleep/credentials.env.op holds op:// references (ignored by Git;
# copy credentials.env.op.example).
#
# Usage: tools/eightsleep/pull.sh [--from YYYY-MM-DD] [--to YYYY-MM-DD] [--tz Zone]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
refs="$here/credentials.env.op"
if [[ ! -f "$refs" ]]; then
  echo "pull: $refs is missing; copy credentials.env.op.example and fill in the op:// references" >&2
  exit 1
fi
OP="$(command -v op-agents || echo "$HOME/.local/bin/op-agents")"; [[ -x "$OP" ]] || OP=op
exec "$OP" run --env-file "$refs" -- python3 -I "$here/pull.py" "$@"
