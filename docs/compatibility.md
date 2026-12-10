# Compatibility

What Bedussi has been tested on so far. It is early, and everything below comes from one bed. If yours differs, check here before you open the hub.

| Mark | Meaning |
|---|---|
| ✅ | Tested on real hardware |
| 🟡 | Built, but not yet checked on a real bed |
| ❓ | Not tested. Might work. |
| 🔜 | Not built yet |
| ❌ | Not compatible |

## Pods

| Pod | Status | Notes |
|---|---|---|
| Pod 1 | ❌ | No known way to root it. |
| Pod 2 | ❌ | No known way to root it. |
| Pod 3 | ❓ | free-sleep roots it the same way, but Bedussi hasn't been tried on one. The free-sleep migration refuses it (frank uses another socket). |
| Pod 4 | ✅ | The hub everything below was tested on. |
| Pod 5 | ❓ | Not tried. free-sleep supports it. |
| Pod 6 | ❓ | Not tried. |

**The tested hub:** Pod 4, model 10504, Control Board 830-00067-00 REV-11 (HW G09), Eight Sleep firmware *Eight Layer 4.0.28*, tested 2026-12-08 and 2026-12-09.

> [!NOTE]
> Eight Sleep changes boards and firmware without notice. A different board revision may have the serial pads elsewhere, and newer firmware may behave differently. The [root guide](runbooks/root-pod4.md) shows how to check before you change anything.

## Add-ons

| Add-on | Status | Notes |
|---|---|---|
| Pod 5 Base (adjustable) | ✅ | The hub moves head and feet over Bluetooth. |
| Base speaker | ✅ | The hub plays its own soundscapes on it. |
| No Base | ❓ | Temperature control doesn't need it, but this setup hasn't been tried. |

## Features

| Feature | Status | Notes |
|---|---|---|
| Root over the serial console | ✅ | [Root the hub, steps 1–11](runbooks/root-pod4.md) |
| Block firmware updates | ✅ | [Root the hub, step 12](runbooks/root-pod4.md#12-block-firmware-updates) |
| Watch the bed while Eight Sleep runs it (shadow mode) | ✅ | Live state from the hub's own sensors |
| Run the bed from Bedussi (control mode) | ✅ | Temperature per side, switching back and forth with one script. See [Install, step 4](install.md#4-hand-the-bed-to-bedussi). |
| Bed keeps its state if Bedussi stops | ✅ | Held for 90 s with nothing in control |
| Profiles and nightly temperature schedules | ✅ | Run on the hub, no phone needed |
| Move the Base, presets | ✅ | |
| Soundscapes and volume | ✅ | Brown, pink, white noise and ocean |
| Pair phones by QR code or by hand | ✅ | [Pair the app, step 1](pair.md#1-show-a-pairing-code) |
| Moving from free-sleep, and back | 🟡 | [Moving from free-sleep](migrating-from-free-sleep.md), with its settings and health history. Pod 4 only; the history import is tested on fixtures, not yet on a free-sleep hub. |
| Daily prime | 🟡 | [Daily prime](notes/daily-prime.md) |
| Tap gestures on the cover | 🟡 | [Tap gestures](TAPS.md) |
| Alarms (vibration) | 🔜 | Protocol decoded, not on the hub yet |
| Presence and sleep tracking | 🔜 | Detector built and tested on recordings. See [Presence](PRESENCE.md) and [Sleep sessions](SESSIONS.md). |
| Import Eight Sleep history | 🟡 | [Import](IMPORT.md) |
| Home Assistant (over MQTT) | 🟡 | [Home Assistant](HOME-ASSISTANT.md). Tested against a local Mosquitto, not yet with a real Home Assistant |

## Computer and phone

| Device | Status | Notes |
|---|---|---|
| macOS (rooting and installing) | ✅ | |
| Linux (rooting and installing) | ❓ | Not tried. Most steps should work. |
| iPhone app, iOS 26 or later | ✅ | |
| Android app | 🔜 | Not supported yet. Coming later. |
| Apple Watch app | 🔜 | Not supported yet. Coming later. |

## Tell us

Tried Bedussi on a different Pod, board revision or firmware? [Open an issue](https://github.com/jasoncronje/bedussi/issues) with your model number, board revision and what worked.
