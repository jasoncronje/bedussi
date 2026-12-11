# iOS to Android port: state

Done: every screen in ios/Bedussi is ported. Checked on the Android emulator (dev
build 763664a5, paired with a real hub) in light and dark: Bed, Sleep and a
metric, Settings, Hub with Logs and Paired phones, Temperature, Alarms with
the editor and its Sound, Vibration and Thermal pages, Elevation, Audio, the
profile menu and editor, and the pairing code sheet. Typecheck and lint are
clean on src/app, src/components, src/design and src/dev.

Run Metro without CI=1 (CI=1 turns off file watching). Turn off the dev
client's floating Tools button in its dev menu: it sits on the gear key.

Left:
- The gear key's shadow on the Bed screen is clipped to a square on Android.
  It only shows on the plain white ground of an off side; cause not found.
- Declare toqr in package.json (used by the pairing code sheet).
- The hub sends bed temperature in the sensor's units (hundredths of a
  degree); the app scales values over 100 to °C. The hub should send °C.
- The mock lacks exportDatabase and the update install calls.

Done since: Export data on Android saves "Bedussi <day>.db" to the cache
and opens the share sheet (expo-file-system, expo-sharing). Custom alarm
tones: add from an audio file (expo-document-picker, POST /v1/sounds),
rename and delete, on the alarm's Sound page. Android shows "Sending and
preparing on the hub…" instead of a percentage: fetch has no upload
progress. Eight Sleep history (Settings, Android only): signs in to
Eight Sleep from the phone, maps sleepers to profiles and copies their
nights to the hub (components/import/eightSleep.ts, a port of
EightSleepCloud.swift and EightSleepImport.swift).

Differences from iOS, on purpose:
- Glass is painted, not refracted (see d59409f for why).
- The web build has no Eight Sleep history: browsers refuse Eight
  Sleep's API (no CORS), so only a proxy on the container could do it.
- Menus (temperature unit, timings, "Moves to") open in place as Dropdowns.
- Phone layout: profile name and gear at the top, a floating Bed/Sleep
  capsule at the bottom, instead of the iPad-style column on the right.
  Content scrolls under the capsule, as under the iOS 26 tab bar, and the
  end of every tab clears it.
