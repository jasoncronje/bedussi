"""Binary sensors: occupancy, alarms ringing, water, priming, the Base, links, the clock."""

from __future__ import annotations

import time
from collections.abc import Callable
from dataclasses import dataclass
from typing import Any

from homeassistant.components.binary_sensor import (
    BinarySensorDeviceClass,
    BinarySensorEntity,
    BinarySensorEntityDescription,
)
from homeassistant.const import EntityCategory
from homeassistant.core import HomeAssistant
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .coordinator import BedussiConfigEntry, BedussiCoordinator
from .entity import SIDES, BedussiEntity, dig

PARALLEL_UPDATES = 0


@dataclass(frozen=True, kw_only=True)
class BedussiBinaryDescription(BinarySensorEntityDescription):
    value: Callable[[dict[str, Any]], bool | None]
    attributes: Callable[[dict[str, Any]], dict[str, Any]] | None = None


def _occupied(side: str) -> Callable[[dict[str, Any]], bool | None]:
    def value(d: dict[str, Any]) -> bool | None:
        return {"in": True, "out": False}.get(dig(d, "presence", side, "state"))

    return value


def _ringing(i: int) -> Callable[[dict[str, Any]], bool | None]:
    def value(d: dict[str, Any]) -> bool | None:
        until = dig(d, "alarmRingingUntilMs", i)
        return isinstance(until, (int, float)) and time.time() * 1000 < until

    return value


def _negate(v: Any) -> bool | None:
    return None if v is None else not v


def side_binary(side: str, i: int) -> list[BedussiBinaryDescription]:
    return [
        BedussiBinaryDescription(
            key="occupancy",
            translation_key="occupancy",
            device_class=BinarySensorDeviceClass.OCCUPANCY,
            value=_occupied(side),
        ),
        BedussiBinaryDescription(
            key="calibration_stale",
            translation_key="calibration_stale",
            device_class=BinarySensorDeviceClass.PROBLEM,
            entity_category=EntityCategory.DIAGNOSTIC,
            value=lambda d: bool(dig(d, "presence", side, "calibration", "stale")),
        ),
        BedussiBinaryDescription(
            key="alarm_ringing",
            translation_key="alarm_ringing",
            icon="mdi:alarm-bell",
            value=_ringing(i),
        ),
    ]


HUB_BINARY = [
    BedussiBinaryDescription(
        key="water_empty",
        translation_key="water_empty",
        device_class=BinarySensorDeviceClass.PROBLEM,
        value=lambda d: _negate(dig(d, "water", "hasWater")),
    ),
    BedussiBinaryDescription(
        key="needs_priming",
        translation_key="needs_priming",
        device_class=BinarySensorDeviceClass.PROBLEM,
        value=lambda d: dig(d, "water", "needsPriming"),
    ),
    BedussiBinaryDescription(
        key="priming",
        translation_key="priming",
        device_class=BinarySensorDeviceClass.RUNNING,
        value=lambda d: dig(d, "water", "isPriming"),
    ),
    BedussiBinaryDescription(
        key="pod_connected",
        translation_key="pod_connected",
        device_class=BinarySensorDeviceClass.CONNECTIVITY,
        entity_category=EntityCategory.DIAGNOSTIC,
        value=lambda d: dig(d, "frank", "up"),
    ),
    BedussiBinaryDescription(
        key="clock_untrusted",
        translation_key="clock_untrusted",
        device_class=BinarySensorDeviceClass.PROBLEM,
        entity_category=EntityCategory.DIAGNOSTIC,
        value=lambda d: _negate(dig(d, "clock", "trusted")),
        attributes=lambda d: {"reason": dig(d, "clock", "reason")},
    ),
]

SPEAKER_BINARY = [
    BedussiBinaryDescription(
        key="speaker_connected",
        translation_key="speaker_connected",
        device_class=BinarySensorDeviceClass.CONNECTIVITY,
        entity_category=EntityCategory.DIAGNOSTIC,
        value=lambda d: dig(d, "speaker", "connected"),
    ),
]

BASE_BINARY = [
    BedussiBinaryDescription(
        key="base_moving",
        translation_key="base_moving",
        device_class=BinarySensorDeviceClass.MOVING,
        value=lambda d: dig(d, "base", "isMoving"),
    ),
    BedussiBinaryDescription(
        key="base_connected",
        translation_key="base_connected",
        device_class=BinarySensorDeviceClass.CONNECTIVITY,
        entity_category=EntityCategory.DIAGNOSTIC,
        value=lambda d: dig(d, "base", "connected"),
    ),
]


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BedussiConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    coordinator = entry.runtime_data
    entities = [BedussiBinarySensor(coordinator, "hub", d.key, d) for d in HUB_BINARY]
    entities += [BedussiBinarySensor(coordinator, "base", d.key, d) for d in BASE_BINARY]
    entities += [BedussiBinarySensor(coordinator, "speaker", d.key, d) for d in SPEAKER_BINARY]
    for i, side in enumerate(SIDES):
        entities += [
            BedussiBinarySensor(coordinator, side, f"{side}_{d.key}", d)
            for d in side_binary(side, i)
        ]
    async_add_entities(entities)


class BedussiBinarySensor(BedussiEntity, BinarySensorEntity):
    entity_description: BedussiBinaryDescription

    def __init__(
        self,
        coordinator: BedussiCoordinator,
        device: str,
        key: str,
        description: BedussiBinaryDescription,
    ) -> None:
        super().__init__(coordinator, "binary_sensor", device, key)
        self.entity_description = description

    @property
    def is_on(self) -> bool | None:
        value = self.entity_description.value(self.state_data)
        return None if value is None else bool(value)

    @property
    def extra_state_attributes(self) -> dict[str, Any] | None:
        attributes = self.entity_description.attributes
        return attributes(self.state_data) if attributes else None
