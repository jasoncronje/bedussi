"""Entities, pushed state, commands, reconnects and reauth against the fake hub."""

from __future__ import annotations

from unittest.mock import patch

import pytest
from fake_hub import FakeHub
from helpers import state, wait_for
from homeassistant.config_entries import ConfigEntryState
from homeassistant.const import STATE_UNAVAILABLE
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import HomeAssistantError
from homeassistant.helpers import entity_registry as er
from pytest_homeassistant_custom_component.common import MockConfigEntry


async def test_entities(hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry) -> None:
    assert loaded.state is ConfigEntryState.LOADED
    assert state(hass, "number.bedussi_profile_alex_level") == "-20"
    assert state(hass, "switch.bedussi_profile_alex_power") == "on"
    assert state(hass, "switch.bedussi_right_power") == "off"
    assert state(hass, "sensor.bedussi_left_current_level") == "-32"
    assert state(hass, "sensor.bedussi_left_water_temp") == "21.87"
    assert state(hass, "sensor.bedussi_left_bed_temp") == "25.79"
    assert state(hass, "sensor.bedussi_left_presence") == "in"
    assert state(hass, "sensor.bedussi_right_presence") == "unknown"
    assert state(hass, "binary_sensor.bedussi_left_occupancy") == "on"
    assert state(hass, "binary_sensor.bedussi_right_occupancy") == "unknown"
    assert state(hass, "binary_sensor.bedussi_left_calibration_stale") == "off"
    assert state(hass, "binary_sensor.bedussi_left_alarm_ringing") == "off"
    assert state(hass, "sensor.bedussi_left_next_alarm") == "2026-12-10T07:00:00+00:00"
    assert state(hass, "sensor.bedussi_right_next_alarm") == "unknown"
    assert state(hass, "sensor.bedussi_room_temp") == "24.97"
    assert state(hass, "sensor.bedussi_room_humidity") == "46.28"
    assert state(hass, "sensor.bedussi_water_level") == "81"
    assert state(hass, "sensor.bedussi_mode") == "control"
    assert state(hass, "binary_sensor.bedussi_water_empty") == "off"
    assert state(hass, "binary_sensor.bedussi_priming") == "off"
    assert state(hass, "number.bedussi_base_head") == "10.0"
    assert state(hass, "number.bedussi_base_feet") == "0.0"
    assert state(hass, "binary_sensor.bedussi_base_moving") == "off"
    assert state(hass, "number.bedussi_speaker_volume") == "30"
    assert state(hass, "select.bedussi_speaker_sound") == "Off"
    assert state(hass, "switch.bedussi_profile_alex_paused") == "off"
    assert state(hass, "switch.bedussi_profile_alex_away") == "off"
    assert state(hass, "button.bedussi_profile_alex_stop_alarm") == "unknown"
    preset = "button.bedussi_base_preset_sleep"
    assert state(hass, preset) == "unknown"
    assert hass.states.get(preset).attributes["friendly_name"] == "Bedussi Base Preset Sleep"
    assert (
        hass.states.get("switch.bedussi_profile_alex_away").attributes["friendly_name"]
        == "Bedussi profiles Alex away"
    )
    assert (
        hass.states.get("number.bedussi_profile_alex_level").attributes["friendly_name"]
        == "Bedussi profiles Alex level"
    )
    unique = er.async_get(hass).async_get("number.bedussi_profile_alex_level").unique_id
    assert unique == f"bedussi_{hub.fingerprint[:12]}_profile_p_alex_level"


async def test_push(hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry) -> None:
    hub.state["room"]["ambientC"] = 19.5
    hub.state["presence"]["right"]["state"] = "in"
    await hub.push()
    await wait_for(hass, lambda: state(hass, "sensor.bedussi_room_temp") == "19.5")
    assert state(hass, "binary_sensor.bedussi_right_occupancy") == "on"


async def test_commands(hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry) -> None:
    async def call(domain: str, service: str, entity_id: str, **data) -> None:
        await hass.services.async_call(
            domain, service, {"entity_id": entity_id, **data}, blocking=True
        )

    await call("number", "set_value", "number.bedussi_right_level", value=35.4)
    await call("switch", "turn_on", "switch.bedussi_right_power")
    await call("number", "set_value", "number.bedussi_base_feet", value=12)
    await call("number", "set_value", "number.bedussi_speaker_volume", value=55)
    await call("select", "select_option", "select.bedussi_speaker_sound", option="Ocean")
    await call("button", "press", "button.bedussi_base_preset_sleep")
    await call("switch", "turn_on", "switch.bedussi_profile_alex_away")
    await call("select", "select_option", "select.bedussi_speaker_sound", option="Off")

    assert hub.commands[:6] == [
        {"type": "setLevel", "zone": "right", "level": 35},
        {"type": "setPower", "zone": "right", "isOn": True},
        {"type": "moveBase", "feet": 12.0, "head": 10.0},
        {"type": "setVolume", "volume": 55},
        {"type": "playSound", "id": "ocean"},
        {"type": "moveBase", "head": 8.0, "feet": 4.0},
    ]
    profile = hub.commands[6]["profile"]
    assert hub.commands[6]["type"] == "saveProfile"
    assert profile["isAway"] is True and profile["isPaused"] is False
    assert profile["alarms"] == hub.state["profiles"][0]["alarms"], "the whole profile goes back"
    assert profile["alarms"][0]["time"] == {"minutes": 420}
    assert hub.commands[7:] == [{"type": "stopSound"}]
    await wait_for(hass, lambda: state(hass, "switch.bedussi_profile_alex_away") == "on")
    assert state(hass, "number.bedussi_right_level") == "35"

    await call("switch", "turn_off", "switch.bedussi_profile_alex_away")
    await wait_for(hass, lambda: state(hass, "button.bedussi_profile_alex_stop_alarm") == "unknown")
    with pytest.raises(HomeAssistantError, match="No alarm is ringing"):
        await call("button", "press", "button.bedussi_profile_alex_snooze_alarm")
    hub.state["alarms"] = [{"id": "W1", "sides": ["left"], "ringingUntilMs": 2_000_000}]
    await hub.push()
    coordinator = loaded.runtime_data
    await wait_for(hass, lambda: coordinator.data["alarms"])
    with patch("custom_components.bedussi.button.time.time", return_value=1000.0):
        await call("button", "press", "button.bedussi_profile_alex_snooze_alarm")
    assert hub.commands[-1] == {"type": "snoozeAlarm", "alarmId": "W1", "minutes": 9}


async def test_shadow_mode_refuses(
    hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry
) -> None:
    hub.state["hub"]["mode"] = "shadow"
    await hub.push()
    await wait_for(hass, lambda: state(hass, "sensor.bedussi_mode") == "shadow")
    with pytest.raises(HomeAssistantError, match="refused it: the hub is in shadow mode"):
        await hass.services.async_call(
            "switch", "turn_off", {"entity_id": "switch.bedussi_profile_alex_power"}, blocking=True
        )
    assert state(hass, "switch.bedussi_profile_alex_power") == "on"


async def test_profiles_come_and_go(
    hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry
) -> None:
    hub.state["profiles"].append(
        {"id": "P-SAM", "name": "Sam", "zone": "right", "isPaused": True, "isAway": False}
    )
    await hub.push()
    await wait_for(hass, lambda: state(hass, "switch.bedussi_profile_sam_paused") == "on")
    hub.state["profiles"] = [p for p in hub.state["profiles"] if p["id"] != "P-ALEX"]
    hub.state["presets"] = hub.state["presets"][:1]
    await hub.push()
    await wait_for(hass, lambda: hass.states.get("switch.bedussi_profile_alex_paused") is None)
    registry = er.async_get(hass)
    assert registry.async_get("switch.bedussi_profile_alex_away") is None
    assert registry.async_get("button.bedussi_base_preset_sleep") is None
    assert registry.async_get("switch.bedussi_profile_alex_alarm_0700") is None
    assert registry.async_get("switch.bedussi_profile_sam_away") is not None


async def test_reconnect(hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry) -> None:
    coordinator = loaded.runtime_data
    await wait_for(hass, lambda: len(hub._streams) == 1)
    with patch("custom_components.bedussi.coordinator.RECONNECT_MIN", 0.05):
        await hub.drop_streams()
        await wait_for(hass, lambda: not coordinator.connected or len(hub._streams) == 0)
        hub.state["room"]["ambientC"] = 18.0
        await wait_for(hass, lambda: state(hass, "sensor.bedussi_room_temp") == "18.0")
    assert coordinator.connected


async def test_unavailable_while_down(
    hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry
) -> None:
    coordinator = loaded.runtime_data
    await wait_for(hass, lambda: len(hub._streams) == 1)
    hub.revoke()  # the stream reconnects and is refused: unavailable, then reauth
    await hub.drop_streams()
    await wait_for(hass, lambda: state(hass, "sensor.bedussi_room_temp") == STATE_UNAVAILABLE)
    assert not coordinator.connected
    await wait_for(hass, lambda: hass.config_entries.flow.async_progress_by_handler("bedussi"))
    flows = hass.config_entries.flow.async_progress_by_handler("bedussi")
    assert flows[0]["context"]["source"] == "reauth"


async def test_setup_retries_when_down(
    hass: HomeAssistant, hub: FakeHub, entry: MockConfigEntry
) -> None:
    await hub.stop()
    entry.add_to_hass(hass)
    await hass.config_entries.async_setup(entry.entry_id)
    assert entry.state is ConfigEntryState.SETUP_RETRY


async def test_setup_auth_failed(hass: HomeAssistant, hub: FakeHub, entry: MockConfigEntry) -> None:
    hub.revoke()
    entry.add_to_hass(hass)
    await hass.config_entries.async_setup(entry.entry_id)
    assert entry.state is ConfigEntryState.SETUP_ERROR
    assert hass.config_entries.flow.async_progress_by_handler("bedussi")


async def test_unload(hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry) -> None:
    await wait_for(hass, lambda: len(hub._streams) == 1)
    assert await hass.config_entries.async_unload(loaded.entry_id)
    assert loaded.state is ConfigEntryState.NOT_LOADED
    assert state(hass, "sensor.bedussi_room_temp") == STATE_UNAVAILABLE


async def test_shared_upgrade(hass: HomeAssistant, hub: FakeHub, entry: MockConfigEntry) -> None:
    """Upgrade existing registry entries and retire the second side."""
    entry.add_to_hass(hass)
    hub.state["profiles"][0]["zone"] = "both"
    registry = er.async_get(hass)
    prefix = f"bedussi_{hub.fingerprint[:12]}_"
    legacy = {
        "climate": ["left", "right"],
        "switch": ["left_power", "right_power"],
        "number": ["left_level", "right_level"],
        "button": ["stop_alarm", "snooze_alarm"],
    }
    for domain, keys in legacy.items():
        for key in keys:
            registry.async_get_or_create(
                domain, "bedussi", prefix + key, suggested_object_id=f"bedussi_{key}", config_entry=entry
            )
    old_id = registry.async_get("climate.bedussi_left").id
    assert await hass.config_entries.async_setup(entry.entry_id)
    await hass.async_block_till_done()
    for domain, keys in legacy.items():
        for key in keys:
            assert registry.async_get(f"{domain}.bedussi_{key}") is None
    assert registry.async_get("climate.bedussi_profile_alex").id == old_id
    assert state(hass, "switch.bedussi_profile_alex_power") == "on"
    await hass.services.async_call(
        "switch", "turn_off", {"entity_id": "switch.bedussi_profile_alex_power"}, blocking=True
    )
    assert hub.commands[-1] == {"type": "setPower", "zone": "both", "isOn": False}
    await hass.services.async_call(
        "number", "set_value", {"entity_id": "number.bedussi_profile_alex_level", "value": 20}, blocking=True
    )
    assert hub.commands[-1] == {"type": "setLevel", "zone": "both", "level": 20}


async def test_person_controls_follow_the_sleeper(
    hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry
) -> None:
    alex = hub.state["profiles"][0]
    alex.update(zone="right", name="Al")
    hub.state["profiles"].append({"id": "B", "name": "Sam", "zone": "left", "alarms": [{"id": "W2"}]})
    until = 4_000_000_000_000
    hub.state["alarms"] = [
        {"id": "w1", "snoozedUntilMs": until},
        {"id": "W2", "ringingUntilMs": until},
        {"id": "nap", "profileId": "P-ALEX", "isNap": True, "ringingUntilMs": until},
    ]
    await hub.push()
    await wait_for(hass, lambda: state(hass, "switch.bedussi_profile_sam_power") == "on")
    assert state(hass, "climate.bedussi_right") is None
    assert state(hass, "climate.bedussi_profile_alex") == "off"
    await hass.services.async_call(
        "climate", "turn_on", {"entity_id": "climate.bedussi_profile_alex"}, blocking=True
    )
    assert hub.commands[-1] == {"type": "setPower", "zone": "right", "isOn": True}
    for button in ("snooze", "stop"):
        await hass.services.async_call(
            "button", "press", {"entity_id": f"button.bedussi_profile_alex_{button}_alarm"}, blocking=True
        )
    assert hub.commands[-3:] == [
        {"type": "snoozeAlarm", "alarmId": "nap", "minutes": 9},
        {"type": "stopAlarm", "alarmId": "w1"},
        {"type": "stopAlarm", "alarmId": "nap"},
    ]
    alex["isPaused"] = True
    await hub.push()
    await wait_for(hass, lambda: state(hass, "climate.bedussi_right") == "heat_cool")
    assert state(hass, "switch.bedussi_profile_alex_power") is None
