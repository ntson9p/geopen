// Prints raw / gzip / brotli size of every built spike, plus two JS library baselines.
import { brotliCompressSync, gzipSync, constants } from 'node:zlib';
import { readFileSync, readdirSync, existsSync } from 'node:fs';
import { buildSync } from 'esbuild';
const br = b => brotliCompressSync(b, { params: { [constants.BROTLI_PARAM_QUALITY]: 11 } }).length;
const kb = n => (n / 1000).toFixed(0).padStart(7);
const row = (name, ...bufs) => console.log(name.padEnd(26), kb(bufs.reduce((s, b) => s + b.length, 0)),
  kb(bufs.reduce((s, b) => s + gzipSync(b, { level: 9 }).length, 0)), kb(bufs.reduce((s, b) => s + br(b), 0)));
console.log('KB (wasm + js glue)'.padEnd(26), '    raw', '   gzip', ' brotli');
const out = process.argv[2] ?? 'dist';
for (const d of readdirSync(out)) if (existsSync(`${out}/${d}/x_bg.wasm`))
  row(d, readFileSync(`${out}/${d}/x_bg.wasm`), buildSync({ entryPoints: [`${out}/${d}/x.js`], minify: true, bundle: true, format: 'esm', write: false, external: ['env'], logLevel: 'error' }).outputFiles[0].contents);
const three = `import {WebGLRenderer,Scene,PerspectiveCamera,Mesh,BoxGeometry,MeshBasicMaterial} from 'three';
  const r=new WebGLRenderer(),s=new Scene(),c=new PerspectiveCamera();s.add(new Mesh(new BoxGeometry(),new MeshBasicMaterial()));r.render(s,c);`;
row('three.js (minimal scene)', buildSync({ stdin: { contents: three, resolveDir: '.' }, bundle: true, minify: true, format: 'esm', write: false }).outputFiles[0].contents);
row('jsxgraph (jsxgraphcore.js)', readFileSync('node_modules/jsxgraph/distrib/jsxgraphcore.js'));
row('canvaskit-wasm', readFileSync('node_modules/canvaskit-wasm/bin/canvaskit.wasm'), readFileSync('node_modules/canvaskit-wasm/bin/canvaskit.js'));
