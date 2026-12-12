# Night start

How the hub starts a profile's night when the sleeper goes to bed before the scheduled bedtime.

> [!NOTE]
> Agreed on 2026-12-09. Built. On for the owner's hub since 2026-12-12 (`setNightStart` `on`); a new hub starts in shadow mode. See [Build status](#build-status).

## The problem

Today a night runs by the clock only (`NightPlan` in `crates/bedussi-hub/src/schedule.rs`). If the sleeper turns the bed on and gets in an hour early, they lie at whatever level they set by hand until the scheduled warm-up starts. The Base doesn't move and the Night and Dawn phases stay tied to the scheduled bedtime.

## Rule: the night follows the sleeper

The night starts early when the sleeper is in bed for the night, within **3 hours before the scheduled bedtime**. Either of these counts:

1. **The bed was turned on by hand** (`setPower` on, or a level change that turns it on) on the profile's side within the window, and that side is in bed. The night starts as soon as both are true. This is the usual case: the owner turns the bed on early, then gets in.
2. **In bed for 10 minutes** within the window, with no manual turn-on.

Presence is the hub's live presence for the profile's side ([PRESENCE.md](PRESENCE.md)), debounced as in [SESSIONS.md](SESSIONS.md). For a `both` profile, either side in bed counts.

## What an early start does

- **Bedtime starts now.** Its level replaces a level set by hand, the same as any phase start. The warm-up lead is skipped, since the sleeper is already in bed.
- **The Base moves now** to the bedtime preset, if the profile has one.
- **The bedtime sound plays now**, if the profile has one (`audio.playsAtBedtime`), for its minutes from the real start. It plays once a night: a cancelled start that starts again, or the scheduled bedtime after a cancel, doesn't play it a second time ([API.md](API.md#schedules), Sound at bedtime).
- **Night and Dawn count from the real start**, using the profile's `nightAfterMinutes` and `dawnAfterMinutes`.
- **Alarms don't move.** Thermal wake and alarms keep their set times and override the phase, as today.
- **The night ends as today**: `offAfterAlarmMinutes` after the alarm, or `fallbackMinutes`.
- Each "on" sent to frank runs until the night's end, so the bed still switches off on time if the hub stops.

## Backing out

- Out of bed for **more than 30 minutes** before the scheduled bedtime: the early start is cancelled and the night waits for the next trigger or the clock. A level set by hand meanwhile holds, as today.
- Shorter trips out change nothing.
- At or after the scheduled bedtime, the night never goes back.

## When presence isn't known

No live presence for the side (sensor gap, no baseline yet): the night follows the clock, as today. A manual turn-on alone doesn't start it, because the owner often turns the bed on early to warm it before getting in.

## Not covered here

- Late nights and starting Night at sleep onset: [AUTOPILOT.md](AUTOPILOT.md). This rule is the hub-only part underneath it and needs no sleep service.
- Naps, Away and paused profiles: unchanged.

## Shadow first

Live presence has been tested on recordings only. Before it acts on the bed, it runs in shadow mode: the hub logs "would have started the night at …" and changes nothing.

- **Pass mark:** 7 nights where the logged start is within 15 minutes of actually getting into bed for the night, and no false start (an evening on the bed that wasn't bedtime).
- Then it's on by default for every profile.

## In the app

The night shows how it started, for example "Night started 21:40, in bed" or "Night started 22:30, by schedule".

## Build status

- Done (`crates/bedussi-hub/src/schedule/night_start.rs`): shadow mode. Every 10 s the presence thread checks each running profile (not paused, Away or napping) against the rules above and logs what it would do: `night start (shadow): …` in the hub's log and one JSON line per event in `/persistent/bedussi/night-start.jsonl` (`start`, `cancel`, and a `night` line at each bedtime with `earlyStartMs`, null for the clock). Manual turn-ons come from `setPower` on, or `setLevel` on a side that was off, through the API (the app and Home Assistant). Runs in shadow and control mode.
- The watch is in memory: a hub restart in the window starts the 10-minute count again and forgets a turn-on.
- Done (2026-12-10): `on` mode, off by default (`{"type":"setNightStart","mode":"on"}`, [API.md](API.md#night-start)). A start moves the night: Bedtime's level at once, the Base to its bedtime preset, Night and Dawn from the real start. Early starts are stored in `schedule.json`, so a restart keeps the night; a cancel or going back to shadow leaves the side as it is until the clock's night.
- Shadow nights: 2026-12-09, would have started 20:00 (turned on and in bed), in bed 19:59; 2026-12-10 and 2026-12-11, no early start (the clock's night), no false start.
- 2026-12-12: turned on after 3 clean shadow nights instead of 7. The owner judged the risk of a false start small and easy to undo (the Labs switch, or `setNightStart` `shadow`).
- Done (iOS, 2026-12-12): the Bed screen's Tonight card shows "Night started 21:40, in bed" (or "turned on and in bed") under the phases while an early-started night runs, and Settings → Labs → Bedtime has the on/shadow switch. The highlighted phase is now the hub's `profileStages`, so it follows early starts and follow sleep instead of the clock.
- Left: the same in the Expo app.
