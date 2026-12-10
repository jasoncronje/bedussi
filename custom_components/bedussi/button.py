"""Buttons: stop or snooze a ringing alarm, and one per Base preset."""

from __future__ import annotations

import time
from typing import Any

from homeassistant.components.button import ButtonEntity
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import HomeAssistantError
from homeassistant.helpers.entity import Entity
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .coordinator import BedussiConfigEntry, BedussiCoordinator
from .entity import BedussiEntity, add_dynamic, node_of, slug

PARALLEL_UPDATES = 1

SNOOZE_MINUTES = 9


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BedussiConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    coordinator = entry.runtime_data
    async_add_entities([StopAlarmButton(coordinator), SnoozeAlarmButton(coordinator)])

    def ids(data: dict[str, Any]) -> list[str]:
        return [p["id"] for p in data.get("presets") or [] if isinstance(p.get("id"), str)]

    def make(preset_id: str) -> list[Entity]:
        return [PresetButton(coordinator, preset_id)]

    def unique_ids(preset_id: str) -> list[tuple[str, str]]:
        return [("button", f"{node_of(coordinator)}_base_preset_{slug(preset_id)}")]

    add_dynamic(coordinator, entry, async_add_entities, ids, make, unique_ids)


class StopAlarmButton(BedussiEntity, ButtonEntity):
    _attr_translation_key = "stop_alarm"
    _attr_icon = "mdi:alarm-off"

    def __init__(self, coordinator: BedussiCoordinator) -> None:
        super().__init__(coordinator, "button", "hub", "stop_alarm")

    async def async_press(self) -> None:
        await self.coordinator.async_command({"type": "stopAlarm"})


class SnoozeAlarmButton(BedussiEntity, ButtonEntity):
    """Snoozes every alarm ringing now, 9 minutes, as the MQTT button did."""

    _attr_translation_key = "snooze_alarm"
    _attr_icon = "mdi:alarm-snooze"

    def __init__(self, coordinator: BedussiCoordinator) -> None:
        super().__init__(coordinator, "button", "hub", "snooze_alarm")

    async def async_press(self) -> None:
        now = time.time() * 1000
        ringing = [
            a["id"]
            for a in self.state_data.get("alarms") or []
            if isinstance(a.get("ringingUntilMs"), (int, float)) and now < a["ringingUntilMs"]
        ]
        if not ringing:
            raise HomeAssistantError("No alarm is ringing")
        for alarm_id in ringing:
            await self.coordinator.async_command(
                {"type": "snoozeAlarm", "alarmId": alarm_id, "minutes": SNOOZE_MINUTES}
            )


class PresetButton(BedussiEntity, ButtonEntity):
    """Moves the Base to one of the bed's presets."""

    _attr_icon = "mdi:bed-king-outline"

    def __init__(self, coordinator: BedussiCoordinator, preset_id: str) -> None:
        super().__init__(coordinator, "button", "base", f"base_preset_{slug(preset_id)}")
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
