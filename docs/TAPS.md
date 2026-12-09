# Tap gestures: open items

The hub side is built (`crates/bedussi-hub/src/taps.rs`, API in [Tap gestures](API.md#tap-gestures)). Two things are left.

## 1. Check on the real bed (with Alex)

> [!CAUTION]
> Not done yet. The hub acts on the bed in control mode: ask first, check the mode (`GET /v1/health`), and stay at the bed.

1. Watch `journalctl -u bedussi-hub -f` and double-tap, then triple- and quad-tap, the left side, then the right. Each should log `Double tap on the left side` (etc.). If nothing logs, the counters do not move on a Pod 4 or the hub misses them: capture a few raw `DEVICE_STATUS` replies around a tap.
2. Check whether one physical gesture moves one counter only (a quad tap might also count as a double).
3. Ring a short test alarm (`du` 10 is enough) and double-tap: does it stop? Does frank stop it on its own before the hub's `16` arrives?
4. With both sides vibrating, tap one: does the partner's vibration come back (the hub re-sends it), and does `16` stop both sides?
5. Set a triple tap to `warmer` and check the level moves by 10 and holds until the next phase.

## 2. iOS settings screen (for the iOS session)

Not built; the iOS session owns the app.

- **Where:** a "Taps" row in bed or side settings, one section per side (Left, Right), three rows each: Double tap, Triple tap, Quad tap.
- **Choices:** each row picks one of Nothing, Warmer, Cooler, Stop alarm, Snooze alarm. Warmer and Cooler show a stepper for steps (1–10, shown as −10..+10 scale units). Snooze shows minutes (1–30, default 9).
- **Read:** `taps` in `/v1/state` (and SSE).
- **Write:** `action` omitted for Nothing. Defaults: double = Stop alarm.

  ```json
  {"type":"setTapAction","zone":"left","gesture":"double","action":{...}}
  ```

- **Footnote in the UI:** "Works only while Bedussi controls the bed."
- **Optional:** show a Stop button while `alarmRingingUntilMs` for a side is in the future (`stopAlarm` command).
- **Models:** `BedussiKit` needs a `TapAction`/`TapSettings` model and the `HubClient` command; `SimulatedHub` can ignore taps.
