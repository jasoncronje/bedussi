# Roadmap

Where Bedussi is going. No dates: it's built in spare time. For exactly what has been tested, see [Compatibility](compatibility.md).

## Works today

- Run the bed locally: temperature per side, profiles and nightly schedules, all on the hub.
- Move the Base and save presets.
- Play soundscapes on the Base speaker.
- Pair phones by QR code, with no account.
- Go back to Eight Sleep with one script, or to factory firmware with an update.

## Coming in v1

- **Alarms:** vibration per side, a gentle warm-up before wake, and an alarm sound.
- **Sleep metrics:** time in bed, heart rate, breathing rate, bed temperature and HRV per night. Shown as uncalibrated at first.
- **Presence:** knowing when each side is in or out of bed.
- **Home Assistant:** a native integration, installed through HACS and paired like a phone. No MQTT broker needed.
- **Hub admin in the app:** status, updates, logs, data export and restart.
- **Daily prime, tap gestures and Eight Sleep history import:** built, still being checked on a real bed.

## Later

- Calibrated metrics, sleep stages and time asleep.
- Autopilot: the night's temperature phases follow when you actually fall asleep, not the clock. It needs an optional helper on your own server at home; nothing leaves your network.
- Acting on presence (for example, start cooling when you get in).
- Raise the head automatically when you snore.
- Apple Health export.
- Shortcuts and Siri, widgets and Live Activities.
- Android app and web app, one shared Expo app ([plan](proposals/android-and-web.md)).
- Apple Watch app.
- Control away from home.
- Other Pod models.

## Not planned

- An App Store listing.
- A single "sleep score".
- Streaming music from your phone to the speaker.

Want something here sooner? [Open an issue](https://github.com/jasoncronje/bedussi/issues).
