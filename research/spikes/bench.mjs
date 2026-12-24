// Drag benchmark in a real browser. Usage: node bench.mjs [cells ...]
// Opens geogebra.org's public embed only when GEOGEBRA=1 is set.
import { createServer } from 'node:http';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
const { chromium } = createRequire(import.meta.url)('playwright');
const OUT = process.env.OUT ?? 'dist';
const files = { '/x.js': [`${OUT}/kernel/x.js`, 'text/javascript'], '/x_bg.wasm': [`${OUT}/kernel/x_bg.wasm`, 'application/wasm'],
  '/kernel.mjs': ['kernel/kernel.mjs', 'text/javascript'], '/jxg.js': ['node_modules/jsxgraph/distrib/jsxgraphcore.js', 'text/javascript'] };
const srv = createServer((q, r) => { const f = files[q.url]; if (f) { r.setHeader('content-type', f[1]); r.end(readFileSync(f[0])); }
  else { r.setHeader('content-type', 'text/html'); r.end('<!doctype html><div id=b style="width:800px;height:600px"></div><div id=g></div>'); } }).listen(0);
const url = `http://localhost:${srv.address().port}/`;
const b = await chromium.launch();
const cells = process.argv.slice(2).map(Number);
for (const n of cells.length ? cells : [16, 166]) {
  const p = await b.newPage(); await p.goto(url); await p.addScriptTag({ url: '/jxg.js' });
  console.log(n, 'cells =', 1 + 8 * n, 'objects,', 5 * n, 'recomputed per drag step', JSON.stringify(await p.evaluate(run, n), null, 1));
  if (process.env.GEOGEBRA) console.log('GeoGebra', await ggb(p, n));
  await p.close();
}
await b.close(); srv.close();

async function run(cells) {
  const w = await import('/x.js'); await w.default(); const j = await import('/kernel.mjs');
  const path = i => [Math.sin(i * 0.1) * 0.5, Math.cos(i * 0.1) * 0.5];
  // Median over batches of the mean time per drag step, in microseconds, after warm-up.
  const time = (f, budget = 1200) => { const s = []; const end = performance.now() + budget; let i = 0, batch = 1;
    while (performance.now() < end) { const t = performance.now(); for (let k = 0; k < batch; k++) f(...path(i++)); const d = performance.now() - t;
      if (d < 5) batch *= 2; else s.push(d / batch * 1000); }
    s.sort((a, b) => a - b); return +s[s.length >> 1].toFixed(2); };
  const W = new w.Construction(cells), J = new j.Construction(cells);
  const out = { recomputed: [W.drag(.1, .2), J.drag(.1, .2)], checksumDiff: Math.abs(W.checksum() - J.checksum()) };
  out.rust_wasm_us = time((x, y) => W.drag(x, y)); out.plain_js_us = time((x, y) => J.drag(x, y));
  for (const renderer of ['no', 'canvas', 'svg']) {
    JXG.Options.renderer = renderer;
    const q = JXG.JSXGraph.initBoard('b', { boundingbox: [-8, 8, 8, -8], renderer, showNavigation: false, showCopyright: false });
    q.suspendUpdate(); const o = { withLabel: false }; const A = q.create('point', [0, 0], o);
    for (let i = 0; i < cells; i++) { const t = i * .7;
      const B = q.create('point', [3 + Math.cos(t), 1 + Math.sin(t)], o), C = q.create('point', [1 + Math.sin(t), 4 + Math.cos(t)], o);
      const l = q.create('line', [A, B], o), m = q.create('midpoint', [B, C], o), h = q.create('perpendicular', [l, m], o);
      const c = q.create('circle', [A, B], o); q.create('intersection', [l, c, 0], o); q.create('intersection', [h, l, 0], o); }
    q.unsuspendUpdate();
    out[`jsxgraph_${renderer}_us`] = time((x, y) => { A.setPosition(JXG.COORDS_BY_USER, [x, y]); q.update(A); });
    JXG.JSXGraph.freeBoard(q);
  }
  return out;
}

async function ggb(p, cells) {
  await p.addScriptTag({ url: 'https://www.geogebra.org/apps/deployggb.js' });
  return p.evaluate(async cells => {
    const api = await new Promise(ok => new GGBApplet({ appName: 'geometry', width: 800, height: 600, appletOnLoad: ok }, true).inject('g'));
    const cmd = c => { if (!api.evalCommand(c)) throw new Error(c); };
    cmd('A=(0,0)');
    for (let i = 0; i < cells; i++) { const t = i * .7;
      cmd(`B_{${i}}=(${3 + Math.cos(t)},${1 + Math.sin(t)})`); cmd(`C_{${i}}=(${1 + Math.sin(t)},${4 + Math.cos(t)})`);
      cmd(`l_{${i}}: Line(A,B_{${i}})`); cmd(`M_{${i}}=Midpoint(B_{${i}},C_{${i}})`); cmd(`p_{${i}}: PerpendicularLine(M_{${i}},l_{${i}})`);
      cmd(`o_{${i}}: Circle(A,B_{${i}})`); cmd(`X_{${i}}=Intersect(l_{${i}},o_{${i}},1)`); cmd(`Y_{${i}}=Intersect(p_{${i}},l_{${i}},1)`); }
    const r = { objects: api.getObjectNumber() };
    for (const [k, on] of [['repaint_off_us', false], ['repaint_on_us', true]]) { api.setRepaintingActive(on); const s = []; const end = performance.now() + 4000; let i = 0;
      while (performance.now() < end || s.length < 10) { const t = performance.now(); api.setCoords('A', Math.sin(i * .1) * .5, Math.cos(i * .1) * .5); s.push(performance.now() - t); i++; }
      s.sort((a, b) => a - b); r[k] = +(s[s.length >> 1] * 1000).toFixed(1); r[k.replace('_us', '_steps')] = s.length; }
    return r;
  }, cells);
}
