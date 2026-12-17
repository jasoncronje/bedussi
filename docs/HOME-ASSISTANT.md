# Home Assistant

Bedussi has its own Home Assistant integration. Home Assistant talks to the
hub directly over your network, the same way the app does: paired once with
a code, then the hub pushes every change. You get temperature, the Base, the
speaker, alarms, profiles and presence, ready for dashboards and
automations. No MQTT broker, and nothing goes through the internet.

The older MQTT bridge still works; see [MQTT (legacy)](#mqtt-legacy).

## What you need

- Home Assistant 2025.1 or later, with [HACS](https://hacs.xyz).
- The Bedussi hub installed (`tools/hub/install.sh`).
- A Mac with this repository and SSH access to the hub, to print a pairing
  code (`tools/hub/pair.sh`).

## Install

1. In Home Assistant, open **HACS** → ⋮ (top right) → **Custom repositories**.
2. Repository `https://github.com/jasoncronje/bedussi`, type **Integration**,
   **Add**.
3. Find **Bedussi** in HACS, **Download**, then restart Home Assistant
   (Settings → System → ⏻ → Restart).

Without HACS: copy `custom_components/bedussi` from this repository into
the `custom_components` folder of your Home Assistant configuration, then
restart.

## Pair

1. On the Mac, print a code:

   ```sh
   tools/hub/pair.sh
   ```

   The last line reads
   `Address 192.168.1.50:8790 · code 123456 · check A1B2 C3D4`.
   The code works once and expires after 10 minutes.
2. In Home Assistant: Settings → Devices & services → **Add integration** →
   **Bedussi**.
3. Type the address (`192.168.1.50`) and keep port `8790`.
4. The next screen shows the hub's name and a **check**. Compare it with the
   check `pair.sh` printed. Only if they match, type the 6-digit code and
   submit. If they differ, stop: something else answered at that address.

Home Assistant now trusts that hub's certificate and nothing else. It shows
up on the hub as a paired device called *Home Assistant* (Settings → Hub →
Devices in the app).

Five wrong codes in a row void every outstanding short code; run `pair.sh`
again for a new one.

### When the hub's address changes

Settings → Devices & services → Bedussi → ⋮ → **Reconfigure**, and type the
new address. It must be the same hub (the same certificate). Adding the hub
again also updates the address.

The hub advertises itself over mDNS as `_bedussi._tcp`
([API.md](API.md#discovery-bonjour)). The integration does not use it yet:
it has no zeroconf step, and does not follow an address change by itself.

### When Home Assistant has to pair again

If the *Home Assistant* device is removed on the hub (from the app), the hub
refuses Home Assistant's token. The entities turn unavailable and the
Bedussi entry asks for attention under Settings → Devices & services
(**Reconfigure**). Run `pair.sh`, check that it prints the same check value
as before, and type the new code.

## What shows up

Each running profile gets one thermostat, level, power switch and pair of alarm buttons. A `both` profile controls the whole bed. With two sleepers, each set follows its profile ID when the sleepers swap sides.

Paused and Away profiles keep their schedule editors. Their live controls disappear. Unassigned sides retain power, level and climate controls. Sensors and calibration always refer to physical sides.

For a shared bed, power reads on if either side runs. The thermostat and level use the left controller unless only the right side runs.

**Bedussi left side** and **Bedussi right side**

| Entity | Type | |
|---|---|---|
| Current level | sensor | Where the bed is now |
| Bed temperature | sensor, °C | |
| Water temperature | sensor, °C | Diagnostic |
| Presence | sensor: In bed, Out of bed | Diagnostic. From the bed's sensors, uncalibrated. Unknown while the hub can't tell |
| Occupied | binary sensor (occupancy) | The same, as on/off |
| In bed since | timestamp | When the session open now started; unknown out of bed |
| Heart rate, Breathing rate, HRV | sensor (bpm, breaths/min, ms) | Live, from the hub's newest 10 s window in the last minute; unknown out of bed. Polled every 30 s. Uncalibrated; the `quality` attribute is 0 to 1 |
| Last night heart rate, breathing rate, HRV | sensor | The last closed session's averages; `low` and `high` (10th and 90th percentiles) and `coverage` as attributes. A one-sleeper session counts for both sides |
| Last night time in bed, times up, in bed, out of bed | sensor | The same session: hours in bed, how often you got up (and `minutes_out`), when it started and ended |
| Presence calibration stale | binary sensor (problem) | On when the empty-bed baseline is over 7 days old. Presence still works; the bed needs to be empty for a while, or press Recalibrate presence |
| Recalibrate presence | button (config) | "This side is empty now": a new baseline. Only press it with nobody on that side |
| Stage | sensor: Off, Bedtime, Night, Dawn, Alarm, Nap | What the profile on this side runs now: the night's stage, `alarm` from the alarm's warm-up until it stops ringing (a snooze counts), `nap` during a nap; `off` otherwise (no night, profile paused or away, clock not trusted, shadow mode). `profile` and `profile_id` attributes name the profile running it. Needs a hub with `profileStages` (after 2026-12-10); unknown on older hubs |
| Next alarm | timestamp | The next alarm of the profile on this side (a snooze counts). Needs a hub with `nextAlarmsMs` (after 2026-12-09) |
| Alarm ringing | binary sensor | |

**Bedussi** (the hub)

| Entity | Type | |
|---|---|---|
| Room temperature, Room humidity | sensor | |
| Water level | sensor, % | The tank |
| Water tank | binary sensor (problem) | On when the tank needs water |
| Needs priming | binary sensor (problem) | |
| Priming | binary sensor | |
| Prime | button | Primes now. Control mode only |
| Daily prime, Daily prime time | switch, time | Prime once a day at that time (bed's time zone) |
| Last prime | timestamp | The last daily prime; `outcome` (ran, skipped, failed) and `reason` attributes |
| Snooze length | number (config), 1–30 min | How long Snooze alarm snoozes; kept in Home Assistant. 9 by default |
| Hub light | number (config), % | The hub's light. The hub keeps it across reboots |
| Hub software | update | The hub's version, and the newest release on its channel (checked on GitHub every 6 hours). Install downloads it, checks its size and SHA-256, and hands it to the hub, which checks the signature and goes back by itself if it doesn't come up. A development build is only offered a higher x.y.z |
| Pod connected, Clock problem | binary sensor (diagnostic) | The Pod's controller is talking to the hub; the hub's clock is not trusted, so nothing scheduled runs (`reason` attribute) |
| Mode | sensor (diagnostic) | `control` when Bedussi runs the bed, `shadow` when Eight Sleep's software does |

**Bedussi Base**: Head and Feet (numbers, in the Eight Sleep app's units),
Preset (a select: picks one; shows the one the Base is at, else unknown), a
button per preset, Moving, and Connected (diagnostic).

**Bedussi speaker**: a media player (soundscapes as sources, volume, stop;
`play_media` takes a soundscape id or name and an optional sleep timer,
`extra: {minutes: 30}`), Volume and Sound (the older number and select), and
Connected (diagnostic).

**Bedussi profiles**:

| Entity | Type | |
|---|---|---|
| `<name>` | climate | Heat/cool or Off. The nominal target in °F equals 82.5 + level × 0.275. |
| `<name> level` | number | Target from −100 to 100, within hub limits. |
| `<name> power` | switch | Turns heating or cooling on or off. |
| `<name> stop alarm` | button | Stops this sleeper’s ringing or snoozed alarms, including naps. With no active alarm, it does nothing. |
| `<name> snooze alarm` | button | Snoozes this sleeper’s ringing alarms for the configured interval. |
| `<name> paused`, `<name> away` | switch | Per profile; a `zone` attribute (`left`, `right` or `both`). The profile that runs a side is the one there that is not paused |
| `<name> bedtime level`, `night level`, `dawn level` | number, −100 to 100 | Per profile: the level each stage of the night sets, the same scale as Temperature level. Limited to the hub's limits |
| `<name> alarm 07:00` | switch | Per alarm, on or off; `time`, `days`, `vibrates`, `sound` attributes, and `ringing` (rings now), `snoozing` and `snoozed_until` (when it rings again) |
| `<name> alarm 07:00 time` | time | Per alarm: changes that alarm's time in place (the same alarm, on/off and days kept) |

Two profiles with the same name get their zone added. Each schedule edit saves the
whole profile through the hub, as the app does, so the app shows it at once.

Profiles, presets and alarms come and go with the app: a new one gets its
entities at once, a deleted one loses them.

Entity ids start with `bedussi_`, for example `climate.bedussi_profile_alex`,
`number.bedussi_profile_alex_level`, `switch.bedussi_profile_alex_power`,
`binary_sensor.bedussi_left_occupancy`, `switch.bedussi_profile_alex_away`,
`switch.bedussi_profile_alex_alarm_0700`, `button.bedussi_base_preset_sleep`,
`sensor.bedussi_left_stage`, `number.bedussi_profile_alex_night_level`,
`time.bedussi_profile_alex_alarm_0700_time`.
Profile, preset and alarm ids follow the name (and an alarm's time) they had
when they were added and keep it after a rename or a new time: an alarm moved
from 07:00 to 06:45 stays `switch.bedussi_profile_alex_alarm_0700` and
`time.bedussi_profile_alex_alarm_0700_time`; only its name shows 06:45.

Unique ids (what dashboards and displays that bind by registry id use) never
change: `<node>_<key>`, where `<node>` is `bedussi_` plus the first 12
characters of the hub's certificate SHA-256, and `<key>` is for example
`left_stage`, `profile_<profile id>_night_level` (`bedtime`, `night`,
`dawn`), `profile_<profile id>_alarm_<alarm id>` (the switch) and
`profile_<profile id>_alarm_<alarm id>_time`, with ids lower case and
anything but `a-z0-9` as `_`. The side, hub and Base ids are the ones the MQTT
bridge used, so automations keep working after a move (see below). Earlier
versions of the integration named profiles and presets by their UUIDs; those
ids move to the named ones once, unless you renamed them.

## Rules

Commands from Home Assistant go through the same checks as the app's:

- In **shadow mode** the hub only reads, so temperature, power and alarm
  commands are refused. The Base, speaker and profile entities (switches,
  stage levels, alarm times) still work: the hub stores them and runs them
  once it controls the bed.
- **One active profile per side.** Turning a profile's *paused* switch off
  is refused if another active profile already has that side; pause that one
  first.
- Levels are kept within the hub's limits, like in the app.

A refused command shows an error in Home Assistant with the hub's reason
(in an automation, in its trace), and the entity keeps its real state.

## When the hub is down

Home Assistant keeps a connection open to the hub and gets each change as
it happens. If the hub stops or drops off the network, every Bedussi entity
turns **unavailable** at once (or within 45 seconds if the network just goes
quiet). Home Assistant tries again after 1 second, then 2, 4… up to once a
minute, and the entities come back as soon as the hub answers. An
automation on that is the way to be told:

```yaml
automation:
  - alias: Bedussi is down
    triggers:
      - trigger: state
        entity_id: sensor.bedussi_mode
        to: unavailable
        for: "00:05:00"
    actions:
      - action: notify.notify
        data:
          message: The Bedussi hub is offline.
```

The bed keeps its temperature while the program is down.

## Example automations

Warm Alex's side when they get into bed after 22:00:

```yaml
automation:
  - alias: Warm the left side at bedtime
    triggers:
      - trigger: state
        entity_id: binary_sensor.bedussi_left_occupancy
        to: "on"
        for: "00:02:00"
    conditions:
      - condition: time
        after: "22:00:00"
    actions:
      - action: number.set_value
        target:
          entity_id: number.bedussi_profile_alex_level
        data:
          value: 20
```

Set Alex's profile to Away when the phone leaves home:

```yaml
automation:
  - alias: Alex away
    triggers:
      - trigger: state
        entity_id: person.alex
        to: not_home
        for: "02:00:00"
    actions:
      - action: switch.turn_on
        target:
          entity_id: switch.bedussi_profile_alex_away
```

Make Alex's nights a little warmer:

```yaml
action: number.set_value
target:
  entity_id: number.bedussi_profile_alex_night_level
data:
  value: -10
```

Move Alex's weekday alarm:

```yaml
action: time.set_value
target:
  entity_id: time.bedussi_profile_alex_alarm_0700_time
data:
  time: "06:45:00"
```

Check Settings → Entities for the exact ids.

## Migrate side controls to profiles

Install the updated hub and integration together. The integration moves one registry entry per control to the profile ID when the destination is free. For a shared bed it prefers the left entry and removes the duplicate. It migrates global buttons only when one sleeper runs. It removes the old global buttons in all other cases. No aliases remain.

Registry changes do not rewrite YAML. Find the new IDs in Home Assistant before you update scripts, automations, scenes and dashboards. For Alex on both sides, use these replacements.

| Old ID | New ID |
|---|---|
| `switch.bedussi_left_power`, `switch.bedussi_right_power` | `switch.bedussi_profile_alex_power` |
| `climate.bedussi_left`, `climate.bedussi_right` | `climate.bedussi_profile_alex` |
| `number.bedussi_left_level`, `number.bedussi_right_level` | `number.bedussi_profile_alex_level` |
| `button.bedussi_stop_alarm` | `button.bedussi_profile_alex_stop_alarm` |
| `button.bedussi_snooze_alarm` | `button.bedussi_profile_alex_snooze_alarm` |

For two sleepers, replace each side with its owner. To stop both alarms, target both stop buttons. To skip an upcoming wake, turn off power. Stop alone only affects active alarms.

## Moving from MQTT

1. Turn the bridge off: `{"enabled": false}` to `PUT /v1/mqtt` (below).
2. In Home Assistant, delete the five MQTT Bedussi devices (Settings →
   Devices, each device → ⋮ → Delete), so their entity ids are free.
3. Install and pair the integration as above. Use the migration table above for manual controls.
   Profile and preset entities are named by name now
   (`switch.bedussi_profile_alex_away`, not the profile's UUID); update
   automations that used those.

If both run at once, the integration's entities get a `_2` suffix.

What's different: the MQTT *Last command error* sensor is gone (a refused
command now fails visibly where it was sent), and there are two new
entities, *Water level* and *Needs priming*.

## For developers

The integration is in `custom_components/bedussi`; it uses the hub's API
([API.md](API.md)): `POST /v1/pair`, `GET /v1/state`, `GET /v1/events` and
`POST /v1/commands`. Tests run against a fake hub with its own certificate:

```sh
python3.14 -m venv .venv && .venv/bin/pip install -r tests/homeassistant/requirements.txt
.venv/bin/python -m pytest tests/homeassistant
```

CI (`.github/workflows/home-assistant.yml`) also runs hassfest and the HACS
check.

## MQTT (legacy)

The hub can still publish to an MQTT broker with Home Assistant discovery.
It will be removed once the integration has replaced it. Topics, payloads
and settings are in [API.md](API.md#mqtt).

It needs the **MQTT** integration and a broker (the **Mosquitto broker**
add-on, with its own login for Bedussi). MQTT is off until you give the hub
a broker, from a paired device:

```sh
curl --cacert hub.pem -H "Authorization: Bearer $TOKEN" \
  -X PUT https://192.168.1.50:8790/v1/mqtt \
  -d '{"enabled":true,"host":"192.168.1.60","port":1883,"username":"bedussi","password":"…"}'
```

`192.168.1.50` is the hub and `192.168.1.60` the broker in this example.
`GET /v1/mqtt` shows `"status": {"state": "connected"}` when it works, or
`error` with a `lastError`. For TLS, add `"tls": true` (port 8883) and the
broker's CA as PEM in `caCert`; `host` must then be the name on the broker's
certificate. The password stays on the hub and is never shown again.

The bridge shows the same entities as the integration, minus *Water level*
and *Needs priming*, plus *Last command error*. `{"enabled": false}` turns
it off.
