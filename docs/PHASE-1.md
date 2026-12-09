# Phase 1

Root, monitor, log, capture. This is checkpoint 1 of the [PRD](PRD.md), planned in detail. Facts come from [RESEARCH.md](RESEARCH.md).

## Goal

End phase 1 with recorded evidence of everything the later phases need:

1. Root access to the hub that survives reboots.
2. A full picture of what runs on the hub.
3. Recordings of the hub talking to `frank`, to the Base and to the speaker, taken while Eight Sleep's own software still works.
4. A few nights of raw sensor data.

Phase 1 changes as little as possible on the hub. Eight Sleep's software keeps running the bed the whole time.

## Principles

- **Watch before replacing.** `dac`, `frank` and `capybara` stay running. The Base and speaker only do anything while the stock app can still drive them, so that is the only time their traffic can be recorded.
- **Only block firmware updates.** Mask the update units (`swupdate`, `swupdate.socket`, `swupdate-progress`, `defibrillator`, `eight-kernel`) and nothing else. Internet stays on, because the stock app needs it.
- **Everything is undoable.** Each change to the hub is written down with its undo step.
- **Recordings are private.** They hold biometric data and home network details. They live in `captures/`, which git ignores.

## Stages

### Stage 0: root (by hand, with the runbook)

Follow the [root runbook](runbooks/root-pod4.md). Ends with SSH access on port 8822 and firmware updates masked.

Checks to make on the way, each one closing an open question:

- Are the debug pads really pin 1 GND, pin 6 RX, pin 8 TX on this board?
- Can U-Boot be interrupted?
- Is there a second root partition (`current_slot`)?

### Stage 1: inventory

Run `tools/capture/inventory.sh` over SSH. It only reads. It records:

- Hardware and OS: `/proc/cpuinfo`, memory, disks and free space, flash chip size, maker and wear (`/sys/block/mmcblk*`), `/etc/rat_version`, kernel version, device label.
- Programs: process tree with command lines, systemd units and their unit files, listening sockets, Unix sockets, open files of `frank`, `dac` and `capybara`.
- Radios: Bluetooth adapters, paired and connected devices, Wi-Fi state, USB devices, serial ports in use.
- Eight Sleep's files: listings of `/opt/eight`, `/home/dac/app`, `/persistent`, `/deviceinfo`, with sizes and hashes, not contents.
- Tools present: `btmon`, `hcidump`, `strace`, `tcpdump`, `nats`, `python3`, `dbus-monitor`.

This answers which program owns the Base and speaker, and which transport they use.

### Stage 2: capture

Each capture is a script in `tools/capture/` that starts a recording, tells you which actions to do in the Eight Sleep app, and stops.

| Capture | How | Answers |
|---|---|---|
| Hub to `frank` | Record the traffic on `dac.sock` between the stock `dac` and `frank` | Reply formats, commands free-sleep never uses, how alarms and schedules are really sent |
| Hub to Base | Record on the transport that stage 1 found. For Bluetooth: an HCI trace with `btmon`. | The Base's commands for head, feet, flat and presets |
| Hub to speaker | Same transport question, plus where sound files are stored and how playback starts | Volume, play, stop, soundscapes, alarm sounds |
| Raw sensors | Read the NATS `raw` stream for whole nights. RAW files are the fallback: free-sleep's docs say they only appear when the hub has no internet, and phase 1 keeps internet on. | Data for the metrics work |
| Cloud traffic | Hostnames and timing only, no payload decryption | What the hub depends on |

The scripted app actions, one at a time with a pause between: each side on and off, temperature up and down, priming, an alarm set, fired, snoozed and stopped, Base head up, feet up, flat, each preset, speaker volume steps, each soundscape, sleep timer.

How to record `dac.sock` is decided after stage 1, because it depends on which tools the hub has. Options in order of preference: tracing `frank`'s socket reads and writes with `strace`, or a small relay that sits between `frank` and `dac`. The relay needs `frank` restarted, which breaks the "watch before replacing" rule, so it is a last resort.

### Stage 3: pull and decode

`tools/capture/pull.sh` copies recordings to the Mac into `captures/<date>/`. The Rust crates below decode them into readable logs.

## Code layout

One Cargo workspace. Every crate lives in `crates/<name>` and is picked up automatically.

| Path | What | Needs hardware |
|---|---|---|
| `crates/frank-proto` | The `dac.sock` protocol: framing, commands, `DEVICE_STATUS` parsing, CBOR payloads. Includes a fake `frank` for tests. | No |
| `crates/raw-sensor` | Decoder for RAW files and NATS `raw` messages into typed records. | No |
| `tools/capture/` | Shell scripts that run on the hub or from the Mac: inventory, captures, pull. | To run, not to write |
| [`docs/runbooks/root-pod4.md`](runbooks/root-pod4.md) | Step-by-step root guide with a check and an undo for every step. | To follow |
| `crates/bedussi-observe` | On the hub: records raw sensor data (NATS and/or RAW files) into rotating RAW files, read-only, within a disk cap and a free-space floor. On the Mac: decodes `capture-frank.sh` strace logs and summarises recordings. Includes the static aarch64 musl build (rustup target + `rust-lld`) and a systemd unit. | To run, not to write |

`dac.sock` traffic is recorded by `capture-frank.sh` (strace on `frank`), not by `bedussi-observe`, which only decodes those logs.

## Rules for the code

- Rust, stable toolchain, edition 2024.
- `frank-proto` and `raw-sensor` are libraries with no async runtime and no I/O beyond `std::io::Read`/`Write`, so they can be tested with plain byte buffers.
- free-sleep is MIT: its code and protocol details may be reused, with credit.
- opensleep is GPL-3.0: read it for facts, never copy its code.
- Builds on the Mac use `-j 2`. Other services share the machine.
- No telemetry, no network calls from library code.

## Open questions phase 1 must close

1. Debug pad pinout on a Pod 4. **Answered:** header J7 (the lower 14-pad footprint), pin 1 GND, pin 6 RX, pin 8 TX, same as the Pod 3 (see [RESEARCH.md](RESEARCH.md), section 3).
2. Whether U-Boot can be interrupted on current firmware. **Answered:** yes, at 921600 baud (runbook step 7).
3. Which program drives the Base and speaker, and over which transport. **Answered:** Eight Sleep's `Capybara`; the Base over BLE GATT, the speaker is the Base over Bluetooth A2DP (see [PROTOCOLS.md](PROTOCOLS.md)).
4. How audio reaches the speaker and where sound files live. **Answered:** PulseAudio to the Base's A2DP sink. Capybara's tracks live in `/persistent/tracks`, bind-mounted from the card.
5. Reply format of non-status `dac.sock` commands. **Answered:** `frank` answers `0\n\n` to a set.
6. Whether this firmware writes RAW files, uses NATS, or both, with internet on. **Answered:** raw sensor data is on the local NATS bus (`rawmem.>`) with internet on.
7. What `frank` does on its own when nothing is serving `dac.sock`. **Answered:** keeps the bed as it is and reconnects within about 30 s once something listens.
8. Free disk space on the hub, and how much a night of raw data takes. **Answered:** 838 MB free on the card (p8); full-rate raw is about 650 MB a day (see [notes/storage.md](notes/storage.md)).

## Work split

Done and merged into `main` on 2026-12-08:

1. `frank-proto` crate.
2. `raw-sensor` crate.
3. Capture toolkit and root runbook.

Then: `bedussi-observe` (branch `phase1/observe`), untested on the hub.

Next: the on-hub work with someone at the bed.
