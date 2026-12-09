# iOS app: where it stands

Updated 2026-12-08.

## Done

- `BedussiKit`: profiles (name, left/right/both, pause when another profile takes the side), a three-phase night (Bedtime, Night, Dawn), several alarms per profile, Base presets shared by the bed, bedtime automation for Base and speaker, Nap, Cool fast, Away. `SimulatedHub` runs all of it. 19 tests pass (`swift test -j 3` in `BedussiKit`).
- The app, rebuilt to the mockups in `design/mockups/f*.png` (direction F: flat, hairlines, no cards). Two tabs, Bed and Sleep. Screens: Bed, profile switcher, Temperature, Alarms, alarm editor, alarm ringing, Elevation, Audio, Sleep, one chart per measurement, Settings, profile editor, first run.
- Installs on a phone with `scripts/phone-install.sh JDCDUO`.

## Not checked

- No screen has been looked at running. The app compiles and was installed on the iPhone Duo; nobody has compared it to the mockups yet.
- Pushed screens hide the system navigation bar. Whether swipe-back still works there is untested.

## Not done

- A network `HubClient` for the real hub (`docs/API.md`). The hub runs read-only on the Pod; the app still uses the demo bed.
- Pairing, the update prompt, export, the app icon.
- "Copy settings from" in the profile editor, saving a new Base preset, vibration pattern and strength in the alarm editor.
- BedussiKit's level-to-degrees formula differs from what the hub measured on the Pod (0 → 27.0 °C, +50 → 36.2, −50 → 21.0).

## Decisions

- Temperature shows as −10 to +10 by default; °C and °F are a setting on each phone.
- The Base and speaker are shared. At each profile's bedtime they follow that profile, so the last bedtime wins.
- Taking both sides pauses the other profile; it comes back when the side is free.

## Next step

Alex reviews the app on the Duo against the mockups. Then the network client.
