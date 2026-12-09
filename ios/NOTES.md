# iOS app: where it stands

Updated 2026-12-08.

## Done

- `BedussiKit`: profiles (name, left/right/both, pause when another profile takes the side), a three-phase night (Bedtime, Night, Dawn), several alarms per profile, Base presets shared by the bed, bedtime automation for Base and speaker, Nap, Cool fast, Away. `SimulatedHub` runs all of it. 29 tests pass (`swift test -j 3` in `BedussiKit`).
- `NetworkHub` in BedussiKit: the real hub over HTTPS (`docs/API.md`). `PairingLink` reads the QR URL, `NetworkHub.pair` pairs and returns `HubCredentials` (keep them in the Keychain), the certificate is pinned on every request, `snapshots()` follows `/v1/events` and reconnects, `connections()` reports live / offline / shadow mode / revoked, and `send` runs temperature, Cool fast, prime, profile and nap commands (Base, speaker and ringing alarms throw `HubError.rejected` until the hub does them). The hub stores the profiles and runs their nights itself (`docs/API.md`, Schedules); its profiles replace the app's in the snapshot once it has any. Checked against the Pod on 2026-12-08: `BEDUSSI_PAIR_URL="$(tools/hub/pair.sh | tail -1)" swift test --filter liveHub` pairs, reads live state, refuses a wrong pin, then unpairs.
- The app in its own look (captures in `design/screens/`): a colour ground that follows the temperature (blue cooling, amber warming, grey off, violet on Sleep), glass panels per feature, large semibold numerals, system bars and controls. Follows light and dark mode. Content is capped at 560pt wide so the unfolded Duo display stays readable.
- Installs on a phone with `scripts/phone-install.sh JDCDUO`.

## Real hub

- The app pairs from a `bedussi://pair` link (scan the QR from `tools/hub/pair.sh` with the Camera app, or paste the link), keeps the credentials in the Keychain and follows the hub with `NetworkHub`. Settings can show a QR for another phone and leave the hub.
- In shadow mode, or offline, temperature, Nap, Cool fast and Prime are disabled; the status line says why. Elevation and Audio are hidden because the hub does not serve them.
- Checked on the simulator against the Pod on 2026-12-09: paired, live state arrived, a profile saved, the pairing QR drawn.
- **In control mode, saving a profile runs its night at once.** The test profile "Me" switched the left side on for about 90 seconds; it is now set to Away.
- The simulator build must be signed ad hoc (`CODE_SIGN_IDENTITY=-`) or the Keychain refuses to save.
- The hub has two devices named "Bedussi Duo" from the simulator: one in use, one whose token was lost when the Keychain save failed.

## Checked

- Every screen was looked at on the `Bedussi Duo` simulator (outer display, dark and light; Bed also unfolded). Build, install and relaunch there before anything goes to the phone.
- Not checked: the ringing screen, the profile editor, first run in the new look, landscape.

## Not done

- An in-app QR scanner (pairing uses the Camera app and the `bedussi://pair` link), a device list, the update prompt, export.
- "Copy settings from" in the profile editor, saving a new Base preset, vibration pattern and strength in the alarm editor.
- BedussiKit's level-to-degrees formula differs from what the hub measured on the Pod (0 → 27.0 °C, +50 → 36.2, −50 → 21.0).

## Decisions

- Temperature shows as −10 to +10 by default; °C and °F are a setting on each phone.
- The Base and speaker are shared. At each profile's bedtime they follow that profile, so the last bedtime wins.
- Taking both sides pauses the other profile; it comes back when the side is free.

## Next step

Alex pairs his phone. Then alarms that ring on the phone, sleep history from the hub, and a device list.

## Manual pairing (2026-12-09, waiting on the hub)

- Done: onboarding has "Enter manually" in place of Paste. `ManualPairSheet` takes an address and a 6-digit code, `NetworkHub.identify` reads `/v1/health` unpinned and notes the certificate, the sheet shows the check ("A1B2 C3D4", the first 8 hex of the fingerprint), and Pair posts the code with that fingerprint pinned. Checked on the simulator against the real hub up to the hub refusing a dummy code.
- Left: the hub doesn't make or accept 6-digit codes yet. Asked of the hub thread: `shortCode` from `bedussi-hub pair` and `POST /v1/pairing-codes`, accepted in `code` on `POST /v1/pair`, voided after 5 wrong tries, printed with the check by `tools/hub/pair.sh`.
- Next: when the hub thread replies, match its field names and limit rule, pair the simulator with a real short code, then show the short code and check on Settings → Pair another phone.
