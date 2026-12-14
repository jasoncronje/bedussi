# SO-DIMM probe riser

A pass-through board for mapping the hub's compute-module slot while the hub
runs. It plugs into the green control board's SO-DIMM socket in place of the
blue i350 compute module. The module plugs into the socket on top of the
riser. All 200 lines run straight through, and each also goes to a labelled
test pad. See [hub-module-pinout](../../docs/notes/hub-module-pinout.md) for
what the processor side of each line does.

```
   blue compute module
          │ plugs into
   J2  TE 1473005-4 socket  ─┐
   200 test pads (TP1-TP200) ├─ riser, 4 layers, 1.0 mm
   J1  DDR2 gold fingers    ─┘
          │ plugs into
   green control board socket
```

## Board

| | |
|---|---|
| Size | 67.6 mm wide at the fingers (71.5 mm above them) × 57.9 mm |
| Thickness | **1.0 mm** (SO-DIMM standard; a 1.6 mm board will not fit the socket) |
| Layers | 4, no planes (which pins are ground is not known yet) |
| Card edge | JEDEC MO-224 DDR2 (1.8 V key, notch 16.25 mm from the left edge), KiCad `SODIMM-200_1.8V_Card_edge` |
| Socket | TE 1473005-4, DDR2 200-pin, 5.2 mm, LCSC C428482 (about $3.50) |
| Test pads | 1.2 mm, 2.54 × 2.8 mm grid, labelled with the module pin number |
| Tracks | 0.15 mm, 0.1 mm clearance, vias 0.2/0.4 mm (within JLCPCB's 4-layer limits) |

Order options at JLCPCB: **gold fingers** with a 45° bevel, 1.0 mm thickness,
and PCBA for J2 only (the test pads have no parts).

## Rebuild

```sh
KPY=~/Applications/KiCad.app/Contents/Frameworks/Python.framework/Versions/Current/bin/python3
$KPY generate.py                       # places everything, writes riser.kicad_pcb
$KPY route.py path/to/freerouting.jar  # autoroutes (Freerouting 2.6, Java 21+)
```

Pin numbering: odd pins are on the front of the card edge (the face with
the components, which faces up in the hub), even pins on the back.

## Using it

- Hub unplugged. Pull the module, push the riser into the green socket until
  the latches click, then push the module into the riser's socket.
- The case will not close with the riser in.
- Probe live signals from the top. Pin 1 is marked at the bottom-left.
- **Only watch** the STM32 BOOT0, NRST, sensor power and EEPROM write-protect
  lines; never drive them.
- Power for the whole module runs through 0.15 mm tracks. Fine for probing,
  but watch for heat if the hub is left running on it for long.

## Not checked yet

- The fit beside the green socket's latches. The riser widens 27.5 mm above
  the card edge to make room for its own socket's latches; the green socket's
  latches should end before that, but that hasn't been measured.
- That nothing on the green board touches the riser's underside.
