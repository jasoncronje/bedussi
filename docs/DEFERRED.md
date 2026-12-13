# Deferred

Things we decided to leave out of v1. Each entry says what it is, why it waits, and what would unblock it.

## Sensor-driven autopilot

- **What:** the bed adjusts itself overnight from its own sensors, like Eight Sleep's Autopilot. The first version changes only when the night's phases start: Night begins when the sleeper falls asleep, and Dawn a set time after that.
- **Why deferred:** it depends on sleep/wake detection that has not been validated yet. Built since 2026-12-11: the detector in the helper container ([logger/README.md](../logger/README.md)), its verdicts to the hub, and "follow sleep" on the hub ([API.md](API.md), "Follow sleep"). Since 2026-12-12 it is how every night runs, not a switch (the owner's call); it stays out of v1's promises until the detector passes.
- **Unblocked by:** the detector passing its shadow nights (sleep onset within 10 minutes of Eight Sleep's on 12 of 14 nights; Eight Sleep replaced the Apple Watch as the reference on 2026-12-11), plus presence passing its validation.
- **v1 instead:** manual per-side temperature and weekly schedules with timed temperature phases.
- **Design notes:** [AUTOPILOT.md](AUTOPILOT.md).

## Autopilot beyond phase timing

- **What:** the steps after the first Autopilot version:
  - Nudging the phase temperatures themselves, within a small band, from restlessness, heart rate or sleep stage.
  - Head elevation under Autopilot.
  - Alarm timing under Autopilot (waking in a light stretch of sleep).
  - A hosted decision model as the policy layer, as a shadow experiment that only logs what it would have done.
  - A second sleep detector built on heart rate (the challenger), run in shadow beside the movement baseline and scored the same way.
- **Why deferred:** one change at a time, so a worse night can be traced to its cause. Which temperature changes help is a guess until there are logged nights, and a wrong nudge can feed itself (colder bed, more stirring, colder again).
- **Unblocked by:** the first Autopilot version running nightly, with logged nights that include manual temperature changes. Stage-driven nudges also need calibrated sleep stages.
- **Design notes:** [AUTOPILOT.md](AUTOPILOT.md).

## Bed control driven by presence

- **What:** acting on in-bed / out-of-bed: start cooling when someone gets in, turn a side off when they leave, stop or skip an alarm once they're up, pause a schedule on an empty bed.
- **Why deferred:** presence is uncalibrated in v1, and a wrong reading could wake or chill someone. See [PRESENCE.md](PRESENCE.md).
- **Unblocked by:** presence passing its validation (bed in/out within 5 minutes, no false nights).
- Presence feeds metrics and sessions. The hub also uses it for [optional early starts](API.md#night-start) and to skip the [daily prime](API.md#daily-prime) when someone occupies the bed.

## Support for other Pod models and other people's setups

- **What:** testing and support for hardware other than a Pod 4 hub with a Pod 5 Base.
- **Why deferred:** v1 targets one bed to keep the reverse-engineering scope small. The repo is public and MIT licensed, with no support promise.
- **Unblocked by:** v1 passing its success criteria, plus someone with other hardware to test on.

## Automatic snore response (v2)

- **What:** the Base raises the head automatically when snoring is detected.
- **Why deferred:** needs reliable snore detection on top of Base control, which v1 has to deliver first.
- **Unblocked by:** v1 Base control working, plus a snore signal we trust.
- **v1 instead:** manual Base control and saved presets.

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

- **What:** status, a pairing QR, updates, logs, data export and restart from a computer.
- **Why deferred:** the iOS app covers all of it, and the Mac installer covers recovery when no phone is paired. Decided 2026-12-09.
- **Changed 2026-12-10:** the hub will never serve a web page; it stays API only. When this comes, it is part of the web app in the logger's container ([proposals/android-and-web.md](proposals/android-and-web.md)).
- **Unblocked by:** needing to manage the hub from a computer, or someone in the home without an iPhone.

## Full bed control in the browser and on Android

- **What:** temperature, schedules, alarms, Base and speaker control from a web page and an Android app.
- **Why deferred:** v1's control surface is the iOS app.
- **Plan (2026-12-10):** one Expo app for Android and web. Android talks to the hub directly; the web build runs in the logger's container, which pins the hub and adds a login ([proposals/android-and-web.md](proposals/android-and-web.md)).
- **Unblocked by:** someone needing to run the bed without an iPhone.
