"""Pushes the hub's state into Home Assistant from its event stream."""

from __future__ import annotations

import asyncio
import logging
from typing import Any

from homeassistant.config_entries import ConfigEntry
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import ConfigEntryAuthFailed, HomeAssistantError
from homeassistant.helpers.update_coordinator import DataUpdateCoordinator

from .api import BedussiClient, BedussiError, CommandRefused, InvalidAuth, WrongCertificate
from .const import DOMAIN, RECONNECT_MAX, RECONNECT_MIN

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
            if err.status == 409 and self.mode == "shadow":
                raise HomeAssistantError(
                    f"The hub is in shadow mode (Eight Sleep runs the bed): {err}"
                ) from err
            raise HomeAssistantError(f"The hub refused it: {err}") from err
        except InvalidAuth as err:
            self.config_entry.async_start_reauth(self.hass)
            raise HomeAssistantError("The hub no longer accepts this device") from err
        except BedussiError as err:
            raise HomeAssistantError(f"Bedussi hub unreachable: {err}") from err

    @property
    def mode(self) -> str | None:
        return ((self.data or {}).get("hub") or {}).get("mode")
