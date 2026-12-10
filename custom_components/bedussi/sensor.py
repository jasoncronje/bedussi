"""Sensors: levels, running stage, temperatures, presence, vitals, last night, alarms, room, water, mode."""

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
from homeassistant.const import (
    PERCENTAGE,
    EntityCategory,
    UnitOfTemperature,
    UnitOfTime,
)
from homeassistant.core import HomeAssistant, callback
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .coordinator import BedussiConfigEntry, BedussiCoordinator
from .entity import SIDES, BedussiEntity, dig

PARALLEL_UPDATES = 0


@dataclass(frozen=True, kw_only=True)
class BedussiSensorDescription(SensorEntityDescription):
    value: Callable[[dict[str, Any]], Any]
    # Extra attributes, from the same data as `value`.
    attributes: Callable[[dict[str, Any]], dict[str, Any] | None] | None = None
    # Reads the polled vitals and sessions instead of the pushed state.
    metric: bool = False


def _temperature(
    key: str,
    value: Callable[[dict[str, Any]], Any],
    category: EntityCategory | None = None,
) -> BedussiSensorDescription:
    return BedussiSensorDescription(
        key=key,
        translation_key=key,
        device_class=SensorDeviceClass.TEMPERATURE,
        native_unit_of_measurement=UnitOfTemperature.CELSIUS,
        state_class=SensorStateClass.MEASUREMENT,
        suggested_display_precision=1,
        entity_category=category,
        value=value,
    )


BPM = "bpm"
BREATHS = "breaths/min"
MS = UnitOfTime.MILLISECONDS
VITALS = (("heart_rate", "hr", BPM, "mdi:heart-pulse"),
          ("breath_rate", "br", BREATHS, "mdi:lungs"),
          ("hrv", "hrv", MS, "mdi:heart-flash"))


def _vital(side: str, key: str, field: str, unit: str, icon: str) -> BedussiSensorDescription:
    """Live: the side's newest point in the last minute. Unknown out of bed."""
    return BedussiSensorDescription(
        key=key,
        translation_key=key,
        native_unit_of_measurement=unit,
        state_class=SensorStateClass.MEASUREMENT,
        suggested_display_precision=0,
        icon=icon,
        metric=True,
        value=lambda m: dig(m, "vitals", side, field),
        attributes=lambda m: {
            "quality": dig(m, "vitals", side, f"{field}Quality"),
            "measured_at": _timestamp(dig(m, "vitals", side, "startMs")),
            "uncalibrated": True,
        },
    )


def _session_attributes(side: str) -> Callable[[dict[str, Any]], dict[str, Any] | None]:
    def attributes(m: dict[str, Any]) -> dict[str, Any] | None:
        session = dig(m, "sessions", side)
        if not session:
            return None
        return {
            "date": session.get("date"),
            "kind": session.get("kind"),
            "who": session.get("who"),
            "in_bed_at": _timestamp(session.get("inMs")),
            "out_of_bed_at": _timestamp(session.get("outMs")),
        }

    return attributes


def _session_vital(
    side: str, key: str, field: str, unit: str, icon: str
) -> BedussiSensorDescription:
    """Last night's average, with its 10th and 90th percentiles and coverage."""
    session = _session_attributes(side)

    def attributes(m: dict[str, Any]) -> dict[str, Any] | None:
        summary = dig(m, "sessions", side, "summary", field) or {}
        base = session(m)
        if base is None:
            return None
        return {
            **base,
            "low": summary.get("low"),
            "high": summary.get("high"),
            "coverage": summary.get("coverage"),
        }

    return BedussiSensorDescription(
        key=f"last_{key}",
        translation_key=f"last_{key}",
        native_unit_of_measurement=unit,
        suggested_display_precision=0,
        icon=icon,
        metric=True,
        value=lambda m: dig(m, "sessions", side, "summary", field, "avg"),
        attributes=attributes,
    )


def _minutes(ms: Any) -> float | None:
    return round(ms / 60000, 1) if isinstance(ms, (int, float)) else None


def _in_bed_since(side: str) -> Callable[[dict[str, Any]], datetime | None]:
    def value(d: dict[str, Any]) -> datetime | None:
        sessions = dig(d, "presence", "sessions") or {}
        session = sessions.get(side) or sessions.get("bed")
        if not session or not session.get("inBedNow", True):
            return None
        return _timestamp(session.get("inAt"))

    return value


def _presence(side: str) -> Callable[[dict[str, Any]], Any]:
    def value(d: dict[str, Any]) -> str | None:
        state = dig(d, "presence", side, "state")
        return state if state in ("in", "out") else None

    return value


def _timestamp(ms: Any) -> datetime | None:
    if not isinstance(ms, (int, float)):
        return None
    return datetime.fromtimestamp(ms / 1000, tz=UTC)


# `profileStages` values, plus `off` when nothing runs on the side.
STAGES = ["off", "bedtime", "night", "dawn", "alarm", "nap"]


def _stage(i: int) -> Callable[[dict[str, Any]], str | None]:
    def value(d: dict[str, Any]) -> str | None:
        stages = d.get("profileStages")
        if not isinstance(stages, list):
            return None  # a hub from before profileStages
        stage = dig(stages, i, "stage")
        if stage is None:
            return "off"
        return stage if stage in STAGES else None

    return value


def _stage_profile(i: int) -> Callable[[dict[str, Any]], dict[str, Any]]:
    def attributes(d: dict[str, Any]) -> dict[str, Any]:
        return {
            "profile": dig(d, "profileStages", i, "profileName"),
            "profile_id": dig(d, "profileStages", i, "profileId"),
        }

    return attributes


def side_sensors(side: str, i: int) -> list[BedussiSensorDescription]:
    session = _session_attributes(side)
    return [
        BedussiSensorDescription(
            key="stage",
            translation_key="stage",
            device_class=SensorDeviceClass.ENUM,
            options=STAGES,
            icon="mdi:weather-night",
            value=_stage(i),
            attributes=_stage_profile(i),
        ),
        BedussiSensorDescription(
            key="current_level",
            translation_key="current_level",
            state_class=SensorStateClass.MEASUREMENT,
            icon="mdi:thermometer-lines",
            value=lambda d: dig(d, side, "currentLevel"),
        ),
        _temperature("water_temp", lambda d: dig(d, side, "waterC"), EntityCategory.DIAGNOSTIC),
        _temperature("bed_temp", lambda d: dig(d, side, "bedC", "side")),
        BedussiSensorDescription(
            key="presence",
            translation_key="presence",
            device_class=SensorDeviceClass.ENUM,
            options=["in", "out"],
            entity_category=EntityCategory.DIAGNOSTIC,
            icon="mdi:bed",
            value=_presence(side),
        ),
        BedussiSensorDescription(
            key="in_bed_since",
            translation_key="in_bed_since",
            device_class=SensorDeviceClass.TIMESTAMP,
            icon="mdi:bed-clock",
            value=_in_bed_since(side),
        ),
        *(_vital(side, *v) for v in VITALS),
        *(_session_vital(side, *v) for v in VITALS),
        BedussiSensorDescription(
            key="last_time_in_bed",
            translation_key="last_time_in_bed",
            device_class=SensorDeviceClass.DURATION,
            native_unit_of_measurement=UnitOfTime.MINUTES,
            suggested_unit_of_measurement=UnitOfTime.HOURS,
            suggested_display_precision=1,
            icon="mdi:sleep",
            metric=True,
            value=lambda m: _minutes(dig(m, "sessions", side, "inBedMs")),
            attributes=session,
        ),
        BedussiSensorDescription(
            key="last_exits",
            translation_key="last_exits",
            icon="mdi:exit-run",
            metric=True,
            value=lambda m: dig(m, "sessions", side, "exits"),
            attributes=lambda m: (
                None
                if session(m) is None
                else {**session(m), "minutes_out": _minutes(dig(m, "sessions", side, "exitMs"))}
            ),
        ),
        BedussiSensorDescription(
            key="last_in_bed",
            translation_key="last_in_bed",
            device_class=SensorDeviceClass.TIMESTAMP,
            icon="mdi:bed-clock",
            metric=True,
            value=lambda m: _timestamp(dig(m, "sessions", side, "inMs")),
        ),
        BedussiSensorDescription(
            key="last_out_of_bed",
            translation_key="last_out_of_bed",
            device_class=SensorDeviceClass.TIMESTAMP,
            icon="mdi:bed-clock",
            metric=True,
            value=lambda m: _timestamp(dig(m, "sessions", side, "outMs")),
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
        key="last_prime",
        translation_key="last_prime",
        device_class=SensorDeviceClass.TIMESTAMP,
        icon="mdi:water-sync",
        value=lambda d: _timestamp(dig(d, "dailyPrime", "last", "atMs")),
        attributes=lambda d: {
            "outcome": dig(d, "dailyPrime", "last", "outcome"),
            "reason": dig(d, "dailyPrime", "last", "reason"),
        },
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

    def _source(self) -> dict[str, Any]:
        if self.entity_description.metric:
            metrics = self.coordinator.metrics
            return (metrics.data if metrics else None) or {}
        return self.state_data

    async def async_added_to_hass(self) -> None:
        await super().async_added_to_hass()
        metrics = self.coordinator.metrics
        if self.entity_description.metric and metrics is not None:
            self.async_on_remove(metrics.async_add_listener(self._handle_metrics_update))

    @callback
    def _handle_metrics_update(self) -> None:
        self.async_write_ha_state()

    @property
    def available(self) -> bool:
        if not super().available:
            return False
        metrics = self.coordinator.metrics
        return not self.entity_description.metric or bool(metrics and metrics.last_update_success)

    @property
    def native_value(self) -> Any:
        return self.entity_description.value(self._source())

    @property
    def extra_state_attributes(self) -> dict[str, Any] | None:
        attributes = self.entity_description.attributes
        return attributes(self._source()) if attributes else None
