// Does the WASM module start inside a host page with a strict Content-Security-Policy?
import { createServer } from 'node:http';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
const { chromium } = createRequire(import.meta.url)('playwright');
const OUT = process.env.OUT ?? 'dist';
const boot = `import init,{Construction} from '/x.js'; init().then(()=>{document.title='RUNS '+new Construction(1).drag(1,1)},e=>{document.title='BLOCKED '+e.message.slice(0,90)});`;
const csp = { '/none': '', '/strict': "script-src 'self'", '/allowed': "script-src 'self' 'wasm-unsafe-eval'", '/iframe-host': "script-src 'self'; frame-src *" };
const srv = createServer((q, r) => {
  if (q.url === '/x.js' || q.url === '/boot.js') { r.setHeader('content-type', 'text/javascript'); return r.end(q.url === '/boot.js' ? boot : readFileSync(`${OUT}/kernel/x.js`)); }
  if (q.url === '/x_bg.wasm') { r.setHeader('content-type', 'application/wasm'); return r.end(readFileSync(`${OUT}/kernel/x_bg.wasm`)); }
  if (csp[q.url]) r.setHeader('content-security-policy', csp[q.url]);
  r.setHeader('content-type', 'text/html');
  r.end(q.url === '/iframe-host' ? `<iframe src="http://127.0.0.1:${srv.address().port}/none"></iframe>` : '<script type=module src=/boot.js></script>');
}).listen(0);
const b = await chromium.launch();
for (const path of Object.keys(csp)) { const p = await b.newPage(); await p.goto(`http://localhost:${srv.address().port}${path}`); await p.waitForTimeout(500);
  console.log(path.padEnd(14), await p.frames().at(-1).title()); }
await b.close(); srv.close();
