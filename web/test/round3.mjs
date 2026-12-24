// Third review of the interface: whole tasks of teachers, pupils, readers and developers.
import { eq, ok, test } from "./lib.mjs";

const doc = (body, head = "") => `<!doctype html><meta name="viewport" content="width=device-width">${head}<script type="module" src="geopen.js"></script>${body}`;
const PHONE = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
const TRI = "A = (0,0)\nB = (4,0)\nC = (1,3)\nn = Polygon(A,B,C)";
const focus = (t) => t.g((g) => g.shadowRoot.activeElement?.localName);
const select = (t, ...names) => t.g((g, l) => g.select(l), names);
const row = (t, name) => t.el(".row", { has: t.p.locator("b", { hasText: new RegExp(`^${name}$`) }) });
const item = (t, name) => t.el(".menu .item", { hasText: name });
/** Chooses a tool from the menu of its group. */
async function pick(t, group, label) {
  const b = t.el(`[data-group=${group}]`);
  await b.click();
  if (!(await t.el(".menu").count())) await b.click();
  await item(t, label).first().click();
}

test("the fields of the menu keep their keys, and the menu follows the language", async (t) => {
  await t.el("[data-key=menu]").click();
  const digits = t.el(".menu input").first();
  await digits.focus();
  await t.p.keyboard.press("ArrowUp");
  eq([await digits.inputValue(), await focus(t)], ["3", "input"]);
  await t.el(".menu select").selectOption("vi");
  eq([await item(t, "Tạo mới").count(), await item(t, "New").count(), await focus(t)], [1, 0, "select"]);
  await t.p.keyboard.press("Escape");
  eq([await t.el(".menu").count(), await focus(t)], [0, "button"]);
});

test("many sliders on a low figure can all be reached and leave room", async (t) => {
  const over = await t.g((g) => {
    const top = g.shadowRoot.querySelector(".view:not([hidden])").getBoundingClientRect();
    const box = g.shadowRoot.querySelector(".sliders");
    box.scrollTop = 1e4;
    const last = box.lastElementChild.getBoundingClientRect();
    return [box.getBoundingClientRect().top - top.top > 80, last.bottom <= box.getBoundingClientRect().bottom + 1, box.childElementCount];
  });
  eq(over, [true, true, 11]);
}, { html: doc(`<geo-pen lang="en" readonly style="height:300px">${[..."abcdfghijkl"].map((c) => `${c} = 1`).join("\n")}</geo-pen>`), context: PHONE });

test("copying in a dialog of the page, without access to the clipboard", async (t) => {
  await t.p.evaluate(async () => {
    const board = navigator.clipboard;
    window.read = () => board.readText();
    await board.writeText("old");
    Object.defineProperty(navigator, "clipboard", { value: undefined });
    const d = document.createElement("dialog");
    d.style.cssText = "width:900px;height:600px";
    d.append(document.querySelector("geo-pen"));
    document.body.append(d);
    d.showModal();
  });
  await t.el("[data-key=menu]").click();
  await item(t, "Copy code").click();
  eq(await t.el(".toast").textContent(), "Copied");
  ok((await t.p.evaluate(() => window.read())).includes("<geo-pen"), "it is really there");
  eq(await focus(t), "button"); // and the keys go on working
}, { engine: "chromium", context: { permissions: ["clipboard-read", "clipboard-write"] } });

test("sliders, boxes and measured numbers offer what has an effect on them", async (t) => {
  await t.run("A = (0,0)\nB = (3,4)\na = 1\nα = 30°\nshow = true\nd = Distance(A, B)");
  await t.el("[data-key=style]").click();
  const fields = async (name) => {
    await select(t, name);
    return (await t.el(".card .field > span").allInnerTexts()).join();
  };
  eq([await fields("a"), await fields("α"), await fields("show"), await fields("d")], ["Caption,Min,Max,Step,Show only if", "Caption,Min,Max,Step,Show only if", "Caption,Show only if", "Label,Caption,Show only if"]);
  // The caption of a slider is what readers see.
  await select(t, "a");
  await t.el(".card .field input").first().fill("Radius");
  await t.p.keyboard.press("Enter");
  await t.el("[data-key=style]").click();
  await row(t, "a").locator(".b").first().click();
  eq([await item(t, "Label").count(), await item(t, "Locked").count()], [0, 0]);
  await t.p.keyboard.press("Escape");
  await t.g((g) => g.setAttribute("panel", "off"));
  eq(await t.el(".sliders label").first().innerText(), "Radius = 1");
});

test("a drawing in space that a visitor of the gallery made opens in space again", async (t) => {
  const own = async (f) => {
    await t.p.locator("#own").click();
    const r = await t.p.evaluate(`(async () => { const g = document.querySelector("dialog geo-pen"); await g.ready; await 0; return (${f})(g); })()`);
    await t.p.locator("dialog > div > button").click();
    return r;
  };
  eq(await own((g) => ((g.layout = "3d"), g.run("q = Cube((0,0,0),(2,0,0))"), g.layout)), "3d");
  eq(await own((g) => [g.layout, g.objects.length > 0]), ["3d", true]);
}, { path: "gallery.html?lang=en" });

test("phones do not zoom into the fields", async (t) => {
  await t.run(TRI);
  await select(t, "A");
  await t.el("[data-key=style]").click();
  const small = () => t.g((g) => [...g.shadowRoot.querySelectorAll("input:not([type=range], [type=checkbox], [type=color]), select")].filter((e) => parseFloat(getComputedStyle(e).fontSize) < 16).length);
  eq(await small(), 0);
  await t.p.setViewportSize({ width: 844, height: 390 });
  await t.settle();
  eq(await small(), 0);
}, { engine: "chromium", context: PHONE });

test("numbers with a comma", async (t) => {
  await pick(t, "circle", "centre and radius");
  await t.click(0, 0);
  await t.p.keyboard.type("2,5");
  await t.p.keyboard.press("Enter");
  eq((await t.defs()).c, "Circle(A, 2.5)");
  await t.run("a = 1");
  await row(t, "a").locator(".txt").dblclick();
  await t.p.keyboard.type("-0,5");
  await t.p.keyboard.press("Enter");
  eq(await t.value("a"), -0.5);
});

test("Escape closes a form, wherever the focus is", async (t) => {
  await t.run(TRI);
  const rename = async () => {
    await row(t, "A").locator(".b").first().click();
    await item(t, "Rename").click();
  };
  await rename();
  await t.click(-3, -3);
  eq([await focus(t), await t.el(".ask").isVisible()], ["canvas", true]);
  await t.p.keyboard.press("Escape");
  eq(await t.el(".ask").isVisible(), false);
  // Readers have no use for it.
  await rename();
  await t.g((g) => (g.readOnly = true));
  eq(await t.el(".ask").isVisible(), false);
});

test("a cone that cannot be divided askew stays", async (t) => {
  const shown = () => t.g((g) => Object.fromEntries(g.objects.filter((o) => o.kind === "solid").map((o) => [o.name, o.visible && o.defined])));
  await t.run("K = Cone((0,0,0),(0,0,4),2)\nh = 1\np = Plane((0,0,1),(1,0,h),(0,1,1))\nd = Cut(K, p)");
  eq(await shown(), { K: false, d_1: true, d_2: true });
  await t.g((g) => g.clear());
  await t.run("K = Cone((0,0,0),(0,0,4),2)\np = Plane((0,0,1),(1,0,1.5),(0,1,1))");
  await t.g((g) => ((g.layout = "3d"), g.fit()));
  await t.settle();
  await pick(t, "plane", "Divide a solid");
  await t.click(1, 0, 2, 1);
  await t.click(2.6, 2.6, 2.3, 1);
  eq(await shown(), { K: true, part1: false, part2: false });
});

test("the corners of a divided solid belong to the steps", async (t) => {
  await t.run("q = Cube((0,0,0),(4,0,0))\np = Plane((0,0,2),xOyPlane)\nd = Cut(q, p)");
  await t.g((g) => ((g.layout = "3d"), g.fit()));
  await t.settle();
  const names = () => t.g((g) => g.svg().match(/>[A-H]</g)?.length ?? 0);
  const all = await names();
  eq(all, 6); // two corners were given as coordinates
  const now = () => t.el(".steps").innerText().then((s) => s.replace(/\s+/g, " ").trim());
  await t.el("[data-key=menu]").click();
  await item(t, "Step by step").click();
  await t.el(".steps button").nth(2).click();
  eq([await now(), await names()], ["1 / 4 q = Cube((0, 0, 0), (4, 0, 0))", all]);
  await t.el(".steps button").nth(3).click();
  eq([await now(), await names()], ["4 / 4 d2 = Cut(q, p, 2)", all]);
});

test("a screen reader follows the suggestions, the forms and the ticks", async (t) => {
  const cmd = t.el(".cmd input");
  await cmd.focus();
  await t.p.keyboard.type("Cir");
  await t.p.keyboard.press("ArrowUp");
  const now = () => t.g((g) => {
    const i = g.shadowRoot.querySelector(".cmd input");
    const [list, one] = ["aria-controls", "aria-activedescendant"].map((k) => g.shadowRoot.getElementById(i.getAttribute(k)));
    return [list?.getAttribute("role"), !!list?.getAttribute("aria-label"), one === list?.lastElementChild, one?.getAttribute("aria-selected")];
  });
  eq(await now(), ["listbox", true, true, "true"]);
  await cmd.fill("A = (1,1)");
  eq(await cmd.getAttribute("aria-activedescendant"), null);
  await t.p.keyboard.press("Enter");
  // The state is told once: "Show A, pressed", not "Hide A, pressed".
  const eye = row(t, "A").locator(".eye");
  const before = [await eye.getAttribute("aria-label"), await eye.getAttribute("aria-pressed")];
  await eye.click();
  eq([before, [await eye.getAttribute("aria-label"), await eye.getAttribute("aria-pressed")]], [["Show A", "true"], ["Show A", "false"]]);
  await t.click(-3, -3, 0, 0, { button: "right" });
  eq(await item(t, /^Grid$/).getAttribute("role"), "menuitemcheckbox");
  await t.p.keyboard.press("Escape");
  await pick(t, "circle", "centre and radius");
  await t.click(0, 0);
  eq(await t.el(".ask").getAttribute("aria-label"), "Enter a number");
});

test("the result of Compare does not cover what to do", async (t) => {
  await t.run(TRI);
  await t.tool("relation");
  await select(t, "A", "B");
  await t.settle();
  const [a, b] = [await t.el(".hint").boundingBox(), await t.el(".facts").boundingBox()];
  ok(a.height > 45 && b.y >= a.y + a.height, JSON.stringify([a, b]));
}, { html: doc('<geo-pen lang="vi" style="height:600px"></geo-pen>'), context: { viewport: { width: 340, height: 700 } } });

test("the result of Compare can be read in the low halves of a phone", async (t) => {
  await t.run("A = (0,0)\nB = (3,0)\nq = Cube(A,B)");
  for (const size of [{ width: 320, height: 568 }, { width: 667, height: 375 }]) {
    await t.p.setViewportSize(size);
    await t.g((g) => ((g.layout = "split"), (g.tool = "relation"), g.select(["A", "B"])));
    await t.settle();
    const r = await t.g((g) => {
      const [hint, card] = [".hint", ".facts"].map((c) => g.shadowRoot.querySelector(c));
      const b = card.getBoundingClientRect();
      const top = g.shadowRoot.elementFromPoint(b.x + 20, b.bottom - 6);
      card.style.pointerEvents = "auto";
      const on = g.shadowRoot.elementFromPoint(b.x + 20, b.bottom - 6);
      card.style.pointerEvents = "";
      return { whole: card.scrollHeight <= card.clientHeight + 1, seen: card.contains(on), wide: hint.getBoundingClientRect().width > 120, top: !!top };
    });
    eq(r, { whole: true, seen: true, wide: true, top: true }, JSON.stringify(size));
  }
}, { html: doc('<geo-pen lang="vi" style="height:100vh"></geo-pen>', "<style>body { margin: 0 }</style>"), context: { viewport: { width: 320, height: 568 } } });

test("messages name the kinds of objects in the language of the reader", async (t) => {
  await t.run("A = (0,0)\nB = (3,0)\ns = Segment(A,B)");
  const say = (c) => t.g((g, x) => { try { return g.run(x); } catch (e) { return e.message; } }, c);
  eq([await say("s > 2"), await say("Circle(s)")], ["Sai loại đối tượng: đoạn thẳng > số", "Tham số không phù hợp: Circle(đoạn thẳng)"]);
}, { html: doc('<geo-pen lang="vi" style="height:600px"></geo-pen>') });

test("a slider with a number outside of its range", async (t) => {
  await t.run("r = 20");
  const input = t.el(".slide input");
  eq(await input.inputValue(), "20");
  await input.focus();
  await t.p.keyboard.press("ArrowLeft");
  eq(await t.value("r"), 19.9);
  await t.g((g) => g.set("r", -30));
  await t.settle();
  eq(await input.inputValue(), "-30");
});

test("a double click on a button with a menu chooses nothing from the menu", async (t) => {
  for (const [width, height] of [[700, 400], [390, 400], [390, 300]]) {
    await t.g((g, s) => ((g.style.width = s[0] + "px"), (g.style.height = s[1] + "px"), (g.tool = "move")), [width, height]);
    await t.settle();
    for (const sel of ["[data-group=circle]", "[data-key=menu]"]) {
      const b = t.el(sel);
      await b.click();
      const [r, m] = [await b.boundingBox(), await t.el(".menu").boundingBox()];
      ok(m.x >= r.x + r.width || m.x + m.width <= r.x || m.y >= r.y + r.height, sel + JSON.stringify([width, height, r, m]));
      await b.click();
      eq(await t.el(".menu").count(), 0);
    }
    eq(await t.g((g) => g.tool), "circle");
  }
}, { html: doc('<geo-pen lang="en"></geo-pen>', "<style>body { margin: 0 }</style>") });

test("the eye of a row whose new definition is wrong", async (t) => {
  await t.run(TRI);
  await row(t, "C").locator(".txt").dblclick();
  await t.p.keyboard.type("(1,");
  await t.click(-3, -3);
  const eye = t.el(".eye").nth(2);
  const state = async () => [await eye.getAttribute("aria-pressed"), await t.g((g) => g.objects[2].visible)];
  await eye.click();
  eq(await state(), ["false", false]);
  await eye.click();
  eq(await state(), ["true", true]);
});

test("rules of the page for the text of all elements stay outside", async (t) => {
  await t.run(TRI);
  const look = await t.el(".row").first().evaluate((e) => {
    const s = getComputedStyle(e);
    return [s.letterSpacing, s.lineHeight, s.fontSize, s.textShadow, s.fontFamily.startsWith("system-ui"), s.color];
  });
  eq(look, ["normal", "19.6px", "14px", "none", true, "rgb(31, 39, 51)"]);
}, { html: doc('<geo-pen lang="en" style="height:600px"></geo-pen>', "<style>* { font: italic 26px/3 cursive; letter-spacing: 4px; text-shadow: 1px 1px red; color: lime; }</style>") });

test("the buttons of the steps are not printed", async (t) => {
  eq(await t.el(".steps").isVisible(), true);
  await t.p.emulateMedia({ media: "print" });
  eq([await t.el(".steps").isVisible(), await t.el(".sliders").isVisible()], [false, true]);
}, { html: doc('<geo-pen lang="en" readonly steps style="height:400px">a = 2\nA = (a,0)</geo-pen>') });

test("what is typed in the style is kept by a click into the drawing", async (t) => {
  await t.run(TRI + "\na = 1");
  await t.el("[data-key=style]").click();
  const field = (n) => t.el(".card .field", { hasText: n }).locator("input").first();
  await select(t, "A");
  await field("Caption").fill("Corner");
  await t.click(-3, -3);
  await select(t, "B");
  await field("Show only if").fill("a > 0");
  await t.click(1, 3);
  eq(await t.g((g) => g.objects.filter((o) => "AB".includes(o.name)).map((o) => o.caption + (o.when ?? ""))), ["Corner", "a > 0"]);
  // Nobody would look for the reason in a card that is gone.
  await select(t, "B");
  await field("Show only if").fill("q > 0");
  await t.click(-3, -3);
  ok((await t.el(".toast").textContent()).includes("q"), "a message");
  eq(await t.g((g) => g.objects.find((o) => o.name === "B").when), "a > 0");
});

test("a condition hides sliders, too, and the list shows it", async (t) => {
  await t.run("A = (0,0)\nshow = true\na = 1\nc = Circle(A, a)");
  await select(t, "a", "c");
  await pick(t, "more", "Check box");
  ok((await t.el(".ask small").textContent()).endsWith(": a, c"), await t.el(".ask small").textContent());
  await t.p.keyboard.press("Escape");
  await t.g((g) => g.setStyle(["a", "c"], { when: "show" }));
  const off = () => t.g((g) => [...g.shadowRoot.querySelectorAll(".row.off b")].map((b) => b.textContent));
  eq(await off(), []);
  await row(t, "show").locator("input").click();
  eq(await off(), ["a", "c"]);
  await t.g((g) => g.setAttribute("panel", "off"));
  eq(await t.el(".sliders label").count(), 1);
  await t.el(".sliders input").click();
  eq(await t.el(".sliders label").count(), 2);
});

test("messages are read aloud", async (t) => {
  const live = await t.g((g) => {
    window.live = g.shadowRoot.querySelector(".said");
    return [live.getAttribute("role"), live.textContent];
  });
  eq(live, ["status", ""]);
  await t.g((g) => g.shadowRoot.querySelector("canvas").focus());
  await t.run("A = (0,0)");
  await t.g((g) => {
    const d = new DataTransfer();
    d.setData("text/plain", "{no figure");
    g.shadowRoot.querySelector("canvas").dispatchEvent(new ClipboardEvent("paste", { clipboardData: d, bubbles: true, composed: true, cancelable: true }));
  });
  eq(await t.p.evaluate(() => window.live.isConnected && window.live.textContent), await t.el(".toast").textContent());
}, { engine: "chromium" });
