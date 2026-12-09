# Stage 2 — Base over Bluetooth, 2026-12-08

Method: `btmon -w base-<ts>.btsnoop` on the hub (HCI btsnoop, read-only). Base
"B12" (`YY:YY:YY:YY:YY:YY`) was connected. Trace pulled to `*.btsnoop.gz`.

## Transport
- The Base is **BLE / GATT**, not classic SPP/RFCOMM.
- Control characteristic: **ATT handle `0x000a`** on ACL handle 512.
  - App → Base: **Write Request** (0x12), 22-byte value.
  - Base → App: **Handle Value Notification** (0x1b) on the same `0x000a`, 22 bytes (status/position feedback).

## Command frame (22 bytes)
`ff ff ff ff 01 00 TT 14 <10-byte payload> CS 04`
- `ffffffff 0100` fixed header.
- `TT` = frame type/len marker: seen `0x19`, `0x21`, `0x22`, `0x23`.
- `14` fixed.
- `CS` = checksum byte (1–2 bytes before the trailing `04`); `04` terminator.
- **`0x21 14` frames carry motion/position.** Two little-endian 16-bit fields
  right after `2114` look like the two motor axes (head, feet):
  - head-only moves changed field A; feet move and preset "Sleep" drove field B
    (e.g. `3c05 e402`, `3105 1e01`).
- The two very high-count frames (`…2214a0…d304`, `…1914a0…ca04`) alternate at
  idle = keepalive/status poll, not motion.

## Actions captured (see actions.log, Mac wall-clock)
- head → 10, head → 40, head → 0
- feet → 20
- preset "Sleep" (both axes move together)

### Decode next (offline)
Correlate each action's timestamp with the `2114` frame that follows and diff:
- head 10 vs 40 vs 0 isolates field A (head axis + its unit/scale).
- feet 20 isolates field B (feet axis).
- preset "Sleep" gives a known two-axis target to confirm both fields + checksum.
Work out the checksum (likely sum/CRC over the payload → `CS 04`).

## Not yet captured
- More Base: flat, other presets, exact per-degree scaling, massage if present.
- Speaker (BT audio), alarm re-run (full-fd), raw sensors (NATS).
