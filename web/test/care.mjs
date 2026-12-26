// Awkward situations that once went wrong. Each test is one or a few reports.
import { eq, near, ok, test } from "./lib.mjs";

const doc = (body, head = "") => `<!doctype html><meta name="viewport" content="width=device-width">${head}<script type="module" src="geopen.js"></script>${body}`;
const TRI = "A = (0,0)\nB = (4,0)\nC = (1,3)\nn = Polygon(A,B,C)";
const box = (t, sel) => t.el(sel).first().boundingBox();
/** Presses on a slider at the part `a` of its length and drags to `b`. */
async function slide(t, sel, a, b) {
  const r = await box(t, sel);
  const x = (k) => r.x + 8 + (r.width - 16) * k;
  const y = r.y + r.height / 2;
  await t.p.mouse.move(x(a), y);
  await t.p.mouse.down();
  for (let i = 1; i <= 6; i++) {
    await t.p.mouse.move(x(a + ((b - a) * i) / 6), y);
    await t.settle();
  }
  await t.p.mouse.up();
}
const focus = (t) => t.g((g) => document.activeElement === g && g.shadowRoot.activeElement?.localName);

test("a side of a polygon survives a reload", async (t) => {
  await t.run(TRI);
  await t.tool("perpendicular");
  await t.click(1, 3);
  await t.click(2, 0);
  const file = await t.g((g) => g.save());
  ok(file.includes("Side(n, 1)"), file);
  await t.g((g, f) => g.load(f), file);
  eq(await t.g((g) => g.save()), file);
});

test("sliders follow the pointer and the keys", async (t) => {
  await t.run("a = 1");
  await slide(t, ".slide input", 0.6, 0.95);
  near(await t.value("a"), 4.5, 0.3);
  const v = await t.value("a");
  await t.p.keyboard.press("ArrowLeft");
  await t.p.keyboard.press("ArrowLeft");
  near(await t.value("a"), v - 0.2, 1e-9);
  eq(await t.el(".slide input").getAttribute("aria-valuetext"), String(+(v - 0.2).toFixed(2)));
  await t.p.keyboard.press("Control+z");
  near(await t.value("a"), v - 0.1, 1e-9);
  // Over the drawing
  await t.p.evaluate(() => document.querySelector("geo-pen").setAttribute("readonly", ""));
  await slide(t, ".sliders input", 0.2, 0.75);
  near(await t.value("a"), 2.5, 0.3);
  const w = await t.value("a");
  await t.p.keyboard.press("ArrowRight");
  await t.p.keyboard.press("ArrowRight");
  near(await t.value("a"), w + 0.2, 1e-9);
  eq(await t.el(".sliders .now").textContent(), String(+(w + 0.2).toFixed(2)));
});

test("the style card keeps what is being dragged and follows undo", async (t) => {
  await t.run(TRI);
  await t.g((g) => (g.select(["n"]), g.shadowRoot.querySelector("[data-key=style]").click()));
  await slide(t, ".card input[type=range]", 0.1, 0.9);
  const width = () => t.g((g) => g.objects.find((o) => o.name === "n").width);
  ok((await width()) > 6, "width " + (await width()));
  await t.el('.card button[aria-label="Red"]').click();
  await t.p.keyboard.press("Control+z");
  eq(await t.g((g) => [...g.shadowRoot.querySelectorAll(".colors [aria-checked=true]")].map((b) => b.style.getPropertyValue("--c"))), [await t.g((g) => g.objects.find((o) => o.name === "n").color)].filter((c) => c !== "#c62828"));
  await t.p.keyboard.press("Control+z");
  eq(await width(), 2);
  // It comes back when the figure may be changed again.
  await t.g((g) => (g.readOnly = true));
  eq(await t.el(".card").isVisible(), false);
  await t.g((g) => (g.readOnly = false));
  eq(await t.el(".card").isVisible(), true);
});

test("very small figures", async (t) => {
  await t.run(TRI + "\nk = Cube(A,B)");
  for (const [w, h] of [[200, 150], [300, 90], [40, 300], [700, 60], [5, 5], [640, 250], [280, 300]]) {
    for (const v of ["2d", "3d", "split"]) {
      await t.g((g, [w, h, v]) => ((g.style.width = w + "px"), (g.style.height = h + "px"), (g.layout = v)), [w, h, v]);
      await t.settle();
    }
  }
  eq((await t.names()).length > 4, true);
  // The buttons of the view never lie on the toolbar.
  for (const [w, h] of [[640, 250], [280, 300], [900, 220], [500, 180]]) {
    await t.g((g, [w, h]) => ((g.style.width = w + "px"), (g.style.height = h + "px"), (g.layout = "2d")), [w, h]);
    await t.settle();
    const top = await box(t, ".top");
    for (const b of await t.el(".view:not([hidden]) .corner button").all()) {
      const r = await b.boundingBox();
      ok(!r || r.y >= top.y + top.height, `${w} x ${h}`);
    }
  }
}, { html: doc('<geo-pen lang="en"></geo-pen>') });

test("the keys go on working after a menu, a deletion and undo", async (t) => {
  await t.run(TRI);
  await t.click(4, 0, 0, 0, { button: "right" });
  await t.el(".item", { hasText: "Delete" }).click();
  eq(await focus(t), "canvas", "after a menu");
  await t.p.keyboard.press("Control+z");
  eq((await t.names()).length, 4);
  await t.el(".txt").nth(1).click();
  await t.p.keyboard.press("Delete");
  eq(await focus(t), "canvas", "after the row has gone");
  await t.p.keyboard.press("Control+z");
  eq((await t.names()).length, 4);
  await t.el("[data-key=menu]").click();
  await t.el(".item", { hasText: "New" }).click();
  await t.p.keyboard.press("Control+z");
  eq((await t.names()).length, 4);
  while (await t.g((g) => !g.shadowRoot.querySelector("[data-key=undo]").disabled)) await t.el("[data-key=undo]").click();
  await t.p.keyboard.press("Control+y");
  eq((await t.names()).length > 0, true);
});

test("clicks that give no focus, as in Safari", async (t) => {
  await t.p.evaluate(() => {
    const g = document.querySelector("geo-pen");
    g.shadowRoot.addEventListener("mousedown", (e) => {
      if (!e.target.closest("button, input[type=range]")) return;
      e.preventDefault();
      g.shadowRoot.activeElement?.blur();
    }, true);
  });
  await t.run(TRI + "\na = 1");
  await t.el("[data-group=line]").click();
  eq(await t.el(".menu").count(), 1);
  await t.p.keyboard.press("Escape");
  eq(await t.el(".menu").count(), 0);
  await t.p.keyboard.press("Escape");
  eq(await t.g((g) => g.tool), "move");
  await t.el(".txt").nth(1).click();
  await t.el("[data-key=style]").click();
  await t.p.keyboard.press("Delete");
  eq(await t.names(), ["A", "C", "a"]);
  await t.p.keyboard.press("Control+z");
  eq((await t.names()).length, 5);
  await t.el("[data-key=menu]").click();
  await t.el(".item", { hasText: "Keyboard and mouse" }).click();
  await t.p.keyboard.press("Escape");
  eq(await t.el(".ask").isVisible(), false);
});

test("a new object ends the playing of the steps", async (t) => {
  await t.run(TRI);
  await t.p.evaluate(() => document.querySelector("geo-pen").setAttribute("steps", ""));
  await t.el(".steps [data-key=play]").click();
  await t.run("Z = (5,5)");
  await t.p.waitForTimeout(1200);
  eq(await t.g((g) => g.step ?? null), null);
});

test("the full page remembers the last moment and undo keeps the drawing", async (t) => {
  await t.run(TRI);
  await t.g((g) => (g.layout = "split"));
  await t.p.reload();
  await t.p.evaluate(() => document.querySelector("geo-pen").ready);
  await t.p.waitForFunction(() => document.querySelector("geo-pen").objects.length === 4);
  eq(await t.g((g) => [g.layout, g.undo(), g.objects.length]), ["split", false, 4]);
}, { path: "index.html" });

test("layouts that give no width", async (t) => {
  const w = await t.p.evaluate(async () => {
    const all = [...document.querySelectorAll("geo-pen")];
    await Promise.all(all.map((g) => g.ready));
    return all.map((g) => g.clientWidth);
  });
  ok(w.every((x) => x === 640), String(w));
  await t.p.setViewportSize({ width: 390, height: 700 });
  await t.settle();
  const n = await t.p.evaluate(() => [...document.querySelectorAll("geo-pen")].map((g) => g.clientWidth));
  ok(n.every((x) => x > 300 && x <= 390), String(n));
}, {
  html: doc(["display:flex", "display:flex;justify-content:center", "display:flex;flex-direction:column;align-items:center", "display:grid;place-items:center"].map((s) => `<div style="${s}"><geo-pen lang="en" style="height:200px"></geo-pen></div>`).join("") +
    '<geo-pen lang="en" style="height:200px;display:inline-block"></geo-pen><table><tr><td><geo-pen lang="en" style="height:200px"></geo-pen></td></tr></table>', "<style>body{margin:0}</style>"),
});

test("page zoom and page direction", async (t) => {
  await t.run("A = (-2,1)\nc: (x-2)^2 + y^2 = 4\na = -6");
  const p = await t.g((g) => {
    const r = g.shadowRoot.querySelector("canvas").getBoundingClientRect();
    const v = JSON.parse(g.save()).view2;
    const k = 1.5;
    return [[-2, 1], [-1, 2]].map(([x, y]) => [r.left + r.width / 2 + (x - v[0]) * v[2] * k, r.top + r.height / 2 - (y - v[1]) * v[2] * k]);
  });
  await t.p.mouse.move(...p[0]);
  await t.p.mouse.down();
  await t.p.mouse.move((p[0][0] + p[1][0]) / 2, (p[0][1] + p[1][1]) / 2);
  await t.p.mouse.move(...p[1]);
  await t.p.mouse.up();
  eq(await t.value("A"), [-1, 2, 0]);
  // Browsers that do not tell the zoom
  eq(await t.g(async (g) => {
    delete Element.prototype.currentCSSZoom;
    const c = g.shadowRoot.querySelector("canvas");
    g.style.height = "430px";
    await new Promise((ok) => setTimeout(ok, 100));
    return [c.width, c.clientWidth];
  }).then(([w, c]) => Math.abs(w - 1.5 * c) <= 1), true);
  await t.p.mouse.move(p[1][0], p[1][1] - 7.5);
  await t.p.mouse.down();
  await t.p.mouse.move(p[0][0], p[0][1] - 10);
  await t.p.mouse.move(p[0][0], p[0][1] - 7.5);
  await t.p.mouse.up();
  eq(await t.value("A"), [-2, 1, 0]);
  eq(await t.el(".rows").evaluate((e) => [getComputedStyle(e).direction, getComputedStyle(e).textTransform]), ["ltr", "none"]);
}, { html: doc('<geo-pen lang="en" style="height:440px"></geo-pen>', "<style>html{direction:rtl;text-transform:uppercase}body{margin:0;zoom:1.5}</style>") });

test("the page keeps its place and its dialog", async (t) => {
  eq(await t.p.evaluate(async () => {
    const g = document.querySelector("geo-pen");
    g.run(Array.from({ length: 60 }, (_, i) => `P_${i} = (${i},0)`).join("\n"));
    g.select(["P_59"]);
    await new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
    const [b, r] = [g.shadowRoot.querySelector(".rows").getBoundingClientRect(), g.shadowRoot.querySelector(".row.sel").getBoundingClientRect()];
    return [scrollY, r.top >= b.top - 1 && r.bottom <= b.bottom + 1];
  }), [0, true]);
  await t.p.evaluate(() => {
    document.querySelector("dialog").append(document.querySelector("geo-pen"));
    document.querySelector("dialog").showModal();
  });
  await t.el("[data-key=menu]").click();
  await t.p.keyboard.press("Escape");
  // The question of a tool as well
  await t.tool("circleRadius");
  await t.click(1, 1);
  eq(await t.el(".ask").isVisible(), true);
  await t.p.keyboard.press("Escape");
  eq(await t.el(".ask").isVisible(), false);
  eq(await t.p.evaluate(() => document.querySelector("dialog").open), true);
  // A press elsewhere on the page closes a menu.
  await t.el("[data-key=menu]").click();
  eq(await t.el(".menu").count(), 1);
  await t.p.locator("dialog p").click();
  eq(await t.el(".menu").count(), 0);
}, { html: doc('<div style="height:1200px"></div><geo-pen lang="en" style="height:400px"></geo-pen><dialog style="width:800px"><p>Text</p></dialog>') });

test("split view: the keys go to the view with the focus", async (t) => {
  await t.g((g) => (g.layout = "split"));
  const views = () => t.g((g) => { const s = JSON.parse(g.save()); return [s.view2[2], s.view3[5]]; });
  const a = await views();
  await t.el("canvas").nth(1).focus();
  await t.p.keyboard.press("+");
  const b = await views();
  eq([a[0] === b[0], a[1] === b[1]], [true, false]);
});

test("loading ends what was going on", async (t) => {
  await t.run("a = 1");
  await t.el(".slide .b").click();
  await t.p.waitForFunction(() => document.querySelector("geo-pen").value("a") !== 1);
  eq(await t.el(".slide .b").getAttribute("aria-label"), "Pause");
  await t.g((g) => {
    const s = JSON.parse(g.save());
    s.objects = [{ name: "b", def: "2" }];
    g.load(s);
  });
  await t.p.waitForTimeout(150);
  eq(await t.value("b"), 2);
  // Out of the page and back: it stands still and says so.
  await t.el(".slide .b").click();
  await t.p.evaluate(() => {
    const g = document.querySelector("geo-pen");
    g.remove();
    document.body.append(g);
  });
  eq(await t.el(".slide .b").getAttribute("aria-label"), "Play");
});

test("content that arrives late", async (t) => {
  eq(await t.names(), ["A", "B", "s"]);
}, { html: ['<!doctype html><script type="module" async src="geopen.js"></script><geo-pen lang="en">A = (0,0)\n', "B = (1,0)\ns = Segment(A,B)</geo-pen><p>End</p>"] });

test("properties before the figure is ready", async (t) => {
  eq(await t.p.evaluate(async () => {
    const g = document.createElement("geo-pen");
    const before = [g.layout, g.tool, g.settings.digits, g.step ?? null, g.steps, g.objects.length];
    Object.assign(g, { layout: "3d", settings: { digits: 5 }, steps: true, readOnly: false, step: 1 });
    const own = [g.layout, g.settings.digits, g.settings.axes, g.step];
    let why = "";
    try { g.run("A = (1,1)"); } catch (e) { why = e.message; }
    g.textContent = "A = (1,1); B = (2,2)";
    document.body.append(g);
    await g.ready;
    const early = document.querySelector("#early");
    await early.ready;
    return [before, own, why.includes("ready"), [g.layout, g.settings.digits, g.step, g.hasAttribute("steps"), g.readOnly], [early.layout, early.settings.grid, Object.hasOwn(early, "layout")]];
  }), [["2d", "move", 2, null, 0, 0], ["3d", 5, true, 1], true, ["3d", 5, 1, true, false], ["split", false, false]]);
}, {
  html: doc('<geo-pen lang="en"></geo-pen>', '<body><geo-pen id="early" lang="en"></geo-pen><script>Object.assign(document.querySelector("#early"), { layout: "split", settings: { grid: false } })</script>'),
});

test("attributes that change later", async (t) => {
  const r = await t.p.evaluate(async () => {
    const g = document.querySelector("geo-pen");
    const out = [];
    const shown = (s) => !g.shadowRoot.querySelector(s).hidden;
    // The attribute also holds for a file.
    out.push([g.settings.axes, g.settings.grid]);
    g.removeAttribute("axes");
    out.push([g.settings.axes, g.settings.axes3]);
    g.setAttribute("steps", "");
    out.push(shown(".steps"));
    g.step = 1;
    g.removeAttribute("steps");
    out.push(shown(".steps"), g.step ?? null);
    g.setAttribute("theme", "dark");
    g.className = "mine";
    out.push(g.className);
    g.layout = "nope";
    out.push(g.layout);
    return out;
  });
  eq(r, [[false, false], [true, true], true, false, null, "mine dark", "2d"]);
  await t.run("a = 1");
  await t.p.evaluate(() => document.querySelector("geo-pen").setAttribute("panel", "off"));
  eq([await t.el(".sliders input").count(), await t.el("[data-key=list]").getAttribute("aria-pressed")], [1, "false"]);
}, {
  html: doc('<geo-pen lang="en" axes="off" grid="off"><script type="application/json">{"app":"geopen","version":1,"settings":{"axes":true,"grid":true},"objects":[{"name":"A","def":"(1, 2)"},{"name":"B","def":"(3, 4)"}]}</script></geo-pen>'),
});

test("another address", async (t) => {
  const r = await t.p.evaluate(async () => {
    const g = document.querySelector("geo-pen");
    const wait = (n) => new Promise((ok) => setTimeout(ok, n));
    const names = () => g.objects.map((o) => o.name).join("");
    const data = (s) => "data:text/plain," + encodeURIComponent(s);
    const real = window.fetch;
    // The first answer comes last.
    window.fetch = async (u) => (await wait(String(u).includes("Slow") ? 200 : 10), real(u));
    const errors = [];
    g.addEventListener("error", (e) => errors.push(e.detail.message));
    g.setAttribute("src", data("Slow = (1,1)"));
    g.setAttribute("src", data("Q = (1,1); R = (2,2)"));
    await wait(300);
    const out = [names(), g.undo()];
    // A busy computer can take a while to say that there is no such file.
    const until = async (ok) => { for (let i = 0; i < 200 && !ok(); i++) await wait(25); };
    g.setAttribute("src", "missing.json");
    await until(() => errors.length);
    out.push(errors.length, !!g.shadowRoot.querySelector(".fail"));
    g.setAttribute("src", data("Z = (3,3)"));
    await until(() => names() === "Z");
    out.push(names(), !!g.shadowRoot.querySelector(".fail"));
    return out;
  });
  eq(r, ["QR", false, 1, true, "Z", false]);
}, { errors: true });

test("comments, and lines that are wrong", async (t) => {
  eq(await t.p.evaluate(() => {
    const g = document.querySelector("geo-pen");
    return [g.objects.map((o) => o.name).join(""), g.shadowRoot.querySelector(".fail").textContent, g.value("C")];
  }), ["ABCt", "k = Circle(A, B, C, A): These arguments do not fit: Circle(point, point, point, point)", [5, 5, 0]]);
}, {
  errors: true,
  html: doc(`<geo-pen lang="en">// Draw A; then B
A = (0,0) // a 3" line
B = (1,0); C = (5,5) // corner; and more
k = Circle(A, B, C, A)
t = "see https://example.org; // no comment"</geo-pen>`),
});

test("a frame answers all calls", async (t) => {
  const r = await t.p.evaluate(async () => {
    const f = document.querySelector("iframe");
    const inbox = [];
    let ready;
    const begin = new Promise((ok) => (ready = ok));
    addEventListener("message", (e) => (e.data.geopen === "ready" ? ready() : inbox.push(e.data)));
    let n = 0;
    const ask = (geopen, ...args) => new Promise((ok) => {
      const id = ++n;
      const look = () => (inbox.find((m) => m.id === id) ? ok(inbox.find((m) => m.id === id)) : setTimeout(look, 10));
      f.contentWindow.postMessage({ geopen, id, args }, "*");
      look();
    });
    f.src = "embed.html?steps&lang=en#A = (1,2); B = (4,6); s = Segment(A,B)";
    await begin;
    return [
      (await ask("value", "A")).value, (await ask("tikz")).value.includes("tikzpicture"), (await ask("png")).value.type, (await ask("relations", ["A", "s"])).value[0].key,
      (await ask("layout", "3d")).value, (await ask("layout")).value, (await ask("steps")).value, (await ask("objects")).value.length, (await ask("run", "Circle(")).key,
      !f.contentDocument.querySelector("geo-pen").shadowRoot.querySelector(".steps").hidden,
    ];
  });
  eq(r, [[1, 2, 0], true, "image/png", "on", "3d", "3d", 3, 3, "syntax", true]);
}, { html: '<!doctype html><iframe src="about:blank" style="width:600px;height:400px"></iframe>' });

test("a figure moves into another document", async (t) => {
  eq(await t.p.evaluate(async () => {
    const g = document.querySelector("geo-pen");
    const f = document.querySelector("iframe");
    f.contentDocument.body.append(g);
    await new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
    const inside = f.contentWindow.getComputedStyle(g.shadowRoot.querySelector(".top")).display;
    document.body.append(g);
    return [inside, getComputedStyle(g.shadowRoot.querySelector(".top")).display];
  }), ["flex", "flex"]);
}, { html: doc('<geo-pen lang="en" style="height:300px"></geo-pen><iframe style="width:600px;height:300px"></iframe>') });

test("own toolbar with a slider alone; a scrolling toolbar", async (t) => {
  await t.el("[data-group]").nth(2).click();
  eq(await t.el(".ask").isVisible(), true);
  await t.p.keyboard.press("Enter");
  eq(await t.value("a"), 1);
  await t.p.evaluate(() => {
    const g = document.querySelector("geo-pen");
    g.removeAttribute("toolbar");
    g.style.width = "320px";
  });
  await t.settle();
  const cls = () => t.el(".tools").evaluate((e) => [e.classList.contains("l"), e.classList.contains("r")]);
  await t.p.waitForFunction(() => document.querySelector("geo-pen").shadowRoot.querySelector(".tools").classList.contains("r"));
  eq(await cls(), [false, true]);
  const r = await box(t, ".tools");
  await t.p.mouse.move(r.x + 100, r.y + 20);
  await t.p.mouse.wheel(0, 900);
  await t.p.waitForFunction(() => document.querySelector("geo-pen").shadowRoot.querySelector(".tools").classList.contains("l"));
  eq(await cls(), [true, false]);
  // All buttons are visible at the usual widths.
  for (const v of ["2d", "3d"]) for (const w of [560, 640, 660, 700, 780, 800, 820, 1000]) {
    await t.g((g, [w, v]) => ((g.style.width = w + "px"), (g.layout = v)), [w, v]);
    await t.settle();
    eq(await cls(), [false, false], `${v} ${w}`);
  }
}, { html: doc('<geo-pen lang="en" toolbar="move | point | slider"></geo-pen>', "<style>body{margin:0}</style>") });

test("changes while a tool is waiting", async (t) => {
  await t.run("a = 1");
  await t.tool("segment");
  await t.click(1, 1);
  await t.g((g) => g.set("a", 3));
  await t.p.keyboard.press("Escape");
  eq([await t.value("a"), await t.names()], [3, ["a"]]);
  // Another form takes the place of a question.
  await t.tool("circleRadius");
  await t.click(1, 1);
  eq(await t.el(".ask input").count(), 1);
  await t.el("[data-key=menu]").click();
  await t.el(".item", { hasText: "Keyboard and mouse" }).click();
  await t.el(".ask .go").click();
  await t.click(2, 1);
  eq(await t.el(".ask input").count(), 1);
  await t.p.keyboard.type("2");
  await t.p.keyboard.press("Enter");
  eq((await t.g((g) => g.objects.filter((o) => o.kind === "circle").length)), 1);
});

test("copying while text of the page is selected", async (t) => {
  await t.run(TRI);
  await t.p.evaluate(() => getSelection().selectAllChildren(document.querySelector("p")));
  await t.click(4, 0);
  const text = await t.p.evaluate(() => {
    const e = new ClipboardEvent("copy", { clipboardData: new DataTransfer(), cancelable: true, bubbles: true });
    document.dispatchEvent(e);
    return e.clipboardData.getData("text/plain");
  });
  ok(text.startsWith("{"), text || "nothing");
}, { html: doc('<p>Some words</p><geo-pen lang="en" style="height:500px"></geo-pen>') });

test("readers cannot change the drawing", async (t) => {
  await t.run(TRI);
  await t.p.evaluate(() => {
    const g = document.querySelector("geo-pen");
    g.setAttribute("readonly", "");
    g.setAttribute("panel", "");
  });
  eq(await t.el(".eye").first().isDisabled(), true);
  await t.click(3, 2);
  await t.p.keyboard.press("Control+z");
  eq((await t.names()).length, 4);
  // Their own movement they can take back.
  await t.drag([4, 0], [5, 0]);
  eq(await t.value("B"), [5, 0, 0]);
  await t.p.keyboard.press("Control+z");
  eq(await t.value("B"), [4, 0, 0]);
});

test("forms fit into low figures", async (t) => {
  await t.g((g) => (g.style.height = "300px"));
  await t.g((g) => {
    g.setAttribute("toolbar", "slider");
    g.shadowRoot.querySelector("[data-group]").click();
  });
  const [b, m] = [await box(t, ".ask .go"), await box(t, ".main")];
  ok(b.y >= m.y && b.y + b.height <= m.y + m.height + 1, JSON.stringify([b, m]));
  await t.p.keyboard.press("Enter");
  eq(await t.value("a"), 1);
});

test("several lines pasted into the command field", async (t) => {
  await t.el(".cmd input").focus();
  await t.g((g) => {
    const d = new DataTransfer();
    d.setData("text/plain", "A = (0,0) // first\nB = (3,4)\n\nd = Distance(A,B)");
    // Firefox gives artificial clipboard events no data.
    g.shadowRoot.querySelector(".cmd input").dispatchEvent(Object.assign(new Event("paste", { cancelable: true, bubbles: true }), { clipboardData: d }));
  });
  await t.p.keyboard.press("Enter");
  eq([await t.names(), await t.value("d")], [["A", "B", "d"], 5]);
});

test("the number of digits stays in its limits", async (t) => {
  await t.el("[data-key=menu]").click();
  const i = t.el(".pop input[type=number]").first();
  await i.fill("99");
  await i.press("Tab");
  eq([await i.inputValue(), await t.g((g) => g.settings.digits)], ["12", 12]);
});

test("the menu key", async (t) => {
  await t.el("canvas").first().focus();
  await t.p.keyboard.press("Shift+F10");
  eq(await t.g((g) => g.shadowRoot.activeElement?.closest(".menu") !== null), true);
  await t.p.keyboard.press("ArrowDown");
  await t.p.keyboard.press("Escape");
  eq(await focus(t), "canvas");
}, { engine: "chromium" });

test("undo while a point is dragged", async (t) => {
  await t.run("A = (1,1)");
  await t.p.mouse.move(...(await t.at(1, 1)));
  await t.p.mouse.down();
  await t.p.mouse.move(...(await t.at(2, 2)));
  await t.p.keyboard.press("Control+z");
  await t.p.mouse.move(...(await t.at(3, 2)));
  await t.p.mouse.up();
  eq(await t.value("A"), [1, 1, 0]);
});

const LOCKED = doc('<geo-pen lang="en" readonly style="height:400px">A = (0,0); B = (4,0); C = (1,3); n = Polygon(A,B,C)</geo-pen><div style="height:2000px"></div>', "<style>body{margin:0}</style>");
test("a finger scrolls the page over a figure that cannot move", async (t) => {
  await t.g((g) => g.setStyle(["A", "B", "C"], { fixed: true }));
  const [x, y] = await t.at(1.5, 1);
  const cdp = await t.c.newCDPSession(t.p);
  const touch = (type, y) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: y === undefined ? [] : [{ x, y }] });
  await touch("touchStart", y);
  for (let i = 1; i <= 10; i++) await touch("touchMove", y - 15 * i);
  await touch("touchEnd");
  await t.p.waitForFunction(() => scrollY > 80, undefined, { timeout: 2000 }).catch(() => {});
  ok((await t.p.evaluate(() => scrollY)) > 80, "scrolled " + (await t.p.evaluate(() => scrollY)));
}, { engine: "chromium", html: LOCKED, context: { hasTouch: true, isMobile: true, viewport: { width: 390, height: 700 } } });

test("tools work while a slider plays", async (t) => {
  await t.run("a = 1");
  await t.el(".slide .b").click();
  await t.tool("segment");
  await t.click(-3, 1);
  await t.p.waitForTimeout(80);
  await t.click(-3, -2);
  await t.tool("circleRadius");
  await t.click(3, 2);
  await t.p.waitForTimeout(80);
  await t.p.keyboard.type("1");
  await t.p.keyboard.press("Enter");
  eq(await t.names(), ["a", "A", "B", "f", "C", "c"]);
  await t.el("[data-key=undo]").click();
  eq(await t.names(), ["a", "A", "B", "f"]);
});

test("a wrong line of the content leaves the editor usable", async (t) => {
  await t.el(".cmd input").click();
  await t.p.keyboard.type("D = (3,3)");
  await t.p.keyboard.press("Enter");
  // The open quote spoils its own line only.
  eq([await t.names(), await t.el(".fail").count()], [["A", "B", "C", "D"], 1]);
  await t.g((g) => g.clear());
  eq(await t.el(".fail").count(), 0);
  await t.p.evaluate(() => document.querySelector("geo-pen").setAttribute("src", "missing.json"));
  await t.p.waitForFunction(() => document.querySelector("geo-pen").shadowRoot.querySelector(".fail"));
  await t.tool("point");
  await t.click(1, 1);
  eq([await t.names(), await t.el(".fail").count()], [["A"], 0]);
}, { errors: true, html: doc(`<geo-pen lang="en" style="height:500px">A = (0,0)\nx = foo(1)\nB = (1,1)\nt = "open\nC = (2,2)</geo-pen>`) });

test("menus inside a closed shadow tree", async (t) => {
  const middle = (sel) => t.p.evaluate((sel) => {
    const r = window.G.shadowRoot.querySelector(sel).getBoundingClientRect();
    return [r.x + r.width / 2, r.y + r.height / 2];
  }, sel);
  await t.p.evaluate(async () => {
    const root = document.querySelector("#host").attachShadow({ mode: "closed" });
    root.append((window.G = Object.assign(document.createElement("geo-pen"), { lang: "en" })));
    await window.G.ready;
  });
  await t.p.mouse.click(...(await middle("[data-key=flat]")));
  await t.p.mouse.click(...(await middle("[role=menu] .item:nth-child(2)")));
  eq(await t.p.evaluate(() => window.G.layout), "3d");
}, { html: doc('<div id="host"></div>') });

test("sizes, labels and draggable parents of a page", async (t) => {
  eq(await t.p.evaluate(async () => {
    const all = [...document.querySelectorAll("section geo-pen")];
    await Promise.all(all.map((g) => g.ready));
    return all.map((g) => [g.clientWidth, g.clientHeight]);
  }), [[300, 480], [300, 480], [300, 150], [300, 200]]);
  await t.run("A = (1,1)");
  await t.drag([1, 1], [3, 2]);
  eq(await t.value("A"), [3, 2, 0]);
  // The label does not take the focus and the click.
  eq([await focus(t), await t.p.evaluate(() => document.querySelector("#tick").checked)], ["canvas", false]);
  await t.p.evaluate(() => getSelection().selectAllChildren(document.body));
  await t.drag([3, 2], [1, 1]);
  eq(await t.value("A"), [1, 1, 0]);
}, {
  html: doc(`<div draggable="true"><label><geo-pen lang="en" style="height:500px"></geo-pen><input id="tick" type="checkbox"></label></div>` +
    ["height:100%", "height:auto", "height:auto;aspect-ratio:2", "height:200px"].map((s) => `<section style="width:300px"><geo-pen style="${s}"></geo-pen></section>`).join("")),
});

test("a slow page does not take a moving finger for a resting one", async (t) => {
  await t.run("q = Cube((0,0,0), (2,0,0))");
  await t.g((g) => (g.layout = "3d"));
  await t.settle();
  // The page is busy after the finger has come down, like a slow phone that draws.
  await t.p.evaluate(() => {
    window.busy = 0;
    addEventListener("pointerdown", () => {
      for (const s = performance.now(); performance.now() - s < busy; );
    });
  });
  const cdp = await t.p.context().newCDPSession(t.p);
  const send = (type, ...p) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: p.map(([x, y], id) => ({ x, y, id })) });
  const [x, y] = await t.p.evaluate(() => {
    const r = document.querySelector("geo-pen").shadowRoot.querySelectorAll("canvas")[1].getBoundingClientRect();
    return [r.left + 30, r.top + r.height * 0.8];
  });
  const angle = () => t.g((g) => JSON.parse(g.save()).view3[0]);
  const menu = () => t.g((g) => !!g.shadowRoot.querySelector(".pop .item"));
  for (const [busy, rests] of [[0, false], [800, false], [0, true], [300, true]]) {
    const before = await angle();
    await t.p.evaluate((n) => (window.busy = n), busy);
    const all = [send("touchStart", [x, y])];
    if (rests) await t.p.waitForTimeout(busy + 900);
    else for (let i = 1; i <= 8; i++) {
      await t.p.waitForTimeout(20);
      all.push(send("touchMove", [x + 15 * i, y - 5 * i]));
    }
    all.push(send("touchEnd"));
    await Promise.all(all);
    // Longer than a finger has to rest
    await t.p.waitForTimeout(800);
    await t.settle();
    eq([await menu(), Math.abs((await angle()) - before) > 0.2], [rests, !rests], `busy for ${busy} ms, ${rests ? "resting" : "moving"}`);
    if (rests) await t.p.keyboard.press("Escape");
  }
}, { engine: "chromium", context: { hasTouch: true } });

test("a finger that was lifted while the figure was away", async (t) => {
  await t.run("A = (1,1)");
  const cdp = await t.c.newCDPSession(t.p);
  const touch = (type, ...p) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: p.map(([x, y], id) => ({ x, y, id })) });
  const [x, y] = await t.at(1, 1);
  await touch("touchStart", [x, y]);
  await t.p.evaluate(() => (window.G = document.querySelector("geo-pen")).remove());
  await touch("touchEnd");
  await t.p.evaluate(() => document.body.append(window.G));
  await t.settle();
  await touch("touchStart", [x, y]);
  for (let i = 1; i <= 5; i++) await touch("touchMove", [x + 10 * i, y]);
  await touch("touchEnd");
  eq(await t.value("A"), [2, 1, 0]);
}, { engine: "chromium", context: { hasTouch: true } });

test("editing in the list keeps the keys and what was typed", async (t) => {
  await t.run(TRI);
  await t.el(".txt").first().dblclick();
  await t.p.keyboard.type("(1,1)");
  await t.p.keyboard.press("Enter");
  eq(await t.value("A"), [1, 1, 0]);
  await t.p.keyboard.press("Control+z");
  eq(await t.value("A"), [0, 0, 0]);
  // A correction counts, also without Enter.
  await t.el(".txt").nth(3).dblclick();
  await t.p.keyboard.type("Polygon(A,B,");
  await t.p.keyboard.press("Enter");
  await t.p.keyboard.type("(5,5))");
  await t.click(6, -2);
  eq((await t.defs()).n, "Polygon(A, B, (5, 5))");
  // Closing the style card
  await t.click(4, 0);
  await t.el("[data-key=style]").click();
  await t.el(".card input[type=text]").first().fill("hello");
  await t.p.keyboard.press("Tab");
  eq(await t.el(".card select").inputValue(), "caption");
  await t.el(".card .head button").click();
  eq(await focus(t), "canvas");
});

test("typing does not reach the shortcuts of the page", async (t) => {
  await t.p.evaluate(() => {
    window.heard = "";
    for (const k of ["keydown", "keypress", "keyup"]) document.addEventListener(k, (e) => (window.heard += e.key));
  });
  await t.run(TRI);
  await t.el(".cmd input").click();
  await t.p.keyboard.type("sf");
  await t.g((g) => (g.select(["n"]), g.shadowRoot.querySelector("[data-key=style]").click()));
  await t.el(".card input[type=text]").first().focus();
  await t.p.keyboard.type("sf");
  eq(await t.p.evaluate(() => window.heard), "");
});

test("Tab leads out of a menu; no button without use", async (t) => {
  await t.el("[data-key=menu]").focus();
  await t.p.keyboard.press("Enter");
  await t.p.keyboard.press("Shift+Tab");
  await t.el(".menu").waitFor({ state: "detached", timeout: 3000 });
  // Opened with the mouse, the focus stays on its button.
  await t.el("[data-key=menu]").click();
  await t.el(".menu").waitFor();
  await t.p.keyboard.press("Shift+Tab");
  await t.el(".menu").waitFor({ state: "detached", timeout: 3000 });
  await t.p.evaluate(() => document.querySelector("geo-pen").setAttribute("panel", "off"));
  eq(await t.el("[data-key=list]").isVisible(), false);
  await t.g((g) => (g.steps = true));
  await t.el("[data-key=menu]").click();
  await t.el(".item", { hasText: "Step by step" }).click();
  eq([await t.g((g) => g.hasAttribute("steps")), await t.el(".steps").isVisible()], [false, false]);
});

test("the steps leave the buttons of the view free", async (t) => {
  await t.settle();
  eq(await t.g((g) => [...g.shadowRoot.querySelectorAll(".view:not([hidden]) .corner button")].filter((b) => {
    const r = b.getBoundingClientRect();
    return r.width && !b.contains(g.shadowRoot.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
  }).map((b) => b.dataset.key)), []);
}, { html: doc('<geo-pen lang="en" readonly steps style="height:420px">a = 2\nK = Cube((0,0,0),(a,0,0))\nlong = Polygon((0,0,0),(1,2,3),(3,4,5),(5,6,7))</geo-pen>', "<style>body{margin:0}</style>"), context: { viewport: { width: 390, height: 640 } } });

test("properties and files while an address loads", async (t) => {
  eq(await t.p.evaluate(async () => {
    const real = window.fetch;
    const wait = (n) => new Promise((ok) => setTimeout(ok, n));
    window.fetch = async (u) => (await wait(String(u).startsWith("data:") ? 150 : 0), real(u));
    const g = document.createElement("geo-pen");
    g.setAttribute("src", "data:text/plain,Old%3D(1,1)");
    document.body.append(g);
    await wait(80);
    Object.assign(g, { layout: "split", tool: "segment" });
    await g.ready;
    const out = [g.layout, g.tool, g.objects.length];
    g.setAttribute("src", "data:text/plain,Older%3D(1,1)");
    await wait(20);
    g.load({ app: "geopen", version: 1, objects: [{ name: "New", def: "(2, 2)" }] });
    await wait(250);
    return [...out, g.objects.map((o) => o.name).join()];
  }), ["split", "segment", 1, "New"]);
});

test("fingers on two views, and a figure that is hidden under a finger", async (t) => {
  await t.run("A = (1,1)");
  const cdp = await t.c.newCDPSession(t.p);
  const touch = (type, ...p) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: p.map(([x, y], id) => ({ x, y, id })) });
  const views = () => t.g((g) => { const s = JSON.parse(g.save()); return JSON.stringify([s.view2, s.view3]); });
  await t.g((g) => (g.layout = "split"));
  await t.settle();
  const old = await views();
  const [x, y] = await t.at(1, 1);
  const b = await t.el("canvas").nth(1).boundingBox();
  const q = [b.x + 60, b.y + 60];
  await touch("touchStart", [x, y]);
  await touch("touchStart", [x, y], q);
  for (let i = 1; i <= 4; i++) await touch("touchMove", [x + 5 * i, y], [q[0], q[1] + 10 * i]);
  await touch("touchEnd");
  eq(await views(), old);
  ok((await t.value("A"))[0] > 1, "the first finger goes on");
  await t.g((g) => (g.layout = "2d", g.set("A", [1, 1])));
  await t.settle();
  const [u, v] = await t.at(1, 1);
  await touch("touchStart", [u, v]);
  await touch("touchMove", [u + 12, v]);
  await t.p.evaluate(() => (document.querySelector("geo-pen").style.display = "none"));
  await touch("touchMove", [u + 40, v]);
  await touch("touchEnd");
  await t.p.evaluate(() => (document.querySelector("geo-pen").style.display = ""));
  const [ax, ay] = await t.value("A");
  ok(Math.abs(ax - 1) < 1.5 && ay === 1, `A stays near: ${ax}, ${ay}`);
}, { engine: "chromium", context: { hasTouch: true } });

test("a page that changes a row leaves its editing alone", async (t) => {
  await t.run(TRI);
  await t.el(".txt").first().dblclick();
  await t.p.keyboard.type("(2,");
  await t.g((g) => g.setStyle("A", { color: "#c62828" }));
  await t.p.keyboard.type("2)");
  await t.p.keyboard.press("Enter");
  eq([await t.value("A"), await t.el(".eye").first().evaluate((e) => e.style.getPropertyValue("--c"))], [[2, 2, 0], "#c62828"]);
});

test("Escape takes back a movement that goes on", async (t) => {
  await t.run("A = (1,1)");
  await t.p.mouse.move(...(await t.at(1, 1)));
  await t.p.mouse.down();
  await t.p.mouse.move(...(await t.at(2, 2)));
  await t.p.keyboard.press("Escape");
  await t.p.mouse.move(...(await t.at(3, 2)));
  await t.p.mouse.up();
  eq(await t.value("A"), [1, 1, 0]);
});

test("a frame whose address changes only behind the #", async (t) => {
  const names = () => t.p.evaluate(() => document.querySelector("iframe").contentDocument.querySelector("geo-pen")?.objects?.map((o) => o.name).join());
  await t.p.waitForFunction(() => document.querySelector("iframe").contentDocument?.querySelector("geo-pen")?.objects?.length === 1);
  await t.p.evaluate(() => (document.querySelector("iframe").src = "embed.html#B = (2,2); C = (3,3)"));
  await t.p.waitForFunction(() => document.querySelector("iframe").contentDocument?.querySelector("geo-pen")?.objects?.length === 2);
  eq(await names(), "B,C");
}, { html: '<!doctype html><iframe src="embed.html#A = (1,1)" style="width:600px;height:400px"></iframe>' });

test("the system's own colours", async (t) => {
  await t.run(TRI);
  await t.g((g) => (g.select(["n"]), g.shadowRoot.querySelector("[data-key=style]").click()));
  const back = (sel) => t.el(sel).evaluateAll((l) => new Set(l.map((e) => getComputedStyle(e).backgroundColor)).size);
  eq([await back(".colors button"), await back("[data-group=move], [data-group=line]")], [8, 2]);
}, { context: { forcedColors: "active" } });

test("fitting keeps the points away from the buttons", async (t) => {
  await t.run("A = (0,0); B = (3,0)\nk = Cube(A,B)");
  await t.g((g) => (g.layout = "split"));
  await t.settle();
  await t.g((g) => g.fit());
  await t.settle();
  const free = await t.g((g) => ["2d", "3d"].map((v, i) => {
    const box = g.shadowRoot.querySelectorAll(".view")[i];
    const right = box.querySelector(".corner:not(.up)").getBoundingClientRect().left - box.getBoundingClientRect().left;
    const at = [...g.svg(v).matchAll(/d="M(-?[\d.]+) (-?[\d.]+)A[\d.]+ /g)].map((m) => +m[1]);
    return at.length > 3 && Math.max(...at) < right;
  }));
  eq(free, [true, true]);
}, { context: { viewport: { width: 900, height: 500 } } });

test("a screen reader hears the name, definition, value and state of a row", async (t) => {
  await t.run(TRI);
  await t.g((g) => g.select(["n"]));
  await t.settle();
  const rows = () => t.el(".txt").evaluateAll((l) => l.map((e) => [e.textContent, e.getAttribute("aria-label"), e.getAttribute("aria-pressed")]));
  const at = (l) => l.find((r) => r[0].startsWith("Polygon"));
  eq((await rows())[0].slice(1), [null, "false"]);
  ok(/^Polygon n = Polygon\(A, B, C\).*\d$/.test(at(await rows())[0]), at(await rows())[0]);
  eq(at(await rows())[2], "true");
  // A row that is built again keeps its state.
  await t.g((g) => g.setStyle("n", { color: "#c62828" }));
  await t.settle();
  eq(at(await rows())[2], "true");
  // A field is not inside of a button, and menus with fields are dialogs.
  await t.el(".txt").first().dblclick();
  eq(await t.el(".edit").evaluate((e) => !!e.closest("[role=button]")), false);
  await t.p.keyboard.press("Escape");
  eq(await t.el(".txt").first().getAttribute("role"), "button");
  await t.el("[data-key=menu]").click();
  eq(await t.el(".menu").getAttribute("role"), "dialog");
});
