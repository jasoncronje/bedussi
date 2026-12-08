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
