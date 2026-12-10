"""Test helpers."""

from __future__ import annotations

import asyncio
from collections.abc import Callable

from homeassistant.core import HomeAssistant


async def wait_for(hass: HomeAssistant, condition: Callable[[], bool], timeout: float = 5) -> None:
    """Wait until `condition()` holds; the event stream runs in the background."""
    async with asyncio.timeout(timeout):
        while not condition():
            await asyncio.sleep(0.02)
            await hass.async_block_till_done()


def state(hass: HomeAssistant, entity_id: str) -> str | None:
    s = hass.states.get(entity_id)
    return s.state if s else None
