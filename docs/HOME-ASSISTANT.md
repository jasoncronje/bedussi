# Home Assistant

Bedussi shows your bed in Home Assistant through MQTT. Once it's set up, the
bed appears on its own (MQTT discovery): temperature, the Base, the speaker,
alarms, profiles and presence, ready for dashboards and automations. Nothing
goes through the internet.

## What you need

- Home Assistant with the **MQTT** integration set up.
- An MQTT broker on your network. The usual one is the **Mosquitto broker**
  add-on (Settings → Add-ons). Give Bedussi its own login: in the add-on's
  configuration, or as a Home Assistant user.
- The Bedussi hub installed and paired with the app.

## Turn it on

MQTT is off until you give the hub a broker. Send the settings to the hub's
API from a paired device (the app's settings screen for this is not built
yet):

```sh
curl --cacert hub.pem -H "Authorization: Bearer $TOKEN" \
  -X PUT https://192.168.1.50:8790/v1/mqtt \
  -d '{"enabled":true,"host":"192.168.1.60","port":1883,"username":"bedussi","password":"…"}'
```

`192.168.1.50` is the hub and `192.168.1.60` the broker in this example.
Then check the link:

```sh
curl … https://192.168.1.50:8790/v1/mqtt
```

`"status": {"state": "connected"}` means it worked. `error` comes with a
`lastError` such as `wrong username or password` or `Connection refused`.
The hub keeps trying every minute or so until it gets through.

The password is stored on the hub only (on its card, readable by Bedussi
alone). It is never shown again, not in the API and not in the logs.

### TLS

For a broker on port 8883 with TLS, add `"tls": true`. If the broker uses
your own certificate authority (the usual case at home), also send that CA
certificate as PEM in `caCert`:

```sh
jq -n --rawfile ca ca.crt '{tls: true, port: 8883, caCert: $ca}' \
  | curl … -X PUT https://192.168.1.50:8790/v1/mqtt -d @-
```

`host` must then be the name on the broker's certificate.

### Turn it off

`{"enabled": false}`. Home Assistant shows the bed as unavailable. To remove
it from Home Assistant as well, delete the Bedussi devices under Settings →
Devices.

## What shows up

Five devices, each with its entities:

**Bedussi left side** and **Bedussi right side**

| Entity | Type | |
|---|---|---|
| Temperature level | number, −100 to 100 | The side's set point, as in the app (−10 to +10 there) |
| Power | switch | Heating or cooling on or off |
| Current level | sensor | Where the bed is now |
| Water temperature, Bed temperature | sensor, °C | |
| Presence | sensor: `in`, `out`, `unknown` | From the bed's sensors. May lag up to 2 minutes |
| Occupied | binary sensor (occupancy) | The same, as on/off; unknown when presence is |
| Presence calibration stale | binary sensor (problem) | On when the empty-bed baseline is over 7 days old. Presence still works; the bed needs to be empty for a while, or press "Bed is empty, calibrate now" in the app |
| Next alarm | timestamp | The next alarm of the profile on this side (a snooze counts) |
| Alarm ringing | binary sensor | |

**Bedussi** (the hub)

| Entity | Type | |
|---|---|---|
| Room temperature, Room humidity | sensor | |
| Water tank | binary sensor (problem) | On when the tank needs water |
| Priming | binary sensor | |
| Stop alarm, Snooze alarm | button | Snooze is 9 minutes |
| Mode | sensor | `control` when Bedussi runs the bed, `shadow` when Eight Sleep's software does |
| Last command error | sensor | Why the hub refused the last command from Home Assistant |

**Bedussi Base**: Head and Feet (numbers, in the Eight Sleep app's units),
Moving, and a button per preset.

**Bedussi speaker**: Volume, and Sound (Off or a soundscape).

**Bedussi profiles**: per profile, a *paused* switch and an *away* switch.

Profiles and presets come and go with the app: a new profile gets its
switches, a deleted one loses them.

## Rules

Commands from Home Assistant go through the same checks as the app's:

- In **shadow mode** the hub only reads, so temperature, power and alarm
  commands are refused. The Base, speaker and profile switches still work.
- **One active profile per side.** Turning a profile's *paused* switch off
  is refused if another active profile already has that side; pause that one
  first. The switch stays as it was and *Last command error* says why.
- Levels are kept within the hub's limits, like in the app.

## When the hub is down

The hub tells the broker in advance what to say if it disappears (MQTT's
"last will"). If Bedussi stops or loses the network, every Bedussi entity
turns **unavailable** within about a minute and a half at most, usually at
once. An automation on that is the way to be told:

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

The bed keeps its temperature while the program is down, and the hub puts
everything back when it restarts.

When Home Assistant restarts, the hub sends everything again, so nothing
needs to be set up twice.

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
          entity_id: number.bedussi_left_level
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
          entity_id: switch.bedussi_profile_<id>_away
```

Entity ids start with `bedussi_` followed by the names above; check
Settings → Entities for the exact ones.

## For developers

Topics, payloads and the API are in [API.md](API.md#mqtt).
