"""Judges what commands give without a range, at special places and for special parts, against exact fractions and Arb.

usage: cargo run --release --example judge -- commands < judge/cases.txt | python judge/commands.py"""
import ast, json, math, multiprocessing, sys, time
from fractions import Fraction as Q
from flint import arb, ctx
import truth
from truth import UNKNOWN, Unsure, rational

PREC = 900
H = Q(1, 2 ** 200)

class N:
    """A number: a fraction if it is one, and a ball around it"""
    __slots__ = ("q", "b")
    def __init__(self, q=None, b=None):
        self.q, self.b = q, b if b is not None else arb(q.numerator) / arb(q.denominator)
def both(f, g):
    def h(x, y):
        # Fractions with thousands of digits take too long.
        if x.q is not None and y.q is not None and max(v.bit_length() for q in (x.q, y.q) for v in (q.numerator, q.denominator)) < 20000: return N(f(x.q, y.q))
        return N(None, g(x.b, y.b))
    return h
class Hole(Unsure): pass
def divide(x, y):
    if y.q == 0: raise ZeroDivisionError
    if y.q is None and not (y.b > 0 or y.b < 0): raise Hole
    return N(Q(0)) if x.q == 0 else both(lambda a, b: a / b, lambda a, b: a / b)(x, y)
# The numbers that were compared, if somebody wants to know
TRACE = None
def less(x, y, eq=False):
    if TRACE is not None: TRACE.append(x.b - y.b)
    if x.q is not None and y.q is not None: return x.q <= y.q if eq else x.q < y.q
    if x is y: return eq
    return truth.less(x.b, y.b, eq)
ZERO, ONE = N(Q(0)), N(Q(1))
def neg(x): return N(None if x.q is None else -x.q, None if x.q is not None else -x.b)
def absolute(x): return neg(x) if less(x, ZERO) else x
def sign(x): return ONE if less(ZERO, x) else neg(ONE) if less(x, ZERO) else ZERO
def whole(up):
    def f(x):
        if x.q is not None: return N(Q(-(-x.q.numerator // x.q.denominator) if up else x.q.numerator // x.q.denominator))
        n = truth.whole(x.b, up)
        return N(Q(int(n.unique_fmpz()))) if n.is_exact() else N(None, n)
    return f
def nearest(x):
    r = whole(False)(plus(absolute(x), N(Q(1, 2))))
    return neg(r) if less(x, ZERO) else r
def times(x, n):
    if x.q is not None and max(x.q.numerator.bit_length(), x.q.denominator.bit_length()) * n < 20000: return N(x.q ** n)
    return N(None, truth.times(x.b, n))
def root(x, n):
    if less(x, ZERO):
        if n % 2: return neg(root(neg(x), n))
        raise ValueError
    if x.q is not None:
        # Is it a fraction again?
        a, b = (int(arb(v).root(n).floor().unique_fmpz() if arb(v).root(n).floor().unique_fmpz() is not None else round(float(arb(v).root(n)))) if v else 0 for v in (x.q.numerator, x.q.denominator))
        for a in (a, a + 1):
            for c in (b, b + 1):
                if c and Q(a, c) ** n == x.q: return N(Q(a, c))
    return N(None, x.b.root(n))
def power(x, e, fixed=True):
    """A power with x in the exponent has values only for positive numbers, and 0^e = 0 for e > 0."""
    if fixed and e.q is not None and e.q.denominator == 1:
        if e.q >= 0: return times(x, int(e.q))
        return divide(ONE, times(x, int(-e.q)))
    if x.q == 0:
        if less(ZERO, e): return ZERO
        raise ValueError
    if not less(ZERO, x): raise ValueError
    if e.q is not None and e.q.denominator < 20: return power(root(x, e.q.denominator), N(Q(e.q.numerator)))
    return N(None, (e.b * x.b.log()).exp())
def at(q, r, f, ok=lambda x: True):
    """A function that gives a fraction only for the number q"""
    def g(x):
        # tan(pi/4) is 1 and not a ball around it, or acos(tan(x)) has no value there.
        if truth.ALIKE and x.q is None and x.b.is_finite() and abs(x.b) < 1e6 and abs(x.b - round(float(x.b))) < arb(10) ** -50: x = N(Q(round(float(x.b))))
        if x.q == q: return N(Q(r))
        if not ok(x): raise ValueError
        y = f(x.b)
        # tan(x) at π/2 has no value, and so has 0·tan(x).
        if not y.is_finite(): raise Hole
        return N(None, y)
    return g
plus, minus = both(lambda a, b: a + b, lambda a, b: a + b), both(lambda a, b: a - b, lambda a, b: a - b)
def mul(x, y): return ZERO if x.q == 0 or y.q == 0 else both(lambda a, b: a * b, lambda a, b: a * b)(x, y)
inside = lambda x: less(absolute(x), ONE, True)
def within(x):
    if not inside(x): raise ValueError
    return x
ENV = dict(Q=Q, N=N, within=within, plus=plus, minus=minus, mul=mul, divide=divide, power=power, neg=neg, less=less, abs=absolute, sign=sign, floor=whole(False), ceil=whole(True), round=nearest,
    sqrt=lambda x: root(x, 2), cbrt=lambda x: root(x, 3), sin=at(0, 0, arb.sin), cos=at(0, 1, arb.cos), tan=at(0, 0, arb.tan), exp=at(0, 1, arb.exp), ln=at(1, 0, arb.log, lambda x: less(ZERO, x)),
    log=at(1, 0, lambda b: b.log() / arb(10).log(), lambda x: less(ZERO, x)), asin=at(0, 0, arb.asin, inside), acos=at(1, 0, arb.acos, inside), atan=at(0, 0, arb.atan),
    sinh=at(0, 0, arb.sinh), cosh=at(0, 1, arb.cosh), tanh=at(0, 0, arb.tanh), pi=lambda: N(None, arb.pi()), e=lambda: N(None, arb(1).exp()),
    min=lambda a, b: a if less(a, b, True) else b, max=lambda a, b: b if less(a, b, True) else a)

class Rewrite(ast.NodeTransformer):
    def call(self, f, *a): return ast.Call(ast.Name(f, ast.Load()), list(a), [])
    def visit_Constant(self, n): return self.call("N", self.call("Q", ast.Constant(str(n.value))))
    def visit(self, n):
        # Numbers like log(1000), that are fractions in the end
        if isinstance(n, (ast.Call, ast.BinOp)) and (q := rational(n)) is not None: return self.call("N", self.call("Q", ast.Constant(str(q))))
        return super().visit(n)
    def visit_Name(self, n): return self.call(n.id) if n.id in ("pi", "e") else n
    def visit_UnaryOp(self, n): return self.call("neg", self.visit(n.operand))
    def visit_BinOp(self, n):
        a, b = self.visit(n.left), self.visit(n.right)
        # The same twice: balls do not know that they are the same number.
        if ast.dump(n.left) == ast.dump(n.right) and isinstance(n.op, ast.Sub): return self.call("mul", a, self.call("N", self.call("Q", ast.Constant(0))))
        if isinstance(n.op, ast.Pow) and "'x'" in ast.dump(n.right): return self.call("power", a, b, ast.Constant(False))
        return self.call({ast.Add: "plus", ast.Sub: "minus", ast.Mult: "mul", ast.Div: "divide", ast.Pow: "power"}[type(n.op)], a, b)
    def visit_Compare(self, n):
        v, out = [self.visit(e) for e in [n.left] + n.comparators], []
        for a, op, b in zip(v, n.ops, v[1:]):
            if isinstance(op, (ast.Gt, ast.GtE)): a, b = b, a
            out.append(self.call("less", a, b, ast.Constant(isinstance(op, (ast.LtE, ast.GtE)))))
        return ast.BoolOp(ast.And(), out) if len(out) > 1 else out[0]
    def visit_Call(self, n):
        a = [self.visit(e) for e in n.args]
        # sin(asin(1)) is exactly 1, not a ball around it.
        u = n.args[0]
        if isinstance(u, ast.Call) and (n.func.id, u.func.id) in (("sin", "asin"), ("cos", "acos")): return self.call("within", self.visit(u.args[0]))
        # The same twice: nobody can tell which of two equal balls is larger.
        if n.func.id in ("min", "max") and len(n.args) == 2 and ast.dump(n.args[0]) == ast.dump(n.args[1]): return a[0]
        if n.func.id != "If": return ast.Call(n.func, a, [])
        out = a.pop() if len(a) % 2 else self.call("divide", *[ast.parse(s, mode="eval").body for s in ("N(Q(1))", "N(Q(0))")])
        while a:
            v, c = a.pop(), a.pop()
            out = ast.IfExp(c, v, out)
        return out

def ev(src):
    code = compile(ast.fix_missing_locations(Rewrite().visit(ast.parse(src.replace("^", "**"), mode="eval"))), src, "eval")
    def f(x):
        """A ball, None where there is no value, or UNKNOWN"""
        try: y = eval(code, ENV, {"x": x})
        except (ZeroDivisionError, ValueError): return None
        except (Unsure, OverflowError): return UNKNOWN
        return y.b if y.b.is_finite() else UNKNOWN
    def hole(a, b):
        """Is something divided by 0 between two places? 1/(1/x) comes close to 0 at 0, but has no value there."""
        try: eval(code, ENV, {"x": N(None, (arb(a.numerator) / a.denominator).union(arb(b.numerator) / b.denominator))})
        except Hole: return True
        except (ZeroDivisionError, ValueError, Unsure, OverflowError): return False
        return False
    f.hole = hole
    return f

class Late(Exception): pass

def close(a, b, rel=1e-9, least=1e-12):
    return bool(abs(a - b) <= rel * abs(b) + least)

class Judge:
    def __init__(self, c):
        self.c, self.f0, self.bad, self.notes, self.end = c, ev(c["f"]), [], [], time.time() + 12
    def f(self, x):
        if time.time() > self.end: raise Late
        return self.f0(x if isinstance(x, N) else N(x) if isinstance(x, Q) else N(None, x))
    def fail(self, src, *why): self.bad.append((src, *(float(w) if isinstance(w, arb) else w for w in why)))

    def derivative(self, x, k):
        """Value, first or second derivative at a place; None if there is none, UNKNOWN if this cannot tell"""
        y = self.f(x)
        if k == 0 or y is None or y is UNKNOWN: return y
        s = {i: self.f(plus(x, N(i * H))) for i in range(-3, 4) if i}
        s[0] = y
        if any(v is UNKNOWN for v in s.values()): return UNKNOWN
        if None in s.values(): return None
        h = arb(2) ** -200
        d = [(s[i + 1] - s[i]) / h for i in range(-3, 3)]
        size = 1 + max((abs(v) for v in d), key=float) if all(v.is_finite() for v in d) else arb(1)
        if any(v.rad() > 1e-20 for v in d): return UNKNOWN
        def gap(m):
            p, q = self.f(plus(x, N(m * H))), self.f(plus(x, N(-m * H)))
            return arb(0) if any(w in (None, UNKNOWN) for w in (p, q)) else abs(p - 2 * y + q) / (m * h)
        # The slopes of 256^4 x^(4/3) differ on both sides, but less and less.
        if abs(d[2] - d[3]) > 1e-12 * size and not (abs(d[2] - d[3]) < 1e-6 * size and 3 * gap(1) < gap(2 ** 20)):
            # 1/x² close to 0 has large slopes, but the same on both sides.
            return None if not abs(d[2] - d[3]) < arb(2) ** -150 * size ** 2 else UNKNOWN
        # As steep as a root at its end
        if size > 1e35 * (1 + abs(y)): return None
        def grows(v):
            """|x|^(1/3) and |x|^(5/3) are the same on both sides, too: the closer, the steeper."""
            if abs(v) < 1e9: return False
            m = 2 ** 20
            p, q = self.f(plus(x, N(m * H))), self.f(plus(x, N(-m * H)))
            if any(w in (None, UNKNOWN) for w in (p, q)): return False
            return abs(v) > 3 * abs((p - q) / (2 * m * h) if k == 1 else (p - 2 * y + q) / (m * h) ** 2)
        if k == 1: return None if grows((d[2] + d[3]) / 2) else (d[2] + d[3]) / 2
        e = [(d[i + 1] - d[i]) / h for i in range(0, 5)]
        if any(v.rad() > 1e-20 for v in e): return UNKNOWN
        size = 1 + max((abs(v) for v in e), key=float)
        if size > 1e29 * (1 + abs(y)) or abs(e[0] - e[4]) > 1e-9 * size: return None
        return None if grows(e[2]) else e[2]

    def value(self, src, r, t):
        """A number that is shown against the true one"""
        (v, doubt), = r
        if t is UNKNOWN: self.notes.append("open"); return
        if doubt:
            self.notes.append("≈")
            # sin(1000000 pi) is a little above or below 0, so that a step after it can only be guessed.
            if not any(w in self.c["f"] for w in ("floor", "ceil", "round", "sign", "If")) and v is not None and t is not None and not close(arb(v[0]), t, 1e-3, 1e-3): self.fail(src, "far off", v[0], t)
        elif v is None:
            if t is not None and abs(t) < 1e300: self.fail(src, "has a value", t)
        elif t is None: self.fail(src, "has no value", v[0])
        elif not close(arb(v[0]), t):
            # So much the engine leaves open if fewer digits are shown.
            if close(arb(v[0]), t, 1e-9, 1e-9): self.notes.append("rounded")
            else: self.fail(src, v[0], t)

    def place(self, p):
        return eval(compile(ast.fix_missing_locations(Rewrite().visit(ast.parse(p, mode="eval"))), p, "eval"), ENV)

    def sums(self, src, r):
        name, args = src[:-1].split("(", 1)
        args = [a.strip() for a in args.split(",")][1:]
        a, b, n = Q(args[0]), Q(args[1]), int(args[2])
        h = (b - a) / n
        def total(v):
            return UNKNOWN if any(y is UNKNOWN for y in v) else None if None in v else sum(v, arb(0)) * arb(h.numerator) / arb(h.denominator)
        if name == "RectangleSum": return self.value(src, r, total([self.f(a + (k + Q(args[3])) * h) for k in range(n)]))
        if name == "TrapezoidalSum": return self.value(src, r, total([(y if 0 < k < n else y / 2) if y is not None and y is not UNKNOWN else y for k in range(n + 1) for y in [self.f(a + k * h)]]))
        (v, doubt), = r
        side = 1 if name == "UpperSum" else -1
        if v is None:
            self.notes.append("no sum" + (" ?" if doubt else ""))
            if doubt: return
            # Surely none: then there is a gap, or it grows beyond all bounds.
            # ln(x) grows slowly, its cube root even more: right beside a place, and still closer
            near = [[self.f(a + k * h + s * Q(1, 10 ** e)) for e in (90, 900, 9000)] for k in range(n + 1) for s in (-1, 1) if 0 <= k + s <= n]
            x = [a + (b - a) * Q(2 * i + 1, 1600) for i in range(800)]
            y = [self.f(p) for p in x]
            if any(v in (None, UNKNOWN) or v.rad() > 1e-9 * (1 + abs(v)) for v in y + sum(near, [])) or any(abs(r) > 1.5 * abs(p) + .1 or abs(q - p) > 1e-30 and abs(r - q) > 1.5 * abs(q - p) for p, q, r in near): return
            # A narrow pole hardly shows from afar: closer and closer where the graph bends most
            bend = lambda y: sorted(range(1, len(y) - 1), key=lambda i: -float(abs(y[i - 1] - 2 * y[i] + y[i + 1])))
            # x^12 bends more than the pole of tan(x) beside it, but not more than around it.
            c = [float(abs(y[max(i - 1, 0)] - 2 * y[i] + y[min(i + 1, 799)])) for i in range(800)]
            alone = sorted(range(1, 799), key=lambda i: -c[i] / (c[max(i - 6, 1)] + c[min(i + 6, 798)] + 1e-9))
            for i in bend(y)[:9] + alone[:9]:
                u, w = x[i - 1], x[i + 1]
                for _ in range(40):
                    p = [(u + (w - u) * Q(j, 12)).limit_denominator(10 ** 60) for j in range(13)]
                    q = [self.f(v) for v in p]
                    if any(v in (None, UNKNOWN) for v in q) or max(abs(v) for v in q) > 1.5 * abs(y[i]) + 10: return
                    j = bend(q)[0]
                    u, w = p[j - 1], p[j + 1]
            self.fail(src, "has a sum")
            return
        ctx.prec = 500
        # A few samples, and many more of a wild curve
        for m, tops in ((40, 1), (240, 8)):
            out, open_end, dark = arb(0), False, False
            for k in range(n):
                l = a + k * h
                x = [l] + [l + h * Q(i, m) + s * h for i in range(m + 1) for s in (-Q(1, 2 ** 40), -Q(1, 2 ** 150), 0, Q(1, 2 ** 150), Q(1, 2 ** 40)) if 0 < i < m or (s > 0 if i == 0 else s < 0)] + [l + h]
                y = [self.f(p) for p in x]
                open_end |= y[0] is None or y[-1] is None
                dark |= UNKNOWN in y
                # Single missing points do not count.
                if any(p is None and q is None for p, q in zip(y, y[5:])): ctx.prec = PREC; return self.fail(src, "gap", v[0]) if not doubt else None
                ok = {i: float(side * w) for i, w in enumerate(y) if w not in (None, UNKNOWN) and w.rad() < 1e-15 * (1 + abs(w))}
                if not ok: ctx.prec = PREC; self.notes.append("open"); return
                best = max(ok.values())
                # floor(cos(cos(x))) is 1 at pi/2 alone.
                for j in range(math.ceil(float(l) * 12 / math.pi - 1e-9), math.floor(float(l + h) * 12 / math.pi + 1e-9) + 1):
                    truth.ALIKE = True
                    w = self.f(arb.pi() * j / 12) if j else None
                    truth.ALIKE = False
                    if w not in (None, UNKNOWN): best = max(best, float(side * w))
                hills = [i for i in ok if ok[i] >= max(ok.get(i + d, ok[i]) for d in range(-5, 6))]
                for i in sorted(hills, key=lambda i: -ok[i])[:tops]:
                    u, w = x[max(i - 5, 0)], x[min(i + 5, len(x) - 1)]
                    for _ in range(60):
                        p, q = u + (w - u) / 3, w - (w - u) / 3
                        p, q = p.limit_denominator(10 ** 30), q.limit_denominator(10 ** 30)
                        fp, fq = self.f(p), self.f(q)
                        if fp in (None, UNKNOWN) or fq in (None, UNKNOWN): break
                        fp, fq = float(side * fp), float(side * fq)
                        best = max(best, fp, fq)
                        if fp < fq: u = p
                        else: w = q
                out += side * best
            t = out * arb(h.numerator) / arb(h.denominator)
            if not doubt and close(arb(v[0]), t, 1e-8, 1e-8): ctx.prec = PREC; return
            if doubt: break
        ctx.prec = PREC
        # Samples miss a little of a wild curve, but never find too much.
        # Even less of one that goes to its limit as slowly as atan(ln(x)) at 0.
        rough = (1e-1 if open_end else 2e-2) if doubt or side * (arb(v[0]) - t) > 0 else 1e-8
        if close(arb(v[0]), t, rough, rough):
            if not doubt: self.notes.append("sum: about")
            return
        # sign(sin(x^2))^2 is 0 at the root of pi, and no sample is that number.
        # Neither is ceil(sqrt(x) x^0.5) known at 1.
        if ("sign" in self.c["f"] or dark) and side * (arb(v[0]) - t) > 0: self.notes.append("open"); return
        self.fail(src, v[0], t)

    def grid(self):
        xs = [Q(s * i, 37) + Q(1, 1009) for i in range(1, 400) for s in (-1, 1)] + [s * Q(10) ** k * m for k in range(-6, 7) for m in (Q(13, 10), Q(27, 10), Q(61, 10)) for s in (-1, 1)]
        return sorted(set(xs))

    def level(self, x, k):
        """The function or a derivative for its sign, for a fraction x"""
        if k == 0: return self.f(x)
        def step(h):
            s = [self.f(x + i * h) for i in ((-1, 1) if k == 1 else (-1, 0, 1))]
            return None if any(v is None or v is UNKNOWN for v in s) else s[1] - s[0] if k == 1 else s[0] - 2 * s[1] + s[2]
        v, w = step(H), step(2 * H)
        # A jump, even a tiny one, is as high for a smaller step.
        if v is None or w is None or v != 0 and w != 0 and not (v / w > 0.05 and v / w < 0.9 ): return None
        least = arb(2) ** (-200 * k) * arb(10) ** -120
        return v if abs(v) > least else arb(0)

    def zeros(self, src, r, k):
        """Zeros, extrema and inflection points without a range"""
        if isinstance(r, str) and r not in ("none", "flat"): self.notes.append(r); return
        listed = [] if isinstance(r, str) else [(v, d) for v, d in r]
        for v, doubt in listed:
            if doubt or v is None: self.notes.append("≈"); continue
            x = Q(v[0]) if len(repr(v[0])) > 14 else Q(repr(v[0]))
            e = max(abs(x) * Q(1, 10 ** 10), Q(1, 10 ** 11))
            near = min((abs(v[0] - w[0][0]) for w in listed if w[0] is not None and w[0] is not v), default=1)
            # 6^(x + 2) - cbrt(x - 9) has two extrema within 10^-13 of 9: no number of the machine is closer to them than half of an ulp.
            e = max(min(e, Q(near) / 1000), min(2 * Q(math.ulp(v[0])), Q(near) / 3)) if near else e
            y = self.f(x)
            if k == 0 and y is not None and y is not UNKNOWN and y == 0: continue
            # A cube root is steep where it turns: there a place known to 11 decimals is too far away for its value.
            steep = [w for i in (-5000, -4, -1, 1, 4, 5000) for w in [self.f(x + i * Q(1, 10 ** 15) * (1 + abs(x)))] if w not in (None, UNKNOWN)]
            far = max(abs(a - b) for a in steep for b in steep) if steep else 0
            if k > 0 and y is not None and y is not UNKNOWN and not close(arb(v[1]), y, 1e-8, 1e-8) and not abs(arb(v[1]) - y) <= far: self.fail(src, "beside the graph", v[0], v[1], y); continue
            s = [self.level(x + i * e, k) for i in (-1, 1)]
            # Close to 0, x^16 is too small for its slope to be seen.
            wide = Q(near) / 1000 if near else e
            while s == [0, 0] and e < wide:
                e *= 100
                s = [self.level(x + i * e, k) for i in (-1, 1)]
            if any(w is None or w is UNKNOWN for w in s):
                # At the end of the domain
                small = [self.f(x + i * e / 1000) for i in (-1, 1)]
                if k == 0 and any(w not in (None, UNKNOWN) and abs(w) < 1e-3 for w in small): continue
                self.notes.append("open"); continue
            if s[0] * s[1] < 0: continue
            if k == 0 and min(abs(w) for w in s) < 1e-9: continue
            if k == 0:
                # A steep corner on the axis: a thousand times closer, the values are much smaller, too.
                t = [self.f(x + i * e / 1000) for i in (-1, 1)]
                if all(w not in (None, UNKNOWN) and abs(w) < 0.5 * abs(v) for w, v in zip(t, s)): continue
                if self.crosses(x, 4 * Q(math.ulp(v[0]))): continue
            self.fail(src, "is none", v[0], *s)
        if any(d for _, d in listed): return
        if r == "flat": return
        xs = [(x, self.level(x, k)) for x in self.grid()]
        for (a, p), (b, q) in zip(xs, xs[1:]):
            if any(w is None or w is UNKNOWN for w in (p, q)) or not p * q < 0: continue
            for _ in range(70):
                m = ((a + b) / 2).limit_denominator(10 ** 26)
                w = self.level(m, k)
                if w is None or w is UNKNOWN or w == 0: a = None; break
                if w * p > 0: a = m
                else: b = m
            if a is None: continue
            # A jump, a pole or a corner?
            v = [self.f(p + s * Q(1, 10 ** n)) for n in (15, 25) for p, s in ((a, -1), (b, 1))]
            if any(w in (None, UNKNOWN) for w in v) or abs(v[0] - v[1]) > 1e-9 or abs(v[2] - v[3]) > abs(v[0] - v[1]) / 5 or k == 2 and abs(self.level(a - Q(1, 10 ** 9), 1) - self.level(b + Q(1, 10 ** 9), 1)) > arb(2) ** -200 * arb(1e-5): continue
            y = self.f(a.limit_denominator(10 ** 9))
            if y is None or y is not UNKNOWN and abs(y - v[2]) > 1e-6 or abs(a - a.limit_denominator(1000)) < Q(1, 10 ** 15) and self.f(a.limit_denominator(1000)) in (None, UNKNOWN): continue
            if self.f0.hole(a, b): self.notes.append("hole"); continue
            if not any(v is not None and abs(v[0] - float(a)) <= 1e-7 * (1 + abs(v[0])) for v, _ in listed): self.fail(src, "lost", float(a))

    def crosses(self, x, e):
        """Does the graph cross the axis within e of x? pi^(x - 30)/atan(x - 4) - 1/3 has a pole only 4*10^-13 beside its zero."""
        a, b = x - e, x + e
        p, q = first = self.f(a), self.f(b)
        if any(w in (None, UNKNOWN) for w in first) or not p * q < 0: return False
        for _ in range(60):
            m = (a + b) / 2
            w = self.f(m)
            if w is None or w is UNKNOWN: return False
            if w == 0: return True
            if w * p > 0: a, p = m, w
            elif w * q > 0: b, q = m, w
            else: return False
        # A pole or a jump has no small values.
        return bool(max(abs(p), abs(q), key=float) < 1e-3 * min((abs(w) for w in first), key=float))

    def far(self, s):
        """Slope and height of the line that the graph comes close to far out, None if there is none, or UNKNOWN"""
        lines = []
        for k in (30, 45, 70, 110):
            x = Q(s * 7 * 10 ** k, 3)
            v = [self.f(m * x) for m in (1, 2, 3)]
            if None in v: return None
            if UNKNOWN in v or any(w.rad() > 1e-20 * (1 + abs(w)) for w in v): return UNKNOWN
            X = arb(x.numerator) / arb(x.denominator)
            m, b = (v[1] - v[0]) / X, 2 * v[0] - v[1]
            lines.append((m, b, v[2] - 3 * X * m - b))
        (m, b, _), (p, c, _) = lines[-2:]
        if any(w.rad() > 1e-20 for w in (m, b, p, c)): return UNKNOWN
        if abs(m - p) < 1e-20 and abs(b - c) < 1e-20 and abs(lines[-1][2]) < 1e-20: return p, c
        # Like 1 / ln x: ever closer, but slowly
        g = [abs(l[1]) + abs(l[2]) for l in lines]
        return UNKNOWN if abs(m - p) < 1e-20 and max(g, key=float) < 100 else None

    def pole(self, x):
        """Does |f| grow beyond all bounds beside x? x is known to about 14 digits."""
        for q in [Q(x).limit_denominator(n) for n in (1, 10, 100, 1000, 10 ** 5)] + [None] * 8:
            if q is not None and abs(q - Q(x)) > 1e-13 * (1 + abs(x)): continue
            if q is None: break
            for s in (-1, 1):
                for d in ([Q(1, 10 ** k) for k in (20, 40, 80)], [Q(1, 10), Q(1, 100), Q(1, 1000)], [Q(1, 2), Q(1, 4), Q(1, 8)]):
                    # e^e^x needs numbers with too many digits closer to it.
                    v = [self.f(q + s * k) for k in d]
                    if None in v or UNKNOWN in v or any(w.rad() > abs(w.mid()) / 10 for w in v if not w == 0): continue
                    a, b, c = (abs(w) for w in v)
                    if a < b < c and c - b > (b - a) * 1.1: return True
                    # Next to 3^16, ln(x + 4) is small, but it goes on and on.
                    if abs(v[1] - v[0]) > 1e-3 and (v[2] - v[1]) / (v[1] - v[0]) > 1.3: return True
                    # Closer to it, everything can be steep.
                    break
                # The ninth root of ln(x) grows by the same factor each time.
                v = [self.f(q + s * Q(1, 10 ** k)) for k in (100, 10000, 1000000)]
                # Fractions that long are not exact any more: ln(x - 30) has no value then. Beside 6^55 it is seen only this close.
                if UNKNOWN in v: v = [self.f(q + s * Q(1, 10 ** k)) for k in (200, 1000, 5000)]
                if None not in v and UNKNOWN not in v:
                    a, b, c = (abs(w) for w in v)
                    if a > 0 and b > 1.3 * a and c > .95 * b * b / a: return True
                    # 81 + log(x) is 0 on the way. (1/3)^(3x - 1) ln(x - 5) + 3 falls by millionths only, but more and more. These are
                    # balls: what is larger than something is so for sure.
                    a, b, c = v
                    if abs(b - a) > 1e-12 and (c - b) / (b - a) > 1.3: return True
                    # A logarithm of a logarithm grows less and less, but without end. No sample can show more.
                    if self.c["f"].count("log") + self.c["f"].count("ln") > 1 and abs(b - a) > 1e-3 and (c - b) / (b - a) > 0.3: self.notes.append("slow"); return True
        # An irrational number: 51 + ln(x - x0) changes by the same amount each time, a function without a pole less and less.
        for s in (-1, 1):
            v = [self.f(Q(x) + s * Q(max(abs(x), 1e-3)) / 10 ** k) for k in (5, 8, 11)]
            if None not in v and UNKNOWN not in v and abs(v[1] - v[0]) > 1e-2 and (v[2] - v[1]) / (v[1] - v[0]) > 0.8: return True
        # The largest value nearby
        best = max((float(abs(w)) if abs(w) < 1e300 else 1e300 for i in range(-20, 21) for w in [self.f(Q(x) + i * Q(max(abs(x), 1e-3)) / 10 ** 16)] if w not in (None, UNKNOWN)), default=0)
        away = max((float(abs(w)) if abs(w) < 1e300 else 1e300 for s in (-1, 1) for w in [self.f(Q(x) + s * Q(max(abs(x), 1e-3)) / 10 ** 6)] if w not in (None, UNKNOWN)), default=0)
        return best > 1.5 * away + 1

    def asymptotes(self, src, r):
        if isinstance(r, str) and r != "none": self.notes.append("asymptotes: " + r); return
        lines = [] if r == "none" else r
        sure = not any(d for _, d in lines)
        ends = {s: self.far(s) for s in (-1, 1)}
        for v, doubt in lines:
            if doubt or v is None: self.notes.append("≈"); continue
            if v[2] == 0:
                if not self.pole(v[0]): self.fail(src, "x =", v[0])
                continue
            m = v[3] / v[2]; b = v[1] - m * v[0]
            if UNKNOWN in ends.values(): self.notes.append("open"); continue
            if not any(e and close(arb(m), e[0]) and close(arb(b), e[1]) for e in ends.values()): self.fail(src, "is none", m, b, *[w for e in ends.values() if e for w in e])
        if not sure: return
        for s, e in ends.items():
            if e in (None, UNKNOWN) or any(v[2] != 0 and close(arb(v[3] / v[2]), e[0]) and close(arb(v[1] - v[3] / v[2] * v[0]), e[1]) for v, _ in lines): continue
            # The graph itself is a line there
            y = [self.f(Q(s * 10 ** 7 + d)) for d in (0, 3, 7)]
            if all(v not in (None, UNKNOWN) for v in y) and abs((y[1] - y[0]) / 3 - (y[2] - y[0]) / 7) < arb(10) ** -100 and close(y[0] - (y[1] - y[0]) / 3 * s * 10 ** 7, e[1]): continue
            if abs(e[0]) > 1e150 or abs(e[1]) > 1e150 : continue
            self.fail(src, "lost", s, *e)
        # Poles that are missing
        xs = [(x, self.f(x)) for x in self.grid()]
        for (a, p), (b, q) in zip(xs, xs[1:]):
            if UNKNOWN in (p, q) or (p is None) == (q is None) and (p is None or not p * q < 0): continue
            for _ in range(130):
                m = ((a + b) / 2).limit_denominator(10 ** 45)
                w = self.f(m)
                if w is UNKNOWN: a = None; break
                if (w is None) == (p is None) if None in (p, q) else w is not None and w * p > 0: a = m
                else: b = m
            if a is None: continue
            z = float(a)
            c = a if q is None else b
            y = self.f(c)
            if y in (None, UNKNOWN) or abs(y) < 60 or not self.pole(z): continue
            if not any(v[2] == 0 and abs(v[0] - z) <= 1e-9 * (1 + abs(z)) for v, _ in lines): self.fail(src, "lost: x =", z)

    def switch(self, a, b):
        """A place between two others where two numbers that are compared are the same, like 0 and exp(x) - x^2"""
        def signs(x):
            global TRACE
            TRACE = []
            self.f(x)
            t, TRACE = TRACE, None
            return [1 if d > 0 else -1 if d < 0 else 0 for d in t]
        s, t = signs(a), signs(b)
        i = next((i for i, (u, w) in enumerate(zip(s, t)) if u * w < 0), None)
        if i is None: return None
        for _ in range(200):
            m = (a + b) / 2
            u = signs(m)
            if len(u) <= i or u[i] == 0: break
            if u[i] == s[i]: a = m
            else: b = m
        m = (a + b) / 2
        return arb(m.numerator) / m.denominator

    def closest(self, src, r):
        (v, doubt), = r
        if v is None or doubt: self.notes.append("≈"); return
        p = [Q(w) for w in src[src.index("(") + 2:src.index(")")].split(",")]
        ctx.prec = 200
        y = self.f(Q(v[0]))
        dist = lambda x, y: (arb(x.numerator) / x.denominator - arb(p[0].numerator) / p[0].denominator) ** 2 + (y - arb(p[1].numerator) / p[1].denominator) ** 2
        here = dist(Q(v[0]), arb(v[1]))
        rad = Q(float(here.sqrt())) + Q(1, 100)
        # A graph with a height that is hardly known, like 0 ± 10^(10^90), is at most so far away.
        top = lambda d: float(d.upper()) if d.upper() < 1e300 else 1e300
        best = min(((top(dist(x, w)), x) for i in range(-150, 151) for x in [p[0] + rad * Q(i, 150)] for w in [self.f(x)] if w not in (None, UNKNOWN)), default=None)
        if best:
            a, b = best[1] - rad / 100, best[1] + rad / 100
            low = best[0]
            for _ in range(50):
                m, n = (a + (b - a) / 3).limit_denominator(10 ** 25), (b - (b - a) / 3).limit_denominator(10 ** 25)
                f, g = self.f(m), self.f(n)
                if f in (None, UNKNOWN) or g in (None, UNKNOWN): break
                f, g = top(dist(m, f)), top(dist(n, g))
                low = min(low, f, g)
                if f < g: b = n
                else: a = m
            if float(here) ** .5 > low ** .5 + 1e-8 * (1 + low ** .5): self.fail(src, "closer:", low ** .5, "than", here.sqrt())
        # On the graph, or at the end of a piece
        # A point of its own at 1/3 is not at 0.3333333333333333.
        third = Q(v[0]).limit_denominator(1000)
        near = [self.f(Q(v[0]) + i * Q(1, 10 ** 15) * (1 + abs(Q(v[0])))) for i in (-8, -1, 0, 1, 8)] + [self.f(Q(repr(v[0])))] + [self.f(third)] * (abs(third - Q(v[0])) < 1e-14)
        near = [w for w in near if w not in (None, UNKNOWN)]
        # A cube root is steep at its end: as far again as the values beside it are apart.
        far = 3 * (max(near, key=float) - min(near, key=float)) if near else 0
        # sqrt(sign(cos(x))) has a point of its own at pi/2, and sqrt(sign(x^2 - 2)) at the root of 2.
        own = self.switch(*(Q(v[0]) + s * Q(1, 10 ** 14) * (1 + abs(Q(v[0]))) for s in (-1, 1)))
        for z in [arb.pi() * round(v[0] * 12 / math.pi) / 12, (arb(round(v[0] ** 2 * 12)) / 12).sqrt() * (1 if v[0] > 0 else -1), own]:
            if z is None or abs(v[0] - float(z)) > 1e-14 * (1 + abs(v[0])): continue
            truth.ALIKE = True
            w = self.f(N(None, z))
            truth.ALIKE = False
            if w not in (None, UNKNOWN): near.append(w)
        if near and not min(float(abs(w - v[1])) for w in near) <= 1e-7 * (1 + abs(v[1])) and not min(near, key=float) - far <= v[1] <= max(near, key=float) + far: self.fail(src, "beside the graph", v[0], v[1], y if y not in (None, UNKNOWN) else None)
        ctx.prec = PREC

    def run(self):
        ctx.prec = PREC
        for src, r, ms in self.c["all"]:
            name = src.split("(")[0]
            try:
                if name.startswith("f"):
                    if isinstance(r, str): self.fail(src, r); continue
                    self.value(src, r, self.derivative(self.place(src[src.index("(") + 1:-1]), name.count("'")))
                elif name == "Tangent":
                    x = self.place(src[8:src.index(",")])
                    t, (v, doubt) = self.derivative(x, 1), r[0]
                    if t is UNKNOWN or doubt: self.notes.append("open"); continue
                    y = self.f(x)
                    if t is None:
                        if v is not None and v[2] != 0: self.fail(src, "is none", v)
                    elif v is None:
                        if abs(t) < 1e300 and abs(y) < 1e300: self.fail(src, "lost", t)
                    elif v[2] == 0 or not close(arb(v[3] / v[2]), t) or not close(arb(v[1]), y):
                        # So much the engine leaves open if fewer digits are shown.
                        if v[2] != 0 and close(arb(v[3] / v[2]), t, 1e-9, 1e-9) and close(arb(v[1]), y, 1e-9, 1e-9): self.notes.append("rounded")
                        else: self.fail(src, v, t, y)
                elif name.endswith("Sum"): self.fail(src, r) if isinstance(r, str) else self.sums(src, r)
                elif name == "ClosestPoint": self.closest(src, r)
                elif name == "Asymptote": self.asymptotes(src, r)
                else: self.zeros(src, r, ["Root", "Extremum", "InflectionPoint"].index(name))
            except Late: self.notes.append("late"); break
        return self.c, self.bad, self.notes

def judge(c): return Judge(c).run()

if __name__ == "__main__":
    cases = json.loads(sys.stdin.read().replace("inf", "1e300").replace("NaN", "1e301"))
    with multiprocessing.Pool() as pool: results = pool.map(judge, cases, chunksize=2)
    count = {}
    for c, bad, notes in results:
        for n in notes: count[n] = count.get(n, 0) + 1
        if bad: print("WRONG ", c["f"], bad[:4], len(bad))
    ms = sorted((a[2], c["f"], a[0]) for c in cases for a in c["all"])
    wrong = sum(bool(b) for _, b, _ in results)
    print(f"{len(cases)} functions, {len(ms)} commands, {wrong} wrong; {count}; slowest {ms[-3:]}")
    sys.exit(wrong > 0)
