// Builds the kernel and the component into dist/. Needs Rust with the wasm32-unknown-unknown
// target and `cargo install wasm-bindgen-cli --version 0.2.130`.
import { execFileSync } from "node:child_process";
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { brotliCompressSync, gzipSync } from "node:zlib";
import * as esbuild from "esbuild";

process.chdir(import.meta.dirname);
const dev = process.argv.includes("--dev"); // quick build for trying things
const env = { ...process.env, ...(dev && { CARGO_PROFILE_RELEASE_LTO: "off", CARGO_PROFILE_RELEASE_CODEGEN_UNITS: "16", CARGO_TARGET_DIR: "../target/dev-wasm" }) };
const run = (cmd, ...args) => execFileSync(cmd, args, { stdio: ["ignore", "ignore", "inherit"], env });

run("cargo", "build", "--release", "-q", "-p", "geopen-wasm", "--target", "wasm32-unknown-unknown", "--manifest-path", "../Cargo.toml");
run("wasm-bindgen", "--target", "web", "--out-dir", "pkg", `${dev ? "../target/dev-wasm" : "../target"}/wasm32-unknown-unknown/release/geopen_wasm.wasm`);
if (!dev) {
  // `--all-features` would emit proposals that browsers do not have yet.
  const on = ["bulk-memory", "nontrapping-float-to-int", "sign-ext", "mutable-globals", "reference-types", "multivalue"].map((f) => `--enable-${f}`);
  run("node_modules/.bin/wasm-opt", "-O3", ...on, "pkg/geopen_wasm_bg.wasm", "-o", "pkg/geopen_wasm_bg.wasm");
}
// The kernel can be started again after a trap, which the generated code does not foresee.
const glue = readFileSync("pkg/geopen_wasm.js", "utf8");
if (!/function initSync\(module\) \{\s*if \(wasm !== undefined\) return wasm;/.test(glue)) throw new Error("wasm-bindgen output changed: check initSync");
writeFileSync("pkg/geopen_wasm.js", glue.replace(/(function initSync\(module\) \{\s*)if \(wasm !== undefined\) return wasm;/, "$1")
  // The module is always passed in, so the default location is not needed.
  .replace(/module_or_path = new URL\([^)]*\);/, "throw new Error('no module');"));

rmSync("dist", { recursive: true, force: true });
mkdirSync("dist");
cpSync("pkg/geopen_wasm_bg.wasm", "dist/geopen.wasm");
const common = { absWorkingDir: import.meta.dirname, bundle: true, format: "esm", target: "es2022", minify: !dev, sourcemap: dev, legalComments: "none", logLevel: "warning" };
await esbuild.build({ ...common, entryPoints: ["src/index.ts"], outfile: "dist/geopen.js" });
await esbuild.build({ ...common, entryPoints: ["src/inline.ts"], outfile: "dist/geopen.inline.js", loader: { ".wasm": "binary" } });
writeFileSync("dist/geopen.d.ts", readFileSync("geopen.d.ts"));
for (const f of ["index.html", "embed.html", "gallery.html", "examples.js", "src/embed.js", "src/embed.css"]) cpSync(f, `dist/${f.replace("src/", "")}`);

for (const f of ["geopen.js", "geopen.wasm", "geopen.inline.js"]) {
  const b = readFileSync(`dist/${f}`);
  console.log(f.padEnd(18), `${(b.length / 1024).toFixed(0)} KB`, `gzip ${(gzipSync(b).length / 1024).toFixed(0)}`, `brotli ${(brotliCompressSync(b).length / 1024).toFixed(0)}`);
}
