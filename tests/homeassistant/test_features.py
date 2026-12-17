"""Thermostat, speaker, presets, hub settings, alarms, vitals, sessions, ids, updates."""

from __future__ import annotations

import hashlib
import json
from unittest.mock import patch

from fake_hub import FakeHub
from helpers import state, wait_for
from homeassistant.core import HomeAssistant
from homeassistant.helpers import entity_registry as er
from homeassistant.setup import async_setup_component
from pytest_homeassistant_custom_component.common import MockConfigEntry

LEFT_IN = 1796845200000  # presence.sessions.left.inAt in the fake hub


async def call(hass: HomeAssistant, domain: str, service: str, entity_id: str, **data) -> None:
    await hass.services.async_call(domain, service, {"entity_id": entity_id, **data}, blocking=True)


def attrs(hass: HomeAssistant, entity_id: str) -> dict:
    return dict(hass.states.get(entity_id).attributes)


async def test_new_entities(hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry) -> None:
    # Thermostat: level -20 is 82.5 - 5.5 = 77 °F; Home Assistant shows °C here.
    assert state(hass, "climate.bedussi_profile_alex") == "heat_cool"
    assert state(hass, "climate.bedussi_right") == "off"
    left = attrs(hass, "climate.bedussi_profile_alex")
    assert left["temperature"] == 25.0  # 77 °F
    assert left["hvac_action"] == "heating"  # -32 now, going to -20
    assert left["target_level"] == -20
    assert left["friendly_name"] == "Bedussi profiles Alex"
    assert left["min_temp"] == 12.8 and left["max_temp"] == 43.3  # 55 and 110 °F

    assert state(hass, "media_player.bedussi_speaker") == "idle"
    speaker = attrs(hass, "media_player.bedussi_speaker")
    assert speaker["volume_level"] == 0.3
    assert speaker["source_list"] == ["Brown noise", "Ocean"]

    assert state(hass, "select.bedussi_base_preset") == "unknown"  # head 10 is no preset
    assert attrs(hass, "select.bedussi_base_preset")["options"] == ["Flat", "Sleep"]
    assert state(hass, "number.bedussi_hub_light") == "10"
    assert state(hass, "number.bedussi_snooze_minutes") == "9"
    assert state(hass, "switch.bedussi_daily_prime") == "off"
    assert state(hass, "time.bedussi_daily_prime_time") == "14:00:00"
    assert state(hass, "sensor.bedussi_last_prime") == "2026-12-09T22:00:00+00:00"
    assert attrs(hass, "sensor.bedussi_last_prime")["outcome"] == "skipped"
    assert state(hass, "sensor.bedussi_left_in_bed_since") == "2026-12-09T19:40:00+00:00"
    assert state(hass, "sensor.bedussi_right_in_bed_since") == "unknown"
    assert state(hass, "binary_sensor.bedussi_pod_connected") == "on"
    assert state(hass, "binary_sensor.bedussi_base_connected") == "on"
    assert state(hass, "binary_sensor.bedussi_speaker_connected") == "on"
    assert state(hass, "binary_sensor.bedussi_clock_untrusted") == "off"
    assert state(hass, "switch.bedussi_profile_alex_alarm_0700") == "on"
    alarm = attrs(hass, "switch.bedussi_profile_alex_alarm_0700")
    assert alarm["friendly_name"] == "Bedussi profiles Alex alarm 07:00"
    assert alarm["days"] == ["mon", "tue"]
    assert (alarm["ringing"], alarm["snoozing"], alarm["snoozed_until"]) == (False, False, None)
    assert attrs(hass, "switch.bedussi_profile_alex_paused")["zone"] == "left"
    assert state(hass, "update.bedussi_hub_software") == "off"
    assert attrs(hass, "update.bedussi_hub_software")["installed_version"] == "0.2.0"

    registry = er.async_get(hass)
    for entity_id in ("sensor.bedussi_left_water_temp", "sensor.bedussi_left_presence"):
        assert registry.async_get(entity_id).entity_category == "diagnostic"


async def test_new_commands(hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry) -> None:
    # 15.5 °C is 59.9 °F, level -82.
    await call(hass, "climate", "set_temperature", "climate.bedussi_right", temperature=15.5)
    await call(hass, "climate", "set_hvac_mode", "climate.bedussi_right", hvac_mode="heat_cool")
    await call(hass, "climate", "turn_off", "climate.bedussi_profile_alex")
    speaker = "media_player.bedussi_speaker"
    await call(hass, "media_player", "select_source", speaker, source="Ocean")
    await call(
        hass,
        "media_player",
        "play_media",
        "media_player.bedussi_speaker",
        media_content_id="brown-noise",
        media_content_type="music",
        extra={"minutes": 30},
    )
    await call(hass, "media_player", "volume_set", speaker, volume_level=0.42)
    await call(hass, "media_player", "media_stop", "media_player.bedussi_speaker")
    await call(hass, "select", "select_option", "select.bedussi_base_preset", option="Flat")
    await call(hass, "number", "set_value", "number.bedussi_hub_light", value=40)
    await call(hass, "switch", "turn_on", "switch.bedussi_daily_prime")
    await wait_for(hass, lambda: state(hass, "switch.bedussi_daily_prime") == "on")
    await call(hass, "time", "set_value", "time.bedussi_daily_prime_time", time="15:30")
    await call(hass, "button", "press", "button.bedussi_prime")
    await call(hass, "switch", "turn_off", "switch.bedussi_profile_alex_alarm_0700")
    assert hub.commands[:11] == [
        {"type": "setLevel", "zone": "right", "level": -82},
        {"type": "setPower", "zone": "right", "isOn": True},
        {"type": "setPower", "zone": "left", "isOn": False},
        {"type": "playSound", "id": "ocean"},
        {"type": "playSound", "id": "brown-noise", "minutes": 30},
        {"type": "setVolume", "volume": 42},
        {"type": "stopSound"},
        {"type": "moveBase", "head": 0.0, "feet": 0.0},
        {"type": "setLedBrightness", "level": 40},
        {"type": "setDailyPrime", "enabled": True, "time": {"minutes": 840}},
        {"type": "setDailyPrime", "enabled": True, "time": {"minutes": 930}},
    ]
    assert hub.commands[11] == {"type": "prime"}
    saved = hub.commands[12]["profile"]
    assert saved["alarms"][0]["isEnabled"] is False and saved["alarms"][0]["id"] == "W1"
    await wait_for(hass, lambda: state(hass, "switch.bedussi_profile_alex_alarm_0700") == "off")
    await wait_for(hass, lambda: state(hass, "select.bedussi_base_preset") == "Flat")

    await call(hass, "button", "press", "button.bedussi_right_calibrate_presence")
    assert hub.calibrated == ["right"]

    await call(hass, "number", "set_value", "number.bedussi_snooze_minutes", value=15)
    hub.state["alarms"] = [{"id": "W1", "sides": ["left"], "ringingUntilMs": 2_000_000}]
    await hub.push()
    await wait_for(hass, lambda: loaded.runtime_data.data["alarms"])
    with patch("custom_components.bedussi.button.time.time", return_value=1000.0):
        await call(hass, "button", "press", "button.bedussi_profile_alex_snooze_alarm")
    assert hub.commands[-1] == {"type": "snoozeAlarm", "alarmId": "W1", "minutes": 15}


async def test_vitals_and_sessions(
    hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry
) -> None:
    hub.points = [
        {"side": "left", "startMs": 1, "hr": 61.0, "hrQuality": 0.5, "br": 14.0, "hrv": None},
        {"side": "left", "startMs": 2, "hr": 58.4, "hrQuality": 0.8, "br": 13.2, "hrv": 47.0},
        {"side": "right", "startMs": 2, "hr": None, "br": None, "hrv": None},
    ]
    hub.sessions = [
        {
            "id": 12,
            "who": "left",
            "kind": "night",
            "date": "2026-12-09",
            "inMs": 1796770800000,
            "outMs": 1796799600000,
            "inBedMs": 27360000,
            "exits": 1,
            "exitMs": 480000,
            "summary": {
                "hr": {"avg": 58.3, "low": 54.0, "high": 63.1, "coverage": 0.92},
                "br": {"avg": 14.1, "low": 12.9, "high": 15.4, "coverage": 0.85},
                "hrv": None,
            },
        },
        {"id": 11, "who": "bed", "kind": "night", "inMs": 1, "outMs": 2, "inBedMs": 1},
    ]
    metrics = loaded.runtime_data.metrics
    metrics.refresh_sessions_soon()
    await metrics.async_refresh()
    await hass.async_block_till_done()

    assert state(hass, "sensor.bedussi_left_heart_rate") == "58.4"
    assert attrs(hass, "sensor.bedussi_left_heart_rate")["quality"] == 0.8
    assert state(hass, "sensor.bedussi_left_breath_rate") == "13.2"
    assert state(hass, "sensor.bedussi_left_hrv") == "47.0"
    assert state(hass, "sensor.bedussi_right_heart_rate") == "unknown"

    assert state(hass, "sensor.bedussi_left_last_heart_rate") == "58.3"
    assert attrs(hass, "sensor.bedussi_left_last_heart_rate")["low"] == 54.0
    assert state(hass, "sensor.bedussi_left_last_hrv") == "unknown"
    assert state(hass, "sensor.bedussi_left_last_time_in_bed") == "7.6"  # 456 min, in hours
    assert state(hass, "sensor.bedussi_left_last_exits") == "1"
    assert attrs(hass, "sensor.bedussi_left_last_exits")["minutes_out"] == 8.0
    assert state(hass, "sensor.bedussi_left_last_in_bed") == "2026-12-08T23:00:00+00:00"
    assert state(hass, "sensor.bedussi_left_last_out_of_bed") == "2026-12-09T07:00:00+00:00"
    # The right side only has the one-sleeper session.
    assert state(hass, "sensor.bedussi_right_last_time_in_bed") == "0.0"

    # A session closing on the hub fetches sessions again.
    hub.sessions = []
    hub.state["presence"]["sessions"]["left"] = None
    await hub.push()
    await wait_for(hass, lambda: state(hass, "sensor.bedussi_left_in_bed_since") == "unknown")
    await metrics.async_refresh()
    await hass.async_block_till_done()
    assert state(hass, "sensor.bedussi_left_last_heart_rate") == "unknown"


async def test_uuid_ids_renamed(hass: HomeAssistant, hub: FakeHub, entry: MockConfigEntry) -> None:
    """Entities registered under the hub's UUIDs move to named ids; renamed ones stay."""
    entry.add_to_hass(hass)
    registry = er.async_get(hass)
    node = f"bedussi_{hub.fingerprint[:12]}"
    old_preset = "bed00000_0000_4000_8000_000000000002"
    registry.async_get_or_create(
        "button", "bedussi", f"{node}_base_preset_{old_preset}",
        suggested_object_id=f"bedussi_base_preset_{old_preset}", config_entry=entry,
    )
    registry.async_get_or_create(
        "switch", "bedussi", f"{node}_profile_p_alex_away",
        suggested_object_id="bedussi_profile_p_alex_away", config_entry=entry,
    )
    registry.async_get_or_create(
        "switch", "bedussi", f"{node}_profile_p_alex_paused",
        suggested_object_id="my_own_name", config_entry=entry,
    )
    assert await hass.config_entries.async_setup(entry.entry_id)
    await hass.async_block_till_done()
    assert state(hass, "button.bedussi_base_preset_sleep") == "unknown"
    assert registry.async_get(f"button.bedussi_base_preset_{old_preset}") is None
    assert state(hass, "switch.bedussi_profile_alex_away") == "off"
    assert state(hass, "switch.my_own_name") == "off"


async def test_profiles_sharing_a_name(
    hass: HomeAssistant, hub: FakeHub, entry: MockConfigEntry
) -> None:
    hub.state["profiles"] = [
        {"id": "P-1", "name": "Robin", "zone": "left", "isPaused": False, "isAway": False},
        {"id": "P-2", "name": "Robin", "zone": "right", "isPaused": True, "isAway": False},
    ]
    entry.add_to_hass(hass)
    assert await hass.config_entries.async_setup(entry.entry_id)
    await hass.async_block_till_done()
    assert state(hass, "switch.bedussi_profile_robin_left_paused") == "off"
    assert state(hass, "switch.bedussi_profile_robin_right_paused") == "on"
    name = attrs(hass, "switch.bedussi_profile_robin_right_paused")["friendly_name"]
    assert name == "Bedussi profiles Robin (right) paused"


async def test_update_install(
    hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry, no_github
) -> None:
    binary = b"\x7fELF fake hub binary"
    manifest = {
        "version": "0.3.0",
        "file": "bedussi-hub-0.3.0-aarch64-unknown-linux-musl",
        "size": len(binary),
        "sha256": hashlib.sha256(binary).hexdigest(),
        "notes": "Faster presence.",
    }
    raw = json.dumps(manifest).encode()
    files = {"https://x/manifest.json": raw, f"https://x/{manifest['file']}": binary}

    async def download(session, url, limit, timeout=30):
        return files[url]

    assert await async_setup_component(hass, "homeassistant", {})
    no_github.return_value = ("https://x/manifest.json", f"https://x/{manifest['file']}")
    with (
        patch("custom_components.bedussi.update._download", side_effect=download),
        patch("custom_components.bedussi.update.asyncio.sleep"),
    ):
        await hass.services.async_call(
            "homeassistant", "update_entity", {"entity_id": "update.bedussi_hub_software"},
            blocking=True,
        )
        assert state(hass, "update.bedussi_hub_software") == "on"
        assert attrs(hass, "update.bedussi_hub_software")["latest_version"] == "0.3.0"
        await call(hass, "update", "install", "update.bedussi_hub_software")
    assert hub.package == binary
    assert hub.installed_manifest == manifest
    await wait_for(hass, lambda: state(hass, "update.bedussi_hub_software") == "off")
    assert attrs(hass, "update.bedussi_hub_software")["installed_version"] == "0.3.0"


def test_versions() -> None:
    from custom_components.bedussi.update import is_newer

    assert is_newer("0.2.0", "0.1.0")
    assert is_newer("0.2.0-nightly.20261210", "0.1.0")
    assert is_newer("0.2.0", "0.2.0-nightly.20261210")
    assert not is_newer("0.1.0", "0.1.0")
    assert not is_newer("0.1.0", "0.1.0-dev.g8860200"), "a dev build only takes a higher x.y.z"
    assert is_newer("0.2.0", "0.1.0-dev.g8860200")


async def test_alarm_session(hass: HomeAssistant, hub: FakeHub, loaded: MockConfigEntry) -> None:
    """An alarm switch says whether its alarm rings now or is snoozed."""
    entity = "switch.bedussi_profile_alex_alarm_0700"
    hub.state["alarms"] = [{"id": "w1", "sides": ["left"], "ringingUntilMs": 4_000_000_000_000}]
    await hub.push()
    await wait_for(hass, lambda: attrs(hass, entity)["ringing"] is True)
    assert attrs(hass, entity)["snoozing"] is False
    hub.state["alarms"] = [{"id": "W1", "sides": ["left"], "snoozedUntilMs": 4_000_000_000_000}]
    await hub.push()
    await wait_for(hass, lambda: attrs(hass, entity)["snoozing"] is True)
    assert attrs(hass, entity)["ringing"] is False
    assert attrs(hass, entity)["snoozed_until"] == "2096-10-02T07:06:40+00:00"
