"""Judges pictures of graphs against Arb.

missing: percent of the points of the true graph further than 1 px from everything drawn
false:   percent of the drawn points further than 1 px from the true graph
broken:  drawn points that are not numbers
marks:   circles and dots that are wrong although they were called certain, and places with a simple coordinate where one is missing
Only what was drawn as certain counts as wrong.
usage: cargo run --release --example judge -- graphs < judge/cases.txt | python judge/graphs.py"""
import json, math, multiprocessing, random, sys, time
from fractions import Fraction
import numpy as np
from flint import arb, ctx
import truth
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
    # Right beside a simple place, a graph can climb steeply, or have a tip: closer than any number of the machine
    for q in {Fraction(q).limit_denominator(10 ** 9) for q in rs if abs(q - X0 - px / sx) * sx <= LIMIT}:
        for s in (-1, 1):
            last = None
            for k in [*range(1, 40), 100, 1000, 10000, 100000, 1000000]:
                y = value(g(place(q) + arb(s) / arb(sx) * arb(10) ** -k))
                y = None if y is None else (Y1 - y) * sy - py
                if y is not None and (abs(y) <= LIMIT or last is not None and last * y < 0): return True
                last = y
    G = lambda q: value(g(arb(X0) + q / arb(sx)))
    for N in (6, 80, 900):
        prev, most, last = None, (0, 0, 0), None
        for i in range(N + 1):
            qx = px + 2.0 * LIMIT * (i / N - 0.5)
            y = G(arb(qx))
            if (y is None) != (prev is None) and i and edge(G, c, sx, sy, py, *map(arb, (qx, prev[0]) if y is None else (qx - 2 * LIMIT / N, qx))): return True
            if y is None: prev = last = None; continue
            qy = (Y1 - y) * sy
            if abs(qy - py) <= LIMIT: return True
            # The graph passes between two neighbours, unless it jumps there
            if prev is not None and (prev[1] - py) * (qy - py) < 0:
                lo, hi = arb(prev[0]), arb(qx)
                for _ in range(200):
                    mx = arb(((lo + hi) / 2).mid()); my = G(mx)
                    if my is None: break
                    my = (Y1 - my) * sy
                    if abs(my - py) <= LIMIT: return True
                    if (my - py) * (prev[1] - py) < 0: hi = mx
                    else: lo = mx
            # A tip between two neighbours, like that of |ln(x) + 9|
            if last is not None and abs(prev[1] - py) < min(abs(last[1] - py), abs(qy - py)) and tip(G, sy, Y1, py, last[0], qx): return True
            if prev is not None: most = max(most, (abs(qy - prev[1]), prev[0], qx))
            last, prev = prev, (qx, qy)
    if most[0] > 4 * LIMIT and steep(G, sy, Y1, py, *map(arb, most[1:])): return True
    return spike(G, sy, Y1, py, arb(px - LIMIT), arb(px + LIMIT)) or slow(g, c, sx, sy, px, py) or thin(g, c, sx, sy, px, py)

def thin(g, c, sx, sy, px, py):
    """|ln(x - 2) + 20| comes down to 0 and climbs again within 10^-7 of the pole at 2."""
    X0, Y1 = c["view"][0], c["view"][3]
    for q in {Fraction(X0 + px / sx).limit_denominator(n) for n in (1, 10, 100, 1000)}:
        if abs(float(q) - X0 - px / sx) * sx > LIMIT: continue
        for s in (-1, 1):
            def off(k):
                y = value(g(place(q) + arb(s) / arb(sx) * arb(10) ** -k))
                return None if y is None else (Y1 - y) * sy - py
            v = [off(k) for k in range(1, 40)]
            for i in range(1, 38):
                if None in v[i - 1:i + 2] or abs(v[i]) > min(abs(v[i - 1]), abs(v[i + 1])): continue
                a, b = arb(i), arb(i + 2)
                for _ in range(40):
                    u, w = (2 * a + b) / 3, (a + 2 * b) / 3
                    p, r = off(u), off(w)
                    if p is None or r is None: break
                    if min(abs(p), abs(r)) <= LIMIT or p * r < 0: return True
                    if abs(p) < abs(r): b = w
                    else: a = u
    return False

def slow(g, c, sx, sy, px, py):
    """ln(20 x + 1) / 400 gets to -15 at a distance of e^-6000 from -0.05, and ln(-ln(x)) to 16 at e^-e^16."""
    if "ln" not in c["f"] and "log" not in c["f"]: return False
    X0, Y1 = c["view"][0], c["view"][3]
    ctx.prec = 14000
    try:
        for q in {Fraction(X0 + px / sx).limit_denominator(n) for n in (1, 10, 100, 1000)}:
            if abs(float(q) - X0 - px / sx) * sx > LIMIT: continue
            for s in (-1, 1):
                v = [value(g(place(q) + s * arb(10) ** -k)) for k in (40, 400, 4000)]
                if None in v or abs(v[1] - v[0]) < 1e-20 * (1 + abs(v[0])) or (v[2] - v[1]) / (v[1] - v[0]) < .5: continue
                # It goes on like that, so it passes everything beyond the first value.
                if ((Y1 - v[0]) * sy - py) * (v[2] - v[1]) > 0: return True
        return False
    finally: ctx.prec = 256

def spike(G, sy, Y1, py, lo, hi):
    """10^11 - 1/x crosses everything within 10^-11, right beside a pole that nothing shows from afar but its bend."""
    for _ in range(40):
        x = [arb((lo + (hi - lo) * i / 40).mid()) for i in range(41)]
        y = [G(v) for v in x]
        if None in y: return False
        for i in range(40):
            if ((Y1 - y[i]) * sy - py) * ((Y1 - y[i + 1]) * sy - py) < 0 and passes(G, sy, Y1, py, x[i], x[i + 1]): return True
        d = y
        for _ in range(4): d = [b - a for a, b in zip(d, d[1:])]
        k = max(range(len(d)), key=lambda i: abs(d[i]))
        lo, hi = x[k], x[k + 4]
    return False

def tip(G, sy, Y1, py, lo, hi):
    """Does the graph come close to the height py between two places, where it comes closer and goes away again?"""
    far = lambda x: 1e300 if (y := G(arb(x.mid()))) is None else abs((Y1 - y) * sy - py)
    lo, hi = arb(lo), arb(hi)
    for _ in range(160):
        p, q = lo + (hi - lo) / 3, hi - (hi - lo) / 3
        a, b = far(p), far(q)
        if min(a, b) <= LIMIT: return True
        if a < b: hi = q
        else: lo = p
    return False

def passes(G, sy, Y1, py, lo, hi):
    """Does the graph pass the height py between two places, one above and one below it, and does not jump there?"""
    a = (Y1 - G(lo)) * sy - py
    for _ in range(200):
        m = arb(((lo + hi) / 2).mid())
        y = G(m)
        if y is None: return False
        y = (Y1 - y) * sy - py
        if abs(y) <= LIMIT: return True
        if a * y < 0: hi = m
        else: lo, a = m, y
    return False

def steep(G, sy, Y1, py, lo, hi):
    """Beside a pole at a place like 2 pi, the graph climbs between two neighbours: does it pass the height py there?"""
    h = lambda x: None if (y := G(x)) is None else (Y1 - y) * sy - py
    a, b = h(lo), h(hi)
    if a * b < 0: return False
    for _ in range(200):
        m = arb(((lo + hi) / 2).mid())
        y = h(m)
        if y is None: return False
        if a * y < 0: return passes(G, sy, Y1, py, lo, m) or passes(G, sy, Y1, py, m, hi)
        if abs(y - a) > abs(b - y): hi, b = m, y
        else: lo, a = m, y
    return False

def edge(G, c, sx, sy, py, void, some):
    """At an edge of the domain, the graph can climb steeply right beside it: does it pass the height py there?"""
    X0, X1, Y0, Y1 = c["view"]
    far, far2, was = [], [], None if (y := G(some)) is None else (Y1 - y) * sy
    for i in range(200):
        if i % 40 == 0 and was is not None: far2.append(was)
        m = arb(((void + some) / 2).mid())
        y = G(m)
        if y is None: void = m; continue
        some, y = m, (Y1 - y) * sy
        if abs(y - py) <= LIMIT or was is not None and (y - py) * (was - py) <= 0: return True
        was = y
        if i in range(0, 200, 40) or i > 190: far.append(y)
    if len(far) < 3: return False
    # Something like ln(x) + 10^27 comes down to this height, but so close to the edge that nothing can show it.
    if max(map(abs, far)) > 1e14: return True
    # Something like ln(x) or 1 / ln(x) is still on the way there, and gets closer to the edge than any number here can.
    # Its goal is a limit that the engine has found, which is judged as a mark, or infinity.
    steps = [b - a for a, b in zip(far, far[1:])]
    if not (all(d > 0 for d in steps) or all(d < 0 for d in steps)): return False
    up = steps[0] > 0
    goals = [(Y1 - m[1]) * sy for m in c["marks"] if abs((m[0] - X0) * sx - float(some)) <= LIMIT]
    # The steps of ln(x) stay as long as they are, those of 1 / ln(x) get shorter.
    long = [abs(b - a) for a, b in zip(far2[2:], far2[3:])]
    if (abs(far[-1] - far[len(far) // 2]) > 5 or len(long) == 2 and long[1] > max(1, .8 * long[0])) and not goals: goals = [1e300 if up else -1e300]
    return any((py - far[-1]) * (h + (1 if up else -1) * LIMIT - py) >= 0 for h in goals)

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
        # Not simply powers of 10: a wave could be at the same height at both.
        raw = [g(place(q) + s * arb(k).sqrt() * arb(10) ** -k) for k in (30, 41, 67)]
        near = [value(y) for y in raw]
        if UNKNOWN in raw: out.append("?")
        elif None in near: out.append(None)
        elif abs(near[1]) > 1e15 and abs(near[1]) > abs(near[0]): out.append("pole")
        elif max(near) - min(near) > 1e-9 * (1 + abs(near[1])): out.append("?")
        # 0/sin(1/x) has gaps as close to 0 as you like, and the marks of a crowd are left out.
        elif any(value(g(place(q) + s / (arb.pi() / w * (10 ** 15 + 1)))) in (None, UNKNOWN) for w in (1, 2)): out.append("?")
        # Like ln(x) / 10^15: it does not come to rest, even if it has not moved far yet.
        elif abs(raw[1] - raw[0]) > 0 and abs(raw[2] - raw[1]) > abs(raw[1] - raw[0]) / 2: out.append("?")
        else: out.append(near[1])
    y = g(place(q))
    return "?" if y is UNKNOWN else value(y), out

def creeps(g, x, y):
    """Beside the end of the domain near x, 1 / (ln(sin(x)) + 7) gets to 0 more slowly than can be seen with a few digits."""
    ctx.prec = 1200
    try:
        d = 1e-10 * (1 + abs(x))
        for s in (-1, 1):
            some, void = arb(x + s * d), arb(x - s * d)
            if value(g(some)) is None or value(g(void)) is not None: continue
            for _ in range(1150):
                m = arb(((some + void) / 2).mid())
                if value(g(m)) is None: void = m
                else: some = m
            v = [value(g(void + s * arb(10) ** -k)) for k in (20, 80, 300)]
            if None not in v and abs(v[2] - y) < .5 * abs(v[1] - y) < .25 * abs(v[0] - y): return True
        return False
    finally: ctx.prec = 256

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
            on = lambda v: close(v[2], y, 2) or None not in v and ( abs(v[2] - y) < .8 * abs(v[1] - y) < .7 * abs(v[0] - y))
            # A value at the place alone, like sign(cos(x)) at pi/2: one that is passed on the way from the left to the right
            step = lambda: None not in v[0] + v[1] and v[0][2] < y < v[1][2] or v[0][2] > y > v[1][2]
            # The same for sign(x^2 - 2)^2: whether the sign is 0 there cannot be seen from nearby.
            # Or for ceil((ln(x) - 1)^2) at e, and for a single point like that of (sqrt(sin(x)) x)^(1/3) at -pi.
            if not open_ and (any(w in c["f"] for w in ("sign", "ceil", "floor", "round")) or v == [[None] * 3] * 2) and g(arb(x, 1e-15 * (1 + abs(x)))) is UNKNOWN: continue
            # floor(cos(cos(x))) is 1 at pi/2 alone, but nobody can tell from 16 digits up to 1e-8.
            w = arb.pi() * round(x * 12 / math.pi) / 12
            if not open_ and abs(w - x) < 1e-8 * (1 + abs(x)):
                truth.ALIKE = True
                try: alone = close(value(g(w)), y, 2)
                finally: truth.ALIKE = False
                if alone: continue
            if not (any(map(on, v)) or creeps(g, x, y) or not open_ and (close(value(g(arb(x))), y, 2) or "sign" in c["f"] and step())): bad.append(("wrong", x, y, open_))
            continue
        here, lim = sides(g, q)
        if here == "?" or "?" in lim: continue
        if open_ and (close(here, y, .1) or not any(close(l, y) for l in lim)) or not open_ and not close(here, y): bad.append(("wrong", x, y, open_))
    # Every place with a simple coordinate
    want = []
    steps = any(f in c["f"] for f in ("floor", "ceil", "round", "sign", "If", "min", "max"))
    def jumps(x):
        """How many jumps are around, as far as can be seen"""
        v = [value(g(arb(x + (i - 200) * 0.13 / sx))) for i in range(401)]
        d = [abs(a - b) * sy for a, b in zip(v, v[1:]) if a is not None and b is not None]
        usual = sorted(d)[len(d) // 2] if d else 0
        return sum(e > .5 + 8 * usual for e in d)
    for q in sorted({Fraction(k, n) for n in (1, 2, 3, 5, 10) if (X1 - X0) * n < 1000 for k in range(int(X0 * n), int(X1 * n) + 1)}):
        x = float(q)
        if not X0 < x < X1: continue
        y = g(place(q))
        if y is not UNKNOWN and y is not None and all((v := value(g(place(q) + s * arb(10) ** -12))) is not None and abs(v - float(y)) < 1e-6 for s in (-1, 1)): continue
        here, lim = sides(g, q)
        if here == "?" or "?" in lim: continue
        # tan(acos(0)) has no value, but only because acos(0) is exactly pi/2, which the engine cannot know.
        if here is None and "tan(acos" in c["f"]: continue
        w = [(l, 1) for l in lim if isinstance(l, float) and not close(l, here, .5)]
        if here is not None and (w or "pole" in lim or lim == [None, None]): w.append((here, 0))
        if w: want.append((x, w))
    for i, (x, w) in enumerate(want):
        for y, o in w:
            if not Y0 < y < Y1 or any(abs(m[0] - x) * sx < .5 and close(m[1], y) and (m[2] == o or not m[3]) for m in marks): continue
            # Marks that are too close together are left out.
            crowd = [p for p, _ in want[max(0, i - 2):i + 3] if abs(p - x) * sx < 26] + [m[0] for m in marks if abs(m[0] - x) * sx < 26]
            if len({round(p, 9) for p in crowd}) < 3 and not any(abs(b[0] - x) * sx < 30 for b in c["bands"]) and not (steps and jumps(x) + (0 if any(o == 0 for _, o in w) else 1) + ("/" in c["f"]) > 2): bad.append(("lost", x, y, o))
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
    bad = n = dark = 0
    for p in pts[:1200]:
        n += 1
        if near_graph(g, c, sx, sy, *p): continue
        # Of ceil(x^(-1) x), Arb knows no value at all.
        if all(g(arb(X0 + (p[0] + k * LIMIT / 9) / sx)) is UNKNOWN for k in range(-9, 10)): dark += 1
        else: bad += 1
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
