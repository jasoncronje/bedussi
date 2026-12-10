"""Constants for the Bedussi integration."""

from __future__ import annotations

DOMAIN = "bedussi"

DEFAULT_PORT = 8790

CONF_FINGERPRINT = "fingerprint"
CONF_TOKEN = "token"
CONF_DEVICE_ID = "device_id"
CONF_CODE = "code"

# What the hub lists this integration as under paired devices.
DEVICE_NAME = "Home Assistant"

# The hub sends a keepalive every 15 s; a read that waits longer than this
# means the link is dead.
SSE_READ_TIMEOUT = 45
# Reconnect delays, doubling from the first to the last.
RECONNECT_MIN = 1
RECONNECT_MAX = 60

# Live vitals: polled this often (seconds); a point older than VITALS_MAX_AGE
# seconds is stale. Closed sessions: fetched every SESSIONS_INTERVAL seconds.
METRICS_INTERVAL = 30
VITALS_MAX_AGE = 60
SESSIONS_INTERVAL = 300

# Hub releases (docs/RELEASES.md), checked every UPDATE_INTERVAL seconds.
RELEASES_REPO = "jasoncronje/bedussi"
UPDATE_INTERVAL = 6 * 3600

# The snooze button's length until the snooze length number changes it.
DEFAULT_SNOOZE_MINUTES = 9
