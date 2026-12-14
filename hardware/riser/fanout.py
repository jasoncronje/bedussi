"""Deterministic river router for the riser's fan-outs (pure Python).

Each call routes one layer's worth of lines that keep their left-to-right
order from one end to the other (a "river"): card-edge fingers to the panel's
E ports, or J2's pads to the panel's M ports. Lines are routed one at a time
from the outside in, each as the shortest octilinear path that still leaves
room for the rest, so each one hugs the line before it.

Geometry is exact: tracks run on a 0.05 mm lattice in 45-degree steps, the
occupancy raster is 0.025 mm, and every node and step midpoint is tested
against capsules (track centrelines plus clearance). Between two octilinear
lattice segments the closest approach always falls on such a point, so a
path that passes here passes KiCad's DRC.
"""
import heapq
import time
import math
from array import array

LAT = 0.05                 # lattice step for track corners
RES = LAT / 2              # occupancy raster (nodes and step midpoints)
SQ2 = math.sqrt(2)


class Raster:
    def __init__(self, x0, y0, x1, y1):
        self.x0 = math.floor(x0 / LAT) * LAT
        self.y0 = math.floor(y0 / LAT) * LAT
        self.W = int(round((x1 - self.x0) / RES)) + 3
        self.H = int(round((y1 - self.y0) / RES)) + 3
        self.g = bytearray(self.W * self.H)

    def cx(self, x):
        return int(round((x - self.x0) / RES))

    def cy(self, y):
        return int(round((y - self.y0) / RES))

    def X(self, i):
        return self.x0 + i * RES

    def Y(self, j):
        return self.y0 + j * RES

    # -- marking -----------------------------------------------------------
    def capsule(self, ax, ay, bx, by, r, g=None):
        """Mark every raster point closer than r to segment AB."""
        g = self.g if g is None else g
        r -= 2e-5                       # board geometry is nm-exact; mm<->nm noise
        if r <= 0:
            return
        dx, dy = bx - ax, by - ay
        L = math.hypot(dx, dy)
        j0 = max(0, int(math.floor((min(ay, by) - r - self.y0) / RES)))
        j1 = min(self.H - 1, int(math.ceil((max(ay, by) + r - self.y0) / RES)))
        W = self.W
        r2 = r * r
        if L > 1e-9:
            ux, uy = dx / L, dy / L
        for j in range(j0, j1 + 1):
            y = self.y0 + j * RES
            lo, hi = 1e18, -1e18
            for px, py in ((ax, ay), (bx, by)):          # end discs
                d = y - py
                if d * d < r2:
                    s = math.sqrt(r2 - d * d)
                    lo, hi = min(lo, px - s), max(hi, px + s)
            if L > 1e-9:
                # strip |c| < r and slab 0 <= s <= L, both linear in x
                a_lo, a_hi = -1e18, 1e18
                ok = True
                for coef, base, mn, mx in ((ux, (y - ay) * uy - ax * ux, 0.0, L),
                                           (-uy, (y - ay) * ux + ax * uy, -r, r)):
                    # value(x) = coef * x + base, need mn <= value <= mx
                    if abs(coef) < 1e-12:
                        if not (mn <= base <= mx):
                            ok = False
                        continue
                    t1, t2 = (mn - base) / coef, (mx - base) / coef
                    if t1 > t2:
                        t1, t2 = t2, t1
                    a_lo, a_hi = max(a_lo, t1), min(a_hi, t2)
                if ok and a_lo < a_hi:
                    lo, hi = min(lo, a_lo), max(hi, a_hi)
            if lo < hi:
                i0 = max(0, int(math.ceil((lo - self.x0) / RES - 1e-9)))
                i1 = min(W - 1, int(math.floor((hi - self.x0) / RES + 1e-9)))
                if i0 <= i1:
                    row = j * W
                    g[row + i0:row + i1 + 1] = b"\x01" * (i1 - i0 + 1)

    def rect(self, x0, y0, x1, y1, r, g=None):
        """Mark a rectangle grown by r (square corners: conservative)."""
        g = self.g if g is None else g
        i0 = max(0, int(math.floor((min(x0, x1) - r - self.x0) / RES)))
        i1 = min(self.W - 1, int(math.ceil((max(x0, x1) + r - self.x0) / RES)))
        j0 = max(0, int(math.floor((min(y0, y1) - r - self.y0) / RES)))
        j1 = min(self.H - 1, int(math.ceil((max(y0, y1) + r - self.y0) / RES)))
        for j in range(j0, j1 + 1):
            g[j * self.W + i0:j * self.W + i1 + 1] = b"\x01" * (i1 - i0 + 1)

    def outside(self, keep):
        """Start from: everything outside the union of rectangles `keep`
        blocked, everything inside free."""
        allowed = bytearray(len(self.g))
        for x0, y0, x1, y1 in keep:
            i0 = max(0, self.cx(x0)); i1 = min(self.W - 1, self.cx(x1))
            j0 = max(0, self.cy(y0)); j1 = min(self.H - 1, self.cy(y1))
            for j in range(j0, j1 + 1):
                allowed[j * self.W + i0:j * self.W + i1 + 1] = b"\x01" * (i1 - i0 + 1)
        self.g = bytearray(allowed.translate(bytes([1] + [0] * 255)))


class Obstacle:
    """A capsule (segment + radius) of copper or hole, with its clearance."""
    __slots__ = ("ax", "ay", "bx", "by", "r", "clr")

    def __init__(self, ax, ay, bx, by, r, clr):
        self.ax, self.ay, self.bx, self.by, self.r, self.clr = ax, ay, bx, by, r, clr


def route_river(lines, static, region, w, clr, bias_dir, log=lambda s: print(s, flush=True)):
    """Route `lines` on one layer.

    lines: list of dicts ordered left to right with keys
        net, start (narrow end, on the lattice), goal (wide end, on the
        lattice), pre (points before start), post (points after goal),
        stubs (Obstacles owned by this net: pads, port tracks).
    static: Obstacles of other nets / holes / edges.
    region: (x0, y0, x1, y1, keep_rects) bounding box and allowed rectangles
        for track centres.
    bias_dir: +1 if moving away from the narrow end decreases y (E side,
        fingers at the bottom), -1 if it increases y (M side).
    Returns {net: [points]} or raises RuntimeError naming the failed net.
    """
    x0, y0, x1, y1, keep = region
    R = Raster(x0, y0, x1, y1)
    R.outside(keep)
    for o in static:
        R.capsule(o.ax, o.ay, o.bx, o.by, o.r + o.clr + w / 2)
    base = R.g
    result = {}
    n = len(lines)
    # outer lines first: left group (goal left of start) from the left,
    # right group from the right
    m = sum(1 for L in lines if L["goal"][0] < L["start"][0] - 1e-9)
    order = [(k, -1) for k in range(m)] + [(k, +1) for k in range(n - 1, m - 1, -1)]
    xs = [p for L in lines for p in (L["start"][0], L["goal"][0])]
    xmin, xmax = min(xs) - 5, max(xs) + 5
    def stubs_of(L):
        """The line's fixed copper: its pads and tracks, plus its pre/post
        legs at this width."""
        out = list(L["stubs"])
        for seq in (L["pre"] + [L["start"]], [L["goal"]] + L["post"]):
            for a, b in zip(seq, seq[1:]):
                out.append(Obstacle(a[0], a[1], b[0], b[1], w / 2, clr))
        return out

    done = set()
    for k, side in order:
        L = lines[k]
        g = bytearray(base)
        for kk, LL in enumerate(lines):
            if kk == k or kk in done:
                continue
            for o in stubs_of(LL):
                R.capsule(o.ax, o.ay, o.bx, o.by, o.r + o.clr + w / 2, g)
        ys = L["start"][1]

        def bias(x, y):
            h = (ys - y) * bias_dir
            return (x - xmin if side < 0 else xmax - x) + max(h, 0.0)

        t0 = time.time()
        path = astar(R, g, L["start"], L["goal"], bias)
        if len(done) % 10 == 0:
            log("  %s %d/%d %.1f s" % (L["net"], len(done) + 1, n, time.time() - t0))
        if path is None:
            e = RuntimeError("no route for %s" % L["net"])
            e.partial = result
            raise e
        pts = L["pre"] + path + L["post"]
        result[L["net"]] = pts
        done.add(k)
        for a, b in zip(path, path[1:]):
            R.capsule(a[0], a[1], b[0], b[1], w + clr, base)
        for o in stubs_of(L):
            R.capsule(o.ax, o.ay, o.bx, o.by, o.r + o.clr + w / 2, base)
    return result


LAST_FAIL = []
DIRS = [(1, 0, 1.0), (-1, 0, 1.0), (0, 1, 1.0), (0, -1, 1.0),
        (1, 1, SQ2), (1, -1, SQ2), (-1, 1, SQ2), (-1, -1, SQ2)]


def astar(R, g, start, goal, bias, eps=1e-6):
    W = R.W
    si, sj = R.cx(start[0]), R.cy(start[1])
    ti, tj = R.cx(goal[0]), R.cy(goal[1])
    for i, j, what in ((si, sj, "start"), (ti, tj, "goal")):
        if i % 2 or j % 2:
            raise ValueError("%s %s off the lattice" % (what, (start, goal)))
        if g[j * W + i]:
            return None
    # node ids on the lattice (every second raster point)
    NW, NH = (R.W + 1) // 2, (R.H + 1) // 2
    INF = float("inf")
    best = {}
    parent = {}
    s = (sj // 2) * NW + si // 2
    t = (tj // 2) * NW + ti // 2
    tx, ty = ti // 2, tj // 2
    best[s] = 0.0
    heap = [(0.0, 0.0, s)]
    X0, Y0 = R.x0, R.y0
    while heap:
        f, _, u = heapq.heappop(heap)
        if u == t:
            break
        gu = best[u]
        ux, uy = u % NW, u // NW
        # lazy deletion
        dxh, dyh = abs(ux - tx), abs(uy - ty)
        hu = (max(dxh, dyh) + (SQ2 - 1) * min(dxh, dyh))
        if f > gu + hu + 1e-9:
            continue
        ci, cj = 2 * ux, 2 * uy
        for di, dj, c in DIRS:
            vx, vy = ux + di, uy + dj
            if vx < 0 or vy < 0 or vx >= NW or vy >= NH:
                continue
            if g[(cj + dj) * W + ci + di] or g[(cj + 2 * dj) * W + ci + 2 * di]:
                continue
            x = X0 + vx * LAT
            y = Y0 + vy * LAT
            ng = gu + c * (1.0 + eps * bias(x, y))
            v = vy * NW + vx
            if ng < best.get(v, INF) - 1e-12:
                best[v] = ng
                parent[v] = u
                dxh, dyh = abs(vx - tx), abs(vy - ty)
                h = max(dxh, dyh) + (SQ2 - 1) * min(dxh, dyh)
                heapq.heappush(heap, (ng + h, h, v))
    else:
        bx = min(best, key=lambda v: abs(v % NW - tx) + abs(v // NW - ty))
        LAST_FAIL[:] = [len(best), (R.x0 + (bx % NW) * LAT, R.y0 + (bx // NW) * LAT)]
        return None
    if t not in best:
        return None
    nodes = [t]
    while nodes[-1] != s:
        nodes.append(parent[nodes[-1]])
    nodes.reverse()
    pts = [(R.x0 + (v % NW) * LAT, R.y0 + (v // NW) * LAT) for v in nodes]
    # merge collinear steps
    def step(a, b):
        dx = round((b[0] - a[0]) / LAT)
        dy = round((b[1] - a[1]) / LAT)
        n = max(abs(dx), abs(dy))
        return (int(dx / n), int(dy / n))
    out = [pts[0]]
    for k in range(1, len(pts) - 1):
        if step(pts[k - 1], pts[k]) != step(pts[k], pts[k + 1]):
            out.append(pts[k])
    out.append(pts[-1])
    return [(round(x / LAT) * LAT, round(y / LAT) * LAT) for x, y in out]
