# iOS to Android port: state

Done: every screen in ios/Bedussi is ported. Checked on the Android emulator (dev
build 763664a5, paired with a real hub) in light and dark: Bed, Sleep and a
metric, Settings, Hub with Logs and Paired phones, Temperature, Alarms with
the editor and its Sound, Vibration and Thermal pages, Elevation, Audio, the
profile menu and editor, and the pairing code sheet. Typecheck and lint are
clean on src/app, src/components, src/design and src/dev.

Run Metro without CI=1 (CI=1 turns off file watching). Turn off the dev
client's floating Tools button in its dev menu: it sits on the gear key.

Left: two late additions not tried on a device: telling the hub its time
zone (hub/context.tsx; the real hub already had one), and pairing from a
bedussi://pair link opened in another app (app/+native-intent.tsx; a phone
already paired just opens the bed). Alarm notifications' Stop and Snooze
buttons are untested too: that needs an alarm ringing on the real bed.

The emulator showed the notification prompt with dev build 81c5ed3e and the real hub.
The current app queues dates in the time zone of the bed. It queues up to 56 days or 336 repeat alerts.
The app refills the queue on return and on hub updates. The new schedule and bedtime editor still need device tests.
Android 14+ denies exact alarms by default, which lets
Android deliver up to an hour late; the Alarms page then offers "Allow
exact alarms" (components/alarms/RingOnTime.tsx), which opens the system
setting and reschedules on time once allowed (checked: window=0).

Done since: The hub sends bed temperature in °C everywhere (sessions and
metrics too), so the app's scaling of values over 100 is gone. Export data on Android saves "Bedussi <day>.db" to the cache
and opens the share sheet (expo-file-system, expo-sharing). Custom alarm
tones: add from an audio file (expo-document-picker, POST /v1/sounds),
rename and delete, on the alarm's Sound page. Android shows "Sending and
preparing on the hub…" instead of a percentage: fetch has no upload
progress. Eight Sleep history (Settings, Android only): signs in to
Eight Sleep from the phone, maps sleepers to profiles and copies their
nights to the hub (components/import/eightSleep.ts, a port of
EightSleepCloud.swift and EightSleepImport.swift). Imported nights show
in the Sleep tab, the metric pages and, on the web, Nights and the night
page, merged with the hub's own nights as in BedStore.loadNights: the
hub's night wins on the same evening (components/sleep/imported.ts).

Sleep sessions (2026-12-11, ahead of iOS, so designed here by hand in the
app's own rows and panels; docs/SESSIONS.md, docs/API.md "Session
settings", "Hand edits", "Rebuilds and hindsight"). Settings, The bed,
"Sleep sessions" (app/(app)/sessions/index.tsx): the three rules, what
happens to past sessions when one changes, who sleeps here (the bed-mode
setting) and the rebuild with how the last one went. "Nights and naps"
under it (sessions/all.tsx) lists every session by the day it ended,
deleted ones in place with "Bring back". A session (session/[id].tsx):
night or nap, in and out times on the time wheel, "Put back" to what the
bed recorded, and delete behind a confirmation. The Sleep tab marks an
edited night and has "Fix this night". Asked first: delete, a rebuild, a
rule change that rebuilds, and a new bed mode while someone is in bed.
Everything is hidden on a hub whose state has no `presence.bedModeSetting`
(hubs before 2026-12-11). The time wheel picks a time of day, so an edit
lands on the day nearest the old time: moving a time by more than 12 hours
takes two edits. The store is components/sleep/useSessions.ts, the words
and sums components/sleep/sessionEdits.ts (tested with node --test).
Checked on the web build with the mock hub (EXPO_PUBLIC_MOCK_HUB=1, and
`oldHub` for a hub without the routes) at phone and desktop width, light
and dark. Not yet looked at on Android. The desktop Nights pages don't
link to a session yet; it is reached from Settings there.

Degrees (2026-12-11): design/format.ts converts levels the way the hub
measured them (crates/bedussi-hub/src/level.rs), as iOS does.

Differences from iOS, on purpose:
- Glass is painted, not refracted (see d59409f for why).
- The web build cannot import Eight Sleep history: browsers refuse Eight
  Sleep's API (no CORS), so only a proxy on the container could do it.
  It shows nights an Android phone already imported.
- Menus (temperature unit, timings, "Moves to") open in place as Dropdowns.
- Phone layout: profile name and gear at the top, a floating Bed/Sleep
  capsule at the bottom, instead of the iPad-style column on the right.
  Content scrolls under the capsule, as under the iOS 26 tab bar, and the
  end of every tab clears it.
