"""Pushes the hub's state into Home Assistant from its event stream."""

from __future__ import annotations

import asyncio
import logging
import time
from datetime import timedelta
from typing import Any

from homeassistant.config_entries import ConfigEntry
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import ConfigEntryAuthFailed, HomeAssistantError
from homeassistant.helpers.update_coordinator import DataUpdateCoordinator, UpdateFailed

from .api import (
    BedussiClient,
    BedussiError,
    CommandRefused,
    InvalidAuth,
    WrongCertificate,
)
from .const import (
    DEFAULT_SNOOZE_MINUTES,
    DOMAIN,
    METRICS_INTERVAL,
    RECONNECT_MAX,
    RECONNECT_MIN,
    SESSIONS_INTERVAL,
    VITALS_MAX_AGE,
)

_LOGGER = logging.getLogger(__name__)

type BedussiConfigEntry = ConfigEntry[BedussiCoordinator]


class BedussiCoordinator(DataUpdateCoordinator[dict[str, Any]]):
    """Holds the last state the hub sent. No polling: `GET /v1/events` pushes it."""

    config_entry: BedussiConfigEntry

    def __init__(
        self, hass: HomeAssistant, entry: BedussiConfigEntry, client: BedussiClient
    ) -> None:
        super().__init__(hass, _LOGGER, config_entry=entry, name=DOMAIN, update_interval=None)
        self.client = client
        # True while the event stream is open; entities are unavailable otherwise.
        self.connected = False
        # The hub's device registry id, for the other devices' via link.
        self.hub_device_id: str | None = None
        # Polls vitals and sessions; set up next to this one.
        self.metrics: BedussiMetricsCoordinator | None = None
        # How long the snooze button snoozes; the snooze length number sets it.
        self.snooze_minutes = DEFAULT_SNOOZE_MINUTES

    async def _async_update_data(self) -> dict[str, Any]:
        """The first state, before the stream starts."""
        try:
            state = await self.client.state()
        except InvalidAuth as err:
            raise ConfigEntryAuthFailed(str(err)) from err
        except BedussiError as err:
            raise HomeAssistantError(f"Bedussi hub unreachable: {err}") from err
        self.connected = True
        return state

    async def listen(self) -> None:
        """Follow the event stream until the entry unloads, reconnecting with backoff."""
        delay = RECONNECT_MIN
        while True:
            try:
                async for state in self.client.events():
                    if not self.connected:
                        _LOGGER.info("Connected to the Bedussi hub at %s", self.client.host)
                    self.connected = True
                    delay = RECONNECT_MIN
                    self.async_set_updated_data(state)
                reason = "the hub closed the stream"
            except InvalidAuth:
                _LOGGER.warning("The Bedussi hub no longer accepts this device's token")
                self._set_disconnected()
                self.config_entry.async_start_reauth(self.hass)
                return
            except WrongCertificate as err:
                reason = str(err)
            except BedussiError as err:
                reason = str(err)
            if self.connected:
                _LOGGER.warning("Lost the Bedussi hub at %s: %s", self.client.host, reason)
            else:
                _LOGGER.debug("Bedussi hub at %s still unreachable: %s", self.client.host, reason)
            self._set_disconnected()
            await asyncio.sleep(delay)
            delay = min(delay * 2, RECONNECT_MAX)

    def _set_disconnected(self) -> None:
        if self.connected:
            self.connected = False
            self.async_update_listeners()

    async def async_command(self, command: dict[str, Any]) -> None:
        """Send one command; a refusal becomes an error the user sees."""
        try:
            await self.client.command(command)
        except CommandRefused as err:
            # The hub's reason says enough, e.g. shadow mode or a profile conflict.
            raise HomeAssistantError(f"The hub refused it: {err}") from err
        except InvalidAuth as err:
            self.config_entry.async_start_reauth(self.hass)
            raise HomeAssistantError("The hub no longer accepts this device") from err
        except BedussiError as err:
            raise HomeAssistantError(f"Bedussi hub unreachable: {err}") from err


class BedussiMetricsCoordinator(DataUpdateCoordinator[dict[str, Any]]):
    """Polls what the event stream leaves out: live vitals and closed sessions.

    `data` is `{"vitals": {"left": point, "right": point}, "sessions": {...}}`.
    A side's point is its newest 10 s window from the last minute with a
    heart rate, breathing rate or HRV; None when there is none (out of bed).
    Sessions are each side's newest closed session (a one-sleeper `bed`
    session counts for both sides), fetched every few minutes.
    """

    config_entry: BedussiConfigEntry

    def __init__(
        self, hass: HomeAssistant, entry: BedussiConfigEntry, client: BedussiClient
    ) -> None:
        super().__init__(
            hass,
            _LOGGER,
            config_entry=entry,
            name=f"{DOMAIN} metrics",
            update_interval=timedelta(seconds=METRICS_INTERVAL),
        )
        self.client = client
        self._sessions: dict[str, dict[str, Any] | None] = {"left": None, "right": None}
        self._sessions_at = 0.0

    async def _async_update_data(self) -> dict[str, Any]:
        now = time.time()
        now_ms = int(now * 1000)
        try:
            points = await self.client.metrics(now_ms - VITALS_MAX_AGE * 1000, now_ms)
            if now - self._sessions_at >= SESSIONS_INTERVAL:
                self._sessions = newest_sessions(await self.client.sessions())
                self._sessions_at = now
        except InvalidAuth as err:
            raise ConfigEntryAuthFailed(str(err)) from err
        except BedussiError as err:
            raise UpdateFailed(f"Bedussi hub unreachable: {err}") from err
        return {"vitals": newest_vitals(points), "sessions": self._sessions}

    def refresh_sessions_soon(self) -> None:
        """A session just closed: fetch sessions on the next poll."""
        self._sessions_at = 0.0


def newest_vitals(points: list[dict[str, Any]]) -> dict[str, dict[str, Any] | None]:
    vitals: dict[str, dict[str, Any] | None] = {"left": None, "right": None}
    for point in sorted(points, key=lambda p: p.get("startMs") or 0):
        side = point.get("side")
        if side in vitals and any(point.get(k) is not None for k in ("hr", "br", "hrv")):
            vitals[side] = point
    return vitals


def newest_sessions(sessions: list[dict[str, Any]]) -> dict[str, dict[str, Any] | None]:
    newest: dict[str, dict[str, Any] | None] = {"left": None, "right": None}
    for session in sessions:
        who = session.get("who")
        for side in ("left", "right"):
            if who not in (side, "bed"):
                continue
            current = newest[side]
            if current is None or (session.get("outMs") or 0) > (current.get("outMs") or 0):
                newest[side] = session
    return newest
