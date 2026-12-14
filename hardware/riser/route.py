"""Autoroute riser.kicad_pcb with Freerouting, in place.

  KPY=~/Applications/KiCad.app/Contents/Frameworks/Python.framework/Versions/Current/bin/python3
  $KPY route.py /path/to/freerouting.jar
Needs Java 21+ (Homebrew openjdk). Uses 2 threads to keep the Mac responsive.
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
subprocess.check_call([JAVA, "-jar", sys.argv[1], "-de", DSN, "-do", SES, "-mp", "15", "-mt", "2"])
board = pcbnew.LoadBoard(PCB)
assert pcbnew.ImportSpecctraSES(board, SES)
board.Save(PCB)
print("routed", PCB)
