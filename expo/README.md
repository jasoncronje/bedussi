# Bedussi for Android and web

One Expo app (React Native, TypeScript, Expo Router) that builds the Android app and the web app. iOS is not a target here: the iPhone app stays native SwiftUI in [`ios/`](../ios). The plan, and why it is split this way, is in [docs/proposals/android-and-web.md](../docs/proposals/android-and-web.md).

Status: scaffold only. The home screen is a placeholder that shows the design tokens in light and dark; it does not talk to a hub yet.

## Run it

```sh
cd expo
npm install
```

**Web:**

```sh
npm run web            # dev server (or `portless` it for a named https .localhost URL)
npm run export:web     # static build in dist/, what the logger container will serve
```

**Android** uses a development client for native modules such as certificate pinning.

1. From `expo/` on the Mac, run `npm run build:android`.
2. Install `.expo/bedussi-development.apk` on an ARM64 Android phone.
3. From `expo/`, run `npm start`.
4. Open the project in the development client.

For JavaScript or TypeScript edits, use Fast Refresh. After native code or plugin changes, repeat the build and installation.

The command uses the SSH alias `homelab` and the local `ssh-agents` helper when available.
The Linux host needs Docker, rsync, tar, flock and a user with UID 1000.
Docker limits each build to six CPUs and 8 GiB of RAM.
The host keeps the source copy, generated Android project and caches under `~/.cache/bedussi-android`.
Homelab compiles all three profiles. Run these commands from `expo/` on the Mac.

| Command | Output | Use |
| --- | --- | --- |
| `npm run build:android` | `.expo/bedussi-development.apk` | Development with Metro |
| `npm run build:android:preview` | `.expo/bedussi-preview.apk` | Standalone testing |
| `npm run build:android:production` | `.expo/bedussi-production.apk` | Standalone release |

Preview and production use the same release variant and include the JavaScript bundle.
The Mac uses Java 21 and the existing Bedussi keystore to sign both APKs.
Set `BEDUSSI_CREDENTIALS` to the absolute path of the Android [EAS credentials file](https://docs.expo.dev/app-signing/local-credentials/).
The default path is `expo/credentials.json` from the repository root.
Relative keystore paths start in the directory that contains this file.
The script verifies the release certificate before it replaces the output file.

To install a release, open the APK on an ARM64 Android phone.
Android can update an existing installation with the same signing certificate.
The development client uses a different certificate.

If Homelab is offline, run `npx eas-cli@latest build --profile <profile> --platform android` from `expo/` for a cloud build.
Replace `<profile>` with `development`, `preview` or `production`.

Checks: `npm run typecheck`, `npm run doctor`.

## What's here

| Path | What |
|---|---|
| `src/app/` | Expo Router routes. `_layout.tsx` loads Inter and sets the stack; `index.tsx` is the placeholder home. |
| `src/design/colors.ts` | Light and dark palettes from `Theme.swift` and the asset catalog's accent. |
| `src/design/type.ts` | iOS text styles (sizes, line heights), `numeral()` with tabular digits, `caps`. Inter stands in for SF Pro. |
| `src/design/metrics.ts` | Spacing, sizes, radii and motion read from `Screen`, `Panel`, `Row`, `SectionLabel`, `ActionStyle`, `GlassKey`, `KeyPressStyle`, `Segments`. |
| `src/design/mood.ts`, `sky.ts` | `Mood` and `SkyPalette` ported: the sky's four colours for a temperature or the night. The Skia shader that draws them comes later. |
| `src/design/icons.ts` | SF Symbol names used on iOS mapped to Ionicons. |
| `src/design/theme.ts` | `useTheme()`: the palette for the current light or dark mode. |

All values come from the Swift in [`ios/Bedussi/Design/`](../ios/Bedussi/Design); change them there first, then here.

## Not here yet

The hub client (`@bedussi/hub-client`), pairing and pinning, real screens, Liquid Glass stand-ins and the sky shader. See the task list in the proposal.
