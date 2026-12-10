"""Time: when the daily prime runs."""

from __future__ import annotations

from datetime import time

from homeassistant.components.time import TimeEntity
from homeassistant.core import HomeAssistant
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .coordinator import BedussiConfigEntry, BedussiCoordinator
from .entity import BedussiEntity, dig

PARALLEL_UPDATES = 1

DEFAULT_MINUTES = 840  # 14:00, the hub's default


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BedussiConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    async_add_entities([DailyPrimeTime(entry.runtime_data)])


class DailyPrimeTime(BedussiEntity, TimeEntity):
    """The daily prime's time in the bed's time zone. Changing it keeps on/off."""

    _attr_translation_key = "daily_prime_time"
    _attr_icon = "mdi:water-sync"

    def __init__(self, coordinator: BedussiCoordinator) -> None:
        super().__init__(coordinator, "time", "hub", "daily_prime_time")

    @property
    def native_value(self) -> time | None:
        minutes = dig(self.state_data, "dailyPrime", "time", "minutes")
        if not isinstance(minutes, int):
            return None
        return time(minutes // 60 % 24, minutes % 60)

    async def async_set_value(self, value: time) -> None:
        await self.coordinator.async_command(
            {
                "type": "setDailyPrime",
                "enabled": bool(dig(self.state_data, "dailyPrime", "enabled")),
                "time": {"minutes": value.hour * 60 + value.minute},
            }
        )
