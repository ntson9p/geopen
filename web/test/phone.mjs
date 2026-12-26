// The figure on a phone: node test/phone.mjs ios | android | chromium [name]
//
// "ios" drives Safari in the simulator of Xcode, "android" Chrome in an emulator or on a phone that adb knows. Both come with
// the browser of the system, real touches and the keyboard of the screen, which the emulation of phones in the browsers on a
// computer has not. "chromium" is that emulation, for trying these tests without any phone.
import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import { serve } from "../serve.mjs";
import { Page, eq, near, ok } from "./lib.mjs";

const [kind = "chromium", only] = process.argv.slice(2);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const { chromium, devices, _android } = createRequire(import.meta.url)("playwright");
const html = `<!doctype html><html lang="en"><title>Phone</title><meta name="viewport" content="width=device-width, initial-scale=1">
<style>body{margin:0}geo-pen{height:100vh;height:100dvh}</style><script>window.bad=[];addEventListener("error",e=>bad.push(e.message));addEventListener("unhandledrejection",e=>bad.push(String(e.reason)))</script>
<script>const last={};
// The driver of Safari lifts a finger at (0, 0), and not where it was.
for(const k of ["pointerdown","pointermove","pointerup"])addEventListener(k,e=>{const l=last[e.pointerId];
  if(k!=="pointerup")last[e.pointerId]=[e.clientX,e.clientY];else if(l&&!e.clientX&&!e.clientY){const r=e.composedPath()[0].getBoundingClientRect();
  for(const [n,v] of Object.entries({clientX:l[0],clientY:l[1],x:l[0],y:l[1],offsetX:l[0]-r.left,offsetY:l[1]-r.top}))Object.defineProperty(e,n,{value:v})}},true)
window.seen=[];for(const k of ["pointerdown","pointermove","pointerup","pointercancel","click","keydown","input"])addEventListener(k,e=>seen.push([k,Math.round(performance.now()),Math.round(e.clientX??0),Math.round(e.clientY??0),e.key??e.data??e.pointerId??"",Math.round(e.timeStamp)]),true)</script>
<script type="module" src="geopen.js"></script><geo-pen lang="en"></geo-pen>`;
const shots = join(import.meta.dirname, "../phone");
mkdirSync(shots, { recursive: true });
const code = (f, arg) => (typeof f === "string" ? f : `(${f})(${JSON.stringify(arg) ?? ""})`);

/** Nothing here may wait for ever: a run that hangs says nothing about why. */
const within = (ms, what, p) => Promise.race([p, wait(ms).then(() => { throw new Error(`${what} took longer than ${ms / 1000} s`); })]);

/** Safari in the simulator, by the WebDriver protocol. A finger is a list of places, one every 40 ms. */
async function ios() {
  const port = 4723;
  const driver = spawn("safaridriver", ["-p", String(port)], { stdio: "inherit" });
  process.on("exit", () => driver.kill());
  const ask = async (method, path, body) => {
    const r = await within(180_000, path, fetch(`http://localhost:${port}${path}`, { method, headers: { "content-type": "application/json" }, body: body && JSON.stringify(body) }));
    const { value } = await r.json();
    if (!r.ok) throw new Error(`${path}: ${value?.error} ${value?.message}`);
    return value;
  };
  for (let i = 0; ; i++) {
    try {
      await ask("GET", "/status");
      break;
    } catch (e) {
      if (i > 60) throw e;
      await wait(500);
    }
  }
  const caps = { platformName: "iOS", browserName: "Safari", "safari:useSimulator": true, ...(process.env.DEVICE && { "safari:deviceUDID": process.env.DEVICE }) };
  // The first start of a simulator can take minutes.
  let s;
  for (let i = 0; !s; i++) {
    try {
      s = await ask("POST", "/session", { capabilities: { alwaysMatch: caps } });
    } catch (e) {
      if (i > 4) throw e;
      console.log(String(e));
      await wait(10_000);
    }
  }
  console.log(JSON.stringify(s.capabilities));
  const at = `/session/${s.sessionId}`;
  await ask("POST", `${at}/timeouts`, { script: 60_000, pageLoad: 60_000 });
  const evaluate = async (f, arg) => {
    const script = `const done = arguments[arguments.length - 1]; (async () => ${code(f, arg)})().then((v) => done({ v }), (e) => done({ e: String(e?.stack ?? e) }))`;
    const r = await ask("POST", `${at}/execute/async`, { script, args: [] });
    if (r?.e) throw new Error(r.e);
    return r?.v ?? undefined;
  };
  return {
    evaluate,
    go: (url) => ask("POST", `${at}/url`, { url }),
    async touch(...fingers) {
      await ask("POST", `${at}/actions`, {
        actions: fingers.map((f, i) => ({
          type: "pointer",
          id: `finger${i}`,
          parameters: { pointerType: "touch" },
          actions: [
            { type: "pointerMove", duration: 0, origin: "viewport", x: Math.round(f[0][0]), y: Math.round(f[0][1]) },
            { type: "pointerDown", button: 0 },
            { type: "pause", duration: 40 },
            ...f.slice(1).map(([x, y, duration = 40]) => ({ type: "pointerMove", duration, origin: "viewport", x: Math.round(x), y: Math.round(y) })),
            { type: "pointerUp", button: 0 },
            { type: "pause", duration: 40 },
          ],
        })),
      });
      // Safari lifts the fingers only when the next command comes. This one does nothing else.
      await ask("DELETE", `${at}/actions`);
    },
    async type(find, text) {
      const e = await ask("POST", `${at}/execute/sync`, { script: `return ${code(find)}`, args: [] });
      const keys = (text) => ask("POST", `${at}/element/${Object.values(e)[0]}/value`, { text });
      for (const [i, line] of text.split("\n").entries()) {
        if (i) await keys("\ue007");
        if (!line) continue;
        const before = await evaluate(`${code(find)}.value`);
        await keys(line);
        await wait(300);
        // In the simulator, letters arrive as keys but not as text. Then the page puts in the text by itself.
        const how = await evaluate(`(([before, s]) => {
          const el = ${code(find)};
          if (el.value !== before) return "keys";
          if (document.execCommand("insertText", false, s) && el.value !== before) return "command";
          el.setRangeText(s, el.selectionStart, el.selectionEnd, "end");
          el.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true, data: s, inputType: "insertText" }));
          return "page";
        })(${JSON.stringify([before, line])})`);
        if (how !== "keys") console.log(`      typed by the ${how}: ${line}`);
      }
    },
    shot: async (path) => writeFileSync(path, Buffer.from(await ask("GET", `${at}/screenshot`), "base64")),
    end: () => ask("DELETE", at),
  };
}

/** Chrome in the emulator, or the emulation in Chromium, by the protocol of its developer tools */
async function chrome(port) {
  let context, end;
  if (kind === "android") {
    const [d] = await within(60_000, "adb", _android.devices());
    ok(d, "adb knows no phone");
    // Only then does Chrome read the options it is started with, on systems that are not made for development.
    await d.shell("am set-debug-app --persistent com.android.chrome");
    console.log(d.model(), (await d.shell("getprop ro.build.version.release; dumpsys package com.android.chrome | grep versionName | head -1")).toString().trim());
    execFileSync("adb", ["reverse", `tcp:${port}`, `tcp:${port}`]);
    try {
      context = await within(120_000, "the start of Chrome", d.launchBrowser());
    } catch (e) {
      console.log((await d.shell("cat /data/local/tmp/chrome-command-line; cat /proc/net/unix | grep devtools; dumpsys activity activities | grep -i resumed")).toString());
      await d.screenshot({ path: join(shots, "start.png") });
      throw e;
    }
    end = () => context.close().then(() => d.close());
  } else {
    const b = await chromium.launch();
    context = await b.newContext(devices["Pixel 7"]);
    end = () => b.close();
  }
  const p = await context.newPage();
  const cdp = await context.newCDPSession(p);
  const send = (type, points) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: points.map(([x, y], id) => ({ x, y, id })) });
  return {
    evaluate: (f, arg) => p.evaluate(code(f, arg)),
    go: (url) => p.goto(url),
    async touch(...fingers) {
      await send("touchStart", fingers.map((f) => f[0]));
      for (let i = 1; i < Math.max(...fingers.map((f) => f.length)); i++) {
        await wait(fingers[0][i]?.[2] ?? 40);
        await send("touchMove", fingers.map((f) => f[Math.min(i, f.length - 1)]));
      }
      await send("touchEnd", []);
    },
    async type(find, text) {
      await p.evaluate(`${code(find)}.focus()`);
      for (const part of text.split("\n").entries()) {
        if (part[0]) await p.keyboard.press("Enter");
        await p.keyboard.type(part[1]);
      }
    },
    shot: (path) => p.screenshot({ path }),
    end,
  };
}

/** Waits up to 5 seconds for something in the page. A simulator passes on touches and letters later than it says. */
const until = async (f, arg) => {
  for (let i = 0; i < 50; i++) {
    if (await d.evaluate(f, arg)) return true;
    await wait(100);
  }
  return false;
};
/** Touches the page, and waits until the page has got all of it: also the click, if it was a short touch in one place. */
async function touch(...fingers) {
  const before = await d.evaluate(() => seen.length);
  await d.touch(...fingers);
  const short = fingers.every((f) => f.length === 1);
  await until(([from, n, short]) => {
    const s = seen.slice(from).map((e) => e[0]);
    return s.filter((k) => k === "pointerup" || k === "pointercancel").length >= n && (!short || s.includes("click"));
  }, [before, fingers.length, short]);
}
/** Two fingers at the same time. The driver of Safari takes them for one that jumps: then the page makes the events itself. */
async function pinch(t, a, b) {
  const [before, file] = [await d.evaluate(() => seen.length), await t.g((g) => g.save())];
  await touch(a, b);
  const ids = await d.evaluate((from) => new Set(seen.slice(from).filter((e) => e[0] === "pointermove").map((e) => e[4])).size, before);
  if (ids > 1) return;
  console.log("      only one finger arrived: events of the page instead");
  await t.g((g, f) => g.load(f), file);
  await t.settle();
  await t.g(async (g, fingers) => {
    const at = (type, [x, y], i) => {
      const all = { bubbles: true, composed: true, cancelable: true, pointerType: "touch", pointerId: 101 + i, isPrimary: !i, clientX: x, clientY: y, buttons: type === "pointerup" ? 0 : 1 };
      g.shadowRoot.elementFromPoint(x, y).dispatchEvent(new PointerEvent(type, all));
    };
    fingers.forEach((f, i) => at("pointerdown", f[0], i));
    for (let k = 1; k < fingers[0].length; k++) {
      await new Promise((r) => setTimeout(r, 30));
      fingers.forEach((f, i) => at("pointermove", f[k], i));
    }
    fingers.forEach((f, i) => at("pointerup", f.at(-1), i));
  }, [a, b]);
}

const tests = [];
const test = (name, f) => tests.push({ name, f });
/** The middle of something in the figure */
const middle = async (t, sel, text) => {
  const p = await t.g((g, [sel, text]) => {
    const e = [...g.shadowRoot.querySelectorAll(sel)].find((e) => !text || e.textContent.trim() === text);
    if (!e) return null;
    e.scrollIntoView({ block: "nearest", inline: "nearest" });
    const r = e.getBoundingClientRect();
    return [r.left + r.width / 2, r.top + r.height / 2];
  }, [sel, text]);
  ok(p, `${sel} ${text ?? ""} is not there`);
  return p;
};
const tap = async (t, sel, text) => {
  await touch([await middle(t, sel, text)]);
  await t.settle();
};
const swipe = (a, b, n = 8) => Array.from({ length: n + 1 }, (_, i) => [a[0] + ((b[0] - a[0]) * i) / n, a[1] + ((b[1] - a[1]) * i) / n]);
const view = async (t) => JSON.parse(await t.g((g) => g.save()));
/** Browsers zoom into fields with small letters, and pinch the whole page if nobody stops them. */
const unzoomed = async (t) => near(await t.p.evaluate(() => visualViewport.scale), 1, 0.001, "zoom of the page");

test("fits on the screen", async (t) => {
  const [w, inner, h, high] = await t.p.evaluate(() => {
    const r = document.querySelector("geo-pen").getBoundingClientRect();
    return [document.documentElement.scrollWidth, innerWidth, r.height, innerHeight];
  });
  console.log("     ", await t.p.evaluate(() => [navigator.userAgent, innerWidth, innerHeight, devicePixelRatio].join(" | ")));
  ok(w <= inner, `${w} is wider than ${inner}`);
  near(h, high, 2, "height");
});

test("tools and points by touching", async (t) => {
  await tap(t, "[data-group=point]");
  eq(await t.g((g) => g.tool), "point");
  for (const p of [[-2, -1], [2, -1], [0, 2]]) {
    await touch([await t.at(...p)]);
    await t.settle();
  }
  eq(await t.names(), ["A", "B", "C"]);
  near(await t.value("A"), [-2, -1, 0], 0.12);
  await t.tool("polygon");
  for (const p of [[-2, -1], [2, -1], [0, 2], [-2, -1]]) {
    await touch([await t.at(...p)]);
    await t.settle();
  }
  eq((await t.defs()).poly1, "Polygon(A, B, C)");
  await unzoomed(t);
});

test("a finger moves a point and the drawing", async (t) => {
  await t.run("A = (0,0)\nB = (2,1)\ns = Segment(A,B)");
  await touch(swipe(await t.at(2, 1), await t.at(-1, 2)));
  await t.settle();
  near(await t.value("B"), [-1, 2, 0], 0.15);
  const before = (await view(t)).view2;
  await touch(swipe(await t.at(1, -2), await t.at(2, -1)));
  await t.settle();
  const after = (await view(t)).view2;
  near([before[0] - after[0], before[1] - after[1]], [1, 1], 0.3, "shift");
  eq(await t.p.evaluate(() => [scrollX, scrollY]), [0, 0]);
});

test("two fingers zoom the drawing and not the page", async (t) => {
  const before = (await view(t)).view2[2];
  const [x, y] = await t.at(0, 0);
  await pinch(t, swipe([x - 30, y], [x - 90, y]), swipe([x + 30, y], [x + 90, y]));
  await t.settle();
  const k = (await view(t)).view2[2] / before;
  ok(k > 1.8 && k < 3.2, `zoom ${k}`);
  await unzoomed(t);
});

test("a long touch opens the menu", async (t) => {
  await t.run("A = (0,0)");
  const [x, y] = await t.at(0, 0);
  await touch([[x, y], [x, y, 900]]);
  await t.settle();
  ok((await t.g((g) => g.shadowRoot.querySelector(".pop .item")?.textContent ?? "")).includes("Point A"), "menu");
  eq(await t.p.evaluate(() => String(getSelection())), "", "selected text");
});

test("typing a function", async (t) => {
  await tap(t, ".cmd input, .cmd textarea");
  await until(() => document.querySelector("geo-pen").shadowRoot.activeElement);
  await t.d.type(`document.querySelector("geo-pen").shadowRoot.querySelector(".cmd input, .cmd textarea")`, "f(x) = x^2 - 2\nRoot(f)\n");
  await until(() => document.querySelector("geo-pen").objects.length > 2);
  eq(await t.g((g) => g.objects.map((o) => o.def)), ["x^2 - 2", "Root(f, 1)", "Root(f, 2)"]);
  await unzoomed(t);
  eq(await t.exact("A"), "(−√2, 0)");
});

test("the same answers as everywhere", async (t) => {
  const all = {
    "Solve(x^2 - 3x + 1 = 0)": "x = (3 − √5)/2 or x = (3 + √5)/2",
    "Integral(x^2 * e^x)": "(x² − 2x + 2)·e^x",
    "Integral(sin(x)^2, 0, pi)": "π/2",
    "Derivative(ln(x)/x)": "(1 − ln(x))/x²",
    "Factor(x^4 - 1)": "(x − 1)(x + 1)(x² + 1)",
    "Simplify((x^2 - 1)/(x - 1))": "x + 1, x ≠ 1",
  };
  const found = await t.g((g, list) => list.map((s) => {
    const n = g.run(s).at(-1);
    return g.exact(n) ?? g.shadowRoot.querySelector(".rows .row:last-child")?.textContent;
  }), Object.keys(all));
  Object.values(all).forEach((v, i) => ok(String(found[i]).includes(v), `${Object.keys(all)[i]}: expected ${v}, got ${found[i]}`));
  // Numbers of the machine to the last digit
  await t.run("g(x) = sin(x)^2/(1 + e^x) + ln(1 + x^2)");
  eq(await t.g((g) => [0.1, 1.7, -3.3, 12.25].map((x) => g.value("g", x))), [0.014684726048257334, 1.5103101597216564, 2.4996962717779, 5.017694121638135]);
  await t.run("A = (1.1, 2.3)\nB = (-0.7, 3.9)\nC = (4.1, -1.3)\nc = Circle(A, B, C)\nr = Radius(c)");
  eq(await t.value("r"), 23.769664254581095);
});

test("graphs, areas and solids are drawn", async (t) => {
  await t.run("f(x) = sin(3x)*2\nk = Integral(f, 0, 1)\nq = Cube((0,0,0), (2,0,0))");
  await t.settle();
  const coloured = (i) => t.g((g, i) => {
    const c = g.shadowRoot.querySelectorAll("canvas")[i];
    const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
    let n = 0;
    for (let i = 0; i < d.length; i += 4) if (d[i + 3] && Math.max(d[i], d[i + 1], d[i + 2]) - Math.min(d[i], d[i + 1], d[i + 2]) > 60) n++;
    return n;
  }, i);
  const flat = await coloured(0);
  await t.g((g) => (g.layout = "3d"));
  await t.settle();
  const solid = await coloured(1);
  ok(flat > 300 && solid > 300, `coloured points: ${flat}, ${solid}`);
});

test("a finger turns the solid", async (t) => {
  await t.run("q = Cube((0,0,0), (2,0,0))");
  await t.g((g) => (g.layout = "3d"));
  await t.settle();
  const before = (await view(t)).view3;
  const [x, y] = await t.p.evaluate(() => {
    const r = document.querySelector("geo-pen").shadowRoot.querySelectorAll("canvas")[1].getBoundingClientRect();
    return [r.left + 30, r.top + r.height * 0.8];
  });
  await touch(swipe([x, y], [x + 120, y - 40]));
  await t.settle();
  const after = (await view(t)).view3;
  ok(Math.abs(after[0] - before[0]) > 0.2 && Math.abs(after[1] - before[1]) > 0.05, `${before} ${after}`);
});

test("pictures and files", async (t) => {
  await t.run("A = (0,0)\nB = (3,1)\nc = Circle(A, B)");
  const [type, size, sign] = await t.g(async (g) => {
    const b = await g.png({ scale: 3 });
    return [b.type, b.size, [...new Uint8Array(await b.slice(0, 4).arrayBuffer())]];
  });
  eq([type, sign], ["image/png", [137, 80, 78, 71]]);
  ok(size > 3000, `${size} bytes`);
  ok((await t.g((g) => g.svg())).includes("<svg"), "SVG");
  ok((await t.g((g) => g.tikz())).includes("\\begin{tikzpicture}"), "TikZ");
  const file = await t.g((g) => g.save());
  await t.g((g) => g.clear());
  await t.g((g, f) => g.load(f), file);
  eq(await t.names(), ["A", "B", "c"]);
});

test("a slider moves without stopping", async (t) => {
  await t.run("a = 1\nf(x) = a x^3 - 3x\nExtremum(f)\nk = Integral(f, 0, 1)");
  const ms = await t.g(async (g) => {
    const all = [];
    for (let i = 0; i < 60; i++) {
      const s = performance.now();
      g.set("a", 1 + i / 60);
      await new Promise((r) => requestAnimationFrame(r));
      all.push(performance.now() - s);
    }
    return all.sort((a, b) => a - b);
  });
  console.log("     ", `half of the pictures within ${ms[30].toFixed(0)} ms, all within ${ms[59].toFixed(0)} ms`);
});

const server = await serve(0, undefined, undefined, (path) => (path === "/phone.html" ? html : undefined));
const { port } = server.address();
const d = kind === "ios" ? await ios() : await chrome(port);
let failed = 0;
const list = tests.filter((t) => !only || t.name.includes(only));
for (const [i, { name, f }] of list.entries()) {
  const t = Object.assign(new Page(), { d, p: d, errors: [] });
  t.exact = (n) => t.g((g, n) => g.exact(n), n);
  try {
    await d.go(`http://localhost:${port}/phone.html?${i}`);
    await d.evaluate(() => customElements.whenDefined("geo-pen").then(() => document.querySelector("geo-pen").ready).then(() => 1));
    await within(120_000, "the test", f(t));
    eq(await d.evaluate(() => window.bad), []);
    console.log("ok  ", name);
  } catch (e) {
    failed++;
    const why = String(e.stack ?? e).split("\n").slice(0, 6);
    console.log("FAIL", name, "\n    ", why.join("\n     "));
    console.log("     ", JSON.stringify(await d.evaluate(() => seen.slice(-40)).catch(String)));
    if (process.env.GITHUB_ACTIONS) console.log(`::error title=${name} (${kind})::${why.join("%0A")}`);
  }
  await d.shot(join(shots, `${String(i).padStart(2, "0")} ${name}.png`)).catch((e) => console.log(String(e)));
}
await within(20_000, "the end", d.end()).catch((e) => console.log(String(e)));
server.close();
console.log(`${list.length - failed} of ${list.length} passed (${kind})`);
process.exit(failed ? 1 : 0);
