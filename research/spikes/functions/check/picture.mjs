// node check/picture.mjs out.json picture.png: usual sampling above, proven graphs below
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
const { chromium } = createRequire("/opt/node22/lib/node_modules/")("playwright");
const all = readFileSync(process.argv[2], "utf8").trim().slice(1, -1).split("\n,").map((l) => JSON.parse(l));
const names = [...new Set(all.map((c) => c.f))];
const title = { "sin(x)/cos(x)": "tan x", "1/(1+100000000*(x-0.3137)^2)": "1 / (1 + 10⁸ (x − 0.3137)²)", "sin(1/x)": "sin(1/x)", "x+0.001/(x-0.7123)": "x + 0.001 / (x − 0.7123)" };
const say = {
  "sin(x)/cos(x)": ["Upright lines that are not part of the graph", "Gaps where the function has no value"],
  "1/(1+100000000*(x-0.3137)^2)": ["The peak of height 1 is missing", "The peak is there"],
  "sin(1/x)": ["Random spikes near 0", "Filled where waves are under a pixel wide"],
  "x+0.001/(x-0.7123)": ["The gap at 0.7123 is missing", "The gap is found, with both branches"],
};
const W = 330, H = 220;
const panel = (f, how, k) => {
  const c = all.find((c) => c.f === f && c.how === how), [x0, x1, y0, y1] = c.view;
  const X = (x) => ((x - x0) / (x1 - x0)) * W, Y = (y) => Math.max(-50, Math.min(H + 50, ((y1 - y) / (y1 - y0)) * H));
  const d = c.runs.map((r) => "M" + r.map((p) => X(p[0]).toFixed(2) + " " + Y(p[1]).toFixed(2)).join("L")).join("") + c.bands.map((b) => `M${X((b[0] + b[1]) / 2)} ${Y(b[2])}V${Y(b[3])}`).join("");
  return `<figure><svg width="${W}" height="${H}" viewBox="0 0 ${W} ${H}"><rect width="${W}" height="${H}" fill="#fff"/><path d="M0 ${Y(0)}H${W}M${X(0)} 0V${H}" stroke="#c9c9c9"/><path d="${d}" fill="none" stroke="#257de0" stroke-width="2" stroke-linejoin="round"/></svg><figcaption>${say[f][k]}</figcaption></figure>`;
};
const row = (t, how, k) => `<h2>${t}</h2><div class="row">${names.map((f) => panel(f, how, k)).join("")}</div>`;
const html = `<style>body{margin:0;padding:24px;background:#fff;color:#191919;font:15px system-ui,sans-serif;width:${4 * W + 3 * 20}px}h2{font-size:17px;margin:18px 0 8px}.row{display:flex;gap:20px}figure{margin:0;width:${W}px}svg{display:block;border:1px solid #e7e7e7;box-sizing:border-box}figcaption,.t{color:#666;margin-top:6px}.t{width:${W}px;color:#191919;font-weight:600;margin:0}</style><div class="row">${names.map((f) => `<div class="t">y = ${title[f]}</div>`).join("")}</div>${row("Usual: one value for each pixel, joined by lines", "sampled", 0)}${row("Prototype: every piece proven", "proven", 1)}`;
const b = await chromium.launch(), p = await b.newPage({ viewport: { width: 4 * W + 108, height: 700 }, deviceScaleFactor: 2 });
await p.setContent(html);
await p.screenshot({ path: process.argv[3], fullPage: true });
await b.close();
