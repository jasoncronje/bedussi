"""Generate the Bedussi universal test riser (riser.kicad_pcb).

Run with KiCad's own Python:
  ~/Applications/KiCad.app/Contents/Frameworks/Python.framework/Versions/Current/bin/python3 generate.py

The riser plugs into the hub's green control board in place of the blue
compute module, and the module plugs into the socket on the riser. Each of
the 200 lines runs:

  J1 finger n -> hole "E n" -> solder jumper JPn (bridged) -> hole "M n" -> J2 pin n

so every line can be probed on either side, split by cutting JPn, measured
across E/M, rejoined with a 2.54 mm shunt or solder, or taken over by the
ESP32-S3 DevKit through the two TXS0108E level shifters. See README.md.

Nothing here depends on the slot's pinout (it is not known yet).

Coordinates: millimetres, origin at card-edge pin 1, x to the right, y down
(KiCad), the card edge at the bottom (y = +1.375), the board growing upward
(negative y). Every hole the user plugs into is on one 2.54 mm grid.
Python 3.9 (KiCad's).
"""
import math
import os
import pcbnew

HERE = os.path.dirname(os.path.abspath(__file__))
KFP = os.path.expanduser("~/Applications/KiCad.app/Contents/SharedSupport/footprints")
OURLIB = os.path.join(HERE, "lib", "riser.pretty")
OUT = os.path.join(HERE, "riser.kicad_pcb")

OX, OY = 60.0, 200.0           # where card-edge pin 1 sits on the KiCad sheet
mm = pcbnew.FromMM
G = 2.54


def P(x, y):
    return pcbnew.VECTOR2I(mm(OX + x), mm(OY + y))


# ---------------------------------------------------------------- geometry
# Card edge (JEDEC MO-224, DDR2 1.8 V key): x from -2.15 to 65.45.
LEFT, RIGHT = -2.15, 65.45
CENTRE = (LEFT + RIGHT) / 2              # 31.65
STEP_Y = -27.5                           # widen only above the green socket's latches

# Grid: every hole the user plugs into sits on gx(k), gy(j).
GX = CENTRE - 24 * G                     # column 0; the panel is centred on the card edge
Y0 = -45.1                               # y of panel row 0 (lowest)


def gx(k):
    return GX + k * G


def gy(j):                                # grid rows counted upward from Y0
    return Y0 - j * G


BL, BR = gx(0) - 2.2, gx(48) + 2.1       # wide part, 126.2 mm
TOP_Y = gy(54) - 2.0                     # 2 mm past the top level-shifter row

# Patch panel: 16 pair columns x 13 rows. Each pair column is three grid
# columns: a routing channel, the E hole, the M hole. Column 48 is the last
# channel. Channel c carries pair c's E lines (F.Cu / B.Cu, the fingers'
# layers) and pair c-1's M lines (In1 / In2), each as a staircase, so every
# hole is reached on its own layer without crossing anything (see route_panel).
ROWS = 13
ROW_PITCH = 2 * G
PAIRS = 16
LAT = 0.05                                # fan-out lattice (fanout.py)


def lat(v):
    return round(v / LAT) * LAT


LANES = [-1.35 + 0.45 * i for i in range(7)]   # 0.3 mm tracks, 0.15 mm apart
PANEL_W = 0.3
Y_EPORT = lat(Y0 + 2.6)                   # E lines end here; fan_out joins the fingers
Y_MPORT = lat(Y0 - (ROWS - 1) * ROW_PITCH - 5.0)   # M lines leave the panel here


def lane_x(c, i):
    """x of lane i (0-6) in channel c, on the fan-out lattice."""
    return lat(gx(3 * c) - 1.35) + 0.45 * i


def pair_x(p):
    return gx(3 * p + 1)                  # x of the E hole; M is one grid step right


# Socket J2 (TE 1473005-4): pins along its y, module towards its +x.
# board_x = fy + J2_X, board_y = -fx + SOCKET_D (rotation 90 degrees).
# The M strip (vias) and 13 mm of fan-out room between the panel and J2.
J2_X = 21.65
SOCKET_D = Y_MPORT - 25.0
MODULE_TIP = SOCKET_D - 26.5              # 30 mm module, seated about fx -3.8

# ESP32-S3-DevKitC-1 v1.1 (Espressif DXF/PDF 2022-04-29): 25.40 mm wide,
# two 1x22 rows 1.27 mm in from each long edge, so 22.86 mm apart.
# Fitted USB end up (towards the board's top edge), antenna towards J2.
ESP_PIN1_Y = gy(33)                       # bottom pin (DevKit pin 1)
ESP_L, ESP_R = gx(37), gx(46)             # DevKit J3 on the left, J1 on the right
ESP_BL, ESP_BR = gx(35), gx(48)           # breakout columns
DEVKIT_J1 = ["3V3", "3V3", "RST", "IO4", "IO5", "IO6", "IO7", "IO15", "IO16", "IO17",
             "IO18", "IO8", "IO3", "IO46", "IO9", "IO10", "IO11", "IO12", "IO13", "IO14",
             "5V", "GND"]
DEVKIT_J3 = ["GND", "TX", "RX", "IO1", "IO2", "IO42", "IO41", "IO40", "IO39", "IO38",
             "IO37", "IO36", "IO35", "IO0", "IO45", "IO48", "IO47", "IO21", "IO20", "IO19",
             "GND", "GND"]

# Level shifters past the module's tip: hole rows six grid steps apart.
LS_ROW_B, LS_ROW_T = gy(48), gy(54)
LS_K0 = (2, 15)                           # first grid column of LS1 / LS2
TXS0108E = {1: "A1", 2: "VCCA", 3: "A2", 4: "A3", 5: "A4", 6: "A5", 7: "A6", 8: "A7",
            9: "A8", 10: "OE", 11: "GND", 12: "B8", 13: "B7", 14: "B6", 15: "B5",
            16: "B4", 17: "B3", 18: "B2", 19: "VCCB", 20: "B1"}

HOLE_PAD, HOLE_DRILL = 1.7, 1.0

# Routing rules. generate.py routes all 200 lines itself (panel staircases,
# M strip, fanout.py for the fan-outs, at the widest of 0.3/0.25/0.2 mm
# that fits); Freerouting (route.py) only joins the level shifters, caps and
# GND bus at ROUTE_W; widen.py then takes every segment to 0.3 (or 0.25) mm
# wherever the clearance allows.
ROUTE_W, CLEAR, VIA = 0.15, 0.15, (0.5, 0.25)


def edge_x(n):
    """x of card-edge pin n (from the KiCad footprint)."""
    if n % 2:                             # odd, front
        i = (n - 1) // 2
        return i * 0.6 if i < 20 else 15.6 + (i - 20) * 0.6
    i = (n - 2) // 2                      # even, back
    return 0.3 + (i * 0.6 if i < 20 else 15.6 + (i - 20) * 0.6)


# ---------------------------------------------------------------- helpers
class Board:
    def __init__(self):
        self.b = pcbnew.BOARD()
        self.nets = {}

    def net(self, name):
        if name not in self.nets:
            n = pcbnew.NETINFO_ITEM(self.b, name)
            self.b.Add(n)
            self.nets[name] = n
        return self.nets[name]

    def line(self, a, b, layer=pcbnew.Edge_Cuts, width=0.05):
        s = pcbnew.PCB_SHAPE(self.b)
        s.SetShape(pcbnew.SHAPE_T_SEGMENT)
        s.SetStart(P(*a))
        s.SetEnd(P(*b))
        s.SetLayer(layer)
        s.SetWidth(mm(width))
        self.b.Add(s)

    def rect(self, x0, y0, x1, y1, layer=pcbnew.F_SilkS, width=0.15):
        for a, b in (((x0, y0), (x1, y0)), ((x1, y0), (x1, y1)),
                     ((x1, y1), (x0, y1)), ((x0, y1), (x0, y0))):
            self.line(a, b, layer, width)

    def text(self, s, x, y, size=1.0, layer=pcbnew.F_SilkS, bold=False, angle=0,
             width=None, thick=None):
        t = pcbnew.PCB_TEXT(self.b)
        t.SetText(s)
        t.SetPosition(P(x, y))
        t.SetLayer(layer)
        t.SetTextSize(pcbnew.VECTOR2I(mm(width or size), mm(size)))
        t.SetTextThickness(mm(thick or max(0.15, size * 0.15)))
        t.SetBold(bold)
        if angle:
            t.SetTextAngleDegrees(angle)
        if layer == pcbnew.B_SilkS:
            t.SetMirrored(True)
        self.b.Add(t)

    def track(self, a, b, net, layer=pcbnew.F_Cu, width=0.3):
        t = pcbnew.PCB_TRACK(self.b)
        t.SetStart(P(*a))
        t.SetEnd(P(*b))
        t.SetLayer(layer)
        t.SetWidth(mm(width))
        t.SetNet(self.net(net))
        t.SetLocked(True)                 # Freerouting keeps locked tracks as they are
        self.b.Add(t)

    def load(self, lib, name, ref, value, x, y, angle=0, show_ref=False):
        fp = pcbnew.FootprintLoad(lib, name)
        fp.SetReference(ref)
        fp.SetValue(value)
        fp.SetPosition(P(x, y))
        if angle:
            fp.SetOrientationDegrees(angle)
        fp.Reference().SetVisible(show_ref)
        fp.Value().SetVisible(False)
        self.b.Add(fp)
        return fp

    def hole(self, ref, net, x, y, square=False, size=HOLE_PAD, drill=HOLE_DRILL):
        """One plated through-hole on the grid, its own footprint."""
        fp = pcbnew.FOOTPRINT(self.b)
        fp.SetReference(ref)
        fp.SetValue(net)
        fp.Reference().SetVisible(False)
        fp.Value().SetVisible(False)
        fp.SetAttributes(pcbnew.FP_THROUGH_HOLE | pcbnew.FP_EXCLUDE_FROM_BOM
                         | pcbnew.FP_EXCLUDE_FROM_POS_FILES)
        pad = pcbnew.PAD(fp)
        pad.SetNumber("1")
        pad.SetAttribute(pcbnew.PAD_ATTRIB_PTH)
        pad.SetShape(pcbnew.PAD_SHAPE_RECT if square else pcbnew.PAD_SHAPE_CIRCLE)
        pad.SetSize(pcbnew.VECTOR2I(mm(size), mm(size)))
        pad.SetDrillSize(pcbnew.VECTOR2I(mm(drill), mm(drill)))
        pad.SetLayerSet(pcbnew.PAD.PTHMask())
        fp.Add(pad)
        fp.SetPosition(P(x, y))
        pad.SetPosition(P(x, y))
        pad.SetNet(self.net(net))
        self.b.Add(fp)
        return fp


def pad_xy(pad):
    p = pad.GetPosition()
    return pcbnew.ToMM(p.x) - OX, pcbnew.ToMM(p.y) - OY


def set_lcsc(fp, part):
    fp.SetField("LCSC", part)
    fp.GetField("LCSC").SetVisible(False)


def strip_silk(fp):
    for item in list(fp.GraphicalItems()):
        if item.GetLayer() in (pcbnew.F_SilkS, pcbnew.F_CrtYd, pcbnew.F_Fab):
            fp.Remove(item)


# ---------------------------------------------------------------- build
def main():
    B = Board()
    board = B.b
    board.SetCopperLayerCount(4)
    ds = board.GetDesignSettings()
    ds.SetBoardThickness(mm(1.0))
    nc = ds.m_NetSettings.GetDefaultNetclass()
    nc.SetTrackWidth(mm(ROUTE_W))
    nc.SetClearance(mm(CLEAR))
    nc.SetViaDiameter(mm(VIA[0]))
    nc.SetViaDrill(mm(VIA[1]))
    ds.m_TrackMinWidth = mm(0.15)
    ds.m_MinClearance = mm(0.15)
    ds.m_ViasMinSize = mm(0.5)
    ds.m_MinThroughDrill = mm(0.3)
    ds.m_CopperEdgeClearance = mm(0.25)

    # -- J1 card edge: finger n is net En (green-board side).
    edge = B.load(os.path.join(KFP, "Connector_PCBEdge.pretty"), "SODIMM-200_1.8V_Card_edge",
                  "J1", "SO-DIMM 200 DDR2 edge", 0, 0)
    for pad in edge.Pads():
        pad.SetNet(B.net("E%s" % pad.GetNumber()))

    # -- J2 socket: pin n is net Mn (module side).
    sock = B.load(OURLIB, "SO-DIMM-SMD_200P-P0.60_1473005-4", "J2",
                  "TE 1473005-4 (LCSC C428482)", J2_X, SOCKET_D, angle=90)
    for pad in sock.Pads():
        num = pad.GetNumber()
        if num.isdigit() and 1 <= int(num) <= 200:
            pad.SetNet(B.net("M%s" % num))
            if num in ("1", "2", "41", "200"):
                x, _ = pad_xy(pad)
                assert abs(x - (edge_x(int(num)) + J2_X - CENTRE)) < 0.01, (num, x)

    # -- Patch panel. Pin n sits in pair column (n-1)//13; pins read top-down
    # (row_of).
    # Each cell (bottom to top): E hole (square) + M hole (round), the pin
    # number, the jumper, a separator line.
    for p in range(PAIRS):
        xe = pair_x(p)
        xm = xe + G
        xc = xe + G / 2
        for r in range(ROWS):
            n = p * ROWS + (ROWS - 1 - r) + 1      # pins read top-down
            y = Y0 - r * ROW_PITCH
            sep = y - 3.97
            B.line((xc - 2.25, sep), (xc + 2.25, sep), pcbnew.F_SilkS, 0.1)
            if n > 200:                   # spare cells join the GND bus
                B.hole("GND%d" % (n - 200), "GND", xe, y)
                B.hole("GND%d" % (n - 192), "GND", xm, y)
                B.track((xe, y), (xm, y), "GND", width=0.5)
                if r > 0:                 # join the GND cells down the E column
                    B.track((xe, y + ROW_PITCH), (xe, y), "GND", layer=pcbnew.In1_Cu, width=0.5)
                B.text("GND", xc, y - 1.55, size=0.9, width=0.75)
                continue
            B.hole("E%d" % n, "E%d" % n, xe, y, square=True)
            B.hole("M%d" % n, "M%d" % n, xm, y)
            yj = y - 2.95
            jp = B.load(os.path.join(KFP, "Jumper.pretty"),
                        "SolderJumper-2_P1.3mm_Bridged_Pad1.0x1.5mm",
                        "JP%d" % n, "bridged", xc, yj)
            strip_silk(jp)
            for pad in jp.Pads():
                pad.SetNet(B.net(("E%d" if pad.GetNumber() == "1" else "M%d") % n))
            B.track((xc - 0.65, yj), (xe, y), "E%d" % n)
            B.track((xc + 0.65, yj), (xm, y), "M%d" % n)
            B.text(str(n), xc, y - 1.55, size=0.9, width=0.75)
        # E / M column heads under row 0 and over the top row
        for yy in (Y0 + 1.55, Y0 - (ROWS - 1) * ROW_PITCH - 4.9):
            B.text("E", xe, yy, size=0.8)
            B.text("M", xm, yy, size=0.8)

    # -- ESP32-S3-DevKitC-1 socket: two 1x22 female headers, each pin
    # broken out to the hole beside it (one grid column apart, labels between).
    for side, x, xb, names, ref in (("L", ESP_L, ESP_BL, DEVKIT_J3, "J3"),
                                    ("R", ESP_R, ESP_BR, DEVKIT_J1, "J4")):
        hdr = B.load(os.path.join(KFP, "Connector_PinSocket_2.54mm.pretty"),
                     "PinSocket_1x22_P2.54mm_Vertical", ref,
                     "DevKitC-1 %s" % ("J3" if side == "L" else "J1"), x, ESP_PIN1_Y,
                     angle=180)
        hdr.SetExcludedFromBOM(True)
        hdr.SetExcludedFromPosFiles(True)
        for pad in hdr.Pads():
            i = int(pad.GetNumber())
            name = names[i - 1]
            net = "GND" if name == "GND" else "ESP_" + name
            pad.SetNet(B.net(net))
            hx, hy = pad_xy(pad)
            assert abs(hy - (ESP_PIN1_Y - (i - 1) * G)) < 0.01, (ref, i, hy)
            B.hole("%s_%d" % (ref, i), net, xb, hy)
            B.track((xb, hy), (hx, hy), net, layer=pcbnew.B_Cu, width=0.5)
            B.text(name, (x + xb) / 2, hy, size=0.75, width=0.6, thick=0.13)
    ytop = ESP_PIN1_Y - 21 * G
    xm = (ESP_L + ESP_R) / 2
    B.text("ESP32-S3", xm, ytop + 5.0, size=1.5, bold=True)
    B.text("DevKitC-1", xm, ytop + 7.4, size=1.5, bold=True)
    B.text("USB end up", xm, ytop + 10.0, size=1.0)
    B.text("left row = its J3", xm, ytop + 14.0, size=0.8)
    B.text("right row = its J1", xm, ytop + 15.6, size=0.8)
    B.text("Holes beside each", xm, ESP_PIN1_Y - 16.0, size=0.8)
    B.text("row = that pin.", xm, ESP_PIN1_Y - 14.4, size=0.8)
    B.text("Not wired to any", xm, ESP_PIN1_Y - 11.6, size=0.8)
    B.text("slot line.", xm, ESP_PIN1_Y - 10.0, size=0.8)
    B.text("DevKit GND = GND bus", xm, ESP_PIN1_Y - 7.2, size=0.8)
    B.text("antenna end", xm, ESP_PIN1_Y - 3.0, size=1.0)

    # -- Level shifters U1, U2 (TXS0108E, TSSOP-20) with 100 nF on VCCA / VCCB.
    caps = []
    for i, k0 in enumerate(LS_K0):
        u = "U%d" % (i + 1)
        tag = "LS%d" % (i + 1)
        xs = [gx(k0 + j) for j in range(10)]
        xc = (xs[0] + xs[-1]) / 2
        yc = (LS_ROW_B + LS_ROW_T) / 2
        ic = B.load(os.path.join(KFP, "Package_SO.pretty"), "TSSOP-20_4.4x6.5mm_P0.65mm",
                    u, "TXS0108EPWR", xc, yc, angle=90)
        set_lcsc(ic, "C17206")
        strip_silk(ic)
        x1, y1 = pad_xy([p for p in ic.Pads() if p.GetNumber() == "1"][0])
        B.text("o", x1 + (-1.0 if x1 < xc else 1.0), y1, size=0.8)   # pin 1 mark
        pads = {int(p.GetNumber()): p for p in ic.Pads()}
        bottom = sorted([n for n, p in pads.items() if pad_xy(p)[1] > yc],
                        key=lambda n: pad_xy(pads[n])[0])
        top = sorted([n for n, p in pads.items() if pad_xy(p)[1] < yc],
                     key=lambda n: pad_xy(pads[n])[0])
        assert len(bottom) == len(top) == 10
        for row, yrow, ylab in ((bottom, LS_ROW_B, LS_ROW_B - 2.75),
                                (top, LS_ROW_T, LS_ROW_T + 2.75)):
            for x, n in zip(xs, row):
                fn = TXS0108E[n]
                net = "GND" if fn == "GND" else "%s_%s" % (tag, fn)
                pads[n].SetNet(B.net(net))
                B.hole("%s_%s" % (tag, fn), net, x, yrow, square=(fn == "GND"))
                B.text(fn, x, ylab, size=0.8, width=0.65, angle=90)
        # caps at the VCCA / VCCB end of the package
        vend = pad_xy(pads[2])[0]
        side = 1 if vend > xc else -1
        for j, (fn, dy) in enumerate((("VCCA", 1.0), ("VCCB", -1.0))):
            ref = "C%d" % (2 * i + j + 1)
            c = B.load(os.path.join(KFP, "Capacitor_SMD.pretty"), "C_0402_1005Metric",
                       ref, "100nF", xc + side * 5.0, yc + dy, angle=0)
            set_lcsc(c, "C1525")
            strip_silk(c)
            cp = {p.GetNumber(): p for p in c.Pads()}
            # pad nearest the IC takes VCC, the far one GND
            near, far = sorted(cp.values(), key=lambda p: abs(pad_xy(p)[0] - xc))
            near.SetNet(B.net("%s_%s" % (tag, fn)))
            far.SetNet(B.net("GND"))
            caps.append(c)
        B.text(u, xc - side * 4.3, yc, size=0.8, angle=90)
    B.text("TXS0108E: A = VCCA 1.65-3.6 V (<= VCCB), B = VCCB 2.3-5.5 V, OE to VCCA = on",
           (gx(2) + gx(24)) / 2, LS_ROW_B + 1.65, size=0.75)

    # -- GND bus: wire-loop posts (bend a wire through each pair) + M3 holes.
    for k, (x, y) in enumerate(((gx(28), LS_ROW_T + 2.0), (gx(31), LS_ROW_T + 2.0))):
        fp = B.load(os.path.join(KFP, "TestPoint.pretty"),
                    "TestPoint_Bridge_Pitch7.62mm_Drill1.3mm", "TPG%d" % (k + 1), "GND loop",
                    x, y, angle=-90)
        strip_silk(fp)
        fp.SetExcludedFromBOM(True)
        fp.SetExcludedFromPosFiles(True)
        for pad in fp.Pads():
            pad.SetNet(B.net("GND"))
    B.text("GND", gx(29.5), LS_ROW_T + 5.2, size=1.5, bold=True)
    B.text("BUS", gx(29.5), LS_ROW_T + 7.4, size=1.2)
    for k, (x, y) in enumerate(((BL + 3.0, TOP_Y + 3.5), (BR - 3.5, STEP_Y - 4.0))):
        mh = B.load(os.path.join(KFP, "MountingHole.pretty"), "MountingHole_3.2mm_M3",
                    "MH%d" % (k + 1), "M3", x, y)
        strip_silk(mh)

    route_panel(B)
    edge_keepouts(B)

    # -- Outline above the card edge's own (which stops at y = -24.025).
    pts = [(LEFT, -24.025), (LEFT, STEP_Y), (BL, STEP_Y), (BL, TOP_Y),
           (BR, TOP_Y), (BR, STEP_Y), (RIGHT, STEP_Y), (RIGHT, -24.025)]
    for a, b in zip(pts, pts[1:]):
        B.line(a, b)

    # -- Labels (the fan-out area under the panel has room for them).
    T = B.text
    T("BEDUSSI UNIVERSAL TEST RISER v0.2", CENTRE, -24.2, size=1.5, bold=True)
    T("THIS SIDE UP (same face as the module's components)", CENTRE, -21.9, size=1.0)
    T("Each line n:  finger -> E n (square) -> JPn -> M n (round) -> module pin n", CENTRE,
      -19.6, size=0.9)
    T("E = green-board side    M = module side    numbers = module pin", CENTRE, -17.6,
      size=0.9)
    T("Cut JPn (the trace between its pads) to split a line; rejoin with a", CENTRE,
      -15.2, size=0.9)
    T("2.54 mm shunt across E/M or a solder blob. Meter across E/M = current.", CENTRE,
      -13.4, size=0.9)
    T("GND bus (GND cells, loops, DevKit and level-shifter GND) is NOT tied", CENTRE,
      -11.0, size=0.9)
    T("to the slot: jumper it to the real ground once you know which pin it is.", CENTRE,
      -9.2, size=0.9)
    T("Watch BOOT0 / NRST / SENS_PWR / EEWP, never drive them", CENTRE, -6.8, size=0.9)
    T("TRIM ALL LEADS FLUSH UNDERNEATH", CENTRE, -4.4, size=1.0, bold=True)
    T("PIN 1", 0.3, -2.2, size=0.8)
    T("Module plugs in here; keep this area clear", J2_X, SOCKET_D + 7.2, size=0.9,
      layer=pcbnew.F_Fab)

    T("BEDUSSI TEST RISER v0.2   BOTTOM: faces the control board", CENTRE, -12.0,
      size=1.2, layer=pcbnew.B_SilkS, bold=True)
    T("TRIM ALL LEADS FLUSH, THEN TAPE THIS SIDE", CENTRE, -9.0, size=1.6,
      layer=pcbnew.B_SilkS, bold=True)
    T("TRIM ALL LEADS FLUSH, THEN TAPE THIS SIDE", J2_X, SOCKET_D - 6.0, size=1.5,
      layer=pcbnew.B_SilkS, bold=True)
    T("Nothing may stick out below: it sits a few mm over the green board", J2_X,
      SOCKET_D - 1.5, size=1.3, layer=pcbnew.B_SilkS)

    m_strip(B)
    j2_vias(B)
    fan_out(B)

    board.Save(OUT)
    write_rules()
    print("wrote", OUT, "nets", len(B.nets))


def row_of(n):
    """Panel cell of pin n: (pair column, row). Rows count upward from Y0 and
    pins read top-down, so within each layer ports sit in pin order."""
    p, k = divmod(n - 1, ROWS)
    return p, ROWS - 1 - k


def e_layer(n):                           # E lines stay on their finger's layer
    return pcbnew.F_Cu if n % 2 else pcbnew.B_Cu


def m_layer(n):                           # M lines on the inner layers
    return pcbnew.In1_Cu if n % 2 else pcbnew.In2_Cu


def route_panel(B):
    """Route every line through the panel, deterministically.

    Channel c (grid column 3c) lies between pair c-1 (its M holes on the
    channel's left) and pair c (its E holes on the right). Pair c's E lines
    come up the channel from Y_EPORT (odd pins on F.Cu, even on B.Cu, the
    layers of their gold fingers) and turn right into their hole at its own
    height; pair c-1's M lines (odd on In1, even on In2) leave their hole
    rightward, turn up and run to Y_MPORT. Within one layer the lowest-row E
    sits nearest the E holes and the highest-row M nearest the M holes, so
    no track crosses another on the same layer, and the ports end up in pin
    order left to right on every layer.
    """
    lines = {}                            # pair -> [(row, pin)]
    for n in range(1, 201):
        p, r = row_of(n)
        lines.setdefault(p, []).append((r, n))
    for c in range(PAIRS + 1):
        lane = [lane_x(c, i) for i in range(7)]
        if c < PAIRS:                     # E lines of pair c
            for layer in (pcbnew.F_Cu, pcbnew.B_Cu):
                es = sorted(rn for rn in lines.get(c, []) if e_layer(rn[1]) == layer)
                for j, (r, n) in enumerate(es):          # lowest row nearest the holes
                    x = lane[6 - j]
                    y = Y0 - r * ROW_PITCH
                    B.track((x, Y_EPORT), (x, y), "E%d" % n, layer, PANEL_W)
                    B.track((x, y), (pair_x(c), y), "E%d" % n, layer, PANEL_W)
        if c > 0:                         # M lines of pair c-1
            for layer in (pcbnew.In1_Cu, pcbnew.In2_Cu):
                ms = sorted((rn for rn in lines.get(c - 1, []) if m_layer(rn[1]) == layer),
                            reverse=True)
                for j, (r, n) in enumerate(ms):          # highest row nearest the holes
                    x = lane[j]
                    y = Y0 - r * ROW_PITCH
                    B.track((pair_x(c - 1) + G, y), (x, y), "M%d" % n, layer, PANEL_W)
                    B.track((x, y), (x, Y_MPORT), "M%d" % n, layer, PANEL_W)


# ------------------------------------------------------------ fan-outs
SLOT_P = 0.55                 # M strip: one slot per line, odd = via, even = track
FAN_STEP = 0.2                # outer lines of a fan turn this much earlier
M_STRIP = {}                  # net -> (x, y) where the band routing takes over
FAN_W = 0.3


def m_strip(B):
    """Just past the panel's top, spread each channel's M lines to slots
    0.55 mm apart in pin order and drop the odd ones (In1) to F.Cu through
    a via; the even ones (In2) pass between the vias. Both then fan in to J2
    (fan_out)."""
    lines = {}
    for n in range(1, 201):
        p, r = row_of(n)
        lines.setdefault(p, []).append((r, n))
    fans = []
    for c in range(1, PAIRS + 1):
        pins = sorted(n for _, n in lines[c - 1])
        K = len(pins)
        sbase = lat(gx(3 * c) - (K - 1) / 2 * SLOT_P)
        slot = {n: sbase + k * SLOT_P for k, n in enumerate(pins)}
        for layer in (pcbnew.In1_Cu, pcbnew.In2_Cu):
            ms = sorted((rn for rn in lines[c - 1] if m_layer(rn[1]) == layer), reverse=True)
            items = [(lane_x(c, j), slot[n], n) for j, (r, n) in enumerate(ms)]
            lg = sorted((it for it in items if it[1] < it[0] - 1e-9), key=lambda t: t[0])
            rg = sorted((it for it in items if it[1] > it[0] + 1e-9), key=lambda t: -t[0])
            st = [it for it in items if abs(it[1] - it[0]) <= 1e-9]
            for grp in (lg, rg, st):
                for rank, (lx, sx, n) in enumerate(grp):
                    fans.append((layer, lx, sx, n, 0.3 + FAN_STEP * rank))
    top = max(t + abs(sx - lx) for _, lx, sx, _, t in fans) + 0.4
    y_top = math.floor((Y_MPORT - top) / LAT + 1e-9) * LAT
    for layer, lx, sx, n, t in fans:
        net = "M%d" % n
        y1 = lat(Y_MPORT - t)
        y2 = lat(y1 - abs(sx - lx))
        pts = [(lx, Y_MPORT), (lx, y1), (sx, y2), (sx, y_top)]
        for a, b in zip(pts, pts[1:]):
            if abs(a[0] - b[0]) + abs(a[1] - b[1]) > 1e-6:
                B.track(a, b, net, layer, FAN_W)
        if layer == pcbnew.In1_Cu:
            add_via(B, sx, y_top, net)
        M_STRIP[net] = (sx, y_top)
    print("M strip: %.2f mm, vias at y %.2f" % (Y_MPORT - y_top, y_top))


def add_via(B, x, y, net):
    v = pcbnew.PCB_VIA(B.b)
    v.SetPosition(P(x, y))
    v.SetWidth(mm(VIA[0]))
    v.SetDrill(mm(VIA[1]))
    v.SetNet(B.net(net))
    v.SetLocked(True)
    B.b.Add(v)


J2_EVEN_VIA = {}              # net -> via centre between J2's rows


def j2_vias(B):
    """Even pins (J2's far row) are reached from between the rows: a via
    for each, two staggered rows, a short F.Cu stub up into the pad."""
    sock = B.b.FindFootprintByReference("J2")
    for pad in sock.Pads():
        num = pad.GetNumber()
        if not (num.isdigit() and int(num) % 2 == 0):
            continue
        n = int(num)
        x, y = pad_xy(pad)
        bot = pcbnew.ToMM(pad.GetBoundingBox().GetBottom()) - OY
        ya = lat(bot + 0.45)
        yv = ya if (n // 2) % 2 else lat(ya + 0.9)
        x = lat(x)
        add_via(B, x, yv, "M%d" % n)
        B.track((x, y), (x, yv), "M%d" % n, pcbnew.F_Cu, FAN_W)
        J2_EVEN_VIA["M%d" % n] = (lat(x), yv)


def board_obstacles(board, layer, nets):
    """Copper, holes, edges and keepouts on `layer` as fanout capsules.
    Items of `nets` come back per net (their own line may touch them)."""
    import fanout
    static, own = [], {}

    def put(net, o):
        (own.setdefault(net, []) if net in nets else static).append(o)

    def mmx(v):
        return pcbnew.ToMM(v) - OX

    def mmy(v):
        return pcbnew.ToMM(v) - OY

    def rect_caps(bb, net, clr):
        x0, x1, y0, y1 = mmx(bb.GetLeft()), mmx(bb.GetRight()), mmy(bb.GetTop()), mmy(bb.GetBottom())
        if x1 - x0 < y1 - y0:
            r = (x1 - x0) / 2
            put(net, fanout.Obstacle((x0 + x1) / 2, y0, (x0 + x1) / 2, y1, r, clr))
        else:
            r = (y1 - y0) / 2
            put(net, fanout.Obstacle(x0, (y0 + y1) / 2, x1, (y0 + y1) / 2, r, clr))

    for fp in board.GetFootprints():
        for pad in fp.Pads():
            net = pad.GetNetname()
            if pad.GetAttribute() == pcbnew.PAD_ATTRIB_NPTH:
                x, y = pad_xy(pad)
                d = pcbnew.ToMM(pad.GetDrillSize().x)
                put(net, fanout.Obstacle(x, y, x, y, d / 2, 0.25))
                continue
            if not pad.IsOnLayer(layer):
                continue
            if pad.GetShape() == pcbnew.PAD_SHAPE_CIRCLE:
                x, y = pad_xy(pad)
                put(net, fanout.Obstacle(x, y, x, y, pcbnew.ToMM(pad.GetSize().x) / 2, CLEAR))
            else:
                rect_caps(pad.GetBoundingBox(), net, CLEAR)
        for g in fp.GraphicalItems():
            if g.GetLayer() == pcbnew.Edge_Cuts:
                edge_caps(g, put)
    for t in board.GetTracks():
        net = t.GetNetname()
        if t.Type() == pcbnew.PCB_VIA_T:
            x, y = mmx(t.GetPosition().x), mmy(t.GetPosition().y)
            put(net, fanout.Obstacle(x, y, x, y, VIA[0] / 2, CLEAR))
        elif t.GetLayer() == layer:
            put(net, fanout.Obstacle(mmx(t.GetStart().x), mmy(t.GetStart().y),
                                     mmx(t.GetEnd().x), mmy(t.GetEnd().y),
                                     pcbnew.ToMM(t.GetWidth()) / 2, CLEAR))
    for d in board.GetDrawings():
        if d.GetLayer() == pcbnew.Edge_Cuts:
            edge_caps(d, put)
    for z in board.Zones():
        if z.GetIsRuleArea() and z.IsOnLayer(layer):
            rect_caps(z.GetBoundingBox(), "", 0.0)
    return static, own


def edge_caps(g, put):
    import fanout
    s, e = g.GetStart(), g.GetEnd()
    pts = [(pcbnew.ToMM(s.x) - OX, pcbnew.ToMM(s.y) - OY)]
    end = (pcbnew.ToMM(e.x) - OX, pcbnew.ToMM(e.y) - OY)
    pad = 0.0
    if g.GetShape() == pcbnew.SHAPE_T_ARC:
        # sample the arc through start, mid, end (24 chords, sagitta < 0.01 mm)
        m = g.GetArcMid()
        (ax, ay), (bx, by), (cx_, cy_) = pts[0], (pcbnew.ToMM(m.x) - OX, pcbnew.ToMM(m.y) - OY), end
        d = 2 * (ax * (by - cy_) + bx * (cy_ - ay) + cx_ * (ay - by))
        ux = ((ax * ax + ay * ay) * (by - cy_) + (bx * bx + by * by) * (cy_ - ay)
              + (cx_ * cx_ + cy_ * cy_) * (ay - by)) / d
        uy = ((ax * ax + ay * ay) * (cx_ - bx) + (bx * bx + by * by) * (ax - cx_)
              + (cx_ * cx_ + cy_ * cy_) * (bx - ax)) / d
        r = math.hypot(ax - ux, ay - uy)
        a0 = math.atan2(ay - uy, ax - ux)
        am = math.atan2(by - uy, bx - ux)
        a1 = math.atan2(cy_ - uy, cx_ - ux)
        # sweep from a0 to a1 through am
        def norm(a):
            return a % (2 * math.pi)
        sweep = norm(a1 - a0)
        if norm(am - a0) > sweep:
            sweep -= 2 * math.pi
        for k in range(1, 24):
            t = a0 + sweep * k / 24
            pts.append((ux + r * math.cos(t), uy + r * math.sin(t)))
        pad = 0.01
    pts.append(end)
    for a, b in zip(pts, pts[1:]):
        put("", fanout.Obstacle(a[0], a[1], b[0], b[1], pad, 0.25))


def fan_out(B, only=None, widths=(0.3, 0.25, 0.2, 0.15)):
    """Route the four fan-outs (fanout.py), widest track that fits."""
    import time
    import fanout
    board = B.b
    tasks = fan_tasks(board)
    for name, layer, lines, region, bdir in tasks:
        if only and name not in only:
            continue
        nets = {L["net"] for L in lines}
        static, own = board_obstacles(board, layer, nets)
        for L in lines:
            L["stubs"] = own.get(L["net"], [])
        for w in widths:
            t0 = time.time()
            try:
                res = fanout.route_river(lines, static, region, w, CLEAR, bdir)
            except RuntimeError as e:
                print("%s at %.2f mm: %s (%.0f s) %s" % (name, w, e, time.time() - t0,
                                                         fanout.LAST_FAIL), flush=True)
                continue
            print("%s routed at %.2f mm in %.0f s" % (name, w, time.time() - t0), flush=True)
            for net, pts in res.items():
                for a, b in zip(pts, pts[1:]):
                    if abs(a[0] - b[0]) + abs(a[1] - b[1]) > 1e-6:
                        B.track(a, b, net, layer, w)
            break
        else:
            raise SystemExit("fan-out %s failed" % name)


def fan_tasks(board):
    tasks = []
    # E: fingers -> E ports, odd on F.Cu, even on B.Cu
    for layer in (pcbnew.F_Cu, pcbnew.B_Cu):
        lines = []
        for n in range(1 if layer == pcbnew.F_Cu else 2, 201, 2):
            p, r = row_of(n)
            es = sorted((row_of(k)[1], k) for k in range(1, 201)
                        if row_of(k)[0] == p and e_layer(k) == layer)
            j = [k for _, k in es].index(n)
            lines.append(dict(net="E%d" % n, chan=p, px=lane_x(p, 6 - j), xf=edge_x(n)))
        # Each line lands on its port with a short vertical leg. Lines that
        # arrive from the right pass under their right-hand neighbours' legs,
        # so those legs are 0.2 mm shorter (and the mirror image on the right).
        for L in lines:
            left = L["px"] < L["xf"]
            mates = [M for M in lines if M["chan"] == L["chan"] and (M["px"] < M["xf"]) == left]
            rank = sum(1 for M in mates if (M["px"] > L["px"] if left else M["px"] < L["px"]))
            leg = 0.3 + 0.2 * rank
            L.update(start=(L["xf"], -1.5), goal=(L["px"], lat(Y_EPORT + leg)),
                     pre=[(L["xf"], -0.6)], post=[(L["px"], Y_EPORT)])
        region = (BL, Y_EPORT, BR, -1.5, [(BL, Y_EPORT, BR, -1.5)])
        tasks.append(("E " + board.GetLayerName(layer), layer, lines, region, +1))
    # M odd: J2 near row (F.Cu, from below) -> strip vias
    sock = board.FindFootprintByReference("J2")
    odd = {}
    for pad in sock.Pads():
        num = pad.GetNumber()
        if num.isdigit() and int(num) % 2 == 1:
            odd[int(num)] = (pad_xy(pad)[0], pcbnew.ToMM(pad.GetBoundingBox().GetBottom()) - OY,
                             pad_xy(pad)[1])
    y_odd = lat(max(v[1] for v in odd.values()))
    lines = []
    for n in range(1, 201, 2):
        x, yb, yc = odd[n]
        lines.append(dict(net="M%d" % n, start=(lat(x), y_odd), goal=M_STRIP["M%d" % n],
                          pre=[(x, yc)], post=[]))
    esp_bottom = ESP_PIN1_Y + HOLE_PAD / 2 + CLEAR + 0.15
    region = (BL, esp_bottom - 0.2, BR, Y_MPORT,
              [(BL, y_odd, BR, Y_MPORT), (lat(J2_X + 33.0), lat(esp_bottom + LAT), BR, Y_MPORT)])
    tasks.append(("M F.Cu", pcbnew.F_Cu, lines, region, -1))
    # M even: between J2's rows (In2) -> strip
    lines = []
    for n in range(2, 201, 2):
        net = "M%d" % n
        lines.append(dict(net=net, start=J2_EVEN_VIA[net], goal=M_STRIP[net], pre=[], post=[]))
    y_ev = min(v[1] for v in J2_EVEN_VIA.values())
    region = (BL, y_ev - 0.2, BR, Y_MPORT, [(BL, y_ev, BR, Y_MPORT)])
    tasks.append(("M In2", pcbnew.In2_Cu, lines, region, -1))

    return tasks


def edge_keepouts(B):
    """Thin no-track/no-via strips inside the outline, so the autorouter
    keeps the 0.25 mm copper-to-edge clearance (it only knows its own 0.15)."""
    w = 0.45
    strips = [
        (LEFT, STEP_Y, LEFT + 1.3, -2.0), (RIGHT - 1.3, STEP_Y, RIGHT, -2.0),   # notches
        (BL, TOP_Y, BL + w, STEP_Y), (BR - w, TOP_Y, BR, STEP_Y),
        (BL, TOP_Y, BR, TOP_Y + w),
        (BL, STEP_Y - w, LEFT, STEP_Y), (RIGHT, STEP_Y - w, BR, STEP_Y),
    ]
    for x0, y0, x1, y1 in strips:
        z = pcbnew.ZONE(B.b)
        z.SetIsRuleArea(True)
        z.SetDoNotAllowTracks(True)
        z.SetDoNotAllowVias(True)
        z.SetDoNotAllowZoneFills(True)
        z.SetDoNotAllowPads(False)
        z.SetDoNotAllowFootprints(False)
        ls = pcbnew.LSET()
        for L in (pcbnew.F_Cu, pcbnew.In1_Cu, pcbnew.In2_Cu, pcbnew.B_Cu):
            ls.AddLayer(L)
        z.SetLayerSet(ls)
        o = z.Outline()
        o.NewOutline()
        for x, y in ((x0, y0), (x1, y0), (x1, y1), (x0, y1)):
            o.Append(mm(OX + x), mm(OY + y))
        B.b.Add(z)


def write_rules():
    """KiCad 10 keeps net classes in the project file: set them there."""
    import json
    pro = OUT.replace(".kicad_pcb", ".kicad_pro")
    p = json.load(open(pro))
    for c in p["net_settings"]["classes"]:
        if c["name"] == "Default":
            c.update(track_width=ROUTE_W, clearance=CLEAR, via_diameter=VIA[0],
                     via_drill=VIA[1])
    r = p["board"]["design_settings"]["rules"]
    r.update(min_clearance=CLEAR, min_track_width=ROUTE_W, min_via_diameter=VIA[0],
             min_through_hole_diameter=VIA[1], min_copper_edge_clearance=0.25,
             min_hole_to_hole=0.25, min_hole_clearance=0.25, min_text_height=0.7)
    json.dump(p, open(pro, "w"), indent=2)


if __name__ == "__main__":
    main()
