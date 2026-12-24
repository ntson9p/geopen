import { GeoPen } from "./element";

export { GeoPen, GeoPenError, splitCommands, type Layout, type ObjectInfo, type Relation, type Settings } from "./element";
export { LANGS } from "./i18n";
export { ICONS } from "./icons";
export { TOOLBARS } from "./tools";
export { commandForms, setWasmUrl, toolNames } from "./wasm";

if (typeof customElements !== "undefined" && !customElements.get("geo-pen")) customElements.define("geo-pen", GeoPen);

declare global {
  interface HTMLElementTagNameMap {
    "geo-pen": GeoPen;
  }
}
