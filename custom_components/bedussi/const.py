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
