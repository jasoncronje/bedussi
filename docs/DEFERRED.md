# Deferred

Things we decided to leave out of v1. Each entry says what it is, why it waits, and what would unblock it.

## Sensor-driven autopilot

- **What:** automatic overnight temperature changes driven by sleep stage or body temperature, like Eight Sleep's Autopilot.
- **Why deferred:** it depends on sleep metrics that have not been validated yet.
- **Unblocked by:** metrics passing the PRD's accuracy targets on held-out nights.
- **v1 instead:** manual per-side temperature and weekly schedules with timed temperature phases.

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

## Custom Home Assistant integration (v2)

- **What:** a native Home Assistant integration that talks to the hub's local API.
- **Why deferred:** v1 covers Home Assistant through MQTT with auto-discovery.
- **Unblocked by:** v1 MQTT shipping, plus something MQTT can't express well.

## Widgets and Live Activities (v2)

- **What:** Home Screen and Lock Screen widgets (bed temperature, last night's sleep) and Live Activities.
- **Why deferred:** v1 keeps the app to its core screens. Live Activities also can't update all night without a push server.
- **Unblocked by:** the v1 iOS app shipping.
