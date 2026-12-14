# Universal test riser (SO-DIMM)

A pass-through board for mapping, and later taking over, the hub's
compute-module slot while the hub runs. It plugs into the green control
board's SO-DIMM socket in place of the blue i350 compute module, and the
module plugs into the socket on the riser. Every one of the 200 lines goes
through a patch panel on the way, so each line can be probed on either side,
split, measured, rejoined, or handed to an ESP32-S3 through level shifters.
See [hub-module-pinout](../../docs/notes/hub-module-pinout.md) for what the
processor side of each line does.

This is meant to be the one test-board order before the final ESP32 board,
so nothing on it depends on the slot's pinout (still unknown; this board is
how we find it).

```
   blue compute module
          │ plugs into
   J2  TE 1473005-4 socket         pin n = net "M n"
          │
   M n  hole (round pad)  ─┐
   JPn  solder jumper     ├─ patch panel, one cell per line
   E n  hole (square pad) ─┘
          │
   J1  DDR2 gold fingers           finger n = net "E n"
          │ plugs into
   green control board socket
```

Beside it, not wired to any line: an **ESP32-S3-DevKitC-1** socket with every
DevKit pin broken out, two **TXS0108E** 8-bit level shifters with every pin
broken out, and a **GND bus**.

## Board

| | |
|---|---|
| Size | **126.3 × 185.7 mm** overall. 67.6 mm wide at the fingers for the first 28.9 mm (clear of the green socket's latches), then 126.3 mm wide |
| Thickness | **1.0 mm** (SO-DIMM standard; a 1.6 mm board will not fit the socket) |
| Layers | 4, no planes (which pins are ground is not known yet) |
| Card edge | JEDEC MO-224 DDR2 (1.8 V key, notch 16.25 mm from the left edge), KiCad `SODIMM-200_1.8V_Card_edge`, unchanged from v0.1 |
| Socket | J2, TE 1473005-4, DDR2 200-pin, 5.2 mm, LCSC C428482, parallel to the card edge, 10 mm towards pin 1 (the DevKit sits beside it), its rear edge 128.5 mm from the card edge, so the module sits about 133 mm farther out than in the hub |
| Patch panel | 200 cells: E hole, jumper, M hole; 1.0 mm drill / 1.7 mm pad on one 2.54 mm grid |
| Tracks | Panel 0.3 mm; fan-outs routed at 0.25 mm (fingers, J2 far row) and 0.2 mm (J2 near row), then widened to 0.3 / 0.25 mm wherever there is room. Of 32.8 m of track: 0.3 mm 18.2 m, 0.25 mm 12.5 m, 0.2 mm 1.6 m, 0.15 mm 0.09 m (level-shifter pins only), 0.5 mm 0.3 m (DevKit breakouts, GND links). 0.15 mm clearance everywhere, 0.25 mm to the board edge. Vias 0.5 / 0.25 mm (219). Within JLCPCB's 4-layer limits |
| Layer use | F.Cu: odd lines, fingers to E holes and J2's near row; B.Cu: even lines, fingers to E holes; In1: odd lines, M holes to the via strip; In2: even lines, M holes to vias between J2's rows. Every layer's lines keep their order, so nothing crosses |
| Holes | 1.0 mm (grid holes, headers), 1.3 mm (GND loops), 3.2 mm NPTH (2 × M3), 1.1 / 1.6 mm NPTH (J2 pegs), 0.25 mm vias |

### Parts (JLC assembles the first three)

| Ref | Part | LCSC |
|---|---|---|
| J2 | TE 1473005-4 DDR2 SO-DIMM socket | C428482 |
| U1, U2 | TI TXS0108EPWR, TSSOP-20 | C17206 |
| C1-C4 | 100 nF 16 V X7R 0402 (JLC basic) on each VCCA / VCCB | C1525 |
| J3, J4 | 1×22 female header, 2.54 mm, 8.5 mm tall (hand-solder, not in the BOM) | any |
| JP1-JP200 | solder jumpers, closed in copper (no part) | — |

Order at JLCPCB: 4 layers, **1.0 mm**, **gold fingers** with a 45° bevel,
ENIG, PCBA on the top side for J2, U1, U2, C1-C4 (`fab/bom-jlc.csv`,
`fab/cpl-jlc.csv`). Check the TSSOP pin-1 orientation in JLC's placement
preview; their library sometimes needs a rotation fix.

## Layout

From the card edge outward:

1. **Fingers and fan-out** (67.6 mm wide, then a 14 mm band where the lines
   spread to the full width). Instructions are printed here.
2. **Patch panel**, 16 pair columns × 13 rows. A cell is, from the bottom:
   the E hole (square pad, left) and M hole (round pad, right) side by side,
   the module pin number, then the jumper JPn, then a separator line. Pin
   numbers run down each column: 1-13 in the first (1 at the top), 14-26 in
   the next, and so on, in card-edge order from left to right. Each pair
   column is three grid columns wide: an empty routing channel, then E,
   then M, so header strips fit along every E and every M column. Column
   heads E / M are printed under the bottom row and over the top row. The
   last 8 cells of the rightmost column (below pin 200) are **GND** cells.
3. **Via strip** just past the panel's top row (each channel's lines spread
   to 0.55 mm slots; odd lines drop to F.Cu there), then the fan-in to
   **J2**, and the module above it (the module covers about 35 mm beyond
   J2's rear edge; nothing you need is under it).
4. **ESP32-S3-DevKitC-1** to the right of J2, **level shifters** and **GND
   loops** past the module's tip.

Mounting holes (M3): one at the top-left corner, one at the bottom-right
corner of the wide part. Put a standoff under the far one: the board is a
long lever arm on the green socket.

## Using it

### Fitting

- Hub unplugged. Pull the module, push the riser into the green socket until
  the latches click, then push the module into J2.
- **Trim every lead flush on the underside and tape it (Kapton) before use.**
  The riser lies flat a few mm above the green board's parts; nothing may
  stick out below. Solder headers from the top, cut the leads flush.
- Support the far end with a standoff on a mounting hole.
- The case will not close.

### Probing

- E n is the green-board side of line n, M n the module side. With JPn
  closed (as built) they are the same node, so probe either.
- **Only watch** the STM32 BOOT0, NRST, sensor power and EEPROM
  write-protect lines; never drive them.

### Splitting a line (cutting a jumper)

- JPn's two pads are joined by a thin copper bridge. With the hub off, cut
  the bridge with a sharp knife (a couple of strokes, then check with a
  meter that E n and M n are open).
- Now E n goes only to the green board and M n only to the module. A meter
  in series across E n / M n reads the current on that line; a resistor
  across them limits it.
- **Rejoin**: a 2.54 mm jumper shunt across E n / M n (a 1×2 header soldered
  in, or two pins), or a solder blob across JPn's pads.
- Never cut a jumper with the hub running, and never split the module's
  power or ground pins without a reason: the module needs them.

### ESP32 taking over a line

1. Cut JPn. Decide which side the ESP drives: E n to talk to the green
   board (the STM32s, as the module would), or M n to talk to the module.
2. The hub's logic is 3.3 V or 1.8 V, and the ESP32-S3 is 3.3 V. For a 3.3 V
   line a jumper wire from a DevKit breakout hole to the E/M hole is enough.
   For 1.8 V lines go through a level shifter: VCCA = the low side (1.8 V,
   taken from the line's own supply once known), VCCB = 3.3 V from the
   DevKit's 3V3 breakout, OE to VCCA (enables it), GND to the GND bus. Then
   A x ↔ the line, B x ↔ the ESP GPIO.
3. The TXS0108E is auto-direction with weak drive: fine for UART, GPIO and
   I2C-ish signals, not for strong loads or long wires.

DevKit holes: the DevKit goes in USB end up (towards the board's top edge),
antenna towards J2. The left header row is the DevKit's J3, the right is its
J1 (pin 1 of each at the bottom). Each header pin's breakout hole is one grid
step outside its row, with the GPIO name between them. TX / RX are GPIO43 /
GPIO44. The pinout is from Espressif's ESP32-S3-DevKitC-1 v1.1 user guide
and dimension drawing (25.40 mm wide, rows 22.86 mm apart, 2 × 22 pins).

### GND bus

All of these are one net, **not tied to any slot line**: the 8 GND cells,
the two wire-loop posts (bend a wire through each pair of 1.3 mm holes for
scope and logic-analyser clips), the level shifters' GND pins and caps, and
the DevKit's GND pins. Once probing shows which slot pins are ground, wire a
GND hole to one of those E holes. Until then the DevKit and level shifters
share no ground with the hub.

## Rebuild

```sh
KPY=~/Applications/KiCad.app/Contents/Frameworks/Python.framework/Versions/Current/bin/python3
$KPY generate.py                       # places everything and routes all 200 lines (fanout.py), ~4 min
$KPY route.py path/to/freerouting.jar --router.optimizer.enabled=false
                                       # Freerouting 2.6 (Java 21+): only the level shifters, caps, GND bus
$KPY widen.py                          # widens every segment to 0.3 / 0.25 mm where it fits
KC=~/Applications/KiCad.app/Contents/MacOS/kicad-cli
$KC pcb drc -o build/drc.rpt riser.kicad_pcb
$KC pcb render --side top --width 1400 --height 2060 -o renders/riser-top.png riser.kicad_pcb
./fab.sh                               # gerbers, drills, JLC BOM and CPL into fab/
```

Pin numbering: odd pins are on the front of the card edge (the face with
the components, which faces up in the hub), even pins on the back.

## Not checked yet

- The fit beside the green socket's latches. The riser widens 27.5 mm above
  the card edge (to 126.3 mm); the green socket's latches should end before
  that, but that hasn't been measured.
- What is on the green board under the riser's wider, longer footprint: any
  part taller than the gap between the green board and the riser's
  underside will hit it. Measure before plugging in.
- Where the module ends up: about 133 mm farther out than in the hub (and
  10 mm towards pin 1). Nothing may be in the way beyond it.
- The module tip position (assumed 30 mm module seated at the socket's
  centreline, about 35 mm past J2's rear edge); the level shifters' hole row
  starts about 4 mm beyond that.
- The TSSOP rotation in JLC's assembly preview.
- Current through 0.2-0.3 mm tracks, the vias and the jumpers: fine for
  signals and the module's supply pins at normal load, but watch for heat if
  the hub runs on it for long. Each line has one via (odd lines in the strip,
  even lines between J2's rows), so the module side of every line goes
  through a 0.25 mm via.
