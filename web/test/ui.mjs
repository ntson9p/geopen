import { readFileSync } from "node:fs";
import { eq, near, ok, test } from "./lib.mjs";

const TRI = "A = (0,0)\nB = (4,0)\nC = (1,3)";
const phone = { viewport: { width: 390, height: 760 }, hasTouch: true, isMobile: true, deviceScaleFactor: 2 };

test("points: click, snap, drag, undo, redo", async (t) => {
  await t.tool("point");
  await t.click(1, 2);
  await t.click(-2.02, 1.03); // close to a grid crossing
  eq(await t.value("A"), [1, 2, 0]);
  eq(await t.value("B"), [-2, 1, 0]);
  await t.tool("move");
  await t.drag([1, 2], [3, -1]);
  eq(await t.value("A"), [3, -1, 0]);
  await t.p.keyboard.press("ControlOrMeta+z");
  eq(await t.value("A"), [1, 2, 0]);
  await t.p.keyboard.press("ControlOrMeta+Shift+z");
  eq(await t.value("A"), [3, -1, 0]);
  await t.el("[data-key=undo]").click();
  await t.el("[data-key=undo]").click();
  eq(await t.names(), ["A"]);
  await t.el("[data-key=redo]").click();
  eq(await t.names(), ["A", "B"]);
});

test("toolbar: groups, menus, hint, escape", async (t) => {
  await t.el("[data-group=line]").click();
  await t.el(".pop button", { hasText: "Ray" }).filter({ hasText: /^Ray$/ }).click();
  eq(await t.g((g) => g.tool), "ray");
  ok((await t.el(".hint").textContent()).includes("starting point"), "hint");
  await t.click(0, 0);
  await t.click(2, 1);
  eq(await t.defs(), { A: "(0, 0)", B: "(2, 1)", f: "Ray(A, B)" });
  await t.p.keyboard.press("Escape");
  eq(await t.g((g) => g.tool), "move");
  eq(await t.el("[data-group=move]").getAttribute("aria-pressed"), "true");
  // The group keeps the tool that was used last.
  await t.el("[data-group=line]").click();
  eq(await t.g((g) => g.tool), "ray");
  await t.p.keyboard.press("Escape"); // closes the menu only
  eq(await t.el(".pop[role=menu]").count(), 0);
  eq(await t.g((g) => g.tool), "ray");
});

test("segments and circles by dragging", async (t) => {
  await t.tool("segment");
  await t.drag([0, 0], [3, 2]);
  await t.tool("circle");
  await t.drag([-2, 0], [-2, 1]);
  const d = await t.defs();
  eq(Object.values(d), ["(0, 0)", "(3, 2)", "Segment(A, B)", "(-2, 0)", "(-2, 1)", "Circle(C, D)"]);
});

test("polygon: closing, double click, finish button", async (t) => {
  await t.tool("polygon");
  for (const [x, y] of [[0, 0], [3, 0], [2, 2], [0, 0]]) await t.click(x, y);
  eq((await t.defs())["poly1"], "Polygon(A, B, C)");
  for (const [x, y] of [[-3, 0], [-1, 0], [-1, 2]]) await t.click(x, y);
  await t.el(".hint button").click();
  eq((await t.defs())["poly2"], "Polygon(D, E, F)");
  for (const [x, y] of [[-3, -3], [-1, -3], [-1, -2]]) await t.click(x, y);
  await t.p.keyboard.press("Enter");
  eq((await t.defs())["poly3"], "Polygon(G, H, I)");
});

test("tools that ask for a number", async (t) => {
  await t.tool("circleRadius");
  await t.click(0, 0);
  ok(await t.el(".ask").isVisible(), "asks");
  await t.p.keyboard.type("2 +"); // not finished
  await t.p.keyboard.press("Enter");
  ok((await t.el(".ask .err").textContent()).includes("cannot be read"), "shows the error");
  await t.p.keyboard.press("ControlOrMeta+a");
  await t.p.keyboard.type("5/2");
  await t.p.keyboard.press("Enter");
  ok(!(await t.el(".ask").isVisible()), "closed");
  eq((await t.defs())["c"], "Circle(A, 5 / 2)");
  await t.tool("rotate");
  await t.click(2.5, 0); // the circle
  await t.click(3, 3);
  await t.p.keyboard.press("Escape");
  ok(!(await t.el(".ask").isVisible()), "cancelled");
  eq((await t.names()).length, 2, "the centre that was placed for it goes, too");
});

test("measuring and marks", async (t) => {
  await t.run(TRI + "\ns = Segment(A,B)");
  await t.tool("angle");
  await t.click(4, 0);
  await t.click(0, 0);
  await t.click(1, 3);
  near(await t.value((await t.names()).at(-1)), Math.atan2(3, 1), 1e-12);
  await t.tool("distance");
  await t.click(2, 0);
  eq(await t.value((await t.names()).at(-1)), 4);
});

test("object list: select, edit, rename, hide, delete", async (t) => {
  await t.run(TRI + "\nt1 = Polygon(A,B,C)\nk = Circle(A,B,C)");
  const row = (i) => t.el(".row").nth(i);
  await row(3).locator(".txt").click();
  eq(await row(3).getAttribute("class"), "row sel");
  await row(4).locator(".txt").dblclick();
  const edit = t.el(".edit");
  eq(await edit.inputValue(), "Circle(A, B, C)");
  await edit.fill("Circle(A, Q)");
  await edit.press("Enter");
  ok((await t.el(".row .err").textContent()).includes("Q"), "error stays");
  await edit.fill("Circle(A, 2)");
  await edit.press("Enter");
  eq((await t.defs())["k"], "Circle(A, 2)");
  // A free point by its coordinates
  await row(0).locator(".txt").dblclick();
  await edit.fill("(1, 1)");
  await edit.press("Enter");
  eq(await t.value("A"), [1, 1, 0]);
  await row(1).locator(".b").click();
  await t.el(".pop .item", { hasText: "Rename" }).filter({ hasText: "Rename" }).click();
  await t.p.keyboard.type("P_1");
  await t.p.keyboard.press("Enter");
  eq((await t.defs())["t1"], "Polygon(A, P_1, C)");
  await row(4).locator(".eye").click();
  eq(await t.g((g) => g.objects[4].visible), false);
  await row(0).locator(".txt").click();
  await t.p.keyboard.press("Delete");
  eq(await t.names(), ["P_1", "C"]);
});

test("command line: completion, history, messages", async (t) => {
  const cmd = t.el(".cmd input");
  await cmd.click();
  await t.p.keyboard.type("Perp");
  ok((await t.el(".sugg button").count()) >= 3, "suggestions");
  await t.p.keyboard.press("Escape");
  await cmd.fill("");
  await t.p.keyboard.type("A = (1, 2)\n");
  await t.p.keyboard.type("Circ");
  await t.p.keyboard.press("Tab");
  await t.p.keyboard.type("A, 3");
  eq(await cmd.inputValue(), "Circle(A, 3)");
  await t.p.keyboard.press("Enter");
  eq(await cmd.inputValue(), "");
  await t.p.keyboard.type("Circle(A, Z)\n");
  eq(await t.el(".cmd .err").textContent(), "There is no object called Z");
  await cmd.fill("");
  await t.p.keyboard.press("ArrowUp");
  eq(await cmd.inputValue(), "Circle(A, 3)");
  await cmd.fill("x^2 + y^2 = 4");
  await t.p.keyboard.press("Enter");
  eq((await t.names()).length, 3);
  // Undo in the text field is the browser's own.
  await t.p.keyboard.press("ControlOrMeta+z");
  eq((await t.names()).length, 3);
});

test("sliders: form, dragging as one step, keys, animation", async (t) => {
  await t.el("[data-group=more]").click();
  await t.el(".pop .item").first().click();
  const f = t.el(".ask input");
  await f.nth(0).fill("r");
  await f.nth(1).fill("1");
  await f.nth(2).fill("0");
  await f.nth(3).fill("4");
  await f.nth(4).fill("0.5");
  await f.nth(4).press("Enter");
  eq(await t.value("r"), 1);
  await t.run("Circle((0,0), r)");
  const s = t.el(".slide input");
  const b = await s.boundingBox();
  await t.p.mouse.move(b.x + 8 + (b.width - 16) * 0.25, b.y + b.height / 2);
  await t.p.mouse.down();
  for (let i = 0; i <= 10; i++) await t.p.mouse.move(b.x + 8 + (b.width - 16) * (0.25 + 0.05 * i), b.y + b.height / 2);
  await t.p.mouse.up();
  eq(await t.value("r"), 3);
  await t.el("[data-key=undo]").click();
  eq(await t.value("r"), 1);
  await s.focus();
  await t.p.keyboard.press("ArrowRight");
  eq(await t.value("r"), 1.5);
  await t.el(".slide .b").click();
  await t.p.waitForTimeout(300);
  const v = await t.value("r");
  ok(v > 1.5 && v <= 4, "moves " + v);
  await t.el(".slide .b").click();
  const w = await t.value("r");
  await t.p.waitForTimeout(150);
  eq(await t.value("r"), w);
});

test("style editor", async (t) => {
  await t.run(TRI + "\nt1 = Polygon(A,B,C)");
  await t.g((g) => g.select(["t1"]));
  await t.el("[data-key=style]").click();
  await t.el(".colors button").nth(4).click();
  await t.el(".seg button").nth(1).click();
  await t.el(".card select").selectOption("value");
  const o = await t.g((g) => g.objects[3]);
  eq([o.color, o.dash, o.label], ["#c62828", 1, "value"]);
  const fill = t.el(".card input[type=range]").nth(1);
  const b = await fill.boundingBox();
  await t.p.mouse.move(b.x + b.width * 0.2, b.y + b.height / 2);
  await t.p.mouse.down();
  await t.p.mouse.move(b.x + b.width * 0.5, b.y + b.height / 2);
  await t.p.mouse.move(b.x + b.width * 0.8, b.y + b.height / 2);
  await t.p.mouse.up();
  ok((await t.g((g) => g.objects[3].fill)) > 0.6, "filled");
  await t.el("[data-key=undo]").click(); // the whole drag
  eq(await t.g((g) => g.objects[3].fill), o.fill);
  await t.el("[data-key=undo]").click();
  eq(await t.g((g) => g.objects[3].label), "none");
});

test("context menu, right drag, wheel, keys", async (t) => {
  await t.run(TRI);
  await t.click(4, 0, 0, 0, { button: "right" });
  ok((await t.el(".pop .item").first().textContent()).includes("Point B"), "menu of B");
  await t.el(".pop .item").last().click();
  eq(await t.names(), ["A", "C"]);
  const [x] = await t.at(0, 0);
  await t.drag([2, 2], [3, 2], { button: "right" });
  eq(await t.el(".pop[role=menu]").count(), 0);
  const [x2] = await t.at(0, 0);
  near(x2 - x, 50, 1);
  // The point under the pointer stays where it is.
  const [cx, cy] = await t.at(1, 3);
  await t.p.mouse.move(cx, cy);
  await t.p.mouse.wheel(0, -200);
  await t.p.waitForTimeout(50);
  near(await t.at(1, 3), [cx, cy], 1);
  ok((await t.at(0, 0))[0] < x2, "larger");
  await t.click(1, 3);
  await t.p.keyboard.press("ArrowRight");
  const v = await t.value("C");
  ok(v[0] > 1 && v[1] === 3, "moved with a key");
  await t.p.keyboard.press("ControlOrMeta+a");
  await t.p.keyboard.press("Delete");
  eq(await t.names(), []);
});

test("labels can be dragged", async (t) => {
  await t.run("A = (0,0)");
  const [x, y] = await t.at(0, 0);
  await t.settle();
  const at = await t.p.evaluate(([x, y]) => {
    // Find the label: dark pixels next to the point.
    const c = document.querySelector("geo-pen").shadowRoot.querySelector("canvas");
    const r = c.getBoundingClientRect();
    const d = c.getContext("2d").getImageData(x - r.left - 30, y - r.top - 30, 60, 60).data;
    let [sx, sy, n] = [0, 0, 0];
    for (let j = 0; j < 60; j++) for (let i = 0; i < 60; i++) {
      const k = (j * 60 + i) * 4;
      if (d[k] < 70 && d[k + 1] < 70 && d[k + 2] < 80 && Math.hypot(i - 30, j - 30) > 7) (sx += i), (sy += j), n++;
    }
    return [x - 30 + sx / n, y - 30 + sy / n];
  }, [x, y]);
  await t.p.mouse.move(...at);
  await t.p.mouse.down();
  await t.p.mouse.move(at[0] + 40, at[1] + 30);
  await t.p.mouse.up();
  const off = JSON.parse(await t.g((g) => g.save())).objects[0].offset;
  ok(off && Math.abs(off[0]) > 20 && Math.abs(off[1]) > 10, "offset " + off);
  eq(await t.value("A"), [0, 0, 0]);
});

test("menu: new, save, open, export, settings", async (t) => {
  await t.run(TRI + "\nPolygon(A,B,C)");
  const pick = async (s) => {
    await t.el("[data-key=menu]").click();
    await t.el(".pop .item").filter({ hasText: s }).first().click();
  };
  const down = async (s) => {
    const [d] = await Promise.all([t.p.waitForEvent("download"), pick(s)]);
    return [d.suggestedFilename(), readFileSync(await d.path())];
  };
  const [name, json] = await down("Save");
  eq(name, "geopen.json");
  const [, png] = await down("PNG");
  eq([...png.subarray(1, 4)], [80, 78, 71]);
  const [, svg] = await down("SVG");
  ok(svg.toString().startsWith("<svg"), "svg");
  await pick("New");
  eq(await t.names(), []);
  const [chooser] = await Promise.all([t.p.waitForEvent("filechooser"), pick("Open")]);
  await chooser.setFiles({ name: "a.json", mimeType: "application/json", buffer: json });
  await t.p.waitForFunction(() => document.querySelector("geo-pen").objects.length === 4);
  const [again] = await Promise.all([t.p.waitForEvent("filechooser"), pick("Open")]);
  await again.setFiles({ name: "b.json", mimeType: "application/json", buffer: Buffer.from("{broken") });
  await t.el(".toast").waitFor();
  eq((await t.names()).length, 4);
  await pick("Grid");
  eq(await t.g((g) => g.settings.grid), false);
  await pick("Dark");
  eq(await t.g((g) => g.classList.contains("dark")), true);
  await t.el("[data-key=menu]").click();
  await t.el(".pop select").selectOption("vi");
  eq(await t.el("[data-key=undo]").getAttribute("aria-label"), "Hoàn tác");
});

test("space: points on the ground and above, orbit, solids", async (t) => {
  await t.g((g) => (g.layout = "3d"));
  await t.tool("point");
  await t.click(1, 2, 0, 1);
  eq(await t.value("A"), [1, 2, 0]);
  await t.tool("move");
  // A second click on the point changes to up and down.
  await t.click(1, 2, 0, 1);
  await t.p.waitForTimeout(20);
  await t.click(1, 2, 0, 1);
  ok((await t.el(".hint").textContent()).includes("Up and down"), "vertical");
  await t.drag([1, 2, 0, 1], [1, 2, 2, 1]);
  near(await t.value("A"), [1, 2, 2], 1e-9);
  const yaw = JSON.parse(await t.g((g) => g.save())).view3;
  const r = await t.el("canvas").nth(1).boundingBox();
  await t.p.mouse.move(r.x + 30, r.y + r.height - 30);
  await t.p.mouse.down();
  await t.p.mouse.move(r.x + 130, r.y + r.height - 60, { steps: 5 });
  await t.p.mouse.up();
  const now = JSON.parse(await t.g((g) => g.save())).view3;
  ok(now[0] !== yaw[0] && now[1] !== yaw[1], "turned");
  await t.g((g) => (g.clear(), g.look(30, 20)));
  await t.tool("pyramid");
  for (const p of [[2, 2, 0, 1], [-2, 2, 0, 1], [-2, -2, 0, 1], [2, -2, 0, 1], [2, 2, 0, 1]]) await t.click(...p);
  await t.click(0, 0, 0, 1);
  eq((await t.g((g) => g.objects.filter((o) => o.kind === "solid"))).length, 1);
});

test("space: cube and section with the mouse", async (t) => {
  await t.g((g) => (g.layout = "3d"));
  await t.tool("cube");
  await t.click(-1, -1, 0, 1);
  await t.click(1, -1, 0, 1);
  const [cube, volume] = await t.g((g) => g.objects.filter((o) => o.kind === "solid").flatMap((o) => [o.name, o.value]));
  eq(volume, "8");
  await t.run(`P = Midpoint(Edge(${cube}, 1))\nq = Plane((0,0,1), (1,0,1), (0,1,1))`);
  await t.run(`s = Section(q, ${cube})`);
  near(Number(await t.g((g) => g.objects.at(-1).value)), 4, 1e-9);
});

test("space: standard directions and perspective", async (t) => {
  await t.g((g) => (g.layout = "3d"));
  await t.el("[data-key=views]").click();
  await t.el(".pop .item").nth(1).click();
  await t.p.waitForFunction(() => Math.abs(JSON.parse(document.querySelector("geo-pen").save()).view3[1] - Math.PI / 2) < 1e-9);
  await t.el("[data-key=perspective]").click();
  eq(await t.g((g) => g.settings.perspective), true);
  eq(await t.el("[data-key=perspective]").getAttribute("aria-pressed"), "true");
});

test("both views show the same points", async (t) => {
  await t.g((g) => (g.layout = "split"));
  await t.settle();
  await t.tool("point");
  await t.click(1, 1);
  await t.click(-1, 2, 0, 1);
  eq(await t.value("B"), [-1, 2, 0]);
  await t.tool("move");
  await t.drag([-1, 2], [-1, 0]);
  eq(await t.value("B"), [-1, 0, 0]);
});

test("touch: tap, drag, pinch, long press", async (t) => {
  await t.run("A = (0,0)");
  const cdp = await t.c.newCDPSession(t.p);
  const touch = (type, ...pts) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: pts.map(([x, y], id) => ({ x, y, id })) });
  const [x, y] = await t.at(0, 0);
  // Fingers are not precise.
  await touch("touchStart", [x + 12, y - 9]);
  for (let i = 1; i <= 5; i++) await touch("touchMove", [x + 12 + i * 10, y - 9 - i * 10]);
  await touch("touchEnd");
  eq(await t.value("A"), [1, 1, 0]);
  const before = JSON.parse(await t.g((g) => g.save())).view2;
  await touch("touchStart", [150, 250]);
  await touch("touchStart", [150, 250], [250, 250]);
  for (let i = 1; i <= 5; i++) await touch("touchMove", [150 - i * 10, 250], [250 + i * 10, 250]);
  await touch("touchEnd");
  const after = JSON.parse(await t.g((g) => g.save())).view2;
  near(after[2] / before[2], 2, 0.05);
  eq(await t.value("A"), [1, 1, 0]);
  const [ax, ay] = await t.at(1, 1);
  await touch("touchStart", [ax, ay]);
  await t.p.waitForTimeout(750);
  ok((await t.el(".pop .item").first().textContent()).includes("Point A"), "menu");
  await touch("touchEnd");
  await t.p.waitForTimeout(50);
  ok(await t.el(".pop .item").first().isVisible(), "menu stays");
  await t.el(".pop .item").last().tap();
  eq(await t.names(), []);
  await t.tool("point");
  await t.p.touchscreen.tap(100, 300);
  eq(await t.names(), ["A"]);
}, { context: phone, engine: "chromium" });

test("phone layout has no overflow", async (t) => {
  await t.run(TRI + "\nPolygon(A,B,C)");
  for (const w of [320, 390, 700]) {
    await t.p.setViewportSize({ width: w, height: 640 });
    await t.settle();
    const bad = await t.g((g) => {
      const R = g.getBoundingClientRect();
      return [...g.shadowRoot.querySelectorAll("button, input, .hint")].filter((e) => {
        if (e.closest(".tools") || !e.offsetParent) return false;
        const r = e.getBoundingClientRect();
        return r.left < R.left - 1 || r.right > R.right + 1;
      }).map((e) => e.outerHTML.slice(0, 80));
    });
    eq(bad, [], String(w));
  }
}, { context: phone });

test("check boxes and conditions", async (t) => {
  await t.run(TRI + "\nt1 = Polygon(A,B,C)\nk = Circle(A,B,C)\na = 1");
  const paths = () => t.g((g) => g.svg().match(/<path/g).length);
  const all = await paths();
  // A box for the selected objects, as one step
  await t.g((g) => g.select(["t1", "k"]));
  await t.el("[data-group=more]").click();
  await t.el(".pop button", { hasText: "Check box" }).click();
  ok((await t.el(".ask small").textContent()).endsWith("t1, k"), "says what it is for");
  await t.el(".ask input").fill("Show the circle");
  await t.p.keyboard.press("Enter");
  eq((await t.names()).at(-1), "b");
  eq(await t.g((g) => g.objects.map((o) => o.when ?? "")), ["", "", "", "b", "b", "", ""]);
  const box = t.el(".rows input[type=checkbox]");
  eq([await box.isChecked(), await t.el(".tick").textContent()], [true, "Show the circle"]);
  eq(await paths(), all);
  await box.click();
  ok((await paths()) < all, "hidden");
  eq(await t.value("b"), false);
  await t.p.keyboard.press("Control+z");
  eq([await t.value("b"), await box.isChecked()], [true, true]);
  await t.el("[data-key=undo]").click();
  eq([(await t.names()).length, await t.g((g) => g.objects.some((o) => o.when))], [6, false]);
  // The condition in the style card
  await t.g((g) => g.select(["k"]));
  await t.el("[data-key=style]").click();
  const when = t.el(".card input[placeholder='a > 2']");
  await when.fill("a > 2 &&");
  await when.press("Enter");
  ok(await t.el(".card .err").textContent(), "a message");
  await when.fill("a >= 2");
  await when.press("Enter");
  eq([await t.el(".card .err").textContent(), await t.g((g) => g.objects[4].when)], ["", "a >= 2"]);
  ok((await paths()) < all, "hidden");
  await t.g((g) => g.set("a", 2));
  eq(await paths(), all);
  await t.el("[data-key=undo]").click();
  await t.el("[data-key=undo]").click();
  eq([await when.inputValue(), await t.g((g) => g.objects[4].when ?? null)], ["", null]);
  // From the page
  await t.g((g) => g.setStyle(["k", "t1"], { when: "a > 5", color: "#c62828" }));
  eq(await t.g((g) => [g.objects[3].when, g.objects[4].color]), ["a > 5", "#c62828"]);
  await t.g((g) => g.undo());
  eq(await t.g((g) => [g.objects[3].when ?? null, g.objects[4].color === "#c62828"]), [null, false]);
  eq(await t.g((g) => { try { g.setStyle("k", { when: "a" }); } catch (e) { return e.key; } }), "condition");
});

test("readers can tick a box", async (t) => {
  const box = t.el(".sliders input[type=checkbox]");
  eq([await t.el(".sliders label").allTextContents(), await box.isChecked()], [["Circle", "r = 1.5"], false]);
  const n = await t.g((g) => g.svg().length);
  await t.el(".sliders .tick").click();
  ok((await t.g((g) => g.svg().length)) > n, "shown");
  await t.p.keyboard.press("Space");
  eq(await t.value("show"), false);
  await t.g((g) => g.set("show", true));
  eq(await box.isChecked(), true);
}, {
  html: `<!doctype html><script type="module" src="geopen.js"></script>
<geo-pen lang="en" readonly style="height:400px"><script type="application/json">{"app":"geopen","version":1,"objects":[
{"name":"A","def":"(0,0)"},{"name":"show","def":"false","caption":"Circle"},{"name":"r","def":"1.5"},{"name":"c","def":"Circle(A, r)","when":"show && r > 1"}]}</script></geo-pen>`,
});

test("fitting leaves room for sliders and check boxes", async (t) => {
  const free = async () => {
    const b = await t.el(".low").boundingBox();
    const out = [];
    for (const [x, y] of [[-4, -3], [4, -3], [-4, 3]]) out.push(await t.at(x, y));
    return out.every(([x, y]) => x > b.x + b.width || y < b.y);
  };
  ok(await free(), "after the start");
  await t.g((g) => { g.style.width = "360px"; });
  await t.p.waitForTimeout(100);
  ok(await free(), "narrow");
  await t.g((g) => { g.run("s2 = true\ns3 = 4"); g.fit(); });
  ok(await free(), "more of them");
}, {
  html: `<!doctype html><script type="module" src="geopen.js"></script>
<geo-pen lang="en" readonly style="height:400px;width:700px">P = (-4,-3); Q = (4,-3); R = (-4,3); r = 1; s = true</geo-pen>`,
});

test("reading a figure: no editing, sliders work, page scrolls", async (t) => {
  eq(await t.names(), ["A", "r", "c", "B"]);
  eq(await t.el(".top").isVisible(), false);
  eq(await t.el(".panel").isVisible(), false);
  const s = t.el(".sliders input");
  await s.focus();
  await t.p.keyboard.press("ArrowRight");
  near(await t.value("r"), 1.6, 1e-9);
  // Points on objects may still be moved, that is what the figure is for.
  await t.g((g) => g.undo());
  const [x, y] = await t.at(0, 0);
  await t.p.mouse.move(x + 90, y + 90);
  await t.p.mouse.wheel(0, 300);
  await t.p.waitForTimeout(100);
  ok((await t.p.evaluate(() => scrollY)) > 100, "page scrolls");
  await t.g((g) => g.select(["A"]));
  await t.click(0, 0);
  await t.p.keyboard.press("Delete");
  eq((await t.names()).length, 4);
  // The page itself may do everything.
  eq(await t.run("X = (1,1)"), ["X"]);
}, {
  html: `<!doctype html><style>geo-pen{height:400px}</style><script type="module" src="geopen.js"></script><p>Text</p>
<geo-pen lang="en" readonly>
  // A circle with a point on it
  A = (0, 0)
  r = 1.5
  c = Circle(A, r)
  B = Point(c)
</geo-pen><div style="height:3000px"></div>`,
});

test("polyline, attach, make free", async (t) => {
  await t.tool("polyline");
  for (const [x, y] of [[0, 0], [2, 0], [2, 2]]) await t.click(x, y);
  await t.el(".hint button").click();
  eq((await t.defs())["path1"], "Polyline(A, B, C)");
  await t.run("c = Circle((-3,0), 1)");
  await t.tool("attach");
  await t.click(0, 0);
  await t.click(-3, 1);
  eq((await t.defs())["A"], "Point(c)");
  near(await t.value("A"), [-2, 0, 0]);
  await t.tool("move");
  await t.click(-2, 0, 0, 0, { button: "right" });
  await t.el(".pop .item", { hasText: "Make free" }).click();
  eq((await t.defs())["A"], "(-2, 0)");
  // The centre of a circle cannot sit on it.
  await t.run("M = (4,3)\nd = Circle(M, 1)");
  await t.tool("attach");
  await t.click(4, 3);
  await t.click(4, 4);
  ok((await t.el(".toast").textContent()).includes("depend on itself"), "says why");
});

test("comparing objects", async (t) => {
  await t.run(TRI + "\nD = Midpoint(A,C)\nE = Midpoint(B,C)\nf = Segment(D,E)\ng = Segment(A,B)");
  await t.tool("relation");
  await t.click(1, 1.5); // D is not a segment: chosen and dropped again
  await t.click(1, 1.5);
  await t.click(1.5, 1.5);
  await t.click(3, 0);
  const facts = await t.el(".facts").innerText();
  ok(/Always:\s*parallel, ratio 1 : 2/.test(facts), facts);
  ok(/Not:.*perpendicular/.test(facts), facts);
  eq(await t.g((g) => g.relations(["f", "g"]).filter((r) => r.always).map((r) => r.key)), ["parallel", "ratio"]);
  await t.tool("move");
  ok(!(await t.el(".facts").isVisible()), "gone with the tool");
});

test("traces", async (t) => {
  await t.run("A = (0,0)\nB = (2,0)\nM = Midpoint(A,B)");
  await t.click(1, 0, 0, 0, { button: "right" });
  await t.el(".pop .item", { hasText: "Leave a trace" }).click();
  await t.drag([2, 0], [2, 4]);
  const dots = () => t.g((g) => (g.svg().match(/fill-opacity="0.55"/g) ?? []).length);
  ok((await dots()) >= 5, "marks");
  await t.el("[data-key=menu]").click();
  await t.el(".pop .item", { hasText: "Clear traces" }).click();
  eq(await dots(), 0);
});

test("copy, cut, paste, duplicate", async (t) => {
  await t.run("A = (0,0)\nB = (2,0)\nc = Circle(A,B)");
  await t.click(0, 2);
  await t.p.keyboard.press("ControlOrMeta+c");
  await t.p.keyboard.press("ControlOrMeta+v");
  eq((await t.names()).length, 6);
  eq(await t.g((g) => g.objects[5].def), "Circle(C, D)");
  await t.p.keyboard.press("ControlOrMeta+d"); // the copy is selected
  eq((await t.names()).length, 9);
  await t.p.keyboard.press("ControlOrMeta+x");
  eq((await t.names()).length, 8, "only the circle goes");
  await t.p.keyboard.press("ControlOrMeta+z");
  eq((await t.names()).length, 9);
  // Text in an input stays text.
  await t.el(".cmd input").fill("Circle");
  await t.p.keyboard.press("ControlOrMeta+a");
  await t.p.keyboard.press("ControlOrMeta+c");
  await t.el(".cmd input").fill("");
  await t.p.keyboard.press("ControlOrMeta+v");
  eq(await t.el(".cmd input").inputValue(), "Circle");
}, { context: { permissions: ["clipboard-read", "clipboard-write"] } });

test("step by step", async (t) => {
  await t.run(TRI + "\nt1 = Polygon(A,B,C)\nk = Circle(A,B,C)");
  await t.el("[data-key=menu]").click();
  await t.el(".pop .item", { hasText: "Step by step" }).click();
  eq(await t.el(".steps span").textContent(), "0 / 5");
  const on = t.el(".steps [data-key=stepOn]");
  for (let i = 0; i < 4; i++) await on.click();
  eq(await t.el(".steps em").textContent(), "t1 = Polygon(A, B, C)");
  eq(await t.g((g) => (g.svg().match(/<path/g) ?? []).length > 0 && !g.svg().includes("A3.") ), true);
  eq(await t.el(".row.later").count(), 1);
  await on.click();
  ok(await on.isDisabled(), "at the end");
  await t.el(".steps [data-key=stepFirst]").click();
  eq(await t.g((g) => g.step), 0);
  await t.el(".steps [data-key=play]").click();
  await t.p.waitForFunction(() => document.querySelector("geo-pen").step >= 1);
  // A new object ends the playing.
  await t.run("Z = (5,5)");
  eq(await t.g((g) => g.step), undefined);
});

test("net with its slider, plane from the front", async (t) => {
  await t.g((g) => (g.layout = "3d"));
  await t.run("q = Cube((0,0,0), (2,0,0))");
  await t.tool("net");
  await t.click(1, 1, 2, 1);
  const o = await t.g((g) => g.objects.slice(-2));
  eq(o[0].range, [0, 1, 0.01]);
  eq(o[1].def, `Net(q, ${o[0].name})`);
  await t.run("A = (1,0,0)\nB = (0,1,0)\nC = (0,0,1)\np = Plane(A,B,C)");
  eq(await t.g((g) => g.face("p")), true);
  const s = JSON.parse(await t.g((g) => g.save()));
  near(s.view3.slice(0, 2), [Math.PI / 4, Math.asin(1 / Math.sqrt(3))], 1e-9);
  await t.el("[data-key=views]").click();
  await t.el(".pop .item", { hasText: "From above" }).click();
  await t.p.waitForFunction(() => Math.abs(JSON.parse(document.querySelector("geo-pen").save()).view3[1] - Math.PI / 2) < 1e-9);
});

test("LaTeX", async (t) => {
  await t.run(TRI + "\nk = Circle(A,B,C)\nα = Angle(B,A,C)");
  const s = await t.g((g) => g.tikz());
  ok(s.startsWith("% \\usepackage{tikz}\n\\begin{tikzpicture}") && s.trimEnd().endsWith("\\end{tikzpicture}"), s);
  ok(s.includes("controls") && s.includes("{$A$}") && !/NaN|undefined/.test(s), s);
});

test("every text has a translation", async (t) => {
  const missing = await t.p.evaluate(async () => {
    const { LANGS } = await import("./geopen.js");
    const all = Object.keys(LANGS.en.dict);
    return Object.entries(LANGS).flatMap(([l, { dict }]) => all.filter((k) => !dict[k] || dict[k].split("|").length !== LANGS.en.dict[k].split("|").length).map((k) => l + ":" + k));
  });
  eq(missing, []);
});

test("every tool has an icon and a text", async (t) => {
  const bad = await t.p.evaluate(async () => {
    const { LANGS, TOOLBARS, ICONS } = await import("./geopen.js");
    return Object.values(TOOLBARS).flat().flatMap((g) => g.tools).filter((n) => !LANGS.en.dict[n]?.includes("|") || !ICONS.includes(n));
  });
  eq(bad, []);
  // Tools of the kernel that no toolbar offers
  const lost = await t.p.evaluate(async () => {
    const { TOOLBARS, toolNames } = await import("./geopen.js");
    const all = new Set(Object.values(TOOLBARS).flat().flatMap((g) => g.tools));
    return toolNames().filter((n) => !all.has(n));
  });
  eq(lost, []);
});

test("a toolbar of its own", async (t) => {
  await t.g((g) => g.setAttribute("toolbar", "move | point | segment line bogus | circle"));
  eq(await t.el("[data-group]").count(), 4);
  await t.el("[data-tool=segment]").click();
  eq(await t.el(".pop button").count(), 2);
  await t.g((g) => (g.setAttribute("toolbar", "off")));
  ok(!(await t.el(".top").isVisible()), "hidden");
  await t.g((g) => (g.setAttribute("toolbar", "on")));
  ok((await t.el("[data-group]").count()) > 8, "all of it");
});
