"""Selects: the speaker's sound (Off or a soundscape) and the Base preset."""

from __future__ import annotations

from typing import Any

from homeassistant.components.select import SelectEntity
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import HomeAssistantError
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .coordinator import BedussiConfigEntry, BedussiCoordinator
from .entity import BedussiEntity, dig

PARALLEL_UPDATES = 1

OFF = "Off"


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BedussiConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    async_add_entities([SoundSelect(entry.runtime_data), PresetSelect(entry.runtime_data)])


class SoundSelect(BedussiEntity, SelectEntity):
    """What the Base speaker plays. Options are the soundscapes' names."""

    _attr_translation_key = "speaker_sound"
    _attr_icon = "mdi:music"

    def __init__(self, coordinator: BedussiCoordinator) -> None:
        super().__init__(coordinator, "select", "speaker", "speaker_sound")

    def _soundscapes(self) -> list[dict[str, Any]]:
        return [
            s
            for s in dig(self.state_data, "speaker", "soundscapes") or []
            if isinstance(s, dict) and s.get("id") and s.get("name")
        ]

    @property
    def options(self) -> list[str]:
        return [OFF, *(s["name"] for s in self._soundscapes())]

    @property
    def current_option(self) -> str | None:
        playing = dig(self.state_data, "speaker", "playingId")
        for s in self._soundscapes():
            if s["id"] == playing:
                return s["name"]
        return OFF

    async def async_select_option(self, option: str) -> None:
        if option == OFF:
            await self.coordinator.async_command({"type": "stopSound"})
            return
        for s in self._soundscapes():
            if s["name"] == option:
                await self.coordinator.async_command({"type": "playSound", "id": s["id"]})
                return
        raise HomeAssistantError(f"No sound called {option}")


# How close (in the app's units) the Base must be to a preset to show it.
PRESET_TOLERANCE = 0.5


class PresetSelect(BedussiEntity, SelectEntity):
    """Moves the Base to a preset. Shows the preset it is at (or going to), else unknown."""

    _attr_translation_key = "base_preset"
    _attr_icon = "mdi:bed-king-outline"

    def __init__(self, coordinator: BedussiCoordinator) -> None:
        super().__init__(coordinator, "select", "base", "base_preset")

    def _presets(self) -> list[dict[str, Any]]:
        return [
            p
            for p in self.state_data.get("presets") or []
            if isinstance(p, dict) and p.get("id") and p.get("name")
        ]

    @property
    def options(self) -> list[str]:
        return [str(p["name"]) for p in self._presets()]

    @property
    def current_option(self) -> str | None:
        base = dig(self.state_data, "base") or {}
        head = base.get("targetHead") if base.get("targetHead") is not None else base.get("head")
        feet = base.get("targetFeet") if base.get("targetFeet") is not None else base.get("feet")
        if not isinstance(head, (int, float)) or not isinstance(feet, (int, float)):
            return None
        for p in self._presets():
            if (
                abs((p.get("head") or 0) - head) <= PRESET_TOLERANCE
                and abs((p.get("feet") or 0) - feet) <= PRESET_TOLERANCE
            ):
                return str(p["name"])
        return None

    async def async_select_option(self, option: str) -> None:
        for p in self._presets():
            if p["name"] == option:
                await self.coordinator.async_command(
                    {"type": "moveBase", "head": p.get("head", 0), "feet": p.get("feet", 0)}
                )
                return
        raise HomeAssistantError(f"No preset called {option}")
