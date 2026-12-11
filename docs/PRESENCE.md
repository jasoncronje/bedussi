# Presence detection

How the hub decides that a side of the bed is occupied. [SESSIONS.md](SESSIONS.md) turns this into nights and naps.

> [!NOTE]
> Agreed on 2026-12-09, before any of it was built. What exists now is under [Build status](#build-status).

The idea comes from free-sleep (MIT): `biometrics/sleep_detection/cap_data.py`, `piezo_data.py`, `calibrate_sensor_thresholds.py`.

## Before building

Tracked in Todoist, project Bedussi:

1. **Empty-bed temperature sweep.** Done 2026-12-09: **one baseline per side**, no temperature bands. See [Empty-bed sweep](#empty-bed-sweep-2026-12-09).
2. **Scripted 20-minute test** (see [Validation](#validation)).
3. **7 labelled nights** (see [Validation](#validation)). The label keys are built ([How to label](#how-to-label)).
4. **Check sitting and pets** once 2 and 3 are done.

Only about 3 minutes of real sensor data exist so far (2026-12-08; the recording was cut short). The Pod 4 sends legacy `capSense` (`out`, `cen`, `in` per side) at about 2 Hz and `piezo-dual` at 1 record per second.

## Scope

- **Metrics only in v1.** Presence feeds time in bed, bed in/out times and sessions ([PRD](PRD.md) 5.7). It never heats, cools, stops an alarm, skips a schedule or moves the Base. Schedules and alarms run on the clock. Tap gestures come from frank's counters, not presence. Control driven by presence is in [DEFERRED.md](DEFERRED.md).
- **One detector, two uses.**
  - **Live:** per side `in`, `out` or `unknown`, for HA ([PRD](PRD.md) 5.15) and the app. It may lag up to 2 minutes.
  - **Nightly:** after a session closes, the hub runs the same detector again over the kept raw data, with hindsight. This result is the source of truth for the session's times.

## Detection

Per side, evaluated every 10 seconds:

- **Capacitance:** for each of `out`, `cen`, `in`, (reading − baseline mean) / baseline std, summed. Above the threshold counts as loaded.
- **Piezo:** the peak-to-peak range of that side's own piezo over the last 10 seconds. Above the threshold shows a pulse or movement.
- **In** only when both are true. Capacitance alone (a laptop, no pulse) is out. Piezo alone (the partner's heartbeat leaking across, no load on this side) is out.
- **Unknown** when there is no baseline yet, or no readings came in. [SESSIONS.md](SESSIONS.md) rule 5 treats unknown as a data gap, not as out of bed.
- The 1-minute debounce in [SESSIONS.md](SESSIONS.md) rule 1 smooths the 10-second readings.

**Starting thresholds** come from free-sleep and get tuned in Validation: capacitance sum > 50, piezo range ≥ 10,000 over 10 s. free-sleep's vitals code uses 200,000 over 3 s instead, so the piezo scale needs checking on our data first.

Bed modes (left only, right only, one sleeper across both, two sleepers) are handled in [SESSIONS.md](SESSIONS.md) rule 2. The detector always works per side.

**Not handled in v1:** sitting vs lying, and pets vs people. Anything with a pulse and enough load counts as in. The 15-minute shortest session drops sitting on the edge. A pet night can be deleted by hand ([SESSIONS.md](SESSIONS.md), edits). This gets revisited after Validation.

## Calibration

- **Automatic, daily, per side.** The hub looks for the quietest 5+ minutes of piezo, with no pulse and no movement, preferring daytime. It saves each capacitance sensor's mean and std (with a minimum std) from that window. A person always shows a pulse, so a flat piezo means nobody is on that side.
- **Skip windows** while the bed is priming.
- **Each baseline stores** the bed temperature at the time. The empty-bed sweep showed it doesn't matter (one baseline per side), but it stays for later checks.
- **Sanity guard:** an automatic baseline replaces the old one only if every sensor's mean moved by less than 8 of the old baseline's std. Otherwise the old one stays and the rejection is logged. It was 5, but the empty-bed sweep moved one channel 5.5 std with nobody on the bed. The scripted test checks that 8 still catches a laundry pile. This stops a pile of laundry from becoming "empty".
- **Manual:** the app has a "Bed is empty, calibrate now" button. It is always accepted. Setup asks the user to leave the bed empty for 5 minutes and press it.
- **No baseline yet:** presence is unknown.
- **Stale:** if no new baseline in 7 days (bed never empty, someone home all day), keep using the old one and show "calibration stale" in the app and HA. Staleness never turns presence into unknown.

## Empty-bed sweep (2026-12-09)

Both sides empty. Five 25-minute steps, the sides in opposite directions (left −100 → 100, right 100 → −100), so bed temperature and time of day don't move together. Data: the hub's 10-second buckets (`GET /v1/export`), 749 per side, none priming. Each step is judged on its last 10 minutes (60 buckets). Bed temperature had not fully levelled off in every step (up to 3.5 °C per 10 min in right step 1), so the 5-minute trace was checked too; it shows the same thing.

**Capacitance.** Bed temperature covered 23.8–33.7 °C on the left and 21.4–30.1 °C on the right. Noise inside a step (std of the ~2 Hz readings) is 5–8 counts per sensor.

| Side | Sensor | Spread of step means | In std | Fit vs bed temp |
|---|---|---|---|---|
| Left | out | 27.9 | 4.8 | +0.7 per °C |
| Left | cen | 5.6 | 0.9 | −0.3 per °C |
| Left | in | 13.6 | 2.4 | +0.9 per °C |
| Right | out | 16.8 | 2.3 | +1.7 per °C |
| Right | cen | 13.4 | 1.7 | +1.3 per °C |
| Right | in | 18.9 | 3.0 | +1.8 per °C |

- Against a baseline taken at any other step, the summed z-score of an empty bed stays within ±4.7 on the left and ±7.2 on the right. The detector's threshold is 50, so temperature uses at most 15 % of the margin.
- The biggest mover, left `out`, doesn't follow bed temperature. It sits near 1,010 in the middle and jumps about 20–25 counts to 1,030–1,040 when the left water runs at either extreme (below about 21 °C or above about 41 °C). Temperature bands wouldn't remove it.
- **Decision:** one baseline per side. A baseline taken at another bed temperature is still good.
- **Change:** the sanity guard goes from 5 to 8 std (`Config::guard_std`). Left `out` moved 27.9 counts against a 5.05 std, which is 5.5 std, so a guard of 5 would have rejected a good empty-bed baseline.

**Piezo.** This is the range of per-second means per 10 s on the empty bed, with the water pump running:

| Side | p50 | p90 | p95 | p99 | max | ≥ 10,000 |
|---|---|---|---|---|---|---|
| Left | 2,077 | 7,461 | 10,688 | 17,591 | 76,719 | 6.0 % |
| Right | 1,444 | 6,716 | 10,094 | 18,295 | 27,028 | 5.5 % |

- With both sides off (68 buckets per side, from 2 minutes after the sweep ended), it is far quieter: p50 1,369 / 789, p95 3,347 / 1,892, max 5,178 / 2,372 (left / right), and nothing reaches 10,000. So the tail above comes from the water and pump. That matters at night, when a side that is on but empty is noisiest. Daytime calibration with the sides off finds quiet windows easily.
- free-sleep's 10,000 sits at our empty-bed p95, so it fits our scale only as a floor. An empty side would show a "pulse" in about 1 in 17 readings; capacitance still has to agree before that counts as in. The in-bed range is unknown until the scripted test, so the threshold stays at 10,000 until then.
- With a 10,000 quiet limit, only 44 % of 5-minute windows (left) and 45 % (right) are fully quiet. Calibration still finds windows, but fewer.
- **Glitches (fixed):** 16 buckets per side (2 %) showed a range near 111 million, both sides in the same 10 s, sides on or off. Cause: about 1 `piezo-dual` record in 240 carries a run of up to 26 samples of `i32::MAX` (`0x7FFFFFFF`) in both channels at the same index, sometimes split across two records. The samples around the run are smooth, so it is a fill value from the Pod, not a byte-order or framing fault (byte order is little-endian, confirmed). 26 × 2³¹ / 500 ≈ 111 million on the second's mean. `presence::input` now leaves `i32::MAX` and `i32::MIN` samples out of the mean (and drops a second that is mostly fill). Replaying the sweep afterwards: no bucket above 76,719, and 66 % (left) and 72 % (right) of 5-minute windows are quiet at 10,000. The min near −0.5 million was just the signal's offset.

## Overrides and labels

- **No "I'm in bed" override in v1.** Nothing acts on presence, so wrong sessions are fixed with session edits.
- **Labels:** "In bed" and "Out of bed" taps in the app record ground truth for tuning and change nothing. They live in a debug menu once Validation is done. The hub stores them ([API](API.md#presence-labels)).

### How to label

1. In the app, open **Settings → In-bed labels**. "Who's in bed" has an **In bed** and an **Out** key for each side.
2. Tap **In bed** for your side once you are lying down for the night, and **Out** when you get up for good. Also tap Out and In for getting up in the night (bathroom), if you can. The partner taps their side, or you tap it for them.
3. A wrong tap: **Undo** under the keys (20 s), or open the panel's chevron (Labels) and remove it.
4. The night recorder must run that night (raw data is what gets replayed).
5. Score it: `GET /v1/presence/labels.txt` gives the `<unix secs> <side> <in|out>` lines; pass them to `presence-replay --labels` with that night's capture ([API](API.md#presence-labels)).

## Validation

Raw data is kept 30 days ([PRD](PRD.md) 5.8), so the hub can replay it and retune at no cost.

1. **Scripted 20-minute test**, with the recorder on and each step's time noted, on each side: lie down, sit on the edge, laptop on the empty bed, partner on the other side only, roll across to the middle, get out.
2. **7 labelled nights**, tuned by replaying the raw data.
3. **Pass mark:** bed in and out times within 5 minutes of the labels, and no false nights.

Until it passes, presence and everything built on it is labelled "uncalibrated", like the rest of [PRD](PRD.md) 5.7.

## Build status

- Done (`crates/presence`): sample input, 10-second buckets, the detector, calibration (quiet window, sanity guard, staleness, manual baseline) and `presence-replay`, which runs it all over night-recorder captures or RAW files and can score against labels. Every threshold is a `Config` field and can be overridden in the replay tool with `--set`.
- Done (hub, `crates/bedussi-hub/src/occupancy.rs`): live presence. Every 10 s the hub classifies the buckets just closed (3 s after each window ends), feeds known readings to the session trackers for the bed mode, and shows the result as `presence` in `/v1/state` ([API.md](API.md#presence)). The last day of buckets stays in memory (reloaded from the database at start). Daily calibration runs every 24 h per side (hourly until a side has its first baseline) over that day, preferring 10:00–18:00 in the bed's time zone, through the sanity guard. `POST /v1/presence/calibrate` is the manual button. Baselines, the last automatic try and the trackers survive restarts in `presence.json`; closed sessions go to `sessions.jsonl`. Bed mode comes from the profiles (a `both` profile is one sleeper; otherwise the sides that have a profile; none is two sleepers), unless the bed-mode setting names a mode ([API.md](API.md#session-settings)). Paused and Away profiles don't count: a paused profile is off and an Away one isn't sleeping there, so only the other sides are tracked. With no profile left that counts, both sides are tracked (two sleepers). Default `Config`; no way to change it on the hub yet. Session settings change with `PUT /v1/sessions/settings`. The nightly rerun with hindsight runs within about a minute of a session closing (`rebuild.rs`, [API.md](API.md#rebuilds-and-hindsight)).
- Empty-bed sweep done (2026-12-09): one baseline per side, guard 8. See [Empty-bed sweep](#empty-bed-sweep-2026-12-09).
- First look at real data (3 minutes, 2026-12-09 05:07 UTC): the piezo per-second-mean range sits at about 2.6–4 million on the left and 0.09–0.7 million on the right. free-sleep's 10,000 is far below both, so either both sides had someone on them, or our piezo scale differs from free-sleep's. The scripted test settles it.
- Label keys in the app and the label store and API on the hub: done 2026-12-09 ([How to label](#how-to-label)).
- Left: the HA presence entity, a sessions API and app screens, the scripted test and labelled nights.
