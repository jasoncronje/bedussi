"""Pairing, reauth and reconfigure against the fake hub."""

from __future__ import annotations

from fake_hub import FakeHub
from homeassistant import config_entries
from homeassistant.const import CONF_HOST, CONF_PORT
from homeassistant.core import HomeAssistant
from homeassistant.data_entry_flow import FlowResultType
from pytest_homeassistant_custom_component.common import MockConfigEntry

from custom_components.bedussi.const import CONF_FINGERPRINT, CONF_TOKEN, DOMAIN


async def _start(hass: HomeAssistant, hub: FakeHub):
    result = await hass.config_entries.flow.async_init(
        DOMAIN, context={"source": config_entries.SOURCE_USER}
    )
    assert result["type"] is FlowResultType.FORM
    return await hass.config_entries.flow.async_configure(
        result["flow_id"], {CONF_HOST: hub.host, CONF_PORT: hub.port}
    )


async def test_pair(hass: HomeAssistant, hub: FakeHub) -> None:
    result = await _start(hass, hub)
    assert result["step_id"] == "pair"
    check = hub.fingerprint.upper()
    assert result["description_placeholders"]["check"] == f"{check[:4]} {check[4:8]}"
    assert result["description_placeholders"]["name"] == "fake-pod"

    result = await hass.config_entries.flow.async_configure(result["flow_id"], {"code": "999999"})
    assert result["errors"] == {"code": "invalid_code"}
    result = await hass.config_entries.flow.async_configure(result["flow_id"], {"code": "12a"})
    assert result["errors"] == {"code": "invalid_code"}

    result = await hass.config_entries.flow.async_configure(result["flow_id"], {"code": "123 456"})
    assert result["type"] is FlowResultType.CREATE_ENTRY
    assert result["title"] == "fake-pod"
    assert result["data"][CONF_FINGERPRINT] == hub.fingerprint
    assert result["data"][CONF_TOKEN] in hub.tokens
    assert result["result"].unique_id == hub.fingerprint
    assert hub.paired == ["Home Assistant"]
    await hass.async_block_till_done()


async def test_cannot_connect(hass: HomeAssistant, hub: FakeHub) -> None:
    result = await hass.config_entries.flow.async_init(
        DOMAIN, context={"source": config_entries.SOURCE_USER}
    )
    result = await hass.config_entries.flow.async_configure(
        result["flow_id"], {CONF_HOST: "127.0.0.1", CONF_PORT: 1}
    )
    assert result["errors"] == {"base": "cannot_connect"}


async def test_already_configured_updates_address(hass: HomeAssistant, hub: FakeHub) -> None:
    old = MockConfigEntry(
        domain=DOMAIN,
        unique_id=hub.fingerprint,
        data={
            CONF_HOST: "10.0.0.9",
            CONF_PORT: hub.port,
            CONF_FINGERPRINT: hub.fingerprint,
            CONF_TOKEN: "x",
        },
    )
    old.add_to_hass(hass)
    result = await _start(hass, hub)
    assert result["type"] is FlowResultType.ABORT
    assert result["reason"] == "already_configured"
    assert old.data[CONF_HOST] == hub.host


async def test_reauth(hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry) -> None:
    hub.revoke()
    hub.codes.add("654321")
    result = await loaded.start_reauth_flow(hass)
    assert result["step_id"] == "reauth_confirm"
    result = await hass.config_entries.flow.async_configure(result["flow_id"], {"code": "654321"})
    assert result["type"] is FlowResultType.ABORT
    assert result["reason"] == "reauth_successful"
    assert loaded.data[CONF_TOKEN] in hub.tokens
    await hass.async_block_till_done()


async def test_reconfigure_other_hub(
    hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry
) -> None:
    hass.config_entries.async_update_entry(loaded, unique_id="0" * 64)
    result = await loaded.start_reconfigure_flow(hass)
    result = await hass.config_entries.flow.async_configure(
        result["flow_id"], {CONF_HOST: hub.host, CONF_PORT: hub.port}
    )
    assert result["type"] is FlowResultType.ABORT
    assert result["reason"] == "wrong_hub"


async def test_reconfigure(hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry) -> None:
    hass.config_entries.async_update_entry(loaded, data={**loaded.data, CONF_HOST: "127.0.0.2"})
    result = await loaded.start_reconfigure_flow(hass)
    result = await hass.config_entries.flow.async_configure(
        result["flow_id"], {CONF_HOST: "127.0.0.1", CONF_PORT: hub.port}
    )
    assert result["type"] is FlowResultType.ABORT
    assert result["reason"] == "reconfigure_successful"
    assert loaded.data[CONF_HOST] == "127.0.0.1"
    await hass.async_block_till_done()
