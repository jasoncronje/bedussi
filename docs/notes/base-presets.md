# Base presets and bedtime automation (PRD 5.5)

Updated 2026-12-09.

## Before (was it only client-side?)

Yes.

- **App.** BedussiKit has the whole model: `BasePreset` (shared by the bed, four built-ins with fixed ids), and each profile's `base` (`BaseAutomation`: `movesAtBedtime`, `bedtimePresetID`, `flatAfterAlarm`). `SimulatedHub` runs it. On the real hub, `NetworkHub` keeps the presets in `base-presets.json` on the phone (not shared between phones), and the app hides "Automatic" (`BedStore.movesBaseBySchedule`).
- **Hub.** `moveBase` worked. `saveProfile` stored `base` as opaque JSON and never read it. No presets, no Base move at bedtime, no flat after the alarm.

## Now (hub)

- The hub stores the bed's presets in `schedule.json` and shows them as `presets` in the state. A hub starts with the app's built-ins (same ids). Commands `savePreset` and `deletePreset` (either mode).
- It reads each profile's `base`. In control mode, at a running profile's bedtime it moves the Base to `bedtimePresetID` if `movesAtBedtime`; the last bedtime wins. With `flatAfterAlarm` the Base goes flat once that profile's alarm is over (rang out, tap stop or `stopAlarm`; not a snooze).
- Details: [API.md](../API.md), Schedules and Commands.

Presets stay bed-wide, as in the app, with the per-profile choice in `base.bedtimePresetID`. PRD 5.5's "saved presets per profile" is read as "each profile picks its preset".

## Left for the app

1. `NetworkHub`: send `savePreset` and `deletePreset` to the hub instead of `base-presets.json`, and read `presets` from the state when the hub has them. Once, send the phone's saved presets to the hub, then drop the file.
2. Show "Automatic" (bedtime preset, flat after alarm) on the real hub when the state has `presets`.
3. Not checked on the real bed: a scheduled move. Someone may be on it.
