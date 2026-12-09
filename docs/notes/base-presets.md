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

## Now (app)

- `NetworkHub` reads `presets` from the state. When the hub has them, `savePreset` and `deletePreset` go to the hub (either mode) and those presets are shown. A hub without `presets` keeps the old path: presets in `base-presets.json` on the phone.
- Once, on the first state with `presets`, the phone sends what it kept in `base-presets.json`: each preset the hub lacks or holds differently, and deletes the built-ins the phone had deleted (presets another phone added stay). The file is removed when all are sent; a failure tries again on the next state.
- `HubSnapshot.runsBaseSchedule` is true when the state has `presets`; `BedStore.movesBaseBySchedule` follows it, so "Automatic" (Move at bedtime, Flat after the alarm) shows on such a hub.
- Checked 2026-12-09 on the Bedussi Duo simulator against the Pod: a test preset in the phone's file was sent up and the file removed, an edit from the preset editor reached the hub, "Automatic" showed (dark and light). The test preset was deleted afterwards; the Base was not moved.

## Left

1. Not checked on the real bed: a scheduled move, or turning "Move at bedtime" on (it saves the profile, which runs its night at once in control mode). Someone may be on it.
