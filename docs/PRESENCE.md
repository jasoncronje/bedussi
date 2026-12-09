# Presence detection

How the hub decides that a side of the bed is occupied. [SESSIONS.md](SESSIONS.md) turns this into nights and naps.

> [!NOTE]
> Agreed with Alex on 2026-12-09, before any of it was built. What exists now is under [Build status](#build-status).

The idea comes from free-sleep (MIT): `biometrics/sleep_detection/cap_data.py`, `piezo_data.py`, `calibrate_sensor_thresholds.py`.

## Before building

Tracked in Todoist, project Bedussi:

1. **Empty-bed temperature sweep.** Both sides empty, cycle each side from coldest to warmest over about 2 h with the night recorder running. If the capSense baseline moves less than its noise, one baseline per side is enough. If it moves more, keep baselines per bed-temperature band (for example every 3 °C).
2. **Scripted 20-minute test** (see [Validation](#validation)).
3. **7 labelled nights** (see [Validation](#validation)). Needs the label button first.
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
- **Each baseline stores** the bed temperature at the time. Whether that matters depends on the temperature sweep.
- **Sanity guard:** an automatic baseline replaces the old one only if every sensor's mean moved by less than 5 of the old baseline's std. Otherwise the old one stays and the rejection is logged. The 5 gets tuned in the scripted test. This stops a pile of laundry from becoming "empty".
- **Manual:** the app has a "Bed is empty, calibrate now" button. It is always accepted. Setup asks the user to leave the bed empty for 5 minutes and press it.
- **No baseline yet:** presence is unknown.
- **Stale:** if no new baseline in 7 days (bed never empty, someone home all day), keep using the old one and show "calibration stale" in the app and HA. Staleness never turns presence into unknown.

## Overrides and labels

- **No "I'm in bed" override in v1.** Nothing acts on presence, so wrong sessions are fixed with session edits.
- **Labels:** "In bed" and "Out of bed" taps in the app record ground truth for tuning and change nothing. They live in a debug menu once Validation is done.

## Validation

Raw data is kept 30 days ([PRD](PRD.md) 5.8), so the hub can replay it and retune at no cost.

1. **Scripted 20-minute test**, with the recorder on and each step's time noted, on each side: lie down, sit on the edge, laptop on the empty bed, partner on the other side only, roll across to the middle, get out.
2. **7 labelled nights**, tuned by replaying the raw data.
3. **Pass mark:** bed in and out times within 5 minutes of the labels, and no false nights.

Until it passes, presence and everything built on it is labelled "uncalibrated", like the rest of [PRD](PRD.md) 5.7.

## Build status

- Done (`crates/presence`): sample input, 10-second buckets, the detector, calibration (quiet window, sanity guard, staleness, manual baseline) and `presence-replay`, which runs it all over night-recorder captures or RAW files and can score against labels. Every threshold is a `Config` field and can be overridden in the replay tool with `--set`. Not wired into the hub yet.
- First look at real data (3 minutes, 2026-12-09 05:07 UTC): the piezo per-second-mean range sits at about 2.6–4 million on the left and 0.09–0.7 million on the right. free-sleep's 10,000 is far below both, so either both sides had someone on them, or our piezo scale (or its unverified byte order) differs from free-sleep's. The scripted test settles it.
- Left: feeding the session engine, the HA presence entity, the label button and API, the hub's daily calibration job.
