# Pod 4 ESP32-S3 compute module

Open [esp32-board.kicad_pro](esp32-board.kicad_pro) in KiCad 10.
This placement study has no routes or schematic. Do not fabricate or power it.
Each J1 pad has a unique placeholder from `TODO_J1_001` through `TODO_J1_200`.
Even ground waits for continuity measurements.

[Top view](renders/esp32-board-top.png) · [Bottom view](renders/esp32-board-bottom.png)

```text
Green control board        J1 (mapping pending)     ESP32-S3-WROOM-1
Thermal STM32  <---------- UART1 38400 ----------> U1 <--> J2 microSD (4-bit)
Sensor STM32   <---------- UART2 921600 ---------> U1 <--> J3 USB-C (data)
LED 0x53 and expander 0x20 <--- I2C1 ------------> U1 <--> J4 UART0
Buttons, BOOT0, NRST, power controls <-----------> U1 <--- SW1 BOOT, SW2 RESET
Supply TBD     ----------- POWER_IN (proposed) --> U2 ---> +3V3
```

J1 uses the [riser](../riser/) footprint with the 1.8 V DDR2 key.
The key center lies 16.25 mm from the left edge with odd contacts facing up.
The four-layer board measures 67.6 × 38 × 1.0 mm. The 38 mm depth is provisional.
The antenna extends another 6 mm. Specify hard gold on both faces and confirm the bevel with the socket vendor.

## Proposed pin budget

RX and TX refer to U1. The last column identifies processor pins on the original module.
See the [pin observations](../../docs/notes/hub-module-pinout.md) and [protocol captures](../../docs/PROTOCOLS.md#1-stm32-link-frank--microcontrollers-ttys1-ttys2).

| Function in signal order | ESP32-S3 GPIO | MT8365 GPIO |
|---|---|---|
| Thermal RX, TX | 4, 5 | 37, 38 |
| Sensor RX, TX | 6, 7 | 39, 40 |
| I2C1 SDA, SCL | 15, 16 | 59, 60 |
| STM32 BOOT0, NRST | 17, 18 | 89, 90 |
| Sensor power, EEPROM write protect | 8, 21 | 88, 91 |
| Pair (active low), keypad rows 0 and 1, column 0 | 47, 38, 39, 40 | 87, 22, 23, 24 |
| Debug UART0 RX, TX | 44, 43 | 35, 36 |
| SDMMC D0 through D3, CMD, CLK | 9 through 14 | local |
| Native USB D−, D+ | 19, 20 | local |
| Boot button | 0 | local |

U1 uses 25 GPIOs. GPIO1, 2, 41, 42 and 48 remain available.
Reserve GPIO35 through 37 for octal memory and GPIO3, 45 and 46 for boot straps.
SW2 pulls EN low. J4 pin order is GND, TX, RX.
J2 leaves both card-detect contacts open. J3 leaves SBU open and isolates USB_VBUS from POWER_IN.

## Parts

| Reference | Part | LCSC |
|---|---|---|
| U1 | ESP32-S3-WROOM-1-N16R8 | [C2913202](https://www.lcsc.com/product-detail/C2913202.html) |
| U2 | AP2112K-3.3TRG1, provisional 600 mA regulator | [C51118](https://www.lcsc.com/product-detail/C51118.html) |
| J2 | Hirose DM3AT-SF-PEJM5 | [C114218](https://www.lcsc.com/product-detail/C114218.html) |
| J3 | GCT USB4105-GF-A | [C3020560](https://www.lcsc.com/product-detail/C3020560.html) |
| J4 | 1 × 3 vertical header, 2.54 mm pitch | TBD |
| SW1, SW2 | Omron B3U-1000P | TBD |

## Before routing

1. With the hub unplugged, map each finger to the control board and module test pads. Record every supply and return.
2. Measure rail voltages, startup order, logic levels and pull-ups with the original module on the riser. Determine whether the interfaces need level translation.
3. Size the supply for simultaneous Wi-Fi and SD writes. A 3.3 V input needs a different path around U2. Resolve USB power isolation, VBUS sensing and ESD protection.
4. Observe the expander at 0x20 during startup. The Pod 3 expander holds both STM32s in reset. Confirm the Pod 4 sequence and its interaction with BOOT0 and NRST before driving outputs.
5. Measure latch fit, case depth, header height, antenna clearance and access to J2 and J3. Identify the SOM reset button connection.

## Rebuild on macOS

From this directory with KiCad 10 and its standard libraries installed, run the following commands.
The generator replaces the PCB, including any manual edits.

```sh
KICAD=~/Applications/KiCad.app/Contents
"$KICAD/Frameworks/Python.framework/Versions/Current/bin/python3" generate.py
CLI="$KICAD/MacOS/kicad-cli"
"$CLI" pcb drc --format json -o drc.json esp32-board.kicad_pcb
for side in top bottom; do
  "$CLI" pcb render --side "$side" --width 1800 --height 1200 --quality basic \
    -o "renders/esp32-board-$side.png" esp32-board.kicad_pcb
done
```

DRC reports 67 unrouted connections and two silkscreen warnings where the antenna extends beyond the board.
The project allows 0.15 mm clearance for J1 and 0.20 mm drills for the exposed pad on U1.
The USB locating holes sit 0.194 mm from copper. Confirm the 0.18 mm hole clearance rule with the fabricator.
