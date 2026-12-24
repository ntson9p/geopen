// Small static server for trying the build: node serve.mjs [port]
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { extname, join, normalize } from "node:path";

const types = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".json": "application/json" };

export function serve(port = 0, headers = () => ({}), root = join(import.meta.dirname, "dist"), page = () => undefined) {
  const s = createServer(async (q, r) => {
    const path = normalize(decodeURIComponent(new URL(q.url, "http://x").pathname)).replace(/^(\.\.[/\\])+/, "");
    try {
      const body = page(path) ?? await readFile(join(root, path.endsWith("/") ? path + "index.html" : path));
      r.writeHead(200, { "content-type": types[extname(path) || ".html"] ?? "application/octet-stream", "access-control-allow-origin": "*", ...headers(path) });
      // Tests send some pages in pieces, like a slow network does.
      const parts = [body].flat();
      for (const p of parts.slice(0, -1)) r.write(p), await new Promise((ok) => setTimeout(ok, 300));
      r.end(parts.at(-1));
    } catch {
      r.writeHead(404).end();
    }
  });
  return new Promise((ok) => s.listen(port, () => ok(s)));
}

if (process.argv[1] === import.meta.filename) {
  const s = await serve(Number(process.argv[2] ?? 8080));
  console.log(`http://localhost:${s.address().port}/`);
}
