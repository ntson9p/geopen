"""Every operation on intervals against exact fractions: is the exact range inside, and how tight?"""
import sys, math
from fractions import Fraction as Q
bad = n = 0; loose = 0
for l in sys.stdin:
    o, *v = l.split(); a, b, c, d, lo, hi = map(float, v); n += 1
    A, B, C, D = map(Q, (a, b, c, d))
    if o == "r":
        if b < 0: ok = lo > hi
        else: ok = Q(hi) ** 2 >= B and (lo == 0 or Q(lo) ** 2 <= max(A, 0)); loose = max(loose, float((Q(hi) ** 2 - B) / Q(math.ulp(hi)) / 2 / Q(hi)) if hi else 0)
        bad += not ok; continue
    if o == "/":
        if c == d == 0: bad += not lo > hi; continue
        if c < 0 < d: bad += not (lo == -math.inf and hi == math.inf or a == b == 0 and lo == hi == 0); continue
        if c == 0 or d == 0:
            t = 0.5 * (c + d); q = [A / Q(t), B / Q(t)]; bad += not all((lo == -math.inf or Q(lo) <= x) and (hi == math.inf or x <= Q(hi)) for x in q); continue
        q = [A / C, A / D, B / C, B / D]
    elif o == "*": q = [A * C, A * D, B * C, B * D]
    elif o == "+": q = [A + C, B + D]
    elif o == "-": q = [A - D, B - C]
    else:
        k = int(o[1]); q = [A ** k, B ** k] + ([Q(0)] if a <= 0 <= b else [])
    if not (Q(lo) <= min(q) and max(q) <= Q(hi)): bad += 1; print(l) if bad < 4 else None
    for x, y in ((min(q) - Q(lo), lo), (Q(hi) - max(q), hi)):
        if y: loose = max(loose, float(x / Q(math.ulp(y))))
print(n, "operations,", bad, "wrong, loosest", round(loose, 2), "ulp")
