/** Everything in one file, for places where a second request is not possible. */
import bytes from "../pkg/geopen_wasm_bg.wasm";
import { useSource } from "./wasm";

// The bundler turns the import into bytes; the types describe the module instead.
useSource(() => Promise.resolve(bytes as unknown as BufferSource));
export * from "./index";
