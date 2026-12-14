"""Generate the SO-DIMM probe riser board (riser.kicad_pcb).

Run with KiCad's own Python:
  ~/Applications/KiCad.app/Contents/Frameworks/Python.framework/Versions/Current/bin/python3 generate.py

The riser plugs into the hub's green control board in place of the blue
compute module, and the compute module plugs into the socket on top of it.
Every one of the 200 lines also goes to a labelled 2.54 mm test pad, so the
hub runs normally while each line is probed. See README.md.

Coordinates: millimetres, origin at card-edge pin 1, x to the right, y down
(KiCad), the card edge at the bottom (y = +1.375), the board growing upward
(negative y). Python 3.9 (KiCad's).
"""
import os
import pcbnew

HERE = os.path.dirname(os.path.abspath(__file__))
STDLIB = os.path.expanduser(
    "~/Applications/KiCad.app/Contents/SharedSupport/footprints/Connector_PCBEdge.pretty")
OURLIB = os.path.join(HERE, "lib", "riser.pretty")
OUT = os.path.join(HERE, "riser.kicad_pcb")

OX, OY = 60.0, 120.0           # where card-edge pin 1 sits on the KiCad sheet
mm = pcbnew.FromMM


def P(x, y):
    return pcbnew.VECTOR2I(mm(OX + x), mm(OY + y))


# Card edge (JEDEC MO-224, DDR2 1.8 V key): x from -2.15 to 65.45.
LEFT, RIGHT = -2.15, 65.45
CENTRE = (LEFT + RIGHT) / 2              # 31.65
STEP_Y = -27.5                           # widen above the green socket's latches
WIDE_L, WIDE_R = CENTRE - 35.75, CENTRE + 35.75   # 71.5 mm, the socket's width
TOP_Y = -56.5

# Socket (TE 1473005-4) footprint: pins along its y, module towards its +x.
# board_x = fy + CENTRE, board_y = -fx + SOCKET_D  (rotation 90 degrees)
SOCKET_D = -38.6                          # puts the socket's rear at y = -29.6

# Test pads: 25 columns x 8 rows on a 2.54 x 2.8 mm grid.
TP_COLS, TP_ROWS = 25, 8
TP_PITCH_X, TP_PITCH_Y = 2.54, 2.8
TP_X0 = CENTRE - (TP_COLS - 1) / 2 * TP_PITCH_X
TP_Y0 = -6.4                              # lowest row; rows go upward
TP_SIZE = 1.2


def edge_x(n):
    """x of card-edge pin n (from the KiCad footprint)."""
    if n % 2:                             # odd, front
        i = (n - 1) // 2
        return i * 0.6 if i < 20 else 15.6 + (i - 20) * 0.6
    i = (n - 2) // 2                      # even, back
    return 0.3 + (i * 0.6 if i < 20 else 15.6 + (i - 20) * 0.6)


def line(board, a, b, layer=pcbnew.Edge_Cuts, width=0.05):
    s = pcbnew.PCB_SHAPE(board)
    s.SetShape(pcbnew.SHAPE_T_SEGMENT)
    s.SetStart(P(*a))
    s.SetEnd(P(*b))
    s.SetLayer(layer)
    s.SetWidth(mm(width))
    board.Add(s)


def text(board, s, x, y, size=1.0, layer=pcbnew.F_SilkS, bold=False, angle=0):
    t = pcbnew.PCB_TEXT(board)
    t.SetText(s)
    t.SetPosition(P(x, y))
    t.SetLayer(layer)
    t.SetTextSize(pcbnew.VECTOR2I(mm(size), mm(size)))
    t.SetTextThickness(mm(max(0.15, size * 0.15)))
    t.SetBold(bold)
    if angle:
        t.SetTextAngleDegrees(angle)
    if layer == pcbnew.B_SilkS:
        t.SetMirrored(True)
    board.Add(t)


def main():
    board = pcbnew.BOARD()
    board.SetCopperLayerCount(4)
    ds = board.GetDesignSettings()
    ds.SetBoardThickness(mm(1.0))
    nc = ds.m_NetSettings.GetDefaultNetclass()
    nc.SetTrackWidth(mm(0.2))
    nc.SetClearance(mm(0.15))
    nc.SetViaDiameter(mm(0.5))
    nc.SetViaDrill(mm(0.3))
    ds.m_TrackMinWidth = mm(0.127)
    ds.m_MinClearance = mm(0.127)
    ds.m_ViasMinSize = mm(0.45)
    ds.m_MinThroughDrill = mm(0.3)
    ds.m_CopperEdgeClearance = mm(0.25)

    nets = {}
    for n in range(1, 201):
        net = pcbnew.NETINFO_ITEM(board, "P%d" % n)
        board.Add(net)
        nets[n] = net

    # Card edge.
    edge = pcbnew.FootprintLoad(STDLIB, "SODIMM-200_1.8V_Card_edge")
    edge.SetReference("J1")
    edge.SetValue("SO-DIMM 200 DDR2 edge")
    edge.SetPosition(P(0, 0))
    board.Add(edge)
    for pad in edge.Pads():
        pad.SetNet(nets[int(pad.GetNumber())])
    edge.Reference().SetVisible(False)
    edge.Value().SetVisible(False)

    # Socket for the compute module.
    sock = pcbnew.FootprintLoad(OURLIB, "SO-DIMM-SMD_200P-P0.60_1473005-4")
    sock.SetReference("J2")
    sock.SetValue("TE 1473005-4 (LCSC C428482)")
    sock.SetOrientationDegrees(90)
    sock.SetPosition(P(CENTRE, SOCKET_D))
    board.Add(sock)
    for pad in sock.Pads():
        num = pad.GetNumber()
        if num.isdigit() and 1 <= int(num) <= 200:
            pad.SetNet(nets[int(num)])
    sock.Reference().SetVisible(False)
    sock.Value().SetVisible(False)
    # Check the socket lines up with the edge, pin for pin.
    for pad in sock.Pads():
        num = pad.GetNumber()
        if num in ("1", "2", "41", "200"):
            x = pcbnew.ToMM(pad.GetPosition().x) - OX
            assert abs(x - edge_x(int(num))) < 0.01, (num, x, edge_x(int(num)))

    # Test pads, nets in left-to-right finger order, 8 per column.
    order = sorted(range(1, 201), key=edge_x)
    for k, n in enumerate(order):
        col, row = divmod(k, TP_ROWS)
        x = TP_X0 + col * TP_PITCH_X
        y = TP_Y0 - row * TP_PITCH_Y
        fp = pcbnew.FOOTPRINT(board)
        fp.SetReference("TP%d" % n)
        fp.SetValue("P%d" % n)
        fp.Reference().SetVisible(False)
        fp.Value().SetVisible(False)
        fp.SetAttributes(pcbnew.FP_SMD | pcbnew.FP_EXCLUDE_FROM_BOM | pcbnew.FP_EXCLUDE_FROM_POS_FILES)
        pad = pcbnew.PAD(fp)
        pad.SetNumber("1")
        pad.SetShape(pcbnew.PAD_SHAPE_CIRCLE)
        pad.SetAttribute(pcbnew.PAD_ATTRIB_SMD)
        pad.SetSize(pcbnew.VECTOR2I(mm(TP_SIZE), mm(TP_SIZE)))
        ls = pcbnew.LSET()
        ls.AddLayer(pcbnew.F_Cu)
        ls.AddLayer(pcbnew.F_Mask)
        pad.SetLayerSet(ls)
        fp.Add(pad)
        fp.SetPosition(P(x, y))
        pad.SetPosition(P(x, y))
        pad.SetNet(nets[n])
        board.Add(fp)
        text(board, str(n), x, y - 1.2, size=0.7)

    # Outline above the card edge's own (which stops at y = -24.025).
    pts = [(LEFT, -24.025), (LEFT, STEP_Y), (WIDE_L, STEP_Y), (WIDE_L, TOP_Y),
           (WIDE_R, TOP_Y), (WIDE_R, STEP_Y), (RIGHT, STEP_Y), (RIGHT, -24.025)]
    for a, b in zip(pts, pts[1:]):
        line(board, a, b)

    # Labels.
    text(board, "BEDUSSI SO-DIMM PROBE RISER v0.1", CENTRE, -54.0, size=1.2, bold=True)
    text(board, "THIS SIDE UP (same face as the module's components)", CENTRE, -52.2, size=0.9)
    text(board, "Watch BOOT0 / NRST / SENS_PWR / EEWP, never drive them", CENTRE, -50.6, size=0.9)
    text(board, "PIN 1", 0.3, -2.4, size=0.8)
    text(board, "Pad labels = module pin numbers", CENTRE, -28.5, size=0.8)
    text(board, "BEDUSSI RISER v0.1  BOTTOM: faces the control board", CENTRE, -40.0,
         size=1.0, layer=pcbnew.B_SilkS)

    board.Save(OUT)
    print("wrote", OUT)


if __name__ == "__main__":
    main()
