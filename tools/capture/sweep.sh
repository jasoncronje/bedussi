#!/bin/sh
# Runs the empty-bed temperature sweep (sweep.py) as a launchd job, so it
# outlives the session that started it. Both sides must stay empty throughout.
# Usage: tools/capture/sweep.sh start <hub url> <token file> <pin file> [minutes per step]
#        tools/capture/sweep.sh stop      # stops early and switches both sides off
#        tools/capture/sweep.sh status
set -eu
LABEL=io.bedussi.sweep
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
case "${1:-}" in
start)
  HUB=${2:?hub url}; TOKEN=${3:?token file}; PIN=${4:?pin file}; STEP=${5:-25}
  OUT="$ROOT/captures/$(date +%Y-%m-%d)/sweep"; mkdir -p "$OUT"
  launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
  cat > "$PLIST" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>$LABEL</string>
  <key>ProgramArguments</key><array>
    <string>/usr/bin/caffeinate</string><string>-is</string>
    <string>/usr/bin/python3</string><string>$ROOT/tools/capture/sweep.py</string>
    <string>$HUB</string><string>$OUT</string><string>$STEP</string>
  </array>
  <key>EnvironmentVariables</key><dict>
    <key>BEDUSSI_TOKEN_FILE</key><string>$TOKEN</string>
    <key>BEDUSSI_PIN_FILE</key><string>$PIN</string>
  </dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><false/>
  <key>StandardOutPath</key><string>$OUT/sweep.log</string>
  <key>StandardErrorPath</key><string>$OUT/sweep.log</string>
</dict></plist>
P
  launchctl bootstrap "gui/$(id -u)" "$PLIST"
  echo "sweeping, logging to $OUT" ;;
stop)
  launchctl kill TERM "gui/$(id -u)/$LABEL" 2>/dev/null || true
  i=0; while launchctl print "gui/$(id -u)/$LABEL" 2>/dev/null | grep -q "pid ="; do
    i=$((i+1)); [ $i -gt 30 ] && break; sleep 1; done
  launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
  rm -f "$PLIST"; echo stopped ;;
status)
  launchctl print "gui/$(id -u)/$LABEL" 2>/dev/null | grep -E "state|pid =" || echo "not running" ;;
*) echo "usage: $0 start <hub url> <token file> <pin file> [minutes] | stop | status" >&2; exit 2 ;;
esac
