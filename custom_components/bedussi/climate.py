"""A thermostat per side: on/off and a target, over the hub's levels.

The bed works in levels from -100 to 100. Degrees here use the app's nominal
mapping (BedussiKit `Temperature`, after free-sleep): °F = 82.5 + level × 0.275,
so 55 to 110 °F. It is not a measured temperature.
"""

from __future__ import annotations

from typing import Any

from homeassistant.components.climate import (
    ClimateEntity,
    ClimateEntityFeature,
    HVACAction,
    HVACMode,
)
from homeassistant.const import ATTR_TEMPERATURE, UnitOfTemperature
from homeassistant.core import HomeAssistant
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .coordinator import BedussiConfigEntry, BedussiCoordinator
from .entity import SIDES, BedussiEntity, dig

PARALLEL_UPDATES = 1

# Home Assistant 2026.11 names the temperatures `native_*`; older ones don't.
_NATIVE = hasattr(ClimateEntity, "native_target_temperature")


def level_to_fahrenheit(level: float) -> float:
    return round(82.5 + level / 100 * 27.5, 1)


def fahrenheit_to_level(fahrenheit: float) -> int:
    return round((fahrenheit - 82.5) / 27.5 * 100)


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BedussiConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    async_add_entities(SideClimate(entry.runtime_data, side) for side in SIDES)


class SideClimate(BedussiEntity, ClimateEntity):
    """`heat_cool` while the side runs, `off` otherwise. The level is an attribute."""

    _attr_name = None  # the side's device name
    _attr_hvac_modes = [HVACMode.HEAT_COOL, HVACMode.OFF]
    _attr_supported_features = (
        ClimateEntityFeature.TARGET_TEMPERATURE
        | ClimateEntityFeature.TURN_ON
        | ClimateEntityFeature.TURN_OFF
    )
    if _NATIVE:
        _attr_native_temperature_unit = UnitOfTemperature.FAHRENHEIT
    else:
        _attr_temperature_unit = UnitOfTemperature.FAHRENHEIT
    _attr_target_temperature_step = 0.5
    _attr_precision = 0.1

    def __init__(self, coordinator: BedussiCoordinator, side: str) -> None:
        super().__init__(coordinator, "climate", side, side)
        self.side = side

    def _level(self, key: str) -> float | None:
        value = dig(self.state_data, self.side, key)
        return value if isinstance(value, (int, float)) else None

    def _limit(self, key: str, default: int) -> float:
        value = dig(self.state_data, "limits", key)
        return value if isinstance(value, (int, float)) else default

    @property
    def min_temp(self) -> float:
        return level_to_fahrenheit(self._limit("minLevel", -100))

    @property
    def max_temp(self) -> float:
        return level_to_fahrenheit(self._limit("maxLevel", 100))

    @property
    def hvac_mode(self) -> HVACMode | None:
        on = dig(self.state_data, self.side, "isOn")
        if on is None:
            return None
        return HVACMode.HEAT_COOL if on else HVACMode.OFF

    @property
    def hvac_action(self) -> HVACAction | None:
        if self.hvac_mode is None:
            return None
        if self.hvac_mode == HVACMode.OFF:
            return HVACAction.OFF
        target, current = self._level("targetLevel"), self._level("currentLevel")
        if target is None or current is None:
            return None
        if target > current:
            return HVACAction.HEATING
        if target < current:
            return HVACAction.COOLING
        return HVACAction.IDLE

    def _target(self) -> float | None:
        level = self._level("targetLevel")
        return None if level is None else level_to_fahrenheit(level)

    def _current(self) -> float | None:
        level = self._level("currentLevel")
        return None if level is None else level_to_fahrenheit(level)

    if _NATIVE:
        native_target_temperature = property(_target)
        native_current_temperature = property(_current)
    else:
        target_temperature = property(_target)
        current_temperature = property(_current)

    @property
    def extra_state_attributes(self) -> dict[str, Any]:
        return {
            "target_level": self._level("targetLevel"),
            "current_level": self._level("currentLevel"),
            "seconds_remaining": dig(self.state_data, self.side, "secondsRemaining"),
        }

    async def async_set_temperature(self, **kwargs: Any) -> None:
        if (mode := kwargs.get("hvac_mode")) is not None:
            await self.async_set_hvac_mode(mode)
        if (temperature := kwargs.get(ATTR_TEMPERATURE)) is None:
            return
        level = fahrenheit_to_level(temperature)
        level = max(self._limit("minLevel", -100), min(self._limit("maxLevel", 100), level))
        await self.coordinator.async_command(
            {"type": "setLevel", "zone": self.side, "level": int(level)}
        )

    async def async_set_hvac_mode(self, hvac_mode: HVACMode) -> None:
        await self.coordinator.async_command(
            {"type": "setPower", "zone": self.side, "isOn": hvac_mode != HVACMode.OFF}
        )

    async def async_turn_on(self) -> None:
        await self.async_set_hvac_mode(HVACMode.HEAT_COOL)

    async def async_turn_off(self) -> None:
        await self.async_set_hvac_mode(HVACMode.OFF)
