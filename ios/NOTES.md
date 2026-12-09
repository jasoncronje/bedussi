# iOS app: state

Checkpoint 4 of the [PRD](../docs/PRD.md), started 2026-12-08 before the hub program (checkpoint 2) exists.

## Layout

- `BedussiKit/`: Swift package. Domain models, the `HubClient` protocol, and `SimulatedHub`, an in-app hub that keeps state in a file. No UI. `swift test -j 3` runs on the Mac.
- `Bedussi/`: the SwiftUI app, iOS 26 minimum, main-actor by default.
- `project.yml`: XcodeGen spec. Run `xcodegen generate` in `ios/`; the `.xcodeproj` is not committed.

Build: `xcodebuild -project Bedussi.xcodeproj -scheme Bedussi -destination 'generic/platform=iOS Simulator' -derivedDataPath build -jobs 4 build`

Install on a phone: `scripts/phone-install.sh JDCDUO` (signs with the App Store Connect key named in `.env.signing`).

## Done

- Every screen in PRD 5.14 except pairing and the update prompt, against the simulated hub: bed mode, profiles, temperature, weekly schedules, alarms (vibration, thermal wake, sound, snooze, stop), Base (angles, flat, presets), speaker (soundscapes, timer, volume), nightly metrics with charts.
- Bonjour browse for `_bedussi._tcp` on the onboarding screen. Found hubs are listed but cannot be paired.
- 22 unit tests for the models and the simulated hub pass.
- The app builds for the simulator with no warnings.

## Not done

- **No screen has been checked.** It installs and launches on the iPhone Duo (2026-12-08), but nobody has reviewed the screens yet.
- Real hub client, QR pairing, encrypted transport (PRD 5.11). Blocked on the hub's local API, which is not designed.
- Update prompt (PRD 5.13). Blocked on the release pipeline.
- App icon.
- TestFlight build.

## Placeholders to replace with real values

- `BaseLimits` (60° head, 45° feet) and the angle unit: the Base's scale is not decoded from the Bluetooth capture.
- Soundscape list: comes from the hub; the six in `HubSnapshot.demo` are invented.
- `_bedussi._tcp`: service name picked here, to be confirmed when the hub advertises.
- `SimulatedNights`: invented vitals.

## Next step

Run it on a simulator and fix what looks wrong. Then write the hub's API contract so `HubClient` gets a network implementation.
