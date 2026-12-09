# Stage 2 — Hub↔frank (dac.sock) capture, 2026-12-08

Method: static aarch64 `strace` (6.11) attached to `frankenfirmware` (pid 496),
`-f -tt -yy -xx -s 65535`, tracing read/write/recv*/send* syscalls. frank was
never stopped. Logs pulled to this dir (`*.log.gz`), hub logs deleted, strace
binary left at `/persistent/bedussi-captures/strace`.

## frank's fds
- fd9  = `/dev/ttyS1` (STM32 #1 — left-side / motor side)
- fd10 = `/dev/ttyS2` (STM32 #2 — sensor side; raw sensor frames `\xff\x00…` read here)
- fd11 = TCP 127.0.0.1:4222 (NATS) — frank PUBs `raw.sen…` and `device.…`
- fd12 = UNIX-STREAM `/persistent/deviceinfo/dac.sock`

## dac.sock protocol (fd12) — confirmed
- A poller sends frank `"14\n\n"` (hex `31 34 0a 0a`) ~1/sec; frank replies with a
  plaintext status dump: `tgHeatLevelR = N\nheatTimeL = …\nrightP…`. This is the
  DEVICE_STATUS-style reply, ASCII key=value, not CBOR.
- **Thermal commands land here as state changes:**
  - both sides on → `tgHeatLevelR` goes non-zero
  - temp both +3 → `tgHeatLevelR = 3` (02:20:47)
  - both off → `tgHeatLevelR = 0` (02:21:21)
  - (the explicit SET message wasn't isolated vs the status echo — decode offline)

## STM32 framing (ttyS1/ttyS2) — new
HDLC-ish frames, `0x7e` flag + payload + 2-byte checksum. Seen:
- `7e 01 01 dc bd` — frequent poll/keepalive
- `7e 05 40 00 01 0a b0 9f 86` and `7e 05 40 01 01 0a b0 e9 32` — a 00/01 pair
  written to ttyS1 every ~10s. **Keepalive, NOT the buzz** — it kept sending
  after snooze while the bed was still.
- `7e 02 2f ff 8c e8` — occasional.

## Alarm — partial
- Set (6:25 PM, both sides) produced **nothing on dac.sock** — stored in
  dac/Capybara, not pushed to frank at set time.
- Fire: bed vibrated ~6:27–6:28. I only widened the trace to all fds mid-fire, so
  the **alarm start command was missed** (it fired during the earlier
  socket-only trace). Across the full-fd window only the 3 ttyS frames above
  appeared — no distinct start/stop frame captured.
- Snooze stopped the buzz but produced no distinct frame in the window either.

### GAP / next capture
Re-run the alarm with **full-fd tracing from before the fire** (don't filter to
sockets). Set alarm ~2 min out with a side ON, trace all fds, catch set→fire→
snooze→dismiss end to end. The vibration command is almost certainly a distinct
ttyS1 frame that landed just before my window opened.

## Still to capture (Stage 2 remainder)
- Base over Bluetooth (`btmon` HCI trace) — Base is `YY:YY:YY:YY:YY:YY` ("B12").
- Speaker (BT audio).
- Raw sensors via NATS (`nats sub`) on 127.0.0.1:4222.

## Actions log
See `actions.log` (Mac wall-clock; hub strace timestamps are UTC, +8h offset).
