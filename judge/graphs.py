"""Judges pictures of graphs against Arb.

missing: percent of the points of the true graph further than 1 px from everything drawn
false:   percent of the drawn points further than 1 px from the true graph
broken:  drawn points that are not numbers
marks:   circles and dots that are wrong although they were called certain, and places with a simple coordinate where one is missing
Only what was drawn as certain counts as wrong.
usage: cargo run --release --example judge -- plot < judge/cases.txt | python judge/graphs.py"""
import json, multiprocessing, random, sys, time
from fractions import Fraction
import numpy as np
from flint import arb, ctx
from truth import ev, ex, UNKNOWN
W, H, LIMIT = 1000, 800, 1.0

def dist(px, py, S):
    """Distances of points to the nearest segment; S is sorted by its left end."""
    x0, y0, x1, y1 = S
    out = np.empty(len(px))
    order = np.maximum.accumulate(x1)
    for i in range(len(px)):
        a, b = np.searchsorted(order, px[i] - 3), np.searchsorted(x0, px[i] + 3)
        if a >= b: out[i] = 99; continue
        dx, dy = x1[a:b] - x0[a:b], y1[a:b] - y0[a:b]
        L = dx * dx + dy * dy
        t = np.clip(((px[i] - x0[a:b]) * dx + (py[i] - y0[a:b]) * dy) / np.where(L == 0, 1, L), 0, 1)
        out[i] = np.hypot(px[i] - x0[a:b] - t * dx, py[i] - y0[a:b] - t * dy).min()
    return out

def near_graph(g, c, sx, sy, px, py):
    """Is there a point of the graph within 1 px?"""
    X0, X1, Y0, Y1 = c["view"]
    f = lambda x: value(g(arb(x)))
    # Single points of the graph, which nobody hits by chance
    rs = [round(X0 + px / sx, k) for k in range(10)]
    if any((r := f(q)) is not None and abs((Y1 - r) * sy - py) <= LIMIT for q in rs if abs(q - X0 - px / sx) * sx <= LIMIT): return True
    for N in (6, 80, 900):
        prev = None
        for i in range(N + 1):
            qx = px + 2.0 * LIMIT * (i / N - 0.5)
            y = f(X0 + qx / sx)
            if (y is None) != (prev is None) and i:
                # An edge of the domain: the graph can climb steeply right beside it.
                void, some = map(arb, (qx, prev[0]) if y is None else (qx - 2 * LIMIT / N, qx))
                last = prev[1] if y is None else (Y1 - y) * sy
                for _ in range(200):
                    mx = (void + some) / 2
                    my = value(g(arb(X0) + mx / arb(sx)))
                    if my is None: void = mx; continue
                    my = (Y1 - my) * sy
                    if (my - py) * (last - py) <= 0 or abs(my - py) <= LIMIT: return True
                    some, last = mx, my
            if y is None: prev = None; continue
            qy = (Y1 - y) * sy
            if abs(qy - py) <= LIMIT: return True
            # The graph passes between two neighbours, unless it jumps there
            if prev is not None and (prev[1] - py) * (qy - py) < 0:
                lo, hi = prev, (qx, qy)
                for _ in range(60):
                    mx = (lo[0] + hi[0]) / 2; my = f(X0 + mx / sx)
                    if my is None: break
                    my = (Y1 - my) * sy
                    if abs(my - py) <= LIMIT: return True
                    if (my - py) * (lo[1] - py) < 0: hi = (mx, my)
                    else: lo = (mx, my)
            prev = (qx, qy)
    return False

def value(y): return None if y is None or y is UNKNOWN else float(y)
def place(q): return arb(q.numerator) / arb(q.denominator)
def sides(g, q):
    """Value at a fraction and the limits on both sides: a number, None or 'pole'"""
    ctx.prec = 2000
    try: return beside(g, q)
    finally: ctx.prec = 256
def beside(g, q):
    out = []
    for s in (-1, 1):
        near = [value(g(place(q) + s * arb(10) ** -k)) for k in (30, 40)]
        if None in near: out.append(None)
        elif abs(near[1]) > 1e15 and abs(near[1]) > abs(near[0]): out.append("pole")
        elif abs(near[1] - near[0]) > 1e-9 * (1 + abs(near[1])): out.append("?")
        else: out.append(near[1])
    y = g(place(q))
    return "?" if y is UNKNOWN else value(y), out

def check_marks(c, sx, sy):
    X0, X1, Y0, Y1 = c["view"]
    g, bad = ev(c["f"]), []
    marks = c["marks"]
    close = lambda a, b, px=1.0: isinstance(a, float) and isinstance(b, float) and abs(a - b) * sy <= px
    for x, y, open_, sure in marks:
        if not sure: continue
        q = Fraction(x).limit_denominator(1000)
        if abs(float(q) - x) > 1e-15 * (1 + abs(x)):
            # An irrational place: only near it
            v = [[value(g(arb(x + s * d * (1 + abs(x))))) for d in (1e-3, 1e-6, 1e-10)] for s in (-1, 1)]
            # Close to it, or slowly on the way
            on = lambda v: None not in v and (close(v[2], y, 2) or abs(v[2] - y) < .8 * abs(v[1] - y) < .7 * abs(v[0] - y))
            if not (any(map(on, v)) or not open_ and close(value(g(arb(x))), y, 2)): bad.append(("wrong", x, y, open_))
            continue
        here, lim = sides(g, q)
        if here == "?" or "?" in lim: continue
        if open_ and (close(here, y, .1) or not any(close(l, y) for l in lim)) or not open_ and not close(here, y): bad.append(("wrong", x, y, open_))
    # Every place with a simple coordinate
    want = []
    for q in sorted({Fraction(k, n) for n in (1, 2, 3, 5, 10) if (X1 - X0) * n < 1000 for k in range(int(X0 * n), int(X1 * n) + 1)}):
        x = float(q)
        if not X0 < x < X1: continue
        y = g(place(q))
        if y is not UNKNOWN and y is not None and all((v := value(g(place(q) + s * arb(10) ** -12))) is not None and abs(v - float(y)) < 1e-6 for s in (-1, 1)): continue
        here, lim = sides(g, q)
        if here == "?" or "?" in lim: continue
        w = [(l, 1) for l in lim if isinstance(l, float) and not close(l, here, .5)]
        if here is not None and (w or "pole" in lim or lim == [None, None]): w.append((here, 0))
        if w: want.append((x, w))
    for i, (x, w) in enumerate(want):
        for y, o in w:
            if not Y0 < y < Y1 or any(abs(m[0] - x) * sx < .5 and close(m[1], y) and m[2] == o for m in marks): continue
            # Marks that are too close together are left out.
            crowd = [p for p, _ in want[max(0, i - 2):i + 3] if abs(p - x) * sx < 26] + [m[0] for m in marks if abs(m[0] - x) * sx < 26]
            if len({round(p, 9) for p in crowd}) < 3 and not any(abs(b[0] - x) * sx < 30 for b in c["bands"]): bad.append(("lost", x, y, o))
    return bad

def judge(c):
    start = time.time()
    X0, X1, Y0, Y1 = c["view"]
    sx, sy = W / (X1 - X0), H / (Y1 - Y0)
    f, g = ex(c["f"]), ev(c["f"])
    rnd = random.Random(7)
    N = 5000
    T = [((x - X0) * sx, (Y1 - y) * sy) for x in (X0 + (X1 - X0) * (i + rnd.random()) / N for i in range(N)) if (y := f(x)) is not None and Y0 <= y <= Y1]
    seg = [((a[0] - X0) * sx, (Y1 - a[1]) * sy, (b[0] - X0) * sx, (Y1 - b[1]) * sy) for r in c["runs"] for a, b in zip(r, r[1:])]
    seg += [((a + b) / 2 * sx - X0 * sx, (Y1 - lo) * sy, (a + b) / 2 * sx - X0 * sx, (Y1 - hi) * sy) for a, b, lo, hi, _ in c["bands"]]
    broken = sum(not all(abs(v) < 1e200 for v in s) for s in seg)
    seg = [v for v in seg if all(abs(w) < 1e200 for w in v)] or [(-99, -99, -99, -99)]
    seg = np.clip(np.array(seg, float), -1e7, 1e7)
    seg = seg[np.argsort(seg[:, 0])]
    miss = 0.0
    if T:
        t = np.array(T)
        miss = float((dist(t[:, 0], t[:, 1], (seg[:, 0], seg[:, 1], seg[:, 2], seg[:, 3])) > LIMIT).mean() * 100)
    # Points along everything drawn in the view, each against the true graph around it
    pts = []
    for x0, y0, x1, y1 in seg:
        m = max(1, min(60, int(max(abs(x1 - x0), min(abs(y1 - y0), H)) / 4)))
        for i in range(m):
            q = (i + rnd.random()) / m
            p = (x0 + (x1 - x0) * q, y0 + (y1 - y0) * q)
            if 0 <= p[0] <= W and 0 <= p[1] <= H: pts.append(p)
    rnd.shuffle(pts)
    bad = n = 0
    for p in pts[:1200]:
        bad += not near_graph(g, c, sx, sy, *p)
        n += 1
        if time.time() - start > 5: break
    unsure = sum(b[1] - b[0] for b in c["bands"] if not b[4]) / (X1 - X0) * 100
    return dict(f=c["f"], view=c["view"], ms=c["ms"], evals=c["evals"], missing=round(miss, 3), false=round(100 * bad / max(1, n), 3), broken=broken, drawn=n,
        marks=len(c["marks"]), badmarks=check_marks(c, sx, sy), unsure=round(unsure, 2))

if __name__ == "__main__":
    cases = json.loads(sys.stdin.read().replace('inf', '1e300').replace('NaN', '1e301'))
    with multiprocessing.Pool() as pool: r = list(pool.imap_unordered(judge, cases))
    r.sort(key=lambda c: -(c["missing"] + c["false"] + 100 * len(c["badmarks"])))
    wrong = 0
    for c in r:
        if c["missing"] > .02 or c["false"] > .1 or c["broken"] or c["badmarks"]:
            sure = c["unsure"] == 0 or c["broken"] or c["badmarks"]
            wrong += bool(sure)
            print("WRONG " if sure else "unsure", c["f"], "view", c["view"], "missing", c["missing"], "false", c["false"], "broken", c["broken"], "bands", c["unsure"], c["badmarks"][:4])
    ms = sorted(c["ms"] for c in r)
    slow = max(r, key=lambda c: c["ms"])
    print(f"{len(r)} graphs, {wrong} wrong, {sum(c['unsure'] > 0 for c in r)} partly unsure, {sum(c['marks'] for c in r)} marks; median {ms[len(ms)//2]} ms, slowest {slow['ms']} ms: {slow['f']}")
    sys.exit(wrong > 0)
