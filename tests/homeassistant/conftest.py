"""Fixtures: a fake hub on 127.0.0.1 and a config entry paired with it."""

from __future__ import annotations

import sys
from collections.abc import AsyncIterator
from pathlib import Path
from unittest.mock import patch

import pytest
from homeassistant.const import CONF_HOST, CONF_PORT
from homeassistant.core import HomeAssistant
from pytest_homeassistant_custom_component.common import MockConfigEntry

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(Path(__file__).parent))

from fake_hub import TOKEN, FakeHub  # noqa: E402

from custom_components.bedussi.const import (  # noqa: E402
    CONF_DEVICE_ID,
    CONF_FINGERPRINT,
    CONF_TOKEN,
    DOMAIN,
)


@pytest.fixture(autouse=True)
def auto_enable_custom_integrations(enable_custom_integrations):
    """Load custom_components/bedussi."""
    return


@pytest.fixture(autouse=True)
def no_github():
    """Tests never reach GitHub; the update test fakes it."""
    with patch(
        "custom_components.bedussi.update.HubUpdate._newest_release", return_value=None
    ) as newest:
        yield newest


@pytest.fixture
async def hub(socket_enabled) -> AsyncIterator[FakeHub]:
    fake = FakeHub()
    await fake.start()
    yield fake
    await fake.stop()


@pytest.fixture
def entry(hub: FakeHub) -> MockConfigEntry:
    return MockConfigEntry(
        domain=DOMAIN,
        title="fake-pod",
        unique_id=hub.fingerprint,
        data={
            CONF_HOST: hub.host,
            CONF_PORT: hub.port,
            CONF_FINGERPRINT: hub.fingerprint,
            CONF_TOKEN: TOKEN,
            CONF_DEVICE_ID: "dev-0",
        },
    )


@pytest.fixture
async def loaded(hass: HomeAssistant, hub: FakeHub, entry: MockConfigEntry) -> MockConfigEntry:
    entry.add_to_hass(hass)
    assert await hass.config_entries.async_setup(entry.entry_id)
    await hass.async_block_till_done()
    return entry
