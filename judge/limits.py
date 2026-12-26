"""Judges limits against Arb: how do the values go on, up to 10^-30000 from the place or as far away as 10^30000, and with thousands of digits?

wrong:   the values do not go there
lost:    "there is no limit", but the values go to one
usage: cargo run --release --example judge -- limits < judge/cases.txt | python judge/limits.py"""
import functools, json, math, multiprocessing, re, sys, time
from flint import arb, ctx
import algebra, truth
from truth import UNKNOWN

class Late(Exception): pass
NEAR, FAR = (30, 100, 300, 1000, 3000, 10000, 30000), (3, 10, 30, 100, 300, 1000, 3000, 10000, 30000)
# sin(pi/x) is 0 at each 10^-k.
BY = ("1", "0.8131", "0.73", "0.5507", "0.3719", "0.2913")

def value(f, x):
    """Of a formula at an exact place; UNKNOWN also if it is a number that is too large for Arb"""
    truth.WIDE = True
    try: return f(x)
    finally: truth.WIDE = False
def values(f, place, side, end):
    """The values there, for smaller and smaller distances; those from a quarter of the way on are enough for most formulas"""
    a, out = place(arb(0)) if place else arb(0), []
    for k in NEAR if place else FAR:
        if time.time() > end: raise Late
        # x^0.01 - 10^-20 is positive up to 10^-2000.
        if k in (3000, 10000): yield out
        ctx.prec = 14 * k + 400 if place else 24 * k + 400
        if place: a = place(arb(0))
        d = [arb(b) * arb(10) ** (-k if place else k) for b in BY]
        row = [value(f, a + side * v) for v in d]
        # 1/(log(x) - 100) has no value at 10^100 itself. If there are none at all, the numbers are too large, and others are as well.
        if not all(v is UNKNOWN for v in row): row = [value(f, a + side * w * arb("1.0307")) if v is UNKNOWN else v for v, w in zip(row, d)]
        out.append(row)
        # exp(x) is too large already.
        if not place and any(v is UNKNOWN for v in out[-1]): break
    yield out

def small(v):
    """As a number of the machine, if it is one"""
    v = v.upper()
    return float(v) if v < 1e300 else math.inf
def largest(l): return functools.reduce(lambda a, b: a if a > b else b, l)
def smallest(l): return functools.reduce(lambda a, b: a if a < b else b, l)
def grows(rows, s, said=False):
    """Do they grow beyond all bounds, with this sign? ln(ln(x)) grows by the same each time."""
    r = [[v * s for v in r] for r in rows[-3:]]
    # -ln(x) 10^-2000 is still tiny, but three times as large at 10^-30000 as at 10^-10000.
    if len(rows) > 5 and all(bool(v > 0) for v in r[1]) and bool(smallest(r[2]) > largest(r[1]) * 2.5): return True
    if not all(bool(smallest(b) > largest(a)) for a, b in zip(r, r[1:])): return False
    a, b, c = (largest(l) for l in r)
    # 7 - ln(x) / 10^6: the same for each power of ten
    if said and len(rows) > 6 and bool((c - b) * 2 > (b - a) * 5): return True
    # ln(ln(x)) - 20 is still negative.
    if not all(bool(v > 0) for v in r[-1]) and not bool((c - b) * 10 > (b - a) * 8 > arb(1)): return False
    return bool(c > arb(10) ** 9) or bool((c - b) * 2 > b - a)
def goes(rows, z, rough):
    """Do they go to this number?"""
    a, b, c = (largest(small(abs(v - z) / (1 + abs(z))) for v in r) for r in rows[-3:])
    # 10^5 / log(x) is still 3 at 10^-30000, but where it goes can be seen from there and from 10^-10000.
    if len(rows) > 6 and c < 0.4 * b < 0.16 * a and all(small(abs((v * 3 - w) / 2 - z) / (1 + abs(z))) < 1e-3 for v, w in zip(rows[-1], rows[-2])): return True
    return c < (1e-7 if rough else 1e-14) or c < 0.3 and c < 0.97 * b and (b < 0.97 * a or c < 0.5 * a)
def settles(rows):
    """Do they go to any number, whichever it is?"""
    m = rows[-1][0]
    a, b, c = (largest(small(abs(v - m) / (1 + abs(m))) for v in r) for r in rows[-3:])
    return c < 1e-3 and b < 1e-2 and (b < 1e-14 or c <= 0.7 * b < 0.6 * a)

def waves(f, place, side):
    """Is it like x³ |cos(x)|, which grows from one distance to the next, but comes back to 0 again and again?"""
    ctx.prec = 20000
    a = place(arb(0)) if place else arb(0)
    far = [arb(10) ** 300 + i * arb("0.3719") for i in range(40)]
    v = [value(f, a + side * (1 / d if place else d)) for d in far]
    if any(w is None or w is UNKNOWN for w in v): return False
    return bool(largest(v) - smallest(v) > largest([abs(w) for w in v]) * 0.3)

def verdict(rows, said, sure):
    """What is wrong, or None and what was seen"""
    no = isinstance(said, list)
    while rows and any(v is UNKNOWN for v in rows[-1]): rows = rows[:-1]
    if len(rows) < 3: return None, "cannot be judged"
    # No values there, or only here and there
    if any(v is None for r in rows[-2:] for v in r): return (None, "none") if no else (("wrong", said, "no values"), None)
    if any(v is None or v is UNKNOWN for r in rows[-3:] for v in r): return None, "cannot be judged"
    last = [v.str(12, radius=False) for v in rows[-1]]
    if no: return (("lost", last), None) if settles(rows) or grows(rows, 1) or grows(rows, -1) else (None, "none")
    if said in ("oo", "-oo"): return (None, "infinite") if grows(rows, 1 if said == "oo" else -1, True) else (("wrong", said, last), None)
    z = algebra.value(said, arb(0))
    if z is None or z is UNKNOWN: return ("wrong", said, "no number"), None
    if goes(rows, z, not sure or re.fullmatch(r"-?[\d.]+(e-?\d+)?", said)): return None, "number"
    return ("wrong", said, z.str(12, radius=False), last), None

def judge(case):
    f, bad, notes, end = truth.ev(case["f"]), [], [], time.time() + 30
    for src, said, sure, ms in case["all"]:
        place = src[src.index(",") + 1 : -1].strip()
        side = -1 if src.startswith("LimitBelow") or place == "-∞" else 1
        if isinstance(said, list) and said[1] == "Hard": notes.append("open"); continue
        if isinstance(said, list) and said[1] != "Undefined": bad.append((src, "wrong", said[1])); continue
        if not sure and not isinstance(said, list): notes.append("≈")
        at = None if "∞" in place else truth.ev(place)
        try:
            for rows in values(f, at, side, end):
                b, note = verdict(rows, said, sure)
                if not b: break
        except Late: notes.append("late"); break
        if b and b[0] == "lost" and waves(f, at, side): b, note = None, "none"
        if b: bad.append((src, *b))
        else: notes.append(note)
    return case, bad, notes

if __name__ == "__main__":
    cases = json.loads(sys.stdin.read())
    with multiprocessing.Pool() as pool: results = pool.map(judge, cases, chunksize=2)
    count = {}
    for c, bad, notes in results:
        for n in notes: count[n] = count.get(n, 0) + 1
        for b in bad[:3]: print("WRONG ", c["f"], *b)
    ms = sorted((a[3], c["f"], a[0]) for c in cases for a in c["all"])
    wrong = sum(bool(b) for _, b, _ in results)
    print(f"{len(cases)} functions, {wrong} with something wrong; {dict(sorted(count.items()))}; median {ms[len(ms) // 2][0]} ms, slowest {ms[-1][0]} ms: {ms[-1][2]} of {ms[-1][1]}")
    sys.exit(wrong > 0)
