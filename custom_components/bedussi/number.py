"""Numbers: side levels, each profile's stage levels, the Base's head and feet, volume,
hub light, snooze length."""

from __future__ import annotations

import copy
from typing import Any

from homeassistant.components.number import NumberEntity, NumberMode, RestoreNumber
from homeassistant.const import PERCENTAGE, EntityCategory, UnitOfTime
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import HomeAssistantError
from homeassistant.helpers.entity import Entity
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .const import DEFAULT_SNOOZE_MINUTES
from .coordinator import BedussiConfigEntry, BedussiCoordinator
from .entity import SIDES, BedussiEntity, add_dynamic, dig, node_of, slug
from .switch import _profile, profile_label, profile_object_id

PARALLEL_UPDATES = 1

# The Base's limits in the Eight Sleep app's units, when the state has none.
MAX_HEAD = 45.0
MAX_FEET = 20.0


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BedussiConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    coordinator = entry.runtime_data
    async_add_entities(
        [
            *(LevelNumber(coordinator, side) for side in SIDES),
            BaseNumber(coordinator, "head"),
            BaseNumber(coordinator, "feet"),
            VolumeNumber(coordinator),
            LightNumber(coordinator),
            SnoozeNumber(coordinator),
        ]
    )

    def ids(data: dict[str, Any]) -> list[str]:
        return [p["id"] for p in data.get("profiles") or [] if isinstance(p.get("id"), str)]

    def make(profile_id: str) -> list[Entity]:
        name = profile_object_id(coordinator.data or {}, profile_id)
        return [StageLevelNumber(coordinator, profile_id, stage, name) for stage in STAGES]

    def unique_ids(profile_id: str) -> list[tuple[str, str]]:
        node = node_of(coordinator)
        return [("number", f"{node}_{stage_key(profile_id, stage)}") for stage in STAGES]

    add_dynamic(coordinator, entry, async_add_entities, ids, make, unique_ids)


# A profile's night stages and their level fields in BedussiKit's `NightPlan`.
STAGES = {"bedtime": "bedtimeLevel", "night": "nightLevel", "dawn": "dawnLevel"}


def stage_key(profile_id: str, stage: str) -> str:
    return f"profile_{slug(profile_id)}_{stage}_level"


class LevelNumber(BedussiEntity, NumberEntity):
    """The side's set point, −100..100 (−10..+10 in the app)."""

    _attr_translation_key = "level"
    _attr_icon = "mdi:thermometer"
    _attr_native_step = 1
    _attr_mode = NumberMode.SLIDER

    def __init__(self, coordinator: BedussiCoordinator, side: str) -> None:
        super().__init__(coordinator, "number", side, f"{side}_level")
        self.side = side

    @property
    def native_min_value(self) -> float:
        return _limit(self, "minLevel", -100)

    @property
    def native_max_value(self) -> float:
        return _limit(self, "maxLevel", 100)

    @property
    def native_value(self) -> float | None:
        return dig(self.state_data, self.side, "targetLevel")

    async def async_set_native_value(self, value: float) -> None:
        await self.coordinator.async_command(
            {"type": "setLevel", "zone": self.side, "level": round(value)}
        )


def _limit(entity: BedussiEntity, key: str, default: float) -> float:
    value = dig(entity.state_data, "limits", key)
    return value if isinstance(value, (int, float)) else default


class StageLevelNumber(BedussiEntity, NumberEntity):
    """A profile's bedtime, night or dawn level, −100..100. Changing it saves the
    whole profile, so the hub's checks apply and the app shows it at once."""

    _attr_icon = "mdi:thermometer-lines"
    _attr_native_step = 1
    _attr_mode = NumberMode.SLIDER

    def __init__(
        self, coordinator: BedussiCoordinator, profile_id: str, stage: str, profile_object: str
    ) -> None:
        super().__init__(
            coordinator,
            "number",
            "profiles",
            stage_key(profile_id, stage),
            f"{profile_object}_{stage}_level",
        )
        # New entities: no UUID-named ones to move.
        self.legacy_entity_id = None
        self.profile_id = profile_id
        self.stage = stage
        self.field = STAGES[stage]

    def _profile(self) -> dict[str, Any] | None:
        return _profile(self.state_data, self.profile_id)

    @property
    def name(self) -> str:
        """`<profile> bedtime level`, following renames."""
        return f"{profile_label(self.state_data, self.profile_id)} {self.stage} level"

    @property
    def available(self) -> bool:
        return super().available and self._profile() is not None

    @property
    def native_min_value(self) -> float:
        return _limit(self, "minLevel", -100)

    @property
    def native_max_value(self) -> float:
        return _limit(self, "maxLevel", 100)

    @property
    def native_value(self) -> float | None:
        value = dig(self._profile(), "night", self.field)
        return value if isinstance(value, (int, float)) else None

    async def async_set_native_value(self, value: float) -> None:
        profile = self._profile()
        if profile is None:
            raise HomeAssistantError("That profile is gone")
        profile = copy.deepcopy(profile)
        night = profile.get("night")
        if not isinstance(night, dict):
            raise HomeAssistantError("That profile has no night plan yet")
        night[self.field] = round(value)
        await self.coordinator.async_command({"type": "saveProfile", "profile": profile})


class BaseNumber(BedussiEntity, NumberEntity):
    """Head or feet, in the Eight Sleep app's units. Moving one keeps the other."""

    _attr_icon = "mdi:angle-acute"
    _attr_native_step = 1
    _attr_native_min_value = 0
    _attr_mode = NumberMode.SLIDER

    def __init__(self, coordinator: BedussiCoordinator, part: str) -> None:
        super().__init__(coordinator, "number", "base", f"base_{part}")
        self.part = part
        self._attr_translation_key = f"base_{part}"

    def _position(self, part: str) -> float | None:
        base = dig(self.state_data, "base") or {}
        target = base.get(f"target{part.title()}")
        return target if target is not None else base.get(part)

    @property
    def native_max_value(self) -> float:
        key = "maxHead" if self.part == "head" else "maxFeet"
        value = dig(self.state_data, "base", key)
        if isinstance(value, (int, float)) and value > 0:
            return value
        return MAX_HEAD if self.part == "head" else MAX_FEET

    @property
    def native_value(self) -> float | None:
        return self._position(self.part)

    async def async_set_native_value(self, value: float) -> None:
        other = "feet" if self.part == "head" else "head"
        await self.coordinator.async_command(
            {"type": "moveBase", self.part: value, other: self._position(other) or 0.0}
        )


class VolumeNumber(BedussiEntity, NumberEntity):
    """The speaker's volume, 0..100."""

    _attr_translation_key = "speaker_volume"
    _attr_icon = "mdi:volume-high"
    _attr_native_min_value = 0
    _attr_native_max_value = 100
    _attr_native_step = 1
    _attr_mode = NumberMode.SLIDER

    def __init__(self, coordinator: BedussiCoordinator) -> None:
        super().__init__(coordinator, "number", "speaker", "speaker_volume")

    @property
    def native_value(self) -> float | None:
        return dig(self.state_data, "speaker", "volume")

    async def async_set_native_value(self, value: float) -> None:
        await self.coordinator.async_command({"type": "setVolume", "volume": round(value)})


class LightNumber(BedussiEntity, NumberEntity):
    """The hub's light, 0..100. The hub keeps it across reboots."""

    _attr_translation_key = "hub_light"
    _attr_icon = "mdi:led-on"
    _attr_native_min_value = 0
    _attr_native_max_value = 100
    _attr_native_step = 1
    _attr_native_unit_of_measurement = PERCENTAGE
    _attr_mode = NumberMode.SLIDER
    _attr_entity_category = EntityCategory.CONFIG

    def __init__(self, coordinator: BedussiCoordinator) -> None:
        super().__init__(coordinator, "number", "hub", "hub_light")

    @property
    def native_value(self) -> float | None:
        return dig(self.state_data, "frank", "ledBrightness")

    async def async_set_native_value(self, value: float) -> None:
        await self.coordinator.async_command({"type": "setLedBrightness", "level": round(value)})


class SnoozeNumber(BedussiEntity, RestoreNumber):
    """How long the snooze button snoozes, 1..30 minutes. Kept in Home Assistant."""

    _attr_translation_key = "snooze_minutes"
    _attr_icon = "mdi:alarm-snooze"
    _attr_native_min_value = 1
    _attr_native_max_value = 30
    _attr_native_step = 1
    _attr_native_unit_of_measurement = UnitOfTime.MINUTES
    _attr_mode = NumberMode.BOX
    _attr_entity_category = EntityCategory.CONFIG

    def __init__(self, coordinator: BedussiCoordinator) -> None:
        super().__init__(coordinator, "number", "hub", "snooze_minutes")

    async def async_added_to_hass(self) -> None:
        await super().async_added_to_hass()
        last = await self.async_get_last_number_data()
        if last and isinstance(last.native_value, (int, float)):
            self.coordinator.snooze_minutes = int(last.native_value)

    @property
    def native_value(self) -> float:
        return self.coordinator.snooze_minutes

    async def async_set_native_value(self, value: float) -> None:
        self.coordinator.snooze_minutes = max(1, min(30, round(value))) or DEFAULT_SNOOZE_MINUTES
        self.async_write_ha_state()
