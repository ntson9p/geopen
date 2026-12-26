"""Judges studies of functions against Arb: every column, arrow, limit, asymptote and fact of the table of variation.

wrong:   something in the table is not true
lost:    something is missing in it, like an asymptote
usage: cargo run --release --example judge -- studies < judge/cases.txt | python judge/studies.py"""
import json, math, multiprocessing, random, re, sys, time
from flint import arb, ctx
import algebra, limits, truth
from truth import UNKNOWN

PREC = 600
OO = arb("+inf")
class Late(Exception): pass
class Wrong(Exception): pass

def infinite(v): return not v.is_finite()
def same(a, b, tiny=None):
    if infinite(a) or infinite(b): return infinite(a) and infinite(b) and bool((a > 0) == (b > 0))
    return a.overlaps(b) or bool(abs(a - b) < (tiny * (1 + abs(a)) if tiny else arb(2) ** (-PREC * 3 // 4) * abs(a)))

class Number:
    """A number as it is shown: `v` with a possible error of `r`, and its formula"""
    def __init__(self, text, read):
        self.text, self.r, self.src = text, arb(0), None
        if text in ("+∞", "−∞", "∞"): self.v, self.src = OO if text != "−∞" else -OO, "oo" if text != "−∞" else "-oo"; return
        t = text.removeprefix("≈ ")
        if t not in read or len(read[t]) != 1: raise Wrong("cannot be read", text)
        self.src = read[t][0]
        self.v = algebra.value(self.src, arb(0))
        if self.v is None or self.v is UNKNOWN: raise Wrong("no number", text)
        if text.startswith("≈"):
            # Half a unit of the last of 12 decimals; zeros at the end are not written. A number has at most 14 digits.
            m = re.fullmatch(r"−?\d+(?:\.(\d+))?(?:·10(.*))?", t)
            if not m: raise Wrong("not a decimal number", text)
            power = int((m[2] or "0").translate(str.maketrans("⁻⁰¹²³⁴⁵⁶⁷⁸⁹", "-0123456789")))
            whole = len(re.match(r"−?(\d+)", t)[1])
            places = min(12, max(0, 14 - whole))
            # A few digits less: the others are not known, because the formula loses them.
            if places - 4 < len(m[1] or "") < places: places = len(m[1])
            self.r = arb(10) ** (power - places) * 0.5001
    @property
    def rough(self): return bool(self.r > 0)

class Study:
    def __init__(self, src, found, deadline):
        self.src, self.f, self.end = src, truth.ev(src), deadline
        self.s, self.read = found["study"], found["read"]
        self.k, self.zeros, self.slope = found["domain"][1], found["zeros"], found["slope"]
        self.domain = found["domain"][0]
        self.notes = []
        self.cols = self.s["columns"]
        self.xs = [self.number(c["x"]) for c in self.cols]
        self.last = len(self.cols) - 1
        self.rnd = random.Random(3)
    def number(self, t): return Number(t, self.read)
    def at(self, x):
        if time.time() > self.end: raise Late
        truth.WIDE = True
        try: return self.f(x)
        finally: truth.WIDE = False
    def place(self, x):
        """At a place like pi/2, where tan(x) has no value"""
        truth.ALIKE = True
        try: y = self.at(x)
        finally: truth.ALIKE = False
        return y
    def joined(self, i): return "left" not in self.cols[i] and "right" not in self.cols[i] and "y" in self.cols[i]
    def height(self, i, side):
        """Where the graph goes on the left (0) or right (1) of a column, if it is there"""
        c = self.cols[i]
        n = i - 1 if side == 0 else i
        if not 0 <= n < self.last or self.s["spans"][n] == "none": return None
        t = c["y"] if self.joined(i) else c.get(("left", "right")[side])
        if t is None: raise Wrong("no height", c["x"], side)
        return t

    def between(self, i, n=24):
        """Places between two columns, in their order, most of them near the ends"""
        a, b = self.xs[i], self.xs[i + 1]
        near = [arb(10) ** -k for k in (12, 7, 4, 2.5, 1.5)]
        def beside(p, s, most):
            r = [p.v + s * (p.r * 3 + d * most) for d in near]
            return r if s > 0 else r[::-1]
        if infinite(a.v) and infinite(b.v): return sorted((arb(s * 10 ** self.rnd.uniform(-3, 6)) for s in (-1, 1) for _ in range(n)), key=float)
        if infinite(a.v) or infinite(b.v):
            p, s = (b, -1) if infinite(a.v) else (a, 1)
            l = [p.v + s * (p.r * 3 + arb(10 ** e)) for e in sorted([-12, -7, -4] + [self.rnd.uniform(-3, 2) for _ in range(n)] + [self.rnd.uniform(2, 6) for _ in range(5)])]
            return l if s > 0 else l[::-1]
        w = b.v - a.v
        inner = [a.v + w * arb(t) for t in sorted(self.rnd.uniform(0.03, 0.97) for _ in range(n))]
        return sorted((x for x in beside(a, 1, w) + inner + beside(b, -1, w) if x > a.v + a.r and x < b.v - b.r), key=float)

    def columns(self):
        if any(not a.v - a.r < b.v + b.r for a, b in zip(self.xs, self.xs[1:])): raise Wrong("columns are not in their order")
        for i, (c, x) in enumerate(zip(self.cols, self.xs)):
            if infinite(x.v):
                if c["slope"] != "far" or "y" in c: raise Wrong("far out", c)
                continue
            y = self.place(x.v) if not x.rough else None
            if x.rough:
                # The place itself is somewhere between these two.
                near = [self.at(x.v + s * x.r) for s in (-1, -0.5, 0, 0.5, 1)]
                end = any(v is None for v in near)
                near = [v for v in near if v is not None and v is not UNKNOWN]
                if "y" in c and near:
                    n = self.number(c["y"])
                    a, b = min(map(float, near)), max(map(float, near))
                    # A root begins steeply.
                    w = 3 * (b - a) + (0.01 if end else 1e-9)
                    if not a - w * (1 + abs(a)) <= float(n.v) <= b + w * (1 + abs(b)): raise Wrong("height", c, a, b)
            elif y is UNKNOWN: self.notes.append("height not known to Arb")
            elif "y" not in c:
                if y is not None: raise Wrong("lost", "a value", c, float(y))
                if c["slope"] != "gap": raise Wrong("slope without a value", c)
            else:
                if y is None: raise Wrong("no value there", c)
                n = self.number(c["y"])
                if not (abs(y - n.v) <= n.r * 1.0001 if n.rough else same(y, n.v)): raise Wrong("height", c, float(y))
            self.steep(c, x, y)

    def steep(self, c, x, y):
        """What stands in the row of the derivative"""
        if "y" not in c: return
        if c["slope"] in ("gap", "far"): raise Wrong("slope", c)
        if x.rough:
            if c["slope"] == "0":
                d = x.r * 100
                v = [self.at(x.v + s * d) for s in (-1, 0, 1)]
                if None in v or UNKNOWN in v: return
                s, bend = (v[2] - v[0]) / (2 * d), abs(v[2] - 2 * v[1] + v[0]) / d
                if abs(s) > 1e-3 * (1 + bend) and abs(s) > 0.5 * bend and not self.turns(x): raise Wrong("slope is not 0", c, float(s))
            return
        if y is None or y is UNKNOWN: return
        def by(side, k):
            h = side * arb(2) ** -k
            v = self.at(x.v + h)
            return None if v is None or v is UNKNOWN else (v - y) / h
        ends = []
        for side in (-1, 1):
            v = [by(side, k) for k in (100, 130, 160)]
            if None in v: return
            # Rounding says more than the slope.
            if any(w.rad() > 1e-12 * (1 + abs(w)) for w in v): return
            small, large = (bool(abs(v[i]) * 2 ** 20 < abs(v[2 - i])) for i in (2, 0))
            ends.append(arb(0) if small or all(w == 0 for w in v) else v[2] if abs(v[0] - v[2]) < 1e-9 * abs(v[2]) else math.inf if large else None)
        if None in ends: return
        smooth = math.inf not in ends and bool(abs(ends[0] - ends[1]) <= 1e-9 * abs(ends[0]))
        zero = smooth and bool(ends[0] == 0)
        now = "none" if not smooth else "0" if zero else "any"
        if now != c["slope"]: raise Wrong("slope", now, c)
        self.notes.append("slope " + now)

    def turns(self, x):
        """Does the slope have both signs within the digits that are shown? 6^(x + 2) - cbrt(x - 9) turns twice within 10^-13 of 9."""
        v = [algebra.formula(self.slope, x.v + s * x.r / 2 ** k) for s in (-1, 1) for k in range(12)]
        v = [w for w in v if w is not None and w is not UNKNOWN]
        if not any(w > 0 for w in v) or not any(w < 0 for w in v): return False
        self.notes.append("turns within the digits")
        return True

    def arrows(self):
        for i, way in enumerate(self.s["spans"]):
            v = [(x, self.at(x)) for x in self.between(i)]
            if way == "none":
                if bad := [x for x, y in v if y is not None and y is not UNKNOWN]: raise Wrong("lost", "values", self.cols[i]["x"], float(bad[0]))
                continue
            if bad := [x for x, y in v if y is None]: raise Wrong("no values", self.cols[i]["x"], float(bad[0]))
            v = [(x, y) for x, y in v if y is not UNKNOWN]
            seen = 0
            for (a, p), (b, q) in zip(v, v[1:]):
                up = 0 if p.overlaps(q) else 1 if p < q else -1
                seen += up != 0
                if up and up != {"up": 1, "down": -1, "flat": 0}[way] and not (way == "flat" and same(p, q)): raise Wrong("does not go " + way, self.cols[i]["x"], float(a), float(b))
            self.notes.append(way if seen or way == "flat" else "arrow not known to Arb")

    def sides(self):
        """Where the function goes beside each column and far out"""
        for i, x in enumerate(self.xs):
            for side in (0, 1):
                t = self.height(i, side)
                if t is None: continue
                if t == "?": self.notes.append("limit ?"); continue
                n, s = self.number(t), 2 * side - 1
                if infinite(x.v): s = 1 if x.v > 0 else -1
                if x.rough:
                    v = [self.at(x.v + s * (x.r * 3 + d)) for d in (arb(10) ** -6, arb(10) ** -9, arb(0))]
                    if None in v or UNKNOWN in v: continue
                    if infinite(n.v):
                        if not (v[2] * n.v > 0 and abs(v[2]) > abs(v[0])): raise Wrong("limit", self.cols[i]["x"], t, float(v[2]))
                    elif abs(v[2] - n.v) > n.r + 0.6 * abs(v[0] - n.v) + 1e-6 * (1 + abs(n.v)): raise Wrong("limit", self.cols[i]["x"], t, float(v[2]))
                    continue
                self.goes(self.f, x, s, n, i)
    def goes(self, f, x, s, n, about):
        place = None if infinite(x.v) else truth.ev(x.src)
        try:
            for rows in limits.values(f, place, s, min(self.end, time.time() + 5)):
                bad, note = limits.verdict(rows, n.src, not n.rough)
                if not bad: break
        except limits.Late: self.notes.append("limit late"); return
        finally: ctx.prec = PREC
        if bad: raise Wrong("limit", about, n.text, bad)
        self.notes.append("limit " + (note or ""))

    def extrema(self):
        max_, min_ = ([[self.cols[i]["x"], self.cols[i]["y"]] for i in range(self.last + 1) if self.top(i) == d] for d in (1, -1))
        if not self.alike(self.s["max"], max_) or not self.alike(self.s["min"], min_): raise Wrong("extrema", self.s["max"], self.s["min"], max_, min_)
    def alike(self, a, b):
        """Are these the same numbers? One can be a formula and the other one a decimal number, where there is little room."""
        if len(a) != len(b): return False
        for p, q in zip(a, b):
            if isinstance(p, list):
                if not self.alike(p, q): return False
            elif p != q and not abs((m := self.number(p)).v - (n := self.number(q)).v) <= m.r + n.r + abs(n.v) * arb(10) ** -40: return False
        return True
    def ring(self):
        """Does the last column come before the first one again?"""
        whole = "period" in self.s and not self.s["ranged"] and self.joined(0) and self.joined(self.last)
        return whole and abs(self.xs[-1].v - self.xs[0].v - self.number(self.s["period"]).v) <= self.xs[0].r * 3 + arb(10) ** -40
    def top(self, i):
        """1 for a maximum, −1 for a minimum: seen from the values around it alone"""
        if "y" not in self.cols[i] or not self.joined(i): return 0
        if i in (0, self.last) and not self.ring(): return 0
        x, d = self.xs[i], []
        y = self.place(x.v) if not x.rough else self.at(x.v)
        for s in (-1, 1):
            n = i if s > 0 else i - 1
            n = {-1: self.last - 1, self.last: 0}.get(n, n)
            if self.s["spans"][n] == "none": return 0
            w = min([arb(1)] + [abs(self.xs[n + 1].v - self.xs[n].v)], key=float) if not infinite(self.xs[n].v) and not infinite(self.xs[n + 1].v) else arb(1)
            if x.rough and w * 1e-4 < x.r * 100: raise Late
            v = self.at(x.v + s * w * (1e-9 if not x.rough else 1e-4))
            if x.rough and y is None: raise Late
            if v is None or y is None: raise Wrong("no value there", self.cols[i])
            if v is UNKNOWN or y is UNKNOWN: raise Late
            d.append(0 if v.overlaps(y) else 1 if v < y else -1)
        return d[0] if d[0] == d[1] else 0

    def most(self):
        """The largest and the smallest value"""
        all_ = [(i, k, c[k]) for i, c in enumerate(self.cols) for k in ("left", "y", "right") if k in c]
        for key, s in (("largest", 1), ("smallest", -1)):
            said = self.s.get(key)
            if any(t == "?" for *_, t in all_):
                if said not in ("?", None): raise Wrong(key, "but a limit is not known", said)
                continue
            v = [(i, k, self.number(t)) for i, k, t in all_]
            best = limits.largest([n.v * s for *_, n in v])
            # Two that nobody can tell apart by these digits
            near = [n for *_, n in v if same(n.v * s, best, arb(10) ** -9)]
            if len(near) > 1 and any(n.rough for n in near):
                self.notes.append(key + " too close")
                continue
            top = [(i, k) for i, k, n in v if same(n.v * s, best)]
            at = [self.cols[i]["x"] for i, k in top if k == "y"]
            if said == "?": self.notes.append(key + " ?"); continue
            if infinite(best) or not at:
                if said is not None: raise Wrong(key, said, "but it is none")
                continue
            if said is None: raise Wrong("lost", key, at)
            # Everywhere, and not only in the columns
            y = self.number(said[0])
            if not same(y.v * s, best, arb(10) ** -9 if y.rough else arb(10) ** -40): raise Wrong(key, said, float(best))
            if not self.alike(said[1:], at): raise Wrong(key, "places", said, at)

    def asymptotes(self):
        said = self.s["lines"]
        wanted = [c["x"] for i, c in enumerate(self.cols) if not infinite(self.xs[i].v) and any(c.get(k) in ("+∞", "−∞") for k in ("left", "right"))]
        up = [re.split(r" = | (?=≈)", l["text"], maxsplit=1)[1] for l in said if l["kind"] == "vertical"]
        if not self.alike(up, wanted): raise Wrong("vertical asymptotes", up, wanted)
        for i, side, dir in ((0, "left", -1), (self.last, "right", 1)):
            if not infinite(self.xs[i].v): continue
            t = self.height(i, 1 if dir < 0 else 0)
            if t is None: continue
            here = [l for l in said if l.get("side") in (side, "both")]
            if len(here) > 1: raise Wrong("two asymptotes on one side", here)
            if here and here[0]["kind"] == "unknown": self.notes.append("asymptote ?"); continue
            if here:
                e = re.split(r" = | ≈ ", here[0]["text"], maxsplit=1)[1]
                if (e not in self.read): raise Wrong("cannot be read", here[0]["text"])
                line = self.read[e][0]
                rough = "≈" in here[0]["text"]
                if rough: self.notes.append("asymptote ≈")
                else: self.goes(truth.ev(f"({self.src}) - ({line})"), self.xs[i], dir, Number("0", {"0": ["0"]}), here[0]["text"])
                if (here[0]["kind"] == "horizontal") != (t not in ("+∞", "−∞", "?")): raise Wrong("asymptote", here[0], t)
                self.notes.append(here[0]["kind"])
            elif t not in ("+∞", "−∞", "?"):
                if self.s["spans"][0 if dir < 0 else -1] != "flat": raise Wrong("lost", "horizontal asymptote", t)
            elif t != "?" and (l := self.slanted(dir)): raise Wrong("lost", "oblique asymptote", l)
    def slanted(self, dir):
        """m and b of a line that the graph comes close to without being this line"""
        out = []
        for k in (30, 60, 90):
            x = dir * arb(10) ** k
            a, b, c = (self.at(j * x) for j in (1, 2, 3))
            if any(v is None or v is UNKNOWN for v in (a, b, c)): return None
            m, n = (b - a) / x, 2 * a - b
            if m.rad() > 1e-20 or n.rad() > 1e-5: return None
            out.append((m, n, 2 * b - a - c))
        (m, n, _), (p, q, _), (r, s, bend) = out
        if not (abs(p - r) < 1e-20 and abs(q - s) < 1e-15 and abs(n - s) < 1e-6 and abs(bend) < 1e-15) or abs(r) < 1e-10: return None
        # A line itself has no asymptote.
        x = dir * arb(10) ** 30
        if abs(self.at(x) - r * x - s) < arb(10) ** -70: return None
        return float(r), float(s)

    def parts(self):
        """The parts of the axis where it rises, falls, or stays the same"""
        for key, way in (("rising", "up"), ("falling", "down"), ("constant", "flat")):
            out = []
            for i, w in enumerate(self.s["spans"]):
                if w != way: continue
                if out and out[-1][1] == i and self.joined(i): out[-1][1] = i + 1
                else: out.append([i, i + 1])
            if [[self.cols[a]["x"], self.cols[b]["x"]] for a, b in out] != self.s[key]: raise Wrong(key, self.s[key])
        # Limits as a sentence
        n = sum(len([k for k in ("left", "right") if k in c]) - (c.get("left") is not None and c.get("left") == c.get("right")) for i, c in enumerate(self.cols) if not self.joined(i))
        if len(self.s["limits"]) != n: raise Wrong("limits", self.s["limits"], n)

    def where(self):
        """Domain, derivative, symmetry, period, and the value at 0"""
        lo, hi = (self.xs[0].v, self.xs[-1].v) if self.s["ranged"] else (arb(-12), arb(12))
        xs = [lo + (hi - lo) * arb(self.rnd.random()) for _ in range(70)]
        if not self.s["ranged"]: xs += [arb(s * 10 ** self.rnd.uniform(1, 5)) for s in (-1, 1) for _ in range(5)]
        for x in xs:
            y, d = self.at(x), algebra.said(self.domain, self.k, x)
            if y is not UNKNOWN and d is not None and d != (y is not None): raise Wrong("domain", float(x), "has no value" if y is None else "has a value")
            if y is None or y is UNKNOWN: continue
            z = algebra.slope(self.at, x, 1)
            r = algebra.formula(self.slope, x)
            if z is None or r is UNKNOWN: continue
            if r is None and abs(x) > 50 and z.contains(0):
                # cosh(x e^(-2x)) for x = -5000 is too large even for Arb.
                self.notes.append("too large for Arb")
                continue
            if r is None: raise Wrong("lost", "derivative", float(x))
            if not same(r, z, arb(10) ** -18): raise Wrong("derivative", float(x), float(r), float(z))
        def mirrored(g, what):
            seen = 0
            for x in xs[:60]:
                y, z = self.at(x), g(x)
                if y is UNKNOWN or z is UNKNOWN: continue
                if (y is None) != (z is None) or y is not None and not same(y, z, arb(10) ** -30): raise Wrong(what, float(x))
                seen += y is not None
            return seen
        if "axis" in self.s:
            a = self.number(self.s["axis"].split(" = ")[1]).v
            mirrored(lambda x: self.at(2 * a - x), "symmetry")
        if "center" in self.s:
            t = self.s["center"]
            if t not in self.read or len(self.read[t]) != 2: raise Wrong("cannot be read", t)
            a, b = (algebra.value(e, arb(0)) for e in self.read[t])
            mirrored(lambda x: v if (v := self.at(2 * a - x)) in (None, UNKNOWN) else 2 * b - v, "symmetry")
        if "axis" not in self.s and "center" not in self.s and "period" not in self.s and not self.s["ranged"]:
            for s, name in ((1, "even"), (-1, "odd")):
                v = [(self.at(x), self.at(-x)) for x in xs[:25]]
                if all(p is not UNKNOWN and q is not UNKNOWN and (p is None) == (q is None) and (p is None or same(p, s * q)) for p, q in v) and any(p is not None for p, _ in v): self.notes.append(name + " and not said")
        if "period" in self.s:
            p = self.number(self.s["period"]).v
            mirrored(lambda x: self.at(x + p), "period")
            for n in (2, 3, 5):
                try:
                    if mirrored(lambda x: self.at(x + p / n), "") < 4: continue
                except Wrong: continue
                # sin(2x)/sin(x)·sin(x) has gaps at kπ alone.
                gaps = [x.v for c, x in zip(self.cols, self.xs) if c["slope"] == "gap" and not x.rough]
                if any(self.place(x + p / n) not in (None, UNKNOWN) for x in gaps): continue
                if "flat" not in self.s["spans"]: raise Wrong("period is too long", self.s["period"], n)
            # A part without values at the end is not in the table.
            a, b = self.xs[0], self.xs[-1]
            rest = [self.at(b.v + b.r * 3 + (p - b.v + a.v - 6 * b.r) * arb(self.rnd.random())) for _ in range(9)] if abs(b.v - a.v - p) > a.r + b.r + arb(10) ** -40 else []
            if not self.s["ranged"] and (b.v - a.v > p + a.r + b.r + arb(10) ** -40 or any(y is not None and y is not UNKNOWN for y in rest)): raise Wrong("not one period", self.s["period"])
            self.notes.append("period")
        y = self.at(arb(0))
        inside = not self.s["ranged"] or bool(self.xs[0].v <= 0) and bool(self.xs[-1].v >= 0)
        if "start" in self.s:
            n = self.number(self.s["start"])
            if y is None or y is not UNKNOWN and not (abs(y - n.v) <= n.r * 1.0001 if n.rough else same(y, n.v)): raise Wrong("value at 0", self.s["start"])
        elif y is not None and y is not UNKNOWN and inside: raise Wrong("lost", "value at 0", float(y))
    def roots(self):
        if self.zeros is None: self.notes.append("zeros ?"); return
        t, k = self.zeros
        lo, hi = (float(self.xs[0].v), float(self.xs[-1].v)) if self.s["ranged"] else (None, None)
        xs = sorted(self.rnd.uniform(-10, 10) if lo is None else self.rnd.uniform(lo, hi) for _ in range(70))
        case = algebra.Case(self.src)
        r = algebra.solutions(case, t, k, "≡", lambda x: arb(0), lo and arb(lo), hi and arb(hi), xs)
        if r: raise Wrong("zeros", *r)

def judge(case):
    global PREC
    # Some have zeros as close to a gap as 10^-2000.
    PREC = 14000 if re.search(r"10\^\(-\d|0\.01|/ln|[+-]\d{2}", case["f"]) else 600
    ctx.prec = PREC
    algebra.MEMO.clear()
    bad, notes, deadline = [], [], time.time() + 60
    for src, found, ms in case["all"]:
        if isinstance(found, list): notes.append(found[1]); continue
        notes.append("studied")
        s = None
        try:
            s = Study(case["f"], found, deadline)
            for part in (s.columns, s.arrows, s.sides, s.extrema, s.most, s.asymptotes, s.parts, s.where, s.roots):
                try: part()
                except Wrong as w: bad.append((src, part.__name__, *w.args))
                except (Late, algebra.Late): notes.append("late")
        except Wrong as w: bad.append((src, *w.args))
        if s: notes.extend(s.notes)
    return case, bad, notes

if __name__ == "__main__":
    cases = json.loads(sys.stdin.read())
    with multiprocessing.Pool() as pool: results = pool.map(judge, cases, chunksize=2)
    count = {}
    for c, bad, notes in results:
        for n in notes: count[n] = count.get(n, 0) + 1
        for b in bad[:3]: print("WRONG ", c["f"], *b)
    ms = sorted((a[2], c["f"], a[0]) for c in cases for a in c["all"])
    wrong = sum(bool(b) for _, b, _ in results)
    print(f"{len(cases)} functions, {wrong} with something wrong; {dict(sorted(count.items()))}; median {ms[len(ms) // 2][0]} ms, slowest {ms[-1][0]} ms: {ms[-1][2]} of {ms[-1][1]}")
    sys.exit(wrong > 0)
