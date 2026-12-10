"""The Bedussi integration: the bed, through the hub's local API."""

from __future__ import annotations

from homeassistant.const import CONF_HOST, CONF_PORT, Platform
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import ConfigEntryAuthFailed, ConfigEntryNotReady
from homeassistant.helpers.aiohttp_client import async_get_clientsession

from .api import BedussiClient, BedussiError, InvalidAuth
from .const import CONF_FINGERPRINT, CONF_TOKEN
from .coordinator import BedussiConfigEntry, BedussiCoordinator
from .entity import register_hub_device

PLATFORMS = [
    Platform.BINARY_SENSOR,
    Platform.BUTTON,
    Platform.NUMBER,
    Platform.SELECT,
    Platform.SENSOR,
    Platform.SWITCH,
]


async def async_setup_entry(hass: HomeAssistant, entry: BedussiConfigEntry) -> bool:
    """Connect to the hub and start following its events."""
    client = BedussiClient(
        async_get_clientsession(hass),
        entry.data[CONF_HOST],
        entry.data[CONF_PORT],
        entry.data[CONF_FINGERPRINT],
        entry.data[CONF_TOKEN],
    )
    coordinator = BedussiCoordinator(hass, entry, client)
    try:
        coordinator.data = await client.state()
    except InvalidAuth as err:
        raise ConfigEntryAuthFailed(str(err)) from err
    except BedussiError as err:
        raise ConfigEntryNotReady(f"Bedussi hub unreachable: {err}") from err
    coordinator.connected = True
    entry.runtime_data = coordinator
    register_hub_device(coordinator)

    await hass.config_entries.async_forward_entry_setups(entry, PLATFORMS)
    entry.async_create_background_task(
        hass, coordinator.listen(), f"bedussi events {entry.entry_id}"
    )
    return True


async def async_unload_entry(hass: HomeAssistant, entry: BedussiConfigEntry) -> bool:
    """Stop following the hub. The background task is cancelled with the entry."""
    return await hass.config_entries.async_unload_platforms(entry, PLATFORMS)
