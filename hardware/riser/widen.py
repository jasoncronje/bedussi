"""Widen routed tracks in riser.kicad_pcb wherever clearance allows, in place.

  $KPY widen.py [target_mm ...]      (default: 0.3 0.25)

Freerouting routes at one width per net class. The board is routed at the
narrowest width the dense spots need; this then tries each segment at each
target width in turn (widest first) and keeps the first one that clears
every other-net copper item by the board's clearance (0.15 mm) and the board
edge by 0.25 mm. Run DRC afterwards.
"""
import os, sys
from collections import defaultdict
import pcbnew

HERE = os.path.dirname(os.path.abspath(__file__))
PCB = os.environ.get("RISER_PCB", os.path.join(HERE, "riser.kicad_pcb"))
mm, ToMM = pcbnew.FromMM, pcbnew.ToMM
CL, EDGE_CL = mm(0.15), mm(0.25)
CELL = mm(2.0)
TARGETS = [float(a) for a in sys.argv[1:]] or [0.3, 0.25]

board = pcbnew.LoadBoard(PCB)
COPPER = [pcbnew.F_Cu, pcbnew.In1_Cu, pcbnew.In2_Cu, pcbnew.B_Cu]

# per layer: grid cell -> list of [id, net, shape, clearance]
grid = {L: defaultdict(list) for L in COPPER}
entries = {}


def cells(bb, margin):
    x0 = (bb.GetLeft() - margin) // CELL
    x1 = (bb.GetRight() + margin) // CELL
    y0 = (bb.GetTop() - margin) // CELL
    y1 = (bb.GetBottom() + margin) // CELL
    for i in range(int(x0), int(x1) + 1):
        for j in range(int(y0), int(y1) + 1):
            yield (i, j)


def add(key, layer, net, shape, bb, cl):
    e = [key, net, shape, cl]
    for c in cells(bb, 0):
        grid[layer][c].append(e)
    entries.setdefault(key, []).append((layer, e, list(cells(bb, 0))))


def remove(key):
    for layer, e, cs in entries.pop(key, []):
        for c in cs:
            grid[layer][c].remove(e)


uid = 0
for pad in board.GetPads():
    for L in COPPER:
        if pad.IsOnLayer(L):
            uid += 1
            add(("pad", uid), L, pad.GetNetCode(), pad.GetEffectiveShape(L),
                pad.GetBoundingBox(), CL)
for fp in board.GetFootprints():
    for item in fp.GraphicalItems():
        if item.GetLayer() in COPPER:
            uid += 1
            net = fp.Pads()[0].GetNetCode() if len(fp.Pads()) else -1
            # net-tie bridge copper: belongs to both pads' nets
            nets = {p.GetNetCode() for p in fp.Pads()}
            add(("fpg", uid), item.GetLayer(), tuple(sorted(nets)),
                item.GetEffectiveShape(item.GetLayer()), item.GetBoundingBox(), CL)
edges = list(board.GetDrawings())
for fp in board.GetFootprints():               # the card edge's own outline (J1)
    edges += [g for g in fp.GraphicalItems() if g.GetLayer() == pcbnew.Edge_Cuts]
for d in edges:
    if d.GetLayer() == pcbnew.Edge_Cuts:
        uid += 1
        for L in COPPER:
            add(("edge", uid), L, None, d.GetEffectiveShape(pcbnew.Edge_Cuts),
                d.GetBoundingBox(), EDGE_CL)

tracks = []
for t in board.GetTracks():
    if t.GetClass() == "PCB_VIA":
        for L in COPPER:
            add(("t", t.m_Uuid.AsString()), L, t.GetNetCode(), t.GetEffectiveShape(L),
                t.GetBoundingBox(), CL)
    else:
        tracks.append(t)
        add(("t", t.m_Uuid.AsString()), t.GetLayer(), t.GetNetCode(),
            t.GetEffectiveShape(t.GetLayer()), t.GetBoundingBox(), CL)


def clear(layer, net, shape, bb, me):
    seen = set()
    for c in cells(bb, mm(0.5)):
        for e in grid[layer].get(c, ()):
            key, enet, eshape, ecl = e
            if key == me or id(e) in seen:
                continue
            seen.add(id(e))
            if enet == net or (isinstance(enet, tuple) and net in enet):
                continue
            if shape.Collide(eshape, ecl):
                return False
    return True


changed = defaultdict(int)
for t in sorted(tracks, key=lambda t: -t.GetLength()):
    w0 = t.GetWidth()
    L = t.GetLayer()
    me = ("t", t.m_Uuid.AsString())
    for w in TARGETS:
        wi = mm(w)
        if wi <= w0:
            break
        seg = pcbnew.SHAPE_SEGMENT(t.GetStart(), t.GetEnd(), wi)
        bb = seg.BBox()
        bb2 = pcbnew.BOX2I(bb.GetPosition(), bb.GetSize())
        if clear(L, t.GetNetCode(), seg, bb2, me):
            remove(me)
            t.SetWidth(wi)
            add(me, L, t.GetNetCode(), t.GetEffectiveShape(L), t.GetBoundingBox(), CL)
            changed[w] += 1
            break

board.Save(PCB)
widths = defaultdict(float)
for t in board.GetTracks():
    if t.GetClass() != "PCB_VIA":
        widths[round(ToMM(t.GetWidth()), 3)] += ToMM(t.GetLength())
print("widened:", dict(changed))
print("track length by width (mm):", {k: round(v) for k, v in sorted(widths.items())})
