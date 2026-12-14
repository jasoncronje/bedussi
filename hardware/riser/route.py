"""Autoroute what generate.py leaves open, with Freerouting, in place.

generate.py already routes all 200 slot lines (locked tracks, which
Freerouting keeps as they are); this only joins the level shifters, their
caps, the GND bus and the DevKit 3V3 (two passes, seconds).

  KPY=~/Applications/KiCad.app/Contents/Frameworks/Python.framework/Versions/Current/bin/python3
  $KPY route.py /path/to/freerouting.jar [extra Freerouting flags]
Needs Java 21+ (Homebrew openjdk). Runs niced on 2 threads to keep the Mac
responsive (the routing pass itself is single-threaded). Tracks, vias and
clearances come from the board's default net class (set in generate.py).
Then run widen.py.
"""
import os, subprocess, sys
import pcbnew

HERE = os.path.dirname(os.path.abspath(__file__))
PCB = os.path.join(HERE, "riser.kicad_pcb")
DSN = os.path.join(HERE, "build", "riser.dsn")
SES = os.path.join(HERE, "build", "riser.ses")
JAVA = "/opt/homebrew/opt/openjdk/bin/java"

os.makedirs(os.path.dirname(DSN), exist_ok=True)
board = pcbnew.LoadBoard(PCB)
assert pcbnew.ExportSpecctraDSN(board, DSN)
subprocess.check_call(["nice", "-n", "10", JAVA, "-Xmx6g", "-jar", sys.argv[1],
                       "-de", DSN, "-do", SES, "-mp", os.environ.get("ROUTE_PASSES", "30"), "-mt", "2"] + sys.argv[2:])
board = pcbnew.LoadBoard(PCB)
assert pcbnew.ImportSpecctraSES(board, SES)
board.Save(PCB)
print("routed", PCB)
