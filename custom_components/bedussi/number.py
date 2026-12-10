"""Numbers: side levels, the Base's head and feet, volume, hub light, snooze length."""

from __future__ import annotations

from homeassistant.components.number import NumberEntity, NumberMode, RestoreNumber
from homeassistant.const import PERCENTAGE, EntityCategory, UnitOfTime
from homeassistant.core import HomeAssistant
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .const import DEFAULT_SNOOZE_MINUTES
from .coordinator import BedussiConfigEntry, BedussiCoordinator
from .entity import SIDES, BedussiEntity, dig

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
        value = dig(self.state_data, "limits", "minLevel")
        return value if isinstance(value, (int, float)) else -100

    @property
    def native_max_value(self) -> float:
        value = dig(self.state_data, "limits", "maxLevel")
        return value if isinstance(value, (int, float)) else 100

    @property
    def native_value(self) -> float | None:
        return dig(self.state_data, self.side, "targetLevel")

    async def async_set_native_value(self, value: float) -> None:
        await self.coordinator.async_command(
            {"type": "setLevel", "zone": self.side, "level": round(value)}
        )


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
