"""Sensors: levels, temperatures, presence, next alarm, room, water, mode."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from datetime import UTC, datetime
from typing import Any

from homeassistant.components.sensor import (
    SensorDeviceClass,
    SensorEntity,
    SensorEntityDescription,
    SensorStateClass,
)
from homeassistant.const import PERCENTAGE, EntityCategory, UnitOfTemperature
from homeassistant.core import HomeAssistant
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .coordinator import BedussiConfigEntry, BedussiCoordinator
from .entity import SIDES, BedussiEntity, dig

PARALLEL_UPDATES = 0


@dataclass(frozen=True, kw_only=True)
class BedussiSensorDescription(SensorEntityDescription):
    value: Callable[[dict[str, Any]], Any]


def _temperature(key: str, value: Callable[[dict[str, Any]], Any]) -> BedussiSensorDescription:
    return BedussiSensorDescription(
        key=key,
        translation_key=key,
        device_class=SensorDeviceClass.TEMPERATURE,
        native_unit_of_measurement=UnitOfTemperature.CELSIUS,
        state_class=SensorStateClass.MEASUREMENT,
        suggested_display_precision=1,
        value=value,
    )


def _presence(side: str) -> Callable[[dict[str, Any]], Any]:
    def value(d: dict[str, Any]) -> str | None:
        state = dig(d, "presence", side, "state")
        return state if state in ("in", "out") else None

    return value


def _timestamp(ms: Any) -> datetime | None:
    if not isinstance(ms, (int, float)):
        return None
    return datetime.fromtimestamp(ms / 1000, tz=UTC)


def side_sensors(side: str, i: int) -> list[BedussiSensorDescription]:
    return [
        BedussiSensorDescription(
            key="current_level",
            translation_key="current_level",
            state_class=SensorStateClass.MEASUREMENT,
            icon="mdi:thermometer-lines",
            value=lambda d: dig(d, side, "currentLevel"),
        ),
        _temperature("water_temp", lambda d: dig(d, side, "waterC")),
        _temperature("bed_temp", lambda d: dig(d, side, "bedC", "side")),
        BedussiSensorDescription(
            key="presence",
            translation_key="presence",
            device_class=SensorDeviceClass.ENUM,
            options=["in", "out"],
            icon="mdi:bed",
            value=_presence(side),
        ),
        BedussiSensorDescription(
            key="next_alarm",
            translation_key="next_alarm",
            device_class=SensorDeviceClass.TIMESTAMP,
            icon="mdi:alarm",
            value=lambda d: _timestamp(dig(d, "nextAlarmsMs", i)),
        ),
    ]


def _water_level(d: dict[str, Any]) -> float | None:
    level = dig(d, "water", "level")
    return round(level * 100) if isinstance(level, (int, float)) else None


HUB_SENSORS = [
    _temperature("room_temp", lambda d: dig(d, "room", "ambientC")),
    BedussiSensorDescription(
        key="room_humidity",
        translation_key="room_humidity",
        device_class=SensorDeviceClass.HUMIDITY,
        native_unit_of_measurement=PERCENTAGE,
        state_class=SensorStateClass.MEASUREMENT,
        suggested_display_precision=0,
        value=lambda d: dig(d, "room", "humidityPct"),
    ),
    BedussiSensorDescription(
        key="water_level",
        translation_key="water_level",
        native_unit_of_measurement=PERCENTAGE,
        state_class=SensorStateClass.MEASUREMENT,
        icon="mdi:water-percent",
        value=_water_level,
    ),
    BedussiSensorDescription(
        key="mode",
        translation_key="mode",
        device_class=SensorDeviceClass.ENUM,
        options=["control", "shadow"],
        entity_category=EntityCategory.DIAGNOSTIC,
        icon="mdi:cog",
        value=lambda d: dig(d, "hub", "mode"),
    ),
]


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BedussiConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    coordinator = entry.runtime_data
    entities: list[BedussiSensor] = [
        BedussiSensor(coordinator, "hub", d.key, d) for d in HUB_SENSORS
    ]
    for i, side in enumerate(SIDES):
        entities += [
            BedussiSensor(coordinator, side, f"{side}_{d.key}", d) for d in side_sensors(side, i)
        ]
    async_add_entities(entities)


class BedussiSensor(BedussiEntity, SensorEntity):
    entity_description: BedussiSensorDescription

    def __init__(
        self,
        coordinator: BedussiCoordinator,
        device: str,
        key: str,
        description: BedussiSensorDescription,
    ) -> None:
        super().__init__(coordinator, "sensor", device, key)
        self.entity_description = description

    @property
    def native_value(self) -> Any:
        return self.entity_description.value(self.state_data)
