# Tap gestures: open items

The hub side is built (`crates/bedussi-hub/src/taps.rs`, API in [Tap gestures](API.md#tap-gestures)). Two things are left.

## 1. Check on the real bed

> [!CAUTION]
> Not done yet. The hub acts on the bed in control mode: ask first, check the mode (`GET /v1/health`), and stay at the bed.

On December 16, 2026, the Pod 4 sensor recorded three taps during an alarm. The hub saw a dismissal without a matching gesture counter. It treated the gesture as a double tap and snoozed the alarm.

The hub now reads the tap count from the frank journal when the gesture counter is missing. It accepts alarm events on the same side within the last poll interval, up to three seconds. If the journal lacks a matching event, the hub logs the fallback and uses a double tap.

1. Watch `journalctl -u bedussi-hub -f` and double-tap, then triple- and quad-tap, the left side, then the right. Each should log `Double tap on the left side` (etc.). If nothing logs, the counters do not move on a Pod 4 or the hub misses them: capture a few raw `DEVICE_STATUS` replies around a tap.
2. Check whether one physical gesture moves one counter only (a quad tap might also count as a double).
3. At the next alarm, double-tap to snooze both sides for nine minutes. When the alarm returns, triple-tap to stop it. Look for `(Triple tap)` and `tap stops alarm`. Make sure that both sides turn off and the alarm stays silent after nine minutes.
4. With both sides vibrating, tap one: does the partner's vibration come back (the hub re-sends it), and does `16` stop both sides?
5. Set a triple tap to `warmer` and check the level moves by 10 and holds until the next phase.

## 2. iOS settings screen

Built, in each profile's editor (Settings → a profile → Tap gestures; `ios/Bedussi/Settings/ProfileEditor.swift`, `TapRow.swift`, captures `ios/design/screens/profile-taps-*.png`). Each gesture picks Nothing, Warmer or Cooler (a Stop or Snooze set before stays offered). A second section, "While an alarm rings", picks Nothing, Snooze alarm (with "For", minutes) or Stop alarm per gesture; default double snooze 9 min, triple stop. Warmer and Cooler move 1 point per tap; the apps have no amount setting (a larger `steps` set through the API, or carried over from free-sleep, is kept until the action is changed). They are the profile's own (`taps` in the profile), saved with it; the side's unpaused profile decides what a tap does, so switching profiles switches taps. New profiles start with the defaults (double tap cooler 1, triple tap warmer 1); while an alarm rings the "While an alarm rings" gestures apply. The section is hidden on a hub that doesn't serve `taps`.
- **Optional, not built:** show a Stop button while `alarmRingingUntilMs` for a side is in the future (`stopAlarm` command).
