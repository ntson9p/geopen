type Child = Node | string | null | undefined | false;
type Props = Record<string, unknown>;

/** Creates an element. Functions become listeners, booleans become attributes. */
export function h<K extends keyof HTMLElementTagNameMap>(tag: K, props: Props = {}, ...kids: Child[]): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (v == null || v === false) continue;
    if (typeof v === "function") e.addEventListener(k, v as EventListener);
    else if (k === "value") (e as HTMLInputElement).value = String(v);
    else if (k === "style") e.style.cssText = String(v); // the attribute is not allowed by strict content policies
    else if (k.startsWith("--")) e.style.setProperty(k, String(v));
    else e.setAttribute(k, v === true ? "" : String(v));
  }
  for (const c of kids) if (c != null && c !== false) e.append(c);
  return e;
}

/** Names and definitions with subscripts: `A_12` */
export function rich(s: string): Node[] {
  return s.split(/_([\p{L}\p{N}]+)/u).map((p, i) => (i % 2 ? h("sub", {}, p) : document.createTextNode(p)));
}

export function saveFile(name: string, data: Blob): void {
  const url = URL.createObjectURL(data);
  const a = h("a", { href: url, download: name });
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
}

/** `near`: a place in the page that can have the focus. Behind an open dialog, nothing can. */
export async function copy(text: string, near: Element): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    // Frames without clipboard permission still allow the old way.
    const t = h("textarea", { style: "position:fixed;opacity:0" });
    t.value = text;
    const root = near.getRootNode() as ShadowRoot;
    const before = root.activeElement as HTMLElement | null;
    near.append(t);
    t.select();
    const ok = root.activeElement === t && document.execCommand("copy");
    t.remove();
    before?.focus({ preventScroll: true });
    return ok;
  }
}
