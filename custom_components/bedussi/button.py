"""Buttons: stop or snooze a ringing alarm, prime, recalibrate presence, one per Base preset."""

from __future__ import annotations

import time
from typing import Any

from homeassistant.components.button import ButtonEntity
from homeassistant.const import EntityCategory
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import HomeAssistantError
from homeassistant.helpers.entity import Entity
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .api import BedussiError, CommandRefused
from .controls import Control, _profile, add_controls
from .coordinator import BedussiConfigEntry, BedussiCoordinator
from .entity import SIDES, BedussiEntity, add_dynamic, name_slug, node_of, slug

PARALLEL_UPDATES = 1


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BedussiConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    coordinator = entry.runtime_data
    add_controls(entry, async_add_entities, StopAlarmButton)
    add_controls(entry, async_add_entities, SnoozeAlarmButton)
    async_add_entities(
        [
            PrimeButton(coordinator),
            *(CalibrateButton(coordinator, side) for side in SIDES),
        ]
    )

    def ids(data: dict[str, Any]) -> list[str]:
        return [p["id"] for p in data.get("presets") or [] if isinstance(p.get("id"), str)]

    def make(preset_id: str) -> list[Entity]:
        return [PresetButton(coordinator, preset_id)]

    def unique_ids(preset_id: str) -> list[tuple[str, str]]:
        return [("button", f"{node_of(coordinator)}_base_preset_{slug(preset_id)}")]

    add_dynamic(coordinator, entry, async_add_entities, ids, make, unique_ids)


class AlarmButton(Control, ButtonEntity):
    domain = "button"

    def sessions(self, *, include_snoozed: bool) -> list[str]:
        if not self.profile_id or not self.available:
            raise HomeAssistantError("This bed assignment changed")
        profile = _profile(self.state_data, self.profile_id) or {}
        alarms = {a["id"].lower() for a in profile.get("alarms") or []}
        now = time.time() * 1000
        result = []
        for session in self.state_data.get("alarms") or []:
            owner = session.get("profileId")
            if owner:
                if owner.lower() != self.profile_id.lower():
                    continue
            elif session["id"].lower() not in alarms:
                continue
            if (session.get("ringingUntilMs") or 0) > now or (
                include_snoozed and (session.get("snoozedUntilMs") or 0) > now
            ):
                result.append(session["id"])
        return result


class StopAlarmButton(AlarmButton):
    suffix = "_stop_alarm"
    _attr_icon = "mdi:alarm-off"

    async def async_press(self) -> None:
        for alarm_id in self.sessions(include_snoozed=True):
            await self.coordinator.async_command({"type": "stopAlarm", "alarmId": alarm_id})


class PrimeButton(BedussiEntity, ButtonEntity):
    """Starts priming now. Control mode only."""

    _attr_translation_key = "prime"
    _attr_icon = "mdi:water-sync"

    def __init__(self, coordinator: BedussiCoordinator) -> None:
        super().__init__(coordinator, "button", "hub", "prime")

    async def async_press(self) -> None:
        await self.coordinator.async_command({"type": "prime"})


class CalibrateButton(BedussiEntity, ButtonEntity):
    """"This side of the bed is empty now": a new presence baseline."""

    _attr_translation_key = "calibrate_presence"
    _attr_icon = "mdi:bed-empty"
    _attr_entity_category = EntityCategory.CONFIG

    def __init__(self, coordinator: BedussiCoordinator, side: str) -> None:
        super().__init__(coordinator, "button", side, f"{side}_calibrate_presence")
        self.side = side

    async def async_press(self) -> None:
        try:
            await self.coordinator.client.calibrate(self.side)
        except CommandRefused as err:
            raise HomeAssistantError(f"The hub refused it: {err}") from err
        except BedussiError as err:
            raise HomeAssistantError(f"Bedussi hub unreachable: {err}") from err


class SnoozeAlarmButton(AlarmButton):
    suffix = "_snooze_alarm"
    _attr_icon = "mdi:alarm-snooze"

    async def async_press(self) -> None:
        ringing = self.sessions(include_snoozed=False)
        if not ringing:
            raise HomeAssistantError("No alarm is ringing")
        for alarm_id in ringing:
            minutes = self.coordinator.snooze_minutes
            await self.coordinator.async_command(
                {"type": "snoozeAlarm", "alarmId": alarm_id, "minutes": minutes}
            )


class PresetButton(BedussiEntity, ButtonEntity):
    """Moves the Base to one of the bed's presets."""

    _attr_icon = "mdi:bed-king-outline"

    def __init__(self, coordinator: BedussiCoordinator, preset_id: str) -> None:
        preset = next(
            (p for p in (coordinator.data or {}).get("presets") or [] if p.get("id") == preset_id),
            {},
        )
        super().__init__(
            coordinator,
            "button",
            "base",
            f"base_preset_{slug(preset_id)}",
            f"base_preset_{name_slug(preset.get('name'), preset_id)}",
        )
        self.preset_id = preset_id

    @property
    def name(self) -> str:
        """Follows the preset's name, so a rename shows at once."""
        preset = self._preset() or {}
        return f"Preset {str(preset.get('name') or self.preset_id).strip()}"

    def _preset(self) -> dict[str, Any] | None:
        for p in self.state_data.get("presets") or []:
            if p.get("id") == self.preset_id:
                return p
        return None

    @property
    def available(self) -> bool:
        return super().available and self._preset() is not None

    async def async_press(self) -> None:
        preset = self._preset()
        if preset is None:
            raise HomeAssistantError("That preset is gone")
        await self.coordinator.async_command(
            {"type": "moveBase", "head": preset.get("head", 0), "feet": preset.get("feet", 0)}
        )
