"""Judges formulas and solutions against Arb.

wrong:   a formula has other values than what was asked, or a value where there is none
lost:    a value is missing where there is one, or a solution is missing
usage: cargo run --release --example judge -- algebra < judge/cases.txt | python judge/algebra.py"""
import json, math, multiprocessing, random, re, sys, time
from flint import arb, ctx
import truth
from truth import ev, UNKNOWN

ctx.prec = 600
truth.ENV |= dict(pi=arb.pi(), e=arb(1).exp(), root=lambda n, v: truth.root(v, int(float(n))), cot=lambda v: truth.over(v.cos(), v.sin()),
    asinh=arb.asinh, acosh=arb.acosh, atanh=arb.atanh)

class Late(Exception): pass
WIDE = 10.0

class Case:
    def __init__(self, src): self.src, self.f, self.end = src, ev(src), time.time() + 20
    def at(self, x):
        if time.time() > self.end: raise Late
        return self.f(x)

MEMO = {}
def value(src, x, k=None):
    """A formula as text at x, with a whole number for k"""
    if k is not None: src = re.sub(r"\bk\b", f"({k})", src)
    if src not in MEMO: MEMO[src] = ev(src)
    return MEMO[src](x)

def close(a, b, tiny=arb(10) ** -25):
    return a.overlaps(b) or abs(a - b) < tiny * (1 + abs(a))
def compare(a, op, b, tiny=arb(10) ** -25):
    """True, False, or None if it cannot be told"""
    if a is UNKNOWN or b is UNKNOWN: return None
    if a is None or b is None: return False
    if a.overlaps(b) or abs(a - b) < tiny * (1 + abs(a)): return None
    less = bool(a < b)
    return {"<": less, "≤": less, ">": not less, "≥": not less, "≡": False, "≈": False, "≠": True}[op]
def holds(t, x, k=None):
    """Truth of an answer at a place"""
    if isinstance(t, bool): return t
    if t[0] in "∨∧":
        a, b = holds(t[1], x, k), holds(t[2], x, k)
        if t[0] == "∨": return True if True in (a, b) else None if None in (a, b) else False
        return False if False in (a, b) else None if None in (a, b) else True
    if t[0] == "if":
        for c, a in zip(t[1::2], t[2::2]):
            c = holds(c, x, k)
            if c is None: return None
            if c: return holds(a, x, k)
        return holds(t[-1], x, k) if len(t) % 2 == 0 else False
    # A decimal number is known to its last digit, but no number has more than 14 of them.
    places = [len(d) for s in t[1:] for d in re.findall(r"\d\.(\d+)(?![\de])", s) if t[0] == "≈" or len(d) > 8]
    if t[0] != "≈" and not places: return compare(value(t[1], x, k), t[0], value(t[2], x, k))
    tiny = arb(10) ** -14
    if places and re.fullmatch(r"-?\d+\.\d+", t[2]): tiny = max(tiny, arb(10) ** -places[-1] * 0.501)
    return compare(value(t[1], x, k), t[0], value(t[2], x, k), tiny)
def steps(t, k, x):
    """The whole numbers for which x could be in this part of the answer, and None if there can be others"""
    if isinstance(t, bool): return set()
    if t[0] in "∨∧": return steps(t[1], k, x) | steps(t[2], k, x)
    out = set()
    for s in t[1:]:
        if re.search(rf"\b{k}\b", s) and not re.search(r"\bx\b", s):
            a, b, c = (value(s, x, i) for i in range(3))
            if any(v is None or v is UNKNOWN or not v.is_finite() for v in (a, b, c)) or not close(b - a, c - b) or (b - a).contains(0):
                # 1/(kπ)
                out |= {None, *range(-40, 41)}
                continue
            n = float((x - a) / (b - a))
            out |= {int(n // 1) + i for i in (-1, 0, 1, 2)}
    return out
def said(t, k, x):
    if k is None: return holds(t, x)
    all_ = [None if n is None else holds(t, x, n) for n in steps(t, k, x)]
    return True if True in all_ else None if None in all_ else False
def known(t, x):
    """Have all parts of a condition a value?"""
    if isinstance(t, bool): return True
    if t[0] in "∨∧": return known(t[1], x) and known(t[2], x)
    return None not in (value(t[1], x), value(t[2], x))
def formula(t, x):
    """Value of an answer that is a formula, maybe with conditions"""
    if isinstance(t, str): return value(t, x)
    for c, a in zip(t[1::2], t[2::2]):
        if not known(c, x): return None
        c = holds(c, x)
        if c is None: return UNKNOWN
        if c: return formula(a, x)
    return formula(t[-1], x) if len(t) % 2 == 0 else None

def slope(f, x, n):
    """The derivative as a difference with a very small step, or None. It is no derivative at a corner or beside a jump."""
    def by(h):
        y = [f(x + s * h) for s in ((-1, 1) if n == 1 else (-1, 0, 1))]
        if any(v is None or v is UNKNOWN for v in y): return None
        return (y[1] - y[0]) / (2 * h) if n == 1 else (y[2] - 2 * y[1] + y[0]) / (h * h)
    a, b = by(arb(2) ** -100), by(arb(2) ** -110)
    return None if a is None or b is None or not abs(a - b) < arb(10) ** -20 * (1 + abs(a)) else b

def leaves(t):
    """The solutions x = … in an answer"""
    if isinstance(t, bool): return []
    if t[0] == "∨": return leaves(t[1]) + leaves(t[2])
    return [t] if t[0] in "≡≈" and t[1] == "x" else []

def solutions(c, t, k, op, right, lo, hi, xs):
    g = lambda x: (lambda a, b: a if a is None or a is UNKNOWN else a - b)(c.at(x), right(x))
    inside = lambda x: (lo is None or bool(x > lo)) and (hi is None or bool(x < hi))
    # Every solution is one.
    for s in leaves(t):
        for n in range(-6, 7) if k and re.search(rf"\b{k}\b", s[2]) else [None]:
            z = value(s[2], arb(0), n)
            if n == 0 and (z is None or z is not UNKNOWN and not z.is_finite()): continue # 1/(kπ)
            if z is None or z is UNKNOWN or not z.is_finite(): return "wrong", "no number", s
            if lo is not None and not (z >= lo - 1e-9 and z <= hi + 1e-9): return "wrong", "outside", s
            if s[0] == "≡":
                y = g(z)
                if y is None and not z.is_exact():
                    # Only the ball around the place reaches to where there is no value.
                    if any(g(z + w * arb(10) ** -100) is not None for w in (-1, 1)): continue
                if y is None: return "wrong", "no value there", s, n
                if y is not UNKNOWN and not y.contains(0) and (op == "≡" or not (y < 0) == (op == "≤")): return "wrong", "no solution", s, n, float(y)
            else:
                if re.search("sign|floor|ceil|round", c.src): continue
                # As far as the number is known
                digits = len(m[1]) if (m := re.search(r"\.(\d+)$", s[2])) else 11
                step = max(1e-11 * (1 + abs(float(z))), 10.0 ** (1 - digits)) if abs(z) > 1e-9 else 1e-9 * abs(float(z))
                def none(step):
                    a, b = (g(z + w * arb(step)) for w in (-1, 1))
                    if None in (a, b) or UNKNOWN in (a, b) or not a * b > 0 or min(abs(float(a)), abs(float(b))) < 1e-9: return False
                    # A graph like |x² − 2| touches the axis.
                    m = g(z)
                    return m is None or m is not UNKNOWN and abs(float(m)) > 0.02 * min(abs(float(a)), abs(float(b)))
                # x ≈ 2.000000000000008 can be right next to a pole, and ∛(3x − 5)² is steep beside 1.666666666667.
                if none(step) and none(step * 100) and not (digits > 12 and not none(10.0 ** -digits)): return "wrong", "no solution", s
    p = q = None
    for i, x in enumerate(xs):
        y = q
        q = g(arb(x))
        if p := said(t, k, arb(x)) if inside(arb(x)) else None: pass
        now = compare(q, op, arb(0)) if q is not UNKNOWN else None
        # Too large for Arb is not the same as no value.
        if q is None and abs(x) > 2 and len(re.findall(r"exp|h\(|\^", c.src)) > 1: now = None
        if inside(arb(x)) and p is not None and now is not None and p != now: return "wrong" if p else "lost", x
        # A solution between two places where the sign changes
        if not i or any(v is None or v is UNKNOWN for v in (y, q)) or not y * q < 0: continue
        l, r = arb(xs[i - 1]), arb(x)
        for _ in range(260):
            m = arb(((l + r) / 2).mid())
            v = g(m)
            if v is None or v is UNKNOWN: break
            if v * y > 0: l = m
            else: r = m
        else:
            truth.HUGE = False
            u, v = g(l), g(r)
            if truth.HUGE: continue # 1/(1/x) is not 0 at 0.
            if any(w is None or w is UNKNOWN for w in (u, v)) or not max(abs(u), abs(v)) < 1e-40 * (1 + max(abs(y), abs(q))): continue
            # A hole, such as that of x/x · x at 0, or another value there, like that of floor(cos(x)) − x
            z = arb(((l + r) / 2).mid())
            near = [g(w) for w in (arb(round(float(z) * d)) / d for d in (1, 2, 3, 4, 5, 6, 10)) if abs(z - w) < 1e-30]
            if any(v is None or v is not UNKNOWN and abs(v) > 1e-20 for v in near): continue
            # sin(x)²/sin(x) has no value at π.
            w = arb.pi() * round(float(z) * 24 / math.pi) / 24
            if abs(z - w) < 1e-30 and g(w) is None: continue
            if g(z + arb(0, 1e-60)) in (None, UNKNOWN): continue
            # An end that is shown as 1.020205491951 is right to half a unit of its last digit.
            digits = [len(d) for d in re.findall(r"\.(\d+)", json.dumps(t))]
            about = [z] + [z + s * arb(10) ** -min(digits) for s in (-1, 1) if digits]
            if inside(z) and op in "≡≤≥" and all(said(t, k, w) is False for w in about): return "lost", "solution", float(z)
    return None

def judge(case):
    MEMO.clear()
    c, bad, notes = Case(case["f"]), [], []
    rnd = random.Random(5)
    n = 60
    xs = sorted(-WIDE + 2 * WIDE * (i + rnd.random()) / n for i in range(n)) 
    xs = sorted(xs + [rnd.uniform(-1.5, 1.5) for _ in range(20)])
    for src, t, k, ms in case["all"]:
        name = src.split("(")[0]
        if isinstance(t, list) and t[0] == "no":
            notes.append(f"{name}: {t[1]}")
            if t[1] == "Mistake": bad.append((src, "mistake"))
            continue
        notes.append(name)
        try:
            if name == "Solve":
                m = re.match(r"Solve\(f\(x\) (=|>|<=) ([^,)]*)(?:, (.*), (.*))?\)", src)
                op = {"=": "≡", ">": ">", "<=": "≤"}[m[1]]
                right = {"x": lambda x: x, "0": lambda x: arb(0), "1": lambda x: arb(1), "1/2": lambda x: arb(0.5)}[m[2]]
                r = solutions(c, t, k, op, right, m[3] and float(m[3]), m[4] and float(m[4]), xs)
                if r: bad.append((src, r))
                continue
            for x in xs:
                x = arb(x)
                if name == "Integral":
                    r = slope(lambda x: formula(t, x), x, 1)
                    y = c.at(x)
                    if y is UNKNOWN: continue
                    if r is None:
                        # No value although the function has one there
                        if y is not None and formula(t, x) is None: notes.append("Integral: part of the axis")
                        continue
                    # An antiderivative can go on where the function ends: x²/2 for exp(ln(x)).
                    if y is None: continue
                else:
                    r = formula(t, x)
                    y = c.at(x) if name != "Derivative" else slope(c.at, x, 2 if "2" in src else 1)
                    if r is UNKNOWN or y is UNKNOWN: continue
                    if r is None or y is None:
                        if y is not None: bad.append((src, "lost", float(x))); break
                        if r is not None and c.at(x) is None: bad.append((src, "wrong", "value where there is none", float(x))); break
                        continue
                if not close(r, y, arb(10) ** -18): bad.append((src, "wrong", float(x), float(r), float(y))); break
        except Late: notes.append("late"); break
    for src, found in case.get("exact", []):
        for shown, said in found:
            z = [value(s, arb(0)) for s in said]
            notes.append("exact")
            if any(v is None or v is UNKNOWN for v in z): bad.append((src, "wrong", "no number", said)); continue
            if any(abs(v - w) > 1e-9 * (1e-3 + abs(w)) for v, w in zip(z, shown)): bad.append((src, "wrong", shown, said)); continue
            # A decimal number is known to its last digit.
            if len(z) < 2 or any(re.search(r"\d\.\d{9}", s) for s in said): continue
            try:
                y = c.at(z[0])
                if y is None or y is not UNKNOWN and not close(y, z[1], arb(10) ** -100): bad.append((src, "wrong", "not on the graph", said)); continue
                n = {"R": 0, "E": 1, "I": 2}[src[0]]
                s = slope(c.at, z[0], n) if n else None
                if s is not None and abs(s) > 1e-15 * (1 + abs(z[1])): bad.append((src, "wrong", "slope", float(s), said))
            except Late: notes.append("late"); break
    return case, bad, notes

if __name__ == "__main__":
    cases = json.loads(sys.stdin.read())
    with multiprocessing.Pool() as pool: results = pool.map(judge, cases, chunksize=2)
    count = {}
    for c, bad, notes in results:
        for n in notes: count[n] = count.get(n, 0) + 1
        for b in bad[:3]: print("WRONG ", c["f"], b, json.dumps(next((t for s, t, *_ in c["all"] if s == b[0]), ""), ensure_ascii=False)[:300])
    ms = sorted((a[3], c["f"], a[0]) for c in cases for a in c["all"])
    wrong = sum(bool(b) for _, b, _ in results)
    print(f"{len(cases)} functions, {wrong} with something wrong; {dict(sorted(count.items()))}; median {ms[len(ms) // 2][0]} ms, slowest {ms[-1][0]} ms: {ms[-1][2]} of {ms[-1][1]}")
    sys.exit(wrong > 0)
