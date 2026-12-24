import init, { Figure, commands, initSync, tools } from "../pkg/geopen_wasm.js";

export { Figure };

let ready: Promise<void> | undefined;
let module: WebAssembly.Module | undefined;
let source: (() => Promise<BufferSource | Response>) | undefined;

/** Only the inline build calls this: the module comes from the script itself. */
export function useSource(f: () => Promise<BufferSource | Response>): void {
  source = f;
}

let base = import.meta.url;
/** Where `geopen.wasm` is, if it is not next to the script. */
export let wasmUrl: string | URL | undefined;
export function setWasmUrl(u: string | URL): void {
  wasmUrl = u;
}

/** Loads the kernel once per page, however many figures there are. */
export function load(): Promise<void> {
  ready ??= (async () => {
    await 0; // elements start while this script is still running; the lines after it may set the source
    const input = source ? await source() : await fetch(wasmUrl ?? new URL("geopen.wasm", base));
    if (input instanceof Response && !input.ok) throw new Error(`geopen.wasm: HTTP ${input.status}`);
    const bytes = input instanceof Response ? await input.arrayBuffer() : input;
    module = await WebAssembly.compile(bytes);
    await init({ module_or_path: module });
  })().catch((e: unknown) => {
    ready = undefined; // a later figure may try again
    throw e;
  });
  return ready;
}

/** A fresh kernel after a crash. Existing figures must be created again. */
export function restart(): void {
  if (module) initSync({ module });
}

export const commandForms = (): string[] => commands();
export const toolNames = (): string[] => tools();
