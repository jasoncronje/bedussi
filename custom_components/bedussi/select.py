"""Select: the speaker's sound (Off or a soundscape)."""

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
    async_add_entities([SoundSelect(entry.runtime_data)])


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
