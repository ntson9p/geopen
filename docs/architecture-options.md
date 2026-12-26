# How to build GeoPen: options, ranked

Research date: 24 December 2026. Goal: a 2D/3D geometry drawing tool like GeoGebra,
with a Rust core, that embeds in any website now and in a native iOS app later.

Items marked **[measured]** come from the code in [`research/spikes`](../research/spikes),
run for this study. Everything else links to its source.

## Recommendation

**Build a pure Rust core that also works out everything to be drawn, with a very thin
drawing layer and a native UI on each platform (option 1).** On the web the thin layer is
Canvas 2D, for both the flat view and the 3D view. On iOS it would be Core Graphics. This
is the option that was built.

| Rank | Option | Free for commercial use | iOS reuse | Smallest download **[measured]** | Effort to MVP |
|---|---|---|---|---|---|
| 1 | Rust core that outputs draw lists + thin native layers | Yes | Everything except a small drawing layer and the UI | 7 KB | High |
| 2 | Rust core + browser drawing (Canvas 2D + three.js) | Yes | Core only | 119 KB | Medium |
| 3 | Port GeoGebra's kernel to Rust | Yes, but the port must stay open source | Core only | Not measured | High |
| 4 | Everything in Rust with egui | Yes | Partial, not officially supported | 1,084 KB to 1,647 KB | Low to medium |
| 5 | No Rust: build on JSXGraph | Yes | Web view only | 204 KB | Lowest |
| 6 | Game engine (Bevy) or CAD kernel | Yes | Partial | 5,081 KB | High |

Sizes are brotli-compressed and cover only the drawing stack with a trivial scene, so a
real product will be larger. For comparison, GeoGebra's own geometry embed downloads
about **3.0 MB** compressed in 16 requests **[measured]**.

## Your three reasons, checked

**1. "GeoGebra is not freely usable for commercial websites": correct for the product,
not for the source code.** GeoGebra's [licence page](https://www.geogebra.org/license)
(updated November 2025) splits it up:

- The apps, installers and web services are for non-commercial use only.
- The interface translations, icons and styles are CC BY-NC-SA, so also non-commercial.
- The Java **source code** is EUPL v1.2. You may use it commercially, but a derived work
  must stay open source. That is what makes option 3 possible.

A paid licence also exists. An undated [GeoGebra page](https://www.geogebra.org/m/d8uvskeh)
lists $0.20 per end user per year, and $99 for a first pilot year. Ask them for a current
quote before you invest in a rewrite, because this is the real price of doing nothing.

**2. "Improve performance using Rust": achievable, but Rust itself is not the reason.**
We dragged a point in the same construction in four systems **[measured]**:

| Time per drag step | 129 objects | 1,329 objects |
|---|---|---|
| Rust in WebAssembly (our test) | 0.002 ms | 0.017 ms |
| Plain JavaScript (same design) | 0.002 ms | 0.022 ms |
| GeoGebra, screen updates off | 0.2 ms | 2.3 ms |
| JSXGraph, drawing off | 0.18 ms | 3.3 ms |
| JSXGraph, drawing on (canvas) | 1.0 ms | 9.0 ms |

Our test does far less than a finished product, so expect the gap to shrink. For normal
drawings GeoGebra is already fast enough; the difference shows on large ones.

Rust and carefully written JavaScript are about equally fast here. The large gap is
between a lean design and a heavy one. The gains users will notice come from a small
download, recomputing only what changed, and drawing on the GPU. The reasons to choose
Rust are one core shared by web and iOS, strict types, and good testing tools.

**3. "Native iOS app later": this should drive the design.** It is the main reason
option 1 beats option 2. Rust code with UniFFI bindings type-checks for iOS **[measured]**.
Linking and running on a device needs a Mac and has not been tried.

## The options

### 1. Rust core that outputs draw lists + thin native layers (recommended)

One Rust library holds the geometry, tools, selection, undo, file format, cameras, hit
testing and the shapes to draw. It outputs a plain list ("stroke this curve", "fill these
triangles"). Each platform has a small layer that only carries out that list. The web gets
a custom element with a TypeScript toolbar; iOS gets SwiftUI through UniFFI.

**Pros**
- Almost everything is shared by web and iOS, including the 3D logic.
- Very small: 7 KB for a Canvas 2D layer **[measured]**.
- No WebGL, so no graphics driver bugs and no limit on figures per page.
- The browser draws curves, dashes and text, so quality is high and no fonts are shipped.
- Hidden edges are computed exactly in 64-bit, not with a graphics card's depth buffer.
- The draw list can be tested without a browser, and gives SVG export of 3D figures too.
- Real HTML controls, so keyboards, screen readers and mobile text input work normally.

**Cons**
- We write the 3D drawing: transparent surfaces, hidden dashed edges, outlines, labels.
  This is the hardest part.
- Not suited to large surface meshes such as `z = f(x, y)` graphs. Those would need a
  WebGL layer later.
- Curved surfaces that cut through each other are layered approximately, which shows if
  you make them opaque.
- The interface is written twice, once per platform.

**Why not `wgpu`, which would give one renderer for all platforms?** It was our first
choice, and it lost on measurements. Its WebGL2 fallback costs 620 KB against 36 KB for
WebGPU only **[measured]**, and 13% of users would need it. It also had five major releases
between October 2025 and December 2026
([changelog](https://github.com/gfx-rs/wgpu/blob/trunk/CHANGELOG.md)). It remains a good
way to write the iOS layer: the same Rust source type-checks for iOS **[measured]**.

### 2. Rust core + browser drawing

Same core as option 1, but it hands a list of shapes to JavaScript, which draws 2D with
Canvas 2D and 3D with three.js.

**Pros**
- Fastest route to a good web MVP. three.js already solves cameras, lights and picking.
- Small and mature: 7 KB for Canvas 2D plus 112 KB for three.js **[measured]**.
- Text, printing and image export are easy in the browser.

**Cons**
- The drawing code cannot move to iOS, so the 3D renderer is written a second time.
- 2D and 3D go through different code, so they can look and behave differently.
- three.js does not provide geometry-style hidden dashed lines or exact outlines of
  spheres and cones. We would still write those.

*Choose this if* shipping the web version soon matters more than iOS.

### 3. Port GeoGebra's kernel to Rust

Translate GeoGebra's Java into Rust, or build on
[geokernel](https://github.com/jash90/geokernel), which already does this.

**Pros**
- Inherits decades of edge-case handling and the closest match to GeoGebra's behaviour.
- geokernel already covers much of 2D, reads `.ggb` files and is tested against recorded
  GeoGebra values.

**Cons**
- The port stays under the EUPL, which
  [also covers software offered over a network](https://interoperable-europe.ec.europa.eu/collection/eupl/faqs).
  You must publish the kernel's source, so competitors can use it too. The EU's guidance
  says linking to it does not affect your other code. Have a lawyer confirm that.
- geokernel calls itself early. It has no 3D and is a desktop app today.
- GeoGebra's icons, translations, name and logo still cannot be used.
- It is not "from scratch", and it carries over an old design.

*Choose this if* matching GeoGebra matters most and an open-source core is acceptable.

### 4. Everything in Rust with egui

The interface and the drawing are both Rust, painted on one canvas.

**Pros**
- One language, and the quickest way to a working prototype.
- Very good for internal tools and debugging views.

**Cons**
- Its own [documentation](https://github.com/emilk/egui/blob/main/crates/eframe/README.md)
  lists "serious downsides" on the web: the mobile keyboard "doesn't always work", there is
  no proper screen reader support, and text editing is worse than in a normal page. It
  suggests egui where those matter less. That rules it out for schools and "any website".
- iOS is not among its listed platforms.
- Largest download of the practical options.

### 5. No Rust: build on JSXGraph

[JSXGraph](https://jsxgraph.org) is a mature JavaScript geometry library, available under
the MIT licence, that already has 3D objects.

**Pros**
- Solves reason 1 almost immediately, and can be used in closed commercial products.
- Years of real classroom use.

**Cons**
- Much slower per drag step than a lean core (see the table above).
- It is a library, not a finished tool. We would still build the whole editor.
- On iOS it only runs inside a web view.

*Choose this if* reason 1 is the only one that truly matters.

### 6. Game engine or CAD kernel (not recommended)

- **Bevy** draws 3D well, but ships a whole engine: 5,081 KB before any geometry **[measured]**.
- **CAD kernels** such as [Truck](https://crates.io/crates/truck-modeling) model solid parts
  for manufacturing. They do not provide the live "drag a point and everything follows"
  model, which is the heart of this product.
- **Vello** is a strong Rust 2D renderer (140 KB **[measured]**), but it has no 3D, and its
  documentation says some failures still
  [panic instead of returning an error](https://docs.rs/vello_gpu).

## Design decisions that matter most

These apply to options 1 and 2.

**Points that jump while dragging.** A line crosses a circle at two points. When you drag,
the program must decide which is which. It is
[proven](https://arxiv.org/abs/1510.05464) that no program can be both fully predictable
and always smooth here, and smooth tracking in general is
[NP-complete](https://arxiv.org/abs/1505.03432). GeoGebra has a "continuity" setting;
its 3.0 release notes say it is off by default (seen in a search excerpt, not the full page).
*Proposal:* always predictable, so the same positions give the same drawing, with careful
labelling of the two solutions so that visible jumps are rare.

**Numbers.** Use 64-bit floats with one central tolerance rule, and make "undefined" a
normal value (for example, two circles that no longer meet). Exact arithmetic is too slow
for dragging. Convert to 32-bit only at the last step, relative to the camera, so that deep
zoom stays sharp.

**Working on any website.** Three real obstacles showed up in testing **[measured]**:

| Obstacle | Result | Answer |
|---|---|---|
| Sites with a strict security policy block WebAssembly | Blocked | Offer an iframe embed, which worked, or ask the site to allow `wasm-unsafe-eval` |
| Chromium keeps only 16 WebGL contexts alive per page | 40 figures: only 16 survived | Do not use WebGL |
| Optimising with every WebAssembly feature on | The module would not load in Chromium | Fix the list of allowed features in the build |

**Browser graphics support.** WebGL2 reaches 97% of users; WebGPU 87% fully
([caniuse data](https://github.com/Fyrd/caniuse), 17 December 2026). Figma also found that
WebGPU can fail in the middle of a session, and
[built a live fallback to WebGL](https://www.figma.com/blog/figma-rendering-powered-by-webgpu/).
*Decision:* use neither. Canvas 2D works everywhere and is enough for this kind of drawing.

**Text.** Let the browser and iOS draw labels. This avoids shipping fonts and handles
Vietnamese, Chinese, Arabic and other scripts correctly.

## About "zero bugs"

Nobody can promise zero bugs, and drawing code depends on graphics drivers we do not
control. What we can do is make bugs rare and catch them early:

- **Theorem tests.** Build thousands of random constructions and check facts that must hold,
  such as the three medians meeting in one point.
- **Fuzzing.** Random tools, drags, undo and redo. The core must never crash, and undo must
  restore the exact state.
- **Picture tests.** Compare rendered images on every change.
- **Real devices.** Safari on iPhone, a low-cost Android phone, Chrome, Firefox and Edge.
- **No GeoGebra as an automatic test reference** without legal advice, because the apps are
  for non-commercial use.

## What was built

Option 1, from the kernel to the finished editor. [README](../README.md) describes how to use it.

| Step | Content | Checked by |
|---|---|---|
| 1. Core | Objects, dependencies, undo, save and load | Classical theorems in random positions, random editing with undo, every documented command |
| 2. 2D tool | Points, lines, circles, polygons, conics, angles, measurements, transformations, paths | Every tool in the kernel; the interface with mouse, touch and keyboard in a real browser |
| 3. Embedding | One HTML element, JavaScript API, one-file and frame versions | Tests with a strict security policy, 40 figures, hidden tabs, hostile page styles, printing |
| 4. 3D tool | Points, lines, planes, spheres, prisms, pyramids, regular solids, cones, cylinders, frustums, cross-sections, divided solids, nets | Hidden lines and the order of opaque bodies compared with a slow independent method on random scenes |
| 5. Hardening | Chromium, Firefox and WebKit on every change; compiles for iOS on every change | GitHub Actions |

The finished editor downloaded **330 KB** (brotli), about a ninth of GeoGebra's embed. With function graphs, calculus and exact algebra,
which came later, it was **974 KB**, under a third of it, and with limits and the study of functions it is **1,144 KB**. In a drawing with 602 objects, one
step of dragging takes 0.6 ms in the kernel. Painting is the browser's work: 130 objects at normal density ran at 60
frames per second on the test machine, which has no graphics card, and 602 objects at 20.

Left out on purpose at that time: algebra system, spreadsheet, function graphs, statistics, `.ggb` import. Function graphs and algebra have
been added since: see [function-graphs.md](function-graphs.md).

**Legal hygiene for options 1 and 2:** do not copy or translate GeoGebra's source, icons,
texts or toolbar artwork, and do not use its name in ours. Ideas and geometry are free to
use. This is not legal advice.

## What has not been checked

- Drawing speed on real graphics hardware and on phones. The test machine has no graphics card.
- A real iPhone, iPad or Android device. Touch was tested with emulated events.
- Safari on a Mac with an Apple chip, drawing on its graphics chip. On GitHub's virtual machines of this kind, WebKit
  stops drawing any canvas after a few pages, also on a page with one rectangle and without GeoPen. There the tests
  run with canvases in main memory and pass. On Macs with an Intel chip they run unchanged and pass.
- Real screen readers. Names, roles and contrast were checked with an automatic tool (axe-core), which finds nothing.
- Vietnamese texts by a native speaker.
- WebGPU output of the alternatives. Software WebGPU is broken on the test machine: a
  plain JavaScript test failed as well. The WebGL2 builds do draw correctly.
- Whether the name "GeoPen" is free to use as a trademark.
