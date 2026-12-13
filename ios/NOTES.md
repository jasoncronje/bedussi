# iOS app: where it stands

Updated 2026-12-11.

## Done

- `BedussiKit`: profiles (name, left/right/both, paused, at most one active profile per side), a three-phase night (Bedtime, Night, Dawn), several alarms per profile, Base presets shared by the bed, bedtime automation for Base and speaker, Nap, Cool fast, Away. `SimulatedHub` runs all of it. 29 tests pass (`swift test -j 3` in `BedussiKit`).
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
- Not checked: the profile editor, first run in the new look, landscape.

## Not done

- An in-app QR scanner (pairing uses the Camera app and the `bedussi://pair` link).
- "Copy settings from" in the profile editor, saving a new Base preset.

## Decisions

- Temperature shows as −10 to +10 by default; °C and °F are a setting on each phone.
- The Base and speaker are shared. At each profile's bedtime they follow that profile, so the last bedtime wins.
- One active profile per side (2026-12-09). The hub refuses a save, resume or side change that would clash and never pauses or resumes a profile by itself; the app asks first and pauses the other profile (see below).

## Next step

The owner pairs a phone. Then alarms that ring on the phone, sleep history from the hub, and a device list.

## Manual pairing (2026-12-09)

Onboarding has "Enter manually" in place of Paste: an address and the hub's 6-digit code, then the certificate check ("A1B2 C3D4") to confirm before pairing. The hub issues the short code since dbc0e73 (docs/API.md, "Pairing by hand"); `tools/hub/pair.sh` prints address, code and check, and Settings → Pair another phone shows the same three under the QR. After 5 wrong codes in a row the hub voids every short code, and a voided code looks like a wrong one (403). Checked: the simulator paired with the real hub by typed code, showed the pair-another-phone rows, then left the hub.

## Speaker on the real hub (2026-12-09)

`NetworkHub` sends `setVolume`, `playSound` and `stopSound` and reads the hub's `speaker` state (hub ddc5b5e), so the Audio panel and screen show on the real hub with its four sounds. "Play at bedtime" is hidden there (`BedStore.playsAudioAtBedtime`): the hub stored it but didn't run it. Since 2026-12-11 the hub's code runs it (`crates/bedussi-hub/src/schedule/bedtime_sound.rs`, docs/API.md "Sound at bedtime"): the switch can show once a hub build with it is installed and checked on the real speaker, which is not done yet. Checked: the simulator read the real hub's sounds and volume. Not checked: play, stop, volume and the sleep timer on the real speaker, since that makes sound in the bedroom.

## Elevation on the real hub (2026-12-09)

The Elevation panel and screen show on the real hub when its Base is connected. The hub stores no presets, so `WireState.Base.apply` gives a connected Base `BasePreset.builtIn` (Flat, Sleep, Relax, Read, fixed ids, clamped to the hub's limits); they live in the app only. Presets show SF Symbols (`BasePreset.icon`); head and feet each have a minus and a plus key, a degree a tap, sent as one move after 0.4 s (Alex asked for keys, not sliders); the bed-angle drawing (`BaseGlyph`) is gone. "Automatic" shows on the real hub once it stores presets (`BedStore.movesBaseBySchedule`). Checked: the simulator read the real Base (0°/0°) and showed the panel. Not checked from this session: moving the real Base, since someone may be on it.

## Editing Base presets (2026-12-09)

Elevation has a Presets section: Sleep, Relax and Read each open `PresetEditor` (head and feet keys, "Use the bed's position"). Flat is fixed at 0° and 0° and not listed. A hub that stores presets (`presets` in the state) gets `savePreset`/`deletePreset` and shows "Automatic"; the phone's `base-presets.json` is sent up once and removed ([base-presets.md](../docs/notes/base-presets.md)). An older hub keeps the presets on the phone in that file. Checked: edited and restored Sleep against the real hub in the simulator; the Base was not moved.

## Eight Sleep history (2026-12-09)

Settings → Eight Sleep history signs in to Eight Sleep from the phone, walks back a month at a time and sends each night to the hub (`docs/IMPORT.md`). `NetworkHub.nights(for:)` now returns those imported nights, so the Sleep screen shows them with "· Eight Sleep". BedussiKit: `EightSleepCloud`, `EightSleepImport`, `ImportedNight`. Checked: 41 BedussiKit tests, the parser against 9 real days (`realDays`), the sheet in light and dark on a throwaway Duo simulator paired to the Pod. Not checked: a full import, because the Pod's hub build has no import routes yet.

The sheet signs in first, lists Eight Sleep's sleepers on that bed (`EightSleepCloud.sleepers`) and maps each to a profile or Skip (`EightSleepImport.Mapping`). Checked: 47 BedussiKit tests and the app build. Not checked on a simulator: the mapping step, since reaching it needs a real Eight Sleep sign-in.

## Presence labels (2026-12-09)

Settings → In-bed labels opens Labels, which starts with "Who's in bed" (it was at the top of Sleep until 60d6b0b, moved because it covered the report): per side, an In bed and an Out key (the side's last label tonight is filled in) and "In bed since 23:14". A tap sends the label to the hub (`POST /v1/presence/labels`, docs/API.md) and shows "Left in bed at 23:14 · Undo" for 20 s. Below it, every label by night, each with a remove key. Labels change nothing on the bed. On a hub without the label routes the panel hides. BedussiKit: `PresenceLabel`, three `HubClient` methods; the demo bed keeps labels in memory. A debug build launched with `-demo` shows the demo bed for one launch without leaving the paired hub. Checked on the Bedussi Duo simulator, dark and light, demo bed: tap, undo, the list; against the real hub (old build): the panel hides. Not checked: labels on the real hub, until it runs a build with the routes.


## One active profile per side (2026-12-09)

The hub refuses (409) a new profile, a resume or a side change that would put two active profiles on a side; a `both` profile clashes with any other; Away doesn't free the side ([API.md](../docs/API.md#profile-conflicts)). The app no longer relies on the hub pausing the other profile:

- **Profile editor:** a Paused switch. Picking a taken side, or switching Paused off, shows a card naming who has the side, with "Pause <them>" or "Pause <this one> instead"; Done waits for a choice. Saving pauses the other profile first, then saves (`BedStore.claim`). A hub refusal stays in the sheet under the card.
- **Bed screen:** a paused profile shows "Paused" and a card: "Turn on", or "Pause <them> and turn on" when the side is taken. A clash the hub already holds shows "<them> also runs on the left side" with a pause for either.
- Settings lists a clashing profile as "clashes with <name>". The app works conflicts out from the profiles (`HubSnapshot.profileConflicts`), the same rule as the hub's `profileConflicts`.
- `SimulatedHub` follows the same rule.

Checked on the Bedussi Duo simulator with the demo bed (`-demo`), dark and light (`design/screens/profile-side-claim-*`, `bed-paused-*`): Me to both sides pausing Partner, Partner turned back on pausing Me, "Pause Me instead". Not checked on screen: the hub's refusal text and the card for an already-stored clash, since the demo bed can't hold one.


## Alarms on the phone (2026-12-09)

- **Ringing screen** (`AlarmRingingView`): the time now, "Alarm · 6:30", who and which side, what rings ("Vibration and Chimes"), a bar to when the hub stops it by itself (3 min), Snooze (9 min) and Stop. Both go to the hub (`stopAlarm`/`snoozeAlarm` with the alarm's id, hub ba0ce99), and the screen leaves when the hub's `alarms` says so.
- **Snoozed:** the Bed alarm panel shows the ring-again time in the warm colour, "Snoozed · rings again in 8 min", and Stop (which cancels the snooze).
- **Alarm volume (2026-12-09):** each alarm has `soundVolume` (Volume slider under Sound, 10–100). Until it's moved, the alarm plays at the speaker's (sleep sounds) volume and the slider shows that. Try it plays at it too. Needs hub with `soundVolume`; an older hub ignores it.
- **Try it hit area (fixed 2026-12-09):** a `.plain` button only takes taps on its drawn pixels, so the Try it bar answered only on the words; on a phone it seemed dead. Wide buttons need `.contentShape(.rect)` on the label (as `Row` and `GlassKey` have). Try it now shows why it can't ring (offline, Eight Sleep runs the bed) and send errors in the sheet, where the app's alert can't show.
- **Editor:** Sound is its own list (None = vibration only, then every hub sound), first after the days; Vibration has the switch, Rise/Double and a Strength slider (10–100 %). Try it rings the profile's side for 10 s with the unsaved settings (`previewAlarm`), counting down on the button; it warns when the alarm would ring nothing.
- **In the background:** local notifications (`AlarmNotifications`). The hub cannot wake a phone, so the phone schedules its own from the ringing profile's alarms (one per weekday, repeating; one for a one-time alarm; one at a snooze's ring-again time), refreshed on every hub state. Stop and Snooze on the notification open the app and send to the hub. Delivered ones are cleared when the alarm is no longer ringing. They are time-sensitive in intent, but without the Time Sensitive entitlement iOS treats them as ordinary (they still sound and show on the lock screen; Focus can hold them). The app uses the time zone of the bed. It uses the phone clock if the hub omits the zone or iOS cannot resolve it. A wake in a missing hour shifts forward by the clock change. The next sync after that wake restores the weekly repeat. The demo bed schedules none.
- If the profile chosen to ring on this phone is not on the bed, the profile shown rings.
- Debug launch arguments: `-demo -demo-ringing` / `-demo -demo-snoozed` start the demo bed with its first alarm ringing or snoozed.

Checked on the Bedussi Duo simulator, demo bed, dark and light (`design/screens/alarm-*`): editor, Try it countdown, ringing screen, Snooze to the snoozed panel, Stop. Not checked: notifications firing (simulator, real hub), Try it, Stop and Snooze on the real bed (it acts on the bed), whether the hub's `alarms` reaches the app from the Pod before the main session deploys ba0ce99.

## Hub admin and updates (2026-12-09)

Settings → the hub's row (it shows the version, and an Update badge when one waits) opens **Hub** (`Bedussi/Hub/`):

- **Updates:** the app checks GitHub Releases for the hub's channel at most every 6 hours (Check forces it), shows the new version and its notes, and installs only after a confirm: download, size and SHA-256 check, upload, install, then it follows the restart until the hub confirms or rolls back (`HubUpdater`, docs/API.md Updates). Then "Now on 0.3.0" or "Went back to 0.2.0" with the hub's reason. Channel menu, last update (installed or rolled back), and Go back to the previous version (confirm).
- **Status:** frank (bed controller), the hub's clock against the phone's, storage, running since (`GET /v1/logs`, `GET /v1/storage`).
- **Tools:** Logs (All / Problems, share), Paired phones (remove any but this one, confirm), Export data (share sheet with the SQLite file), Restart the hub (confirm; never switches the bed off).
- The demo bed uses `DemoHubAdmin` and `DemoReleases`: a made-up 0.2.0 hub with 0.3.0 waiting.

Checked on the Bedussi Duo simulator with the demo bed, dark and light (`design/screens/hub-*`, `settings-hub-light`): the update offer, the confirm, the install steps through to "Now on 0.3.0", logs, paired phones. Not checked: any of it against the real hub (it runs a build without `/v1/logs` and `/v1/restart`, and installing or restarting there acts on the bed's hub), a real GitHub release (none published yet), the export share sheet, restart.

## TestFlight (2026-12-11)

- App record "Bedussi" (bundle ID `io.cronje.bedussi`, SKU `bedussi`) exists in App Store Connect. The API can't create app records; it was made in the web UI.
- Build 0.1.0 (1) uploaded 2026-12-11. Internal group "Household" gets every build; the owner is in it.
- New build: bump `CURRENT_PROJECT_VERSION` in project.yml, then archive (Release, `generic/platform=iOS`) and `xcodebuild -exportArchive` with `method app-store-connect`, `destination upload`, both signed with the API key from `.env.signing` and `-allowProvisioningUpdates`. Builds expire after 90 days.
- Internal testers must be App Store Connect users on the team (Users and Access). An external group would need Apple's beta review.
- `ASC_PRIVATE_KEY_OP_REF` in `.env.signing` points to a 1Password field that itself holds another `op://` reference; resolve it twice (phone-install.sh does).

## Movement on the Sleep screen (2026-12-11)

A night with movement lists "Movement" between HRV and Bed temperature, with the share of the time in bed spent moving; its screen (`MovementChart.swift`) shows that share and thin bars through the night, one per 5 to 30 minutes, in the metric chart's frame. `VitalSample.movement` is the hub's `movement` (docs/API.md): the share of the time spent moving, 0 to 1, nil where it wasn't measured. The row hides on nights without it (Eight Sleep imports). The demo bed makes some up. Checked on the Bedussi Duo simulator, demo bed, dark and light (`design/screens/movement-*`); 67 BedussiKit tests.

Not there yet: `NetworkHub.nights(for:)` still returns none of the hub's own nights (only Eight Sleep imports reach the Sleep screen), so on a real hub this screen has nothing to show until the app reads `/v1/sessions` and `/v1/sessions/<id>`.

## Degrees match the hub (2026-12-11)

`Temperature` (BedussiKit) now converts levels the way the hub does (`crates/bedussi-hub/src/level.rs`), from its three measured points: 0 → 27.0 °C, +50 → 36.2 °C, −50 → 21.0 °C. Two slopes: °C = 27.0 + level × 0.184 from 0 up, 27.0 + level × 0.12 below 0; °F = °C × 1.8 + 32; back, the nearest level, kept inside −100 to 100. Before, it was free-sleep's nominal °F = 82.5 + level / 100 × 27.5 (0 → 28.1 °C, +50 → 35.7, −50 → 20.4). The ends are extrapolated (−100 → 15.0 °C, +100 → 45.4 °C) and the calibration is provisional on the hub too; change both together.

- Shown in °C: 0 is 27.0°, +5 is 36.0° (36.2 rounded to the half degree), −5 is 21.0°. In °F: 81°, 97°, 70°. A tap of plus or minus is still half a degree Celsius or one degree Fahrenheit, which is 2 to 5 levels depending on the side of 0.
- Tap gestures (profile editor): "By" is ten levels a step, so it now reads 1.8 °C warmer but 1.2 °C cooler (3 °F and 2 °F).
- The −10 to +10 scale, the default, is unchanged.
- The Expo app (`expo/src/design/format.ts`) still has the old formula; filed in Todoist.

Checked: 72 BedussiKit tests (`swift test -j 3`), with the three points, every level there and back in both units, and one display step per tap.

## Daily prime (2026-12-11)

Settings → The bed, under "Prime the water" (`Bedussi/Settings/DailyPrimeRows.swift`): a "Prime every day" switch; while it is on, "Prime at" opens the time wheel, and the last day's result sits under it on its own line ("Primed today at 14:00", "Skipped today: the left side is on", "Failed yesterday: …", with the hub's reason as it sends it). Each change sends `setDailyPrime` with both fields ([API.md](../docs/API.md#daily-prime), [daily-prime.md](../docs/notes/daily-prime.md)). The rows hide on a hub that doesn't serve `dailyPrime`. Offline they are disabled; in shadow mode they work (the hub stores the setting) and the switch reads "Eight Sleep primes for now".

BedussiKit: `DailyPrime` (enabled, time, last result), `HubSnapshot.dailyPrime`, `HubCommand.setDailyPrime`. The demo bed stores the setting and never primes by itself; it starts on at 14:00 with a made-up skipped day.

Checked: 74 BedussiKit tests (the command's JSON, the state from docs/API.md, an unknown outcome, the demo bed). On the Bedussi Duo simulator, demo bed, dark and light (`design/screens/settings-daily-prime-*`): the rows, a new time from the wheel, switching it off. The same run looked at degrees after the formula change: °C on the Bed screen (27.0° / 21.0° / 27.0° tonight, half-degree steps both ways), °F (81° / 70° / 81°), and the tap gesture amounts (1.8 °C warmer, 1.2 °C cooler). Not checked: against the real hub (it would change the bed's setting), the shadow-mode and offline wording, a result from another day.

## Nights and naps: edits, settings, rebuild (2026-12-11)

The app reads and corrects the hub's sleep sessions ([API.md](../docs/API.md) "Sleep sessions", "Session settings", "Hand edits", "Rebuilds and hindsight"; [SESSIONS.md](../docs/SESSIONS.md)).

- Since 2026-12-12 the Sleep screen shows a day at a time (`Sleep/SleepDay.swift`, mockup I direction A): every night and nap that ended that day adds to the big total, a line from 6 PM the evening before shows when each was (naps amber), and the strip stacks a short amber bar per nap. One session: its measurements and its editor below. More than one: a "Sessions" list, each opening its own screen (`SleepSessionView`: figure, measurements, editor), then "The whole day" measurements (samples joined, reported figures weighted by time in bed; charts draw each session as its own line). The editor (`Sleep/SessionEditor.swift`, `SessionEditor`): "Counts as" Night / Nap, "Got in" and "Got out" on a date and time wheel (`Design/MomentSheet.swift`, kept inside the hub's rules: out after in, not in the future), "The bed saw a night" with "Put back" once edited, and "Delete this night" (asks first). Deleted ones come back from Settings → Data → Deleted nights (`DeletedSessionsView`).
- Settings → Data → "Sleep sessions" (`Settings/SessionSettingsView.swift`): shortest night or nap, how long a night is at least, longest time out of bed (`Design/DurationSheet.swift`, hours and minutes inside the hub's ranges); "From now on" or "Rebuild the past too"; bed mode (Automatic or one of the modes, asks first because it changes whose time counts); "Rebuild the past" with a confirm, "Rebuilding" while it runs (polled every 1.5 s) and the last run's time, reason and counts, or its error.
- All calls go through `BedStore` (`loadSessions`, `editSession`, `changeSessionSettings`, `rebuildSessions`, `loadSessionSettings`). `hasSessions` is false until `GET /v1/sessions/settings` answers, so every row hides on a hub without these routes (404 or 405 becomes `HubError.notFound`). Controls are disabled offline. After an edit or a finished rebuild the Sleep screen's nights reload.
- BedussiKit (commit 56bc6d61): `SleepSession`, `SessionEdit`, `SessionSettings`, `BedModeSetting`, `SessionRebuild`, `SessionSettingsState`, `SessionSettingsChange`, six `HubClient` calls, `NetworkHub+Sessions.swift`. The demo bed (`DemoSessions.swift`) keeps its nights and naps as sessions, applies edits under the hub's rules, keeps deleted ones, and runs a four-second rebuild that leaves edited and deleted entries alone.

Checked: 91 BedussiKit tests (`swift test -j 3`), 17 of them new: the JSON examples from docs/API.md, the 404/405/409 answers, what an edit and a settings change send, the demo bed's edits, delete and bring back, settings, rebuild. On the Bedussi Duo simulator, demo bed, dark and light (`design/screens/sleep-sessions-row-*`, `sessions-*`, `session-*`): the Sleep row, the list, flipping a night to a nap, moving "Got in" by an hour (time in bed followed), "Put back", the delete confirm, the Deleted section and "Bring back", the settings screen, the duration wheel, a rule change with "Rebuild the past too" starting a rebuild, the bed mode menu and its confirm, the rebuild confirm, "Rebuilding" and the finished line.

Not checked: any of it against the real hub (edits, settings and a rebuild change its stored history; filed in Todoist for the owner), the offline state and the hidden rows on an older hub (neither is reachable on the demo bed; the 404/405 mapping has a unit test), a failed rebuild's line on screen.

Since 2026-12-12 `NetworkHub.nights(for:)` builds the hub's own nights and naps from its sessions (`hubNights` in `NetworkHub+Sessions.swift`; `NightSummary.kind` and `sessionID` say which and link the editor): averages from the session summary, and for the newest ten the 10 s points from `GET /v1/sessions/<id>` as chart samples.

## Profile names differ (2026-12-10)

No two profiles share a name, compared trimmed and ignoring case; the hub answers 409 `There's already a profile called Alex. Pick another name.` (docs/API.md, saveProfile). BedussiKit: `HubSnapshot.profileWithSameName(as:)` (a profile keeping the name it is stored under passes, so an older hub's duplicates can still be saved), `duplicateNameMessage`, `sentenceName`. `SimulatedHub` refuses the same way.

- **Profile editor:** a taken name shows the message under the Name field and Done stays off. A 409 from the hub shows in the sheet like the other refusals.
- **Old duplicates:** where the app names a profile in a sentence (side-claim cards, Settings "clashes with", the profile menu's VoiceOver labels, Delete, alarm notifications, the Eight Sleep import sheet), two profiles of one name read "Alex (left side)" and "Alex (both sides)"; same side adds "on"/"paused", else a number.
- Debug launch argument: `-demo -demo-same-names` gives the demo's second profile the first one's name, on both sides and paused.

Checked on the Bedussi Duo simulator, demo bed, dark and light: the Bed screen's paused card with two "Me" profiles, the menu labels, the editor refusing "ME ". Not checked: the hub's own 409 (its build with the rule isn't on the Pod yet).

## Night start and the hub's phase (2026-12-12)

- **Tonight card** (`Bed/TemperatureSection.swift`): while a night that started early runs, a line under the phases reads "Night started 21:40, in bed" or "…, turned on and in bed" (`NightStart.earlyStart(of:at:)`, from the hub's `nightStart.earlyStarts`).
- **The highlighted phase** is the hub's `profileStages` for the profile's side (`HubSnapshot.phase(of:at:)`); it follows early starts and follow sleep. During an alarm it keeps the clock's phase; a hub that doesn't serve stages, and the demo bed, go by the clock as before. Turning a side on sends that phase's level.
- **Settings → Labs → Bedtime**: "Start the night when I get into bed" sends `setNightStart` `on` or `shadow`. Hidden on a hub without `nightStart`.
- BedussiKit: `NightStart`, `RunningStage`, `HubSnapshot.nightStart` and `runningStages`, `HubCommand.setNightStart`. The demo bed stores the mode. Debug launch argument `-demo -demo-early-start`: the first profile's bedtime is an hour away and its night started 20 minutes ago.

Checked: 103 BedussiKit tests (5 new in `NightStartTests`: the command, docs/API.md's state, unknown values, tonight's early start, the hub's phase over the clock's). On the Bedussi Duo 2 simulator, demo bed, light: the line on the Tonight card with Bedtime highlighted, the Labs switch on and off. Not checked: dark mode, the real hub's stages on screen (needs a night).

## Bedtime routines (2026-12-12)

- The Bedtime row (Bed and Temperature screens) opens `BedtimeView`: week strip, routines, usual bedtime. `RoutineEditor` edits one. Jason chose this over mockup J's new Tonight panel.
- Hub runs `routines` (docs/API.md, Bedtime routines). A hub without that code keeps the field but does not run it.
- Hub deployed and the app installed on the phone (2026-12-12). Left: Android/web and MCP (separate Todoist task).
