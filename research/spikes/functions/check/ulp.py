"""Largest error of the elementary functions in WebAssembly, in units of the last place, against Arb."""
import sys, math
import numpy as np
from flint import arb, ctx
ctx.prec = 160
a = np.fromfile(sys.argv[1]).reshape(14, -1, 2)
F = dict(sin=arb.sin, cos=arb.cos, tan=arb.tan, exp=arb.exp, ln=arb.log, log10=lambda x: x.log() / arb(10).log(), asin=arb.asin, acos=arb.acos, atan=arb.atan, sinh=arb.sinh, cosh=arb.cosh, tanh=arb.tanh, cbrt=lambda x: x.root(3) if x > 0 else -((-x).root(3)), pow13=lambda x: (arb(x).log() * arb(1.0 / 3.0)).exp())
for (n, f), v in zip(F.items(), a):
    worst = max((abs(float((f(arb(x)) - arb(y)) / arb(math.ulp(y)))), x) for x, y in v.tolist() if math.isfinite(y) and x)
    print(f"{n:6} {worst[0]:.3f} ulp at {worst[1]!r}")
