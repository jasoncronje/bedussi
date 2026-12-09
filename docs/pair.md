# Pair the app

Connect the Bedussi iPhone app to your hub. Pairing takes a minute and works only on your home network.

> [!NOTE]
> There is no App Store or TestFlight build yet. To get the app on your phone, build it from `ios/` in Xcode, or with `ios/scripts/phone-install.sh <device>` if you have signing set up (see the script's header).

## 1. Show a pairing code

On your Mac, in the Bedussi repo:

```sh
tools/hub/pair.sh
```

It prints a pairing link and a line like this:

```text
Address 192.168.1.50:8790 · code 123456 · check A1B2 C3D4
```

With `qrencode` installed (`brew install qrencode`), it also draws a QR code in the terminal. A code works once and expires after 10 minutes.

## 2. Pair

Open Bedussi on the phone. Then do one of these:

- **Scan:** tap **Scan pairing code** and point the camera at the QR code.
- **By hand:** tap **Enter manually**, type the address and the 6-digit code, then compare the check the app shows with the `check` on your Mac. Pair only if they match.

**You should see** the bed's live state: both sides and their temperatures. In shadow mode the status line says the controls are off.

## Add another phone

On a phone that is already paired: **Settings → Pair another phone**. It shows a QR code, plus the address, code and check for typing in.

## Remove a phone

The hub can list paired phones and remove one, and a removed phone loses access at once. The app has no device list yet, so for now this goes through the [Hub API](API.md).

## How it stays private

- The hub talks only to your local network, over HTTPS.
- The app pins the hub's own certificate from the pairing code, so another device can't pretend to be your hub.
- Each phone gets its own key, kept in the iPhone Keychain.

The details are in [Hub API, Security](API.md#security-prd-511).
