"""Random formulas and views: formulas.py seed count > cases"""
import random, sys
r = random.Random(int(sys.argv[1]))
num = lambda: r.choice(["2", "3", "0.5", "1", "4", "10", "0.1", "1.5", "7", "0.25"])
ONE = "sin cos exp ln sqrt abs floor cbrt tan atan sinh cosh tanh sign ceil round asin acos log".split()
def e(d):
    if d == 0: return r.choice(["x", "x", "x", num()])
    k = r.randrange(15)
    a = e(d - 1)
    b = lambda: e(r.randrange(d))
    if k < 3: return f"({a}+{b()})"
    if k < 5: return f"({a}-{b()})"
    if k < 7: return f"{a}*{b()}"
    if k < 9: return f"{b()}/({a})"
    if k < 10: return f"({a})^{r.choice(['2', '2', '3', '4', '(-1)', '0.5', '(1/3)'])}"
    if k < 11:
        c = f"{r.choice(['x', b()])}{r.choice(['<', '<=', '>', '>='])}{num()}"
        return r.choice([f"If({c}, {a}, {b()})", f"If({c}, {a})", f"min({a}, {b()})", f"max({a}, {b()})"])
    return f"{r.choice(ONE[:8] + ONE)}({a})"
n = 0
while n < int(sys.argv[2]):
    f = e(r.choice([2, 3, 3, 4]))
    if "x" not in f.replace("exp", "").replace("max", ""): continue
    c, w = r.choice([0, 0, 0, 1, -2, 0.3]), r.choice([10, 10, 10, 4, 1, 40, 0.01])
    d, h = r.choice([0, 0, 1]), r.choice([8, 8, 4, 2, 30])
    print(f, ";", c - w * (.5 + .1 * r.random()), c + w * (.5 + .1 * r.random()), d - h / 2, d + h / 2)
    n += 1
