#!/bin/sh
# Run by bedussi-rollback.service when bedussi-hub.service hits its start
# limit (5 starts in 2 minutes) and fails. Brings the hub back:
#
# 1. An update is unconfirmed: the previous binary takes it back (the same
#    rollback as the update guard's, docs/RELEASES.md) and the hub starts
#    again at once, on the binary that worked.
# 2. Otherwise: wait, then start the hub again if it is still failed. It
#    gets another 5 starts; if those fail too this runs again, for as long
#    as it takes. A hub that stays down rings no alarm, so it never gives up.
#
# Shell, not the hub binary: the binary is what is crashing, and there may
# be no previous one. Installed next to the units (tools/hub/_hub.sh).
# Tested by crates/bedussi-hub/tests/recover.rs.
DIR=${BEDUSSI_DIR:-/persistent/bedussi}
PAUSE=${BEDUSSI_RETRY_PAUSE:-60}
UNIT=bedussi-hub.service
pending=$DIR/update/pending.json
previous=$DIR/bin/bedussi-hub.previous

start_hub() {
  systemctl reset-failed "$UNIT"
  exec systemctl start --no-block "$UNIT"
}

if [ -e "$pending" ] && [ -x "$previous" ]; then
  "$previous" guard --dir "$DIR" --now "the new version kept crashing (start limit)" || true
  if [ ! -e "$pending" ]; then
    echo "bedussi-recover: the unconfirmed update was taken back; starting the hub again"
    start_hub
  fi
fi

echo "bedussi-recover: the hub failed 5 starts in a row; trying again in $PAUSE s"
sleep "$PAUSE"
# Someone else may have dealt with it meanwhile: the update guard rolled
# back and restarted, or the unit was started or reset by hand. Then leave it.
if systemctl is-failed --quiet "$UNIT"; then
  echo "bedussi-recover: starting the hub again"
  start_hub
fi
echo "bedussi-recover: the hub is no longer failed; leaving it"
