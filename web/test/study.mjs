// Function study: the table of variation in the list, in its window and in files.
import { readFileSync } from "node:fs";
import { eq, ok, test } from "./lib.mjs";

const open = (t) => t.g((g) => !g.shadowRoot.querySelector(".study").hidden);
/** The facts of the window, each with its name */
const facts = (t) => t.g((g) => {
  const out = {};
  let last;
  for (const e of g.shadowRoot.querySelectorAll(".study dl > *")) {
    if (e.localName === "dt") last = e.textContent;
    else if (e.localName === "dd") out[last] = [...e.childNodes].filter((n) => n.localName !== "br").map((n) => n.textContent);
    else (out.notes ??= []).push(e.textContent);
  }
  return out;
});
const head = (t) => t.el(".study .head span").textContent();
/** The numbers of a table, in the order in which they are drawn */
const numbers = (t, sel) => t.g((g, sel) => [...g.shadowRoot.querySelectorAll(sel + " text")].map((e) => e.textContent).join(""), sel);
const menu = async (t, row, label) => {
  await t.el(".row .b").nth(row).click();
  await t.el(".pop .item").filter({ hasText: label }).first().click();
  await t.settle();
};

test("a study stands in the list as a table", async (t) => {
  eq(await t.run("f(x) = x^3 - 3x\nStudy(f)"), ["f", "study1"]);
  await t.settle();
  eq(await t.el(".draw svg").count(), 1);
  // The kernel writes the picture as text. Every element and attribute of it has to arrive.
  const [is, wanted] = await t.g((g) => {
    const flat = (e) => [e.localName, ...[...e.attributes].filter((a) => !["xmlns", "class", "width", "height"].includes(a.name)).map((a) => a.name + "=" + a.value), e.children.length ? "" : e.textContent, ...[...e.children].map(flat)].join("|");
    return [flat(g.shadowRoot.querySelector(".draw svg")), flat(new DOMParser().parseFromString(g.studySvg("study1", "currentColor"), "image/svg+xml").documentElement)];
  });
  eq(is, wanted);
  // It is not in the drawing, so nothing of the style belongs to it.
  await t.el(".row .b").nth(1).click();
  const labels = await t.el(".pop .item").allTextContents();
  ok(labels.includes("Rename…") && labels.includes("Table of variation…") && !labels.some((l) => /^(Show|Colour|Style|Properties|Trace)/.test(l)), labels.join());
});

test("the window tells everything about a function", async (t) => {
  await t.run("f(x) = (x^2 - 3x + 3)/(x - 1)\nStudy(f)");
  await t.settle();
  await t.el(".draw").click();
  ok(await open(t));
  eq(await head(t), "f(x) = (x² − 3x + 3)/(x − 1)");
  eq(await facts(t), {
    Domain: ["x ≠ 1"], Symmetry: ["centre (1, −1)"], Zeros: ["none"], "y-intercept": ["y = −3"], Derivative: ["f′(x) = x(x − 2)/(x − 1)²"],
    Increasing: ["(−∞, 0), (2, +∞)"], Decreasing: ["(0, 1), (1, 2)"], "Local maximum": ["y = −3 at x = 0"], "Local minimum": ["y = 1 at x = 2"],
    "Largest value": ["none"], "Smallest value": ["none"],
    Limits: ["x → −∞: y → −∞", "x → 1⁻: y → −∞", "x → 1⁺: y → +∞", "x → +∞: y → +∞"],
    Asymptotes: ["vertical: x = 1", "oblique: y = x − 2 (x → ±∞)"],
  });
  // The same for somebody who hears the page
  eq(await t.g((g) => [...g.shadowRoot.querySelectorAll(".study tr")].map((r) => [...r.children].map((c) => c.textContent))), [
    ["x", "−∞", "…", "0", "…", "1", "…", "2", "…", "+∞"],
    ["f′(x)", "", "+", "0", "−", "no value", "−", "0", "+", ""],
    ["f(x)", "−∞", "rises", "−3", "falls", "left −∞, right +∞", "falls", "1", "rises", "+∞"],
  ]);
  await t.g((g) => g.setAttribute("lang", "vi"));
  await t.settle();
  const vi = await facts(t);
  eq([vi["Tập xác định"], vi["Đồng biến"], vi["Cực đại"], vi["Tiệm cận"]], [["x ≠ 1"], ["(−∞; 0), (2; +∞)"], ["y = −3 tại x = 0"], ["đứng: x = 1", "xiên: y = x − 2 (x → ±∞)"]]);
  // Escape closes the window and leaves the keyboard where it came from.
  await t.p.keyboard.press("Escape");
  ok(!(await open(t)));
  ok(await t.g((g) => g.shadowRoot.activeElement?.classList.contains("draw")), "focus");
  await t.p.keyboard.press("Enter");
  ok(await open(t));
});

test("a study says what it is about", async (t) => {
  await t.run("f(x) = sin(x) + cos(x)\nStudy(f)\ng(x) = x^4 - 2x^2\nStudy(g, -1, 3)\nh(x) = ln(x)\nStudy(h)");
  await t.settle();
  await t.el(".draw").nth(0).click();
  let f = await facts(t);
  eq([f.Period, f.notes, f["Largest value"]], [["2π"], ["The table and what follows are about one period."], ["y = √2 at x = π/4"]]);
  await t.g((g) => g.shadowRoot.querySelectorAll(".draw")[1].click());
  f = await facts(t);
  eq([f.notes, f["Largest value"], f["Smallest value"]], [["All of this is only about x from −1 to 3."], ["y = 63 at x = 3"], ["y = −1 at x = −1 and x = 1"]]);
  await t.g((g) => g.shadowRoot.querySelectorAll(".draw")[2].click());
  f = await facts(t);
  eq([f.Domain, f["y-intercept"], f.Asymptotes, f.Symmetry], [["x > 0"], undefined, ["vertical: x = 0"], undefined]);
  eq(await head(t), "h(x) = ln(x)");
});

test("a table of variation follows a slider", async (t) => {
  await t.run("a = 3\nf(x) = x^3 - a x\nStudy(f)");
  await t.settle();
  await t.el(".draw").click();
  ok((await facts(t)).Increasing[0].includes("(1, +∞)"));
  const before = await numbers(t, ".draw");
  await t.g((g) => g.set("a", 0));
  await t.settle();
  await t.p.waitForTimeout(400);
  eq((await facts(t)).Increasing, ["(−∞, +∞)"]);
  ok((await numbers(t, ".draw")) !== before, "the list");
  eq(await numbers(t, ".draw"), await numbers(t, ".study"));
  // What is deleted closes its window.
  await t.g((g) => g.delete("f"));
  await t.settle();
  ok(!(await open(t)));
  await t.g((g) => g.undo());
  await t.settle();
  eq(await t.el(".draw svg").count(), 1);
});

test("a study without values shows no table", async (t) => {
  await t.run("a = 1\nf(x) = sqrt(a - x^2)\nStudy(f)");
  await t.settle();
  await t.el(".draw").click();
  await t.g((g) => g.set("a", -1));
  await t.settle();
  await t.p.waitForTimeout(400);
  ok(await open(t));
  eq(await t.el(".study .pic").count(), 0);
  eq(await t.g((g) => [g.study("study1"), g.studySvg("study1"), g.studyTikz("study1"), g.studySvg("nobody")].map((v) => v === undefined)), [true, true, true, true]);
  await t.g((g) => g.set("a", 4));
  await t.settle();
  await t.p.waitForTimeout(400);
  eq((await facts(t)).Domain, ["−2 ≤ x ≤ 2"]);
});

test("the menu and the tool study a function", async (t) => {
  await t.run("f(x) = x^2");
  await menu(t, 0, "Function study");
  ok(await open(t));
  eq(await t.names(), ["f", "study1"]);
  await t.p.keyboard.press("Escape");
  // There is a study already.
  await menu(t, 0, "Function study");
  ok(await open(t));
  eq(await t.names(), ["f", "study1"]);
  await t.el(".study .head .b").click();
  ok(!(await open(t)));
  await t.run("g(x) = x^3");
  await t.tool("study");
  await t.click(1.5, 3.375);
  await t.settle();
  ok(await open(t), "tool");
  eq(await head(t), "g(x) = x³");
  // It leaves the window with one step back.
  await t.g((g) => g.undo());
  await t.settle();
  ok(!(await open(t)));
  // What cannot be studied is said.
  await t.run("h(x) = sin(x^2)");
  await menu(t, 3, "Function study");
  ok(!(await open(t)));
  ok((await t.el(".toast").textContent()).includes("Study(h, "), await t.el(".toast").textContent());
});

test("only one window at a time", async (t) => {
  await t.run("f(x) = x^2\nStudy(f)");
  await t.settle();
  const shown = () => t.g((g) => ["card", "sheet", "study"].filter((c) => !g.shadowRoot.querySelector(".main > ." + c).hidden));
  await t.el('.top [data-key="style"]').click();
  eq(await shown(), ["card"]);
  await t.el(".draw").click();
  eq(await shown(), ["study"]);
  await menu(t, 0, "Table of values");
  eq(await shown(), ["sheet"]);
  await menu(t, 1, "Table of variation");
  eq(await shown(), ["study"]);
  await t.el('.top [data-key="style"]').click();
  eq(await shown(), ["card"]);
});

test("a table of variation becomes a file", async (t) => {
  await t.run("f(x) = (x + 1)/sqrt(x^2 + 1)\nStudy(f)");
  await t.settle();
  await t.el(".draw").click();
  const down = async (s) => {
    const [d] = await Promise.all([t.p.waitForEvent("download"), t.el(".study .btn").filter({ hasText: s }).click()]);
    return [d.suggestedFilename(), readFileSync(await d.path())];
  };
  const [png, bytes] = await down("PNG");
  eq([png, ...bytes.subarray(1, 4)], ["geopen-study1.png", 80, 78, 71]);
  const [svg, text] = await down("SVG");
  eq(svg, "geopen-study1.svg");
  // A browser that opens the file sees nearly the same as in the PNG picture.
  const far = await t.p.evaluate(async ([png, svg]) => {
    const load = async (src) => Object.assign(new Image(), { src }).decode === undefined ? undefined : await new Promise((ok, no) => {
      const i = new Image();
      i.onload = () => ok(i);
      i.onerror = no;
      i.src = src;
    });
    const [a, b] = [await load("data:image/png;base64," + png), await load("data:image/svg+xml;base64," + svg)];
    const [w, h] = [a.naturalWidth / 3, a.naturalHeight / 3].map(Math.round);
    const ink = (i) => {
      const c = Object.assign(document.createElement("canvas"), { width: w, height: h });
      const x = c.getContext("2d");
      x.drawImage(i, 0, 0, w, h);
      const d = x.getImageData(0, 0, w, h).data;
      return [...Array(w * h).keys()].map((k) => (d[4 * k + 3] === 255 ? 255 - d[4 * k] : NaN));
    };
    const [p, q] = [ink(a), ink(b)];
    // Edges are a little different, so parts of 8 × 8 are compared.
    let most = 0, total = 0;
    for (let y = 0; y + 8 <= h; y += 8) for (let x = 0; x + 8 <= w; x += 8) {
      let s = 0;
      for (let k = 0; k < 64; k++) s += p[(y + (k >> 3)) * w + x + (k & 7)] - q[(y + (k >> 3)) * w + x + (k & 7)];
      most = Math.max(most, Math.abs(s) / 64);
    }
    for (const v of p) total += v;
    return [most, total > 1000, Math.abs(w - b.naturalWidth) <= 1];
  }, [bytes.toString("base64"), text.toString("base64")]);
  ok(far[0] < 30 && far[1] && far[2], far.join());
  ok((await t.g((g) => g.studyTikz("study1"))).includes("\\tkzTabInit"), "tikz");
});

test("the LaTeX of a table of variation is copied", async (t) => {
  await t.run("f(x) = x^3 - 3x\nStudy(f)");
  await t.settle();
  await t.el(".draw").click();
  await t.el(".study .btn").filter({ hasText: "LaTeX" }).click();
  await t.settle();
  eq(await t.p.evaluate(() => navigator.clipboard.readText()), await t.g((g) => g.studyTikz("study1")));
}, { context: { permissions: ["clipboard-read", "clipboard-write"] }, engine: "chromium" });

test("the study data for a page of its own", async (t) => {
  await t.run("f(x) = x^3 - 3x\ns = Study(f)");
  const s = await t.g((g) => g.study("s"));
  eq([s.label, s.slope, s.var, s.derivative, s.ranged, s.domain], ["f(x)", "f′(x)", "x", "3x² − 3", false, undefined]);
  eq(s.columns, [{ x: "−∞", slope: "far", right: "−∞" }, { x: "−1", slope: "0", y: "2" }, { x: "1", slope: "0", y: "−2" }, { x: "+∞", slope: "far", left: "+∞" }]);
  eq([s.spans, s.rising, s.falling, s.max, s.min], [["up", "down", "up"], [["−∞", "−1"], ["1", "+∞"]], [["−1", "1"]], [["−1", "2"]], [["1", "−2"]]]);
  const svg = await t.g((g) => g.studySvg("s", "#123456", "#fedcba"));
  ok(svg.includes("#123456") && svg.includes("#fedcba"));
  // Files keep it.
  await t.g((g) => g.load(g.save()));
  eq(await t.defs(), { f: "x^3 - 3 * x", s: "Study(f)" });
  eq((await t.g((g) => g.study("s"))).max, [["−1", "2"]]);
});

test("a study can be undone, done again, saved and loaded, and it goes with its function", async (t) => {
  await t.run("f(x) = x^3 - 3x");
  await t.run("s = Study(f)");
  const max = () => t.g((g) => g.study("s")?.max ?? null);
  const top = [["−1", "2"]];
  eq(await max(), top);
  await t.g((g) => g.undo());
  eq([await max(), await t.defs()], [null, { f: "x^3 - 3 * x" }]);
  await t.g((g) => g.redo());
  eq(await max(), top);
  // Another function under the same name, and back
  await t.run("f(x) = 4 - x^2");
  eq(await max(), [["0", "4"]]);
  await t.g((g) => g.undo());
  eq(await max(), top);
  await t.g((g) => g.delete("f"));
  eq(await t.defs(), {});
  await t.g((g) => g.undo());
  eq([await max(), await t.defs()], [top, { f: "x^3 - 3 * x", s: "Study(f)" }]);
  await t.g((g) => g.load(g.save()));
  eq(await max(), top);
});

test("a reader may look at a study", async (t) => {
  await t.run("f(x) = x^2\nStudy(f)");
  await t.g((g) => g.setAttribute("readonly", ""));
  await t.settle();
  const list = await t.g((g) => getComputedStyle(g.shadowRoot.querySelector(".panel")).display);
  if (list === "none") return;
  await t.el(".row .b").nth(1).click();
  eq(await t.el(".pop .item").allTextContents(), ["Table of variation…"]);
  await t.p.keyboard.press("Enter");
  await t.settle();
  ok(await open(t));
});

test("on a phone, a table of variation fits or can be moved", async (t) => {
  await t.run("f(x) = tan(x) - 2x\nStudy(f, -5, 5)");
  await t.settle();
  await t.g((g) => g.shadowRoot.querySelector(".draw").click());
  await t.settle();
  const [w, inside, moves, page] = await t.g((g) => {
    const s = g.shadowRoot.querySelector(".study");
    const r = s.getBoundingClientRect();
    const wide = s.querySelector(".wide");
    return [r.width, r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight, wide.scrollWidth > wide.clientWidth + 50, s.scrollWidth <= s.clientWidth + 1];
  });
  ok(w > 300 && inside && moves && page, [w, inside, moves, page].join());
}, { context: { viewport: { width: 390, height: 760 } } });
