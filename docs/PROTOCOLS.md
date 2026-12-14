# Decoded protocols

> [!NOTE]
> Stage 3, in progress. Derived from the 2026-12-08 on-hardware captures (`captures/2026-12-08/*`). Checksums below are **verified against every captured frame**; field maps marked *partial* need more targeted captures to finish.

## 1. STM32 link: frank ↔ microcontrollers (ttyS1, ttyS2)

frank (`frankenfirmware`) drives pumps, heaters and motors and reads sensors over two UARTs: **fd9 = /dev/ttyS1**, **fd10 = /dev/ttyS2** (fd 11 on 2026-12-13). Frames are HDLC-like:

```text
7e  LEN  PAYLOAD[LEN]  CRC16_hi CRC16_lo
```

- `7e` = start flag.
- `LEN` = payload length in bytes.
- `CRC16` = **CRC-16/AUG-CCITT** (poly 0x1021, init 0x1D0F, no reflection, no xorout) computed over **PAYLOAD only**, stored **big-endian**. Verified.

### Byte stuffing

HDLC-style escaping inside a frame: `7d 5e` stands for `7e` and `7d 5d` for
`7d`. Unstuff first, then read `LEN` and check the CRC over the unstuffed
payload. Sensor frames (ttyS2) are escaped often; without unstuffing about a
third of them fail the CRC (2026-12-13). `crates/stm32-frame` escapes the
length, payload and CRC. Its streaming decoder starts over at each raw flag.
`crates/stm32-proto` parses the resulting payloads. Both crates use fixed
buffers and support `no_std`.

The tables omit the flag, length and CRC. On both ports the complete ping is
`7e 01 01 dc bd`. The first `01` gives the length.

### Thermal STM32 (ttyS1, 38,400 baud)

Mapped 2026-12-13 with the serial tap (docs/notes/serial-tap.md) while sending
test commands. Values are big-endian; "f32" is an IEEE float.

frank → STM32:

| Payload | Meaning |
|---|---|
| `01` | Poll, every 5 s. Answer `81 00 46`. |
| `40 <side> <on> <target u16>` | Side on/off and target, 0.01 °C (`0d 5c` = 34.20 °C). Sent for both sides every 10 s and on every change. Side 0 = left. Answer `c0 00 <side> <on> <target u16>` (echo). The STM32 logs `command set_side left enabled (2880)`. |
| `52 00 <mask>` | Prime. Mask 3 = both sides. Answer `d2 00`. The STM32 runs a "short" prime (10 min, pumps 100%, solenoid 45 s open / 15 s closed). |

frank's level → target (it is frank's table, not the STM32's; an ESP32 board
can send any target):

| Level | -100 | -60 | -30 | 0 | 30 | 60 | 100 |
|---|---|---|---|---|---|---|---|
| Target °C | 10.00 | 19.79 | 23.40 | 27.00 | 32.40 | 37.20 | 42.00 |

At -100 the STM32 also logs "frozen_side: max performance mode" and runs the
pump at 70%.

STM32 → frank, every ~10 s (fields matched against the STM32's own log text):

| Payload | Fields |
|---|---|
| `41 01` + 4 × u16 | Water temperatures, 0.01 °C. |
| `53 <side> 01 <byte> <f32> <byte>` | Water level sensor, raw (0.81; "capwater" calibrated empty 0.55, full 0.79). |
| `54 01 <byte> <byte> 01 01 <f32 left> <f32 right> …` | Side targets in °C. |
| `55 01 01 01 01 01 <u16 pump L rpm> <u16 pump R rpm> <f32 ×2> <f32 ×2> <f32 TEC L A> <f32 TEC R A> <f32 flow t0> <f32 flow t1> <u16 top fan rpm> …` | Pumps, heater (TEC) currents, flow-sensor temperatures, fan. The f32 pairs (65534.0, -1.0) are not known. |
| `56 02 <f32 temp> <f32 humidity> <f32 dew point> …` | Condensation sensor. |
| `07 <text length> <ASCII>` | Firmware log text (`FW: pump[left] slow @ 50% (1912 rpm)`, `FW: tec[left] current: 10.05 A`, PID values, fan targets). Readable as is. |

### Sensor STM32 (ttyS2, 921,600 baud)

frank → STM32:

| Payload | Meaning |
|---|---|
| `01` | Poll. Answer `81 00 46`. |
| `2f ff` | Every 10 s. |
| `2c <side> <intensity> 00 00 00 00 <pattern>` | Vibration (alarm). `09` starts it (pattern "double"), `00` stops it. Intensity 0–100 (`1e` = 30, `64` = 100). Answer `ac` plus nine bytes. These can differ from the request. |
| `2b 01 90 01 90` | Piezo gains, left and right (400 each). Sent on every light-level change, unchanged; the light level itself was not seen on either port. Answer `ab 00 <left u16> <right u16>`. |

STM32 → frank: `34` (216 bytes: piezo samples at 500 Hz, header carries the
rate, a timestamp and both gains), `35` (176 bytes, capacitive presence),
`33` (27 bytes), `af` (35 bytes), and `07` log text (`[cap_sense]`,
`[ambient] temp 25.2 humidity 45.7`, cycle-time stats). These are what
frank republishes on NATS as `rawmem` (decoded in `crates/raw-sensor`).

In the 2026-12-14 02Z capture, `34` starts with a tag byte after the opcode,
then a big-endian u32 rate (500), a u32 counter, two unknown bytes and two
u16 gains. The counter normally advances by 50 per frame. Its origin is
unknown. The remaining 200 bytes hold samples.

### I2C bus 1: light and STM32 reset

Traced 2026-12-13 (the serial tap pointed at Capybara, which holds
`/dev/i2c-1` open; frank never opens an I2C bus):

- `0x53`: the light. On a brightness change Capybara writes, one register per
  I2C_RDWR: `01 01`, `10 00`, `21 00`, `32 00`, `40 c5` (seen for level 0).
  On the Pod 3 this address is an IS31FL3194 LED driver (opensleep).
- `0x20`: Capybara reads 2 bytes from register `00` (input port) about every
  0.3 s. On the Pod 3 this is a PCAL6416A I/O expander whose port-0 outputs
  hold the STM32s in reset until Capybara enables them (opensleep `reset.rs`;
  podd uses the same pulse to revive a hung sensor STM32). Its inputs are
  probably buttons. Not tested here.

Capybara makes about 48,000 syscalls/s, so the tap's 20,000/s guard detached
after 10 s; trace it only briefly.

### Pod 4 startup after a frank service restart

The serial tap recorded 61 seconds on 2026-12-13 with both sides off.
Times start at the first ttyS1 ioctl. The hub stayed powered.
The table gives payloads in hex. Each reply time marks the last byte.

| Time (ms) | Port | Exchange |
|---:|---|---|
| 0, 3 | ttyS1, ttyS2 | frank requests 38,400 baud on each port (`TCSETS`, `c_cflag=0x0cbf`). |
| 26, 27 | ttyS1, ttyS2 | frank pings both with `01`. |
| 33, 42 | ttyS1 | Firmware replies `81 00 46`. frank sends `05`, gets `85 00` and the board logs `FW: Rebooting...`. |
| 5,027–5,032 | ttyS1 | Ping → bootloader pong `81 00 42`. |
| 5,033, 5,070 | ttyS1 | frank requests hardware info (`02`) and firmware info (`04`). Replies start with `82 00` and `84 00`. Each carries 128 more bytes. |
| 5,112–5,116 | ttyS1 | JumpToFirmware `10` → `90 00`. The port stays at 38,400. |
| 10,028–10,033 | ttyS1 | Ping → `81 00 46`. frank sets PID mode `44 00 00 00 00` → `c4 00`. |
| 10,036 | ttyS1 | frank sends `40 00 00 0d 5c` and `40 01 00 0d 5c` (both sides off, 34.20 °C targets). |
| 27–56,048 | ttyS2 | frank pings every 4 s. No valid pong on the first 15 attempts. |
| 59,810 | ttyS2 | First valid bootloader log (`07`). |
| 60,049–60,056 | ttyS2 | Ping → `81 00 42`. |
| 60,057, 60,097 | ttyS2 | Same `02`, `04` requests and reply formats as ttyS1. |
| 60,138–60,143 | ttyS2 | JumpToFirmware `10` → `90 00`. |
| 60,145 | ttyS2 | frank requests 921,600 baud (`TCSETS`, `c_cflag=0x1cb7`). |

The journal reports thermal firmware 1.7.7 and sensor firmware 5.5.36.
At about 64 s, frank logged sensor firmware mode, gains of 400 per side and the start of sampling.
The trace ended before those commands. The cause of the sensor bootloader transition remains unknown.

### Compared with opensleep and podd

[opensleep](https://github.com/LiamSnow/opensleep) (Pod 3) and its fork
[podd](https://github.com/GoogleBot42/podd) replace frank and drive the
STM32s directly. Both are GPL-3.0: read them for facts, copy no code. Their
findings that match ours: framing and CRC, `40` set_side, `52` prime, `01`
ping with pong `46` (firmware) or `42` (bootloader), `2b` gains, `2f`
temperature probe (answer `af`), sensor at 921,600 baud and piezo at 500 Hz.
The Pod 4 trace also confirms the 38,400 baud handshake, `10` JumpToFirmware
(`7e 01 10 de ad`) and `44` set PID mode. The tap sees the sensor baud
change but does not record opens or closes. A reopen remains unconfirmed.
Other operations from those projects include STM32 firmware flashing
(`.bbin`, 128-byte header), `54` purge and `51` calibration writes
(never send it). podd's docs disagree on byte stuffing; our
capture settles it for the STM32 → host direction (§1). A host frame that
would need stuffing hasn't been seen yet; podd found an unstuffed frame with
`7e` in its CRC is dropped. The sensor table covers normal operation.
The restart trace adds `02`, `04` and `10` during startup.

### Direct control with frank stopped (Pod 4, 2026-12-13)

The thermal board answered `01` with `81 00 46` at 38,400 baud.
It accepted `40 00 01 0b b8` (left on, 30.00 °C) in the running firmware.
The test repeated both side settings every 10 s. Six `55` reports gave
1,912 to 1,916 rpm left and 0 rpm right. This test covers takeover from
running firmware only.

At 921,600 baud the sensor sent 624 piezo frames without host requests.
The last bytes arrived 31.193 s after the first thermal ping.
The first sensor ping at 60.047 s got no reply within 1 s.
The cause of the silence remains unknown. The test stopped before `2f ff`
or vibration. See the [test log summary](notes/frankless-test.md).

## 2. dac.sock: dac ↔ frank

Path `/persistent/deviceinfo/dac.sock`, fd12. UNIX stream, **ASCII `key = value`**, newline-separated, not CBOR.

- **Poll.** One side sends `"14\n\n"`; frank replies with a status dump: `tgHeatLevelR = N\nheatTimeL = …\nrightP… \n`.
- **Thermal control** shows up here as state: `tgHeatLevelR = 0..N` (both sides on → non-zero; temp +3 → `= 3`; off → `= 0`). *(Partial: the explicit SET message and the status echo still need separating.)*
- **Alarms.** Setting an alarm in the Eight Sleep app sends nothing on dac.sock, and the buzz itself is frame `2c` on ttyS2 (see §1; earlier notes said ttyS1). But dac.sock can start one: `5` (left) / `6` (right) with hex CBOR `{pl, du, pi, tt}` vibrated the left side on 2026-12-09 (`pl` 50, `du` 10, `pi` "double", `tt` now; frank acked `0`). `16 empty` acked `0` after it.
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
- ttyS1 `55` frame: the two unknown f32 pairs and the trailing bytes; `41`: which thermistor is which.
- ttyS2 `33`, `af`, `2f ff` and the `81` answers; where the light level goes.
- Raw sensor NATS stream (`raw.*` on 127.0.0.1:4222) over a real sleep session.
