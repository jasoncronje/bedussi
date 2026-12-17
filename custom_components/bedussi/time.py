"""Times: when the daily prime runs, and each alarm's time."""

from __future__ import annotations

import copy
from datetime import time
from typing import Any

from homeassistant.components.time import TimeEntity
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import HomeAssistantError
from homeassistant.helpers.entity import Entity
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .controls import _profile, profile_label, profile_object_id
from .coordinator import BedussiConfigEntry, BedussiCoordinator
from .entity import BedussiEntity, add_dynamic, dig, node_of, slug
from .switch import (
    AlarmSwitch,
    _clock,
    alarm_ids,
    alarm_key,
)

PARALLEL_UPDATES = 1

DEFAULT_MINUTES = 840  # 14:00, the hub's default


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BedussiConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    coordinator = entry.runtime_data
    async_add_entities([DailyPrimeTime(coordinator)])

    def make(key: str) -> list[Entity]:
        profile_id, alarm_id = key.split("/", 1)
        name = profile_object_id(coordinator.data or {}, profile_id)
        return [AlarmTime(coordinator, profile_id, alarm_id, name)]

    def unique_ids(key: str) -> list[tuple[str, str]]:
        profile_id, alarm_id = key.split("/", 1)
        return [("time", f"{node_of(coordinator)}_{alarm_key(profile_id, alarm_id)}_time")]

    add_dynamic(coordinator, entry, async_add_entities, alarm_ids, make, unique_ids)


def _minutes(minutes: Any) -> time | None:
    if not isinstance(minutes, int):
        return None
    return time(minutes // 60 % 24, minutes % 60)


class DailyPrimeTime(BedussiEntity, TimeEntity):
    """The daily prime's time in the bed's time zone. Changing it keeps on/off."""

    _attr_translation_key = "daily_prime_time"
    _attr_icon = "mdi:water-sync"

    def __init__(self, coordinator: BedussiCoordinator) -> None:
        super().__init__(coordinator, "time", "hub", "daily_prime_time")

    @property
    def native_value(self) -> time | None:
        return _minutes(dig(self.state_data, "dailyPrime", "time", "minutes"))

    async def async_set_value(self, value: time) -> None:
        await self.coordinator.async_command(
            {
                "type": "setDailyPrime",
                "enabled": bool(dig(self.state_data, "dailyPrime", "enabled")),
                "time": {"minutes": value.hour * 60 + value.minute},
            }
        )


class AlarmTime(BedussiEntity, TimeEntity):
    """One alarm's time in the bed's time zone. Changing it moves that alarm (same
    id, same entities) and saves the whole profile; on/off and days stay."""

    _attr_icon = "mdi:alarm"

    def __init__(
        self, coordinator: BedussiCoordinator, profile_id: str, alarm_id: str, profile_object: str
    ) -> None:
        alarm = AlarmSwitch._find(coordinator.data or {}, profile_id, alarm_id) or {}
        clock = (_clock(alarm) or "").replace(":", "")
        object_id = f"{profile_object}_alarm_{clock or slug(alarm_id)[:8]}_time"
        super().__init__(
            coordinator, "time", "profiles", f"{alarm_key(profile_id, alarm_id)}_time", object_id
        )
        # A new alarm has no UUID-named entity to move.
        self.legacy_entity_id = None
        self.profile_id = profile_id
        self.alarm_id = alarm_id

    def _alarm(self) -> dict[str, Any] | None:
        return AlarmSwitch._find(self.state_data, self.profile_id, self.alarm_id)

    @property
    def name(self) -> str:
        """`<profile> alarm 07:00 time`, like the alarm's switch."""
        who = profile_label(self.state_data, self.profile_id)
        return f"{who} alarm {_clock(self._alarm() or {}) or ''} time".replace("  ", " ")

    @property
    def available(self) -> bool:
        return super().available and self._alarm() is not None

    @property
    def native_value(self) -> time | None:
        return _minutes(dig(self._alarm(), "time", "minutes"))

    async def async_set_value(self, value: time) -> None:
        profile = _profile(self.state_data, self.profile_id)
        if profile is None or self._alarm() is None:
            raise HomeAssistantError("That alarm is gone")
        profile = copy.deepcopy(profile)
        for alarm in profile.get("alarms") or []:
            if alarm.get("id") == self.alarm_id:
                alarm["time"] = {"minutes": value.hour * 60 + value.minute}
        await self.coordinator.async_command({"type": "saveProfile", "profile": profile})
