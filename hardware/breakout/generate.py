"""Generate the Bedussi breakout v1 (breakout.kicad_pcb).

Run with KiCad's own Python:
  ~/Applications/KiCad.app/Contents/Frameworks/Python.framework/Versions/Current/bin/python3 generate.py

A bare 2-layer board that plugs into the hub's SO-DIMM socket (J100 on the
green board) in place of the blue compute module and brings each of the 200
gold fingers out to its own 2.54 mm through-hole, labelled with our
section-pad name (see README.md and docs/notes/hub-module-pinout.md). No parts.

Coordinates: millimetres, origin at card-edge pin 1, x to the right, y down
(KiCad), the card edge at the bottom (y = +1.375), the board growing upward
(negative y). Python 3.9 (KiCad's).

Layout, left to right, above the fan-out:

  ch0 | B0 F0 | ch1 | B1 F1 | ch2 | B2 F2 | ch3 | B3 F3 | ch4 | B4 F4 | ch5

B k and F k are hole columns (20 holes each, 2.54 mm pitch, 2.54 mm apart),
ch k a routing channel of 20 lanes per layer. Face A lines (odd pins) stay on
F.Cu, the layer of their fingers, and reach F column k from the channel on its
right; Face B lines (even pins) stay on B.Cu and reach B column k from the
channel on its left. In every channel each layer's lanes end in a staircase
(the lane nearest the holes serves the lowest row), so nothing crosses, and
every layer keeps its finger order from the card edge to the holes. That order
puts pad 1 of every column at the bottom, next to the card edge.

  F0 = section 1 pads 1-20,   F1..F4 = section 2 pads 1-20 .. 61-80
  B0 = section 4 pads 1-20,   B1..B4 = section 3 pads 61-80 .. 1-20
"""
import math
import os
import sys

import pcbnew

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "riser"))   # fanout.py (river router)
import fanout  # noqa: E402

KFP = os.path.expanduser("~/Applications/KiCad.app/Contents/SharedSupport/footprints")
OUT = os.path.join(HERE, "breakout.kicad_pcb")
RISER_PRO = os.path.join(HERE, "..", "riser", "riser.kicad_pro")

OX, OY = 60.0, 200.0            # where card-edge pin 1 sits on the KiCad sheet
mm = pcbnew.FromMM
G = 2.54
LAT = fanout.LAT                # 0.05 mm routing lattice


def P(x, y):
    return pcbnew.VECTOR2I(mm(OX + x), mm(OY + y))


def lat(v):
    return round(v / LAT) * LAT


# ---------------------------------------------------------------- geometry
LEFT, RIGHT = -2.15, 65.45      # card edge (JEDEC MO-224 DDR2, 67.6 mm), kept all the way up
CENTRE = (LEFT + RIGHT) / 2

NL = 20                         # lanes per layer per channel = holes per column
LP = 0.35                       # lane pitch: 0.2 mm track + 0.15 mm gap
LANE_W = 0.2
HL = 1.2                        # hole centre to nearest lane centre (0.85 pad + 0.15 + 0.1, + 0.1 for label room)
HOLE_PAD, HOLE_DRILL = 1.7, 1.0
CLEAR = 0.15

LANE0 = [lat(LEFT + 1.45)]      # x of lane 0 of each channel (centres the field)
BX, FX = [], []                 # x of hole columns B k, F k
for _k in range(5):
    BX.append(LANE0[_k] + (NL - 1) * LP + HL)
    FX.append(BX[_k] + G)
    LANE0.append(math.ceil((FX[_k] + HL) / LAT - 1e-9) * LAT)
assert LANE0[5] + (NL - 1) * LP + 0.1 + 1.0 < RIGHT, LANE0


def lane_x(k, i):
    return lat(LANE0[k] + i * LP)


Y0 = -31.0                      # row 0 (pad 1 of every column); clear of the latches
Y_PORT = lat(Y0 + 2.6)          # lanes start here; the fan-out joins them


def row_y(r):
    return Y0 - r * G


TOP_ROW = row_y(NL - 1)
GND_ROW_Y = TOP_ROW - 7.0       # spare GND holes
TOP_Y = GND_ROW_Y - 5.5         # far edge of the board
MH_Y = GND_ROW_Y - 0.6          # M3 holes

# Measured ground (continuity, 2026-12-15), by section: pads.
GND = {1: {4, 7, 10, 14, 19},
       2: {4, 14, 25, 28, 31, 50, 55, 60, 65, 70, 73, 78},
       3: {12, 15, 22, 29, 38, 42, 45, 62, 63, 68},
       4: {7, 14, 17, 20}}


def jedec(sec, pad):
    return {1: 2 * pad - 1, 2: 2 * pad + 39, 3: 202 - 2 * pad, 4: 42 - 2 * pad}[sec]


def edge_x(n):
    """x of card-edge pin n (from the KiCad footprint)."""
    if n % 2:
        i = (n - 1) // 2
        return i * 0.6 if i < 20 else 15.6 + (i - 20) * 0.6
    i = (n - 2) // 2
    return 0.3 + (i * 0.6 if i < 20 else 15.6 + (i - 20) * 0.6)


def build_lines():
    """Every finger: section, pad, pin, layer, channel, lane, hole x, row."""
    lines = []
    for k in range(1, 6):                       # F.Cu, F column k-1, holes left of the lanes
        c = k - 1
        for i in range(NL):
            sec, pad = (1, i + 1) if c == 0 else (2, 20 * (c - 1) + i + 1)
            lines.append(dict(sec=sec, pad=pad, layer=pcbnew.F_Cu, chan=k, lane=i,
                              hx=FX[c], row=i))
    for k in range(5):                          # B.Cu, B column k, holes right of the lanes
        for j in range(NL):
            row = NL - 1 - j
            sec, pad = (4, row + 1) if k == 0 else (3, 80 - 20 * k + row + 1)
            lines.append(dict(sec=sec, pad=pad, layer=pcbnew.B_Cu, chan=k, lane=j,
                              hx=BX[k], row=row))
    for L in lines:
        L["pin"] = jedec(L["sec"], L["pad"])
        L["gnd"] = L["pad"] in GND[L["sec"]]
        L["name"] = "%d-%d" % (L["sec"], L["pad"])
        L["net"] = "S%d-%d_P%d" % (L["sec"], L["pad"], L["pin"])
        L["px"] = lane_x(L["chan"], L["lane"])
        L["hy"] = row_y(L["row"])
    pins = sorted(L["pin"] for L in lines)
    assert pins == list(range(1, 201)), "pin map broken"
    for layer, parity in ((pcbnew.F_Cu, 1), (pcbnew.B_Cu, 0)):
        ls = sorted((L for L in lines if L["layer"] == layer), key=lambda L: L["pin"])
        assert all(L["pin"] % 2 == parity for L in ls)
        xs = [L["px"] for L in ls]
        assert xs == sorted(xs) and len(set(xs)) == len(xs), "river order broken"
    assert sum(L["gnd"] for L in lines) == 31
    return lines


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
        return s

    def text(self, s, x, y, size=1.0, layer=pcbnew.F_SilkS, bold=False, angle=0,
             width=None, thick=None, knockout=False, justify=0):
        t = pcbnew.PCB_TEXT(self.b)
        t.SetText(s)
        t.SetPosition(P(x, y))
        t.SetLayer(layer)
        t.SetTextSize(pcbnew.VECTOR2I(mm(width or size), mm(size)))
        t.SetTextThickness(mm(thick or max(0.15, size * 0.15)))
        t.SetBold(bold)
        if justify:
            t.SetHorizJustify(pcbnew.GR_TEXT_H_ALIGN_LEFT if justify < 0
                              else pcbnew.GR_TEXT_H_ALIGN_RIGHT)
        if angle:
            t.SetTextAngleDegrees(angle)
        if layer in (pcbnew.B_SilkS, pcbnew.B_Cu):
            t.SetMirrored(True)
        if knockout:
            t.SetIsKnockout(True)
        self.b.Add(t)
        return t

    def track(self, a, b, net, layer=pcbnew.F_Cu, width=LANE_W):
        t = pcbnew.PCB_TRACK(self.b)
        t.SetStart(P(*a))
        t.SetEnd(P(*b))
        t.SetLayer(layer)
        t.SetWidth(mm(width))
        t.SetNet(self.net(net))
        t.SetLocked(True)
        self.b.Add(t)

    def load(self, lib, name, ref, value, x, y, angle=0):
        fp = pcbnew.FootprintLoad(lib, name)
        fp.SetReference(ref)
        fp.SetValue(value)
        fp.SetPosition(P(x, y))
        if angle:
            fp.SetOrientationDegrees(angle)
        fp.Reference().SetVisible(False)
        fp.Value().SetVisible(False)
        self.b.Add(fp)
        return fp

    def hole(self, ref, net, x, y, square=False):
        """One plated through-hole, its own footprint."""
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
        pad.SetSize(pcbnew.VECTOR2I(mm(HOLE_PAD), mm(HOLE_PAD)))
        pad.SetDrillSize(pcbnew.VECTOR2I(mm(HOLE_DRILL), mm(HOLE_DRILL)))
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


# ---------------------------------------------------------------- build
def main():
    lines = build_lines()
    B = Board()
    board = B.b
    board.SetCopperLayerCount(2)
    ds = board.GetDesignSettings()
    ds.SetBoardThickness(mm(1.0))
    nc = ds.m_NetSettings.GetDefaultNetclass()
    nc.SetTrackWidth(mm(LANE_W))
    nc.SetClearance(mm(CLEAR))
    ds.m_TrackMinWidth = mm(0.2)
    ds.m_MinClearance = mm(CLEAR)
    ds.m_CopperEdgeClearance = mm(0.25)

    # -- J1 card edge (stock KiCad footprint, as on the riser).
    edge = B.load(os.path.join(KFP, "Connector_PCBEdge.pretty"), "SODIMM-200_1.8V_Card_edge",
                  "J1", "SO-DIMM 200 DDR2 edge", 0, 0)
    by_pin = {L["pin"]: L for L in lines}
    for pad in edge.Pads():
        num = pad.GetNumber()
        if num.isdigit() and 1 <= int(num) <= 200:
            pad.SetNet(B.net(by_pin[int(num)]["net"]))
            x, _ = pad_xy(pad)
            assert abs(x - edge_x(int(num))) < 1e-3, num

    # -- Holes, labels and the lane staircases.
    for L in lines:
        hx, hy, x = L["hx"], L["hy"], L["px"]
        B.hole("H" + L["name"], L["net"], hx, hy, square=L["gnd"])
        B.track((x, Y_PORT), (x, hy), L["net"], L["layer"])
        B.track((x, hy), (hx, hy), L["net"], L["layer"])
        side = 1 if L["layer"] == pcbnew.F_Cu else -1     # F labels right of F holes
        lx = hx + side * 2.85
        B.text(L["name"], lx, hy, size=1.0, width=0.72, thick=0.15, knockout=L["gnd"])
        B.text(str(L["pin"]), lx, hy, size=1.0, width=0.72, thick=0.15,
               layer=pcbnew.B_SilkS, knockout=L["gnd"])

    # Column heads above the top row, and pad-1 marks under row 0.
    yh = TOP_ROW - 2.3
    for k in range(5):
        bsec = "S4" if k == 0 else "S3"
        fsec = "S1" if k == 0 else "S2"
        B.text(bsec, BX[k], yh, size=1.1, bold=True)
        B.text(fsec, FX[k], yh, size=1.1, bold=True)
        B.text("B", BX[k], Y0 + 1.75, size=0.9)
        B.text("A", FX[k], Y0 + 1.75, size=0.9)
        B.text(bsec, BX[k], yh, size=1.1, bold=True, layer=pcbnew.B_SilkS)
        B.text(fsec, FX[k], yh, size=1.1, bold=True, layer=pcbnew.B_SilkS)

    # -- Spare GND holes (meter / ESP32 ground clips) and M3 holes.
    ngnd = 6
    for i in range(ngnd):
        x = CENTRE + (i - (ngnd - 1) / 2) * G
        B.hole("GND%d" % (i + 1), "GND", x, GND_ROW_Y, square=True)
    B.text("GND", CENTRE, GND_ROW_Y + 1.9, size=1.1, bold=True, knockout=True)
    B.text("GND", CENTRE, GND_ROW_Y + 1.9, size=1.1, bold=True, knockout=True,
           layer=pcbnew.B_SilkS)
    for k, x in enumerate((LEFT + 4.5, RIGHT - 4.5)):
        B.load(os.path.join(KFP, "MountingHole.pretty"), "MountingHole_3.2mm_M3",
               "MH%d" % (k + 1), "M3", x, MH_Y)

    # -- Outline above the card edge's own (which stops at y = -24.025).
    pts = [(LEFT, -24.025), (LEFT, TOP_Y), (RIGHT, TOP_Y), (RIGHT, -24.025)]
    for a, b in zip(pts, pts[1:]):
        B.line(a, b)

    # -- Texts.
    T = B.text
    T("BEDUSSI BREAKOUT v1", CENTRE, TOP_Y + 2.0, size=1.5, bold=True)
    T("Labels: section-pad.  S1, S2 = face A (this side).  S3, S4 = face B.", CENTRE,
      Y0 + 4.2, size=0.9)
    T("Pad 1 of each column at the bottom.  Boxed / square = GND.", CENTRE,
      Y0 + 5.9, size=0.9)
    T("THIS SIDE UP", CENTRE, -9.0, size=1.6, bold=True)
    T("(face A, same side as the module's components)", CENTRE, -6.6, size=1.0)
    T("BEDUSSI BREAKOUT v1   BOTTOM", CENTRE, TOP_Y + 2.0, size=1.5, bold=True,
      layer=pcbnew.B_SilkS)
    T("Numbers: JEDEC pin (if face A is the odd side).", CENTRE, Y0 + 4.2, size=0.9,
      layer=pcbnew.B_SilkS)
    T("Boxed / square = GND (measured 2026-12-15).", CENTRE, Y0 + 5.9, size=0.9,
      layer=pcbnew.B_SilkS)
    T("FACES THE GREEN BOARD", CENTRE, -9.0, size=1.6, bold=True, layer=pcbnew.B_SilkS)
    T("Trim header leads flush on this side", CENTRE, -6.6, size=1.0, layer=pcbnew.B_SilkS)

    # -- Fan-out: fingers to the lanes, one river per layer.
    fan_out(B, board, lines)

    # -- Measured ground: those lines become net GND; a GND pour on both layers
    # ties them together with the spare GND holes.
    gnd = B.net("GND")
    gnets = {L["net"] for L in lines if L["gnd"]}
    for t in board.GetTracks():
        if t.GetNetname() in gnets:
            t.SetNet(gnd)
    for fp in board.GetFootprints():
        for pad in fp.Pads():
            if pad.GetNetname() in gnets:
                pad.SetNet(gnd)
    for name in gnets:
        board.Remove(B.nets.pop(name))
    ground_pour(B, gnd)

    board.Save(OUT)
    write_rules()
    print("wrote", OUT)
    print("columns B:", ["%.2f" % x for x in BX], "F:", ["%.2f" % x for x in FX])
    print("board %.2f x %.2f mm" % (RIGHT - LEFT, 1.375 - TOP_Y))


def ground_pour(B, gnd):
    """GND zones on both layers, everywhere above the gold fingers."""
    for layer in (pcbnew.F_Cu, pcbnew.B_Cu):
        z = pcbnew.ZONE(B.b)
        z.SetLayer(layer)
        z.SetNet(gnd)
        z.SetLocalClearance(mm(0.25))
        z.SetMinThickness(mm(0.25))
        z.SetPadConnection(pcbnew.ZONE_CONNECTION_FULL)
        z.SetIslandRemovalMode(pcbnew.ISLAND_REMOVAL_MODE_ALWAYS)
        z.SetAssignedPriority(0)
        o = z.Outline()
        o.NewOutline()
        for x, y in ((LEFT, -3.0), (RIGHT, -3.0), (RIGHT, TOP_Y), (LEFT, TOP_Y)):
            o.Append(mm(OX + x), mm(OY + y))
        B.b.Add(z)


# ------------------------------------------------------------ fan-out
def board_obstacles(board, layer, nets):
    """Copper, holes, edges and keepouts on `layer` as fanout capsules.
    Items of `nets` come back per net (their own line may touch them).
    Adapted from the riser; also takes the card edge's own keepout zones."""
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

    zones = list(board.Zones())
    for fp in board.GetFootprints():
        zones += list(fp.Zones())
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
        if t.GetLayer() == layer:
            put(t.GetNetname(), fanout.Obstacle(mmx(t.GetStart().x), mmy(t.GetStart().y),
                                                mmx(t.GetEnd().x), mmy(t.GetEnd().y),
                                                pcbnew.ToMM(t.GetWidth()) / 2, CLEAR))
    for d in board.GetDrawings():
        if d.GetLayer() == pcbnew.Edge_Cuts:
            edge_caps(d, put)
    for z in zones:
        if z.GetIsRuleArea() and z.IsOnLayer(layer) and z.GetDoNotAllowTracks():
            bb = z.GetBoundingBox()
            x0, x1, y0, y1 = mmx(bb.GetLeft()), mmx(bb.GetRight()), mmy(bb.GetTop()), mmy(bb.GetBottom())
            # a fat capsule would overreach; cover the rectangle with thin strips
            n = max(1, int(math.ceil((x1 - x0) / 0.1)))
            for s in range(n + 1):
                xs = x0 + (x1 - x0) * s / n
                put("", fanout.Obstacle(xs, y0, xs, y1, 0.0, 0.01))
    return static, own


def edge_caps(g, put):
    s, e = g.GetStart(), g.GetEnd()
    pts = [(pcbnew.ToMM(s.x) - OX, pcbnew.ToMM(s.y) - OY)]
    end = (pcbnew.ToMM(e.x) - OX, pcbnew.ToMM(e.y) - OY)
    pad = 0.0
    if g.GetShape() == pcbnew.SHAPE_T_ARC:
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


def fan_out(B, board, all_lines, widths=(0.2,)):
    """Fingers to lane ports (riser's fan-out, unchanged method): each line
    leaves its finger straight up, river-routes on its finger's layer, and
    lands on its lane with a short vertical leg."""
    import time
    for layer in (pcbnew.F_Cu, pcbnew.B_Cu):
        lines = []
        for L in sorted((L for L in all_lines if L["layer"] == layer), key=lambda L: L["pin"]):
            lines.append(dict(net=L["net"], chan=L["chan"], px=L["px"], xf=edge_x(L["pin"])))
        # Lines arriving from the right pass under their right-hand neighbours'
        # legs, so those legs are 0.2 mm shorter (and the mirror image).
        for L in lines:
            left = L["px"] < L["xf"]
            mates = [M for M in lines if M["chan"] == L["chan"] and (M["px"] < M["xf"]) == left]
            rank = sum(1 for M in mates if (M["px"] > L["px"] if left else M["px"] < L["px"]))
            leg = 0.3 + 0.2 * rank
            L.update(start=(L["xf"], -1.5), goal=(L["px"], lat(Y_PORT + leg)),
                     pre=[(L["xf"], -0.6)], post=[(L["px"], Y_PORT)])
        nets = {L["net"] for L in lines}
        static, own = board_obstacles(board, layer, nets)
        for L in lines:
            L["stubs"] = own.get(L["net"], [])
        region = (LEFT, Y_PORT, RIGHT, -1.5, [(LEFT, Y_PORT, RIGHT, -1.5)])
        name = board.GetLayerName(layer)
        for w in widths:
            t0 = time.time()
            try:
                res = fanout.route_river(lines, static, region, w, CLEAR, +1)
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


def write_rules():
    """KiCad 10 keeps net classes and rules in the project file."""
    import json
    pro = OUT.replace(".kicad_pcb", ".kicad_pro")
    p = json.load(open(pro if os.path.exists(pro) else RISER_PRO))
    p.setdefault("meta", {})["filename"] = os.path.basename(pro)
    for c in p["net_settings"]["classes"]:
        if c["name"] == "Default":
            c.update(track_width=LANE_W, clearance=CLEAR, via_diameter=0.6, via_drill=0.3)
    p["net_settings"]["netclass_assignments"] = None
    p["net_settings"]["netclass_patterns"] = []
    r = p["board"]["design_settings"]["rules"]
    r.update(min_clearance=CLEAR, min_track_width=0.2, min_via_diameter=0.5,
             min_through_hole_diameter=0.3, min_copper_edge_clearance=0.25,
             min_hole_to_hole=0.25, min_hole_clearance=0.25, min_text_height=0.8,
             min_text_thickness=0.15)
    json.dump(p, open(pro, "w"), indent=2)


if __name__ == "__main__":
    main()
