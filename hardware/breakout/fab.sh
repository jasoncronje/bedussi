#!/bin/sh
# Gerbers + Excellon drills for the breakout, zipped into fab/. No parts, so
# no BOM / CPL. NOT YET ORDERED: see README.md before quoting.
set -eu
cd "$(dirname "$0")"
KC=${KICAD_CLI:-"$HOME/Applications/KiCad.app/Contents/MacOS/kicad-cli"}

rm -rf fab
mkdir -p fab/gerbers
"$KC" pcb export gerbers --layers F.Cu,B.Cu,F.Silkscreen,B.Silkscreen,F.Mask,B.Mask,Edge.Cuts \
  --subtract-soldermask --use-drill-file-origin -o fab/gerbers breakout.kicad_pcb
"$KC" pcb export drill --format excellon --excellon-separate-th --excellon-units mm \
  --generate-map --map-format gerberx2 -o fab/gerbers/ breakout.kicad_pcb
(cd fab/gerbers && zip -q ../breakout-v1-gerbers-NOT-YET-ORDERED.zip *)
cat > fab/NOT-YET-ORDERED.txt <<'TXT'
Bedussi breakout v1 fab files. NOT YET ORDERED.

Order settings when the time comes: 2 layers, 1.0 mm thick, gold fingers
with a 45-degree bevel on the card edge, ENIG, no assembly (bare board).
Read README.md ("Not checked yet") first.
TXT
echo "fab/ written"
