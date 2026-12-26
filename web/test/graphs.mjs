// Functions: typing them, tools, tables and axes with their own scales.
import { readFileSync } from "node:fs";
import { eq, near, ok, test } from "./lib.mjs";

const pick = async (t, label) => {
  const b = t.el("[data-group=function]");
  await b.click();
  if (!(await t.el(".menu").count())) await b.click();
  await t.el(".pop .item").filter({ hasText: new RegExp(`^${label}$`) }).click();
};
/** A row as it is read, without the kind that only screen readers hear */
const row = (t, i) => t.g((g, i) => {
  const e = g.shadowRoot.querySelectorAll(".row .txt")[i].cloneNode(true);
  e.querySelector(".sr").remove();
  e.querySelector("br")?.replaceWith("\n");
  return e.textContent;
}, i);
const kinds = (t) => t.g((g) => g.objects.map((o) => o.kind + " " + o.def));
const cells = (t) => t.g((g) => [...g.shadowRoot.querySelectorAll(".sheet tr")].map((r) => [...r.children].map((c) => c.textContent).join(" ")));
/** Colour that most of the points along a graph have */
const drawn = async (t, f) => (await t.settle(), t.g((g, f) => {
  const c = g.shadowRoot.querySelector("canvas");
  const s = JSON.parse(g.save()).view2;
  const k = c.width / c.clientWidth;
  const [y, x0] = [new Function("x", "return " + f), s[0]];
  let hits = 0, all = 0;
  for (let i = -100; i <= 100; i += 7) {
    const x = x0 + i / s[2];
    const [u, v] = [c.clientWidth / 2 + i, c.clientHeight / 2 - (y(x) - s[1]) * s[2] * (s[5] ?? 1)];
    if (!(v > 5 && v < c.clientHeight - 5)) continue;
    all++;
    const [r, gr, b] = c.getContext("2d").getImageData(Math.round(u * k), Math.round(v * k), 1, 1).data;
    if (Math.max(r, gr, b) - Math.min(r, gr, b) > 60) hits++;
  }
  return all > 5 && hits / all > 0.9;
}, f));

test("a function from its form, with sliders", async (t) => {
  await pick(t, "Function");
  ok((await t.el(".ask").innerText()).includes("f(x) ="), "name");
  await t.p.keyboard.type("a x^3 - 3x +");
  await t.p.keyboard.press("Enter");
  ok((await t.el(".ask .err").textContent()).includes("cannot be read"), "error");
  await t.p.keyboard.press("Backspace");
  await t.p.keyboard.press("Enter");
  ok(!(await t.el(".ask").isVisible()), "closed");
  eq(await kinds(t), ["number 1", "function a * x^3 - 3 * x"]);
  eq(await row(t, 1), "f(x) = ax³ − 3x\nx³ − 3x");
  ok(await drawn(t, "x**3 - 3*x"), "drawn");
  await t.g((g) => g.set("a", 0.5));
  await t.settle();
  eq(await row(t, 1), "f(x) = ax³ − 3x\n0.5x³ − 3x");
  ok(await drawn(t, "0.5*x**3 - 3*x"), "drawn again");
  // The next one gets the next name. A whole equation is fine as well.
  await pick(t, "Function");
  ok((await t.el(".ask").innerText()).includes("g(x) ="), "next name");
  await t.p.keyboard.type("y = sin(x)");
  await t.p.keyboard.press("Enter");
  eq(await row(t, 2), "g(x) = sin(x)");
  eq(await t.g((g) => [g.value("g", 0), g.value("f", 2), g.value("f"), g.value("f", NaN)]), [0, -2, null, null]);
  // Editing in the list keeps the letters.
  await t.el(".row .txt").nth(2).dblclick();
  eq(await t.el(".edit").inputValue(), "sin(x)");
  await t.p.keyboard.type("b cos(x), x < 1");
  await t.p.keyboard.press("Enter");
  ok((await t.names()).includes("b"), "a new slider");
  ok((await row(t, 3)).startsWith("g(x) = b·cos(x), x < 1"), await row(t, 3));
});

test("tools for functions", async (t) => {
  await t.run("f(x) = x^3 - 3x\ng(x) = 2sin(x)");
  await pick(t, "Zeros");
  ok((await t.el(".hint").innerText()).includes("Select a graph"), "hint");
  await t.click(-1, 2);
  eq((await kinds(t)).slice(2), ["point Root(f, 1)", "point Root(f, 2)", "point Root(f, 3)"]);
  await t.click(1.5, 2 * Math.sin(1.5));
  ok(/endlessly many.*[x] in −[\d.]+ … [\d.]+$/.test(await t.el(".toast").innerText()), await t.el(".toast").innerText());
  await t.p.keyboard.press("ControlOrMeta+z");
  eq((await t.names()).length, 5);
  await pick(t, "Integral");
  await t.click(1.5, 2 * Math.sin(1.5));
  await t.click(0, 0);
  await t.click(2.5, 0);
  eq((await kinds(t)).at(-1), "number Integral(g, x(B), x(D))");
  near(await t.g((g) => g.value(g.objects.at(-1).name)), 2 - 2 * Math.cos(2.5), 1e-12);
  // The bars ask how many there shall be.
  await pick(t, "Upper sum");
  await t.click(-1, 2);
  await t.click(-2, 0);
  await t.click(-4, 0);
  ok((await t.el(".ask").innerText()).startsWith("How many bars?"), "asks");
  await t.p.keyboard.press("Enter");
  ok((await kinds(t)).at(-1).endsWith(", 8)"), (await kinds(t)).at(-1));
  // Nothing there: a word, and no object
  const n = (await t.names()).length;
  await t.run("k(x) = x^2 + 1");
  await t.tool("root");
  await t.click(0, 1);
  eq(await t.el(".toast").innerText(), "There are none at the moment: Root(k)");
  eq((await t.names()).length, n + 1);
});

test("messages about functions", async (t) => {
  const say = (s) => t.g((g, s) => { try { return g.run(s).join(); } catch (e) { return e.key + ": " + e.message; } }, s);
  eq(await say("Root(sin(x))"), "range: There can be endlessly many. Say where to look, for example Root(sin(x), -5, 5)");
  eq(await say("Root(sin(x), 0, 1000)"), "many: There are too many, or they lie too close together. Choose a smaller range of x: Root(sin(x), 0, 1000)");
  eq(await say("Root(floor(x), 0, 1)"), "flat: This is so on a whole part of the axis and not at single points: Root(floor(x), 0, 1)");
  eq(await say("Distance(x, 2)"), "arguments: These arguments do not fit: Distance(function, number)");
  await t.g((g) => g.setAttribute("lang", "vi"));
  eq(await say("Distance(x, 2)"), "arguments: Tham số không phù hợp: Distance(hàm số, số)");
  eq(await say("Root(x^2 + 1)"), "none: Hiện tại không có: Root(x^2 + 1)");
  // What a proof is missing for is marked, in the list and in the table.
  await t.run("w = Integral(sin(e^(30x)), 0, 1)");
  await t.settle();
  eq(await t.el(".row.undef .val").innerText(), "? (chưa biết)");
  // Of this one, the first digits are known.
  await t.run("w = Integral(floor(100000 sin(x)), 0, 1)");
  await t.settle();
  eq(await t.el(".row.undef").count(), 0);
  eq(await t.el(".row .val").innerText(), "≈ 45970");
});

test("table of values", async (t) => {
  await pick(t, "Table of values");
  ok((await t.el(".sheet").innerText()).includes("There is no function yet"), "nothing yet");
  await t.run("a = 1\nf(x) = a/x\ng(t) = sqrt(t)\nh(x) = x^2");
  eq((await cells(t)).slice(0, 2), ["x f(x) g(t) h(x)", "−5 −0.2 – 25"]);
  eq((await cells(t)).length, 12);
  const [from, to, step] = [0, 1, 2].map((i) => t.el(".sheet input").nth(i));
  await from.fill("0");
  await to.fill("pi");
  await step.fill("pi/4");
  await step.press("Enter");
  eq(await cells(t), ["x f(x) g(t) h(x)", "0 – 0 0", "0.79 1.27 0.89 0.62", "1.57 0.64 1.25 2.47", "2.36 0.42 1.53 5.55", "3.14 0.32 1.77 9.87"]);
  await t.g((g) => g.set("a", 10));
  await t.settle();
  eq((await cells(t))[2], "0.79 12.73 0.89 0.62");
  await step.fill("0");
  await step.press("Enter");
  ok((await t.el(".sheet .err").innerText()).includes("greater than 0"), "a step of 0");
  await step.fill("0,001");
  await step.press("Enter");
  ok((await t.el(".sheet .err").innerText()).includes("too long"), "too long");
  await step.fill("1,5");
  await step.press("Enter");
  eq(await t.el(".sheet .err").textContent(), "");
  eq((await cells(t)).slice(1), ["0 – 0 0", "1.5 6.67 1.22 2.25", "3 3.33 1.73 9"]);
  // For a spreadsheet
  await t.g((g) => g.set("a", -10));
  await t.settle();
  await t.el(".sheet .btn").click();
  eq(await t.p.evaluate(() => navigator.clipboard.readText()), "x\tf(x)\tg(t)\th(x)\n0\t\t0\t0\n1.5\t-6.67\t1.22\t2.25\n3\t-3.33\t1.73\t9");
  // Of one function, from its menu
  await t.el(".row .more, .row [aria-label='Menu h']").last().click();
  await t.el(".menu .item", { hasText: "Table of values" }).click();
  eq((await cells(t))[0], "x h(x)");
  await t.g((g) => g.delete("h"));
  eq((await cells(t))[0], "x f(x) g(t)");
  // It gives way to the style, and Escape closes it.
  await t.el("[data-key=style]").click();
  ok(!(await t.el(".sheet").isVisible()), "one card at a time");
  await pick(t, "Table of values");
  ok(!(await t.el(".card").isVisible()), "the other way round");
  await t.p.keyboard.press("Escape");
  ok(!(await t.el(".sheet").isVisible()), "closed");
  eq(await t.g((g) => g.shadowRoot.activeElement.localName), "canvas");
}, { context: { permissions: ["clipboard-read", "clipboard-write"] }, engine: "chromium" });

test("axes with their own scales", async (t) => {
  await t.run("f(x) = x^4 / 20");
  await t.el("[data-key=menu]").click();
  eq(await t.el(".menu .ratio").inputValue(), "1");
  await t.el(".menu .ratio").selectOption({ label: "1 : 5" });
  near(await t.g((g) => g.ratio), 0.2, 1e-12);
  await t.p.keyboard.press("Escape");
  await t.settle();
  ok(await drawn(t, "x**4 / 20"), "drawn");
  // Dragging an axis
  const [x, y] = await t.at(0, 0);
  await t.p.keyboard.down("Shift");
  await t.p.mouse.move(x + 100, y + 2);
  eq(await t.g((g) => g.shadowRoot.querySelector("canvas").style.cursor), "ew-resize");
  await t.p.mouse.move(x + 2, y - 100);
  eq(await t.g((g) => g.shadowRoot.querySelector("canvas").style.cursor), "ns-resize");
  await t.p.mouse.down();
  await t.p.mouse.move(x + 2, y - 150);
  await t.p.mouse.move(x + 2, y - 200);
  await t.p.mouse.up();
  await t.p.keyboard.up("Shift");
  near(await t.g((g) => g.ratio), 0.4, 0.01);
  const file = await t.g((g) => g.save());
  await t.g((g) => (g.ratio = 1));
  await t.g((g, f) => g.load(f), file);
  near(await t.g((g) => g.ratio), 0.4, 0.01);
  // Back to equal units
  await t.p.mouse.click(x + 150, y + 90, { button: "right" });
  await t.el(".menu .item", { hasText: "1 : 1" }).click();
  eq(await t.g((g) => g.ratio), 1);
  await t.g((g) => [0, -1, NaN, Infinity].forEach((v) => (g.ratio = v)));
  eq(await t.g((g) => g.ratio), 1);
});

test("the style of graphs and areas", async (t) => {
  await t.run("f(x) = x^2\ni = Integral(f, 0, 2)");
  await t.el("[data-key=style]").click();
  await t.g((g) => g.select(["f"]));
  eq(await t.g((g) => [...g.shadowRoot.querySelectorAll(".card .field > span")].map((s) => s.textContent)), ["Line width", "Line style", "Label", "Caption", "Leave a trace", "Show only if"]);
  await t.g((g) => g.select(["i"]));
  eq(await t.g((g) => [...g.shadowRoot.querySelectorAll(".card .field > span")].map((s) => s.textContent)), ["Line width", "Opacity", "Line style", "Label", "Caption", "Show only if"]);
});

test("graphs in every export, and for visitors", async (t) => {
  await t.run("a = 2\nf(x) = If(x < 0, x^2, x < 1, a, 1/(x - 1))\nIntegral(f, -2, 0)\nLowerSum(sin(x), 0, 3, 6)\nAsymptote(f)");
  for (const v of ["2d", "3d"]) {
    const [svg, tikz] = await t.g((g, v) => [g.svg(v), g.tikz(v)], v);
    ok(svg.length > 2000 && tikz.length > 1000 && !/NaN|Infinity|undefined/.test(svg + tikz), v);
    ok(await t.g(async (g, v) => (await g.png({ view: v })).size > 5000, v), "png");
  }
  await t.g((g) => ((g.readOnly = true), g.setAttribute("panel", "on")));
  await t.el(".row [aria-label='Menu f']").click();
  await t.el(".menu .item", { hasText: "Table of values" }).click();
  eq((await cells(t)).slice(5, 9), ["−1 1", "0 2", "1 –", "2 1"]);
  await t.g((g) => (g.set("a", 3), 0));
  await t.settle();
  eq((await cells(t))[6], "0 3");
});

test("equations y = … are functions, and nothing is made twice", async (t) => {
  await t.run("y = x^2\ny = 2x + 1");
  eq(await t.g((g) => [g.value("c", 3), g.value("f", 3), g.objects.map((o) => o.graph)]), [9, 7, [true, true]]);
  await pick(t, "Derivative");
  await t.click(1.5, 2.25);
  eq((await kinds(t))[2], "function c'(x)");
  await t.click(1.5, 2.25);
  eq((await kinds(t)).length, 3);
  ok((await t.el(".toast").innerText()).includes("exists already"), "told");
  // Lines of a drawing are not in the table by themselves.
  await pick(t, "Table of values");
  eq((await cells(t))[0], "x g(x)");
  await t.p.keyboard.press("Escape");
  await t.el(".row .more, .row [aria-label='Menu c']").first().click();
  await t.el(".menu .item", { hasText: "Table of values" }).click();
  eq((await cells(t)).slice(0, 2), ["x c(x)", "−5 25"]);
});

test("a sign < that HTML reads as an element", async (t) => {
  eq(await kinds(t), ["function 2 * x"]);
  ok((await t.el(".fail").innerText()).includes("write &lt;"), "told");
}, { errors: true, html: `<!doctype html><script type="module" src="geopen.js"></script><geo-pen lang="en" style="height:500px">
g(x) = 2x
f(x) = x^2, 0<x<2
</geo-pen>` });

test("typing functions in the content of the element", async (t) => {
  eq(await kinds(t), ["function 1 / x", "function If(x > 0, x^2)", "number 1", "function k * f(x)"]);
  eq(await t.g((g) => [g.layout, g.shadowRoot.querySelectorAll(".fail").length]), ["2d", 0]);
}, { html: `<!doctype html><script type="module" src="geopen.js"></script><geo-pen lang="en" style="height:500px">
f(x) = 1/x
g(x) = x^2, x > 0
h(x) = k f(x)
</geo-pen>` });
