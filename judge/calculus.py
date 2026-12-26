"""Judges zeros, extrema, inflection points and integrals against Arb.

wrong: called certain, but not one
lost:  there is one, but it is missing in a list that was called complete
usage: cargo run --release --example judge -- calculus < judge/cases.txt | python judge/calculus.py"""
import json, math, multiprocessing, random, sys, time
from fractions import Fraction
from flint import arb, ctx
import truth
from truth import ev, UNKNOWN
NAME = ["zero", "extremum", "inflection point"]

class Late(Exception): pass

class Truth:
    def __init__(self, src, end):
        self.f, self.end, self.memo = ev(src), end, {}
    def raw(self, x):
        if time.time() > self.end: raise Late
        y = self.f(x)
        return None if y is None or y is UNKNOWN else y
    def step(self, x):
        """Much smaller than the place itself: sqrt(x) - 10^-40 is 0 at 10^-80."""
        return min(arb(2) ** -160, abs(arb(arb(x).mid())) * arb(2) ** -100) if x != 0 and ctx.prec > 600 else arb(2) ** -160
    def at(self, x, d):
        """The function or a derivative of it, as a difference with a very small step"""
        if d == 0: return self.raw(x)
        h = self.step(x)
        p, m = self.raw(x + h), self.raw(x - h)
        if p is None or m is None: return None
        if d == 1: return (p - m) / (2 * h)
        y = self.raw(x)
        return None if y is None else (p - 2 * y + m) / (h * h)
    def sign(self, x, d):
        y = self.at(x, d)
        # Beside a corner the difference is not a derivative.
        least = arb(0) if d == 0 else abs(self.raw(x + self.step(x))) * arb(2) ** (400 - ctx.prec) if y is not None else None
        return None if y is None else 1 if y > least else -1 if y < -least else 0

def continuous(t, x, w, closer=arb(1e-6)):
    """No jump or pole between two places that close together"""
    v = [t.raw(x + s * w * e) for e in (arb(1), closer) for s in (-1, 1)]
    if None in v: return False
    # Values too large for numbers of the machine
    most = max(abs(w) for w in v)
    if most > 1e300: v = [w / most for w in v]
    a, b = (abs(float(v[0] - v[1])), abs(float(v[2] - v[3])))
    if not b < float("inf"): return False
    return b <= 1e-3 * (1 + abs(float(v[3]))) and b <= a + 1e-15

def hidden(t, q):
    """Is there a zero right beside q, like that of ln(x) + 1000 at e^-1000? On which side, and with how many zeros behind the point"""
    ctx.prec = 12000
    try:
        for s in (-1, 1):
            f = lambda k: t.raw(arb(q.numerator) / q.denominator + s * (-arb(k) * arb(10).log()).exp())
            last = None
            for k in (4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048):
                y = f(k)
                if last is not None and y is not None and y * last[1] < 0:
                    l, r = arb(last[0]), arb(k)
                    for _ in range(2500):
                        m = (l + r) / 2
                        if (z := f(m)) is None: break
                        if z * y < 0: l = m
                        else: r = m
                    else:
                        truth.HUGE = False
                        f(m)
                        # 1/tan(1/x) has no value where tan(1/x) has none, and x/tan(1/x) has poles with small values beside them.
                        if abs(z) < 1e-6 and not truth.HUGE and (w := f(m + arb(2) ** -1200)) is not None and abs(z) < abs(w): return s, float(m)
                last = None if y is None else (k, y)
    finally: ctx.prec = 700

def judge(c):
    ctx.prec = 700
    a, b = c["view"][:2]
    t, bad, notes = Truth(c["f"], time.time() + 9), [], []
    rnd = random.Random(3)
    try:
        xs = sorted(a + (b - a) * (i + rnd.random()) / 800 for i in range(800))
        for d, (spots, all_, flat) in enumerate(c["spots"]):
            for x, sure, lo, hi in spots:
                if not sure: notes.append("unsure"); continue
                near = min((abs(x - y) for y, *_ in spots if y != x), default=1)
                # Places are known to about 1e-10. Of several that are closer together none can be told from the others: cos(ln(x))
                if near < 1e-10: notes.append("close together"); continue
                e = arb(max(min(1e-9 * (1e-3 * (b - a) + abs(x)), 1e-3 * near, 1e-3 * abs(x) or 1), 1e-15 * abs(x)))
                X = arb(str(x)) if len(repr(x)) < 16 else arb(x)
                l, r = t.sign(X - e, d), t.sign(X + e, d)
                if d > 0:
                    # The domain or the next place can be very close: cos(ln(x)) near 0
                    for _ in range(4):
                        if l is not None and r is not None and l * r < 0 or float(e) < 3e-15 * abs(x): break
                        e /= 30
                        l, r = t.sign(X - e, d), t.sign(X + e, d)
                    if 0 in (l, r):
                        # tanh(-450) is -1 up to 390 digits.
                        for more in (4000, 40000, 1000000):
                            ctx.prec = more
                            l, r = t.sign(X - e, d), t.sign(X + e, d)
                            if 0 not in (l, r): break
                        ctx.prec = 700
                    # min(x, 0.25) - x is a ball around 0 for x < 0.25.
                    if UNKNOWN in [t.f(X + s * e * w) for s in (-1, 1) for w in (arb(1), arb(10) ** -60)]: notes.append("open"); continue
                    # min(cos(x), 10^x) turns in both directions within a few numbers of the machine.
                    if l is not None and r is not None and l * r > 0 and {-1, 1} <= {t.sign(X * (1 + k * arb(2) ** -53), d) for k in range(-40, 41)}: notes.append("close together"); continue
                    # Known to 1e-10, but not better, because its slope is too large for the numbers of the machine right beside 0
                    if hi - lo < 1e-10 and hi - lo > 1e-3 * abs(x) and (t.sign(arb(lo), d) or 0) * (t.sign(arb(hi), d) or 0) < 0: notes.append("wide"); continue
                    if l is None or r is None or l * r >= 0 or not continuous(t, X, e, arb(10) ** -60): bad.append(("wrong", NAME[d], x, l, r))
                    continue
                y = t.raw(X)
                if y is not None and y == 0: continue
                # No calculation with 16 digits tells more about where ln(x^2 + 1) is 1e-11. But it has to be in there.
                # The program promises places to 1e-10, and this proves that there is a zero between the two ends.
                if hi - lo <= 1e-10 * (1 + abs(x)):
                    p, q = (arb(v) * (1 + s * arb(2) ** -50) for v, s in ((lo, -1 if lo > 0 else 1), (hi, 1 if hi > 0 else -1)))
                    if (t.sign(p, 0) or 0) * (t.sign(q, 0) or 0) < 0 and continuous(t, (p + q) / 2, (q - p) / 2, arb(10) ** -60): continue
                    # The end of a root: values on one side only, and 0 at the end itself
                    if (t.f(p) is None) != (t.f(q) is None):
                        if t.f(p) is not None: p, q = q, p
                        for _ in range(400):
                            m = arb(((p + q) / 2).mid())
                            if t.f(m) is None: p = m
                            else: q = m
                        if (v := t.raw(q)) is not None and abs(v) < 1e-20: continue
                # sign(cos(x)) is 0 at pi/2, but that cannot be seen from a number nearby. sqrt(cos(x) - 1) has values only at
                # 2 pi, 4 pi, ... No number is one of them.
                if t.f(arb(x, 1e-13 * abs(x))) is UNKNOWN and (any(w in c["f"] for w in ("sign", "ceil", "floor", "round")) or l is None and r is None): continue
                # At an end of the domain perhaps only one side has values.
                near = [v for v in (t.raw(X + s * min(abs(X) * arb(2) ** -49, e / 1000)) for s in (-1, 0, 1)) if v is not None]
                far = [v for v in (t.raw(X - e), t.raw(X + e)) if v is not None]
                if not near or not any(v == 0 for v in near) and (not far or min(abs(float(v)) for v in near) > .5 * max(abs(float(v)) for v in far)): bad.append(("wrong", NAME[d], x, near and float(near[0]), far and float(far[0])))
            if flat:
                low = lambda x: (y := t.raw(x)) is not None and abs(y) < 1e-12
                # tanh(x) - 1 is so close to 0 from 19 on that nobody can tell with 16 digits whether its square root has values.
                # "Unproven" is an honest answer then.
                if not all_ and all(t.raw(arb(x)) is None for x in xs): notes.append("without values"); continue
                # A short piece can lie between the places looked at so far.
                fine = (a + (b - a) * (i + .5) / 40000 for i in range(40000))
                # Or right beside a whole number: round(10^4 sqrt(x)) is 0 up to 10^-9.
                beside = (n + s * 10.0 ** -k for n in range(math.ceil(a), math.floor(b) + 1) for s in (-1, 1) for k in range(3, 14))
                if not any(low(arb(x)) and low(arb(x) + e) and low(arb(x) - e) for l, e in ((xs, 1e-9), (fine, 1e-9), (beside, 1e-15)) for x in l): bad.append(("wrong", "flat"))
                continue
            if not all_: notes.append("incomplete"); continue
            s = [t.sign(arb(x), d) for x in xs]
            known = [x for x, *_ in spots]
            def listed(z):
                """Is this place among them? Beside 0, ln(x^2 + 1) has only a few digits for the machine: then the place is one that was
                only measured, and the true one has to lie within its small interval."""
                z = float(z)
                return any(abs(z - x) <= 1e-7 * (1e-3 * (b - a) + abs(x)) or not sure and lo <= z <= hi and hi - lo <= 1e-5 * abs(x) for x, sure, lo, hi in spots)
            def seek(l, r):
                """The place between l and r where the sign changes"""
                p = t.sign(l, d)
                for _ in range(90):
                    m = arb(((l + r) / 2).mid())
                    q = t.sign(m, d)
                    # exp(-1/x^2) is closer to 0 than these differences can tell.
                    if q is None or q == 0 and d > 0: return None
                    if q == p: l = m
                    else: r = m
                return r
            def missing(z):
                """1/tan(x) is no zero where tan(x) has no value, and a missing point is no extremum."""
                truth.HUGE = False
                if (y := t.raw(z)) is None or truth.HUGE or (r := t.raw(arb(str(round(float(z), 9))))) is None: return True
                # sin(x)/sin(x) has no value at pi. No number is pi, so it is asked for itself.
                w = arb.pi() * round(float(z) * 24 / math.pi) / 24
                if abs(float(z - w)) < 1e-12 and t.raw(w) is None: return True
                # 1/ln((3x + 4)^2) comes close to 0 at -4/3, where the logarithm has no value.
                w = arb(round(float(z) * 60)) / 60
                if abs(float(z - w)) < 1e-12 and (t.f(w) is None or t.f(w) is UNKNOWN): return True
                # ln(abs(tan(x) - 2)) grows without end, and no slower the closer it gets.
                near = [t.raw(z + arb(10) ** -k) for k in (12, 18, 24)]
                if None not in near and abs(near[1] - near[2]) > 0.9 * abs(near[0] - near[1]) and abs(near[0] - near[1]) > 1e-6: return True
                # Or one that lies somewhere else, like 0 for sign(x^2) + x^4
                return abs(float(z) - round(float(z), 9)) < 1e-15 and abs(float(y - r)) > 1e-6
            for i in range(len(xs) - 1):
                if s[i] is None or s[i + 1] is None or s[i] * s[i + 1] >= 0: continue
                z = seek(arb(xs[i]), arb(xs[i + 1]))
                if z is None or not continuous(t, z, arb(1e-12 * min(1, abs(float(z)) + 1e-6))): continue
                # 1/sin(sinh(x^2)) has more poles there than anybody can tell apart, but its value is never close to 0.
                if d == 0 and not ((y := t.raw(z)) is not None and abs(float(y)) < 1e-6): continue
                if d == 2 and not (abs(float(t.at(z - arb(10) ** -15, 1) - t.at(z + arb(10) ** -15, 1))) < 1e-6): continue
                if missing(z): continue
                if not listed(z): bad.append(("lost", NAME[d], float(z)))
            if d == 0:
                for q in {Fraction(n, m) for m in (1, 2, 3) for n in range(math.ceil(a * m), math.floor(b * m) + 1)} if b - a < 40 else ():
                    if not any(abs(float(q) - x) <= 1e-7 for x in known) and (z := hidden(t, q)) and not any(abs(float(q) + z[0] * 10 ** -z[1] - x) <= 1e-9 for x in known): bad.append(("lost", "beside", float(q), *z))
                # Zeros where the graph only touches the axis
                v = [None if (y := t.raw(arb(x))) is None else abs(float(y)) for x in xs]
                for i in range(1, len(xs) - 1):
                    if None in v[i - 1:i + 2] or not (0 < v[i] <= v[i - 1] and v[i] <= v[i + 1]) or s[i - 1] * s[i + 1] < 0 or v[i] > 1e-2: continue
                    l, r = arb(xs[i - 1]), arb(xs[i + 1])
                    for _ in range(120):
                        p, q = l + (r - l) / 3, r - (r - l) / 3
                        p, q = arb(p.mid()), arb(q.mid())
                        u, w = t.raw(p), t.raw(q)
                        if u is None or w is None: break
                        if abs(u) < abs(w): r = q
                        else: l = p
                    y = t.raw(l)
                    # exp(1/x) comes close to 0 on one side only
                    beside = [t.raw(l + s * arb(10) ** -12) for s in (-1, 1)]
                    if y is not None and None not in beside and max(abs(v) for v in beside) < 1e-3 and abs(float(y)) < min([1e-30] + [abs(float(v)) for v in beside]) and not missing(l) and not listed(l): bad.append(("lost", "touching zero", float(l)))
        ctx.prec = 128
        v, n = c["integral"], 4000
        x = [a + arb(b - a) * (2 * i + 1) / (2 * n) for i in range(n)]
        y = [t.raw(p) for p in x]
        # round(|x| + x) for x < 0: Arb cannot tell on which side of 0 a ball around it lies.
        unknown = any(q is None and t.f(p) is UNKNOWN for p, q in zip(x, y))
        if v is None: notes.append("no integral" + (" ?" if None not in y and abs(sum(map(float, y)) / n - sum(map(float, y[1::3])) / len(y[1::3])) < 1e-3 * sum(abs(float(p)) for p in y) / n else ""))
        elif unknown: notes.append("open")
        elif None in y and sum(p is None for p in y) > 1: bad.append(("wrong", "integral over a gap", v))
        else:
            y = [0.0 if p is None else float(p) for p in y]
            s, h = sum(y) * (b - a) / n, (b - a) / n
            # The sum over all steps is too small for a single step beside the end.
            # And 1/x^2 is much larger at the end than in the middle of the first step.
            z = [0.0 if (p := t.raw(arb(e))) is None else float(p) for e in (a, b)]
            rough = h * (sum(abs(p - q) for p, q in zip([z[0]] + y, y + [z[1]])) + max(map(abs, y))) + 1e-12
            if max(map(abs, y)) < 1e4 and not v[0] - 2 * rough <= s <= v[1] + 2 * rough: bad.append(("wrong", "integral", v, s, rough))
            # More exactly where the function is smooth: three rules that agree
            def gauss(m, part):
                w = [(-0.9061798459386640, 0.2369268850561891), (-0.5384693101056831, 0.4786286704993665), (0.0, 0.5688888888888889), (0.5384693101056831, 0.4786286704993665), (0.9061798459386640, 0.2369268850561891)]
                # Two parts, never the same ones: all rules agree on a wrong value if two jumps lie symmetrically, or if a
                # corner is right where the parts meet.
                c, z = a + part * (b - a), []
                for l, r, n in ((a, c, m // 3), (c, b, m - m // 3)):
                    k = (r - l) / n / 2
                    z += [(w1 * k, t.raw(arb(l + (2 * i + 1) * k + k * x1))) for i in range(n) for x1, w1 in w]
                return None if any(p is None for _, p in z) else sum(w1 * float(p) for w1, p in z)
            p, q, r = gauss(100, 0.382), gauss(170, 0.291), gauss(233, 0.443)
            if None not in (p, q, r) and max(abs(p - q), abs(q - r)) < 1e-13 * (1 + abs(p)):
                notes.append("exact")
                if not v[0] - 1e-11 * (1 + abs(p)) <= q <= v[1] + 1e-11 * (1 + abs(p)): bad.append(("wrong", "integral", v, q))
    except Late: notes.append("late")
    return c, bad, notes

if __name__ == "__main__":
    cases = json.loads(sys.stdin.read().replace("inf", "1e300").replace("NaN", "1e301"))
    with multiprocessing.Pool() as pool: results = pool.map(judge, cases, chunksize=2)
    count = {}
    for c, bad, notes in results:
        for n in notes: count[n] = count.get(n, 0) + 1
        if bad: print("WRONG ", c["f"], "on", c["view"][:2], bad[:4])
        if any("?" in n for n in notes): print("no integral?", c["f"], "on", c["view"][:2])
    ms = sorted((c["ms"], c["f"]) for c in cases)
    n = sum(len(s[0]) for c in cases for s in c["spots"])
    wrong = sum(bool(b) for _, b, _ in results)
    print(f"{len(cases)} functions, {wrong} wrong, {n} places; {count}; median {ms[len(ms) // 2][0]} ms, slowest {ms[-1][0]} ms: {ms[-1][1]}")
    sys.exit(wrong > 0)
