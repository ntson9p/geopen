# GeoPen

Interactive geometry and function graphs for any web page: draw, drag, measure, turn. The kernel is written in Rust and runs as
WebAssembly in the reader's browser. There is no server, no framework and no dependency.

![A plane cuts a cube, in the full editor](docs/editor.png)

- **Plane**: points, lines, circles, arcs, conics, polygons, angles, transformations, paths, measurements, sliders, check
  boxes, texts with live values, objects that are shown under a condition
- **Space**: planes, pyramids, prisms, the five regular solids, cones, cylinders, frustums, spheres, cross-sections, solids divided
  by a plane, nets, angles and distances. Hidden edges are dashed exactly where they are hidden, in every direction
- **Functions**: graphs that are proven, not guessed from single points: with gaps, jumps, open and filled ends. Zeros, extrema,
  inflection points, asymptotes, derivatives, tangents, integrals, areas between graphs, sums of rectangles, tables of values,
  axes with different scales. What cannot be proven is marked with `≈`
- **Algebra**: exact values like `√2/2` and `2π/3`, expand, factor, simplify, solve equations, inequalities and systems, derivatives
  and antiderivatives as formulas, letters without a value. Every result is checked before it is shown
- **Editor**: more than 90 tools, a command line, object list, undo, styles, copy and paste, comparison of objects, step by step playback, mouse,
  touch and keyboard, English and Vietnamese, light and dark
- **Export**: SVG, PNG, LaTeX (TikZ), a file of its own (JSON), HTML to paste into another page

## Put it on a page

Copy the files of `web/dist` to your site (see [Build](#build)).

```html
<script type="module" src="geopen.js"></script>

<!-- the full editor -->
<geo-pen style="height: 600px"></geo-pen>

<!-- a figure to read and drag, made of commands -->
<geo-pen readonly style="height: 400px">
  A = (0, 0)
  B = (4, 0)
  C = (1, 3)
  t = Polygon(A, B, C)
  c = Incircle(A, B, C)
</geo-pen>

<!-- a function with a slider -->
<geo-pen readonly style="height: 400px">
  a = 1
  f(x) = x^3 - 3a x
  Extremum(f)
  Integral(f, 0, 1)
</geo-pen>
```

HTML reads `<x` as the start of an element, so put blanks around the sign: `f(x) = x^2, 0 < x < 2`.

A page can hold as many figures as you like; they share one kernel. There are three ways to deliver it:

| | Files | Use it when |
|---|---|---|
| Two files | `geopen.js`, `geopen.wasm` | Normal case |
| One file | `geopen.inline.js` | The site cannot serve `.wasm` files, or everything has to be in one place |
| Frame | `embed.html` and the files next to it | The site allows no scripts of others, for example a wiki or a learning platform |

```html
<iframe src="embed.html?view=3d&readonly#q=Cube((0,0,0),(3,0,0))" style="width: 100%; height: 420px; border: 0" allowfullscreen></iframe>
```

A site with a content security policy has to allow `script-src 'wasm-unsafe-eval'`, or use the frame from another address.

### Attributes

| Attribute | Values |
|---|---|
| `view` | `2d`, `3d`, `split`; without it the content decides |
| `readonly` | Points, sliders and check boxes can be changed, everything else stays |
| `src` | Address of a saved drawing or of a text with commands |
| `toolbar` | `off`, or your own: `move \| point intersect \| segment line \| circle` (`\|` starts a new button) |
| `panel`, `controls`, `axes`, `grid` | `off` hides the object list, the buttons for the view, the axes, the grid |
| `steps` | Shows buttons that play the construction |
| `theme` | `light` (the standard), `dark`, `auto` (as the system) |
| `lang` | `en`, `vi`; without it the page decides |

### JavaScript

```js
const g = document.querySelector("geo-pen");
await g.ready;

g.run("A = (1, 2)\nB = (4, 3)\nc = Circle(A, B)"); // → ["A", "B", "c"]
g.value("A");                                     // → [1, 2, 0]
g.exact("x");                                     // → "√2/2", or undefined if none is known
g.set("A", [0, 0]);
g.setStyle(["c"], { color: "#c62828", fill: 0.2, dash: 1 });
g.setStyle("c", { when: "Distance(A, B) > 2" });  // shown only then
g.relations(["A", "c"]);                          // what the objects have to do with each other

g.addEventListener("change", (e) => {
  if (!e.detail.dragging) localStorage.setItem("figure", g.save());
});
g.load(g.save());
const picture = await g.png({ scale: 2 });         // or g.svg(), g.tikz()

g.run("f(x) = x^3 - 3x\ns = Study(f)");            // the table of variation of a function
g.study("s").max;                                 // → [["−1", "2"]], with everything else that was found
g.studySvg("s");                                  // the table as a picture, or g.studyTikz("s") for LaTeX
```

All members are described in [`web/geopen.d.ts`](web/geopen.d.ts), the commands in [`docs/commands.md`](docs/commands.md). A frame understands the
same calls as messages: `frame.contentWindow.postMessage({ geopen: "run", args: ["A = (1, 2)"], id: 1 }, "*")`. The answer is
`{ geopen: "result", id: 1, value }`. The properties `layout`, `tool`, `settings` and `step` work the same way: `args: ["3d"]` sets, no `args` asks.

With React, Vue, Svelte or Angular, import `geopen.js` once and write `<geo-pen>` like any other element.

`gallery.html` shows nineteen drawings, `index.html` is the editor as a full page that remembers the drawing.

## Build

Needs Rust, Node 20 or later and `wasm-bindgen`.

```bash
rustup target add wasm32-unknown-unknown
```

```bash
cargo install wasm-bindgen-cli --version 0.2.130 --locked
```

```bash
cd web && npm ci && npm run build && npm run serve
```

| Test | Command |
|---|---|
| Kernel | `cargo test -p geopen-core` |
| Graphs, calculus and algebra against another library | `judge/run.sh`, with a number for other random formulas. Needs `pip install python-flint numpy` |
| Browser | `cd web && npm test`, with `BROWSER=firefox` or `webkit` for the others |

## How it is made

```
crates/core    the kernel: objects, commands, tools, undo, files, cameras, hidden lines. Pure Rust without dependencies
crates/wasm    a thin layer that makes the kernel callable from JavaScript
web/src        the element: buttons, forms, keyboard, and a painter that draws the kernel's lists on a canvas
judge          compares graphs, zeros, integrals, algebra and all commands with Arb, a library that shares no code with the kernel
```

The kernel knows no browser. It takes pointer positions and returns a list of lines, areas and texts to draw, for the plane and for
space. An iOS app can use the same kernel and needs only its own painter and buttons; the kernel already compiles for
`aarch64-apple-ios` on every change. [`docs/architecture-options.md`](docs/architecture-options.md) explains the decision and the alternatives,
[`docs/function-graphs.md`](docs/function-graphs.md) how function graphs and calculus work, and what could come next.

Every object is defined by an expression over other objects. Moving a point computes only what depends on it. An object that is
impossible at the moment (the circles do not meet) is undefined, never wrong, and comes back when it is possible again.

## Rights

GeoPen shares no code, icons or texts with GeoGebra. A licence for this repository has not been chosen yet.
