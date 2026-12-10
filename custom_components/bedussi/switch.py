"""Switches: each side's power, and each profile's paused and away."""

from __future__ import annotations

import copy
from typing import Any

from homeassistant.components.switch import SwitchEntity
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import HomeAssistantError
from homeassistant.helpers.entity import Entity
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .coordinator import BedussiConfigEntry, BedussiCoordinator
from .entity import SIDES, BedussiEntity, add_dynamic, dig, node_of, slug

PARALLEL_UPDATES = 1

FLAGS = ("paused", "away")


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BedussiConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    coordinator = entry.runtime_data
    async_add_entities([PowerSwitch(coordinator, side) for side in SIDES])

    def ids(data: dict[str, Any]) -> list[str]:
        return [p["id"] for p in data.get("profiles") or [] if isinstance(p.get("id"), str)]

    def make(profile_id: str) -> list[Entity]:
        return [ProfileSwitch(coordinator, profile_id, flag) for flag in FLAGS]

    def unique_ids(profile_id: str) -> list[tuple[str, str]]:
        node = node_of(coordinator)
        return [("switch", f"{node}_profile_{slug(profile_id)}_{f}") for f in FLAGS]

    add_dynamic(coordinator, entry, async_add_entities, ids, make, unique_ids)


class PowerSwitch(BedussiEntity, SwitchEntity):
    """Heating or cooling on or off for one side."""

    _attr_translation_key = "power"
    _attr_icon = "mdi:power"

    def __init__(self, coordinator: BedussiCoordinator, side: str) -> None:
        super().__init__(coordinator, "switch", side, f"{side}_power")
        self.side = side

    @property
    def is_on(self) -> bool | None:
        return dig(self.state_data, self.side, "isOn")

    async def async_turn_on(self, **kwargs: Any) -> None:
        await self.coordinator.async_command({"type": "setPower", "zone": self.side, "isOn": True})

    async def async_turn_off(self, **kwargs: Any) -> None:
        await self.coordinator.async_command({"type": "setPower", "zone": self.side, "isOn": False})


class ProfileSwitch(BedussiEntity, SwitchEntity):
    """A profile's paused or away flag. Changing it saves the whole profile."""

    def __init__(self, coordinator: BedussiCoordinator, profile_id: str, flag: str) -> None:
        super().__init__(coordinator, "switch", "profiles", f"profile_{slug(profile_id)}_{flag}")
        self.profile_id = profile_id
        self.field = "isPaused" if flag == "paused" else "isAway"
        self.flag = flag
        self._attr_icon = "mdi:pause-circle-outline" if flag == "paused" else "mdi:airplane"

    def _profile(self) -> dict[str, Any] | None:
        for p in self.state_data.get("profiles") or []:
            if p.get("id") == self.profile_id:
                return p
        return None

    @property
    def name(self) -> str:
        """Follows the profile's name, so a rename shows at once."""
        profile = self._profile() or {}
        return f"{str(profile.get('name') or self.profile_id).strip()} {self.flag}"

    @property
    def available(self) -> bool:
        return super().available and self._profile() is not None

    @property
    def is_on(self) -> bool | None:
        profile = self._profile()
        return None if profile is None else bool(profile.get(self.field))

    async def _set(self, on: bool) -> None:
        profile = self._profile()
        if profile is None:
            raise HomeAssistantError("That profile is gone")
        profile = copy.deepcopy(profile)
        profile[self.field] = on
        await self.coordinator.async_command({"type": "saveProfile", "profile": profile})

    async def async_turn_on(self, **kwargs: Any) -> None:
        await self._set(True)

    async def async_turn_off(self, **kwargs: Any) -> None:
        await self._set(False)
