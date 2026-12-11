# Product requirements

> [!NOTE]
> Agreed in interview on 2026-12-08, before anything was built.

## 1. Summary

Bedussi is a from-scratch local replacement for the Eight Sleep Pod software. It runs on the Pod hub, needs no cloud, and is controlled from a native iOS app.

It is inspired by [free-sleep](https://github.com/throwaway31265/free-sleep) (MIT licensed). We reuse free-sleep's protocol knowledge and root method, and we fix its main problems: no authentication, unpinned installs run as root, telemetry on by default, a heavy multi-runtime stack, no rollback, and no recovery after a crash.

v1 has four parts:

1. One Rust program on the hub.
2. Control of the adjustable Base and its speaker.
3. Basic, uncalibrated sleep metrics.
4. A polished SwiftUI iOS app.

Everything left out of v1 is listed in [DEFERRED.md](DEFERRED.md).

## 2. Who it is for

- One bed, shared by two people.
- The repo is public and MIT licensed. There is no support promise and no work to support other hardware in v1.

### Target hardware

- Pod 4 hub.
- Pod 5 Base with the built-in speaker. The Base and speaker have no cable to the hub and talk to it over Bluetooth. The Base does not talk to the cloud directly.

## 3. Goals

- Run the bed every night with no Eight Sleep cloud, app or subscription.
- Only paired devices can control the bed.
- A failed update or a crash never leaves the bed unusable or in a different state than before.
- The hub runs one small program instead of several runtimes.
- No telemetry of any kind.

## 4. Not in v1

Listed in full, with reasons and what unblocks each, in [DEFERRED.md](DEFERRED.md):

- Benchmarked and calibrated metrics, sleep stages, time asleep (v2).
- Apple Health export (v2).
- Sensor-driven autopilot.
- Automatic snore response (v2).
- Shortcuts and Siri actions (v2).
- Widgets and Live Activities (v2).
- Apple Watch app (no version chosen).
- Full bed control in the browser.
- Remote access away from home.
- Other Pod models and other people's setups.
- An App Store listing.
- Music streaming from the phone to the speaker.
- A single "sleep score" number.

## 5. v1 requirements

### 5.1 Bed modes

The bed supports four modes, and every feature below works in each:

- Left side only.
- Right side only.
- One sleeper across both sides (both sides follow one profile).
- Two sleepers (one profile per side).

### 5.2 Profiles

- Each side has its own profile: schedules, alarms, Base presets and sleep data.
- Each person uses the same iOS app on their own phone.
- Either paired phone can control both sides. There is no per-side lockout.

### 5.3 Temperature

- Manual temperature per side.
- On and off per side.
- Priming.
- Weekly schedules with timed temperature phases overnight.
- Hard temperature limits that no client can exceed.

### 5.4 Alarms

- Vibration alarm per side.
- Thermal wake: the bed warms gradually before the alarm time.
- Snooze and stop from the iOS app.
- Alarm sound through the speaker (see 5.6).

### 5.5 Base

- Head and feet angles.
- Flat.
- Saved presets per profile.

### 5.6 Speaker

- Volume.
- Play and stop.
- Built-in soundscapes (white noise and similar) with a sleep timer.
- Alarm sounds.

If checkpoint 1 shows the speaker cannot be driven locally, v1 ships without it and the speaker moves to [DEFERRED.md](DEFERRED.md). This is not expected to happen, because the speaker is reached over Bluetooth.

### 5.7 Metrics

Shown per night and per side, all labelled "uncalibrated":

- Time in bed.
- Bed in and out times.
- Heart rate.
- Breathing rate.
- Bed temperature.
- HRV, labelled "experimental".

v1 does not benchmark these against reference devices. That is v2. v1 must keep raw sensor data so v2 has something to tune on (see 5.8).

### 5.8 Data

- In v1 everything stays on the hub, in SQLite. No cloud.
- Two optional features use a helper container on the user's own server at home: the data logger ("deep metrics mode", built: [logger/](../logger/README.md), fed by the hub's `GET /v1/raw`) and, later, Autopilot. The hub still runs the bed without it, and data never leaves the home network. See [AUTOPILOT.md](AUTOPILOT.md).
- Nightly summaries are kept forever.
- Raw sensor data is kept on a rolling 30-day window.
- A manual full export (the SQLite file) is available for backup.

### 5.9 Hub program

One Rust program that:

- Takes over the bed-control socket (`dac.sock`) that Eight Sleep's low-level process `frank` connects to, and sends it free-sleep's known numeric commands.
- Talks to the Base and speaker over Bluetooth through BlueZ.
- Runs schedules and alarms.
- Computes the basic metrics.
- Stores data in SQLite.
- Serves the local API for the iOS app, and MQTT.

On the hub, Eight Sleep's cloud process and update services are switched off.

### 5.10 Crash recovery

- If the program crashes, it is restarted automatically.
- After any crash or restart, the hub restores the exact state from before: temperatures, schedule position, alarms, Base and speaker.
- There is no forced switch-off. The bed is not turned off because the program went down.
- While the program is down, Home Assistant sees the hub as offline (its entities turn unavailable), so it can alert.

To verify in checkpoint 1: what `frank` does on its own while our program is down (whether it holds temperature and fires alarms that were already set).

### 5.11 Security

Security gets more investment than in free-sleep. Details are worked out in design; the requirements are:

- The app finds the hub automatically on the local network (Bonjour).
- Pairing is by QR code. The Mac installer shows the first one. An already-paired phone can show one for another phone.
- After pairing, the phone keeps a secret key.
- All traffic to the hub is encrypted.
- Every request from an unpaired device is refused.
- The app works only on the home network. No relay, no open port.

### 5.12 Install

- Reuses free-sleep's root method: open the hub, connect to the serial console at 921600 baud, interrupt U-Boot, boot with `init=/bin/bash`, set the root passwords, disable Eight Sleep's update services.
- The install then runs from a Mac over SSH or serial. The hub needs no internet.
- It installs a specific signed version, never the latest code from a branch.
- Accepted: this likely voids the warranty. Undo is a firmware reset, then setting the Pod up again in the Eight Sleep app.
- The Eight Sleep subscription stays active until v1 passes its success criteria.

### 5.13 Updates and releases

- A real release pipeline: signed, version-numbered releases, hosted so clients can check for new ones.
- The iOS app checks for a new version and prompts the user. Nothing installs unless the user approves it.
- The phone downloads the release and passes it to the hub, so the hub itself never needs internet.
- The hub checks the signature before installing.
- The hub keeps the previous version and switches back by itself if the new one fails to start.

### 5.14 iOS app

- SwiftUI, iOS 26 minimum.
- Screens for everything in 5.1 to 5.7: bed mode, profiles, temperature, schedules, alarms, Base, speaker, and nightly metrics with charts (Swift Charts).
- Hub discovery and QR pairing (5.11).
- Update prompt (5.13).
- Distributed through TestFlight on the owner's developer account. Builds last 90 days.

### 5.15 Home Assistant

- A native Home Assistant integration (`custom_components/bedussi`, installed through HACS as a custom repository) talks to the hub's local API: paired like a phone, pinned to the hub's certificate, pushed by the event stream. Moved into v1 on 2026-12-09.
- Temperature, Base, speaker, alarms and presence appear as devices.
- The hub's MQTT bridge (publishing to an existing broker with auto-discovery) stays as the legacy path until the integration has replaced it on the owner's Home Assistant.

### 5.16 Admin tasks in the app

No admin web page in v1 (moved to v2 on 2026-12-09, see [DEFERRED.md](DEFERRED.md)). The iOS app's settings cover admin work:

- Hub status.
- Show a pairing QR for another phone.
- Check for and install updates.
- Logs.
- Data export.
- Restart the hub.

With no paired phone, the Mac installer shows a new pairing QR.

## 6. Success criteria

v1 is done after 14 nights in a row in a row on Bedussi alone, with the Eight Sleep app unused, and:

- No missed schedule or alarm.
- No crash that he noticed.
- Base and speaker working from the app.
- The owner's phone paired (one sleeper, one phone).
- One update and one rollback done successfully.

## 7. Risks and unknowns

- **Base and speaker protocol: decoded.** The Base is BLE GATT and the speaker is the Base over Bluetooth A2DP. The hub moved the Base and played sound itself on 2026-12-09 (see [Protocols](PROTOCOLS.md)). Some fields are still partial.
- **Debug pinout: verified on a Pod 4.** J7 pin 1 GND, pin 6 RX, pin 8 TX, the same as the Pod 3 (see [Root the hub](runbooks/root-pod4.md)).
- **`frank` while our program is down: verified safe.** With nothing serving `dac.sock` for 90 s, `frank` kept the bed as it was and reconnected as soon as something listened (cutover probe, 2026-12-08). Crash recovery (5.10) relies on this.
- **A bad hub install may need a firmware reset.**
- **HRV from bed sensors is noisy.** It is labelled experimental for that reason.
- **TestFlight builds expire after 90 days**, so the app needs a fresh build at least that often.

## 8. Plan

Five checkpoints, in this order, then the 14-night run.

1. **Root and capture.** Root the hub. Capture the Base and speaker Bluetooth traffic while Eight Sleep's software still runs. Confirm the pinout and what `frank` does on its own.
2. **Hub program.** Temperature, schedules, alarms, Base, speaker, basic metrics, crash recovery.
3. **Installer and releases.** Offline installer, signed releases, update check, rollback.
4. **iOS app.**
5. **MQTT.**

### Effort

Agent work, the user's own time and outside waits are separate clocks and are not added together.

Agent work, measured from this machine's past sessions (P50 is the typical case, P90 the slow case):

| Checkpoint | Tool calls | P50 | P90 |
|---|---|---|---|
| 1. Root and capture | 80-180 | 25 min | 50 min |
| 2. Hub program | 300-600 | 75 min | 2.9 h |
| 3. Installer and releases | 120-250 | 34 min | 64 min |
| 4. iOS app | 250-500 | 62 min | 2.4 h |
| 5. MQTT (admin page since moved to v2) | 80-160 | 25 min | 46 min |
| Total | 830-1,690 | 3.5 h | 8 h |

The figures for checkpoints 2 and 4 and for the total are extrapolated, because there are almost no past sessions that large. The tool-call counts are estimates made before any code exists, and checkpoint 1 can change them.

Owner's time, rough:

- Teardown and soldering three wires to the debug pads: about 1 to 2 hours.
- Being at the bed for the root, the Bluetooth capture and hardware tests: a few hours, spread over the checkpoints.
- Reviewing each checkpoint.
- The 14-night run.

Outside waits:

- Delivery of the FT232RL USB-serial adapter.
- 14 nights for the success criteria.
- TestFlight processing for each build.

## 9. Reference: what we know from free-sleep

Verified by reading its code:

- `frank` drives the pumps, heaters and sensors. It connects as a client to a Unix socket, `dac.sock` (on a Pod 4: `/persistent/deviceinfo/dac.sock`).
- free-sleep stops Eight Sleep's cloud process and serves that socket itself.
- Commands on the socket:

  | Command | Number |
  |---|---|
  | `HELLO` | 0 |
  | `SET_TEMP` | 1 |
  | `SET_ALARM` | 2 |
  | `ALARM_LEFT` | 5 |
  | `ALARM_RIGHT` | 6 |
  | `SET_SETTINGS` | 8 |
  | `LEFT_TEMP_DURATION` / `RIGHT_TEMP_DURATION` | 9 / 10 |
  | `TEMP_LEVEL_LEFT` / `TEMP_LEVEL_RIGHT` | 11 / 12 |
  | `PRIME` | 13 |
  | `DEVICE_STATUS` | 14 |
  | `ALARM_CLEAR` | 16 |

- Pod 4 teardown: 4 T20 Torx screws under the rubber feet. The side panels and front grille slide down about half an inch, then pull off.

### Root kit

- FT232RL USB-serial adapter, 3.3 V, USB-C.
- Three wires soldered to the hub's debug pads instead of a Tag-Connect cable.
