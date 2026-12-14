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

Level 10 sent the same target as "on" (0x0b40), so the target may ramp, not
jump; check with a longer capture. The CRC is not identified yet.
