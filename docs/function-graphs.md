# Functions, algebra and calculus: options, ranked

Research date: 25 December 2026. Goal: function graphs, algebra and calculus in GeoPen, at least as accurate as GeoGebra.

**Step 1 of this plan is built** (see [What to build, in steps](#what-to-build-in-steps)): function graphs and calculus are part of
GeoPen, with an engine of its own. The [commands](commands.md#functions) describe what it can do. The rest of this page is the study that
led to it.

Items marked **[measured]** come from the prototype in [`research/spikes/functions`](../research/spikes/functions), not from the
engine in the product. Everything else links to its source.

## Recommendation

**Build our own engine in Rust that proves what it shows (option 1), and add a small exact algebra part in a second step.**

Most programs calculate the function at many points and join them. What happens between two points is a guess. The proposed engine
calculates with *intervals*: it puts in a whole piece of the x-axis and gets limits that the function surely does not leave
there, together with limits for its slope and its bend. That is enough to prove where a line may be drawn, where the graph is torn,
and that no zero was overlooked. Where a proof is impossible, the engine knows it and says so.

![Usual sampling above, the prototype below](function-graphs.png)

The upper row is the simplest usual method, written for this study. It is not a picture from GeoGebra.

| Rank | Option | Accuracy | Free for commercial use | Download | Effort |
|---|---|---|---|---|---|
| 1 | Own engine with proof, own exact algebra | Proven, or marked as unsure | Yes | 61 KB more for the prototype **[measured]** | High |
| 2 | Own engine with proof, Giac for algebra | Graphs proven, algebra very broad | Only with a paid licence | 11.5 MB more, unpacked | Medium |
| 3 | Own engine that samples, like most programs | Good for common functions, silent faults for others | Yes | Smallest | Low |
| 4 | Finished Rust libraries | Depends on the library | Partly | Not measured | Not possible today |
| 5 | A server that calculates | Can be very high | Yes | None | Medium, and costs every month |

## What "absolute accuracy" can mean

Three things can be promised:

- **The picture:** no drawn line is further than half a pixel from the true graph, and nothing of the graph is missing.
- **The numbers:** a zero, an extremum or an integral comes with limits that surely contain the true value.
- **Honesty:** what cannot be proven is marked, for example with `≈`, and never shown as certain.

One thing cannot be promised by anybody. No program can decide for every formula whether a value is exactly 0 or only extremely
close to it (Richardson's theorem). This matters where a graph only touches the axis, like `1 − sin x`. The engine then says
"touches, as far as the numbers can tell". For polynomials and fractions of polynomials, exact algebra removes the doubt.

"Zero bugs" also remains a goal, not a promise. The way to get close to it is an independent judge, see [below](#how-to-keep-it-right).

## GeoGebra's level

GeoGebra's manual states the limits of its own commands:

| Command | What the manual says | With option 1 |
|---|---|---|
| [`Root`](https://geogebra.github.io/docs/manual/en/commands/Root/) | Polynomials: all. Others: "yields one root", near a start value | All in the visible part; where the graph only touches the axis, marked `≈` |
| [`Roots`](https://geogebra.github.io/docs/manual/en/commands/Roots/) | "The function must be continuous on that interval"; "it may not find all the roots in some cases" | The same; gaps are allowed |
| [`Extremum`](https://geogebra.github.io/docs/manual/en/commands/Extremum/) | "otherwise false extrema near discontinuity might be calculated" | No false ones |
| [`Asymptote`](https://geogebra.github.io/docs/manual/en/commands/Asymptote/) | "It may not find them all, for example vertical asymptotes of non-rational functions such as ln(x)" | Upright ones can be found while drawing |
| [`Integral`](https://geogebra.github.io/docs/manual/en/commands/Integral/) | The exact form up to an asymptote "won't work", for example `ln(x)` from 0 to 1 | Not provable in the prototype either; shown as `≈` |

So the drawing and the numerical part can be better than GeoGebra. In **symbolic algebra** GeoGebra stays ahead for a long time: it uses
Giac, a system that has grown for decades. Option 1 would cover school algebra, not everything Giac can do.

## What was measured

An independent program judged the results: [Arb](https://arxiv.org/abs/1611.02831), a library for calculations with guaranteed
limits, with 77 digits. It shares no code with the prototype. A picture counts as wrong if anything of the true graph is more than
1 pixel away from what is drawn, or if anything is drawn more than 1 pixel away from the true graph.

**Pictures [measured]**

| Test | One value per pixel | Usual improved sampling | Prototype |
|---|---|---|---|
| 126 pictures of chosen, mostly difficult functions | 67 wrong | 41 wrong | 2 wrong, both marked as unsure |
| 1,300 pictures of random formulas | 216 wrong | 139 wrong | 0 wrong |

The middle column is written for this study after the usual recipe: more points where the graph bends, a cut at large jumps.
The random test found one formula that the prototype first drew wrong without a warning (fault 6 below). After the correction, 220 of
the 1,300 pictures were made from new formulas, to make sure that it does not only fit the known ones. In 27 of all 1,426 pictures the
prototype marks a place as unsure.

**Zeros, extrema, turning points [measured]**

- 45 chosen cases, many of them traps: nothing missing, nothing wrong. In 4 of them the prototype answers "not sure", for
  example at the triple zero of `(x−1)³`. For `sin(100x) + x/10` the prototype proves all 637 zeros between −12 and 12; looking for
  changes of sign in 1,000 steps finds 489. For `tan x` it finds the 7 zeros; the usual search also reports the 6 poles.
- 876 random cases that Arb could judge, with 4,118 zeros and extrema: none missing, none too many.
- Proven zeros are known to about 15 digits.

**Integrals [measured]**

- 19 of 21 chosen cases with proven limits, or rightly refused. `∫ 1/x` from −1 to 1.1 has no value; the usual method answers 1.829. A narrow
  peak that the usual method overlooks completely is found.
- 2 of 21 without proof: `ln x` and `1/√x` from 0. The function grows beyond all bounds there.

**Speed in WebAssembly [measured]**, 1,000 × 800 pixels, on the test machine:

- Half of the 63 chosen graphs take less than 0.3 ms, 54 of 63 less than 4 ms. A picture at 60 per second has 16.7 ms.
- The slowest sensible one, `sin(1000x)`, takes 19 ms. These can be drawn coarsely while a slider moves and proven afterwards.
- One case takes 50 ms: `(x−1)⁷` written out and magnified until 1 pixel is 2.5 · 10⁻¹⁷. Here 64-bit numbers are too coarse, and the prototype
  reports that. At the deepest zoom that GeoPen allows, none of 8 tested formulas had this problem.

## The options

### 1. Own engine with proof, own exact algebra (recommended)

**Pros**
- The only option that can keep the promise "never a silent fault" for graphs.
- One engine gives graphs, zeros, extrema, turning points, crossings, tangents and areas.
- No foreign licence, no dependency, works on iOS like the rest of the core, works offline.
- Derivatives need no approximation: they follow from the rules of differentiation.

**Cons**
- The most work, and the mathematics is demanding.
- Every rule for intervals must be right in the last digit. The prototype showed how easily this goes wrong (see below).
- About 10 times slower than sampling for ordinary functions, although still far below one frame.
- The algebra will stay smaller than Giac's.

### 2. Own engine with proof, Giac for algebra

**Pros**
- Very broad algebra at once, the same system that GeoGebra uses.

**Cons**
- [Giac](https://www.npmjs.com/package/giac) is under the GPL 3. A website that must not become open source needs a paid licence; its authors offer
  one [on request](https://xcas.univ-grenoble-alpes.fr/en.html). No price is published.
- 11.5 MB unpacked, against 4.2 MB for the whole of GeoPen with its own algebra and the study of functions.
- Written in C++: a second toolchain for the web and for iOS.
- Its answers would still have to be checked by our engine.

It stays possible later as an optional part, because the algebra sits behind a small interface.

### 3. Own engine that samples

**Pros**
- Fast, small and quick to build. Right for most functions in school books.

**Cons**
- Faults are silent: a missing peak or a false upright line looks just like a right graph.
- Zeros and extrema can be missed or invented for the same reason.
- This contradicts the goal of this feature.

### 4. Finished Rust libraries

- [inari](https://docs.rs/crate/inari/latest) (intervals): refuses to compile for browsers **[measured]**.
- [Graphest](https://github.com/unageek/graphest) (MIT): a desktop program with the same idea of proven graphs. Good to learn from, but it
  builds on inari.
- [Symbolica](https://symbolica.io/license/) (algebra): from €3,000 a year for each developer; shipping it in an app needs an agreement.
- [Zym](https://github.com/zym-cas/zym) (algebra, MIT): very new, no stars on GitHub, no releases. Too early to trust.

### 5. A server that calculates

- Any library could be used, but every website that embeds GeoPen would depend on our server.
- Dragging a slider needs an answer within 16 ms, which a network does not give.
- It costs money every month and sends pupils' work over the network.

## What the prototype taught

The judge found these faults in my own prototype. Each becomes a rule and a test in the product.

1. **Rounding in products.** Two products can be equal after rounding although only one was rounded up. A few zeros were then
   wrong in the 17th digit. Now all operations are checked with exact fractions: 400,000 random ones, 0 wrong.
2. **Typed decimals.** The machine cannot hold 1.000001 exactly. A typed decimal must be a tiny interval, or an exact fraction.
3. **Corners.** `|x|/x` looked smooth at 0 to the rule for 0/0, so the jump disappeared.
4. **Edges.** The zero of `√x − x` at 0 lies on the edge of the domain and was lost.
5. **The judge itself** skipped points that were not numbers and passed a zero that was not narrowed down. It is stricter now.
6. **Torn columns.** Near the pole of `2x|x| / x⁶` samples reached the top and the bottom of the picture, and the prototype filled the
   column between them. That is only allowed where the graph has no gaps.
7. **The browser's functions.** `sin`, `cos`, `tan`, `exp`, `ln` and their inverses are right to 0.9 units of the last digit in WebAssembly,
   60,000 values each; the prototype allows 2. `sinh`, `cosh` and `tanh` reach 1.95 and need a wider margin.

## What to build, in steps

Each step is complete and usable on its own.

**Step 1: functions and calculus (built)**
- `f(x) = x^2 - a` with sliders, a domain (`0 ≤ x < 3`) and pieces (`If`), `f'`, `f''`, `f(2)`.
- Graphs as above, with open and filled ends at jumps and a mark at single missing points.
- A point on a graph; the tangent there; crossings of graphs with graphs, lines and circles.
- `Root`, `Extremum`, `InflectionPoint`, `Asymptote`, `Integral` with the shaded area, area between two graphs, sums of rectangles.
- A table of values. Axes with different scales, which functions like `x¹⁰` need.

**Step 2: exact algebra (built)**
- Exact fractions, roots and multiples of π: `√2/2` in place of 0.7071.
- Expand, factor, simplify, solve; the derivative as a formula; antiderivatives of the usual school types.
- Every result is checked by the engine of step 1 before it is shown. If the two disagree, there is no result, and if the check
  finds too few places to compare, the result carries `≈`.

**Step 3: limits and the study of a function (built)**
- `Limit`, also from one side, far out and with letters, written `lim(x→0)` as on paper.
- `Study`: domain, sign of the derivative, extrema, limits, asymptotes, symmetry, period and zeros in one step, with the table of variation
  as it is drawn at school. The table is a picture or LaTeX for a work sheet.
- The columns and arrows of a table are proven. Where they are not, there is no table and the command says so. A limit or an
  asymptote that is only seen has a `≈` or a `?`.

**Step 4: more kinds of curves**
- Equations like `x³ + y³ = 3xy`, curves with a parameter, polar curves, inequalities as areas.
- Taylor polynomials, sequences, slope fields.

## How to keep it right

- The judge from this study runs in CI on every change, with chosen and with new random formulas: `judge/run.sh 7` does the same
  with the random formulas number 7. Some of them can be anything, others are like those of a school book, have steps with
  stretches without values, have logarithms or shifted powers, or have values almost nowhere. A last kind has zeros so close to
  a gap that the machine has no numbers between them, like ln(x) = −1000; it is for the judges of calculus, algebra and limits only. The
  judge checks the graphs (`graphs.py`), zeros, extrema and integrals in a range (`calculus.py`), and what a command says
  without one, with asymptotes, tangents, sums and derivatives at special places (`commands.py`), the algebra: formulas,
  derivatives, antiderivatives and solutions of equations and inequalities (`algebra.py`), limits (`limits.py`), and everything
  in the study of a function (`studies.py`). A complaint of the judge can be its own mistake, so every one is looked at before
  something is changed.
- Every rule for intervals is checked with exact fractions, every function with Arb.
- Whatever the kernel claims for one side of a place, such as a limit, a sign or a range of values, is compared with proven
  values on that side, for random formulas (`random_sides`).
- A second look at difficult pictures by eye, as for the geometry.
- GeoGebra is not used as a judge: its licence restricts commercial use, and Arb gives guaranteed limits.

## What has not been checked

- Equations in x and y, and curves with a parameter: planned, but not tried out.
- The prototype knows `+ − · / ^`, roots, `exp`, `ln`, `sin`, `cos`, `|x|` and `floor`. Others follow the same rules.
- Arb could not judge 1,282 of 2,158 random cases for zeros, mostly formulas with gaps. There the prototype was not contradicted, but
  not confirmed either.
- GeoGebra itself was not measured, only its manual was read.
- The speed on phones.

## How to run the measurements

```bash
cd research/spikes/functions && cargo build --release
```

```bash
python3 check/formulas.py 1 100 > random.txt && ./target/release/draw random.txt random.json
```

```bash
pip install python-flint mpmath numpy && python3 check/judge.py random.json > result.txt; python3 check/sum.py result.txt
```

`check/solve.py` judges zeros and integrals, `check/ops.py` the operations, `check/ulp.py` the functions in WebAssembly.
