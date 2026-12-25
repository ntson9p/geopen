"""Judges pictures of graphs against Arb (ball arithmetic, 256 bits), which shares no code with ours.

missing: a point of the true graph is further than 1 px from everything drawn
false:   a drawn point is further than 1 px from the true graph
broken:  a drawn point is not a number
usage: judge.py out.json [part/parts]"""
import json, sys, re, random
import numpy as np
from flint import arb, ctx
ctx.prec = 256
W, H, LIMIT = 1000, 800, 1.0

def ev(src):
    s = re.sub(r"(\d+\.\d+)", r"arb('\1')", src.replace("^", "**"))
    s = re.sub(r"(?<![\w.'*])(\d+)(?![\w.'])", r"arb(\1)", s)
    env = dict(arb=arb, sin=lambda v: v.sin(), cos=lambda v: v.cos(), exp=lambda v: v.exp(), ln=lambda v: v.log() if v > 0 else arb("nan"),
        sqrt=lambda v: v.sqrt() if v >= 0 else arb("nan"), abs=lambda v: abs(v), floor=lambda v: v.floor(),
        cbrt=lambda v: v.root(3) if v > 0 else (arb(0) if v == 0 else -((-v).root(3))))
    code = compile(s, src, "eval")
    def f(x):
        try:
            y = eval(code, env, {"x": arb(x)})
            return float(y) if y.is_finite() and y.rad() < 1e-9 * (1 + abs(float(y))) else None
        except (ZeroDivisionError, ValueError, OverflowError):
            return None
    return f

def dist(px, py, S):
    """Distances of points to the nearest segment; S is sorted by its left end."""
    x0, y0, x1, y1, wide = S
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

def main():
    cases = json.loads(open(sys.argv[1]).read().replace('inf', '1e300'))
    k, n = map(int, (sys.argv[2] if len(sys.argv) > 2 else "0/1").split("/"))
    names = sorted({(c["f"], tuple(c["view"])) for c in cases})
    mine = set(names[k::n])
    truth = {}
    for c in cases:
        key = (c["f"], tuple(c["view"]))
        if key not in mine: continue
        X0, X1, Y0, Y1 = c["view"]
        sx, sy = W / (X1 - X0), H / (Y1 - Y0)
        f = ev(c["f"])
        rnd = random.Random(7)
        if key not in truth:
            xs = [X0 + (X1 - X0) * (i + rnd.random()) / 12000 for i in range(12000)]
            ys = [f(x) for x in xs]
            truth[key] = [((x - X0) * sx, (Y1 - y) * sy) for x, y in zip(xs, ys) if y is not None and Y0 <= y <= Y1]
        T = truth[key]
        seg = [((a[0] - X0) * sx, (Y1 - a[1]) * sy, (b[0] - X0) * sx, (Y1 - b[1]) * sy) for r in c["runs"] for a, b in zip(r, r[1:])]
        seg += [((a + b) / 2 * sx - X0 * sx, (Y1 - lo) * sy, (a + b) / 2 * sx - X0 * sx, (Y1 - hi) * sy) for a, b, lo, hi, _ in c["bands"]]
        broken = sum(not all(np.isfinite(v)) for v in seg)
        seg = [v for v in seg if all(np.isfinite(v))]
        if not seg: seg = [(-99, -99, -99, -99)]
        seg = np.clip(np.array(seg, float), -1e7, 1e7)
        seg = seg[np.argsort(seg[:, 0])]
        S = (seg[:, 0], seg[:, 1], seg[:, 2], seg[:, 3], 0)
        miss = 0.0
        if T:
            t = np.array(T)
            d = dist(t[:, 0], t[:, 1], S)
            miss = float((d > LIMIT).mean() * 100)
        # Points along everything drawn in the view, each against the true graph around it
        pts = []
        for x0, y0, x1, y1 in seg:
            m = max(1, min(60, int(max(abs(x1 - x0), min(abs(y1 - y0), H)) / 4)))
            for i in range(m):
                q = (i + rnd.random()) / m
                p = (x0 + (x1 - x0) * q, y0 + (y1 - y0) * q)
                if 0 <= p[0] <= W and 0 <= p[1] <= H: pts.append(p)
        if len(pts) > 2500: pts = rnd.sample(pts, 2500)
        bad = 0
        for px, py in pts:
            near = False
            # Single points of the graph, which nobody hits by chance
            rs = [round(X0 + px / sx, k) for k in range(10)]
            if any((r := f(q)) is not None and abs((Y1 - r) * sy - py) <= LIMIT for q in rs if abs(q - X0 - px / sx) * sx <= LIMIT): continue
            for N in (6, 80, 900):
                prev = None
                for i in range(N + 1):
                    qx = px + 2.0 * LIMIT * (i / N - 0.5)
                    y = f(X0 + qx / sx)
                    if (y is None) != (prev is None) and i:
                        # An edge of the domain: the graph can climb steeply right beside it.
                        void, some = (qx, prev[0]) if y is None else (qx - 2 * LIMIT / N, qx)
                        last = prev[1] if y is None else (Y1 - y) * sy
                        for _ in range(200):
                            mx = (void + some) / 2
                            my = f(X0 + mx / sx)
                            if my is None: void = mx; continue
                            my = (Y1 - my) * sy
                            if (my - py) * (last - py) <= 0 or abs(my - py) <= LIMIT: near = True; break
                            some, last = mx, my
                        if near: break
                    if y is None: prev = None; continue
                    qy = (Y1 - y) * sy
                    if abs(qy - py) <= LIMIT: near = True; break
                    # The graph passes between two neighbours, unless it jumps there
                    if prev is not None and (prev[1] - py) * (qy - py) < 0:
                        lo, hi = prev, (qx, qy)
                        for _ in range(60):
                            mx = (lo[0] + hi[0]) / 2; my = f(X0 + mx / sx)
                            if my is None: break
                            my = (Y1 - my) * sy
                            if abs(my - py) <= LIMIT: near = True; break
                            if (my - py) * (lo[1] - py) < 0: hi = (mx, my)
                            else: lo = (mx, my)
                        if near: break
                    prev = (qx, qy)
                if near: break
            bad += not near
        print(json.dumps(dict(f=c["f"], view=c["view"], how=c["how"], ms=c["ms"], evals=c["evals"], missing=round(miss, 3), false=round(100 * bad / max(1, len(pts)), 3), broken=broken, drawn=len(pts))), flush=True)
main()
