# Command language

Everything in a drawing has a definition in this language. The toolbar writes the same definitions, the input line
accepts them, and `figure.run("…")` runs them from a page. Commands ignore upper and lower case, names of objects do not.

```
A = (1, 2)                    a point; (1, 2, 3) in space
B = (3; 60°)                  a point by its distance from the origin and its direction
c = Circle(A, 3)              a new object with a name of its own
Midpoint(A, B)                a name is chosen
r = 2.5                       a number; it gets a slider
α = 30°                       an angle
C = A + 2 (B - A)             calculations with points and vectors
d = Circle(A, 2r + 1)         expressions may stand everywhere
g: 2x + 3y = 6                equations of lines, circles and other conics, planes and spheres
"AB = {Distance(A, B)}"       a text; values in braces stay up to date
show = true                   true or false; it gets a check box
big = r > 2 && show           a condition
```

A command with several results makes all of them, `Intersect(c, d)` for example two points. A number at the end picks one:
`Intersect(c, d, 1)`. Each result keeps its number while the drawing moves. If a result does not exist in some position (the
circles do not meet), it is shown as `?` and comes back later.

Numbers: `+ - * / ^`, `2r` for `2*r`, `3x 4y` for `3*x*4*y` (but there is no blank inside of a number: `10000`), `pi`, `e`, `°`, `sqrt`, `abs`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `ln`, `log`,
`exp`, `floor`, `ceil`, `round`, `min(a, b)`, `max(a, b)`, `cbrt`, `root(n, x)` (or `∛x`, `⁴√x`), `log(b, x)` or `log_2(x)` or `log₂x` for another base, `cot`, `sec`,
`csc`, `sinh`, `cosh`, `tanh`, `sign`, and `x(A)`, `y(A)`, `z(A)` for coordinates. Angles are in radians unless they carry `°`. Names of objects start with a letter; `A_1` is shown with a subscript. `xAxis`, `yAxis`, `zAxis` and
`xOyPlane` exist in every drawing.

**Decimal comma.** Things are separated by commas or by semicolons. Beside a semicolon, a comma belongs to a number: `(1,5; 2)` is the
point (1.5, 2), and `Circle((0; 0); 2,5)` has the radius 2.5. Without semicolons, a comma separates two things wherever it can:
`(1,5)` is a point. Where this makes no sense, as in `y = 0,5x` or `Circle(A, 1,5)`, a comma between two digits is a decimal comma.

What could mean two things is not guessed: `2e+1` is an error, `2e + 1` is a calculation with the number e, and `2E+1` is 20. So is
`asinx`, which could be `a sin(x)` or `arcsin(x)`. Very small and very large numbers may be written the way programs print them,
such as `1.5e-9`.

Conditions: `<`, `>`, `<=`, `>=`, `==`, `!=` (or `≤ ≥ ≠`), `0 < r < 2`, `&&` or `and`, `||` or `or`, `!` (not), `true`, `false`. Every object can
have a condition in the style card ("Show only if") and is drawn only while it is true. Equal means equal except for rounding errors.

In the tables, `A B C D E` are points, `f g` lines, `s` a segment, `u` a vector, `c d` circles or other conics, `p q` planes, `t` a
polygon, `k` a solid, `b` a sphere, `r n` numbers, `α` an angle, `o` any object. A flat object (polygon, circle) can stand for the
plane it lies in, and a segment, ray or vector mostly for a line.

## Points

| Command | Result |
|---|---|
| `Point(c)` | Point that moves on a line, circle, conic, polygon, curve, sphere or solid |
| `PointIn(t)` | Point that moves inside a polygon, circle or plane |
| `Midpoint(A, B)`, `Midpoint(s)` | Midpoint |
| `Center(c)`, `Center(b)`, `Center(k)` | Centre of a circle, conic, sphere or solid |
| `Intersect(f, c)` | Common points of two lines or curves, or of a line and a surface |
| `Centroid(t)`, `Centroid(A, B, C)` | Centre of gravity |
| `Circumcenter(A, B, C)`, `Incenter(A, B, C)`, `Orthocenter(A, B, C)` | Centres of a triangle |
| `ClosestPoint(c, A)`, `Projection(A, f)` | Point of an object that is closest to a point, foot of the perpendicular. Of a figure it is a point of the outline; `Projection(A, Plane(t))` is the foot on the plane of `t` |
| `Vertex(t)`, `Vertex(k, 1)`, `Vertex(Ellipse(A, B, C))` | Corners of a polygon or solid, vertices of a conic |
| `Focus(c)` | Foci of a conic |

## Lines

| Command | Result |
|---|---|
| `Segment(A, B)`, `Line(A, B)`, `Ray(A, B)`, `Vector(A, B)` | Straight line through two points |
| `Line(A, u)`, `Vector(A)` | Line in a direction, vector from the origin |
| `ParallelLine(A, f)` | Parallel through a point |
| `PerpendicularLine(A, f)`, `PerpendicularLine(A, p)` | Perpendicular through a point to a line or plane |
| `PerpendicularLine(f, h)` | Common perpendicular of two lines in space, as a segment |
| `PerpendicularBisector(A, B)`, `PerpendicularBisector(s)` | Perpendicular bisector |
| `AngleBisector(A, B, C)`, `AngleBisector(f, g)` | Bisector of the angle at `B`, both bisectors of two lines |
| `Tangent(A, c)`, `Tangent(f, c)`, `Tangent(c, d)` | Tangents through a point, parallel to a line, common to two circles |
| `Polar(A, c)` | Polar line of a point |
| `Axis(Ellipse(A, B, C))`, `Asymptote(Hyperbola(A, B, C))`, `Directrix(Parabola(A, f))` | Lines that belong to a conic; the first axis is the longer one or the one through the foci |
| `Side(t)`, `Edge(k, 1)` | Sides of a polygon, edges of a solid |
| `Polyline(A, B, C, D)` | Open path; ends at its start if the first point is repeated |

## Circles, arcs and conics

| Command | Result |
|---|---|
| `Circle(A, B)`, `Circle(A, 3)`, `Circle(A, s)` | Centre and point, radius, or a segment as radius |
| `Circle(A, B, C)` | Circle through three points |
| `Circle(f, B)` | Circle around an axis through a point |
| `Circle(A, 3, p)`, `Circle(A, 3, f)` | Circle in space, parallel to a plane or perpendicular to a direction |
| `Incircle(A, B, C)`, `Excircle(A, B, C)` | Inscribed circle, circle that touches the side opposite of `A` from outside |
| `Semicircle(A, B)`, `Arc(A, B, C)`, `Sector(A, B, C)` | Half circle; arc or sector with centre `A` from `B` to the ray through `C` |
| `CircumcircularArc(A, B, C)`, `CircumcircularSector(A, B, C)` | Arc or sector through three points |
| `Ellipse(A, B, C)`, `Hyperbola(A, B, C)` | Two foci and a point |
| `Parabola(A, f)` | Focus and directrix |
| `Conic(A, B, C, D, E)` | Conic through five points |

## Polygons, planes and solids

| Command | Result |
|---|---|
| `Polygon(A, B, C)` | Polygon with these corners |
| `Polygon(A, B, 5)`, `Polygon(A, B, 5, xOyPlane)` | Regular polygon over a side, also with the plane it shall lie in |
| `Plane(A, B, C)`, `Plane(D, f)`, `Plane(f, g)`, `Plane(t)` | Plane through points and lines, plane of a flat object |
| `Plane(A, p)` | Parallel plane |
| `PerpendicularPlane(A, f)`, `PerpendicularPlane(A, u)` | Plane perpendicular to a line or vector |
| `PlaneBisector(A, B)`, `PlaneBisector(s)` | Plane of equal distance to two points |
| `Pyramid(t, D)`, `Pyramid(t, 3)`, `Prism(t, D)`, `Prism(t, 3)` | Solid over a polygon with an apex, a first top corner, or a height. The corners of the base can also stand in the command: `Pyramid(A, B, C, D)` |
| `Frustum(t, D, 0.5)`, `Frustum(c, D, 0.5)` | Pyramid or cone without its top: cut parallel to the base at this part of the way to the apex |
| `Frustum(A, B, 3, 1)` | Truncated cone with the centres of its ends and their radii |
| `Cube(A, B)`, `Tetrahedron(A, B)`, `Octahedron(A, B)`, `Dodecahedron(A, B)`, `Icosahedron(A, B)` | The five regular solids over an edge |
| `Cut(k, p)`, `Cut(k, p, 1)` | The two parts into which a plane divides a solid; the solid itself is hidden. A part of a body with notches may be in several pieces. Cones and cylinders are divided only parallel to their base |
| `Cone(A, D, 2)`, `Cone(c, D)`, `Cone(c, 3)` | Centre of the base, apex and radius; circle and apex; circle and height |
| `Cylinder(A, D, 2)`, `Cylinder(c, D)`, `Cylinder(c, 3)` | The same for cylinders |
| `Sphere(A, B)`, `Sphere(A, 2)`, `Sphere(A, B, C, D)` | Centre and point, centre and radius, four points |
| `Circumsphere(k)`, `Insphere(k)` | Spheres through all corners, or touching all faces |
| `Face(k, 1)` | Face of a solid |
| `Net(k, r)` | Unfolded surface; `r` runs from 0 (closed) to 1 (flat) |
| `Section(p, k)`, `Section(p, b)`, `Intersect(p, q)`, `Intersect(b, Sphere(B, 3))` | Cross-section, common line of two planes, common circle |

## Measuring

| Command | Result |
|---|---|
| `Distance(A, f)`, `Distance(f, g)` | Shortest distance from a point to any object (to the outline of a figure), or between lines and planes |
| `Length(s)`, `Length(u)`, `Length(c)`, `Perimeter(t)`, `Radius(c)` | Lengths |
| `Area(t)`, `Area(c)`, `Area(k)`, `Volume(k)`, `Volume(b)` | Area, surface and volume |
| `Angle(A, B, C)`, `ReflexAngle(A, B, C)` | Angle at `B`, below or above 180° |
| `Angle(f, g)`, `Angle(f, p)`, `Angle(p, q)` | Angle between lines and planes |
| `Angle(u, Vector(A, B))` | Angle between two vectors, up to 180° |
| `Slope(f)` | Slope |
| `Dot(u, Vector(A, B))`, `Cross(u, Vector(A, B))` | Dot and cross product of two vectors |

## Functions

```
f(x) = x^3 - 3x                 a function with its graph
y = sin(2x) + 1                 the same without a name; one is chosen
p(x) = a x^2 + b                letters without a meaning become sliders
q(x) = sqrt(x), 0 <= x < 3      only for some x
w(x) = If(x < 1, x^2, 2 - x)    pieces; If(x < 0, -x, x < 2, x, 2) has three
f'(x) + 1                       derivatives: f', f'', ... are functions, too
```

It can also be written as on paper: `sinx`, `x ln x`, `2sin2x`, `sin^2(x)`, `|x|`, `x²`, `√x`, `0,5x`, `y = x^2, 0 <= x < 2`,
`s(t) = 5t^2`. Where a comma could also separate two things, it does: `(0,5)` is a point.

Here `f` and `g` are functions, `h` a line, `A` a point, and `r` a number. Where the table has `f`, a formula can stand as well:
`Root(x^2 - 2)`. Lines and parabolas with an equation like `y = 2x + 1` count as functions, too: with `c: y = x^2` there is `c(3)`
and `c'(x)`. If an object is called `c'`, the name means this object.

| Command | Result |
|---|---|
| `f(2)`, `f'(2)`, `f(r)` | Value of the function or of its derivative |
| `Point(f)` | Point that moves on the graph |
| `Root(f)`, `Root(sin(x), 0, 10)` | Zeros |
| `Extremum(f)`, `Extremum(sin(x), 0, 10)` | Local maxima and minima, also at corners. A jump is none, even if the value there is the largest nearby |
| `InflectionPoint(f)`, `InflectionPoint(sin(x), 0, 10)` | Inflection points |
| `Asymptote(1/(x - 1))`, `Asymptote(tan(x), 0, 10)` | Asymptotes: first the vertical ones, then the others |
| `Intersect(f, g)`, `Intersect(f, h)`, `Intersect(f, Circle(A, 2))`, `Intersect(sin(x), h, -9, 9)` | Common points of a graph with another graph, a line, a conic or a polygon |
| `Tangent(2, f)`, `Tangent(A, f)`, `Tangent(h, f)` | Tangent at x = 2; tangents through a point, first the one that touches there; tangents parallel to a line |
| `ClosestPoint(f, A)`, `Distance(A, f)` | Point of the graph that is closest to a point, distance to the graph |
| `Integral(f, 0, 2)` | Integral. What lies below the x-axis counts negative |
| `Area(f, 0, 2)`, `Area(f, g, 0, 2)`, `Area(f, g)` | Area between the graph and the x-axis, or between two graphs; without a range from the first common point to the last |
| `LowerSum(f, 0, 2, 8)`, `UpperSum(f, 0, 2, 8)` | Sum of 8 rectangles below or above the graph |
| `RectangleSum(f, 0, 2, 8)`, `RectangleSum(f, 0, 2, 8, 0)` | Sum of rectangles as high as the graph in the middle, or at another part of each: 0 is left, 1 is right |
| `TrapezoidalSum(f, 0, 2, 8)` | Sum of 8 trapezoids |

Results come from left to right. Without a range, a command searches the whole axis. Where that is impossible, because there can be
endlessly many like the zeros of `sin(x)`, it needs a range; in the editor, the input line takes the visible part of the axis then
and says so. At most 64 results are made; if there are more, a smaller range is needed. Sums take up to 2000 parts.

**What is certain.** Graphs, zeros, extrema and integrals are calculated with limits that contain the true value for sure. So a
result without a mark is proven in all digits that are shown, and no other one was overlooked. What could not be proven is marked: values with `≈`,
`≈ ?` if not even that much is known, and a pale column in the graph where its shape is not known, for example in
`sin(1/x)` right beside 0. A `?` alone means that there surely is no value, like that of `LowerSum(1/x, 0, 2, 4)` or of `f'(0)` for
`f(x) = sqrt(x)`. An open circle is a point that is missing, a filled one belongs to the graph.

A graph ends where the formula has no value: `sqrt(x)` for x < 0, `1/x` at 0, `x^2/x` at 0 as well. A power with a variable
in the exponent needs a positive base, or the base 0 and a positive exponent. So does one with a fraction in it, such as
`x^(1/3)`; the roots `cbrt(x)` and `root(5, x)` have values for negative numbers, too.

## Algebra

```
f(x) = x^3 - 6x                 a function to work with
g(x) = Derivative(f)            the derivative as a formula: 3x² − 6
Solve(f(x) = 0)                 x = −√6 or x = 0 or x = √6
Expand((a + b)^2)               a² + 2ab + b²; letters without a value stay letters
```

Results are exact: `√2` and not 1.41. Here `f` is a function, and `a` and `b` are letters.

| Command | Result |
|---|---|
| `Simplify((x^2 - 1)/(x - 1))`, `Simplify(sqrt(8) + sqrt(2))`, `Simplify(f)` | The shortest way to write it: x + 1 for x ≠ 1, and 3√2 |
| `Simplify(sin(x)^2 + cos(x)^2)`, `Simplify(sqrt(1 - sin(x)^2))`, `Simplify(sin(x)/(1 + cos(x)))` | Also with the rules for sines and cosines: 1, \|cos(x)\| and tan(x/2) |
| `Expand((x + 1)^3)`, `Expand(f)` | Products and powers of sums multiplied out |
| `Factor(x^2 - 5x + 6)`, `Factor(f)` | A product of factors: (x − 3)(x − 2) |
| `Derivative(f)`, `Derivative(f, 2)`, `Derivative(a t^2, t)` | Derivative as a formula, the second one, the one for the letter t |
| `Integral(f)`, `Integral(a t^2, t)`, `Integral(1/(x^2 + a), x)` | Antiderivative as a formula. It is one of them; any number can be added to it (+ C) |
| `Limit(sin(x)/x, 0)`, `Limit(f, 2)`, `Limit((a^x - 1)/x, x, 0)` | Limit where x, or another letter, goes to a number: 1, f(2) and ln(a) |
| `Limit(1/x, ∞)`, `Limit(e^x, -∞)`, `Limit((1 + 1/n)^n, ∞)` | Limit far out: 0, 0 and e. `infinity` or `oo` can be typed for ∞ |
| `Limit(1/x, 0+)`, `Limit(1/x, 0-)`, `LimitAbove(1/x, 0)`, `LimitBelow(1/x, 0)` | One-sided limits, from above and from below: ∞ and −∞ |
| `lim(x→0) sin(x)/x`, `lim(x->0+) ln(x)`, `lim(n→∞) (1 + x/n)^n` | The same as on paper. Everything up to the end of the line or of the bracket belongs to the limit |
| `Study(f)`, `Study(x^3 - 3x)`, `Study(x + 2sin(x), 0, 2pi)` | Table of variation of a function, everywhere or in a range, with everything it is made of: domain, derivative and its sign, extrema, limits, asymptotes, symmetry, zeros |
| `Solve(x^2 = 2)`, `Solve(f(x) = 1)`, `Solve(x^2 - 2)` | Solutions of an equation. Without a sign, the formula has to be 0 |
| `Solve(a x^2 = b, x)`, `Solve(x^2 = a)` | Solutions for one letter, with the conditions for the others |
| `Solve(T = 2pi sqrt(L/g), g)` | A formula rearranged for another letter: g = 4π²·L/T² for T > 0 and L ≠ 0 |
| `Solve(y = arctan(x), x)` | The inverse of a function: x = tan(y) for −π/2 < y < π/2 |
| `Solve(a x > 6, x)` | An inequality with letters, case by case: {x > 6/a, a > 0; x < 6/a, a < 0} |
| `Solve(x^2 > 4)`, `Solve(1 < x^2 < 9)`, `Solve(x^2 > 4 && x < 5)` | Solutions of inequalities, also of several at once |
| `Solve({x + y = 3, x y = 2}, {x, y})`, `Solve(x + y = 3, x - y = 1)`, `Solve({a x + y = 1, x + b y = 2}, {x, y})` | Solutions of a system of equations |
| `Solve(c, d)`, `Solve(f = g)` | Common points of two circles or lines `c` and `d`, places where two functions have the same value |
| `Solve(sin(x) = 1/2)`, `Solve(sin(x) = 1/2, 0, 2pi)` | Endlessly many solutions are written with a letter k for all whole numbers. With a range, only those in it are given |

If the result is a formula in x, it is a function with a graph. Other results, with letters or solutions, are only written in the list.

A letter with a value, such as a slider, stands for its value. The others stay letters, and a slider that is made later does not change that.

If there is no formula, the command says so and makes nothing: `Integral(e^(x^2))` has none, but `Integral(e^(x^2), 0, 1)` has a value.
Where an equation has no exact solution, like `cos(x) = x`, the solutions are decimal numbers with `≈` in front. They have only
digits that are proven, also with 12 decimals.
Every result is compared with the numbers that the calculation of graphs gives before it is shown.

A limit has to be the same on both sides. If it is not, the list shows `?` and what happens on each side: `Limit(1/x, 0)` gives
`? (0⁻: −∞; 0⁺: ∞)`. A `?` there means that this side has no limit, or no values at all, like the left side of `sqrt(x)` at 0.
`Limit(sin(x), ∞)` is a `?` alone. For a letter n that goes to ∞, `(-1)^n` and `cos(n π)` are those of whole numbers n. ∞ is not a
number: the calculation with it, as in `1 + ∞`, has no result.

The table of a study stands in the list. A click on it opens a window with everything that was found, and with buttons for a picture (PNG, SVG)
and for LaTeX with the package `tkz-tab`. "Function study" in the menu of a function, or the tool with this name, does the same as the command.

A table of variation shows only what is proven. A number in it with `≈` is a decimal number, and a `?` stands for a limit that is not known
or does not exist. A function with a period is studied for one period, and one that goes up and down for ever, like
`x + sin(x)`, needs a range: `Study(x + sin(x), -5, 5)`. A formula with letters is studied for the values that its sliders have now.
Functions with steps, like `floor(x)`, are not studied.

A condition such as `x ≠ 1` or `a ≠ 0` belongs to the result. Outside of it, the result says nothing: `Solve(a x = 1, x)` gives
x = 1/a for a ≠ 0. Other conditions say everything: `Solve(a x^2 = a^2, x)` gives x = −√a ∧ a > 0 ∨ x = √a ∧ a > 0 ∨ a = 0,
so that every x is a solution for a = 0, and there is none for a < 0. A result in braces has several cases, each with its condition behind it: `Derivative(If(x < 1, x^2, 2x - 1))`
is {2x, x < 1; 2}, where the last case is for all other x.

A decimal number that is typed is exact: `0.1 x` is x/10. A length that was measured in the drawing is not, so results with it
carry `≈`. Digits that go on for ever are cut off and end with `…`. Whole numbers may have up to 308 digits; beyond that there is no result.

A number keeps all digits that were typed, up to 1000: `Factor(9007199254740993)` is not about 9007199254740992. A slider and a point that can be moved
have only about 16 digits. So `a = 3.14159265358979323846` is a fixed number and no slider, and the coordinates of a point are rounded.

In the list, numbers and points are shown with their exact value, if there is a short one: √2 ≈ 1.41 or (π/6, 1/2) ≈ (0.52, 0.5).

## Choosing

| Command | Result |
|---|---|
| `If(r > 2, 1, r)`, `If(r > 2, A, B)` | First number or point if the condition is true, otherwise the second |

## Moving

| Command | Result |
|---|---|
| `Reflect(o, f)`, `Reflect(o, A)`, `Reflect(o, p)`, `Reflect(A, c)` | Reflection in a line, point or plane, inversion in a circle |
| `Rotate(o, 40°, A)`, `Rotate(o, 40°, f)`, `Rotate(o, 40°)` | Rotation around a point (in the plane of the drawing), an axis, or the origin |
| `Translate(o, u)`, `Translate(o, A, B)`, `Translate(o, (2, 1))` | Translation |
| `Dilate(o, 2, A)`, `Dilate(o, 2)` | Enlargement from a point or from the origin |
| `Locus(M, P)`, `Locus(M, r)` | Path of `M` while `P` moves on its object or the slider `r` runs |

Other spellings that are understood: `Perpendicular`, `Parallel`, `Bisector`, `Centre`, `Circumcentre`, `Incentre`, `Orthocentre`,
`Circumcircle`, `Mirror`, `Enlarge`, `Intersection`, `CrossSection`, `RegularPolygon`, `CommonPerpendicular`, `Foot`,
`Factorise`, `Factorize`, `Antiderivative`, `Solutions`, `VariationTable`, `TableOfVariation`.
