# Deferred

Things we decided to leave out of v1. Each entry says what it is, why it waits, and what would unblock it.

## Sensor-driven autopilot

- **What:** automatic overnight temperature changes driven by sleep stage or body temperature, like Eight Sleep's Autopilot.
- **Why deferred:** it depends on sleep metrics that have not been validated yet.
- **Unblocked by:** metrics passing the [PRD](PRD.md)'s accuracy targets on held-out nights.
- **v1 instead:** manual per-side temperature and weekly schedules with timed temperature phases.
- **Design notes:** [AUTOPILOT.md](AUTOPILOT.md).

## Bed control driven by presence

- **What:** acting on in-bed / out-of-bed: start cooling when someone gets in, turn a side off when they leave, stop or skip an alarm once they're up, pause a schedule on an empty bed.
- **Why deferred:** presence is uncalibrated in v1, and a wrong reading could wake or chill someone. See [PRESENCE.md](PRESENCE.md).
- **Unblocked by:** presence passing its validation (bed in/out within 5 minutes, no false nights).
- **v1 instead:** presence feeds metrics and sessions only; schedules and alarms run on the clock.

## Support for other Pod models and other people's setups

- **What:** testing and support for hardware other than a Pod 4 hub with a Pod 5 Base.
- **Why deferred:** v1 targets one bed to keep the reverse-engineering scope small. The repo is public and MIT licensed, with no support promise.
- **Unblocked by:** v1 passing its success criteria, plus someone with other hardware to test on.

## Automatic snore response (v2)

- **What:** the Base raises the head automatically when snoring is detected.
- **Why deferred:** needs reliable snore detection on top of Base control, which v1 has to deliver first.
- **Unblocked by:** v1 Base control working, plus a snore signal we trust.
- **v1 instead:** manual Base control and saved presets.

## Deep metrics mode (v2)

- **What:** an optional helper in a Docker container on the user's server that pulls the hub's full raw sensor stream (about 650 MB a day), stores all of it and aggregates it.
- **Why deferred:** full raw data doesn't fit on the hub (838 MB free on the card), and v1's presence and sessions need only per-second summaries. See [notes/storage.md](notes/storage.md).
- **Unblocked by:** v1 shipping with basic onboard storage.
- **v1 instead:** basic mode: per-second summaries and nightly results in SQLite on the hub, kept for a limited window.

## Shortcuts and Siri actions (v2)

- **What:** App Intents for setting temperature, running a Base preset and starting a soundscape from Shortcuts or Siri.
- **Why deferred:** Home Assistant is the v1 automation path.
- **Unblocked by:** the v1 iOS app shipping.

## Apple Watch app (version not decided)

- **What:** a watchOS app or complication for controlling the bed.
- **Why deferred:** not needed for v1, and no version has been chosen for it.
- **Unblocked by:** a decision on which version it belongs to.

## Remote access away from home

- **What:** controlling the bed when the phone is not on the home Wi-Fi.
- **Why deferred:** it needs a relay or an open port, and both add risk. A personal VPN already works.
- **Unblocked by:** a need the VPN route doesn't cover.

## Custom Home Assistant integration (v2)

- **What:** a native Home Assistant integration that talks to the hub's local API.
- **Why deferred:** v1 covers Home Assistant through MQTT with auto-discovery.
- **Unblocked by:** v1 MQTT shipping, plus something MQTT can't express well.

## Widgets and Live Activities (v2)

- **What:** Home Screen and Lock Screen widgets (bed temperature, last night's sleep) and Live Activities.
- **Why deferred:** v1 keeps the app to its core screens. Live Activities also can't update all night without a push server.
- **Unblocked by:** the v1 iOS app shipping.

## Benchmarked and calibrated metrics (v2)

- **What:** tuning and scoring the sleep metrics against reference devices: the Polar H10 for heart rate, HRV and breathing, and the Apple Watch for sleep stages. Includes recording the H10 from the iOS app on calibration nights, the partner-side leak test, and a baseline of Eight Sleep's own scores.
- **Pass marks**, scored over 14+ nights not used for tuning:
  - Heart rate within 2 bpm on average.
  - HRV (RMSSD over 5-minute windows) correlation of 0.8 or more.
  - Breathing within 1 breath/min.
  - Sleep-stage agreement with the Watch of kappa 0.5 or more.
  - Bed in/out times within 5 minutes.
- **Why deferred:** v1 focuses on a working baseline. The Apple Watch already covers nightly sleep tracking in the meantime.
- **Unblocked by:** v1 running nightly and keeping raw sensor data, so tuning has data to work with.
- **v1 instead:** basic metrics, shown as uncalibrated.

## Sleep stages and time asleep (v2)

- **What:** light, deep and REM staging, and time asleep as distinct from time in bed.
- **Why deferred:** staging misleads without calibration against the Watch.
- **Unblocked by:** the v2 calibration work above.
- **v1 instead:** time in bed, bed in/out times, heart rate, breathing rate, bed temperature, and an experimental HRV figure.

## Apple Health export (v2)

- **What:** writing sleep and vitals from the app into Apple Health.
- **Why deferred:** uncalibrated numbers would mix into Health next to the Watch's data, and bad samples are tedious to remove.
- **Unblocked by:** the v2 calibration work passing its pass marks.

## Admin web page

- **What:** a password-protected page on the hub for status, a pairing QR, updates, logs, data export and restart.
- **Why deferred:** the iOS app covers all of it, and the Mac installer covers recovery when no phone is paired. A page adds a password, a login and a second UI to maintain, for the rare case of no phone at hand. Decided 2026-12-09.
- **Unblocked by:** needing to manage the hub from a computer, or someone in the home without an iPhone.

## Full bed control in the browser

- **What:** temperature, schedules, alarms, Base and speaker control from a web page.
- **Why deferred:** v1 has no web page at all; the iOS app is the control surface. Builds on the admin web page above.
- **Unblocked by:** someone needing to run the bed without an iPhone.
