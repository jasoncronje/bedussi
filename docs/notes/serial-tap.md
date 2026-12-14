# Serial tap: recording frank's STM32 traffic

Why: the replacement compute board will be an ESP32, which can't run Eight
Sleep's `frank`. It has to speak frank's protocol with the two STM32s itself,
so we record that protocol first.

## How it works

- `frank` (`frankenfirmware`) owns both ports: fd 9 is `/dev/ttyS1` (thermal
  STM32, 38,400 baud), fd 11 is `/dev/ttyS2` (sensor STM32, 921,600 baud).
- The hub has no strace, ftrace, kprobes or BPF (kernel 5.15.47-mtk), so the
  hub binary carries its own tracer: crate `crates/ptrace-tap`, run as
  `bedussi-hub serial-tap <pid> <port>...`, a child of the hub.
- It only reads frank's registers and memory. Without `PTRACE_O_EXITKILL`, so
  if the tracer dies frank carries on untraced (checked on the hub against a
  test process: SIGKILL on the tracer left it running).
- The hub keeps the records in memory (10 min, 48 MB) and serves them at
  `GET /v1/serial`, same format as `/v1/raw`. Nothing goes to the worn eMMC.
- The data logger container stores them in
  `<data>/serial/serial-YYYYmmddTHHZ.txt.gz`: `<unix ms> <subject> <hex>`.
  Subjects: `serial.ttyS1.r` / `.w` (bytes frank read / wrote),
  `serial.ttyS1.ioctl` (request, then any termios it set), `serial.tap` (notes).

## Turning it on and off

On the hub: `echo ttyS1 > /persistent/bedussi/serial-tap` (add `ttyS2` for the
sensor port). Empty the file or delete it to stop. The hub checks every 5 s.

## Catching a service restart

1. Save the port list and empty `/persistent/bedussi/serial-tap`.
2. Wait for `TracerPid: 0` in the current frank process's `/proc/<pid>/status`.
3. Run this command on the hub in a separate shell.

   ```sh
   /persistent/bedussi/bin/bedussi-hub serial-tap --wait frankenfirmware ttyS1 ttyS2 >/tmp/startup.txt 2>/tmp/startup.log
   ```

4. Wait for `waiting for new frankenfirmware` in the log before an approved restart of `frank.service`.
5. After the capture, stop the standalone tracer and restore the port list.
6. Make sure that the hub logs `frank connected` and that `/v1/state` updates.
7. Copy the files to the Mac under `captures/`.

The tracer snapshots existing PIDs and sleeps 1 ms between scans of `/proc`.
It matches the exact Linux `comm` (up to 15 bytes) of a new PID.
The log gives the detection time in Unix milliseconds. Polling can miss early calls.

For an ioctl, read the 4-byte request and 8-byte argument in little-endian order.
For `TCSETS`, `TCSETSW` and `TCSETSF`, the next 36 bytes hold the requested termios.
Read `c_cflag` at byte offset 20 from the start of the record data.
On this hub, mask it with `0x100f` for the baud code.
`0x000f` means 38,400 and `0x1007` means 921,600.
The tracer records requests at entry, so the record alone cannot prove success.

## Pod 4 restart capture (2026-12-13)

Local files: `captures/2026-12-13/frank-startup/{trace.txt,tap.log}`.
The tap detected frank 39 ms before its first recorded ioctl.
The trace spans 61,007 ms and contains 6,520 records.
The peak rate over a 10 s interval was 6,834 stops/s.

Both ports started at 38,400 baud. The following frames include length and CRC.

| Operation | frank → board | Board → frank |
|---|---|---|
| Ping | `7e 01 01 dc bd` | Firmware `7e 03 81 00 46 35 64` or bootloader `7e 03 81 00 42 75 e0` |
| Reboot (thermal only) | `7e 01 05 9c 39` | `7e 02 85 00 60 ad` |
| Hardware info | `7e 01 02 ec de` | Starts with `7e 82 82 00` |
| Firmware info | `7e 01 04 8c 18` | Starts with `7e 82 84 00` |
| JumpToFirmware | `7e 01 10 de ad` | `7e 02 90 00 9c 2b` |
| PID mode (thermal only) | `7e 05 44 00 00 00 00 69 a0` | `7e 02 c4 00 5e 50` |

The thermal board answered in firmware, rebooted and answered in the bootloader at 5.032 s.
After both info requests and the jump, frank set PID mode and both targets at about 10 s.
The sensor produced undecodable bytes during the first 15 pings.
Its first valid pong came at 60.056 s, followed by both info requests and the jump.
At 60.145 s frank switched ttyS2 to 921,600 baud.
The journal records sampling at about 64 s. For future traces, keep recording through the first sensor samples.
See [the startup timeline](../PROTOCOLS.md#pod-4-startup-after-a-frank-service-restart).

## Analysing a capture

Concatenate the bytes per port and direction, split at `7e`, unstuff
(`7d xx` → `xx ^ 0x20`), then `LEN`, payload, CRC (docs/PROTOCOLS.md §1).

## Cost

Tracing stops frank at every syscall of its 11 threads: about 7,300 stops/s
measured (2026-12-13). The tracer detaches by itself above 20,000/s. Start with
ttyS1 only; ttyS2 adds a read per few bytes at 921,600 baud.

## First look (15 s, ttyS1)

94 reads and 7 writes. Frames start with `0x7e`, e.g. frank writes
`7e 05 40 00 00 00 0d 5c 0d 83` and the STM32 answers `7e 06 c0 00 ...`.
Compare with `crates/stm32-frame`.

## Test commands (2026-12-13, ttyS1)

Left side on, level 10, level -20, off, 8 s apart, through `POST /v1/commands`.
Each command shows up on ttyS1 within 50 ms as a pair of writes, one per side,
and frank repeats the pair every 10 s:

```text
7e 05 40 <side> <on> <target hi lo> <crc hi lo>
7e 05 40 00 01 0b 40 43 a8   left on, target 0x0b40 = 2880 (28.80 °C?)
7e 05 40 00 01 09 9c 2f 3b   left level -20, 0x099c = 2460 (24.60 °C?)
7e 05 40 00 00 09 9c 18 0b   left off
7e 05 40 01 00 0d 5c 7b 37   right, off, 0x0d5c = 3420 (34.20 °C = its targetC)
7e 01 01 dc bd               every 5 s: a poll; the STM32 answers 7e 06 c0 ...
```

"On" sends the target of the side's saved level, so level 10 after "on" at
level 10 changes nothing. The check bytes are CRC-16/AUG-CCITT, and frames are
byte-stuffed. The full map is in docs/PROTOCOLS.md §1 (test sweep the same
night: levels, both sides, vibration, light, prime; ttyS2 on as well).
