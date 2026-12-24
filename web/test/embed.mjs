import { readFileSync } from "node:fs";
import { eq, near, ok, test } from "./lib.mjs";

const doc = (body, head = "") => `<!doctype html><meta name="viewport" content="width=device-width">${head}<script type="module" src="geopen.js"></script>${body}`;
const TRI = "A = (0,0)\nB = (4,0)\nC = (1,3)\nPolygon(A,B,C)";

test("strict content policy with trusted types", async (t) => {
  await t.run(TRI);
  await t.el("[data-key=menu]").click();
  await t.p.keyboard.press("Escape");
  await t.g((g) => (g.select(["A"]), g.shadowRoot.querySelector("[data-key=style]").click()));
  eq(await t.el(".card .head").isVisible(), true);
  ok((await t.p.evaluate(async () => (await document.querySelector("geo-pen").png()).size)) > 1000, "png");
}, {
  html: doc('<geo-pen lang="en"></geo-pen>'),
  headers: (p) => (p === "/test.html" ? { "content-security-policy": "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'; require-trusted-types-for 'script'; trusted-types 'none'" } : {}),
});

test("one file, without another request", async (t) => {
  eq(await t.run(TRI), ["A", "B", "C", "poly1"]);
  eq(await t.p.evaluate(() => performance.getEntriesByType("resource").map((r) => r.name).filter((n) => n.endsWith(".wasm"))), []);
}, { html: doc('<geo-pen lang="en"></geo-pen>').replace("geopen.js", "geopen.inline.js") });

test("content as JSON, as text and as attributes", async (t) => {
  const r = await t.p.evaluate(async () => {
    const all = [...document.querySelectorAll("geo-pen")];
    await Promise.all(all.map((g) => g.ready));
    return all.map((g) => [g.layout, g.objects.map((o) => o.name).join(""), g.settings.axes, g.settings.grid3]);
  });
  eq(r, [["2d", "AB", true, true], ["3d", "ABCDk", true, true], ["split", "", false, false], ["2d", "Q", true, true]]);
}, {
  html: doc(`<geo-pen lang="en"><script type="application/json">{"app":"geopen","version":1,"objects":[{"name":"A","def":"(1, 2)"},{"name":"B","def":"(3, 4)"}]}</script></geo-pen>
<geo-pen lang="en">A = (0,0,0); B = (1,0,0); C = (0,1,0); D = (0,0,1)
k = Sphere(A,B)</geo-pen>
<geo-pen lang="en" view="split" axes="off" grid="off"></geo-pen>
<geo-pen lang="en" src="data:text/plain,Q%20%3D%20(1%2C1)"></geo-pen>`),
});

test("many figures on a page share one kernel", async (t) => {
  await t.p.evaluate(async () => {
    for (let i = 0; i < 40; i++) {
      const g = document.createElement("geo-pen");
      g.setAttribute("lang", "en");
      g.setAttribute("readonly", "");
      g.textContent = `A = (${i},0)\nCircle(A, 1)`;
      document.body.append(g);
    }
    await Promise.all([...document.querySelectorAll("geo-pen")].map((g) => g.ready));
  });
  eq(await t.p.evaluate(() => [...document.querySelectorAll("geo-pen")].slice(1).every((g, i) => g.value("A")[0] === i)), true);
  eq(await t.p.evaluate(() => performance.getEntriesByType("resource").filter((r) => r.name.endsWith(".wasm")).length), 1);
});

test("hidden first, shown later; moved in the page; scaled", async (t) => {
  await t.p.evaluate(() => (document.querySelector("#box").style.display = ""));
  await t.settle();
  await t.tool("point");
  await t.click(1, 1);
  eq(await t.value("A"), [1, 1, 0]);
  await t.p.evaluate(() => {
    const g = document.querySelector("geo-pen");
    document.querySelector("#other").append(g);
  });
  await t.settle();
  await t.tool("point");
  const r = await t.el("canvas").first().boundingBox();
  await t.p.mouse.click(r.x + r.width / 4, r.y + r.height / 2);
  const s = JSON.parse(await t.g((g) => g.save())).view2;
  const v = await t.value("B");
  const w = await t.g((g) => g.shadowRoot.querySelector("canvas").clientWidth);
  near(v[0], s[0] - w / 4 / s[2], 0.13, "position in a scaled page");
}, {
  html: doc(`<div id="box" style="display:none;height:260px"><geo-pen lang="en" style="height:100%"></geo-pen></div><div id="other" style="height:600px;width:900px;transform:scale(.7);transform-origin:0 0"></div>`),
});

test("rough page styles do not reach inside", async (t) => {
  const b = await t.el("[data-group=point]").boundingBox();
  eq([b.width, b.height], [40, 40]);
  eq(await t.el(".cmd input").evaluate((e) => getComputedStyle(e).textTransform), "none");
  await t.run(TRI);
  await t.click(4, 0);
  await t.p.keyboard.press("Delete");
  eq(await t.names(), ["A", "C"]);
}, {
  html: doc('<div dir="rtl"><geo-pen lang="en"></geo-pen></div>', "<style>* { box-sizing: content-box !important; margin: 7px; } button, input, canvas { width: 300px !important; padding: 20px; border: 5px solid red; text-transform: uppercase; } div { text-transform: uppercase; letter-spacing: 5px; line-height: 3; font-size: 30px } geo-pen { height: 600px }</style>"),
});

test("a crash of the kernel does not lose the drawing", async (t) => {
  await t.run(TRI);
  // Another figure goes through the same restart.
  await t.p.evaluate(async () => {
    const o = document.createElement("geo-pen");
    o.id = "two";
    o.textContent = "Z = (7,7)";
    document.body.append(o);
    await o.ready;
  });
  const key = await t.p.evaluate(() => {
    const real = WebAssembly.RuntimeError;
    const g = document.querySelector("geo-pen");
    try {
      window.__geopenTrap(() => {
        throw new real("unreachable");
      });
      g.run("D = (9,9)");
    } catch (e) {
      return e.key;
    }
  });
  eq(key, "crash");
  eq(await t.names(), ["A", "B", "C", "poly1"]);
  eq(await t.p.evaluate(() => document.querySelector("#two").value("Z")), [7, 7, 0]);
  eq(await t.run("D = (9,9)"), ["D"]);
  await t.drag([4, 0], [5, 0]);
  eq(await t.value("B"), [5, 0, 0]);
}, {
  errors: true,
  html: doc('<geo-pen lang="en" style="height:500px"></geo-pen>').replace('<script type="module" src="geopen.js"></script>', `<script>
    // Lets a test make one call into WebAssembly fail like a trap does.
    let trap;
    window.__geopenTrap = (f) => (trap = f);
    const Real = WebAssembly.Instance;
    const wrap = (i) => {
      const e = {};
      for (const k in i.exports) {
        const x = i.exports[k];
        e[k] = typeof x === "function" && k === "figure_command" ? (...a) => { if (trap) { const t = trap; trap = undefined; t(); } return x(...a); } : x;
      }
      return Object.create(Real.prototype, { exports: { value: e } });
    };
    const inst = WebAssembly.instantiate;
    WebAssembly.instantiate = async (m, i) => { const r = await inst(m, i); return r.instance ? { module: r.module, instance: wrap(r.instance) } : wrap(r); };
    WebAssembly.Instance = function (m, i) { return wrap(new Real(m, i)); };
    WebAssembly.Instance.prototype = Real.prototype;
  </script><script type="module" src="geopen.js"></script>`),
});

test("frame with messages", async (t) => {
  const r = await t.p.evaluate(async () => {
    const f = document.querySelector("iframe");
    const wait = (ok) => new Promise((done) => addEventListener("message", function on(e) {
      if (ok(e.data)) removeEventListener("message", on), done(e.data);
    }));
    const call = (geopen, ...args) => {
      const id = Math.random();
      const p = wait((m) => m.geopen === "result" && m.id === id);
      f.contentWindow.postMessage({ geopen, args, id }, "*");
      return p;
    };
    const a = await call("run", "A = (2, 3)\nr = 4");
    const b = await call("value", "A");
    const c = await call("run", "Circle(A, nothing)");
    const d = await call("set", "r", 7);
    const e = await call("value", "r");
    return [a.value, b.value, c.key, d.value, e.value];
  });
  eq(r, [["A", "r"], [2, 3, 0], "unknown", true, 7]);
}, { html: `<!doctype html><iframe sandbox="allow-scripts" src="embed.html?lang=en&view=2d" style="width:800px;height:500px"></iframe>` });

test("a frame address with a stray percent sign", async (t) => {
  await t.p.frameLocator("iframe").locator("geo-pen canvas").first().waitFor();
  const f = t.p.frames()[1];
  eq(await f.evaluate(async () => { const g = document.querySelector("geo-pen"); await g.ready; return g.objects.map((o) => o.value); }), ["50%"]);
}, { html: `<!doctype html><iframe src='embed.html#"50%"' style="width:600px;height:400px"></iframe>` });

test("removing and adding again keeps the drawing", async (t) => {
  await t.run(TRI);
  const canvas = `document.querySelector("geo-pen").shadowRoot.querySelector("canvas")`;
  const wide = await t.p.evaluate(`${canvas}.width`);
  eq(await t.p.evaluate(() => {
    const g = document.querySelector("geo-pen");
    g.remove();
    const left = g.shadowRoot.querySelector("canvas").width; // memory that Safari would not free soon
    document.body.append(g);
    return left;
  }), 0);
  await t.settle();
  eq(await t.p.evaluate(`${canvas}.width`), wide);
  eq((await t.names()).length, 4);
  await t.drag([4, 0], [3, 1]);
  eq(await t.value("B"), [3, 1, 0]);
});

test("events and errors", async (t) => {
  const r = await t.g(async (g) => {
    let n = 0;
    g.addEventListener("change", () => n++);
    g.run("A = (1,1)");
    const first = n;
    g.set("A", [2, 2]);
    let e;
    try { g.run("B = (3,3)\nCircle(A, )"); } catch (x) { e = [x.name, x.key, x.message]; }
    return [first, n > first, e, g.objects.length, g.set("nope", 3), g.value("nope") ?? null];
  });
  eq(r, [1, true, ["GeoPenError", "syntax", "This cannot be read: )"], 2, false, null]);
});

test("a broken address shows a message", async (t) => {
  // `ready` fails, the page goes on.
  eq(await t.p.evaluate(async () => {
    const g = document.createElement("geo-pen");
    g.setAttribute("src", "missing.json");
    document.body.append(g);
    const r = await g.ready.then(() => "ok", (e) => e.message);
    return [r, g.shadowRoot.querySelector(".fail")?.getAttribute("role")];
  }), ["missing.json: HTTP 404", "alert"]);
}, { errors: true });

const TWO = "A = (-4, -2)\nB = (4, 2)\nq = Cube(A, B)";
/** Are A and B inside the window of the view? */
const framed = (t, sel) => t.p.evaluate((sel) => {
  const g = document.querySelector(sel);
  return ["2d", "3d"].map((v) => {
    const [, w, h] = g.svg(v).match(/width="([\d.]+)" height="([\d.]+)"/).map(Number);
    const at = [...g.svg(v).matchAll(/d="M(-?[\d.]+) (-?[\d.]+)A5.5 /g)].map((m) => [m[1] - 5.5, +m[2]]);
    return at.length > 1 && at.every(([x, y]) => x > 0 && y > 0 && x < w && y < h);
  });
}, sel);

test("a figure in a hidden tab fits when the tab opens", async (t) => {
  await t.p.evaluate(() => (document.querySelector("div").hidden = false));
  await t.settle();
  eq(await framed(t, "geo-pen"), [true, true]);
}, { html: `<!doctype html><script type="module" src="geopen.js"></script><div hidden><geo-pen view="split" style="width:500px;height:260px">${TWO}</geo-pen></div>` });

test("a drawing from a wide screen fits on a narrow one", async (t) => {
  await t.run(TWO);
  await t.p.evaluate(async () => {
    const g = document.querySelector("geo-pen");
    g.fit();
    const small = document.createElement("geo-pen");
    small.id = "small";
    small.style = "width:300px;height:260px";
    document.body.append(small);
    await small.ready;
    small.load(g.save());
  });
  await t.settle();
  eq(await framed(t, "#small"), [true, true]);
});

test("figures below the window are there when the page is printed", async (t) => {
  const ink = () => t.p.evaluate(() => {
    const c = document.querySelector("geo-pen").shadowRoot.querySelector("canvas");
    const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
    let n = 0;
    for (let i = 0; i < d.length; i += 4) n += d[i + 3] > 0 && d[i] + d[i + 1] + d[i + 2] < 600 ? 1 : 0;
    return n;
  });
  eq(await ink(), 0);
  await t.p.evaluate(() => dispatchEvent(new Event("beforeprint")));
  const now = await ink();
  if (now <= 100) {
    // What a browser that cannot be tried by hand did
    const out = [now];
    const about = () => t.p.evaluate(() => {
      const g = document.querySelector("geo-pen"), c = g.shadowRoot.querySelector("canvas");
      const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
      let filled = 0;
      for (let i = 3; i < d.length; i += 4) filled += d[i] > 0 ? 1 : 0;
      return [c.width, c.height, c.clientWidth, c.clientHeight, filled, g.svg("2d").length].join();
    });
    out.push(await about());
    await t.p.waitForTimeout(500);
    out.push(await ink());
    await t.p.evaluate(() => {
      const x = document.querySelector("geo-pen").shadowRoot.querySelector("canvas").getContext("2d");
      x.fillStyle = "#000";
      x.fillRect(0, 0, 30, 10);
    });
    out.push("own", await ink());
    await t.p.evaluate(() => { document.querySelector("geo-pen").set("A", [-3, -2]); dispatchEvent(new Event("beforeprint")); });
    out.push("again", await ink());
    await t.p.evaluate(() => document.querySelector("geo-pen").scrollIntoView());
    await t.p.waitForTimeout(500);
    out.push("seen", await ink(), await about());
    ok(false, "drawn: " + out.join(" | "));
  }
}, { html: `<!doctype html><script type="module" src="geopen.js"></script><div style="height:4000px"></div><geo-pen view="2d" style="width:500px;height:260px">${TWO}</geo-pen>` });

test("a figure that was made wider right before printing is printed wide", async (t) => {
  const at = (w) => t.p.evaluate((w) => {
    const g = document.querySelector("geo-pen"), c = g.shadowRoot.querySelector("canvas");
    if (w) g.style.width = w + "px";
    dispatchEvent(new Event("beforeprint"));
    const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
    let right = 0;
    for (let y = 0; y < c.height; y++) right += d[(y * c.width + c.width - 20) * 4 + 3] > 0 ? 1 : 0;
    return [Math.round(c.width / devicePixelRatio), right > 0];
  }, w);
  eq(await at(), [300, true]);
  eq(await at(620), [620, true]);
}, { html: `<!doctype html><script type="module" src="geopen.js"></script><div style="height:4000px"></div><geo-pen view="2d" readonly controls="off" style="width:300px;height:260px;border:0">${TWO}</geo-pen>` });

test("gallery", async (t) => {
  await t.p.waitForFunction(() => {
    const all = [...document.querySelectorAll("article geo-pen")];
    return all.length > 9 && all.every((g) => g.objects.length > 3);
  });
  eq(await t.p.evaluate(() => [...document.querySelectorAll("article geo-pen")].flatMap((g) => g.objects.filter((o) => !o.defined).map((o) => o.name))), []);
  await t.p.locator("#lang").click();
  await t.p.waitForFunction(() => document.querySelector("h2").textContent.includes("Euler") && document.documentElement.lang === "vi");
  await t.p.locator("article button").nth(1).click();
  await t.p.waitForFunction(() => document.querySelector("dialog geo-pen")?.objects?.length > 10);
  // The own drawing is still there after a visit to another one.
  const own = async () => {
    await t.p.locator("dialog > div button").click();
    await t.p.locator("#own").click();
    await t.p.evaluate(() => document.querySelector("dialog geo-pen").ready);
  };
  await own();
  eq(await t.p.evaluate(() => { const g = document.querySelector("dialog geo-pen"); g.run("Q = (7, 1)"); return g.objects.length; }), 1);
  await own();
  await t.p.waitForFunction(() => document.querySelector("dialog geo-pen").value("Q")?.[0] === 7);
  // Escape first leaves the tool, not the dialog.
  await t.p.locator("dialog geo-pen canvas").first().focus();
  await t.p.evaluate(() => (document.querySelector("dialog geo-pen").tool = "segment"));
  await t.p.keyboard.press("Escape");
  eq(await t.p.evaluate(() => [document.querySelector("dialog").open, document.querySelector("dialog geo-pen").tool]), [true, "move"]);
}, { path: "gallery.html?lang=en" });

test("the examples of the README work", async (t) => {
  const page = readFileSync(new URL("../../README.md", import.meta.url), "utf8");
  const code = (lang) => [...page.matchAll(new RegExp("```" + lang + "\\n([\\s\\S]*?)```", "g"))].map((m) => m[1]);
  const [figures, frame] = code("html");
  await t.p.setContent(figures.replace("geopen.js", t.server.base + "geopen.js") + frame.replace("embed.html", t.server.base + "embed.html"));
  await t.p.waitForFunction(() => document.querySelectorAll("geo-pen")[1]?.objects?.length === 5);
  await t.p.frameLocator("iframe").locator("geo-pen canvas").nth(1).waitFor();
  const r = await t.p.evaluate(`(async () => { ${code("js")[0]}; return [g.objects.length, picture.type, g.value("A"), localStorage.getItem("figure") === g.save()]; })()`);
  eq(r, [3, "image/png", [0, 0, 0], true]);
});
