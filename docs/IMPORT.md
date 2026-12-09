# Eight Sleep import

Two ways of reading the nights Eight Sleep keeps in its cloud. Asked for by Alex on 2026-12-09.

1. **History on the hub.** The app copies your Eight Sleep history to the hub, so the Sleep screen has nights from before Bedussi.
2. **Calibration reference.** A Mac tool saves Eight Sleep's raw nights next to the hub's own recordings, for the v2 calibration work (DEFERRED.md).

Both use Eight Sleep's **private app API**, the same one the Home Assistant integration and HealthDash use. It is undocumented and can change or stop working without notice, so import while the Eight Sleep account still works, before cancelling the subscription.

## How it fits "no cloud"

The hub still never talks to Eight Sleep. The phone signs in, reads the nights and sends them to the hub over the local API. The password is used once and not kept. Nothing runs on a schedule: it is a button you press.

The Eight Sleep app's own client ID and secret are in the source (`EightSleepCloud.swift`, `tools/eightsleep/pull.py`). They are public already (pyEight), but shipping them in the app would block an App Store listing.

## History on the hub

**App:** Settings → Eight Sleep history. Email, password and "Your side", then Import.

- The app walks back a month at a time from today (`EightSleepImport`), sending each month to the hub as it goes. It stops after 12 empty months in a row, or at 2014.
- Each night's side comes from Eight Sleep (`sessions[].device.side`). "Your side" is only used when Eight Sleep doesn't say.
- Nights Eight Sleep is still processing (`incomplete`) are skipped.
- Importing again replaces the nights already there and adds new ones, so it is safe to repeat or to stop half-way.
- The same sheet shows what the hub holds and can remove a side's imported nights. That removes only the hub's copy.
- The Sleep screen shows imported nights with "· Eight Sleep" after the times. They stay apart from the hub's own metrics and are never mixed into them.

**What is kept per night** (`ImportedNight`, about 8 KB): presence and sleep start and end, sleep, deep, REM, light, awake and WASO durations, Eight Sleep's score, the night's heart rate, HRV and breathing rate, toss-and-turns, snoring, the stage sequence, and these series:

| Series | Eight Sleep key | Interval |
|---|---|---|
| `heartRate` | `heartRate` | 5 min |
| `hrv` | `hrv` | 5 min |
| `breathingRate` | `nemeanRespiratoryRate` (else `respiratoryRate`) | 1 h |
| `bedTempC` | `tempBedC` | 1 h |
| `roomTempC` | `tempRoomC` | 1 h |

Left out: performance windows, chronotype, routine scores and other app features that don't describe the night.

**Hub:** one file per side and day, `DIR/imports/eight-sleep/<side>/<YYYY-MM-DD>.json` (mode 600). Routes in `API.md`.

## Calibration reference

```
tools/eightsleep/pull.sh                       # the last 14 days
tools/eightsleep/pull.sh --from 2026-12-01 --to 2026-12-09
```

Saves Eight Sleep's JSON for each day, unchanged, to `captures/eightsleep/<user id>/<YYYY-MM-DD>.json` (ignored by Git, mode 600). A day already saved is written again, so a night that was still processing gets its final figures on the next pull. Run it the morning after each night recorded with `tools/capture/night.sh` while the hub runs in shadow mode: Eight Sleep is still running the bed then, so its stages, heart rate, HRV, breathing and bed temperature describe the same night the hub's raw sensors recorded.

Credentials come from 1Password at run time (`op-agents`, else `op`). `tools/eightsleep/credentials.env.op` holds the `op://` references and is ignored by Git; copy `credentials.env.op.example`.

To check the app's parser against pulled days:

```
cd ios/BedussiKit
BEDUSSI_EIGHTSLEEP_DIR=../../captures/eightsleep/<user id> swift test --filter realDays
```

## Not done

- No side-by-side view of Eight Sleep and hub figures for the same night. That belongs to the v2 calibration work.
- Not run end to end against the Pod: the hub on the Pod still runs a build without the import routes.
