// node check/wasm.mjs: time per picture in WebAssembly; writes values of the elementary functions
import { readFileSync, writeFileSync } from "node:fs";
const { instance } = await WebAssembly.instantiate(readFileSync("target/wasm32-unknown-unknown/release/functions.wasm"));
const w = instance.exports;
let all = 0, out = [];
for (const l of readFileSync("check/cases.txt", "utf8").split("\n").filter((l) => l.includes(";") && !l.startsWith("#"))) {
  const [f, v] = l.split(";"), n = v.trim().split(/\s+/).map(Number);
  for (const c of f.trim()) w.byte(c.charCodeAt(0));
  w.ready();
  for (let i = 0; i < 5; i++) w.draw(...n);
  const t = performance.now(), N = 20;
  for (let i = 0; i < N; i++) w.draw(...n);
  out.push([(performance.now() - t) / N, f.trim(), n.slice(0, 2).join("…")]);
}
out.sort((a, b) => b[0] - a[0]);
const ms = out.map((o) => o[0]);
console.log("pictures", ms.length, "median", ms[ms.length >> 1].toFixed(2), "ms, under 1 ms:", ms.filter((m) => m < 1).length, "under 4 ms:", ms.filter((m) => m < 4).length);
console.log(out.slice(0, 14).map((o) => o[0].toFixed(1).padStart(6) + " ms  " + o[1] + "  " + o[2]).join("\n"));
if (process.argv[2]) {
  let s = 12345n;
  const rnd = () => (s = (s * 6364136223846793005n + 1442695040888963407n) & ((1n << 64n) - 1n), Number(s >> 11n) / 2 ** 53);
  const R = [[-1e3, 1e3], [-1e3, 1e3], [-1e3, 1e3], [-700, 700], [0, 1e3], [0, 1e3], [-1, 1], [-1, 1], [-50, 50], [-20, 20], [-20, 20], [-20, 20], [-1e3, 1e3], [0, 1e3]];
  const N = 60000, a = new Float64Array(R.length * N * 2);
  let i = 0;
  R.forEach(([p, q], k) => { for (let j = 0; j < N; j++) { const z = j % 3 ? 1 : 2 ** -Math.floor(rnd() * 40), x = (p + (q - p) * rnd()) * z; a[i++] = x; a[i++] = w.fun(k, x); } });
  writeFileSync(process.argv[2], a);
}
