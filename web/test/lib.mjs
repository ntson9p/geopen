// Small test runner on top of the browser that Playwright provides.
import { createRequire } from "node:module";
import { serve } from "../serve.mjs";

const { chromium, firefox, webkit } = createRequire(import.meta.url)("@playwright/test");
export const engine = process.env.BROWSER ?? "chromium";
const launch = () => ({ chromium, firefox, webkit })[engine].launch();

const tests = [];
export const test = (name, f, opt = {}) => tests.push({ name, f, opt });

export function eq(a, b, what = "") {
  const [x, y] = [JSON.stringify(a), JSON.stringify(b)];
  if (x !== y) throw new Error(`${what} expected ${y}, got ${x}`);
}
export function near(a, b, eps = 1e-6, what = "") {
  const [x, y] = [[a].flat(), [b].flat()];
  if (x.length !== y.length || x.some((v, i) => !(Math.abs(v - y[i]) <= eps))) throw new Error(`${what} expected ${y}, got ${x}`);
}
export const ok = (v, what) => {
  if (!v) throw new Error(what ?? "failed");
};

/** Playwright's Firefox returns before the page has seen the input, so wait until it has. */
async function patient(p) {
  await p.addInitScript(() => {
    window.seen = { mouseup: 0, keyup: 0, wheel: 0 };
    for (const k in seen) addEventListener(k, () => seen[k]++, { capture: true, passive: true });
  });
  const slow = (o, names, kind, times = () => 1) => {
    for (const n of names) {
      const f = o[n].bind(o);
      o[n] = async (...a) => {
        const before = await p.evaluate((k) => seen[k], kind);
        const r = await f(...a);
        await p.waitForFunction(([k, n]) => seen[k] >= n, [kind, before + times(a)], { timeout: 1500 }).catch(() => {});
        await p.evaluate(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok))));
        return r;
      };
    }
    return o;
  };
  slow(p.mouse, ["up", "click"], "mouseup");
  slow(p.mouse, ["wheel"], "wheel");
  slow(p.keyboard, ["press"], "keyup", ([k]) => k.split("+").length);
  slow(p.keyboard, ["type"], "keyup", ([s]) => s.length);
  // Locators make new locators.
  const wrap = (l) => {
    slow(l, ["click"], "mouseup");
    slow(l, ["dblclick"], "mouseup", () => 2);
    slow(l, ["press"], "keyup", ([k]) => k.split("+").length);
    for (const n of ["locator", "filter", "nth", "first", "last"]) {
      const f = l[n].bind(l);
      l[n] = (...a) => wrap(f(...a));
    }
    return l;
  };
  const f = p.locator.bind(p);
  p.locator = (...a) => wrap(f(...a));
}

/** One figure on a page of its own, driven like a person would. */
export class Page {
  static async open(browser, server, { path = "test.html", html, context = {}, headers } = {}) {
    const { permissions, ...rest } = context;
    const c = await browser.newContext({ viewport: { width: 1100, height: 700 }, ...rest, ...(engine === "chromium" && permissions && { permissions }) });
    const p = await c.newPage();
    if (engine === "firefox" || process.env.PATIENT) await patient(p);
    if (process.env.MAIN_MEMORY) {
      await p.addInitScript(() => {
        const get = HTMLCanvasElement.prototype.getContext;
        HTMLCanvasElement.prototype.getContext = function (kind, opt) {
          return get.call(this, kind, { ...opt, willReadFrequently: true });
        };
      });
    }
    const t = new Page();
    Object.assign(t, { c, p, server, errors: [] });
    p.on("console", (m) => m.type() === "error" && !m.text().includes("favicon") && t.errors.push(m.text()));
    p.on("pageerror", (e) => t.errors.push(e.stack ?? String(e)));
    server.pages = { "/test.html": html ?? `<!doctype html><meta name="viewport" content="width=device-width"><style>body{margin:0}geo-pen{height:100vh}</style><script type="module" src="geopen.js"></script><geo-pen lang="en"></geo-pen>` };
    server.extra = headers ?? (() => ({}));
    await p.goto(server.base + path);
    await p.waitForFunction(() => window.customElements?.get("geo-pen") || document.querySelector("iframe"));
    if (await p.$("geo-pen")) await p.evaluate(() => document.querySelector("geo-pen").ready);
    return t;
  }
  /** Runs `f(figure, arg)` in the page. */
  g(f, arg) {
    return this.p.evaluate(`(${f})(document.querySelector("geo-pen"), ${JSON.stringify(arg) ?? "undefined"})`);
  }
  run(text) {
    return this.g((g, t) => g.run(t), text);
  }
  value(n) {
    return this.g((g, n) => g.value(n), n);
  }
  names() {
    return this.g((g) => g.objects.map((o) => o.name));
  }
  defs() {
    return this.g((g) => Object.fromEntries(g.objects.map((o) => [o.name, o.def])));
  }
  el(sel, opt) {
    const l = this.p.locator(`geo-pen >> css=${sel}`);
    return opt ? l.filter(opt) : l;
  }
  /** Position on the page of a point of the drawing. */
  async at(x, y, z = 0, view = 0) {
    return this.g((g, [x, y, z, view]) => {
      const c = g.shadowRoot.querySelectorAll("canvas")[view];
      const r = c.getBoundingClientRect();
      // The saved file tells where the view is.
      const s = JSON.parse(g.save());
      if (!view) return [r.left + r.width / 2 + (x - s.view2[0]) * s.view2[2], r.top + r.height / 2 - (y - s.view2[1]) * s.view2[2]];
      const [yaw, pitch, tx, ty, tz, k] = s.view3;
      const [dx, dy, dz] = [x - tx, y - ty, z - tz];
      const [cy, sy, cp, sp] = [Math.cos(yaw), Math.sin(yaw), Math.cos(pitch), Math.sin(pitch)];
      const u = -sy * dx + cy * dy;
      const v = -sp * cy * dx - sp * sy * dy + cp * dz;
      return [r.left + r.width / 2 + u * k, r.top + r.height / 2 - v * k];
    }, [x, y, z, view]);
  }
  async click(x, y, z, view, opt) {
    const [a, b] = await this.at(x, y, z, view);
    await this.p.mouse.click(a, b, opt);
  }
  async drag(from, to, opt = {}) {
    const a = await this.at(...from);
    const b = await this.at(...to);
    await this.p.mouse.move(...a);
    await this.p.mouse.down(opt);
    for (let i = 1; i <= 6; i++) await this.p.mouse.move(a[0] + ((b[0] - a[0]) * i) / 6, a[1] + ((b[1] - a[1]) * i) / 6);
    await this.p.mouse.up(opt);
  }
  async tool(name) {
    await this.g((g, n) => (g.tool = n), name);
  }
  /** Waits until the drawing on screen is up to date. */
  settle() {
    return this.p.evaluate(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok()))));
  }
}

export async function main(only) {
  const list = tests.filter((t) => (!only || t.name.includes(only)) && (!t.opt.engine || t.opt.engine === engine));
  // Firefox mixes up the mouse of pages that are open at the same time in one browser.
  const alone = engine === "firefox";
  const shared = alone ? undefined : await launch();
  let failed = 0;
  let next = 0;
  const started = Date.now();
  const worker = async () => {
    const http = await serve(0, (path) => server.extra?.(path) ?? {}, undefined, (path) => server.pages?.[path]);
    const browser = shared ?? (await launch());
    const server = { http, base: `http://localhost:${http.address().port}/` };
    while (next < list.length) {
      const t = list[next++];
      let page;
      try {
        page = await Page.open(browser, server, t.opt);
        await t.f(page);
        if (page.errors.length && !t.opt.errors) throw new Error("console: " + page.errors.join("\n"));
        console.log("ok  ", t.name);
      } catch (e) {
        failed++;
        const why = String(e.stack ?? e).split("\n").slice(0, 6);
        console.log("FAIL", t.name, "\n    ", why.join("\n     "));
        if (process.env.GITHUB_ACTIONS) console.log(`::error title=${t.name} (${engine})::${why.join("%0A")}`);
      }
      await page?.c.close();
    }
    http.close();
    if (alone) await browser.close();
  };
  await Promise.all(Array.from({ length: 4 }, worker));
  await shared?.close();
  console.log(`${list.length - failed} of ${list.length} passed in ${((Date.now() - started) / 1000).toFixed(1)} s (${engine})`);
  process.exit(failed ? 1 : 0);
}
