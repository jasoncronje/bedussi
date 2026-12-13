# Research notes

Collected 2026-12-08 for phase 1 (root, monitor, log, capture). Each fact says where it came from. "Unverified" means nobody has checked it on a Pod 4 hub with a Pod 5 Base.

## 1. Sources

- **free-sleep** (MIT), read at commit `e517213`. We may reuse its code and protocol knowledge.
- **opensleep** by LiamSnow (GPL-3.0). Rust. Replaces all three Eight Sleep programs on a Pod 3 and talks to the two microcontrollers directly. Its `BACKGROUND.md` is the best hardware write-up. **Read it for facts only. Do not copy its code: Bedussi is MIT.**
- **ninesleep** by bobobo1618. Rust. Replaces only the `dac` process on a Pod 3.
- **ZeroSleep** write-up by Bo Lopker. Pod 3 root without a serial console, through the microSD card.
- **Truffle Security**, February 2025. Found an SSH key and a remote-access path for Eight Sleep staff in the firmware, and a live cloud key.

## 2. Eight Sleep's programs on the hub

| Program | What it does | Source |
|---|---|---|
| `frank` (unit `frankenfirmware`, launcher `/opt/eight/bin/frank.sh`) | Drives pumps, heaters and sensors through two STM32 microcontrollers. Connects as a client to `dac.sock`. | free-sleep, opensleep |
| `dac` (Node app in `/home/dac/app`) | Serves `dac.sock` and talks to the cloud. This is what free-sleep replaces. | free-sleep, ZeroSleep |
| `capybara` (`/opt/eight/bin/Eight.Capybara`, .NET) | First-time setup over Bluetooth. Probably also the app-to-hub Bluetooth "Backup Mode". | opensleep, ZeroSleep |
| `swupdate`, `defibrillator`, `eight-kernel` | Firmware update and recovery. | free-sleep mask list |
| `telegraf`, `vector` | Metrics and log shipping to the cloud. | free-sleep mask list |

Nobody has documented which program drives the Base or the speaker.

## 3. Hardware and system

### Pod 3, from the sources

Confirmed on a Pod 3 only; assumed similar on a Pod 4:

- Variscite VAR-SOM-MX8M-MINI (NXP i.MX8M Mini, aarch64) with Wi-Fi and Bluetooth in the module.
- Yocto Linux, systemd, NetworkManager. OS version in `/etc/rat_version`.
- 8 GB eMMC for the root filesystem, plus a microSD card that holds `/persistent`.
- Firmware updates through `swupdate` (`.swu` files from `update-api.8slp.net`).
- Microcontroller UARTs: `/dev/ttymxc0` (thermal board, 38400 baud) and `/dev/ttymxc2` (sensor board, 115200 baud). Only `frank` uses these.
- The Linux users are `root` and `rewt`. SSH listens on port 8822 once keys are in place.

### Our Pod 4 hub

Seen on our Pod 4 hub (photos, 2026-12-08). This contradicts the Pod 3 list above:

- Bottom label: Pod 4, model 10504, date code 2024-10-26, 110–240 V AC, 400 W.
- Main board: "Control Board 830-00067-00 REV-11", sticker model 20500, HW G09. (free-sleep's pinout photo is HW F08.)
- Compute module: a removable card in a SO-DIMM-style slot, labelled "i350 SOM Module, model 830-00065-00". i350 is MediaTek's name for the chip now sold as Genio 350 (MT8365, 4× Cortex-A53, aarch64). This is an inference from the name; the chip itself is under the module or a shield and has not been photographed.
- Wi-Fi and Bluetooth: MediaTek MT7663BSN on the module.
- Not an i.MX: on the Pod 4 the STM32 links are `/dev/ttyS1` and `/dev/ttyS2`, not `/dev/ttymxc*` (verified 2026-12-08, see [Protocols](PROTOCOLS.md)).
- Storage is a 9.7 GB eMMC (`mmcblk0`), seen by the inventory on 2026-12-08. The chip itself is not visible from the top.
- 5-pin header at the top left of the main board, labelled GND, WP, SDA, SCL, 3.3V. That is an I2C EEPROM write header, **not the serial console**. Do not wire the FTDI adapter to it.
- J10 (2×5 pads) and J7 (2×7 pads): unpopulated footprints whose hole pattern matches Tag-Connect TC2050 and TC2070 legged cables.
- **J7 (the lower, 14-pad footprint) is the serial console, verified on this hub:** pin 1 GND, pin 6 RX (board input), pin 8 TX (board output), the same numbers as free-sleep's Pod 3 pinout. With the J7 label at the top, pin 1 is the top-right pad; odd pins run along the top row, even pins along the bottom. See the photo below.
- J10 (the upper, 10-pad footprint) is not the console. Its purpose is unknown.

![J7 close-up with pins 1, 6 and 8 numbered](media/pod4/annotated/D2-j10-j7-footprints-annotated-crop.jpg)

Verified on this Pod 4 (2026-12-08): there is an A/B root layout (`current_slot=a`, `rootfs_a` is `mmcblk0p5`), and `btmon` and `hcidump` are installed. The SoC is a MediaTek MT8365 (i350) on a plug-in compute module (device tree, 2026-12-13); pin map in [notes/hub-module-pinout.md](notes/hub-module-pinout.md).

## 4. Root method

From free-sleep's `INSTALLATION.md`. The step-by-step version for our hub is the [root runbook](runbooks/root-pod4.md).

1. Open the hub: 4 T20 Torx screws under the rubber feet, lift the hub off the bottom panel, slide each side panel down about half an inch and off, then the front grille.
2. Serial console: 3.3 V, 921600 baud. Pads: pin 1 GND, pin 6 RX, pin 8 TX. **Verified on our Pod 4 (HW G09)** on header J7; see section 3. free-sleep's `docs/pod_4_teardown/2_circuit_board.png` shows where the pads are on a Pod 4.
3. Interrupt U-Boot, check `current_slot=a`, then:

   ```sh
   setenv bootargs "root=PARTLABEL=rootfs_a rootwait init=/bin/bash"
   run bootcmd
   ```

4. Mount `proc`, `sys`, `dev` and `run`, then:

   ```sh
   mount -o remount,rw /
   passwd root
   passwd rewt
   sync
   reboot -f
   ```

5. A Pod 5 must be set up in the Eight Sleep app before rooting.

Verified on 2026-12-08: U-Boot can still be interrupted on current Pod 4 firmware, at 921600 baud (see [Root the hub](runbooks/root-pod4.md), step 7).

### What free-sleep turns off

`systemctl disable --now`, then `mask`, on:

```sh
swupdate-progress swupdate defibrillator eight-kernel telegraf vector frankenfirmware dac swupdate.socket
```

Phase 1 does not follow this list. It masks only the update units (`swupdate`, `swupdate.socket`, `swupdate-progress`, `defibrillator`, `eight-kernel`). Masking `frankenfirmware` and `dac` stops the stock software from running the bed, and that belongs to the phase where Bedussi takes over.

It also blocks internet with iptables (LAN, loopback and NTP allowed) and writes Wi-Fi settings to `/persistent/system-connections/*.nmconnection`.

## 5. The `dac.sock` protocol

From free-sleep's server code. What we decoded from our own captures is in [PROTOCOLS.md](PROTOCOLS.md).

- Path: `/persistent/deviceinfo/dac.sock` on a Pod 4 (`/deviceinfo/dac.sock` on a Pod 3). The real value is `DAC_SOCKET=` in `/opt/eight/bin/frank.sh`.
- We are the server. `frank` connects in. Only one connection is kept.
- The server speaks first. Nothing is sent on connect.
- Request: ASCII `<number>\n<argument>\n\n`. The argument defaults to the string `empty`. `DEVICE_STATUS` is sent as the number alone.
- Response: bytes up to the next `\n\n`. One request at a time. free-sleep waits 10 s, then drops the socket.
- `frank` answers every command: free-sleep waits for a reply each time. Only the contents of replies other than `DEVICE_STATUS` are undocumented.
- free-sleep strips newlines from arguments. Our `frank-proto` crate refuses them instead.

Commands:

| Number | Name | Argument |
|---|---|---|
| 0 | HELLO | |
| 1 | SET_TEMP | defined, never used by free-sleep |
| 2 | SET_ALARM | defined, never used by free-sleep |
| 3 | RESET | unused |
| 4 | FORCE_RESET | unused |
| 5 / 6 | ALARM_LEFT / ALARM_RIGHT | hex of CBOR `{pl: intensity 1-100, du: seconds, pi: "double" or "rise", tt: epoch seconds}`. free-sleep sends `tt` as the current time to start the alarm now, and the 10-second minimum on `du` is free-sleep's own limit. Whether `frank` accepts a future `tt` is unverified. |
| 7 | FORMAT | unused |
| 8 | SET_SETTINGS | hex of CBOR map with keys `gl`, `gr`, `lb` (gain left, gain right, LED brightness) and `v` (probably a version; 12 in free-sleep's mock data) |
| 9 / 10 | LEFT / RIGHT_TEMP_DURATION | seconds as a string. On is `43200`, off is `0` |
| 11 / 12 | TEMP_LEVEL_LEFT / RIGHT | integer string, -100 to 100 |
| 13 | PRIME | `empty` |
| 14 | DEVICE_STATUS | none |
| 16 | ALARM_CLEAR | `empty` |
| 17 | ALARM_SOLO | unused |
| 18 | STOP_PRIME | unused |

`DEVICE_STATUS` reply: lines of `key = value`, all strings.

- `tgHeatLevelL`, `tgHeatLevelR`: target level, -100 to 100.
- `heatLevelL`, `heatLevelR`: current level, -100 to 100.
- `heatTimeL`, `heatTimeR`: seconds remaining. Above 0 means the side is on.
- `sensorLabel`, `waterLevel` (`true`/`false`), `priming` (`true`/`false`).
- `settings`: quoted hex of the CBOR settings map.
- Optional `doubleTap`, `tripleTap`, `quadTap`: JSON `{"l":n,"r":n}` counters.

Level to temperature: `°F = 82.5 + level / 100 × 27.5`, so 55 to 110 °F.

Model detection: third dash-separated field of a label. Cover from `sensorLabel` (Pod 3 `>= H00`, Pod 4 `>= I00`, Pod 5 `>= J00`). Hub from `device-label` (Pod 4 `>= G00`, Pod 5 `>= G53`). The Pod 5 values are a guess in free-sleep. A hub below `G00` counts as a Pod 3 only if the label file is at `/deviceinfo/device-label`.

Known caveats: an alarm does not run if the side is turned off before it fires. Alarm state is not read back from `frank`.

## 6. Raw sensor data

From free-sleep's biometrics code:

- Two sources, depending on firmware:
  - Files: `/persistent/*.RAW` (not `SEQNO.RAW`). free-sleep's docs say these only appear when the hub cannot reach the internet. free-sleep's code assumes each file covers about 15 minutes; nothing documents it.
  - Newer firmware: a local NATS JetStream at `nats://127.0.0.1:4222`, stream `raw`, stored under `/persistent/jetstream`. Subjects: `raw.sens.piezo`, `raw.sens.capsense`, `raw.sens.bedtemp`, `raw.frz.temp`, `raw.log`, `raw.frz.health`, `raw.sens.health`, `raw.frz.therm`.
- File format: concatenated CBOR maps `{seq: int, data: bytes}`. `data` is itself a CBOR map with a `type`. NATS messages carry the inner map directly. `ts` is epoch seconds. A record's `data` can be missing or empty; free-sleep skips those as placeholders.

Record types:

| `type` | Fields |
|---|---|
| `piezo-dual` | `adc`, `freq` (500), `gain` (400), `left1`, `right1`, optional `left2`, `right2`, `seq`, `ts`. Each channel is a byte string of int32 samples, 500 per record, one record per second. Little-endian (checked on the 2026-12-09 sweep). Runs of up to 26 samples of `0x7FFFFFFF` appear now and then in both channels at once: a fill value, not data. A Pod 4 has one piezo per side. |
| `capSense` (Pod 3/4) | `left` and `right`, each `{out, cen, in, status}` integers. |
| `capSense2` (Pod 5 firmware) | `left` and `right`, each `{values: [8 floats], status}`, plus a `version` field (free-sleep accepts only 1). free-sleep's one sample has no `seq`. |
| `bedTemp` | `amb`, `mcu`, `hu`, and per side `{side, out, cen, in}`. Probably hundredths of a degree. |
| `frzTemp` | `left`, `right`, `amb`, `hs`. |
| `log` | `level`, `msg`, `seq`, `ts`. |

free-sleep's vitals, for reference later: presence is piezo peak-to-peak above 200,000 over 3 s. Heart rate uses HeartPy on a 0.5-20 Hz bandpass. Breathing is an FFT over 30 s. HRV is SDNN over 300 s.

## 7. Base and speaker

This is the least known part, and the sources disagree with what we expected.

- free-sleep has no Base, speaker or Bluetooth code at all.
- Eight Sleep says the Pod 5 Base speaker plays only its own app content: "No Bluetooth. No pairing." So the speaker is not a normal Bluetooth speaker you pair a phone with.
- Eight Sleep's "Backup Mode" uses Bluetooth between the phone and the hub. Through it you can set the Base position and turn sound off, so the hub relays commands to the Base.
- Eight Sleep's Pod 6 announcement says the water cord and a USB cable were merged into one connector linking the Base and add-ons to the hub. That suggests a wired link on the Pod 6. This setup has no cable between Base and hub, so on this bed the link is wireless.
- The Base's manufacturer is unknown. If it turns out to embed a common controller (Keeson, Okin, Richmat), the `smartbed-mqtt` and `ha-adjustable-bed` projects document those Bluetooth protocols.

So phase 1 has to find out, in this order: which transport the hub uses for the Base (Bluetooth Classic, Bluetooth Low Energy, Wi-Fi or other), which program owns it, how audio reaches the speaker, and where the sound files live.

## 8. Not found

- Any Pod 4 teardown naming its chip.
- The Pod 4 hub's or the Base's FCC filings.
- What the reply to a non-status `dac.sock` command looks like.
- RAW file naming, size and retention.
- Disk space free on the hub.
