#!/bin/sh
# Write the JLCPCB files into fab/: gerbers + drills (zipped), the BOM and
# the CPL for the parts JLC assembles (J2, U1, U2, C1-C4).
set -eu
cd "$(dirname "$0")"
KC=${KICAD_CLI:-"$HOME/Applications/KiCad.app/Contents/MacOS/kicad-cli"}

rm -rf fab
mkdir -p fab/gerbers
"$KC" pcb export gerbers --layers F.Cu,In1.Cu,In2.Cu,B.Cu,F.Paste,B.Paste,F.Silkscreen,B.Silkscreen,F.Mask,B.Mask,Edge.Cuts \
  --subtract-soldermask --use-drill-file-origin -o fab/gerbers riser.kicad_pcb
"$KC" pcb export drill --format excellon --excellon-separate-th --excellon-units mm \
  --generate-map --map-format gerberx2 -o fab/gerbers/ riser.kicad_pcb
"$KC" pcb export pos --format csv --units mm --side both -o fab/pos.csv riser.kicad_pcb
(cd fab/gerbers && zip -q ../riser-gerbers.zip *)

python3 - <<'EOF'
import csv
lcsc = {"J2": ("TE 1473005-4 DDR2 SO-DIMM 200P socket", "SO-DIMM-SMD_200P-P0.60", "C428482"),
        "U1": ("TXS0108EPWR", "TSSOP-20_4.4x6.5mm_P0.65mm", "C17206"),
        "U2": ("TXS0108EPWR", "TSSOP-20_4.4x6.5mm_P0.65mm", "C17206"),
        "C1": ("100nF 16V X7R 0402", "C_0402_1005Metric", "C1525"),
        "C2": ("100nF 16V X7R 0402", "C_0402_1005Metric", "C1525"),
        "C3": ("100nF 16V X7R 0402", "C_0402_1005Metric", "C1525"),
        "C4": ("100nF 16V X7R 0402", "C_0402_1005Metric", "C1525")}
rows = {r["Ref"]: r for r in csv.DictReader(open("fab/pos.csv"))}
assert set(lcsc) <= set(rows), sorted(rows)
with open("fab/bom-jlc.csv", "w", newline="") as f:
    w = csv.writer(f, quoting=csv.QUOTE_MINIMAL)
    w.writerow(["Comment", "Designator", "Footprint", "LCSC"])
    groups = {}
    for ref, (c, fp, part) in lcsc.items():
        groups.setdefault((c, fp, part), []).append(ref)
    for (c, fp, part), refs in groups.items():
        w.writerow([c, ",".join(refs), fp, part])
with open("fab/cpl-jlc.csv", "w", newline="") as f:
    w = csv.writer(f)
    w.writerow(["Designator", "Mid X", "Mid Y", "Layer", "Rotation"])
    for ref in lcsc:
        r = rows[ref]
        w.writerow([ref, "%.2fmm" % float(r["PosX"]), "%.2fmm" % float(r["PosY"]),
                    r["Side"].capitalize(), "%g" % float(r["Rot"])])
print("fab/ written")
EOF
