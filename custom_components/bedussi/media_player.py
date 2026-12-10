"""The Base speaker as a media player: soundscapes, volume, stop.

Sources are the hub's soundscapes by name. `play_media` takes a soundscape id
(or name) and an optional sleep timer: `extra: {minutes: 30}`.
"""

from __future__ import annotations

from datetime import UTC, datetime
from typing import Any

from homeassistant.components.media_player import (
    MediaPlayerEntity,
    MediaPlayerEntityFeature,
    MediaPlayerState,
    MediaType,
)
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import HomeAssistantError
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .coordinator import BedussiConfigEntry, BedussiCoordinator
from .entity import BedussiEntity, dig

PARALLEL_UPDATES = 1

VOLUME_STEP = 5


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BedussiConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    async_add_entities([Speaker(entry.runtime_data)])


class Speaker(BedussiEntity, MediaPlayerEntity):
    _attr_name = None  # the speaker's device name
    _attr_media_content_type = MediaType.MUSIC
    _attr_supported_features = (
        MediaPlayerEntityFeature.PLAY_MEDIA
        | MediaPlayerEntityFeature.SELECT_SOURCE
        | MediaPlayerEntityFeature.STOP
        | MediaPlayerEntityFeature.VOLUME_SET
        | MediaPlayerEntityFeature.VOLUME_STEP
    )

    def __init__(self, coordinator: BedussiCoordinator) -> None:
        super().__init__(coordinator, "media_player", "speaker", "speaker")

    def _speaker(self) -> dict[str, Any]:
        return dig(self.state_data, "speaker") or {}

    def _soundscapes(self) -> list[dict[str, Any]]:
        return [
            s
            for s in self._speaker().get("soundscapes") or []
            if isinstance(s, dict) and s.get("id") and s.get("name")
        ]

    def _playing(self) -> dict[str, Any] | None:
        playing = self._speaker().get("playingId")
        if not playing:
            return None
        for s in self._soundscapes() + list(self._speaker().get("alarmTones") or []):
            if isinstance(s, dict) and s.get("id") == playing:
                return s
        return {"id": playing, "name": playing}

    @property
    def state(self) -> MediaPlayerState:
        return MediaPlayerState.PLAYING if self._playing() else MediaPlayerState.IDLE

    @property
    def volume_level(self) -> float | None:
        volume = self._speaker().get("volume")
        return volume / 100 if isinstance(volume, (int, float)) else None

    @property
    def source_list(self) -> list[str]:
        return [s["name"] for s in self._soundscapes()]

    @property
    def source(self) -> str | None:
        playing = self._playing()
        return playing.get("name") if playing else None

    @property
    def media_title(self) -> str | None:
        return self.source

    @property
    def media_content_id(self) -> str | None:
        playing = self._playing()
        return playing.get("id") if playing else None

    @property
    def extra_state_attributes(self) -> dict[str, Any]:
        stops = self._speaker().get("stopsAtMs")
        return {
            "stops_at": datetime.fromtimestamp(stops / 1000, tz=UTC)
            if isinstance(stops, (int, float))
            else None,
            "connected": self._speaker().get("connected"),
        }

    def _find(self, value: str) -> str:
        for s in self._soundscapes():
            if value in (s["id"], s["name"]):
                return s["id"]
        raise HomeAssistantError(f"No soundscape called {value}")

    async def _play(self, sound_id: str, minutes: Any = None) -> None:
        command: dict[str, Any] = {"type": "playSound", "id": sound_id}
        if minutes is not None:
            command["minutes"] = int(minutes)
        await self.coordinator.async_command(command)

    async def async_select_source(self, source: str) -> None:
        await self._play(self._find(source))

    async def async_play_media(self, media_type: str, media_id: str, **kwargs: Any) -> None:
        extra = kwargs.get("extra") or {}
        await self._play(self._find(media_id), extra.get("minutes"))

    async def async_media_stop(self) -> None:
        await self.coordinator.async_command({"type": "stopSound"})

    async def async_set_volume_level(self, volume: float) -> None:
        await self.coordinator.async_command({"type": "setVolume", "volume": round(volume * 100)})

    async def async_volume_up(self) -> None:
        await self._step(VOLUME_STEP)

    async def async_volume_down(self) -> None:
        await self._step(-VOLUME_STEP)

    async def _step(self, by: int) -> None:
        volume = self._speaker().get("volume")
        if not isinstance(volume, (int, float)):
            raise HomeAssistantError("The speaker's volume is not known yet")
        await self.coordinator.async_command(
            {"type": "setVolume", "volume": max(0, min(100, round(volume) + by))}
        )
