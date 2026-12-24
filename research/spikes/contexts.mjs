// How many live WebGL2 contexts does one page get, and does sharing one context work around the limit?
import { createRequire } from 'node:module';
const { chromium } = createRequire(import.meta.url)('playwright');
const b = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] });
const p = await b.newPage();
console.log(await p.evaluate(async () => {
  const N = 40, mk = () => Object.assign(document.createElement('canvas'), { width: 64, height: 64 });
  const own = Array.from({ length: N }, () => mk().getContext('webgl2'));
  await new Promise(r => setTimeout(r, 300));
  const alive = own.filter(g => g && !g.isContextLost()).length;
  own.forEach(g => g?.getExtension('WEBGL_lose_context')?.loseContext());
  const shared = mk().getContext('webgl2'), views = Array.from({ length: N }, () => mk().getContext('2d'));
  let ok = 0;
  views.forEach((v, i) => { shared.clearColor(i / N, 0, 1, 1); shared.clear(shared.COLOR_BUFFER_BIT); v.drawImage(shared.canvas, 0, 0);
    const [r, , bl] = v.getImageData(5, 5, 1, 1).data; if (Math.abs(r - 255 * i / N) < 2 && bl === 255) ok++; });
  return { applets: N, oneContextEach_alive: alive, sharedContext_correct: ok };
}));
await b.close();
