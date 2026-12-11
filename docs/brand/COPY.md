# Bedussi copy and brand

The approved words and marks for Bedussi. Everything here has to stay true to what the code does: when a feature ships or changes, update the claims.

## Name

**Bedussi** has one capital and is never shortened. The app is "Bedussi", and the program on the hub is "the hub" (`bedussi-hub` in code).

## Lines

- **Tagline:** Your bed. Your rules.
- **One-liner:** Local control for the Eight Sleep Pod.
- **GitHub description (under 120 characters):** Your bed. Your rules. Local control for the Eight Sleep Pod. No cloud, account or subscription.
- **GitHub topics:** `eight-sleep`, `pod`, `smart-bed`, `local-first`, `self-hosted`, `home-automation`, `rust`, `swiftui`, `ios`, `reverse-engineering`

## Short pitch (about 50 words)

Bedussi replaces the Eight Sleep Pod software with one small Rust program on the Pod's own hub and a native iPhone app. Temperature, nightly profiles and alarms run at home, with no cloud, account or subscription. Phones pair by QR code, and every request is encrypted.

## Long pitch (social post or forum intro)

I wanted to keep my Pod and stop depending on someone else's servers for it, so I built Bedussi.

It runs on the Pod's own hub. One Rust program drives the bed, runs each side's night (bedtime, night and dawn temperatures) and rings the vibration alarms. A SwiftUI app talks to it over the home network: it pairs with a QR code, pins the hub's certificate and follows the bed live. There's no cloud, no account and no telemetry.

It's built for one bed (a Pod 4 hub with a Pod 5 Base), it needs root through the serial console, and it likely voids your warranty. The code is public, and the protocol notes might help anyone doing the same.

## Claims we can make, and ones we can't

| OK to say | Don't say yet |
|---|---|
| No cloud, no account, no subscription | Works with any Pod |
| Bedussi sends no telemetry | Sleep tracking or sleep scores |
| Encrypted and paired by QR code | |
| One Rust program on the hub | Accurate heart rate or HRV (uncalibrated) |
| Eight Sleep's software can be put back | Safe or supported (it needs root and has no support) |
| Apps for iPhone (SwiftUI), Android and the web | On the App Store or Play Store |
| Controls the Base and speaker | |
| HTTPS API, MQTT, Home Assistant, MCP server | |
| Docker logger records every night's sensor data | |

Always name Eight Sleep as the maker of the hardware, never as a partner, and keep the "not affiliated" line wherever the name appears.

## Voice

Plain and specific, short sentences, no hype. Say what the bed does, not how it feels.

## Mark and colours

- Mark: `docs/brand/mark.svg`, a lowercase b drawn as a bed (a headboard stem and a flat mattress). Sources and the app icon are in `ios/design/logo/final/`.
- Wordmark: `docs/brand/wordmark.svg`, "bedussi" with the mark as its b and the rest in lowercase Goldman Bold (SIL Open Font License), converted to outlines. The letters' x-height matches the b's mattress. Never set the mark beside a word that starts with b. In running text the name is still "Bedussi".

## Website and repository

Use the [design prompt](DESIGN.md) for the landing page and GitHub banner. The banner and social preview use the same hero illustration.

1. From `landing/`, run `npm ci`.
2. Start the landing page with `npm run dev`.
3. With Chrome installed, run `node og/render.mjs <preview-url>` from `landing/` in another terminal.

The renderer writes `docs/brand/banner.png` (2560 × 800) and `landing/public/og.png` (1200 × 630).

## Native apps

Use SF Pro for app text. The dark palette uses navy `#22324F` and `#0B0F18` with a `#F4F6FA` mark. Use `#4580E0` for cool temperatures and `#E68042` for warm temperatures.
