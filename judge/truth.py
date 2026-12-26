"""Formulas in Arb (ball arithmetic, 256 bits), which shares no code with the engine."""
import ast
from fractions import Fraction
from flint import arb, arb_series, ctx
ctx.prec = 256

NAN = arb("nan")
UNKNOWN = object()
class Unsure(Exception): pass
# Is a number that is too large for Arb, like exp(exp(1000)), something unknown and not something without a value?
WIDE = False
# For a place like pi/2, which no number is: do numbers count as equal that differ by less than 10^-50?
ALIKE = False

def less(a, b, eq=False):
    if not (a.is_finite() and b.is_finite()): raise ValueError
    if ALIKE and abs(a - b) < arb(10) ** -50: return eq
    if a < b: return True
    if a > b: return False
    if a.is_exact() and b.is_exact() or a is b: return eq
    raise Unsure
def pick(a, b, first):
    """One of two numbers. If both are the same, like cbrt(x) and x^(1/3), no comparison can end."""
    try: return a if first() else b
    except Unsure: return a.union(b)
def whole(v, up):
    """The whole number below or above, if it is known"""
    # Steps of numbers with thousands of digits, like round(exp(x^3)), are steps of nothing.
    if abs(v) > arb(10) ** 40: return v + arb(0, 1)
    # cos(cos(pi/2)) is 1, and not a ball around it.
    if ALIKE and v.is_finite() and abs(v - (w := v.mid().floor() if v.mid() - v.mid().floor() < 0.5 else v.mid().ceil())) < arb(10) ** -50: return arb(w)
    n = v.floor() if not up else -((-v).floor())
    if not n.is_exact(): raise Unsure
    return n
def sign(v):
    return arb(1) if less(arb(0), v) else arb(-1) if less(v, arb(0)) else arb(0)
def root(v, n):
    v = snap(v)
    if n % 2 and less(v, arb(0)): return -((-v).root(n))
    return arb(0) if v == 0 else v.root(n) if less(arb(0), v) else NAN
def exact_root(v, n):
    if v is None or v < 0 and n % 2 == 0: return None
    r = Fraction(round(abs(v.numerator) ** (1 / n)), round(v.denominator ** (1 / n))) * (-1 if v < 0 else 1)
    return r if r ** n == v else None
def rational(node):
    """The value of a number such as -1, 1/3, 2*3, log(1000), sqrt(4), 8^(1/3) or sqrt(2)^2, if it is a fraction"""
    if isinstance(node, ast.Call) and len(node.args) == 1 and (v := rational(node.args[0])) is not None:
        if node.func.id in ("sqrt", "cbrt"): return exact_root(v, 2 if node.func.id == "sqrt" else 3)
        if node.func.id == "log": return next((Fraction(n) for n in range(-30, 31) if Fraction(10) ** n == v), None)
    if isinstance(node, ast.BinOp) and isinstance(node.op, ast.Pow) and (e := rational(node.right)) is not None:
        u, v = node.left, rational(node.left)
        n = {"sqrt": 2, "cbrt": 3}.get(u.func.id) if isinstance(u, ast.Call) else None
        if v is None and n and (v := rational(u.args[0])) is not None and (n == 3 or v >= 0): e /= n
        if v is None or v == 0 or abs(e) > 60 or v < 0 and e.denominator > 1: return None
        return None if (r := exact_root(v, e.denominator)) is None else r ** e.numerator
    if isinstance(node, ast.Constant): return Fraction(str(node.value))
    if isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.USub):
        v = rational(node.operand); return None if v is None else -v
    if isinstance(node, ast.BinOp) and isinstance(node.op, (ast.Add, ast.Sub, ast.Mult, ast.Div)):
        a, b = rational(node.left), rational(node.right)
        if a is None or b is None: return None
        op = type(node.op)
        return a + b if op is ast.Add else a - b if op is ast.Sub else a * b if op is ast.Mult else a / b if b else None
def power(b, e):
    """With an exponent that is not a whole number, or not a fixed one: only for b > 0, and 0^e = 0 for e > 0"""
    b = snap(b)
    return (e * b.log()).exp() if less(arb(0), b) else arb(0) if b == 0 and less(arb(0), e) else NAN
def times(a, n):
    """a^n. The power of Arb is no number for a tiny ball around 0."""
    r = arb(1)
    while n:
        if n & 1: r *= a
        a, n = a * a, n >> 1
    return r
HUGE = False
def over(a, b):
    global HUGE
    HUGE |= bool(abs(b) > 1e12)
    if WIDE and b.contains(0) and not b == 0: raise Unsure
    return a / b
def tangent(v):
    global HUGE
    y = v.tan()
    HUGE |= bool(abs(y) > 1e12)
    return y
def inverse(v): return NAN if v == 0 else over(arb(1), v)
def same(v):
    """v / v, which has no value where v is 0. A tiny ball around 0 can be 0: (2x - 0.1) / (2x - 0.1) at 0.05."""
    if v.contains(0) and not v == 0 and v.rad() < 1e-12: raise Unsure
    return v / v if v == 0 or not v.is_finite() else arb(1)
def snap(v):
    """sin(pi) is 0 and not a ball around it, or its root has no value. tanh(84) is close to 1, but not 1."""
    return arb(n) if ALIKE and v.is_finite() and abs(v) < 1e6 and abs(v - (n := round(float(v)))) < arb(10) ** -50 and v.contains(n) else v
def within(v): return v if less(abs(v), arb(1), True) else NAN
def positive(v, f, eq=False):
    v = snap(v)
    return f(v) if less(arb(0), v, eq) else NAN
def logarithm(*a):
    """log(x), or log(b, x) to the base b"""
    b, v = a if len(a) == 2 else (arb(10), *a)
    return positive(v, lambda v: positive(b, arb.log) ** -1 * v.log())
ENV = dict(arb=arb, times=times, inverse=inverse, over=over, same=same, within=within, NAN=NAN, less=less, power=power, root=root, sign=sign,
    sin=arb.sin, cos=arb.cos, tan=tangent, exp=arb.exp, sinh=arb.sinh, cosh=arb.cosh, tanh=arb.tanh, atan=arb.atan, abs=abs,
    ln=lambda v: positive(v, arb.log), log=logarithm, sqrt=lambda v: positive(v, arb.sqrt, True),
    asin=lambda v: snap(v).asin() if less(abs(v), arb(1), True) else NAN, acos=lambda v: snap(v).acos() if less(abs(v), arb(1), True) else NAN,
    floor=lambda v: whole(v, False), ceil=lambda v: whole(v, True), cbrt=lambda v: root(v, 3),
    round=lambda v: sign(v) * whole(abs(v) + arb(0.5), False),
    min=lambda a, b: pick(a, b, lambda: less(a, b, True)), max=lambda a, b: pick(b, a, lambda: less(a, b, True)))

class Rewrite(ast.NodeTransformer):
    # With as many digits as everything else has at that moment
    def visit_Name(self, n): return ast.parse({"pi": "arb.pi()", "e": "arb(1).exp()"}[n.id], mode="eval").body if n.id in ("pi", "e") else n
    def visit_Constant(self, n): return ast.parse(f"arb('{n.value}')" if isinstance(n.value, float) else f"arb({n.value})", mode="eval").body
    def visit_BinOp(self, n):
        # The same twice: a ball minus itself would be a ball around 0.
        if isinstance(n.op, ast.Sub) and ast.dump(n.left) == ast.dump(n.right): return ast.BinOp(self.visit(n.left), ast.Mult(), ast.parse("arb(0)", mode="eval").body)
        if isinstance(n.op, ast.Div) and ast.dump(n.left) == ast.dump(n.right) and "'x'" in ast.dump(n.left): return ast.Call(ast.Name("same", ast.Load()), [self.visit(n.left)], [])
        if isinstance(n.op, ast.Div): return ast.Call(ast.Name("over", ast.Load()), [self.visit(n.left), self.visit(n.right)], [])
        if isinstance(n.op, ast.Pow):
            q, a = rational(n.right), self.visit(n.left)
            if q is not None and q.denominator == 1:
                p = ast.Call(ast.Name("times", ast.Load()), [a, ast.Constant(abs(int(q)))], [])
                return p if q >= 0 else ast.Call(ast.Name("inverse", ast.Load()), [p], [])
            if q == Fraction(1, 2): return ast.Call(ast.Name("sqrt", ast.Load()), [a], [])
            return ast.Call(ast.Name("power", ast.Load()), [a, self.visit(n.right)], [])
        return self.generic_visit(n)
    def visit(self, n):
        # Numbers like log(1000), that are fractions in the end
        if isinstance(n, (ast.Call, ast.BinOp)) and (q := rational(n)) is not None: return ast.parse(f"(arb({q.numerator}) / {q.denominator})", mode="eval").body
        return super().visit(n)
    def visit_Compare(self, n):
        out = []
        same = [ast.dump(a) == ast.dump(b) for a, b in zip([n.left] + n.comparators, n.comparators)]
        v = [self.visit(e) for e in [n.left] + n.comparators]
        for a, op, b, alike in zip(v, n.ops, v[1:], same):
            if alike and not "'x'" in ast.dump(a):
                out.append(ast.Constant(isinstance(op, (ast.LtE, ast.GtE))))
                continue
            if isinstance(op, (ast.Gt, ast.GtE)): a, b = b, a
            out.append(ast.Call(ast.Name("less", ast.Load()), [a, b, ast.Constant(isinstance(op, (ast.LtE, ast.GtE)))], []))
        return ast.BoolOp(ast.And(), out) if len(out) > 1 else out[0]
    def visit_Call(self, n):
        a = [self.visit(e) for e in n.args]
        # sin(asin(1)) is exactly 1, not a ball around it.
        u = n.args[0]
        if isinstance(u, ast.Call) and (n.func.id, u.func.id) in (("sin", "asin"), ("cos", "acos")): return ast.Call(ast.Name("within", ast.Load()), [self.visit(u.args[0])], [])
        if n.func.id in ("min", "max") and ast.dump(n.args[0]) == ast.dump(n.args[1]): return a[0]
        if n.func.id != "If": return ast.Call(n.func, a, [])
        out = a.pop() if len(a) % 2 else ast.Name("NAN", ast.Load())
        while a:
            v, c = a.pop(), a.pop()
            out = ast.IfExp(c, v, out)
        return out

def ev(src):
    """A function of an arb that gives an arb, None where there is no value, or UNKNOWN"""
    tree = ast.fix_missing_locations(Rewrite().visit(ast.parse(src.replace("^", "**"), mode="eval")))
    code = compile(tree, src, "eval")
    def f(x):
        try: y = eval(code, ENV, {"x": x})
        except (ZeroDivisionError, ValueError, OverflowError): return None
        except Unsure: return UNKNOWN
        if not y.is_finite(): return UNKNOWN if WIDE and not y.mid().is_nan() else None
        return y if y.rad() < 1e-9 * (1 + abs(float(y))) else UNKNOWN
    return f

def ex(src):
    """The same with numbers of the machine"""
    f = ev(src)
    def g(x):
        y = f(arb(x))
        return None if y is None or y is UNKNOWN else float(y)
    return g
