#!/bin/sh
# Start or stop the whole-night recorder as a launchd job, so it outlives the
# terminal or agent session that started it.
# Usage: tools/capture/night.sh start <hub> [hours] [name]   # records to captures/<today>/<name or night>
#        tools/capture/night.sh stop
#        tools/capture/night.sh status
set -eu
LABEL=io.bedussi.nightsink
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
case "${1:-}" in
start)
  HUB=${2:?hub address}; HOURS=${3:-12}
  OUT="$ROOT/captures/$(date +%Y-%m-%d)/${4:-night}"; mkdir -p "$OUT"
  launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
  cat > "$PLIST" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>$LABEL</string>
  <key>ProgramArguments</key><array>
    <string>/usr/bin/caffeinate</string><string>-is</string>
    <string>/usr/bin/python3</string><string>$ROOT/tools/capture/nightsink.py</string>
    <string>$HUB</string><string>$OUT</string><string>$HOURS</string>
  </array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><false/>
  <key>StandardOutPath</key><string>$OUT/nightsink.log</string>
  <key>StandardErrorPath</key><string>$OUT/nightsink.log</string>
</dict></plist>
P
  launchctl bootstrap "gui/$(id -u)" "$PLIST"
  echo "recording to $OUT for up to $HOURS h" ;;
stop)
  launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
  rm -f "$PLIST"; echo stopped ;;
status)
  launchctl print "gui/$(id -u)/$LABEL" 2>/dev/null | grep -E "state|pid =" || echo "not running" ;;
*) echo "usage: $0 start <hub> [hours] [name] | stop | status" >&2; exit 2 ;;
esac
