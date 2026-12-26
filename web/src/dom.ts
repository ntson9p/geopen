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

/** A picture that the kernel has written. It is made piece by piece, since strict content policies allow no HTML from text. */
export function picture(text: string): SVGSVGElement {
  const top = document.createElement("div");
  let at: Element = top;
  for (const [, end, tag, attrs, closed, t] of text.matchAll(/<(\/)?(\w+)((?: [\w:-]+="[^"]*")*)(\/)?>|([^<]+)/g)) {
    if (end) at = at.parentElement!;
    else if (t) at.append(plain(t));
    else {
      const e = document.createElementNS("http://www.w3.org/2000/svg", tag!);
      for (const [, k, v] of attrs!.matchAll(/ ([\w:-]+)="([^"]*)"/g)) if (k !== "xmlns") e.setAttribute(k!, plain(v!));
      at.append(e);
      if (!closed) at = e;
    }
  }
  const svg = top.firstElementChild as SVGSVGElement;
  svg.setAttribute("class", "pic");
  return svg;
}
const plain = (s: string) => s.replace(/&(lt|gt|quot|amp);/g, (_, k: string) => ({ lt: "<", gt: ">", quot: '"', amp: "&" })[k]!);

/** The same picture on a canvas, `scale` times as large. No picture has to be loaded, which some pages forbid. */
export function pixels(svg: SVGSVGElement, scale: number): HTMLCanvasElement {
  const [x, y, w, hh] = svg.getAttribute("viewBox")!.split(" ").map(Number) as [number, number, number, number];
  // Browsers limit the size of a canvas.
  const k = Math.min(scale, 8000 / Math.max(w, hh));
  const c = h("canvas", { width: Math.round(w * k), height: Math.round(hh * k) });
  const ctx = c.getContext("2d")!;
  const font = svg.getAttribute("font-family")!;
  ctx.setTransform(k, 0, 0, k, -x * k, -y * k);
  for (const e of svg.children) {
    const a = (n: string) => e.getAttribute(n);
    const num = (n: string) => Number(a(n));
    if (a("fill") !== "none") ctx.fillStyle = a("fill")!;
    if (e.localName === "rect") ctx.fillRect(x, y, w, hh);
    else if (e.localName === "path") {
      const p = new Path2D(a("d")!);
      if (a("fill") !== "none") ctx.fill(p);
      if (!a("stroke")) continue;
      ctx.strokeStyle = a("stroke")!;
      ctx.lineWidth = num("stroke-width");
      ctx.lineCap = (a("stroke-linecap") ?? "butt") as CanvasLineCap;
      ctx.lineJoin = (a("stroke-linejoin") ?? "miter") as CanvasLineJoin;
      ctx.stroke(p);
    } else {
      ctx.font = `${a("font-style") ?? "normal"} ${a("font-size")}px ${font}`;
      const real = ctx.measureText(e.textContent!).width;
      ctx.save();
      ctx.translate(num("x"), num("y"));
      if (a("textLength") && real > 0) ctx.scale(num("textLength") / real, 1);
      ctx.fillText(e.textContent!, 0, 0);
      ctx.restore();
    }
  }
  return c;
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
