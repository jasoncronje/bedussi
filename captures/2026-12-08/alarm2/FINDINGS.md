# Stage 2 — Alarm re-run (full-fd), 2026-12-08

Fixes the gap from the first alarm capture: full-fd `strace` on frank started
*before* the fire, with the LEFT side ON. Captured idle → fire → dismiss.
Log pulled (`alarm2-<ts>.log.gz`, ~33 MB raw). strace left on hub.

## Where the alarm lives
- Alarm **set** still produces nothing on dac.sock — stored in dac/Capybara.
- The **vibration is driven by frank over ttyS1** (fd9, STM32 #1), not dac.sock.
  dac.sock keeps doing its `14`-poll → `tgHeatLevel…` heat status throughout.

## ttyS1 frame (buzz) — captured
Frame: `7e 05 40 <B4> <B5> 0a <B6> <CK CK>`  (0x7e flag, type 0x05, cmd 0x40)
Distinct frames seen during this run:
| payload | count | phase |
|---|---|---|
| `7e 01 01 dc bd` | 40 | keepalive (all phases) |
| `7e 05 40 01 00 0a 8c 29 dd` | 28 | ringing |
| `7e 05 40 00 01 0a 9e 5a 2a` | 20 | ringing |
| `7e 05 40 00 00 0a 8c 5f 69` | 7 | after dismiss |
| `7e 05 40 00 01 0a 8c 68 59` | 1 | transition |

Reading:
- `B4`/`B5` = the two sides' motor bits (toggle 01/00). During ringing they
  alternate `01 00` ↔ `00 01` → that alternation is the buzz pulsing.
- `B6` = intensity/mode byte: **`8c`/`9e` while ringing, `b0` at plain idle**
  (idle `b0` seen in the first-run capture). So B6 flags alarm-active.
- At **dismiss** (02:46:46) B5 drops 01→00 and it settles to a slow
  `40 00 00` / `40 01 00` pair every ~10s = back to keepalive.
- `CK CK` = 2-byte checksum over the frame (decode: likely CRC-16; the trailing
  byte is part of it, there is no `04` terminator on these ttyS frames — that
  `04` was only on the Base GATT frames).

## Decode next (offline)
- Confirm the checksum algo on the `7e …` frames (CRC-16/X25 is the usual match
  for 0x7e HDLC framing — test against these known-good frames).
- Map B4/B5/B6 to (left on, right on, heat level, alarm active) using the dac.sock
  `tgHeatLevel` status at the same timestamps.

## Captured actions (actions.log, Mac wall-clock; strace ts are UTC +8h)
left side ON + alarm set ~6:45 → ring ~6:45 → dismiss ~6:46.

## Remaining
Raw sensors (NATS) — the last Stage 2 capture. Best over a real sleep session.
