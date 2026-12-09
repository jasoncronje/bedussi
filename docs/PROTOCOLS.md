# Decoded protocols

> [!NOTE]
> Stage 3, in progress. Derived from the 2026-12-08 on-hardware captures (`captures/2026-12-08/*`). Checksums below are **verified against every captured frame**; field maps marked *partial* need more targeted captures to finish.

## 1. STM32 link: frank ↔ microcontrollers (ttyS1, ttyS2)

frank (`frankenfirmware`) drives pumps, heaters and motors and reads sensors over two UARTs: **fd9 = /dev/ttyS1**, **fd10 = /dev/ttyS2**. Frames are HDLC-like:

```text
7e  LEN  PAYLOAD[LEN]  CRC16_hi CRC16_lo
```

- `7e` = start flag.
- `LEN` = payload length in bytes.
- `CRC16` = **CRC-16/AUG-CCITT** (poly 0x1021, init 0x1D0F, no reflection, no xorout) computed over **PAYLOAD only**, stored **big-endian**. Verified.

### Known payloads

- `01 01` → frame `7e 01 01 dc bd`: frequent poll or keepalive.
- `40 ..` = cmd 0x40, motor or side control. Payload `40 B4 B5 0a B6`:
  - `B4`, `B5` = the two sides' motor bits (toggle 0/1).
  - `B6` = intensity or mode byte: **`b0` at idle, `8c`/`9e` while an alarm rings.**
  - Alarm buzz = B4/B5 alternating `01 00` ↔ `00 01` with B6 = 8c/9e; dismiss drops B5 → 0 and returns to the slow idle keepalive. *(Partial: map B4/B5/B6 ↔ left/right/heat/alarm using the dac.sock heat status at matching timestamps.)*

## 2. dac.sock: dac ↔ frank

Path `/persistent/deviceinfo/dac.sock`, fd12. UNIX stream, **ASCII `key = value`**, newline-separated, not CBOR.

- **Poll.** One side sends `"14\n\n"`; frank replies with a status dump: `tgHeatLevelR = N\nheatTimeL = …\nrightP… \n`.
- **Thermal control** shows up here as state: `tgHeatLevelR = 0..N` (both sides on → non-zero; temp +3 → `= 3`; off → `= 0`). *(Partial: the explicit SET message and the status echo still need separating.)*
- **Alarms.** Setting an alarm in the Eight Sleep app sends nothing on dac.sock, and the buzz itself is on ttyS1 (see §1). But dac.sock can start one: `5` (left) / `6` (right) with hex CBOR `{pl, du, pi, tt}` vibrated the left side on 2026-12-09 (`pl` 50, `du` 10, `pi` "double", `tt` now; frank acked `0`). `16 empty` acked `0` after it.
- **Confirmed by driving frank ourselves** (cutover probe, `captures/2026-12-08/cutover/FINDINGS.md`): `dac` is the server, frank the client. Set frames are free-sleep's `<n>\n<arg>\n\n`, e.g. `11\n-20\n\n` (left level) and `9\n600\n\n` (left on for 600 s); frank answers `0\n\n`. The status reply carries `tgHeatLevelL/R`, `heatLevelL/R`, `heatTimeL/R`.
- **No server.** With no server on `dac.sock`, frank keeps the side on, the level and the timer, and retries the socket every 20–30 s.

## 3. Base: BLE GATT (not SPP)

The hub is the GATT client and the only thing that talks to the Base. The Base is LE device `XX:XX:XX:XX:XX:XX` ("QMS2-272-4:<serial>"), service `ffe0`, characteristic **`ffe1`** (ATT handle **0x000a**, BlueZ `/org/bluez/hci0/dev_XX_XX_XX_XX_XX_XX/service0008/char0009`, write + notify). `YY:YY:YY:YY:YY:YY` "B12" is the Base's classic-Bluetooth speaker (§4).

- Hub → Base: Write Request, 20 bytes. Base → hub: notification, 20 bytes.
- The **Eight Sleep app does not reach the Base directly**: it connects to the hub over BLE (the iPhone writes ~96-byte encrypted values to the hub's own GATT server, handle 0x001f) and Capybara turns them into Base frames. So the app still moves the Base while Bedussi runs the bed (dac stopped).

```text
ff ff ff ff 01 00  TT  14  p0 p1 p2 p3 p4 p5 p6 p7 p8 p9  SS SS
```

- `ffffffff 0100` fixed header; `TT` kind; `14` fixed.
- `SS SS` = **sum of the 18 bytes before it, u16 little-endian.** Most frames sum to `0x04xx`, so the last byte looked like a fixed `04` terminator; head moves past ~30 sum to `0x05xx` (`…1205`). Verified on all captured frames.

| Frame | Direction | Meaning |
|---|---|---|
| `22 a0` | hub → Base | Status poll: every 10 s idle, every 1 s while moving |
| `19 a0` / `19 b0` | hub → Base | Keepalive (`b0` around moves) |
| `23 0f AX` | hub → Base | Before a move of axis `AX` |
| `21 SP AX TT TT` | hub → Base | Move axis `AX` to target `TTTT` (u16 LE); `SP` 0x28–0x3e, usually 0x32, meaning unknown |
| `22 FL FF FF HH HH FF FF HH HH FL` | Base → hub | Position: feet, head, feet again, head again (u16 LE); the copies differ by a few units while moving; `FL` 00 idle, 22/44/55/66/88/99/aa moving |

Axis `06` = head, `05` = feet. A move sends both axes (the other to its target or 0). Flat = both to 0.

Raw target per app value (2026-12-09 tapped values; 2026-12-08 head 40):

| App | Head | Feet |
|---|---|---|
| 10 | 277 | 350 |
| 20 | 533 | 700 / 740 |
| 30 | 920 | — |
| 40 | 1393 | — |
| max | 1608 | 740 (max 20) |

Head is not linear in the app's value. The hub moved the Base itself on 2026-12-09 by writing `23 0f 06`, `19 b0`, `21 32 05 0000`, `19 b0`, `21 32 06 1501` through BlueZ D-Bus (`GattCharacteristic1.WriteValue`, type `request`) while Capybara stayed connected: the head rose to 277, then went back to 0 the same way. Captures and decoder: `captures/2026-12-09/base/`.

## 4. Speaker: the Base, over Bluetooth A2DP

There is no separate speaker. PulseAudio sink `bluez_sink.YY_YY_YY_YY_YY_YY.a2dp_sink` (s16le/44100/2ch). `Eight.Capybara` (PulseAudio client "Eight Player") streams PCM from an in-memory `memfd` → PulseAudio A2DP-encodes → Base speaker.

- **Volume = the sink-input volume %, 1:1 with the app** (40 → 40%, 60 → 60%).
- Play = sink RUNNING + new sink-input; stop = SUSPENDED.
- **Bedussi plays its own stream (2026-12-09):** `ffmpeg` lavfi noise → `pacat --raw` (client "Bedussi", `--volume` = % × 65536 / 100), with `PULSE_SERVER=unix:/run/pulse/native` (system-mode PulseAudio). It runs beside Capybara's corked "Eight Player" input. Volume changes go through `pactl set-sink-input-volume` on the "Bedussi" input. ~1% CPU.

## Still open

- Base: the app value at head max, and what the `21` speed byte and the `22` flags mean.
- dac.sock SET-temp message vs status echo.
- B4/B5/B6 bit meanings on the ttyS 0x40 frame.
- Raw sensor NATS stream (`raw.*` on 127.0.0.1:4222) over a real sleep session.
