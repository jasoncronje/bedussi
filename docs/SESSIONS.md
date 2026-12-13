# Sleep sessions

How the hub turns bed presence into sleep sessions (nights and naps).

> [!NOTE]
> Agreed on 2026-12-09, before any of it was built. What exists now is under [Build status](#build-status).

This covers sessions only. How presence itself is detected (empty-bed baseline, thresholds, calibration) is in [PRESENCE.md](PRESENCE.md). Everything here is labelled "uncalibrated" in the app, like the rest of [PRD](PRD.md) 5.7.

## Terms

- **Presence:** the per-side in-bed / out-of-bed reading, after debouncing.
- **Stretch:** one unbroken in-bed period.
- **Exit:** an out-of-bed period between two stretches of the same session.
- **Session:** one or more stretches joined by exits. Every kept session is either a **night** or a **nap**.
- **Time in bed:** the sum of a session's stretches. Exits and data gaps are not counted.

## Settings

One set for the whole bed (not per profile), changeable in the app:

| Setting | Default | Meaning |
|---|---|---|
| Shortest session | 15 min | Sessions with less time in bed than this are dropped. |
| Night cutoff | 3 h | Sessions with at least this much time in bed are nights; shorter ones are naps. Also the point after which long exits can join (rule 3). |
| Long-exit limit | 2 h | The longest exit that can join a session that is already a night. |
| On settings change | Forward only | Either "forward only" or "rebuild history" (see [Rebuilding](#rebuilding)). |

The short-exit limit (15 min) and the debounce (1 min) are fixed, not settings.

## Rules

1. **Debounce, both ways.** A change of presence counts only once it has lasted 1 minute. An in-bed blip under 1 minute is ignored, and so is an out-of-bed blip under 1 minute (rolling to the edge, a sensor dropout), so it is never an exit. Once a change counts, its time is when it began, not 1 minute later.

2. **Bed mode decides which presence is used** ([PRD](PRD.md) 5.1):
   - Two sleepers: each side has its own sessions.
   - Left only or right only: only that side is tracked. The other side is ignored (a guest or a pet there records nothing).
   - One sleeper across both sides: the sleeper is in bed when either side is occupied. One set of sessions; rolling from one side to the other is not an exit.

3. **Joining stretches.** Walk the stretches in time order. An out-of-bed period between two stretches:
   - **15 minutes or less:** always joins them. It counts as one exit.
   - **Over 15 minutes, up to the long-exit limit (2 h):** joins them only if the session's time in bed *before* this exit has already reached the night cutoff (3 h). It counts as one exit, with its length shown.
   - **Anything longer:** ends the session. The next stretch starts a new one.

   There is no clock window and no "sleep hours". Whether a long exit joins depends only on how much sleep came before it, so the rules work the same for night shifts and day sleepers.

4. **A session closes** once the current out-of-bed period is longer than any exit that could still join it: 15 minutes if it has under 3 h in bed, the long-exit limit if it has 3 h or more. Until then the app shows it as open ("in bed since 23:05"), but a night is stored before it closes (rule 10).

5. **Data gaps are unknown, not out.** When the hub restarts or the sensor sends nothing, that time is neither in bed nor out. If the side is in bed on both sides of the gap, the session simply continues; the gap does not count toward time in bed or as an exit, and the session is marked "data gap". A gap longer than the long-exit limit (2 h) ends the session anyway, so a hub that was off all day doesn't glue two sessions together. A pause in readings counts as a gap once it lasts over 1 minute (the debounce). If presence is out on either side of the gap, the gap is treated like an exit of the same length for rule 3.

6. **Keep or drop.** A closed session with less time in bed than the shortest session (15 min) is dropped. This filters sitting on the bed to dress or scroll. Nothing else is dropped: there is no 3-hour minimum.

7. **Night or nap.** Time in bed at or above the night cutoff (3 h) makes it a night; below makes it a nap. Naps are kept and shown, not thrown away.

8. **Date.** A session belongs to the local date of its last out-of-bed time (the wake date), like Apple Health. 23:00 Monday to 07:00 Tuesday is Tuesday's night.

9. **Schedules don't touch sessions.** Sessions come from presence only. A scheduled night, a nap started in the app, Away or Pause never creates, splits, joins or labels a session. The app only shows the scheduled bedtime next to the real in-bed time. The one exception is the wake signal in rule 10, and that only decides *when* a session is stored, never its times.

10. **Stored early, finished later.** Waiting out the long-exit limit means last night would only show up 2 hours after getting up. So, while the sleeper is out of bed, the open session is stored as it stands (in time, out time = the end of the last stretch):
    - **At once after a wake signal:** the alarm was stopped (not snoozed: by tap or in the app) or the bed was turned off by hand on that side, and the sleeper is out of bed (after the 1-minute debounce) no later than 1 hour after it. Already out when the signal comes counts too. This applies to naps as well.
    - **Otherwise, a night after 15 minutes out:** once a session that is already a night has been left for the short-exit limit.

    Nothing else changes: the session stays open until rule 4 closes it. If the sleeper gets back in bed in time, it goes on as usual, and the stored session is updated (same id, later out time) when it is stored again or closes. A stored session that was edited or deleted by hand is never updated.

## What each session shows

All per side (or per bed in one-sleeper mode), labelled "uncalibrated":

- Night or nap.
- In time (start of the first stretch) and out time (end of the last stretch).
- Time in bed.
- Exits: how many, and the total time out.
- "Data gap" and "edited" marks when they apply.

Heart rate, breathing, HRV and bed temperature ([PRD](PRD.md) 5.7) are summarised over the session's stretches.

## Hand edits

The app can fix a session the sensor got wrong (a pet, a partner sprawled onto the side, an hour sitting up reading):

- Delete it.
- Flip it between night and nap.
- Edit its in and out times.

Edited and deleted sessions are marked as such. Raw sensor data is never changed, so v2 tuning can learn from the edits.

## Rebuilding

When a setting changes, the "on settings change" setting decides what happens:

- **Forward only:** sessions already closed stay as they were. New sessions use the new values.
- **Rebuild history:** past sessions are rebuilt from raw sensor data with the new values. Only the last 30 days can be rebuilt, because that is how long raw data is kept ([PRD](PRD.md) 5.8); older sessions stay as they were. A rebuild never touches the time covered by a hand-edited or deleted session.

## Examples (defaults)

- **Bathroom trip.** In 23:00, out 02:10 to 02:18, back until 07:00. One night, 1 exit (8 min), 7 h 52 min in bed.
- **Up at 4, back at 5.** In 23:00, out 04:00 to 05:00, back until 07:30. 5 h in bed before the exit (over 3 h), exit of 60 min (under 2 h): one night, 1 exit (60 min), 7 h 30 min in bed.
- **Gave up early.** In 23:00, out 01:00 to 02:00, back until 07:00. Only 2 h in bed before the exit, so the 60 min exit doesn't join: a 2 h nap dated Tuesday and a 5 h night dated Tuesday. Fix by hand if wanted.
- **Afternoon naps.** 14:00 to 14:40, out an hour, 15:40 to 16:00. Two naps (40 min and 20 min).
- **Sitting to dress.** 07:30 to 07:38. 8 min: dropped.
- **Night shift.** In 08:30, out 12:00 to 12:10, back until 16:00. One night (dated that day), 1 exit.
- **Rolled to the edge.** Out for 40 s at 03:12. Under 1 minute: not an exit.
- **Hub restart.** In bed at 01:00, no data 01:00 to 01:05, in bed after. Same session, 5 min not counted, marked "data gap".

## How this differs from free-sleep

free-sleep's `sleep_detector.py` ignores in-bed stretches under 1 minute, joins gaps of 15 minutes or less, and drops any session under 3 hours. Bedussi keeps the 1 minute and the 15 minutes, but:

- debounces out-of-bed blips too;
- keeps sessions from 15 minutes up and labels them night or nap instead of dropping everything under 3 hours;
- joins exits up to 2 hours once a night is under way;
- treats missing data as unknown;
- makes the thresholds settings, with optional rebuilds, and allows hand edits.

## Build status

- Done: the session engine (`crates/bedussi-hub/src/sessions.rs`): debounce, joining, closing, data gaps, keep or drop, night or nap, wake date, settings, rebuild from readings. Tested against every example above. Wired into the hub with presence (`occupancy.rs`): live readings feed one tracker per side, or one for the bed in one-sleeper mode; tracker state survives restarts.
- Done (2026-12-09): closed sessions, with their in-bed stretches, go to table `sessions` in the hub's SQLite file (`history.rs`), kept forever, each with a summary of heart rate, breathing, HRV and bed temperature over its stretches. The old `sessions.jsonl` is moved in once at start. Heart rate, breathing and HRV come from `crates/vitals`, every 10 s per side with a pulse. API: `GET /v1/sessions`, `/v1/sessions/<id>`, `/v1/metrics` ([API.md](API.md#sessions-and-metrics)).
- Done (2026-12-10): nights imported from free-sleep when a hub moves over ([migrating-from-free-sleep.md](migrating-from-free-sleep.md#health-history)) are sessions with `source` `free-sleep`, their readings in `imported_vitals`.
- Done (2026-12-11), hub and API ([API.md](API.md#session-settings)):
  - The settings above, `GET` / `PUT /v1/sessions/settings`, kept in `presence.json`.
  - A bed-mode setting: `auto` (from the profiles, as before) or one of the four modes.
  - Hand edits, `PATCH` / `DELETE /v1/sessions/<id>`: flip, new times, delete and bring back, with `edited`, `deleted` and `original` on each session. On a time edit the kind stays unless the edit names one.
  - Rebuild from the stored buckets (`rebuild.rs`): on a settings change with "rebuild history", and `POST /v1/sessions/rebuild`. A rebuilt session that overlaps a protected one (hand-edited, deleted, imported, begun before the rebuilt time) is dropped whole rather than trimmed.
  - The hindsight rerun ([PRESENCE.md](PRESENCE.md#scope)): within about a minute of a session closing, a rebuild over it and the day before.
- Known limits: a rebuild uses today's baseline for every past day (no baseline history is kept), and the bed mode in use now for the whole rebuilt time.
- Done (2026-12-11), `hub-client` and the Expo app (Android and web): the types and calls for all of the above, and the screens. Settings has "Sleep sessions" (the rules, who sleeps here, the rebuild and how the last one went) with "Nights and naps" under it (every session, deleted ones in place with "Bring back"); a session opens to flip night and nap, move its times, put back what the bed recorded, or delete it. The Sleep tab marks an edited night and links to it. All hidden on a hub without `bedModeSetting` in its state.
- Left: the same screens on iOS.
- Done (2026-12-13): rule 10, stored early (`sessions.rs` `store_early`, `history.rs` `add_session`). Wake signals come from the schedule (`Scheduler::take_wakes`). A rebuild leaves a session stored early alone, since it is still open.
