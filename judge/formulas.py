"""Random formulas and views: formulas.py seed count [mix|any|steps|logs|school|algebra|far|bare|tiny] > cases"""
import random, sys
r = random.Random(int(sys.argv[1]))
kind = sys.argv[3] if len(sys.argv) > 3 else "mix"
pick = r.choice

# Anything at all
num = lambda: pick(["2", "3", "0.5", "1", "4", "10", "0.1", "1.5", "7", "0.25"])
ONE = "sin cos exp ln sqrt abs floor cbrt tan atan sinh cosh tanh sign ceil round asin acos log".split()
def e(d):
    if d == 0: return pick(["x", "x", "x", num()])
    k = r.randrange(15)
    a = e(d - 1)
    b = lambda: e(r.randrange(d))
    if k < 3: return f"({a}+{b()})"
    if k < 5: return f"({a}-{b()})"
    if k < 7: return f"{a}*{b()}"
    if k < 9: return f"{b()}/({a})"
    if k < 10: return f"({a})^{pick(['2', '2', '3', '4', '(-1)', '0.5', '(1/3)'])}"
    if k < 11:
        c = f"{pick(['x', b()])}{pick(['<', '<=', '>', '>='])}{num()}"
        return pick([f"If({c}, {a}, {b()})", f"If({c}, {a})", f"min({a}, {b()})", f"max({a}, {b()})"])
    return f"{pick(ONE[:8] + ONE)}({a})"

# Functions that do not exist everywhere, of functions with steps and corners: whole stretches without values
def steps():
    U = "x;atan(x);cos(x);x*x;2-x;exp(x);ln(x);1/x;x/2;sinh(x);sqrt(x);x^3;3*sin(x);x*x-2;abs(x)-1;cbrt(x);tan(x);acos(x);x+0.3;1/(x-1);log(x);exp(-x)".split(";")
    T = "floor({u});ceil({u});round({u});2*sign({u});max({u},1);min({u},-1);floor({u})+0.5;ceil({u})/2;If({u}<1,2,{u});If({u}>0,{u},-1);sign({u})-1;min({u},{v});max({u},{v});abs({u})-1;floor({u})*({v});round({u})+{v}".split(";")
    O = "acos({s});asin({s});sqrt({s});ln({s});log({s});({s})^0.5;1/({s});tan({s});({s})^(-1.5);acos({s})+x;x*sqrt({s});sqrt({s})/({v});ln(abs({s}));abs(ln({s}));sqrt(1-({s})^2);asin(1/({s}));floor(acos({s}));exp(ln({s}));2^sqrt({s})".split(";")
    u, v = pick(U), pick(U)
    return pick(O).format(s=pick(T).format(u=u, v=v), v=v)

# Logarithms, with slow limits
def logs():
    c = lambda: pick(["1", "2", "3", "0.5", "1/3", "0.1", "5", "7"])
    u = lambda: pick(["x", "x", "x", "(x+2)", "(3-x)", "(2*x)", "(x-1/3)", "abs(x)", "(x^2)", "(x^2-1)", "(1/x)"])
    l = lambda v: pick("ln(%s);ln(%s);log(%s);ln(%s)^2;ln(%s)^3;sqrt(ln(%s)^2+1);ln(%s)^(-1);(ln(%s)+1);(1-ln(%s));cbrt(ln(%s));abs(ln(%s));exp(sqrt(abs(ln(%s))))".split(";")).replace("%s", v)
    p = lambda v: pick("%s;%s^2;%s^3;sqrt(%s);cbrt(%s);1/%s;%s^(-2);%s^0.5;%s^1.5;exp(-%s);1".split(";")).replace("%s", v)
    v = u()
    a = f"{p(v)}*{l(v)}"
    return pick([a, a, f"{a}+{c()}*{p(u())}", f"{a}-{c()}*{l(v)}", f"({a})/({p(v)}+{c()})", f"exp({a})", f"sqrt(abs({a}))", f"{v}^({c()}*{v})", f"({a})*{l(u())}"])

# What students draw: a few parts, with zeros, holes, corners and ends at whole and at irrational places
def school():
    n = lambda: pick(["1", "2", "3", "4", "5", "0.5", "1.5", "0.1", "7"])
    s = lambda: pick(["+", "-"])
    line = lambda: f"({pick(['', '2*', '0.5*', '3*'])}x{s()}{n()})"
    square = lambda: pick([f"(x^2{s()}{n()})", f"(x^2{s()}{n()}*x{s()}{n()})", f"{line()}*{line()}", f"{line()}^2", f"({n()}-x^2)"])
    cubic = lambda: pick([f"(x^3{s()}{n()}*x)", f"(x^3{s()}{n()}*x^2{s()}{n()})", f"{line()}^2*{line()}", f"(x^4{s()}{n()}*x^2{s()}{n()})"])
    poly = lambda: pick([line, square, square, cubic])()
    angle = lambda: pick(["x", "x", "(2*x)", "(x/2)", f"(x{s()}{n()})", f"(3*x{s()}{n()})", "(x^2)"])
    wave = lambda: pick([f"sin({angle()})", f"cos({angle()})", f"{n()}*sin({angle()})", f"tan({angle()})", f"sin({angle()})^2", "sin(x)*cos(x)", f"(cos(x){s()}{pick(['0.5', '1', '0.3', '2'])})", "(sin(x)+cos(x))"])
    grow = lambda: pick(["exp(x)", "exp(-x)", "exp(-x^2)", "2^x", "0.5^x", "exp(x/2)", f"(exp(x){s()}{n()})", "x*exp(-x)", "exp(1/x)", "10^x"])
    log = lambda: pick(["ln(x)", "log(x)", f"ln({line()})", f"ln({square()})", "ln(cos(x))", "x*ln(x)", "ln(x)/x", "ln(abs(x))"])
    root = lambda: pick(["sqrt(x)", f"sqrt({line()})", f"sqrt({square()})", f"cbrt({line()})", f"cbrt({square()})", f"{line()}^1.5", f"({square()})^(1/3)", f"abs({line()})", f"abs({square()})", f"abs({wave()})"])
    known = lambda: pick(["sin(x)/x", "(1-cos(x))/x^2", "(exp(x)-1)/x", "atan(1/x)", "x*sin(1/x)", "asin(x/2)", "acos(x-1)", "atan(x)", "tanh(x)", "x/abs(x)", "1/(1+exp(-x))", "1/(1+x^2)", "x/(x^2+1)", "asin(sin(x))", "acos(cos(x))", "atan(tan(x))"])
    part = lambda: pick([poly, poly, wave, grow, log, root, known])()
    a, b, c = part(), part(), line()
    q = poly()
    return pick([a, f"{a}+{b}", f"{a}-{b}", f"{a}*{b}", f"{a}/{q}", f"{a}/{q}", f"({a})/({b})", f"{c}*{square()}/({c}*{line()})", f"{q}/{q}*{a}",
        f"If(x<{n()}, {a}, {b})", f"If(x<=-{n()}, {a}, x<{n()}, {b}, {q})", f"If({q}>0, {a}, {b})", f"If({q}>=0, {a})", f"min({a}, {b})", f"max({a}, {b})", f"abs({a}-{b})",
        f"sqrt({a}{s()}{b})", f"({a})^2-({b})", f"sin({a})", f"exp({a})", f"ln({a})", f"{n()}*floor({a})", f"1/({a}{s()}{n()})"])

# What can be simplified: quotients of sines and cosines, and roots of the same letter
def algebra():
    W = "sin(x);1+cos(x);1-cos(x);sin(2*x);1+cos(2*x);1-cos(2*x);sin(x)+sin(2*x);sin(x)^2;cos(x)-sin(x);1+sin(2*x);tan(x)+1;1+tan(x)^2;cos(2*x);1-2*sin(x)^2;cos(x)+cos(3*x);sin(x)-cos(x)+1;sin(x/2)".split(";")
    w = lambda: pick(W)
    s = lambda: pick(["+", "-"])
    v = pick(["x", "x", "x", "(x+1)", "(2*x-1)", "(1-x)", "(1/x)"])
    root = lambda: pick([f"sqrt({v})", f"cbrt({v})", f"{v}^(1/4)", f"cbrt({v}^2)", f"sqrt({v}^3)", f"{v}^(2/3)", f"sqrt(sqrt({v}))", f"sqrt(cbrt({v}))", f"sqrt({v}^2)", v])
    sum = lambda: pick([f"({root()}{s()}{root()})", f"({root()}{s()}{pick('123')})", f"({v}{s()}{pick('12')})"])
    return pick([f"({w()})/({w()})", f"({w()})/({w()})", f"({w()})*({w()})/({w()})", f"({w()})/({w()})+({w()})/({w()})", f"ln(({w()})/({w()}))", f"sqrt({w()})", f"sqrt({pick('123')}{s()}{pick('123')}*({w()}))",
        f"{root()}*{root()}/{root()}", f"{root()}*{root()}/{v}", f"{sum()}/{sum()}", f"{sum()}/{root()}", f"({root()}/{root()})^(1/{pick('234')})", f"{sum()}*{root()}"])

# Zeros far from 0: one part wins against all others in the end, but not yet close to 0
def far():
    s = lambda: pick(["+", "-", "-"])
    n = lambda: pick(["1", "2", "4", "5", "9", "12", "30"])
    q = lambda: pick(["1/3", "1/2", "3", "7", "20", "0.01", "100"])
    base = lambda: pick(["2", "3", "6", "10", "e", "0.5", "(1/3)", "pi", "(sqrt(2)+1)", "x"])
    power = lambda: f"{base()}^({pick(['', '', '2*', '3*', '-', '0.5*'])}x{s()}{n()})"
    slow = lambda: pick([f"ln(x{s()}{n()})", f"sqrt(x{s()}{n()})", f"log(x)", f"ln(x^2+{n()})", f"cbrt(x{s()}{n()})", f"atan(x{s()}{n()})", f"(x{s()}{n()})", f"x*ln(x)"])
    a = pick([power, power, slow])()
    return pick([f"{a}{s()}{q()}", f"{a}{s()}{q()}", f"{a}{s()}{power()}", f"{a}{s()}{slow()}", f"{slow()}*{a}{s()}{q()}", f"{a}/{slow()}{s()}{q()}", f"abs({a}{s()}{q()})", f"ln({a}){s()}{q()}", f"1/({a}{s()}{q()})"])

# Values almost nowhere, or nowhere at all
def bare():
    a = lambda: pick(["x", "2*x", "3*x-4", "x/2", "x+1", "x^2", "5*x-1"])
    w = lambda: pick(["sin(%s)", "cos(%s)", "sin(%s)^2", "cos(%s)^2", "tanh(%s)", "exp(-(%s)^2)", "sin(%s)^4", "1/(1+(%s)^2)"]) % a()
    s = f"({w()}+{w()}-{pick(['2', '2', '2.01', '1.9', '1.99', '1.5', '2.2'])})"
    return pick("sqrt(%);ln(%);%^0.5;x*sqrt(%);sqrt(%)+1;abs(x)+sqrt(%);1/sqrt(%);acos(%+2);asin(%-1.02);sqrt(%)/x;floor(sqrt(%));min(sqrt(%), x);sqrt(sqrt(%));sqrt(%)*sin(x);If(%>0, x);sqrt(%)*0".split(";")).replace("%", s)

# Zeros closer to a gap or an end than the numbers of the machine can be. The judges of graphs and commands do not look at
# places this close to each other, so this kind is only for calculus and algebra.
def tiny():
    u = pick(["x", "x", "abs(x)", "(x-1)", "(x+2)", "(1-x)", "abs(x-1/2)", "x^2", "(3*x-1)", "sqrt(x)"])
    n = lambda: pick(["40", "100", "300", "700", "750", "1000", "2000"])
    l = lambda: pick([f"(ln({u})+{n()})", f"(log({u})+{n()})", f"(1/ln({u})+0.001)", f"(({u})^0.01-0.001)", f"(({u})^2-10^(-{n()}))", f"(ln({u})^2-{n()}^2)", f"(sqrt({u})-10^(-{n()}))"])
    return pick([l(), l(), f"{l()}*{l()}", f"{l()}*x", f"1/{l()}+1", f"{l()}/{u}", f"cbrt({l()})", f"{l()}^2", f"exp({l()}/100)-2", f"abs({l()})-1", f"x+{l()}"])

n = 0
while n < int(sys.argv[2]):
    way = kind if kind != "mix" else pick(["any"] * 6 + ["steps", "logs", "school", "school", "algebra", "algebra", "far", "bare"])
    f = {"any": lambda: e(pick([2, 3, 3, 4])), "steps": steps, "logs": logs, "school": school, "algebra": algebra, "far": far, "bare": bare, "tiny": tiny}[way]()
    if "x" not in f.replace("exp", "").replace("max", ""): continue
    c, w = pick([0, 0, 0, 1, -2, 0.3]), pick([10, 10, 10, 4, 1, 40, 0.01])
    d, h = pick([0, 0, 1]), pick([8, 8, 4, 2, 30])
    print(f, ";", c - w * (.5 + .1 * r.random()), c + w * (.5 + .1 * r.random()), d - h / 2, d + h / 2)
    n += 1
