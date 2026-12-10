# Eight Sleep import

Two ways of reading the nights Eight Sleep keeps in its cloud. Added 2026-12-09.

1. **History on the hub.** The app copies your Eight Sleep history to the hub, so the Sleep screen has nights from before Bedussi.
2. **Calibration reference.** A Mac tool saves Eight Sleep's raw nights next to the hub's own recordings, for the v2 calibration work (DEFERRED.md).

Moving from free-sleep instead? Its sleep records and vitals are imported on the hub by the migrate script, not the app: [Moving from free-sleep, Health history](migrating-from-free-sleep.md#health-history).

Both use Eight Sleep's **private app API**, the same one the Home Assistant integration and HealthDash use. It is undocumented and can change or stop working without notice, so import while the Eight Sleep account still works, before cancelling the subscription.

## How it fits "no cloud"

The hub still never talks to Eight Sleep. The phone signs in, reads the nights and sends them to the hub over the local API. The password is used once and not kept. Nothing runs on a schedule: it is a button you press.

The Eight Sleep app's own client ID and secret are in the source (`EightSleepCloud.swift`, `tools/eightsleep/pull.py`). They are public already (pyEight), but shipping them in the app would block an App Store listing.

## History on the hub

**App:** Settings → Eight Sleep history. Sign in, then the sheet lists the sleepers Eight Sleep has on that login's bed: you, plus whoever Eight Sleep has on the other side (`GET /users/me`, then `GET /devices/{id}?filter=leftUserId,rightUserId`, then `GET /users/{id}` for a name). Pick a Bedussi profile for each, or Skip, then Import. Each mapped sleeper is imported in turn.

Defaults: you go to this phone's profile; the other sleeper to the profile on their side, if it isn't already taken. Every night a sleeper has goes to their profile, whichever side it was slept on, so a side swap in the past, or a profile moving sides later, doesn't move or hide any nights. If Eight Sleep won't let your login read the other sleeper's nights, the import stops with a message; they can import with their own login instead.

- The app walks back a month at a time from today (`EightSleepImport`), sending each month to the hub as it goes. It stops after 12 empty months in a row, or at 2014.
- Each night keeps the side Eight Sleep says it was on (`sessions[].device.side`), for calibration. It doesn't decide where the night shows.
- Eight Sleep marks last night `incomplete` for hours after you get up, while its app already shows it. Such a night is imported once you've been out of bed an hour, without its score (0 until then); importing again later fills it in. A night still in progress is skipped.
- Importing again replaces the nights already there and adds new ones, so it is safe to repeat or to stop half-way.
- The same sheet shows what the hub holds per profile and can remove a profile's imported nights. That removes only the hub's copy.
- The Sleep screen shows the profile's imported nights with "· Eight Sleep" after the times, next to the hub's own nights for the profile's side. On a day with both, the hub's own wins. They are never mixed into the hub's metrics.

**What is kept per night** (`ImportedNight`, about 8 KB): presence and sleep start and end, sleep, deep, REM, light, awake and WASO durations, Eight Sleep's score, the night's heart rate, HRV and breathing rate, toss-and-turns, snoring, the stage sequence, and these series:

| Series | Eight Sleep key | Interval |
|---|---|---|
| `heartRate` | `heartRate` | 5 min |
| `hrv` | `rmssd` (Eight Sleep's own `hrv` series is another measure, in the hundreds) | 5 min |
| `breathingRate` | `nemeanRespiratoryRate` (else `respiratoryRate`) | 1 h |
| `bedTempC` | `tempBedC` | 1 h |
| `roomTempC` | `tempRoomC` | 1 h |

Left out: performance windows, chronotype, routine scores and other app features that don't describe the night.

**Hub:** one file per profile and day, `DIR/imports/eight-sleep/<profile id>/<YYYY-MM-DD>.json` (mode 600). Routes in `API.md`.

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
