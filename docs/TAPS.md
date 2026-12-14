# Tap gestures: open items

The hub side is built (`crates/bedussi-hub/src/taps.rs`, API in [Tap gestures](API.md#tap-gestures)). Two things are left.

## 1. Check on the real bed

> [!CAUTION]
> Not done yet. The hub acts on the bed in control mode: ask first, check the mode (`GET /v1/health`), and stay at the bed.

Found 2026-12-14 at a real alarm: frank stops the tapped side's vibration on its own ("dismissing alarm (2 taps)", `[TTC] side 0, taps 2, … alarm 1` in its journal), the hub logged no tap, and its next 3-minute vibration started both sides again. A second double tap on the same side dismissed the other side's vibration. The hub now reads `dismissAlarm` for this; confirm at the next alarm that it logs `frank dismissed the alarm on the … side`.

1. Watch `journalctl -u bedussi-hub -f` and double-tap, then triple- and quad-tap, the left side, then the right. Each should log `Double tap on the left side` (etc.). If nothing logs, the counters do not move on a Pod 4 or the hub misses them: capture a few raw `DEVICE_STATUS` replies around a tap.
2. Check whether one physical gesture moves one counter only (a quad tap might also count as a double).
3. Ring a short test alarm and double-tap: it should snooze (9 min) on both sides, without the side cooling. Then triple-tap when it rings again: it should stop and turn the bed off. Check the log says `(Triple tap)` for the triple; if frank dismisses a triple as a double (no `tripleTap` rise), triple-to-stop cannot work from frank's counters.
4. With both sides vibrating, tap one: does the partner's vibration come back (the hub re-sends it), and does `16` stop both sides?
5. Set a triple tap to `warmer` and check the level moves by 10 and holds until the next phase.

## 2. iOS settings screen

Built, in each profile's editor (Settings → a profile → Tap gestures; `ios/Bedussi/Settings/ProfileEditor.swift`, `TapRow.swift`, captures `ios/design/screens/profile-taps-*.png`). Each gesture picks Nothing, Warmer or Cooler (a Stop or Snooze set before stays offered). A second section, "While an alarm rings", picks Nothing, Snooze alarm (with "For", minutes) or Stop alarm per gesture; default double snooze 9 min, triple stop. Warmer and Cooler move 1 point per tap; the apps have no amount setting (a larger `steps` set through the API, or carried over from free-sleep, is kept until the action is changed). They are the profile's own (`taps` in the profile), saved with it; the side's unpaused profile decides what a tap does, so switching profiles switches taps. New profiles start with the defaults (double tap cooler 1, triple tap warmer 1); while an alarm rings the "While an alarm rings" gestures apply. The section is hidden on a hub that doesn't serve `taps`.
- **Optional, not built:** show a Stop button while `alarmRingingUntilMs` for a side is in the future (`stopAlarm` command).
