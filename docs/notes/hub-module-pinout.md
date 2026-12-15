# Hub compute module: what each SoC pin does

Read from our rooted Pod 4 hub on 2026-12-13, without touching the bed: the
live device tree (`/sys/firmware/fdt`), the kernel's pin-mux table
(`/sys/kernel/debug/pinctrl/1000b000.pinctrl`), `/proc/tty/driver/serial`,
the baud rates each UART is set to, and which device files each process
holds open. Raw dumps are in `captures/2026-12-13/pinout/` (git-ignored).

This maps **SoC pin → function**. It does not map SoC pin → gold finger on
the module's card edge; that still needs the module's docs or continuity
probing with the hub unplugged (see "Still to map").

## The two boards

- **Blue compute module** ("i350 SOM"): MediaTek MT8365 (i350, now Genio
  350), RAM, the eMMC (Kingston PJ3032, see [storage](storage.md)) and the
  MT7663BSN Wi-Fi + Bluetooth radio. Plugs into the green board through a
  card-edge connector that looks like a RAM slot. Linux, `frank`, Capybara
  and `bedussi-hub` all run here. The module is 67.6 mm wide (measured), the
  standard SO-DIMM width. From a community replacement board's render: about
  100 contacts per side at 0.6 mm, with the key notch about 16 mm from the
  left edge (measured on the module: 16 mm). That is a 200-pin DDR2
  SO-DIMM edge, the same as the Pod 3's Variscite VAR-SOM.
- **Green control board** (Control Board REV-11): the two STM32s, pumps,
  heaters, power, and the J7 serial console pads.

The device tree says `compatible = "mediatek,mt8365-pumpkin"`, model
"MT8365 Pumpkin": MediaTek's i350 reference design, so the module is likely
close to the public i350 / Genio 350 EVK.

## What the boards say (photo, 2026-12-13)

- The module is Eight Sleep's own: label "i350 SOM Module, Model
  830-00065-00", Eight Sleep logo on the board. Not an off-the-shelf SOM, so
  a spare means a used Eight Sleep module.
- The module faces up in the hub with its components on top (the JEDEC front,
  odd pins), notch at the left. The green board's socket is J100 (AMP/TE).
- Labelled test pads on the module: TP23 `3.3V_EXT` and TP21 `1.8V_EXT` (so
  the slot feeds the module 3.3 V and 1.8 V), TP30 `GND`, TP29 `1.8V_EMMC`,
  TP27 `3.3V_WIFI`, TP39/TP40 `USBD+`/`USBD-`, TP3 `DBGRX`, TP16 `DBGTX`,
  TP34 `RST`, TP31 `PMU`, TP38 `PGM`, TP35 `PDWN`.
- Green board: a header beside the module labelled GND, WP, SDA, SCL, 3.3V
  (an I2C EEPROM with write protect: the `eewp` GPIO), J7 (console), and a
  "SOM RESET" button (SW3).
- The socket's rear row of legs (odd pins, 1 at the notch end) is exposed
  along its back edge. The even row sits under the module.

## Pins in use

Pin numbers are the MT8365's own GPIO numbers (`pinmux` value `>> 8`).

| Pins | Function | Goes to | Used by |
|---|---|---|---|
| 35, 36 | UART0 RX/TX | J7 serial console | kernel console |
| 37, 38 | UART1 RX/TX (`ttyS1`), **38400 baud** | **Thermal STM32** (pumps, heaters, vibration) | `frank` |
| 39, 40 | UART2 RX/TX (`ttyS2`), **921600 baud** | **Sensor STM32** (piezo, presence, bed temp) | `frank` |
| 57, 58 | I2C0 SDA/SCL | unknown | nothing bound |
| 59, 60 | I2C1 SDA/SCL | `0x20` I/O expander (PCAL6416A on Pod 3: STM32 reset/enable, inputs), `0x53` LED driver (IS31FL3194 on Pod 3) | **Capybara** holds `/dev/i2c-1` open; traced 2026-12-13 (PROTOCOLS §1) |
| 61, 62 | I2C2 SDA/SCL | unknown | nothing bound |
| 63, 64 | I2C3 SDA/SCL | unknown | nothing bound |
| 88 | GPIO `sens_pwr` | sensor board power | `ctrl-gpio` group, driven from user space when needed |
| 89, 90, 91 | GPIO `boot0`, `nrst`, `eewp` | STM32 BOOT0, STM32 reset, an EEPROM's write protect | `ctrl-gpio` group; how STM32 firmware gets flashed |
| 87 | GPIO, active low | Pairing button | `gpio-keys` |
| 22, 23, 24 | Keypad row 0, row 1, column 0 | two buttons (keymap: volume down, volume up) | `mtk-kpd` |
| 25 | GPIO (gpio-381) | USB OTG VBUS switch | regulator |
| 80–86 | MSDC2 (SDIO) | MT7663 Wi-Fi + BT, on the module | `wlan0`, `hci0` |
| 74, 126 | GPIO | MT7663 reset / enable | mmc2 |
| 93–104 | MSDC0, 8-bit | eMMC, on the module | `mmcblk0` |

Also enabled: USB (OTG, peripheral by default; `usb0` is a USB gadget network
interface), the AUXADC at `0x11001000`, two PWM controllers, and the MT6357
PMIC's power and home keys. There is **no sound card**: the hub plays no
audio itself.

## What this settles

- **Which STM32 is on which UART:** `ttyS1` at 38400 is the thermal board
  (the same rate as the Pod 3's thermal board) and `ttyS2` at 921600 is the
  sensor board. The sensor link has moved about 1.5 GB since boot against
  about 9 MB on the thermal link.
- **Replacing `frank` needs more than two UARTs:** a replacement board also
  has to drive BOOT0, NRST, sensor power and the EEPROM write protect, and
  probably whatever sits on I2C1.
- **The SoC** is the MT8365 (device tree, verified), closing the open
  question in [RESEARCH §3](../RESEARCH.md).

## Still to map

1. **SoC pin → card-edge finger.** Look for the module vendor's pinout
   (Genio 350 SOM docs). Failing that, use a meter in continuity mode with
   the hub unplugged, from each finger to test points and parts on the green
   board.
2. ~~What's on I2C1.~~ Answered 2026-12-13 by tracing Capybara: `0x20`
   (read every ~0.3 s) and `0x53` (written on a light change). Part numbers
   are Pod 3's (opensleep); confirm from the green board's markings.
3. **I2C0, I2C2, I2C3:** enabled but unused by any driver or process seen.
4. **Power:** which fingers carry the supply rails, and at what voltage.
5. **J10** on the green board (10 pads, purpose unknown) is likely the STM32
   SWD header.

## Finger map, probed with a meter (2026-12-15)

Our section names for the gold fingers, always counted left to right:

| Section | Face | Leg | Pads | JEDEC pin (if Face A is the odd side) |
|---|---|---|---|---|
| 1 | A (up when seated) | short, on the left | 1–20 | 2n−1 |
| 2 | A | long | 1–80, pad 1 next to the notch | 2n+39 |
| 3 | B (flipped) | long, on the left | 1–80, pad 1 at the far end | 202−2n |
| 4 | B | short, on the right | 1–20, pad 1 next to the notch | 42−2n |

Which face carries the odd pins is not confirmed yet; the section numbers stay
valid either way.

**GND** (continuity to TP30):

- Section 1: pads 4, 7, 10, 14, 19 (pins 7, 13, 19, 27, 37).
- Section 2: pads 4, 14, 25, 28, 31, 50, 55, 60, 65, 70, 73, 78 (pins 47, 67,
  89, 95, 101, 139, 149, 159, 169, 179, 185, 195). "70" was read out twice;
  one may be a different pad.
- Section 3: pads 12, 15, 22, 29, 38, 42, 45, 62, 63, 68 (pins 178, 172, 158,
  144, 126, 118, 112, 78, 76, 66).
- Section 4: pads 7, 14, 17, 20 (pins 28, 14, 8, 2).

31 ground pads in all (30 if the repeated "70" was one pad).

**Diode mode, red on TP23 (3.3V_EXT), black on the pad** (module out, 2026-12-15).
Ground reads about 0.372. "OL" means no forward path from the 3.3 V rail; such a
pad may still be a 1.8 V-domain signal or not connected.

- Section 1: 0.67 on pads 12, 13 (pins 23, 25). OL on 1–3, 5, 6, 8, 9, 11,
  15–18, 20.
