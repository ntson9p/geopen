// Starts every built spike in Chromium (software GPU) and checks that pixels really appear.
import { createServer } from 'node:http';
import { readFileSync, existsSync } from 'node:fs';
import { createRequire } from 'node:module';
const { chromium } = createRequire(import.meta.url)('playwright');
const OUT = process.env.OUT ?? 'dist';
const srv = createServer((q, r) => { const f = OUT + q.url.split('?')[0]; const ok = /^\/[\w-]+\/x(_bg)?\.(js|wasm)$/.test(q.url) && existsSync(f);
  r.setHeader('content-type', !ok ? 'text/html' : f.endsWith('wasm') ? 'application/wasm' : 'text/javascript');
  r.end(ok ? readFileSync(f) : '<!doctype html><canvas id=c width=400 height=300 style="width:400px;height:300px"></canvas>'); }).listen(0);
const run = { canvas2d: "m.draw(c.getContext('2d'),200,150)", webgl2: "new m.R(c.getContext('webgl2')).draw(new Float32Array([0,0,400,300]),400,300)",
  vello: 'm.draw(c)', 'wgpu-both': 'await m.draw(c)', 'wgpu-gpu': 'await m.draw(c)', 'eframe-glow': 'await m.start(c)', 'eframe-wgpu': 'await m.start(c)', leptos: 'm.start()' };
// WEBGPU=1 exposes software WebGPU; by default only WebGL2 exists, so wgpu/egui must use their fallback.
const gpu = process.env.WEBGPU ? ['--enable-unsafe-webgpu', '--use-webgpu-adapter=swiftshader', '--enable-features=Vulkan'] : ['--disable-features=WebGPU', '--disable-gpu-rasterization'];
const b = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', ...gpu] });
await Promise.all(Object.entries(run).filter(([d]) => existsSync(`${OUT}/${d}/x.js`)).map(async ([d, js]) => {
  const p = await b.newPage({ viewport: { width: 420, height: 320 } }); await p.goto(`http://localhost:${srv.address().port}/`);
  const blank = (await p.screenshot()).length; let r;
  try { r = await p.evaluate(`(async()=>{const m=await import('/${d}/x.js');await m.default();const c=document.getElementById('c');return await (async()=>{${js.startsWith('await') ? 'return ' + js : js}})()})()`); } catch (e) { r = 'ERROR ' + e.message.slice(0, 160); }
  await p.waitForTimeout(800); const shot = await p.screenshot(process.env.SHOTS ? { path: `${process.env.SHOTS}/${d}.png` } : {});
  console.log(d.padEnd(12), shot.length > blank + 40 ? 'drew pixels' : 'BLANK', r ?? '');
}));
await b.close(); srv.close();
