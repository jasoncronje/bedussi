"""Switches: each side's power, the daily prime, each profile's paused and away, each alarm."""

from __future__ import annotations

import copy
import time
from datetime import UTC, datetime
from typing import Any

from homeassistant.components.switch import SwitchEntity
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import HomeAssistantError
from homeassistant.helpers.entity import Entity
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .coordinator import BedussiConfigEntry, BedussiCoordinator
from .entity import SIDES, BedussiEntity, add_dynamic, dig, name_slug, node_of, slug

PARALLEL_UPDATES = 1

FLAGS = ("paused", "away")


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BedussiConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    coordinator = entry.runtime_data
    async_add_entities(
        [*(PowerSwitch(coordinator, side) for side in SIDES), DailyPrimeSwitch(coordinator)]
    )

    def ids(data: dict[str, Any]) -> list[str]:
        return [p["id"] for p in data.get("profiles") or [] if isinstance(p.get("id"), str)]

    def make(profile_id: str) -> list[Entity]:
        name = profile_object_id(coordinator.data or {}, profile_id)
        return [ProfileSwitch(coordinator, profile_id, flag, name) for flag in FLAGS]

    def unique_ids(profile_id: str) -> list[tuple[str, str]]:
        node = node_of(coordinator)
        return [("switch", f"{node}_profile_{slug(profile_id)}_{f}") for f in FLAGS]

    add_dynamic(coordinator, entry, async_add_entities, ids, make, unique_ids)

    def make_alarm(key: str) -> list[Entity]:
        profile_id, alarm_id = key.split("/", 1)
        name = profile_object_id(coordinator.data or {}, profile_id)
        return [AlarmSwitch(coordinator, profile_id, alarm_id, name)]

    def alarm_unique_ids(key: str) -> list[tuple[str, str]]:
        profile_id, alarm_id = key.split("/", 1)
        return [("switch", f"{node_of(coordinator)}_{alarm_key(profile_id, alarm_id)}")]

    add_dynamic(coordinator, entry, async_add_entities, alarm_ids, make_alarm, alarm_unique_ids)


def alarm_ids(data: dict[str, Any]) -> list[str]:
    """`<profile id>/<alarm id>` for every alarm of every profile."""
    return [
        f"{p['id']}/{a['id']}"
        for p in data.get("profiles") or []
        if isinstance(p.get("id"), str)
        for a in p.get("alarms") or []
        if isinstance(a, dict) and isinstance(a.get("id"), str)
    ]


def profile_object_id(data: dict[str, Any], profile_id: str) -> str:
    """`profile_<name>`, with the zone added when two profiles share a name."""
    profiles = [p for p in data.get("profiles") or [] if isinstance(p, dict)]
    me = next((p for p in profiles if p.get("id") == profile_id), {})
    name = name_slug(me.get("name"), profile_id)
    twins = [p for p in profiles if name_slug(p.get("name"), str(p.get("id"))) == name]
    if len(twins) > 1:
        name = f"{name}_{name_slug(me.get('zone'), '')}".rstrip("_")
        same_zone = [p for p in twins if p.get("zone") == me.get("zone")]
        if len(same_zone) > 1:
            name = f"{name}_{slug(profile_id)[:8]}"
    return f"profile_{name}"


def profile_label(data: dict[str, Any], profile_id: str) -> str:
    """The profile's name, with its zone when another profile has the same name."""
    profile = _profile(data, profile_id) or {}
    name = str(profile.get("name") or profile_id).strip()
    twins = [
        p
        for p in data.get("profiles") or []
        if str(p.get("name") or "").strip().lower() == name.lower()
    ]
    if len(twins) > 1 and profile.get("zone"):
        return f"{name} ({profile['zone']})"
    return name


def alarm_key(profile_id: str, alarm_id: str) -> str:
    return f"profile_{slug(profile_id)}_alarm_{slug(alarm_id)}"


def _profile(data: dict[str, Any], profile_id: str) -> dict[str, Any] | None:
    for p in data.get("profiles") or []:
        if p.get("id") == profile_id:
            return p
    return None


def _clock(alarm: dict[str, Any]) -> str | None:
    minutes = dig(alarm, "time", "minutes")
    if not isinstance(minutes, int):
        return None
    return f"{minutes // 60 % 24:02d}:{minutes % 60:02d}"


# BedussiKit's Weekday: 1 is Sunday.
WEEKDAYS = {1: "sun", 2: "mon", 3: "tue", 4: "wed", 5: "thu", 6: "fri", 7: "sat"}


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


class DailyPrimeSwitch(BedussiEntity, SwitchEntity):
    """Priming once a day at the daily prime time. Changing it keeps the time."""

    _attr_translation_key = "daily_prime"
    _attr_icon = "mdi:water-sync"

    def __init__(self, coordinator: BedussiCoordinator) -> None:
        super().__init__(coordinator, "switch", "hub", "daily_prime")

    @property
    def is_on(self) -> bool | None:
        return dig(self.state_data, "dailyPrime", "enabled")

    async def _set(self, on: bool) -> None:
        minutes = dig(self.state_data, "dailyPrime", "time", "minutes")
        await self.coordinator.async_command(
            {
                "type": "setDailyPrime",
                "enabled": on,
                "time": {"minutes": minutes if isinstance(minutes, int) else 840},
            }
        )

    async def async_turn_on(self, **kwargs: Any) -> None:
        await self._set(True)

    async def async_turn_off(self, **kwargs: Any) -> None:
        await self._set(False)


class AlarmSwitch(BedussiEntity, SwitchEntity):
    """One alarm of a profile, on or off. Changing it saves the whole profile."""

    _attr_icon = "mdi:alarm"

    def __init__(
        self, coordinator: BedussiCoordinator, profile_id: str, alarm_id: str, profile_object: str
    ) -> None:
        key = alarm_key(profile_id, alarm_id)
        alarm = self._find(coordinator.data or {}, profile_id, alarm_id) or {}
        clock = (_clock(alarm) or "").replace(":", "")
        object_id = f"{profile_object}_alarm_{clock or slug(alarm_id)[:8]}"
        super().__init__(coordinator, "switch", "profiles", key, object_id)
        # A new alarm has no UUID-named entity to move.
        self.legacy_entity_id = None
        self.profile_id = profile_id
        self.alarm_id = alarm_id

    @staticmethod
    def _find(data: dict[str, Any], profile_id: str, alarm_id: str) -> dict[str, Any] | None:
        profile = _profile(data, profile_id) or {}
        for a in profile.get("alarms") or []:
            if isinstance(a, dict) and a.get("id") == alarm_id:
                return a
        return None

    def _alarm(self) -> dict[str, Any] | None:
        return self._find(self.state_data, self.profile_id, self.alarm_id)

    @property
    def name(self) -> str:
        """`<profile> alarm 07:00`, following renames and new times."""
        who = profile_label(self.state_data, self.profile_id)
        return f"{who} alarm {_clock(self._alarm() or {}) or ''}".strip()

    @property
    def available(self) -> bool:
        return super().available and self._alarm() is not None

    @property
    def is_on(self) -> bool | None:
        alarm = self._alarm()
        return None if alarm is None else bool(alarm.get("isEnabled", True))

    @property
    def extra_state_attributes(self) -> dict[str, Any] | None:
        alarm = self._alarm()
        if alarm is None:
            return None
        days = alarm.get("weekdays")
        return {
            "time": _clock(alarm),
            "days": [WEEKDAYS[d] for d in sorted(days) if d in WEEKDAYS]
            if isinstance(days, list)
            else None,
            "vibrates": alarm.get("vibrates"),
            "sound": alarm.get("soundID"),
            "thermal_wake_minutes": alarm.get("thermalWakeMinutes"),
            **self._session(),
        }

    def _session(self) -> dict[str, Any]:
        """Whether this alarm rings now or is snoozed, from the hub's `alarms`."""
        now = time.time() * 1000
        ringing, until = False, None
        for a in self.state_data.get("alarms") or []:
            if not isinstance(a, dict) or str(a.get("id", "")).lower() != self.alarm_id.lower():
                continue
            r, s = a.get("ringingUntilMs"), a.get("snoozedUntilMs")
            if isinstance(r, (int, float)) and now < r:
                ringing = True
            if isinstance(s, (int, float)) and now < s:
                until = datetime.fromtimestamp(s / 1000, tz=UTC).isoformat()
        return {"ringing": ringing, "snoozing": until is not None, "snoozed_until": until}

    async def _set(self, on: bool) -> None:
        profile = _profile(self.state_data, self.profile_id)
        if profile is None or self._alarm() is None:
            raise HomeAssistantError("That alarm is gone")
        profile = copy.deepcopy(profile)
        for alarm in profile.get("alarms") or []:
            if alarm.get("id") == self.alarm_id:
                alarm["isEnabled"] = on
        await self.coordinator.async_command({"type": "saveProfile", "profile": profile})

    async def async_turn_on(self, **kwargs: Any) -> None:
        await self._set(True)

    async def async_turn_off(self, **kwargs: Any) -> None:
        await self._set(False)


class ProfileSwitch(BedussiEntity, SwitchEntity):
    """A profile's paused or away flag. Changing it saves the whole profile."""

    def __init__(
        self, coordinator: BedussiCoordinator, profile_id: str, flag: str, profile_object: str
    ) -> None:
        super().__init__(
            coordinator,
            "switch",
            "profiles",
            f"profile_{slug(profile_id)}_{flag}",
            f"{profile_object}_{flag}",
        )
        self.profile_id = profile_id
        self.field = "isPaused" if flag == "paused" else "isAway"
        self.flag = flag
        self._attr_icon = "mdi:pause-circle-outline" if flag == "paused" else "mdi:airplane"

    def _profile(self) -> dict[str, Any] | None:
        return _profile(self.state_data, self.profile_id)

    @property
    def name(self) -> str:
        """Follows the profile's name, so a rename shows at once."""
        return f"{profile_label(self.state_data, self.profile_id)} {self.flag}"

    @property
    def available(self) -> bool:
        return super().available and self._profile() is not None

    @property
    def is_on(self) -> bool | None:
        profile = self._profile()
        return None if profile is None else bool(profile.get(self.field))

    @property
    def extra_state_attributes(self) -> dict[str, Any] | None:
        """The profile's zone (`left`, `right` or `both`), so a client can tell
        which profile runs a side: the one there that is not paused."""
        profile = self._profile()
        return None if profile is None else {"zone": profile.get("zone")}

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
