import { GeoPen } from "./element";

export { GeoPen, GeoPenError, splitCommands, type Layout, type ObjectInfo, type Settings } from "./element";
export { LANGS } from "./i18n";
export { setWasmUrl } from "./wasm";

if (typeof customElements !== "undefined" && !customElements.get("geo-pen")) customElements.define("geo-pen", GeoPen);

declare global {
  interface HTMLElementTagNameMap {
    "geo-pen": GeoPen;
  }
}
