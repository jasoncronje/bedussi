# Daily prime notes

Written 2026-12-09. The hub side is built and tested (`crates/bedussi-hub/src/schedule/prime.rs`, API in [Daily prime](../API.md#daily-prime)).

> [!NOTE]
> Nothing here has run on the real bed.

## For the iOS app (another session owns it)

The app needs a setting for this; the hub has no UI.

- **Setting:** Settings → a "Prime daily" toggle and a time picker. Both fields are required; the reply is 200 `{"ok":true}`. Stored in shadow mode too.

  ```json
  {"type":"setDailyPrime","enabled":<bool>,"time":{"minutes":<0..1439>}}
  ```

- **Read it back** from the state object: `dailyPrime.enabled`, `dailyPrime.time.minutes`.
- **Last result:** show it under the toggle from `dailyPrime.last` (`null` until the first day): `outcome` is `ran`, `skipped` or `failed`, `reason` is a short sentence ready to show ("the left side is on", "Alex's night starts within an hour"), `atMs`, `date` (local `YYYY-MM-DD`).
- **Default** is off, 14:00, as in free-sleep. Suggest a time when nobody is in bed; the hub skips the day if a night runs or starts within the hour.
- **Models:** `HubCommand` / `HubWire` / `SimulatedHub` need the new command and field; `SimulatedHub` can just store the setting.

## When the hub skips a day

The hub considers the commands that it will send on the current tick. A fresh occupied reading on either side blocks the prime. A scheduled night, alarm or warm-up within the next hour also blocks it. See [Daily prime](../API.md#daily-prime) for the full rules.

## Left for the hub

- **Recalibration after a prime:** the hook is the comment after `prime_sent` in `spawn_scheduler` (`main.rs`). free-sleep recalibrates left at :00 and right at :30 of the prime hour, from the last 6 h of data.
- **Priming length:** unknown. The 60-minute clearance before a night assumes priming finishes well within an hour.

## Needs a real-bed check

> [!CAUTION]
> Get the owner's OK first: priming runs the pumps.

1. That frank's `13` actually primes and `water.isPriming` goes true, then false when done, and how long it takes.
2. That frank's reply to `13` is an ack the hub reads as success (the fake frank's ack is a guess), so `dailyPrime.last` shows `ran`, not `failed`.
3. Whether priming with a side on is harmful or just pauses it (the hub skips in that case either way).
