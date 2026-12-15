# Bedussi breakout v1 (SO-DIMM fingers to 2.54 mm holes)

A bare board with no parts. It plugs into the hub's SO-DIMM socket (J100 on
the green control board) in place of the blue compute module and brings each
of the 200 gold fingers out to its own numbered 2.54 mm through-hole, so
jumper wires or pin headers can go straight to a meter or an ESP32 on a
breadboard. See [hub-module-pinout](../../docs/notes/hub-module-pinout.md)
for the section names and what is known about each finger.

**Status: ordered 2026-12-15 from JLCPCB (5 bare boards, 2 layers, 1.0 mm, ENIG, gold fingers with 45° bevel). The fab zip keeps its old "NOT-YET-ORDERED" file name; it is the file that was ordered.** Renders:
[top](renders/breakout-top.png), [bottom](renders/breakout-bottom.png).

## Board

| | |
|---|---|
| Size | **67.6 × 93.1 mm**. The full length stays at the card edge's 67.6 mm width (the socket's latches close on the side notches as on a module). The module is about 30 mm long, so the board reaches about 63 mm past where the module ends |
| Thickness | **1.0 mm** (SO-DIMM; a 1.6 mm board will not fit the socket), same as the riser |
| Layers | **2**, no vias. Face A fingers (odd JEDEC pins) route on F.Cu, face B fingers (even) on B.Cu |
| Card edge | J1, KiCad `SODIMM-200_1.8V_Card_edge` (JEDEC MO-224 DDR2, notch 16.25 mm from the left edge), and the same outline up to the side latch notches, unchanged from the riser |
| Holes | 200 finger holes + 6 GND-bus holes: 1.0 mm drill, 1.7 mm pad. 2 × M3 (3.2 mm NPTH) at the far corners for a standoff |
| Tracks | 0.2 mm (a few 0.3 mm), 0.15 mm clearance, 0.25 mm to the board edge, all within JLCPCB's standard 2-layer limits |
| Ground | **None on board.** No pour, no copper joining any two fingers: all 200 fingers, including the 31 measured as ground, go to their own isolated hole. A separate 6-hole GND bus (joined to each other only) is for jumpering to whichever pad really is ground |
| Copper fill | None. The board is all 0.2 mm tracks, evenly spread over both layers (about 6 m each); a 1.0 mm 2-layer board like this needs no thieving at JLCPCB. A hatched unconnected fill could be added if a fab asks |
| Finish | ENIG, gold fingers with a 45° bevel on the card edge. Bare board: no BOM, no CPL |

## Hole layout

Ten columns of 20 holes, each column one 1×20 header strip (or two 1×10).
The columns come in pairs 2.54 mm apart (so a 2×20 header also fits a pair),
with a routing channel between pairs. Every column has pad 1 at the bottom,
next to the card edge, and counts upward.

From left to right, as seen from the top (face A):

| Pair | Left column (B) | Right column (A) |
|---|---|---|
| 1 | Section 4, pads 1–20 | Section 1, pads 1–20 |
| 2 | Section 3, pads 61–80 | Section 2, pads 1–20 |
| 3 | Section 3, pads 41–60 | Section 2, pads 21–40 |
| 4 | Section 3, pads 21–40 | Section 2, pads 41–60 |
| 5 | Section 3, pads 1–20 | Section 2, pads 61–80 |

This follows the fingers: pair 1 sits over the short leg (sections 1 and 4),
section 2 runs left to right like its fingers, and section 3 runs right to
left seen from the top, which is left to right seen from face B (turn the
board over and section 3 reads in order, pad 1 on the left).

Silkscreen:

- **Top:** every hole is labelled with its section-pad name ("2-14"), face B
  column labels on the left of their holes, face A on the right. Column heads
  S1-S4 above, "B" / "A" under each column.
- **Bottom:** the same holes labelled with the JEDEC pin number (assuming
  face A carries the odd pins, which is not confirmed yet).
- **Measured GND (hint only):** the 31 pads measured as ground have a
  **boxed (inverted) label** on both sides, with the legend "measured GND,
  not connected on board". Their holes are ordinary round holes, isolated
  like every other finger.
- **GND bus:** the six square holes at the far end, joined to each other by
  copper on both layers and to nothing else, labelled "GND BUS - jumper to a
  ground pad". Run a jumper from it to a finger hole once that pad is
  confirmed as ground, then use the bus for meter and ESP32 ground clips.

Measured ground (continuity, 2026-12-15), marked on the silk only:

- Section 1: 4, 7, 10, 14, 19
- Section 2: 4, 14, 25, 28, 31, 50, 55, 60, 65, 70, 73, 78
- Section 3: 12, 15, 22, 29, 38, 42, 45, 62, 63, 68
- Section 4: 7, 14, 17, 20

None of these is treated as certain, so none is connected to anything on the
board. Power pins are still unknown.

## Why this size

- **Width:** kept at the card edge's 67.6 mm for the whole length. Ten hole
  columns plus six channels of 20 lanes per layer (0.2 mm tracks at 0.35 mm
  pitch) fit in 64.9 mm, leaving about 1.4 mm of copper-free margin per side.
  No need to widen.
- **Length:** 27 mm of fan-out above the fingers (lines shift up to 11 mm
  sideways to reach their channel) puts the first hole row 32.4 mm from the
  card edge, just past the end of the blue module's outline and clear of the
  latches. Then 48 mm of hole field, the column heads, the spare GND row and
  the M3 holes: 93.1 mm overall, inside the 90-110 mm target.

## Routing

Each layer is one "river": its 100 lines keep their finger order from the
card edge to the holes, so nothing crosses and no vias are needed. In each
channel a layer's 20 lanes end in a staircase into the column beside it, the
lane nearest the holes serving the lowest row. Face A lines reach the A
column on the channel's left, face B lines the B column on its right.

The fan-out is routed by the riser's pure-Python river router
([../riser/fanout.py](../riser/fanout.py)); the lanes and staircases are
placed directly by [generate.py](generate.py). [../riser/widen.py](../riser/widen.py)
then widens any segment that has room to 0.3 mm.

## Rebuild

```sh
KPY=~/Applications/KiCad.app/Contents/Frameworks/Python.framework/Versions/Current/bin/python3
KC=~/Applications/KiCad.app/Contents/MacOS/kicad-cli
$KPY generate.py > build.log 2>&1        # places and routes everything, ~1.5 min
RISER_PCB=$PWD/breakout.kicad_pcb $KPY ../riser/widen.py 0.3 0.25
$KC pcb drc --severity-all --format json -o drc.json breakout.kicad_pcb
$KC pcb render --side top --width 1600 --height 2200 --quality high --background opaque \
  -o renders/breakout-top.png breakout.kicad_pcb
$KC pcb render --side bottom --width 1600 --height 2200 --quality high --background opaque \
  -o renders/breakout-bottom.png breakout.kicad_pcb
./fab.sh                                  # gerbers + drills into fab/
```

Run these one at a time. DRC on 2026-12-15 (KiCad 10.0.8, all severities):
**0 violations, 0 unconnected** ([drc.json](drc.json)).

## Using it

- Hub unplugged. Pull the blue module and push the breakout into J100 with
  the "THIS SIDE UP" face up (face A, where the module's components were),
  until the latches click.
- Solder headers from the top and **trim the leads flush underneath**: the
  board lies flat a few mm over the green board and the hub housing.
- Put a standoff under one of the M3 holes: the board is a 93 mm lever arm on
  the socket.
- Ground: first jumper the GND bus to a finger hole you have confirmed is
  ground (a boxed label is only a hint). Nothing on the board does this for
  you.
- An ESP32 on a breadboard: jumper wires from its GPIOs to the holes, and
  its GND to the GND bus. Mind the voltage: some hub lines are 1.8 V.

## Not checked yet

- **Latch fit.** The outline through the latch region is the riser's (and
  JEDEC's) card edge, but neither board has been tried in J100 yet.
- **What is under the overhang.** The board reaches about 63 mm past the end
  of the blue module, over the green board and onto the hub housing (a
  competitor's board of the same concept does this). Tall parts on the green
  board or housing ribs under that area have not been measured. Header leads
  must be trimmed flush and taped.
- **Ground map.** The 31 boxed labels come from one continuity session
  (and "70" was read out twice in section 2, so the list may be off by one).
  They are silk only: the board connects no finger to any other, so a wrong
  mark cannot short anything. Confirm a pad before jumpering it to the GND bus.
- **Odd pins on face A** is assumed for the bottom-side JEDEC numbers only;
  the section-pad labels on top are right either way.
- **Current.** The fingers' tracks are 0.2 mm: fine for signals and probing,
  not meant to feed the module's supply.
- **Socket wear.** Each insertion wears the J100 contacts a little; gold
  fingers (hard gold) help.
