# iOS to Android port: state

Done (d59409f): every screen in ios/Bedussi is ported except the Eight Sleep
import sheet and adding custom alarm tones. Typecheck and lint are clean on
src/app, src/components, src/design and src/dev. Checked on web against the
mock hub (`EXPO_PUBLIC_MOCK_HUB=1 npx expo start --dev-client`, without CI=1,
which turns off file watching).

Left:
- Check on the Android emulator with the new EAS dev build (7831c22d). The
  old dev build has no expo-secure-store, Skia or haptics, and src/hub
  crashes on it. Compare light and dark with ios/design/screens/*.png.
- On Android, hardware back on an alarm sub-page (Sound, Vibration, Thermal)
  closes the whole sheet. It should go back to the alarm.
- Declare toqr in package.json (used by the pairing code sheet).
- The mock lacks exportDatabase and the update install calls. The update
  check calls GitHub even with the mock.

Differences from iOS, on purpose:
- Glass is painted, not refracted (see the commit message for why).
- Menus (temperature unit, timings, "Moves to") open in place as Dropdowns.
- Phone layout: profile name and gear at the top, a floating Bed/Sleep
  capsule at the bottom, instead of the iPad-style column on the right.
