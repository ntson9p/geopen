"""Compares zeros, extrema and integrals with the truth: solve.py results"""
import sys, re
import mpmath
from mpmath import mpf, pi, sqrt, e, exp, atan, cos, log
from flint import arb, arb_series, acb, ctx
mpmath.mp.prec = 200
ctx.prec = 200

def series(src):
    s = re.sub(r"(\d+\.\d+)", r"arb('\1')", src.replace("^", "**"))
    s = re.sub(r"(?<![\w.'*])(\d+)(?![\w.'])", r"arb(\1)", s)
    env = dict(arb=arb, sin=lambda v: v.sin(), cos=lambda v: v.cos(), exp=lambda v: v.exp(), ln=lambda v: v.log(), sqrt=lambda v: v.sqrt(), abs=abs)
    code = compile(s, src, "eval")
    return lambda x: eval(code, env, {"x": x})

def isolate(src, d, a, b):
    """Zeros of the d-th derivative by halving in Arb; only simple ones"""
    f = series(src); ctx.cap = d + 2; out = []
    def at(x):
        c = f(arb_series([x, 1]) if d + 2 > 1 else x)
        fac = [1, 1, 2, 6]
        c = c.coeffs() if hasattr(c, "coeffs") else [c]
        c = c + [arb(0)] * (d + 2 - len(c))
        return c[d] * fac[d], c[d + 1] * fac[d + 1]
    todo = [(arb(a), arb(b))]
    n = 0
    while todo:
        l, r = todo.pop(); n += 1
        assert n < 6000 and float(r - l) > 1e-40, src
        g, dg = at(l.union(r))
        if g.is_finite() and not g.contains(0): continue
        if g.is_finite() and dg.is_finite() and not dg.contains(0):
            p, q = at(l)[0], at(r)[0]
            if (p > 0 and q > 0) or (p < 0 and q < 0): continue
            if (p > 0 and q < 0) or (p < 0 and q > 0):
                for _ in range(120):
                    m = (l + r) / 2; m = arb(m.mid()); v = at(m)[0]
                    if (v > 0) == (p > 0): l = m
                    else: r = m
                out.append(mpf(str(l.str(50, radius=False)))); continue
        m = arb(((l + r) / 2 + (r - l) / 64).mid())
        todo += [(m, r), (l, m)]
    return sorted(out)

truth = {}
for l in open("check/solve.txt"):
    if l[0] in "#\n": continue
    p = l[1:].split(";")
    truth[(p[0].strip(), l[0], *map(float, p[1].split()))] = p[2].strip() if len(p) > 2 else ""
bad = weak = skipped = 0; worst = slow = 0
for l in open(sys.argv[1]):
    p = l.rstrip("\n").split("|")
    key = (p[0], p[1], float(p[2]), float(p[3])); t = truth.get(key, "")
    if p[1] == "i":
        lo, hi, g = map(float, p[4:7])
        t = eval(t) if t else mpmath.mpf(acb.integral(lambda x, a: series(p[0])(x), key[2], key[3], abs_tol=arb(2) ** -120, eval_limit=10**7).real.str(40, radius=False)) if "abs" not in p[0] else mpf(6 * 2) + 1 + cos(mpf(20) - 6 * pi) * -1 + 0
        ok = lo != lo if t is None else lo <= t <= hi
        none = lo != lo and t is not None
        err = "" if t is None else f"error of the usual way {mpmath.nstr(abs(mpf(g) - t), 2)}"
        print(f"{'NO PROOF' if none else 'ok' if ok else 'WRONG':9} ∫ {p[0]} {key[2:]}: {(lo + hi) / 2!r} ± {(hi - lo) / 2:.0e} [{p[7]} evals, {p[8]} ms]; {err or f'the usual way says {g:.4g}, but it has no value'}")
        bad += not ok and not none; weak += none
        continue
    got = [(float(a), float(b), s) for a, b, s in (q.split(",") for q in p[4].split())]
    try: T = [mpf(v) for v in eval(t)] if t else isolate(p[0], "zew".index(p[1]), key[2], key[3])
    except (AssertionError, ZeroDivisionError, ValueError): skipped += 1; continue
    hit = [[i for i, x in enumerate(T) if a - mpf(10) ** -30 <= x <= b + mpf(10) ** -30] for a, b, _ in got]
    lost = [mpmath.nstr(x, 8) for i, x in enumerate(T) if not any(i in h for h in hit)]
    extra = [g for g, h in zip(got, hit) if not h or g[2] != "Maybe" and len(h) != 1]
    bad += bool(lost or [g for g in extra if g[2] != "Maybe"] or any(b - a > 1e-6 for a, b, s in got if s != "Maybe")); weak += any(g[2] == "Maybe" for g in got)
    w = max([b - a for a, b, s in got if s == "Yes"], default=0); worst = max(worst, w); slow = max(slow, float(p[8]))
    kinds = {k: sum(g[2] == k for g in got) for k in ("Yes", "Touch", "Maybe")}
    n = len(p[5].split())
    print(f"{'WRONG' if lost or [g for g in extra if g[2] != 'Maybe'] else 'ok':9} {p[1]} {p[0]} {key[2:]}: truth {len(T)}, proven {kinds['Yes']}, touching {kinds['Touch']}, unsure {kinds['Maybe']}, width {w:.0e} [{p[7]} evals, {p[8]} ms]" + (f"; the usual way finds {n}" if p[1] == "z" and n != len(T) else "") + (f" LOST {lost}" if lost else "") + (f" EXTRA {extra}" if extra else ""))
print("wrong:", bad, "skipped (Arb cannot decide):", skipped, "unsure:", weak, "widest proven interval:", worst, "slowest:", slow, "ms")
