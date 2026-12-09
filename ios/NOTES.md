# iOS app: where it stands

Updated 2026-12-08.

## Done

- `BedussiKit`: profiles (name, left/right/both, pause when another profile takes the side), a three-phase night (Bedtime, Night, Dawn), several alarms per profile, Base presets shared by the bed, bedtime automation for Base and speaker, Nap, Cool fast, Away. `SimulatedHub` runs all of it. 19 tests pass (`swift test -j 3` in `BedussiKit`).
- The app in its own look (captures in `design/screens/`): a colour ground that follows the temperature (blue cooling, amber warming, grey off, violet on Sleep), glass panels per feature, large semibold numerals, system bars and controls. Follows light and dark mode. Content is capped at 560pt wide so the unfolded Duo display stays readable.
- Installs on a phone with `scripts/phone-install.sh JDCDUO`.

## Checked

- Every screen was looked at on the `Bedussi Duo` simulator (outer display, dark and light; Bed also unfolded). Build, install and relaunch there before anything goes to the phone.
- Not checked: the ringing screen, the profile editor, first run in the new look, landscape.

## Not done

- A network `HubClient` for the real hub. Contract: `docs/API.md` (updated 2026-12-08): HTTPS on port 8790 with the certificate pinned from the QR code, `POST /v1/pair` for a per-phone token, SSE state, and `setLevel` / `setPower` / `prime` commands that work once the hub has taken over (`tools/hub/takeover.sh`, back with `restore.sh`). Make a pairing QR with `tools/hub/pair.sh`. The app still uses the demo bed.
- Pairing, the update prompt, export, the app icon.
- "Copy settings from" in the profile editor, saving a new Base preset, vibration pattern and strength in the alarm editor.
- BedussiKit's level-to-degrees formula differs from what the hub measured on the Pod (0 → 27.0 °C, +50 → 36.2, −50 → 21.0).

## Decisions

- Temperature shows as −10 to +10 by default; °C and °F are a setting on each phone.
- The Base and speaker are shared. At each profile's bedtime they follow that profile, so the last bedtime wins.
- Taking both sides pauses the other profile; it comes back when the side is free.

## Next step

Alex reviews the new look on the Duo. Then the network client.
