# Decoded protocols (Stage 3, in progress)

Derived from the 2026-12-08 on-hardware captures (`captures/2026-12-08/*`).
Checksums below are **verified against every captured frame**; semantic field
maps marked *partial* need more targeted captures to finish.

---

## 1. STM32 link — frank ↔ microcontrollers (ttyS1 / ttyS2)

frank (`frankenfirmware`) drives pumps/heaters/motors and reads sensors over two
UARTs: **fd9 = /dev/ttyS1**, **fd10 = /dev/ttyS2**. Frames are HDLC-ish:

```
7e  LEN  PAYLOAD[LEN]  CRC16_hi CRC16_lo
```
- `7e` = start flag.
- `LEN` = payload length in bytes.
- `CRC16` = **CRC-16/AUG-CCITT** (poly 0x1021, init 0x1D0F, no reflection,
  no xorout) computed over **PAYLOAD only**, stored **big-endian**. ✅ verified.

### Known payloads
- `01 01` → frame `7e 01 01 dc bd` — frequent poll/keepalive.
- `40 ..` = cmd 0x40, motor/side control. Payload `40 B4 B5 0a B6`:
  - `B4`,`B5` = the two sides' motor bits (toggle 0/1).
  - `B6` = intensity/mode byte: **`b0` at idle, `8c`/`9e` while an alarm rings.**
  - Alarm buzz = B4/B5 alternating `01 00`↔`00 01` with B6=8c/9e; dismiss drops
    B5→0 and returns to the slow idle keepalive. *(partial — map B4/B5/B6 ↔
    left/right/heat/alarm using the dac.sock heat status at matching timestamps.)*

---

## 2. dac.sock — dac ↔ frank (`/persistent/deviceinfo/dac.sock`, fd12)

UNIX stream, **ASCII `key = value`**, newline-separated, not CBOR.
- Poll: one side sends `"14\n\n"`; frank replies with a status dump:
  `tgHeatLevelR = N\nheatTimeL = …\nrightP… \n`.
- **Thermal control** shows up here as state: `tgHeatLevelR = 0..N`
  (both sides on → non-zero; temp +3 → `= 3`; off → `= 0`). *(partial — the
  explicit SET message vs the status echo still to be separated.)*
- Setting an alarm in the Eight Sleep app sends nothing on dac.sock, and the
  buzz itself is on ttyS1 (see §1). But dac.sock can start one: `5` (left) /
  `6` (right) with hex CBOR `{pl, du, pi, tt}` vibrated the left side on
  2026-12-09 (`pl` 50, `du` 10, `pi` "double", `tt` now; frank acked `0`).
  `16 empty` acked `0` after it.
- **Confirmed by driving frank ourselves** (cutover probe,
  `captures/2026-12-08/cutover/FINDINGS.md`): `dac` is the server, frank the
  client. Set frames are free-sleep's `<n>\n<arg>\n\n`, e.g. `11\n-20\n\n`
  (left level) and `9\n600\n\n` (left on for 600 s); frank answers `0\n\n`.
  The status reply carries `tgHeatLevelL/R`, `heatLevelL/R`, `heatTimeL/R`.
- With no server on `dac.sock`, frank keeps the side on, the level and the
  timer, and retries the socket every 20–30 s.

---

## 3. Base — BLE / GATT (not SPP)

Base "B12" (`YY:YY:YY:YY:YY:YY`). Control characteristic **ATT handle 0x000a**.
- App → Base: **Write Request**, 20-byte value.
- Base → App: **Handle Value Notification** on 0x000a (status/feedback).

```
ff ff ff ff 01 00  TT  14  b0 b1 b2 b3 b4 b5 b6 b7 b8 b9  CS  04
```
- `ffffffff 0100` fixed header; `TT` = frame type (0x19/0x21/0x22/0x23);
  `14` fixed; trailing `04` terminator.
- `CS` = **sum of all bytes before CS, mod 256.** ✅ verified (all 15 frames).
- **`TT=0x21` = motion.** The 2nd LE16 after `14` is the moved-axis target:
  head→40 = 1393, head→0 = 0, feet→20 = 740 (≈30–37 units/°, scale differs by
  axis). *(partial — needs clean single-axis steps to pin per-degree scale and
  the axis-select/other field.)*
- `TT=0x22`/`0x19` with payload `a0 00…` alternating = idle keepalive/status.

---

## 4. Speaker = the Base, over Bluetooth A2DP

No separate speaker. PulseAudio sink `bluez_sink.YY_YY_YY_YY_YY_YY.a2dp_sink`
(s16le/44100/2ch). `Eight.Capybara` (PulseAudio client "Eight Player") streams
PCM from an in-memory `memfd` → PulseAudio A2DP-encodes → Base speaker.
- **Volume = the sink-input volume %, 1:1 with the app** (40→40%, 60→60%).
- Play = sink RUNNING + new sink-input; stop = SUSPENDED.

---

## Still open / to capture
- Per-degree Base scale + axis-select field (clean single-axis step capture).
- dac.sock SET-temp message vs status echo.
- B4/B5/B6 bit meanings on the ttyS 0x40 frame.
- Raw sensor NATS stream (`raw.*` on 127.0.0.1:4222) over a real sleep session.
