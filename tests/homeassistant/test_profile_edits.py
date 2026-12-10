"""Stage levels, alarm times and the running stage, as the bedroom displays use them."""

from __future__ import annotations

from fake_hub import FakeHub
from helpers import state, wait_for
from homeassistant.core import HomeAssistant
from homeassistant.helpers import entity_registry as er
from pytest_homeassistant_custom_component.common import MockConfigEntry


async def call(hass: HomeAssistant, domain: str, service: str, entity_id: str, **data) -> None:
    await hass.services.async_call(domain, service, {"entity_id": entity_id, **data}, blocking=True)


def attrs(hass: HomeAssistant, entity_id: str) -> dict:
    return dict(hass.states.get(entity_id).attributes)


def unique_id(hass: HomeAssistant, entity_id: str) -> str:
    return er.async_get(hass).async_get(entity_id).unique_id


async def test_stage_levels(hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry) -> None:
    node = f"bedussi_{hub.fingerprint[:12]}"
    for stage, level in (("bedtime", "0"), ("night", "-20"), ("dawn", "10")):
        entity_id = f"number.bedussi_profile_alex_{stage}_level"
        assert state(hass, entity_id) == level
        assert unique_id(hass, entity_id) == f"{node}_profile_p_alex_{stage}_level"
    night = attrs(hass, "number.bedussi_profile_alex_night_level")
    assert night["friendly_name"] == "Bedussi profiles Alex night level"
    assert (night["min"], night["max"], night["step"]) == (-100, 100, 1)

    await call(hass, "number", "set_value", "number.bedussi_profile_alex_night_level", value=-35)
    saved = hub.commands[-1]["profile"]
    assert hub.commands[-1]["type"] == "saveProfile"
    assert saved["night"] == {"bedtimeLevel": 0, "nightLevel": -35, "dawnLevel": 10}
    assert saved["alarms"] == hub.state["profiles"][0]["alarms"], "the whole profile goes back"
    await wait_for(hass, lambda: state(hass, "number.bedussi_profile_alex_night_level") == "-35")

    # The hub's limits bound the slider.
    hub.state["limits"] = {"minLevel": -60, "maxLevel": 60}
    await hub.push()
    await wait_for(
        hass, lambda: attrs(hass, "number.bedussi_profile_alex_dawn_level")["max"] == 60
    )

    # A rename keeps the entity ids and unique ids; the name follows.
    hub.state["profiles"][0]["name"] = "Alexandra"
    await hub.push()
    await wait_for(
        hass,
        lambda: attrs(hass, "number.bedussi_profile_alex_bedtime_level")["friendly_name"]
        == "Bedussi profiles Alexandra bedtime level",
    )


async def test_alarm_time(hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry) -> None:
    node = f"bedussi_{hub.fingerprint[:12]}"
    entity_id = "time.bedussi_profile_alex_alarm_0700_time"
    assert state(hass, entity_id) == "07:00:00"
    assert unique_id(hass, entity_id) == f"{node}_profile_p_alex_alarm_w1_time"
    assert attrs(hass, entity_id)["friendly_name"] == "Bedussi profiles Alex alarm 07:00 time"

    await call(hass, "time", "set_value", entity_id, time="06:45:00")
    saved = hub.commands[-1]["profile"]
    assert len(saved["alarms"]) == 1, "moved, not added"
    assert saved["alarms"][0] == {
        "id": "W1", "time": {"minutes": 405}, "isEnabled": True, "weekdays": [2, 3]
    }
    await wait_for(hass, lambda: state(hass, entity_id) == "06:45:00")

    # Same ids after the move, also across a restart of the integration.
    switch = "switch.bedussi_profile_alex_alarm_0700"
    assert attrs(hass, switch)["time"] == "06:45"
    assert attrs(hass, switch)["friendly_name"] == "Bedussi profiles Alex alarm 06:45"
    assert hass.states.get("time.bedussi_profile_alex_alarm_0645_time") is None
    assert await hass.config_entries.async_reload(loaded.entry_id)
    await hass.async_block_till_done()
    await wait_for(hass, lambda: state(hass, entity_id) == "06:45:00")
    assert state(hass, switch) == "on"
    assert hass.states.get("switch.bedussi_profile_alex_alarm_0645") is None

    # Off stays off when the time moves.
    await call(hass, "switch", "turn_off", switch)
    await wait_for(hass, lambda: state(hass, switch) == "off")
    await call(hass, "time", "set_value", entity_id, time="07:15:00")
    assert hub.commands[-1]["profile"]["alarms"][0]["isEnabled"] is False

    # Gone with its alarm.
    hub.state["profiles"][-1]["alarms"] = []
    await hub.push()
    await wait_for(hass, lambda: hass.states.get(entity_id) is None)
    assert er.async_get(hass).async_get(entity_id) is None


async def test_stage(hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry) -> None:
    node = f"bedussi_{hub.fingerprint[:12]}"
    assert state(hass, "sensor.bedussi_left_stage") == "night"
    assert unique_id(hass, "sensor.bedussi_left_stage") == f"{node}_left_stage"
    left = attrs(hass, "sensor.bedussi_left_stage")
    assert (left["profile"], left["profile_id"]) == ("Alex", "P-ALEX")
    assert left["options"] == ["off", "bedtime", "night", "dawn", "alarm", "nap"]
    assert left["friendly_name"] == "Bedussi left side Stage"
    assert state(hass, "sensor.bedussi_right_stage") == "off"
    assert attrs(hass, "sensor.bedussi_right_stage")["profile"] is None

    hub.state["profileStages"][0]["stage"] = "alarm"
    await hub.push()
    await wait_for(hass, lambda: state(hass, "sensor.bedussi_left_stage") == "alarm")

    # A hub from before profileStages: unknown, not off.
    del hub.state["profileStages"]
    await hub.push()
    await wait_for(hass, lambda: state(hass, "sensor.bedussi_left_stage") == "unknown")
