# Proposal: Android and web apps

Status: planned, written 2026-12-10. Out of v1: the iOS app stays the v1 control surface ([DEFERRED.md](../DEFERRED.md)). Tasks are in Todoist (Bedussi, Later (v2+), labels `@android` and `@web`).

## Decisions

- **The hub serves the API only.** No web page on the hub, ever. It stays one small Rust program, and interface changes never need a hub release.
- **The iOS app stays native SwiftUI.** It is not replaced by a cross-platform app, now or later.
- **Android and web share one Expo app** (React Native, TypeScript, Expo Router) in `expo/`. Android gets native controls; the web build comes from the same code through react-native-web.
- **The web app runs in the logger's Docker container**, not on the hub. The container also keeps recording, as a separate process, so a web crash can't stop a night's recording.

## Who talks to the hub

| Client | Path | Trust |
|---|---|---|
| iOS app | Directly to the hub | Pins the certificate from the pairing QR ([API.md](../API.md)) |
| Android app | Directly to the hub | Pins the hub's SPKI hash (`spkiPin`, already in `bedussi-hub pair`) |
| Web app | Browser → container → hub | The browser trusts the container's own certificate (reverse proxy, LAN name); the container pins the hub |
| MCP / scripts | Directly to the hub | A local stdio MCP server that pins like the apps |

Browsers can't pin a self-signed certificate, which is why the web app goes through the container instead of talking to the hub.

## How the shared frontend works

- **One API client** in TypeScript (`hub-client/`, package `@bedussi/hub-client`, shared by the Expo app and the MCP server): types for `/v1`, pairing, and the `/v1/events` stream.
- **The container passes `/v1` through unchanged**, so screens call the same endpoints on both platforms. Only the transport differs:
  - Android: `https://<hub>:8790` with the pin and the token in SecureStore.
  - Web: same-origin `/v1` on the container, with a session cookie; the container adds the hub token.
- **Logging pages** (recorder status, nights, gaps) are web-only, behind a build flag. The Android build leaves them out.
- **Pinning on Android** uses a local Expo module (`expo/modules/hub-tls`) that pins the SHA-256 of the hub's leaf certificate, like iOS, for the paired host only. This needs an Expo development build, not Expo Go.
- **Builds** run on EAS (Expo's cloud builds), so Android builds don't load the Mac. Android installs by APK; no Play Store listing, like no App Store listing.

## Matching the iOS look

The iOS app's controls are its own (`ios/Bedussi/Design/`), not stock SwiftUI, so they port about 1:1. Three Apple-only pieces need stand-ins:

- **Liquid Glass:** an AGSL refraction library on Android 13+ (`react-native-liquid-glassmorphism` or `@uginy/react-native-liquid-glass`; vet both first), blur below Android 13 and on the web.
- **SF Symbols** (licensed for Apple platforms only): Ionicons, the closest open set to the iOS look.
- **SF Pro** (Apple platforms only): Inter or Geist; compare both against the iOS screens.

The Metal sky (`SkyRenderer.swift`) is ported as a Skia shader, which runs on Android and web.

## What changes in the logger

- It gains a login. The container holds a token that controls the bed, so the current no-login dashboard can't serve controls. One password, a session cookie, LAN only.
- The Hub tab's install and rollback move into the Expo app's updates screen, which works on all three clients.
- The current plain-JS dashboard (`logger/web/`) is replaced by the Expo web build. Its pages come back as the web-only logging section.
- Recording (`bedussi_logger.py`) is unchanged and runs as its own process.

## Tasks

1. Update DEFERRED.md and ROADMAP.md: no page on the hub; browser control through the container. (Done with this proposal.)
2. Scaffold `expo/`: Expo Router, TypeScript, Android and web targets, development build, EAS config.
3. TypeScript hub client: `/v1` types from API.md, events stream, errors.
4. Android pairing: QR scan, short code with fingerprint check, token in SecureStore, runtime pinning.
5. Screens at parity with iOS: temperature per side, profiles, alarms, Base, speaker, devices, updates.
6. Container: `/v1` pass-through with pinning and the hub token, login and session, serving the Expo web export. Recording stays a separate process.
7. Web-only logging section replacing `logger/web/`, and removing the old Hub tab.
8. Local MCP server (stdio) on the shared client. (Done: [`mcp/`](../../mcp/README.md).)
9. Android release: EAS build, signed APK, install docs.
10. Docs: README parts table, install guide, HOME-ASSISTANT note on which client to use.
