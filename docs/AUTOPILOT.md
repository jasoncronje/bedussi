# Autopilot

Design notes for automatic overnight adjustments driven by the bed's own sensors. It is deferred from v1 (see [DEFERRED.md](DEFERRED.md)). This page records what has been decided and what is built.

Started 2026-12-09.

**Status (2026-12-11):** the first step is built end to end.

- **Detector:** the baseline (below) and three other onset rules run every night inside the data logger and are scored against Eight Sleep. How to read them: [logger/README.md](../logger/README.md), "Sleep detection".
- **Verdicts:** the logger posts asleep or awake per side to the hub (`POST /v1/sleep/verdicts`), from the rule `still-15` unless told otherwise.
- **Hub:** a profile with "follow sleep" on starts Night at sleep and Dawn after it, with the checks and fallbacks below ([API.md](API.md), "Follow sleep"; `schedule/follow_sleep.rs`). It is off for every profile until someone turns it on, and off means the clock's night exactly as before.
- **Not built:** the on/off comparison, and anything past phase timing.

## What it is

Autopilot changes the bed during the night based on what the sensors show, without anyone touching the app.

- **First:** temperature, per side.
- **Later:** head elevation and alarm timing. The design must leave room for both.

## Autopilot and sleep stages are different things

They share one sensor pipeline, then split:

| | Sleep stages | Autopilot |
|---|---|---|
| Kind | Classifier, read-only | Controller, acts on the bed |
| Output | Wake / light / deep / REM per stretch of night | A target temperature |
| When | Best after the night, with hindsight | Live |
| A mistake costs | A wrong chart | A chilled or woken sleeper |

Shared pipeline: piezo and capacitance data → heartbeat times, breathing, movement, presence.

Autopilot can use stages as one input but does not have to wait for them.

## How stages are estimated

Without EEG there is no formula. Stages are estimated from heartbeat, breathing and movement by a trained model:

1. Piezo → heartbeat times, breathing, movement.
2. Per 30 seconds: heart rate variability, breathing regularity, movement, time of night.
3. A model labels each stretch, then smooths across the night.

Bed sensors reach about kappa 0.5–0.6 against a sleep lab. Deep sleep is the weakest stage for everyone.

Starting points to evaluate (not yet tried here):

- **SleepECG** (Python): pretrained stage models that take only heartbeat times.
- **Walch `sleep_classifiers`**: Apple Watch motion and heart rate, with open code and data.
- **NeuroKit2, HeartPy**: heartbeat and breathing features.
- **Cole-Kripke, Sadeh**: formulas for sleep/wake only, from movement.
- **MESA, SHHS**: public sleep-lab nights for pretraining.

Accuracy is limited by clean heartbeat detection from the piezo and by calibration nights, not by compute.

## Decisions

### Inference runs off the hub, in Python

- A small Python service on a machine in the owner's home network, in a container. It sits next to the data logger ([logger/](../logger/README.md)), which runs today.
- **Why:** accuracy first. Python sleep tools can be used as they are, and logic can be retuned on old nights without a hub update.
- **Why at home, not a hosted API:** raw heartbeat data stays in the house, and it works without internet.
- Speed is not a concern: water takes minutes to change temperature, so seconds of inference never matter.
- The hub still runs the bed alone. The container is optional and only adds Autopilot and the data logger; data does not leave the home network ([PRD](PRD.md) 5.8).
- **Pairing:** the container pairs with the hub the way a phone does: a one-time code, its own key, removable at any time ([pair.md](pair.md)).

### The hub sends raw sensor data

- Raw piezo and capacitance, about 230 MB a night.
- The route exists: `GET /v1/raw` ([API.md](API.md)) streams every `rawmem.>` message over the paired HTTPS API, with a 10-minute in-memory ring so a client resumes after a dropped link. NATS stays local to the hub.
- **Why:** the logger needs raw data anyway, and all signal processing then lives in one place that is easy to change.
- Once the logic is settled, it can be ported back onto the hub.

### The hub has the final say

The service only advises. The hub owns the bed.

- The service returns a suggested target temperature.
- The hub checks it against its own limits (how far from the schedule, how fast it may change, whether anyone is in bed) and applies at most what the limits allow.
- If the service is silent or unreachable, the hub returns to the schedule.
- **Why:** a bug or crash in the service at 3 am must not be able to chill or wake anyone.

Example: the service wrongly suggests maximum cold. With a limit of ±3 around the schedule, the hub applies −3 at most.

The exact limits are still open (see below).

### First step: phases follow sleep, not the clock

Today a night has three phases by the clock: Bedtime, then Night after a set number of minutes, then Dawn a set number of minutes after Night starts (`NightPlan` in the hub's `schedule.rs`).

Autopilot keeps the profile's phases and levels and moves the transitions to real events:

- **Night starts when the sleeper falls asleep**, not at a clock time.
- **Dawn starts a set time after falling asleep** (about 4 hours; the profile's existing "dawn after" setting, counted from sleep onset).

This needs only sleep/wake detection, which is much easier than full staging, so it does not wait for calibrated stages.

### When sleep is not detected

"Asleep" is an estimate, and it depends on the service running. Night starts at the first of these that applies; each is used only when the one above gives no answer:

1. **Sleep detected.** The normal case, however late the sleeper gets in.
2. **No verdict from the service** (service or link down, no usable signal): 45 minutes after getting into bed. The hub detects bed entry itself, so this works without the service.
3. **Bed entry unknown too** (sensor gap): the clock, as today.

Dawn counts from whichever started Night.

A verdict of "awake" is not silence: while the service says awake (reading, on a phone), Bedtime holds for as long as it takes. The 45-minute timer runs only when the service says nothing.

### Waking in the night

Waking never changes the temperature at that moment and never sends the night back to Bedtime. It only delays Dawn:

- A wake of 10 minutes or more pauses the Dawn timer until the sleeper is asleep again. Shorter wakes are ignored: brief stirrings happen all night and are the easiest thing to misread.
- The total pause is capped at 60 minutes a night.
- **Why pause:** Night is the cool phase that supports deep sleep, which depends on time actually asleep.
- **Why cap:** the body clock does not shift when someone lies awake, and Dawn still has to arrive before the alarm.

### Version one changes timing only

The first version moves when phases start and leaves the phase temperatures as the profile sets them.

- **One change at a time.** If timing and levels shipped together and sleep got worse, the cause would be unknown.
- **Timing has a right answer.** "Night starts at sleep onset" is either correct or not. "Restless means too warm" is a guess: restlessness also comes from stress, alcohol, noise or a partner.
- **Wrong nudges feed themselves.** A colder bed causes stirring, which reads as restlessness, which cools the bed again.
- **Version one collects the evidence.** Logged nights, and above all the sleeper's own manual temperature changes, show what the levels should be.

Level nudges, elevation, alarm timing and the decision-model experiment are in [DEFERRED.md](DEFERRED.md) under "Autopilot beyond phase timing".

### Going live needs 14 shadow nights

Before sleep detection may move a phase on the real bed it runs in shadow mode: it logs "would have switched to Night at" and changes nothing.

**2026-12-11: the owner asked for it on the real bed before the pass mark**, with two nights recorded. So it is a switch per profile, off by default; a profile left off stays in shadow mode. The pass mark below still stands as the measure of whether the detector can be trusted, and the tally decides which onset rule posts verdicts.

- **Pass mark:** over 14 shadow nights, sleep onset within 10 minutes of Eight Sleep's on at least 12.
- The logger keeps the tally: each night's onset and wake error is in its night summary, and `/api/nights` has the last 14 scored nights (`sleepShadow`).
- Until it passes, the bed follows the clock as in v1.

### One container with the data logger

The sleep service and the data logger ("deep metrics mode", [logger/](../logger/README.md)) are one container. The logger records every night; the sleep detector (`logger/sleepdetect.py`) plugs in at `RAW_CONSUMERS` and `STATE_CONSUMERS` in `logger/bedussi_logger.py` . A third thread posts its verdicts to the hub (`run_verdicts`).

- **Why:** both need the same raw stream, and the detector reads what the logger stores.
- Autopilot stays optional inside it: the logger is useful on its own.

### How data and verdicts travel

- **Raw data:** the container pulls it through the hub's own API, over the same authenticated, encrypted connection the app uses. The hub's internal message bus is not opened to the network. After a dropped link the container resumes from the last record it has.
- **Verdicts:** the container posts "asleep" or "awake" per side to the hub, with the time it applies to.

### The hub's checks on a verdict (version one)

- A verdict older than 5 minutes counts as silence.
- "Asleep" is accepted only while the hub's own presence says that side is in bed.
- Phases only move forward: Bedtime → Night → Dawn.
- Every verdict and what the hub did with it is logged, in shadow mode too.

### In the app

- A toggle per profile, off by default, so each sleeper chooses separately.
- The night shows what happened, for example "Night started 23:42, sleep detected" or "Night started 23:55, 45 minutes after getting in".
- A manual temperature change during the night behaves exactly as it does under a clock schedule today. Version one changes only when phases start.

### Checking that it helps

- Once live, Autopilot alternates on and off night by night for 4 weeks. Eight Sleep's time asleep and number of awakenings are compared between the two sets.
- **Expect a small effect.** Version one only moves when phases start, so it matters mostly on nights when bedtime differs from the schedule. With 14 nights each way, the comparison is a check that it does no harm more than proof that it helps.
- The larger value of version one is the groundwork: the service, sleep detection, shadow mode and the verdict path, which the later steps build on.

### Two detectors, shadow nights pick the winner

- **Baseline, built first:** asleep/awake from movement and breathing regularity. It needs no heartbeat timing, so it works from day one.
  - Built (`logger/sleepdetect.py`, detector `baseline-1`). Per 30 seconds and per side: a second is movement when the piezo's cardiac band is more than 4 times its median of the last 5 minutes; an epoch with 2 or more such seconds is mobile.
  - Sleep onset is the start of the first 10 minutes in bed with at most one mobile epoch, the immobility rule of wrist actigraphy. The night's first onset also needs regular breathing in at least half of those epochs.
  - Awake again is 5 mobile epochs in 5 minutes, or out of bed. The final wake is the end of the last asleep stretch.
  - The numbers come from the actigraphy literature and from `crates/vitals`, not from fitting recorded nights. Eight Sleep only scores them.
  - **Variants on the same nights.** Three other onset rules run beside it and are scored the same way: 15 or 20 still minutes for the night's first onset (`still-15`, `still-20`), and the baseline without its breathing condition (`move-only`). On the first two recorded nights the baseline's onset was 6.5 and 25 minutes early (it took a quiet stretch before sleep for sleep), `still-15` 2 and 5 minutes late. Two nights decide nothing; the tally per rule is in `/api/nights`. A longer stretch also delays the verdict: Night would start 15 or 20 minutes after the onset.
- **Challenger:** a heartbeat model (SleepECG-style). More accurate when it has the exact moment of each beat.
- Both run on the same shadow nights. Whichever passes the 14-night pass mark goes live; if both pass, the more accurate one.

Why heartbeat timing is the hard part: the signal is in the piezo (Eight Sleep and free-sleep both read it), and average heart rate is easy. Stage models need each beat placed to within a few hundredths of a second. The piezo feels the body's recoil, a smeared wobble with several bumps per beat; movement drowns it and a partner's heartbeat leaks across. That processing is not written or checked against the Polar H10 yet.

### Edge cases

- **Short nights:** the alarm wins. The warm-up before an alarm runs by the clock as it does today and overrides whatever phase is running. Asleep at 3 am with a 7 am alarm means Dawn is short or skipped that night.
- **Broken nights:** one night, never a new one. Asleep at 10, up from midnight to 2, back to sleep: the night continues. Time out of bed counts as a wake, so it pauses the Dawn timer within the 60-minute cap. The night ends as it does today (alarm or fallback).
- **Naps and Away:** Autopilot does not apply. Naps run as they do today.

### Reference data from Eight Sleep

**Eight Sleep's sleep onset and final wake are the reference** (decided 2026-12-11; they replace the Apple Watch). Eight Sleep still records every night on the same bed, so the reference needs nothing worn and no extra export.

- **What is used:** each night's `sleepStart` and `sleepEnd`, and for the on/off comparison later its time asleep and awakenings (`stages`, `shortAwakes`).
- **How it arrives:** the logger pulls Eight Sleep's nights once a day after 10:30 Pacific into `<data>/eightsleep/` ([logger/README.md](../logger/README.md)), so a night is scored by late morning. `tools/eightsleep/pull.sh` pulls the same files for work on a Mac.
- **It is a reference, not the truth.** It is another bed-sensor estimate, not a sleep lab. Its wake time can trail the sleeper: it has put the final wake some minutes after the bed was already empty.
- The Apple Watch is no longer needed for Autopilot. Sleep stages, if they are ever calibrated, would still want a second opinion ([DEFERRED.md](DEFERRED.md), calibration).

## Open questions

None. Everything above is decided. Built so far: the data logger, the detector with its variants, the verdict path, and follow sleep on the hub with its switch in the apps.

## What it takes to match Eight Sleep

Likely reachable for one calibrated sleeper; not as a general product, because they have far more labelled nights on this sensor.

1. Heartbeat detection from the piezo, checked against the Polar H10 (within 2 bpm).
2. 30+ nights wearing the Apple Watch, some with the H10.
3. A model pretrained on public sleep-lab data, then tuned on those nights.
4. Eight Sleep's own scores for the same nights as the benchmark.
5. A measure of better sleep and A/B nights, since stages alone do not prove temperature changes help.

The reference for sleep onset and wake is Eight Sleep (above); for stages it is the Apple Watch. Both are imperfect. Pass marks are in [DEFERRED.md](DEFERRED.md).
