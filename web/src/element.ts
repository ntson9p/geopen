import { FONT, paint } from "./canvas";
import { copy, h, picture, pixels, rich, saveFile } from "./dom";
import { LANGS, pickLang, translator, type T } from "./i18n";
import { icon } from "./icons";
import { CSS } from "./style";
import { FLAT, FORMS, SPACE, parseTools, type Group } from "./tools";
import { Figure, commandForms, load, restart } from "./wasm";

/** What the kernel reports about an object. */
export type ObjectInfo = {
  id: number; name: string; kind: string; def: string; value: string; defined: boolean; free: boolean; movable: boolean;
  num?: number; range?: [number, number, number]; owner?: number;
  /** Of a function: its letter, the formula like in a book, and whether nothing else changes it */
  var?: string; formula?: string; plain?: boolean;
  /** A function, or a line or parabola that is the graph of one */
  graph?: boolean;
  /** A number that is drawn as an area */
  area?: boolean;
  /** For `boolean` */
  on?: boolean;
  /** Condition for showing the object */
  when?: string;
  color: string; fill: number; width: number; size: number; dash: number; visible: boolean;
  label: "none" | "name" | "value" | "both" | "caption"; caption: string; fixed: boolean; ticks: number; trace: boolean;
};
/** Something that two or more objects have to do with each other. */
export type Relation = { key: string; detail: string; now: boolean; always: boolean };
export type Settings = {
  axes: boolean; axes3: boolean; grid: boolean; grid3: boolean; snap: boolean; digits: number; font: number; perspective: boolean;
};
type State = {
  tool: string; picks: number; selected: number[]; canUndo: boolean; canRedo: boolean; canFinish: boolean;
  ask?: "number" | "angle" | "text"; default?: string; vertical: boolean; yaw: number; pitch: number; settings: Settings;
  steps: number; step?: number; traces: boolean; notice?: string; ratio: number;
};
type Table = { x: string[]; columns: { id: number; name: string; values: (string | null)[] }[] };
/** What a function study has found. Numbers are texts, like everything that can be exact: `√2`, `≈ 1.53`. */
export type Study = {
  /** `f(x)`, `f′(x)`, `x`, and the formula of the derivative */
  label: string; slope: string; var: string; derivative: string;
  /** Is it only about the range that was asked for? */
  ranged: boolean;
  /** Where the function has values, if that is not everywhere */
  domain?: string;
  /** The columns of the table. `slope` is what stands in the row of the derivative: 0, any other number, none although there is
   *  a value, a gap, or far out. `left` and `right` are the heights beside the column. */
  columns: { x: string; slope: "0" | "any" | "none" | "gap" | "far"; y?: string; left?: string; right?: string }[];
  /** What happens between two columns */
  spans: ("up" | "down" | "flat" | "none")[];
  rising: [string, string][]; falling: [string, string][]; constant: [string, string][];
  /** x and y of the local extrema */
  max: [string, string][]; min: [string, string][];
  /** y and all x where it is, or `?` if it is not known. Missing if there is none. */
  largest?: string[] | "?"; smallest?: string[] | "?";
  /** Where x goes, and where the function goes */
  limits: [string, string][];
  lines: { kind: "vertical" | "horizontal" | "oblique" | "unknown"; text?: string; side?: "left" | "right" | "both" }[];
  axis?: string; center?: string; period?: string; zeros?: string; start?: string;
};
export type Layout = "2d" | "3d" | "split";

/** Bits of `Figure.changes()`. */
const VIEW2 = 1, VIEW3 = 2, OBJECTS = 4, STATE = 8, VALUES = 16;

const COLORS = ["#212529", "#1565c0", "#0288a8", "#2e7d32", "#c62828", "#b35c00", "#6a1b9a", "#ad1457"];

export class GeoPenError extends Error {
  constructor(readonly key: string, readonly detail: string, message: string) {
    super(message);
    this.name = "GeoPenError";
  }
}

const CLIPBOARD = ["copy", "cut", "paste", "beforecopy", "beforecut", "beforepaste"];

/** What was copied last, for browsers that keep the clipboard closed. */
let clip = "";

const sheets = new WeakMap<Document, CSSStyleSheet>();
function sheetOf(d: Document): CSSStyleSheet {
  let s = sheets.get(d);
  if (!s) sheets.set(d, (s = new (d.defaultView ?? window).CSSStyleSheet())), s.replaceSync(CSS);
  return s;
}
/** All figures of the page; weak, so that removed ones can be collected. */
const figures = new Set<WeakRef<GeoPen>>();

type ViewBox = { box: HTMLElement; canvas: HTMLCanvasElement; ctx: CanvasRenderingContext2D; w: number; h: number; dirty: boolean; perspective?: HTMLElement };

/** Stands for the figure until the kernel is loaded. */
const EARLY = new Proxy({}, {
  get() {
    throw new Error("The figure is not ready yet. Wait for `await element.ready`.");
  },
}) as Figure;
const DEFAULTS: Settings = { axes: true, axes3: true, grid: true, grid3: true, snap: true, digits: 2, font: 15, perspective: false };

// Importing the module on a server must not fail.
const Base = (typeof HTMLElement === "undefined" ? class {} : HTMLElement) as typeof HTMLElement;

export class GeoPen extends Base {
  static observedAttributes = ["class", "view", "toolbar", "panel", "readonly", "theme", "lang", "src", "controls", "axes", "grid", "steps"];

  /** Resolves when the figure can be used. */
  readonly ready: Promise<void>;
  #ok!: () => void;
  #fail!: (e: unknown) => void;

  #fig: Figure = EARLY;
  /** Properties that the page has set before the figure was ready. */
  #early: { layout?: Layout; tool?: string; settings?: Partial<Settings>; step?: number } = {};
  #dark = false;
  /** Counts the addresses that were asked for: only the last answer matters. */
  #asked = 0;
  #alive = false;
  /** The content is there. Until then, the page's own values are kept for later. */
  #begun = false;
  #built = false;
  #good = "";
  #t: T = translator("en");
  #lang = "en";
  #state?: State;
  #objects: ObjectInfo[] = [];
  #layout: Layout = "2d";
  #active: 0 | 1 = 0;
  #views: ViewBox[] = [];
  #frame = 0;
  /** Close to the window? Until the browser has said so, nothing is drawn. */
  #seen = false;
  #size?: ResizeObserver;
  #scroll?: IntersectionObserver;
  #darkQuery?: MediaQueryList;
  #rows = new Map<number, { el: HTMLElement; key: string; val?: HTMLElement; exact?: HTMLElement; now?: string; asked?: string; input?: HTMLInputElement; play?: HTMLElement; draw?: HTMLElement; drawn?: string }>();
  #chosen: Record<string, string> = {};
  #playing = new Map<number, { dir: number; last: number }>();
  #styleOpen = false;
  #styling = false;
  #panelOpen = true;
  #pop?: { el: HTMLElement; from: Element | null; leave: (e: FocusEvent) => void };
  #askKey = "";
  #pointers = new Map<number, { x: number; y: number }>();
  /** The view that the fingers are on */
  #touched = 0;
  #pinch?: { x: number; y: number; d: number };
  #press = 0;
  #toast?: ReturnType<typeof setTimeout>;
  #valueTimer = 0;
  #exactTimer?: ReturnType<typeof setTimeout>;
  #turning = 0;
  #stepping = false;
  #stepTimer = 0;
  #notice = "";
  #factsKey = "";
  #ui!: {
    root: HTMLElement; top: HTMLElement; tools: HTMLElement; undo: HTMLButtonElement; redo: HTMLButtonElement; main: HTMLElement;
    panel: HTMLElement; rows: HTMLElement; cmd: HTMLInputElement; err: HTMLElement; sugg: HTMLElement; views: HTMLElement;
    tips: HTMLElement; hint: HTMLElement; card: HTMLElement; ask: HTMLElement; sliders: HTMLElement; steps: HTMLElement; low: HTMLElement; facts: HTMLElement; sheet: HTMLElement; study: HTMLElement; layout: HTMLElement; list: HTMLElement; style: HTMLElement;
  };

  constructor() {
    super();
    this.ready = new Promise((ok, fail) => ((this.#ok = ok), (this.#fail = fail)));
    this.ready.catch(() => {}); // shown in the element as well
    // Values that were set before this class was known would hide the accessors.
    for (const k of ["layout", "tool", "settings", "step", "steps", "readOnly"] as const) {
      if (!Object.hasOwn(this, k)) continue;
      const v = this[k] as never;
      delete (this as Record<string, unknown>)[k];
      queueMicrotask(() => ((this as Record<string, unknown>)[k] = v));
    }
  }

  // ------------------------------------------------------------------ life cycle

  connectedCallback(): void {
    if (!this.#built) this.#build();
    // Style sheets of this kind are lost on the way to another document.
    const css = sheetOf(this.ownerDocument);
    if (this.shadowRoot!.adoptedStyleSheets[0] !== css) this.shadowRoot!.adoptedStyleSheets = [css];
    this.#watch();
    if (this.#alive) this.#touch(VIEW2 | VIEW3);
    else void this.#start();
  }
  disconnectedCallback(): void {
    this.#size?.disconnect();
    this.#scroll?.disconnect();
    this.#darkQuery?.removeEventListener("change", this.#onTheme);
    removeEventListener("resize", this.#onResize);
    removeEventListener("beforeprint", this.#onPrint);
    for (const k of CLIPBOARD) document.removeEventListener(k, this.#onClipboard);
    document.removeEventListener("pointerdown", this.#away, true);
    cancelAnimationFrame(this.#frame);
    this.#frame = 0;
    this.#turning = 0;
    this.#playing.clear();
    this.#rows.forEach((r) => r.play && this.#showPlay(r.play, false));
    this.#stopSteps();
    // Fingers that are on the figure now are lifted somewhere else.
    this.#release();
    if (this.#alive) this.#fig.stop();
    // Safari allows a page only so much memory for canvases, and is slow to take back that of removed ones.
    this.#views.forEach((v) => (v.canvas.width = v.canvas.height = 0));
  }
  #release(): void {
    clearTimeout(this.#press);
    this.#pointers.clear();
    this.#pinch = undefined;
  }
  attributeChangedCallback(name: string, old: string | null, now: string | null): void {
    if (!this.#alive || old === now) return;
    if (name === "class") {
      // The page may set the whole attribute.
      if (this.classList.contains("dark") !== this.#dark) this.classList.toggle("dark", this.#dark);
    } else if (name !== "src") this.#configure(name);
    else if (now) {
      this.#fetch(now, true).then(() => this.#fig.forget(), (e: unknown) => this.#broken(e)).finally(() => this.#sync());
    }
  }
  /** Shows that there is nothing to show. */
  #broken(e: unknown): void {
    console.error(e);
    this.#calm();
    this.#ui.views.append(h("div", { class: "fail", role: "alert" }, this.#t("e.load")));
    this.dispatchEvent(new CustomEvent("error", { detail: e }));
  }

  /** Takes the messages about the content away. */
  #calm(): void {
    this.#ui.root.querySelectorAll(".fail").forEach((e) => e.remove());
  }

  async #start(): Promise<void> {
    try {
      await load();
      if (this.#alive || !this.isConnected) return;
      this.#fig = new Figure();
      this.#alive = true;
      for (const r of figures) if (!r.deref()) figures.delete(r);
      figures.add(new WeakRef(this));
      this.#state = JSON.parse(this.#fig.state()) as State;
      this.#resize();
      this.#configure();
      await this.#initial();
      const { layout, settings, tool, step } = this.#early;
      this.#early = {};
      this.#begun = true;
      if (settings) this.settings = settings;
      if (layout) this.layout = layout;
      if (tool) this.tool = tool;
      if (step !== undefined) this.step = step;
      this.#fig.forget();
      this.#sync();
      this.#ok();
      this.dispatchEvent(new CustomEvent("ready"));
    } catch (e) {
      this.#fail(e);
      this.#broken(e);
    }
  }

  /** Loads the content: `src`, a JSON script inside the element, or commands as text. */
  async #initial(): Promise<void> {
    const src = this.getAttribute("src");
    if (src) return this.#fetch(src);
    // The parser may still be inside of this element.
    const open = (n: Node | null): boolean => !!n && !n.nextSibling && (!n.parentNode || n.parentNode === document || open(n.parentNode));
    if (document.readyState === "loading" && open(this)) await new Promise((ok) => document.addEventListener("DOMContentLoaded", ok, { once: true }));
    const json = this.querySelector('script[type="application/json"]')?.textContent?.trim();
    if (json) return this.load(json);
    const text = [...this.childNodes].filter((n) => n.nodeType === 3 || (n as Element).localName === "template" || (n as Element).localName === "pre")
      .map((n) => ((n as HTMLTemplateElement).content ?? n).textContent).join("\n").trim();
    if (text || this.querySelector(":scope > *:not(script)")) this.#script(text);
  }
  async #fetch(src: string, replace = false): Promise<void> {
    const turn = ++this.#asked;
    try {
      const r = await fetch(new URL(src, document.baseURI));
      if (!r.ok) throw new Error(`${src}: HTTP ${r.status}`);
      const text = (await r.text()).trim();
      if (turn !== this.#asked) return;
      if (text.startsWith("{")) return this.load(text);
      if (replace) this.clear();
      this.#script(text);
    } catch (e) {
      if (turn === this.#asked) throw e;
    }
  }
  /** Commands of a new drawing, then a fitting view. A line that is wrong does not take the others along. */
  #script(text: string): void {
    this.#calm();
    const bad: string[] = [];
    for (const line of splitCommands(text)) {
      try {
        this.run(line);
      } catch (e) {
        if (!(e instanceof GeoPenError)) throw e;
        console.error(`GeoPen: ${line}\n${e.message}`);
        bad.push(`${line}: ${e.message}`);
        this.dispatchEvent(new CustomEvent("error", { detail: e }));
      }
    }
    // `<x` starts an element that HTML does not know, and takes the rest of the text along.
    if ([...this.children].some((e) => e instanceof HTMLUnknownElement || /[^\w-]/.test(e.localName))) bad.push(this.#t("e.html"));
    if (bad.length) this.#ui.root.append(h("div", { class: "fail part", role: "alert" }, bad.slice(0, 3).join("\n")));
    if (!this.hasAttribute("view")) this.#setLayout(this.#needsSpace() ? "3d" : "2d");
    this.fit();
  }
  #needsSpace(): boolean {
    return this.#objects.some((o) => ["plane", "sphere", "solid"].includes(o.kind) || (o.kind === "point" && (this.#fig.numbers(o.id)?.[2] ?? 0) !== 0));
  }

  #watch(): void {
    this.#size ??= new ResizeObserver(this.#onResize);
    this.#views.forEach((v) => this.#size!.observe(v.box));
    this.#scroll ??= new IntersectionObserver((e) => {
      this.#seen = e[e.length - 1]!.isIntersecting;
      if (this.#seen) this.#draw();
    }, { rootMargin: "200px" });
    this.#scroll.observe(this);
    this.#darkQuery ??= matchMedia("(prefers-color-scheme: dark)");
    this.#darkQuery.addEventListener("change", this.#onTheme);
    addEventListener("resize", this.#onResize); // also when the pixel density changes
    addEventListener("beforeprint", this.#onPrint);
    for (const k of CLIPBOARD) document.addEventListener(k, this.#onClipboard);
    document.addEventListener("pointerdown", this.#away, true);
  }
  /** A press anywhere else on the page closes the menu. */
  #away = (e: Event): void => {
    if (!this.#pop) return;
    const path = e.composedPath();
    // Of a closed shadow tree around the figure, only the host can be seen from here.
    for (let n: Node | undefined = this; n; n = (n.getRootNode() as ShadowRoot).host) if (path.includes(n)) return;
    this.#close();
  };
  #onTheme = (): void => {
    if (this.#alive) this.#configure("theme");
  };
  /** All figures as they are now: far away ones were not drawn yet, and the sizes may have changed a moment ago. */
  #onPrint = (): void => {
    this.#onResize();
    this.#drawNow();
  };
  #onResize = (): void => {
    this.#resize();
    this.#touch(VIEW2 | VIEW3);
  };
  #resize(): void {
    if (!this.#alive) return;
    this.#views.forEach((v, i) => {
      const [w, hh] = [v.box.clientWidth, v.box.clientHeight];
      if (w > 0 && hh > 0 && (w !== v.w || hh !== v.h)) {
        (v.w = w), (v.h = hh);
        this.#fig.resize(i, w, hh);
        // Room for the four buttons in a column, or at all
        v.box.classList.toggle("short", hh < 200);
        v.box.classList.toggle("tiny", hh < 110);
      }
    });
    this.#edges();
  }
  /** Fades the ends of the toolbar behind which there are more buttons. */
  #edges(): void {
    const b = this.#ui.tools;
    b.classList.toggle("l", b.scrollLeft > 1);
    b.classList.toggle("r", b.scrollLeft + b.clientWidth < b.scrollWidth - 1);
  }

  /** Runs a call into the kernel. A trap there must not leave a dead page: the kernel is
   *  started again and every figure gets its last good state back. */
  #guard<R>(f: () => R): R | undefined {
    try {
      return f();
    } catch (e) {
      if (!(e instanceof WebAssembly.RuntimeError)) throw e;
      console.error("GeoPen kernel restarted after", e);
      const all = [...figures].flatMap((r) => r.deref() ?? []);
      restart();
      for (const g of all) if (g.#alive) g.#revive();
      return undefined;
    }
  }
  #revive(): void {
    // The old object belongs to memory that no longer exists, so it must not free anything.
    (this.#fig as unknown as { __destroy_into_raw(): number }).__destroy_into_raw();
    this.#fig = new Figure();
    this.#views.forEach((v, i) => v.w && this.#fig.resize(i, v.w, v.h));
    if (this.#good) this.#fig.load(this.#good), this.#fig.forget();
    this.#fig.dark(this.#dark);
    this.#fig.readOnly(this.readOnly);
    this.#pointers.clear();
    this.#sync();
  }

  // ------------------------------------------------------------------ attributes

  get readOnly(): boolean {
    return this.hasAttribute("readonly");
  }
  set readOnly(on: boolean) {
    this.toggleAttribute("readonly", !!on);
  }
  #off(name: string): boolean {
    return /^(off|false|no|0)$/i.test(this.getAttribute(name) ?? "");
  }
  #shown(name: string): boolean {
    return this.hasAttribute(name) ? !this.#off(name) : !this.readOnly;
  }

  #configure(only?: string): void {
    const on = (n: string) => !only || only === n;
    if (on("lang")) {
      const wish = this.getAttribute("lang") ?? (this.closest("[lang]") ?? document.documentElement).getAttribute("lang");
      this.#lang = pickLang([...(wish ? [wish] : []), ...navigator.languages]);
      this.#t = translator(this.#lang);
      this.#relabel();
    }
    if (on("theme")) {
      const th = this.getAttribute("theme");
      this.#dark = th === "dark" || (th === "auto" && !!this.#darkQuery?.matches);
      this.classList.toggle("dark", this.#dark);
      this.#fig.dark(this.#dark);
    }
    if (on("readonly")) {
      this.#fig.readOnly(this.readOnly);
      // Readers may take back their own steps, but not those of the author.
      if (only && this.readOnly) this.#fig.forget(), this.#cancel?.();
      if (only) this.#showRows();
    }
    if (on("view")) {
      const v = (this.getAttribute("view") ?? "").toLowerCase();
      if (v === "2d" || v === "3d" || v === "split") this.#setLayout(v);
      else if (!only) this.#setLayout("2d");
    }
    if (on("axes") || on("grid")) this.#lines(only);
    if (on("toolbar")) {
      const own = parseTools(this.getAttribute("toolbar") ?? "");
      this.#own = own.length ? own : undefined;
      this.#ui.tools.replaceChildren();
      this.#showTools();
    }
    if (on("steps") && (only || this.hasAttribute("steps"))) {
      this.#stepping = this.hasAttribute("steps") && !this.#off("steps");
      if (!this.#stepping) this.#stopSteps(), this.#fig.step(undefined);
    }
    this.#ui.top.hidden = !this.#shown("toolbar");
    this.#ui.panel.hidden = !this.#shown("panel") || !this.#panelOpen;
    this.#ui.list.hidden = !this.#shown("panel");
    this.#ui.cmd.parentElement!.hidden = this.readOnly;
    this.#views.forEach((v) => {
      v.box.querySelectorAll<HTMLElement>(".corner").forEach((c) => (c.hidden = this.#off("controls")));
      // Pages must stay scrollable with a finger on a figure that is only looked at.
      v.canvas.style.touchAction = this.readOnly ? "pan-y pinch-zoom" : "none";
    });
    this.#sync();
    this.#showState();
  }
  /** The attributes `axes` and `grid`, which also hold for a drawing that is loaded. */
  #lines(only?: string): void {
    for (const k of ["axes", "grid"] as const) {
      if (this.hasAttribute(k) || only === k) this.#change({ [k]: !this.#off(k), [k + "3"]: !this.#off(k) });
    }
  }

  // ------------------------------------------------------------------ public interface

  get layout(): Layout {
    return this.#early.layout ?? this.#layout;
  }
  set layout(v: Layout) {
    if (!["2d", "3d", "split"].includes(v)) return;
    if (!this.#begun) this.#early.layout = v;
    if (!this.#alive) return;
    this.#setLayout(v);
    this.#sync();
  }
  get tool(): string {
    return this.#state?.tool ?? this.#early.tool ?? "move";
  }
  set tool(id: string) {
    if (!this.#begun) this.#early.tool = id;
    if (!this.#alive) return;
    this.#fig.tool(id);
    this.#sync();
  }
  get settings(): Settings {
    return this.#state?.settings ?? { ...DEFAULTS, ...this.#early.settings };
  }
  set settings(s: Partial<Settings>) {
    if (!this.#begun) this.#early.settings = { ...this.#early.settings, ...s };
    if (this.#alive) this.#change(s);
  }
  #change(s: Partial<Settings>): void {
    this.#fig.settings(JSON.stringify(s));
    this.#sync();
  }
  /** Everything in the drawing. */
  get objects(): readonly ObjectInfo[] {
    return this.#objects;
  }

  /** Runs commands, one per line (`;` also separates). Returns the names of the new objects.
   *  `//` starts a comment. */
  run(text: string): string[] {
    const ids: number[] = [];
    try {
      for (const line of splitCommands(text)) ids.push(...this.#free(() => this.#try(() => this.#fig.command(line))));
    } finally {
      this.#sync();
    }
    return ids.flatMap((i) => this.#objects.find((o) => o.id === i)?.name ?? []);
  }
  /** Coordinates of a point or vector, the number, or the angle in radians. `at` is for functions: `value("f", 2)`. */
  value(name: string, at?: number): number | boolean | number[] | undefined {
    const id = this.#fig.find(name);
    if (id !== undefined && at !== undefined) return this.#fig.compute(id, at);
    const v = id === undefined ? undefined : this.#fig.numbers(id);
    if (v && this.#objects.find((o) => o.id === id)?.kind === "boolean") return !!v[0];
    return v && (v.length === 1 ? v[0] : [...v]);
  }
  /** The exact value of a number or a point as text, `√2` for 1.41, or undefined if there is no short formula for it
   *  or the decimal number is exact already. */
  exact(name: string): string | undefined {
    const id = this.#fig.find(name);
    return id === undefined ? undefined : this.#guard(() => this.#fig.exact(id));
  }
  /** Everything that `Study(f)` has found, or undefined if there is no table at the moment. */
  study(name: string): Study | undefined {
    const text = this.#fig.study(this.#fig.find(name) ?? 0);
    return text === undefined ? undefined : (JSON.parse(text) as Study);
  }
  /** The table of variation as a picture. Without `paper`, it is transparent. */
  studySvg(name: string, ink = "#000", paper?: string): string | undefined {
    return this.#fig.studySvg(this.#fig.find(name) ?? 0, ink, paper);
  }
  /** The table of variation for LaTeX documents that use the package `tkz-tab`. */
  studyTikz(name: string): string | undefined {
    return this.#fig.studyTikz(this.#fig.find(name) ?? 0);
  }
  /** Moves a free point or changes a free number. */
  set(name: string, value: number | boolean | readonly number[]): boolean {
    const id = this.#fig.find(name);
    if (id === undefined) return false;
    const [x = 0, y = 0, z = 0] = typeof value === "object" ? value : [Number(value)];
    const ok = !!this.#guard(() => this.#fig.set(id, x, y, z, true));
    this.#sync();
    return ok;
  }
  /** Changes the look: `{ color: "#c62828", fill: 0.3, visible: false, label: "value" … }`. */
  setStyle(names: string | readonly string[], patch: Partial<Pick<ObjectInfo, "color" | "fill" | "width" | "size" | "dash" | "visible" | "label" | "caption" | "fixed" | "ticks" | "trace" | "range" | "when">>): void {
    const ids = new Uint32Array([names].flat().flatMap((n) => this.#fig.find(n as string) ?? []));
    const { when, ...look } = patch;
    try {
      if (when !== undefined) this.#free(() => this.#try(() => this.#fig.when(ids, when, true)));
      if (when === undefined || Object.keys(look).length) this.#fig.style(ids, JSON.stringify(look), when === undefined);
    } finally {
      this.#sync();
    }
  }
  select(names: readonly string[]): void {
    this.#fig.select(new Uint32Array(names.flatMap((n) => this.#fig.find(n) ?? [])));
    this.#sync();
  }
  delete(names: string | readonly string[]): void {
    this.#free(() => this.#fig.delete(new Uint32Array([names].flat().flatMap((n) => this.#fig.find(n as string) ?? []))));
    this.#sync();
  }
  undo(): boolean {
    const r = this.#fig.undo();
    this.#sync();
    return r;
  }
  redo(): boolean {
    const r = this.#fig.redo();
    this.#sync();
    return r;
  }
  clear(): void {
    this.#calm();
    this.#free(() => this.#fig.clear());
    this.#sync();
  }
  /** Shows all objects. */
  fit(): void {
    this.#fit(0);
    this.#fit(1);
    this.#sync();
  }
  #fit(view: number): void {
    // Sliders, check boxes and buttons must not cover the drawing.
    const box = this.#views[view]!.box;
    const buttons = box.classList.contains("short") ? 0 : box.querySelector<HTMLElement>(".corner:not(.up)")!.offsetWidth;
    const [a, b] = [box, this.#ui.low].map((e) => e.getBoundingClientRect()) as [DOMRect, DOMRect];
    const k = a.width / this.#views[view]!.w || 1;
    const over = b.height > 0 && b.left < a.right && b.right > a.left && b.top < a.bottom && b.bottom > a.top;
    this.#fig.fit(view, over ? (b.right - a.left) / k : 0, over ? (a.bottom - b.top) / k : 0, buttons && buttons + 10);
  }
  /** How long a unit is on the y-axis of the flat view, compared to the x-axis: 1 for geometry. */
  get ratio(): number {
    return this.#state?.ratio ?? 1;
  }
  set ratio(v: number) {
    this.#fig.ratio(v);
    this.#sync();
  }
  /** Direction of the spatial view in degrees. */
  look(yaw: number, pitch: number, smooth = false): void {
    this.#turn((yaw * Math.PI) / 180, (pitch * Math.PI) / 180, smooth);
  }
  /** Shows a flat object of the spatial view from the front. */
  face(name: string, smooth = false): boolean {
    const id = this.#fig.find(name);
    const v = id === undefined ? undefined : this.#fig.facing(id);
    if (v) this.#turn(v[0]!, v[1]!, smooth);
    return !!v;
  }
  #turn(yaw: number, pitch: number, smooth = true): void {
    const token = ++this.#turning;
    const { yaw: y, pitch: p } = this.#state!;
    if (!smooth || matchMedia("(prefers-reduced-motion: reduce)").matches) return this.#act(() => this.#fig.look(yaw, pitch));
    // The short way round
    const d = ((((yaw - y + Math.PI) % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI)) - Math.PI;
    const start = performance.now();
    const go = (now: number) => {
      if (this.#turning !== token || !this.#alive) return;
      const t = Math.min(1, Math.max(0, (now - start) / 350));
      const k = t * t * (3 - 2 * t);
      this.#act(() => this.#fig.look(t < 1 ? y + d * k : yaw, p + (pitch - p) * k));
      if (t < 1) requestAnimationFrame(go);
    };
    requestAnimationFrame(go);
  }

  /** How objects are related: `always` in every position that was tried, `now` in this one. */
  relations(names: readonly string[]): Relation[] {
    return JSON.parse(this.#fig.relations(new Uint32Array(names.flatMap((n) => this.#fig.find(n) ?? [])))) as Relation[];
  }
  /** Number of steps of the construction. */
  get steps(): number {
    return this.#state?.steps ?? 0;
  }
  /** Frameworks set the attribute this way. */
  set steps(v: unknown) {
    if (v === false || v === null || v === undefined) this.removeAttribute("steps");
    else this.setAttribute("steps", v === true ? "" : String(v));
  }
  /** The last step that is shown; `undefined` for the whole drawing. */
  get step(): number | undefined {
    return this.#state ? this.#state.step : this.#early.step;
  }
  set step(k: number | undefined) {
    if (!this.#begun) this.#early.step = k;
    if (!this.#alive) return;
    this.#fig.step(k === undefined ? undefined : Math.max(0, Math.round(k)));
    this.#sync();
  }
  /** The construction as JSON text. */
  save(): string {
    return this.#fig.save().replace('"version":1', `"version":1,"layout":"${this.#layout}"`);
  }
  load(data: string | object): void {
    const text = typeof data === "string" ? data : JSON.stringify(data);
    this.#asked++; // an address that still loads is out of date
    const fresh = !this.#state?.canUndo && !this.#objects.length;
    this.#try(() => this.#fig.load(text));
    this.#calm();
    if (fresh) this.#fig.forget(); // there was nothing to go back to
    this.#playing.clear();
    const layout = (JSON.parse(text) as { layout?: Layout }).layout;
    if (layout && !this.hasAttribute("view") && ["2d", "3d", "split"].includes(layout)) this.#setLayout(layout);
    this.#lines();
    this.#sync();
  }
  svg(view: "2d" | "3d" = this.#active ? "3d" : "2d"): string {
    return this.#fig.svg(view === "3d" ? 1 : 0);
  }
  /** The drawing for LaTeX documents that use the package `tikz`. */
  tikz(view: "2d" | "3d" = this.#active ? "3d" : "2d"): string {
    return this.#fig.tikz(view === "3d" ? 1 : 0);
  }
  async png(opt: { view?: "2d" | "3d"; scale?: number } = {}): Promise<Blob> {
    const i = (opt.view ?? (this.#active ? "3d" : "2d")) === "3d" ? 1 : 0;
    const v = this.#views[i]!;
    const [w, hh] = [v.w || 800, v.h || 600];
    // Browsers limit the size of a canvas.
    const k = Math.min(opt.scale ?? 2, 8000 / Math.max(w, hh));
    const c = h("canvas", { width: Math.round(w * k), height: Math.round(hh * k) });
    const ctx = c.getContext("2d")!;
    this.#paint(ctx, i, k, true, w, hh);
    return new Promise((ok, fail) => c.toBlob((b) => (b ? ok(b) : fail(new Error("PNG"))), "image/png"));
  }

  /** `readonly` is about people using the figure, not about the page that contains it. */
  #free<R>(f: () => R): R {
    if (!this.readOnly) return f();
    this.#fig.readOnly(false);
    try {
      return f();
    } finally {
      this.#fig.readOnly(true);
    }
  }
  #try<R>(f: () => R): R {
    let done = false;
    try {
      const r = this.#guard(() => {
        const r = f();
        done = true;
        return r;
      });
      if (!done) throw "crash|";
      return r as R;
    } catch (e) {
      throw typeof e === "string" ? this.#error(e) : e;
    }
  }
  #error(s: string): GeoPenError {
    const i = s.indexOf("|");
    const key = s.slice(0, i);
    let [d = "", example] = s.slice(i + 1).split("\u001f");
    // The kernel names kinds of objects in English.
    if (["type", "arguments", "condition"].includes(key)) d = d.replace(/\b[a-z]+\b/g, (k) => (this.#t("k." + k) === "k." + k ? k : this.#t("k." + k).toLowerCase()));
    return new GeoPenError(key, d, this.#t("e." + key, { d }) + (example ? this.#t(`e.${key}+`, { e: example }) : ""));
  }

  // ------------------------------------------------------------------ drawing

  /** Collects what changed in the kernel and updates the page. */
  #sync(): void {
    if (this.#alive) this.#touch(this.#fig.changes());
  }
  #touch(c: number): void {
    if (!this.#alive) return;
    const active = this.shadowRoot!.activeElement as HTMLButtonElement | null;
    if (c & VIEW2) this.#views[0]!.dirty = true;
    if (c & VIEW3) this.#views[1]!.dirty = true;
    if (c & (STATE | VIEW3)) this.#state = JSON.parse(this.#fig.state()) as State;
    if (c & OBJECTS) {
      this.#objects = JSON.parse(this.#fig.objects()) as ObjectInfo[];
      this.#good = this.#fig.save();
      if (this.#objects.length) this.#ui.views.querySelector(".fail")?.remove(); // there is something to show
      this.#showRows();
    } else if (c & VALUES) {
      this.#valueTimer ||= requestAnimationFrame(() => {
        this.#valueTimer = 0;
        this.#showValues();
      });
    }
    if (c & (STATE | OBJECTS)) this.#showState();
    if (active && (!active.isConnected || active.disabled)) this.#focus(); // the keys go on working
    if (c & (OBJECTS | VALUES)) this.dispatchEvent(new CustomEvent("change", { detail: { dragging: !(c & OBJECTS) } }));
    this.#draw();
  }
  #draw(): void {
    if (this.#frame || !this.#alive || !this.#seen || !this.isConnected) return;
    this.#frame = requestAnimationFrame((now) => {
      this.#frame = 0;
      this.#animate(now);
      this.#drawNow();
    });
  }
  #drawNow = (): void => {
    if (!this.#alive) return;
    this.#views.forEach((v, i) => {
      if (!v.dirty || v.box.hidden || !v.w) return;
      v.dirty = false;
      const k = (devicePixelRatio || 1) * zoomOf(v.canvas);
      const [w, hh] = [Math.round(v.w * k), Math.round(v.h * k)];
      if (v.canvas.width !== w || v.canvas.height !== hh) (v.canvas.width = w), (v.canvas.height = hh);
      this.#guard(() => this.#paint(v.ctx, i, k, false, v.w, v.h));
    });
  };
  #paint(ctx: CanvasRenderingContext2D, view: number, k: number, plain: boolean, w: number, hh: number): void {
    const ops = this.#fig.render(view, plain);
    const paper = this.#fig.paper();
    ctx.setTransform(k, 0, 0, k, 0, 0);
    ctx.globalAlpha = 1;
    ctx.fillStyle = "#" + paper.toString(16).padStart(6, "0");
    ctx.fillRect(0, 0, w, hh);
    paint(ctx, ops, this.#fig.texts(), paper);
  }

  // ------------------------------------------------------------------ building the page

  #build(): void {
    this.#built = true;
    const root = this.attachShadow({ mode: "open", delegatesFocus: false });

    const tools = h("div", { class: "tools", role: "toolbar", scroll: () => this.#edges() });
    tools.addEventListener("wheel", (e) => {
      if (tools.scrollWidth <= tools.clientWidth || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
      e.preventDefault();
      tools.scrollLeft += e.deltaY * (e.deltaMode ? 30 : 1);
    }, { passive: false });
    const undo = this.#button("undo", () => this.undo());
    const redo = this.#button("redo", () => this.redo());
    const style = this.#button("style", () => {
      this.#styleOpen = !this.#styleOpen;
      this.#showCard();
    });
    const list = this.#button("list", () => {
      this.#panelOpen = !this.#panelOpen;
      this.#configure("panel");
    });
    const layout = this.#button("flat", (e) => this.#layoutMenu(e.currentTarget as Element));
    layout.classList.add("drop");
    const menu = this.#button("menu", (e) => this.#mainMenu(e.currentTarget as Element));
    const top = h("div", { class: "top" }, list, h("span", { class: "sep" }), tools, h("span", { class: "sep" }), undo, redo, style, layout, menu);

    const cmd = h("input", {
      type: "text", autocomplete: "off", autocapitalize: "off", autocorrect: "off", spellcheck: "false", enterkeyhint: "go", role: "combobox",
      "aria-autocomplete": "list", "aria-expanded": "false", "aria-controls": "sugg",
      keydown: (e: KeyboardEvent) => this.#cmdKey(e), input: () => this.#suggest(),
      // The field has one line, so several are joined in a way that can be read again.
      paste: (e: ClipboardEvent) => {
        const text = e.clipboardData?.getData("text/plain") ?? "";
        if (!text.trim().includes("\n")) return;
        e.preventDefault();
        cmd.setRangeText(splitCommands(text).join("; "), cmd.selectionStart ?? 0, cmd.selectionEnd ?? 0, "end");
      }, blur: () => setTimeout(() => this.#suggest(false), 150),
    });
    const err = h("div", { class: "err", role: "alert" });
    const sugg = h("div", { class: "sugg", id: "sugg", role: "listbox" });
    sugg.hidden = true;
    const rows = h("div", { class: "rows", role: "list" });
    const panel = h("section", { class: "panel" }, rows, h("div", { class: "cmd" }, sugg, cmd, err));

    const views = h("div", { class: "views" });
    const hint = h("div", { class: "hint", role: "status" });
    const sliders = h("div", { class: "sliders" });
    const steps = h("div", { class: "steps", role: "group", "data-label": "steps" });
    steps.hidden = true;
    const low = h("div", { class: "low" }, sliders, steps);
    const facts = h("div", { class: "pop facts", role: "status" });
    facts.hidden = true;
    const tips = h("div", { class: "tips" }, hint, facts);
    const card = h("div", { class: "pop card", role: "dialog" });
    const ask = h("div", { class: "pop ask", role: "dialog" });
    const sheet = h("div", { class: "pop sheet", role: "dialog" });
    const study = h("div", { class: "pop study", role: "dialog", tabindex: "-1" });
    card.hidden = ask.hidden = sheet.hidden = study.hidden = true;
    const main = h("div", { class: "main" }, panel, views, card, sheet, study, ask);
    const all = h("div", { class: "root", keydown: (e: KeyboardEvent) => this.#key(e), pointerdown: (e: Event) => this.#outside(e) }, top, main, h("div", { class: "sr said", role: "status" }));
    // Safari gives buttons and sliders no focus when they are clicked, and the keys would be lost.
    all.addEventListener("click", (e) => {
      const el = (e.composedPath()[0] as Element).closest<HTMLElement>("button, input");
      if (el && root.activeElement !== el) el.focus({ preventScroll: true });
    }, true);
    // A label around the figure would take every click for its own field.
    all.addEventListener("click", (e) => {
      if (this.closest("label") && !(e.composedPath()[0] as Element).closest("label, input, select, textarea")) e.preventDefault();
    });
    // Inside something that can be dragged, or in the middle of selected text, a press here moves things in here.
    all.addEventListener("mousedown", () => {
      const stay = (e: Event) => e.preventDefault();
      addEventListener("dragstart", stay, true);
      addEventListener("mouseup", () => removeEventListener("dragstart", stay, true), { capture: true, once: true });
    });
    // From outside, the target of these events is the figure, so the page takes typing for its shortcuts.
    for (const k of ["keydown", "keypress", "keyup"] as const) {
      root.addEventListener(k, (e) => {
        const el = e.composedPath()[0] as Element;
        if (el.matches("textarea, select, input:not([type=range], [type=checkbox], [type=color])") && !["Tab", "Escape"].includes((e as KeyboardEvent).key)) e.stopPropagation();
      });
    }
    root.append(all);
    this.#ui = { root: all, top, tools, undo, redo, main, panel, rows, cmd, err, sugg, views, tips, hint, card, ask, sliders, steps, low, facts, sheet, study, layout, list, style };

    for (const i of [0, 1] as const) {
      const canvas = h("canvas", { tabindex: "0", role: "application" });
      const zoom = (k: number) => () => {
        const v = this.#views[i]!;
        this.#fig.zoom(i, v.w / 2, v.h / 2, k);
        this.#sync();
      };
      const act = (f: () => void) => () => {
        f();
        this.#sync();
      };
      const corner = h("div", { class: "corner" },
        this.#button("plus", zoom(1.4), "zoomIn"), this.#button("minus", zoom(1 / 1.4), "zoomOut"),
        this.#button("fit", act(() => this.#fit(i))), this.#button("home", act(() => this.#fig.home(i))));
      const up = h("div", { class: "corner up" });
      if (i) up.append(this.#button("views", (e) => this.#viewMenu(e.currentTarget as Element)));
      const perspective = i ? this.#button("perspective", () => (this.settings = { perspective: !this.settings.perspective })) : undefined;
      if (perspective) up.append(perspective);
      const box = h("div", { class: "view" }, canvas, up, corner);
      views.append(box);
      const ctx = canvas.getContext("2d");
      if (!ctx) throw new Error("canvas");
      ctx.font = `15px ${FONT}`;
      this.#views.push({ box, canvas, ctx, w: 0, h: 0, dirty: true, ...(perspective && { perspective }) });
      this.#listen(canvas, i);
    }
    this.#views[0]!.box.append(tips, low);
    this.#relabel();
  }

  /** Icon button. `name` is also the key of its label. */
  #button(name: string, click: (e: MouseEvent) => void, key = name): HTMLButtonElement {
    return h("button", { type: "button", class: "b", "data-key": key, click }, icon(name));
  }
  #name(box: Element): void {
    box.querySelectorAll<HTMLElement>("[data-key]").forEach((b) => {
      const s = this.#t(b.dataset["key"]!).split("|")[0]!;
      b.title = s;
      b.setAttribute("aria-label", s);
    });
  }
  #relabel(): void {
    this.#ui.root.lang = this.#lang;
    this.#name(this.#ui.root);
    this.#ui.cmd.placeholder = this.#t("input");
    this.#ui.cmd.setAttribute("aria-label", this.#t("input"));
    this.#ui.rows.setAttribute("aria-label", this.#t("list"));
    this.#ui.sugg.setAttribute("aria-label", this.#t("commands"));
    this.#ui.steps.setAttribute("aria-label", this.#t("steps"));
    this.#ui.steps.replaceChildren();
    this.#factsKey = "";
    this.#rows.clear();
    this.#ui.rows.replaceChildren();
    this.#ui.sheet.replaceChildren();
    this.#studyNow = "";
    this.#ui.tools.replaceChildren();
    if (this.#alive) {
      this.#showRows();
      this.#showState();
      this.#showCard();
    }
  }

  // ------------------------------------------------------------------ toolbar and menus

  #own?: Group[];
  get #groups(): Group[] {
    return this.#own ?? (this.#active ? SPACE : FLAT);
  }
  #setLayout(v: Layout): void {
    this.#layout = v;
    this.#views[0]!.box.hidden = v === "3d";
    this.#views[1]!.box.hidden = v === "2d";
    if (v !== "split") this.#activate(v === "3d" ? 1 : 0);
    this.#ui.layout.replaceChildren(icon(v === "2d" ? "flat" : v === "3d" ? "space" : "split"));
    this.#resize();
    this.#views.forEach((b) => (b.dirty = true));
    this.#draw();
  }
  #activate(i: 0 | 1): void {
    this.#views[i]!.box.append(this.#ui.tips, this.#ui.low);
    if (this.#active === i && this.#ui.tools.childElementCount) return;
    this.#active = i;
    if (this.#state && !this.#groups.some((g) => g.tools.includes(this.tool))) this.#fig.tool("move");
    this.#ui.tools.replaceChildren();
    if (this.#state) this.#showTools();
  }
  #showTools(): void {
    const box = this.#ui.tools;
    if (!box.childElementCount) {
      for (const g of this.#groups) {
        const b = h("button", { type: "button", class: "b" + (g.tools.length > 1 ? " drop" : ""), "data-group": g.id, click: (e: Event) => this.#pickGroup(g, e.currentTarget as Element) });
        if (g.tools.length > 1) b.setAttribute("aria-haspopup", "menu");
        box.append(b);
      }
      this.#edges();
    }
    for (const g of this.#groups) {
      const b = box.querySelector<HTMLElement>(`[data-group=${g.id}]`)!;
      const on = g.tools.includes(this.tool);
      if (on) this.#chosen[g.id] = this.tool;
      const tool = g.tools.includes(this.#chosen[g.id] ?? "") ? this.#chosen[g.id]! : g.tools[0]!;
      if (b.dataset["tool"] !== tool) {
        b.dataset["tool"] = tool;
        b.replaceChildren(icon(tool));
      }
      const label = `${this.#t("g." + g.id.replace(/-.*/, ""))}: ${this.#t(tool).split("|")[0]}`;
      b.title = g.tools.length > 1 ? label : this.#t(tool).split("|")[0]!;
      b.setAttribute("aria-label", b.title);
      b.setAttribute("aria-pressed", String(on));
    }
  }
  #pickGroup(g: Group, b: Element): void {
    const again = this.#pop?.from === b;
    this.#close();
    const tool = (b as HTMLElement).dataset["tool"]!;
    if (!FORMS.includes(tool)) this.tool = tool;
    else if (g.tools.length < 2) return this.#newForm(tool);
    if (g.tools.length < 2 || again) return;
    this.#menu(b, g.tools.map((t) => ({
      icon: t, label: this.#t(t).split("|")[0]!, on: this.tool === t,
      run: () => {
        this.#chosen[g.id] = t;
        if (FORMS.includes(t)) {
          this.#showTools();
          this.#newForm(t);
        } else {
          this.tool = t;
          this.#focus();
        }
      },
    })));
  }
  #focus(): void {
    this.#views[this.#active]!.canvas.focus({ preventScroll: true });
  }

  /** A menu below an element or at a position. */
  #menu(at: Element | { x: number; y: number }, items: (null | { icon?: string; label: string | Node; on?: boolean; run?: () => void; more?: Node })[]): void {
    this.#close();
    // A menu may only hold things to choose. With fields in it, it is a small dialog.
    const form = items.some((i) => i?.more);
    const leave = (e: FocusEvent | KeyboardEvent) => {
      // Tab leads out of the menu, also from its button.
      if ("key" in e) {
        // From the first button of the page it leads out of the page, and no element gets the focus.
        if (e.key === "Tab") setTimeout(() => this.#pop?.el === el && !el.contains(this.shadowRoot!.activeElement) && this.#close());
        return;
      }
      const to = e.relatedTarget as Node | null;
      if (to && to !== at && !el.contains(to)) this.#close();
    };
    const el = h("div", { class: "pop menu", tabindex: "-1", role: form ? "dialog" : "menu", "aria-label": at instanceof Element ? at.getAttribute("aria-label") : null, keydown: (e: KeyboardEvent) => {
      if ((e.target as Element).matches("input, select")) {
        // The arrows belong to the field, but Escape closes the menu from there, too.
        if (e.key === "Escape" && this.#close()) e.preventDefault();
        return;
      }
      const all = [...el.querySelectorAll<HTMLElement>("button")];
      const i = all.indexOf(this.shadowRoot!.activeElement as HTMLElement);
      const d = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
      if (d) {
        all[(i + d + all.length) % all.length]?.focus();
        e.preventDefault();
      }
    }, focusout: leave });
    for (const it of items) {
      if (!it) {
        el.append(h("hr"));
        continue;
      }
      const lead = it.icon ? icon(it.icon) : h("span", { class: "tick" });
      if (it.on && !it.icon) lead.replaceChildren(icon("check"));
      if (it.run) {
        el.append(h("button", {
          type: "button", class: it.icon ? "item pick" : "item", role: form ? null : it.on === undefined ? "menuitem" : it.icon ? "menuitemradio" : "menuitemcheckbox",
          [form ? "aria-pressed" : "aria-checked"]: it.on === undefined ? null : String(it.on),
          click: () => {
            this.#close();
            it.run!();
          },
        }, lead, it.label));
      } else el.append(h("label", { class: "item wide" }, it.label, it.more));
    }
    this.#ui.root.append(el);
    const from = at instanceof Element ? at : null;
    const keys = !!from?.matches(":focus-visible");
    // Safari does not focus a button that is clicked, and Tab has to start there.
    if (from instanceof HTMLElement && this.shadowRoot!.activeElement !== from) from.focus({ preventScroll: true });
    this.#pop = { el, from, leave };
    from?.setAttribute("aria-expanded", "true");
    for (const k of ["focusout", "keydown"]) from?.addEventListener(k, leave as EventListener);
    const R = this.#ui.root.getBoundingClientRect();
    const k = R.width / this.#ui.root.offsetWidth || 1; // the page may be scaled
    const r = from?.getBoundingClientRect();
    const [W, H, w] = [R.width / k - 8, R.height / k - 8, el.offsetWidth];
    let [x, y] = r ? [(r.left - R.left) / k, (r.bottom - R.top) / k + 4] : [(at as { x: number }).x, (at as { y: number }).y];
    if (r && y + el.offsetHeight > H) {
      // Never over its button, where the second press of a double click would choose something.
      const right = (r.right - R.left) / k + 4;
      if (right + w <= W) x = right;
      else if (x - w - 4 >= 8) x -= w + 4;
      else el.style.maxHeight = Math.max(H - y, 120) + "px";
    }
    el.style.left = Math.max(8, Math.min(x, W - w)) + "px";
    el.style.top = Math.max(8, Math.min(y, H - el.offsetHeight)) + "px";
    if (keys) el.querySelector<HTMLElement>("button")?.focus();
  }
  #close(): boolean {
    const p = this.#pop;
    if (!p) return false;
    this.#pop = undefined;
    p.from?.setAttribute("aria-expanded", "false");
    for (const k of ["focusout", "keydown"]) p.from?.removeEventListener(k, p.leave as EventListener);
    const inside = p.el.contains(this.shadowRoot!.activeElement);
    p.el.remove();
    if (inside) p.from?.isConnected ? (p.from as HTMLElement).focus({ preventScroll: true }) : this.#focus();
    return true;
  }
  #outside(e: Event): void {
    const path = e.composedPath();
    if (this.#pop && !path.includes(this.#pop.el) && !(this.#pop.from && path.includes(this.#pop.from))) this.#close();
  }

  #layoutMenu(b: Element): void {
    if (this.#pop?.from === b) return void this.#close();
    this.#menu(b, (["2d", "3d", "split"] as const).map((v) => ({
      icon: { "2d": "flat", "3d": "space", split: "split" }[v], label: this.#t({ "2d": "flat", "3d": "space", split: "split" }[v]), on: this.#layout === v, run: () => (this.layout = v),
    })));
  }
  #viewMenu(b: Element): void {
    if (this.#pop?.from === b) return void this.#close();
    const go = (yaw: number, pitch: number) => () => this.look(yaw, pitch, true);
    this.#menu(b, [
      { label: this.#t("v.std"), run: go(30, 20) }, { label: this.#t("v.top"), run: go(-90, 90) },
      { label: this.#t("v.front"), run: go(-90, 0) }, { label: this.#t("v.side"), run: go(0, 0) },
    ]);
  }
  #mainMenu(b: Element): void {
    if (this.#pop?.from === b) return void this.#close();
    const t = this.#t;
    const s = this.settings;
    const name = "geopen";
    const [ax, gr] = this.#active ? (["axes3", "grid3"] as const) : (["axes", "grid"] as const);
    const range = (key: "digits" | "font", min: number, max: number) =>
      h("input", { type: "number", min, max, value: s[key], change: (e: Event) => {
        const i = e.target as HTMLInputElement;
        if (i.value) this.settings = { [key]: +i.value };
        i.value = String(this.settings[key]); // the kernel knows the limits
      } });
    const lang = h("select", { class: "lang", change: (e: Event) => {
      this.setAttribute("lang", (e.target as HTMLSelectElement).value);
      // The menu itself in the new language
      this.#close();
      this.#mainMenu(b);
      this.#pop?.el.querySelector<HTMLElement>(".lang")?.focus();
    } },
      ...Object.entries(LANGS).map(([k, l]) => h("option", { value: k, selected: k === this.#lang }, l.name)));
    this.#menu(b, [
      ...(this.readOnly ? [] : [{ label: t("new"), run: () => this.clear() }, { label: t("open"), run: () => this.#open() }]),
      { label: t("save"), run: () => saveFile(name + ".json", new Blob([this.save()], { type: "application/json" })) },
      { label: t("png"), run: () => void this.png({ scale: 3 }).then((x) => saveFile(name + ".png", x)) },
      { label: t("svg"), run: () => saveFile(name + ".svg", new Blob([this.svg()], { type: "image/svg+xml" })) },
      { label: t("tikz"), run: () => saveFile(name + ".tex", new Blob([this.tikz()], { type: "text/x-tex" })) },
      { label: t("embed"), run: () => void copy(this.embedCode(), this.#ui.root).then((ok) => ok && this.#say(t("copied"))) },
      null,
      { label: t("axes"), on: s[ax], run: () => (this.settings = { [ax]: !s[ax] }) },
      { label: t("grid"), on: s[gr], run: () => (this.settings = { [gr]: !s[gr] }) },
      { label: t("snap"), on: s.snap, run: () => (this.settings = { snap: !s.snap }) },
      { label: t("theme"), on: this.#dark, run: () => this.setAttribute("theme", this.#dark ? "light" : "dark") },
      { label: t("steps"), on: this.#stepping, run: () => this.#showStepping(!this.#stepping) },
      ...(this.#state!.traces ? [{ label: t("clearTraces"), run: () => this.#act(() => this.#fig.clearTraces()) }] : []),
      ...(this.#active ? [] : [{ label: t("ratio"), more: this.#ratios() }]),
      { label: t("digits"), more: range("digits", 0, 12) },
      { label: t("font"), more: range("font", 8, 48) },
      { label: t("language"), more: lang },
      null,
      { label: t("help"), run: () => this.#help() },
    ]);
  }
  /** Choice of how many units of y are as long as one of x */
  #ratios(): HTMLSelectElement {
    const now = this.ratio;
    const all = [10, 5, 2, 1, 1 / 2, 1 / 5, 1 / 10, 1 / 20, 1 / 50, 1 / 100].filter((v) => Math.abs(v / now - 1) > 1e-6).concat(now).sort((a, b) => b - a);
    const short = (v: number) => String(Number(v.toPrecision(3)));
    const el = h("select", { class: "ratio", change: () => (this.ratio = Number(el.value)) },
      ...all.map((v) => h("option", { value: v, selected: v === now }, v > 1 ? `${short(v)} : 1` : `1 : ${short(1 / v)}`)));
    return el;
  }
  /** HTML that shows this drawing on another page. */
  embedCode(): string {
    const json = this.save().replace(/</g, "\\u003c");
    return `<script type="module" src="${import.meta.url.split("?")[0]}"></script>\n<geo-pen readonly style="height: 420px"><script type="application/json">${json}</script></geo-pen>`;
  }
  #open(): void {
    const f = h("input", { type: "file", accept: ".json,application/json", change: () => {
      void f.files?.[0]?.text().then((s) => this.load(s)).catch((e: unknown) => this.#say(e instanceof Error ? e.message : String(e)));
    } });
    f.click();
  }
  #help(): void {
    this.#form(this.#t("help"), [], () => {}, this.#t("keys"));
  }

  #say(text: string): void {
    this.#ui.root.querySelector(".toast")?.remove();
    clearTimeout(this.#toast);
    const el = h("div", { class: "toast", "aria-hidden": "true" }, text);
    this.#ui.root.append(el);
    // Screen readers only tell what changes in a place that they know already.
    const said = this.#ui.root.querySelector(".said")!;
    said.textContent = text;
    this.#toast = setTimeout(() => (el.remove(), (said.textContent = "")), 3000);
  }

  // ------------------------------------------------------------------ forms

  /** Closes the form that is open. */
  #cancel?: () => void;
  /** Small form over the drawing. `submit` may throw a text to show. */
  #form(title: string, fields: { key: string; label?: string; value: string; long?: boolean }[], submit: (v: Record<string, string>) => void, note?: string, cancel?: () => void): void {
    // Only the question of a tool can be cancelled. Any other form ends that question.
    if (!cancel && this.#state?.ask) this.#act(() => this.#fig.escape());
    const box = this.#ui.ask;
    const err = h("div", { class: "err", role: "alert" });
    const done = () => {
      const inside = box.contains(this.shadowRoot!.activeElement);
      this.#cancel = undefined;
      box.hidden = true;
      box.replaceChildren();
      if (inside) this.#focus();
    };
    const inputs = fields.map((f) => {
      const el = f.long ? h("textarea", { rows: 3, "aria-label": f.label ?? title }) : h("input", { type: "text", autocomplete: "off", autocapitalize: "off", spellcheck: "false", "aria-label": f.label ?? title });
      el.value = f.value;
      if (fields.length === 1 && f.label && !f.label.endsWith("=")) el.placeholder = f.label;
      return el;
    });
    const go = () => {
      try {
        submit(Object.fromEntries(fields.map((f, i) => [f.key, inputs[i]!.value])));
        done();
      } catch (e) {
        err.textContent = e instanceof Error ? e.message : String(e);
        inputs[0]?.focus();
      }
      this.#sync();
    };
    const stop = () => {
      done();
      cancel?.();
    };
    this.#cancel = stop;
    box.setAttribute("aria-label", title);
    box.replaceChildren(
      h("label", {}, title),
      ...inputs.map((el, i) => (fields.length > 1 || fields[i]!.label?.endsWith("=") ? h("div", { class: "field" }, h("span", {}, fields[i]!.label ?? ""), el) : el)),
      ...(note ? [h("small", { style: "white-space:pre-line" }, note)] : []), err,
      h("div", { class: "acts" }, fields.length ? h("button", { type: "button", class: "btn", click: stop }, this.#t("cancel")) : null, h("button", { type: "button", class: "btn go", click: go }, this.#t("ok"))),
    );
    box.onkeydown = (e) => {
      e.stopPropagation();
      if (e.key === "Escape") e.preventDefault(), stop();
      else if (e.key === "Enter" && !e.isComposing && !(e.target instanceof HTMLTextAreaElement && e.shiftKey) && (e.target as Element).localName !== "button") {
        e.preventDefault();
        go();
      }
    };
    box.hidden = false;
    const first = inputs[0] ?? box.querySelector<HTMLElement>(".go");
    first?.focus();
    if (first instanceof HTMLInputElement) first.select();
  }
  /** Shows the question the current tool has. */
  #showAsk(): void {
    const s = this.#state!;
    const key = s.ask ? `${s.tool}:${s.ask}` : "";
    if (key === this.#askKey) return;
    this.#askKey = key;
    if (!s.ask) {
      const inside = this.#ui.ask.contains(this.shadowRoot!.activeElement);
      this.#cancel = undefined;
      this.#ui.ask.hidden = true;
      if (inside) this.#focus();
      return;
    }
    const text = s.ask === "text";
    this.#form(this.#t(s.tool.endsWith("Sum") ? "ask.bars" : "ask." + s.ask), [{ key: "v", value: s.default ?? "", long: text }], ({ v }) => this.#try(() => this.#fig.answer(text ? v! : point(v!))),
      text ? this.#t("ask.textHint") : undefined, () => {
        this.#fig.escape();
        this.#sync();
      });
  }
  #newForm(tool: string): void {
    if (tool === "checkbox") this.#newCheck();
    else if (tool === "function") this.#newFunction();
    else if (tool === "table") this.#openTable(this.#state!.selected.filter((i) => this.#nameOf(i)?.graph));
    else this.#newSlider();
  }
  #newFunction(): void {
    const free = (n: string) => this.#fig.find(n) === undefined;
    let name = ["f", "g", "h", "p", "q", "r"].find(free);
    for (let i = 1; !name; i++) if (free("f_" + i)) name = "f_" + i;
    this.#form(this.#t("function").split("|")[0]!, [{ key: "v", label: `${name}(x) =`, value: "" }], ({ v }) => {
      const s = point(v!.trim());
      if (!s) return;
      // Somebody may write y = x^2 as well.
      this.run(/(^|[^<>!=:])=/.test(s) ? s : `${name}(x) = ${s}`);
    }, this.#t("function.how"));
  }
  /** A box that shows and hides the selected objects */
  #newCheck(): void {
    const t = this.#t;
    const list = this.#state!.selected.flatMap((i) => this.#nameOf(i) ?? []).filter((o) => o.kind !== "boolean");
    this.#form(t("checkbox").split("|")[0]!, [{ key: "caption", label: t("caption"), value: "" }], ({ caption }) => {
      const [id] = this.#try(() => this.#fig.command("true"));
      this.#fig.style(new Uint32Array([id!]), JSON.stringify({ caption: caption!.trim() }), false);
      this.#touch(OBJECTS);
      const name = this.#nameOf(id!)!.name;
      // Conditions that exist stay.
      for (const o of list) this.#try(() => this.#fig.when(new Uint32Array([o.id]), o.when ? `(${o.when}) && ${name}` : name, false));
    }, list.length ? t("checkbox.for", { d: list.map((o) => o.name).join(", ") }) : t("checkbox.none"));
  }
  #newSlider(): void {
    const t = this.#t;
    this.#form(t("slider").split("|")[0]!, [
      { key: "name", label: t("name"), value: "" }, { key: "value", label: t("value"), value: "1" },
      { key: "min", label: t("min"), value: "-5" }, { key: "max", label: t("max"), value: "5" }, { key: "step", label: t("step"), value: "0.1" },
    ], (v) => {
      const angle = Object.values(v).some((x) => x.includes("°"));
      const num = (s: string) => {
        const x = Number(s.replace("°", "").replace(",", ".").trim());
        if (!Number.isFinite(x) || !s.trim()) throw this.#error("syntax|" + s);
        return angle ? (x * Math.PI) / 180 : x;
      };
      const range = [num(v["min"]!), num(v["max"]!), num(v["step"]!)];
      if (range[0]! >= range[1]! || range[2]! <= 0) throw this.#error(`syntax|${v["min"]} < ${v["max"]}`);
      num(v["value"]!);
      const def = v["value"]!.replace(",", ".").replace("°", "") + (angle ? "°" : "");
      const [id] = this.#try(() => this.#fig.command((v["name"]!.trim() ? v["name"]!.trim() + " = " : "") + def));
      this.#fig.style(new Uint32Array([id!]), JSON.stringify({ range }), false);
    });
  }

  // ------------------------------------------------------------------ state

  #showState(): void {
    const s = this.#state!;
    this.#ui.undo.disabled = !s.canUndo;
    this.#ui.redo.disabled = !s.canRedo;
    this.#ui.list.setAttribute("aria-pressed", String(!this.#ui.panel.hidden));
    this.#showTools();
    this.#showAsk();
    const sel = new Set(s.selected);
    this.#rows.forEach((r, id) => {
      r.el.classList.toggle("sel", sel.has(id));
      r.el.querySelector(".txt")?.setAttribute("aria-pressed", String(sel.has(id)));
      if (sel.has(id) && s.selected.length === 1 && !r.el.matches(":hover")) this.#reveal(r.el);
    });
    const [name, what] = this.#t(s.tool).split("|") as [string, string];
    this.#ui.hint.replaceChildren();
    if (s.tool !== "move") {
      this.#ui.hint.append(h("b", {}, name), " ", h("span", {}, what));
      if (s.canFinish) this.#ui.hint.append(h("button", { type: "button", click: () => this.#act(() => this.#fig.finish()) }, this.#t("finish")));
    } else if (this.#active && s.vertical) this.#ui.hint.append(h("b", {}, "↕ " + this.#t("vertical")));
    this.#views[1]!.perspective?.setAttribute("aria-pressed", String(s.settings.perspective));
    this.#views.forEach((v, i) => v.canvas.setAttribute("aria-label", `${this.#t(i ? "drawing3" : "drawing2")}. ${this.#t("many", { n: this.#objects.length })}`));
    this.#showCard();
    this.#showSliders();
    this.#showSteps();
    this.#showFacts();
    if (s.notice !== this.#notice) {
      this.#notice = s.notice ?? "";
      if (s.notice) this.#say(this.#error(s.notice).message);
    }
  }

  /** Scrolls the list to a row, but never the page. */
  #reveal(row: HTMLElement, again = true): void {
    const [b, e] = [this.#ui.rows.getBoundingClientRect(), row.getBoundingClientRect()];
    const k = b.height / this.#ui.rows.offsetHeight || 1;
    const d = e.top < b.top ? e.top - b.top : Math.max(0, e.bottom - b.bottom);
    if (!d) return;
    this.#ui.rows.scrollTop += d / k;
    // Rows get their real height when they come into sight.
    if (again) requestAnimationFrame(() => this.#reveal(row, false));
  }

  // ------------------------------------------------------------------ comparing

  #showFacts(): void {
    const box = this.#ui.facts;
    const s = this.#state!;
    box.hidden = s.tool !== "relation" || s.selected.length < 2;
    if (box.hidden) return void (this.#factsKey = "");
    const text = this.#fig.relations(new Uint32Array(s.selected));
    const key = s.selected.join() + text;
    if (key === this.#factsKey) return;
    this.#factsKey = key;
    const all = JSON.parse(text) as Relation[];
    const line = (cls: string, sign: string, title: string, f: (r: Relation) => boolean) => {
      const hits = all.filter(f).map((r) => this.#t("r." + r.key, { d: r.detail }));
      return hits.length ? h("p", { class: cls }, h("i", { "aria-hidden": "true" }, sign), h("span", {}, h("b", {}, title + ": "), hits.join(", "))) : null;
    };
    const names = s.selected.flatMap((i, n) => [n ? ", " : "", ...rich(this.#nameOf(i)?.name ?? "")]);
    box.replaceChildren(h("div", { class: "head" }, ...names));
    for (const p of [
      line("yes", "✓", this.#t("r.always"), (r) => r.always),
      line("now", "≈", this.#t("r.now"), (r) => r.now && !r.always),
      line("no", "✗", this.#t("r.not"), (r) => !r.now),
    ]) if (p) box.append(p);
    box.append(h("small", {}, this.#t(all.length ? "r.note" : "r.none")));
  }

  // ------------------------------------------------------------------ step by step

  #showStepping(on: boolean): void {
    this.steps = on; // like the theme, so that the page can set it again
    this.#stopSteps();
    this.#act(() => this.#fig.step(on ? 0 : undefined));
  }
  #stopSteps(): void {
    clearInterval(this.#stepTimer);
    this.#stepTimer = 0;
  }
  #showSteps(): void {
    const box = this.#ui.steps;
    const n = this.steps;
    const k = this.step ?? n;
    if (this.step === undefined) this.#stopSteps(); // a new object ends the playing
    box.hidden = !this.#stepping;
    if (box.hidden) {
      this.#rows.forEach((r) => r.el.classList.remove("later"));
      return;
    }
    // Parts come with their whole, also if only they are visible, like the corners of a divided solid.
    const list = [...new Set(this.#objects.filter((o) => o.visible).map((o) => o.owner ?? o.id))].map((id) => this.#nameOf(id)!);
    const later = new Set(list.slice(k).map((o) => o.id));
    this.#rows.forEach((r, id) => r.el.classList.toggle("later", later.has(id) || later.has(this.#nameOf(id)?.owner ?? -1)));
    if (!box.childElementCount) {
      const go = (f: () => number) => () => {
        this.#stopSteps();
        this.step = Math.min(this.steps, Math.max(0, f()));
      };
      const now = () => this.step ?? this.steps;
      box.append(this.#button("stepFirst", go(() => 0)), this.#button("stepBack", go(() => now() - 1)), h("span", {}), this.#button("stepOn", go(() => now() + 1)),
        this.#button("stepLast", go(() => this.steps)), this.#button("play", () => this.#playSteps()), h("em", {}));
      this.#name(box);
    }
    const b = box.querySelectorAll("button");
    b[0]!.disabled = b[1]!.disabled = k <= 0;
    b[2]!.disabled = b[3]!.disabled = k >= n;
    b[4]!.replaceChildren(icon(this.#stepTimer ? "pause" : "play"));
    const count = box.querySelector("span")!;
    count.textContent = `${k} / ${n}`;
    count.setAttribute("aria-label", this.#t("stepOf", { k, n }));
    const o = list[k - 1];
    box.querySelector("em")!.replaceChildren(...(o ? rich(`${o.name}${o.var ? `(${o.var})` : ""} = ${o.formula ?? o.def}`) : []));
  }
  #playSteps(): void {
    if (this.#stepTimer) this.#stopSteps();
    else {
      if ((this.step ?? this.steps) >= this.steps) this.step = 0;
      this.#stepTimer = setInterval(() => {
        const k = (this.step ?? this.steps) + 1;
        if (k >= this.steps) this.#stopSteps();
        this.step = Math.min(k, this.steps);
      }, 1000) as unknown as number;
    }
    this.#showSteps();
  }

  // ------------------------------------------------------------------ clipboard

  /** Without selected text, browsers send these events to the page and not to the element
   *  with the focus. Safari sends them only if somebody stops the event before it. */
  #onClipboard = (e: Event): void => {
    const focus = this.shadowRoot!.activeElement;
    if (!this.#alive || !focus || /^(input|select|textarea)$/.test(focus.localName)) return;
    // Text that is selected in the list. In the drawing, the objects are meant.
    if (focus.localName !== "canvas" && getSelection()?.toString()) return;
    if (e.type.startsWith("before")) return e.preventDefault();
    const data = (e as ClipboardEvent).clipboardData;
    if (e.type === "paste") {
      const text = data?.getData("text/plain").trim() ?? "";
      if (this.readOnly || !text.startsWith("{")) return;
      e.preventDefault();
      this.#paste(text);
    } else if (this.#state!.selected.length) {
      e.preventDefault();
      data?.setData("text/plain", (clip = this.#fig.copy(new Uint32Array(this.#state!.selected))));
      if (e.type === "cut" && !this.readOnly) this.#act(() => this.#fig.deleteSelected());
    }
  };
  #paste(text: string): void {
    try {
      this.#try(() => this.#fig.paste(this.#active, text));
    } catch (e) {
      this.#say((e as Error).message);
    }
    this.#sync();
  }
  #act(f: () => unknown): void {
    this.#guard(f);
    this.#sync();
  }

  #nameOf(id: number): ObjectInfo | undefined {
    return this.#objects.find((o) => o.id === id);
  }

  #showRows(): void {
    const box = this.#ui.rows;
    if (!this.#objects.length) {
      this.#rows.clear();
      box.replaceChildren(h("div", { class: "empty", role: "listitem" }, this.#t("empty")));
      this.#showTable();
      this.#showStudy();
      return;
    }
    if (!this.#rows.size) box.replaceChildren();
    const keep = new Set(this.#objects.map((o) => o.id));
    for (const [id, r] of this.#rows) {
      if (!keep.has(id)) {
        r.el.remove();
        this.#rows.delete(id);
      }
    }
    let last: Element | null = null;
    let made: number | undefined;
    for (const o of this.#objects) {
      const key = [o.name, o.free && o.kind !== "text" ? "" : o.def, o.color, o.visible, o.range, o.kind, o.free, o.when, isInput(o) && o.caption, o.plain, o.var, this.readOnly].join();
      let r = this.#rows.get(o.id);
      if (r && (r.key !== key || this.#late) && r.el.querySelector(".edit")) {
        this.#late = true; // not while somebody types in it
        r.el.querySelector(".eye")?.setAttribute("aria-pressed", String(o.visible));
      } else if (!r || r.key !== key) {
        const el = this.#row(o);
        if (r) r.el.replaceWith(el.el);
        else if (o.kind === "study" && this.#state?.tool === "study") made = o.id;
        this.#rows.set(o.id, (r = { ...el, key }));
      }
      const next: Element | null = last ? last.nextElementSibling : box.firstElementChild;
      if (next !== r.el) box.insertBefore(r.el, next);
      last = r.el;
    }
    this.#showValues();
    if (made !== undefined) this.#openStudy(made);
  }
  #showValues(): void {
    if (!this.#alive) return;
    const v = JSON.parse(this.#fig.values()) as string[];
    this.#unmet = new Set(this.#fig.unmet());
    let search = false;
    this.#objects.forEach((o, i) => {
      o.value = v[i] ?? o.value;
      const r = this.#rows.get(o.id);
      if (!r) return;
      const text = o.value === "≈ ?" ? `? (${this.#t("unsure")})` : o.kind === "formula" ? this.#words(o.value) : o.value;
      if (r.val && r.val.textContent !== text) (r.val.textContent = text), (r.val.title = /^≈ [^?]/.test(text) ? this.#t("about") : "");
      if (r.draw) {
        const pic = this.#fig.studySvg(o.id, "currentColor") ?? "";
        if (pic !== r.drawn) {
          r.draw.replaceChildren(...(pic ? [picture(pic)] : []));
          const svg = r.draw.querySelector("svg");
          const wide = Number(svg?.getAttribute("width"));
          // As wide as the list, if it can still be read then. A longer one can be moved.
          const k = Math.min(0.8, Math.max(0.64, ((r.draw.clientWidth || 280) - 24) / wide));
          for (const side of ["width", "height"]) svg?.setAttribute(side, (Number(svg.getAttribute(side)) * k).toFixed(1));
        }
        r.drawn = pic;
        r.val?.classList.toggle("sr", !!pic);
      }
      r.el.classList.toggle("undef", text.startsWith("?"));
      r.el.classList.toggle("off", !o.visible || this.#unmet.has(o.id));
      if (r.exact) {
        // The exact value goes when the number changes, however little that is.
        r.now = this.#fig.exactKey(o.id);
        if (r.now !== r.asked) {
          r.exact.textContent = "";
          search = true;
        }
      }
      if (o.num !== undefined) {
        o.num = this.#fig.numbers(o.id)?.[0] ?? o.num;
        if (r.input) slide(r.input, o);
      }
      if (o.on !== undefined) {
        o.on = o.value === "true";
        if (r.input) r.input.checked = o.on;
      }
    });
    if (search) this.#later(150);
    this.#showSliders();
    this.#showTable();
    this.#showStudy();
  }
  #later(ms: number): void {
    clearTimeout(this.#exactTimer);
    this.#exactTimer = setTimeout(() => this.#showExact(), ms);
  }
  /** Looks for exact values when nothing moves, some at a time. */
  #showExact(): void {
    if (!this.#alive || !this.isConnected) return;
    const end = performance.now() + 10;
    for (const o of this.#objects) {
      const r = this.#rows.get(o.id);
      if (!r?.exact || r.now === r.asked) continue;
      if (performance.now() > end) return this.#later(0);
      r.asked = r.now;
      let text: string | undefined;
      let done = false;
      this.#guard(() => ((text = this.#fig.exact(o.id)), (done = true)));
      if (!done) return;
      if (text && text !== o.value && !o.value.includes(" ≈ ")) r.exact.textContent = o.kind === "function" ? ` = ${text}` : `${text} ≈ `;
    }
  }
  /** A solution such as x = 1 ∨ x = 2 in words */
  #words(s: string): string {
    // Several numbers that belong together, like x = 1 ∧ y = 2, get brackets if there are more of them.
    const [, all, rest] = /^([^,;{]*)(.*)$/su.exec(s)!;
    const parts = all!.split(" ∨ ");
    if (parts.length > 1 && all!.includes(" ∧ ")) s = parts.map((p) => (p.includes(" ∧ ") ? `(${p})` : p)).join(" ∨ ") + rest!;
    for (const [sign, key] of [[" ∨ ", "or"], [" ∧ ", "and"], ["∅", "nothing"], ["ℝ", "everything"]] as const) s = s.replaceAll(sign, sign[0] === " " ? ` ${this.#t(key)} ` : this.#t(key));
    return s;
  }
  #row(o: ObjectInfo): { el: HTMLElement; val: HTMLElement; exact?: HTMLElement; input?: HTMLInputElement; play?: HTMLElement; draw?: HTMLElement } {
    const val = h("span", { class: "val" }, o.value);
    const derived = o.kind === "function" && !!o.formula?.includes("′");
    const exact = !o.free && (o.kind === "number" || o.kind === "point") || derived ? h("span", { class: "exact" }) : undefined;
    const plain = o.plain || (o.free && o.kind !== "text");
    const title = h("b", {}, ...rich(o.name));
    const txt = h("div", { class: "txt", tabindex: "0", role: "button" },
      h("span", { class: "sr" }, this.#t("k." + o.kind) + " "), title, o.var ? `(${o.var}) = ` : " = ", ...(plain ? [] : [...rich(o.formula ?? o.def), h("br")]), ...(exact && !derived ? [exact, val] : exact ? [val, exact] : [val]));
    txt.addEventListener("click", (e) => {
      const keep = e.ctrlKey || e.metaKey || e.shiftKey ? this.#state!.selected.filter((i) => i !== o.id) : [];
      this.#act(() => this.#fig.select(new Uint32Array([...keep, o.id])));
    });
    txt.addEventListener("dblclick", () => !this.readOnly && this.#edit(o.id, txt));
    txt.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        if (this.#state!.selected[0] === o.id && !this.readOnly) this.#edit(o.id, txt);
        else this.#act(() => this.#fig.select(new Uint32Array([o.id])));
      }
    });
    const eye = unseen(o) ? h("span") : h("button", { type: "button", class: "eye", disabled: this.readOnly, "aria-pressed": String(o.visible), "aria-label": `${this.#t("showObject")} ${o.name}`, "--c": o.color, title: o.when && `${this.#t("when")} ${o.when}`,
      click: () => this.#act(() => this.#fig.style(new Uint32Array([o.id]), `{"visible":${!this.#nameOf(o.id)?.visible}}`, true)) }, h("i"));
    const more = h("button", { type: "button", class: "b", style: "width:34px;height:34px", "aria-label": `${this.#t("menu")} ${o.name}`, click: (e: Event) => this.#objectMenu(o.id, e.currentTarget as Element) }, icon("more"));
    const el = h("div", { class: "row", role: "listitem", contextmenu: (e: MouseEvent) => {
      e.preventDefault();
      this.#objectMenu(o.id, more);
    } }, eye, txt, more);
    if (o.free && o.on !== undefined) {
      const box = this.#check(o);
      el.append(h("div", { class: "slide" }, box));
      return { el, val, input: box.querySelector("input")! };
    }
    if (o.kind === "study") {
      const draw = h("button", { type: "button", class: "draw", "aria-label": `${this.#t("s.table")} ${o.name}`, "aria-haspopup": "dialog", click: () => this.#openStudy(o.id) });
      el.append(draw);
      return { el, val, draw };
    }
    if (!o.free || !o.range) return { el, val, exact };
    const input = this.#range(o);
    const play = h("button", { type: "button", class: "b", click: () => this.#play(o.id, play) });
    this.#showPlay(play, this.#playing.has(o.id));
    el.append(h("div", { class: "slide" }, input, play));
    return { el, val, input, play };
  }
  #showPlay(b: HTMLElement, on: boolean): void {
    b.replaceChildren(icon(on ? "pause" : "play"));
    b.setAttribute("aria-label", this.#t(on ? "pause" : "play"));
  }
  /** The box of an object that is true or false */
  #check(o: ObjectInfo): HTMLLabelElement {
    const input = h("input", { type: "checkbox", change: () => this.#act(() => this.#fig.set(o.id, Number(input.checked), 0, 0, true)) });
    input.checked = !!o.on;
    return h("label", { class: "tick" }, input, h("span", {}, ...(o.caption ? [o.caption] : rich(o.name))));
  }
  #range(o: ObjectInfo): HTMLInputElement {
    const [min, max, step] = o.range!;
    let fresh = true;
    const input = h("input", { type: "range", min, max, step: "any", "aria-label": o.caption || o.name });
    const fit = (v: number) => Number(Math.min(+input.max, Math.max(+input.min, v)).toPrecision(12));
    slide(input, o);
    input.addEventListener("input", () => {
      // One undo step for the whole movement.
      if (fresh) this.#fig.mark();
      fresh = false;
      this.#act(() => this.#fig.set(o.id, fit(min + Math.round((+input.value - min) / step) * step), 0, 0, false));
    });
    input.addEventListener("change", () => {
      fresh = true;
      this.#touch(OBJECTS);
    });
    input.addEventListener("keydown", (e) => {
      const d = { ArrowLeft: -1, ArrowDown: -1, ArrowRight: 1, ArrowUp: 1 }[e.key];
      if (!d) return;
      e.preventDefault();
      e.stopPropagation();
      const now = this.#fig.numbers(o.id)?.[0] ?? 0;
      this.#act(() => this.#fig.set(o.id, fit(now + d * step), 0, 0, true));
    });
    return input;
  }
  /** Objects that their condition hides at the moment */
  #unmet = new Set<number>();
  /** Sliders over the drawing when there is no object list. */
  #showSliders(): void {
    const box = this.#ui.sliders;
    const list = this.#ui.panel.hidden ? this.#objects.filter((o) => o.free && (o.range || o.on !== undefined) && o.visible && !this.#unmet.has(o.id)) : [];
    const key = JSON.stringify(list.map((o) => [o.id, o.name, o.range, o.caption]));
    if (box.dataset["key"] !== key) {
      box.dataset["key"] = key;
      box.replaceChildren(...list.map((o) => o.on !== undefined ? this.#check(o) : h("label", {}, h("span", {}, ...(o.caption ? [o.caption] : rich(o.name)), " = ", h("span", { class: "now" })), this.#range(o))));
    }
    // The inputs stay, so that a movement or the focus is not lost.
    list.forEach((o, n) => {
      const el = box.children[n]!;
      const input = el.querySelector("input")!;
      if (o.on !== undefined) return void (input.checked = o.on);
      el.querySelector(".now")!.textContent = o.value;
      slide(input, o);
    });
  }
  /** A row waits for the end of its editing to show changes. */
  #late = false;
  #edit(id: number, txt: HTMLElement): void {
    const o = this.#nameOf(id);
    if (!o || txt.querySelector("input")) return;
    const old = [...txt.childNodes];
    const input = h("input", { class: "edit", value: o.def, spellcheck: "false", autocapitalize: "off", "aria-label": this.#t("redefine") });
    const err = h("div", { class: "err", role: "alert" });
    let open = true;
    const end = () => {
      open = false;
      txt.replaceChildren(...old);
      txt.setAttribute("role", "button");
      txt.tabIndex = 0;
      if (this.#late) (this.#late = false), this.#showRows();
    };
    const go = () => {
      if (!open) return;
      if (input.value.trim() === o.def) return end();
      try {
        this.#try(() => this.#fig.redefine(id, point(input.value)));
        end();
      } catch (e) {
        err.textContent = (e as Error).message;
      }
      this.#sync();
    };
    input.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Enter" && !e.isComposing) {
        go();
        if (!open) this.#rows.get(id)?.el.querySelector<HTMLElement>(".txt")?.focus({ preventScroll: true }); // the row may be a new one
      } else if (e.key === "Escape") end(), txt.focus();
    });
    input.addEventListener("input", () => (err.textContent = "")); // what is corrected now counts
    input.addEventListener("click", (e) => e.stopPropagation());
    input.addEventListener("blur", () => (err.textContent ? end() : go()));
    txt.replaceChildren(input, err);
    txt.removeAttribute("role");
    txt.removeAttribute("tabindex");
    input.focus();
    input.select();
  }

  /** Runs a step and shows why it is not possible. */
  #tell(f: () => unknown): void {
    try {
      this.#try(f);
    } catch (e) {
      this.#say((e as Error).message);
    }
    this.#sync();
  }
  #objectMenu(id: number, at: Element | { x: number; y: number }): void {
    const o = this.#nameOf(id);
    if (!o) return;
    const t = this.#t;
    const now = this.#state!.selected;
    const ids = now.includes(id) ? now : [id];
    if (!now.includes(id)) this.#act(() => this.#fig.select(new Uint32Array([id])));
    const style = (p: object) => () => this.#act(() => this.#fig.style(new Uint32Array(ids), JSON.stringify(p), true));
    const lab = o.label !== "none";
    this.#menu(at, [
      { label: h("b", {}, `${t("k." + o.kind)} `, ...rich(o.name)) },
      ...(o.graph ? [{ label: t("table").split("|")[0] + "…", run: () => this.#openTable(ids.filter((i) => this.#nameOf(i)?.graph)) }] : []),
      ...(o.kind === "study" ? [{ label: t("s.table") + "…", run: () => this.#openStudy(id) }] : []),
      ...(this.readOnly ? [] : [
        ...(o.kind === "function" ? [{ label: t("k.study") + "…", run: () => this.#studyOf(o) }] : []),
        ...(o.kind === "function" || o.kind === "formula" ? [{ label: t("algebra") + "…", run: () => this.#algebraMenu(o, at) }] : []),
        ...(isInput(o) || o.kind === "text" || unseen(o) ? [] : [{ label: t("showLabel"), on: lab, run: style({ label: lab ? "none" : "name" }) }]),
        ...(unseen(o) ? [] : [{ label: t("showObject"), on: o.visible, run: style({ visible: !o.visible }) }]),
        ...((o.movable || o.fixed) && !isInput(o) ? [{ label: t("fixed"), on: o.fixed, run: style({ fixed: !o.fixed }) }] : []),
        ...(canTrace(o) ? [{ label: t("trace"), on: o.trace, run: style({ trace: !o.trace }) }] : []),
        null,
        { label: t("rename") + "…", run: () => this.#form(t("rename"), [{ key: "v", value: o.name }], ({ v }) => this.#try(() => this.#fig.rename(id, v!))) },
        { label: t("redefine") + "…", run: () => this.#form(t("redefine"), [{ key: "v", value: o.def }], ({ v }) => this.#try(() => this.#fig.redefine(id, point(v!)))) },
        ...(unseen(o) ? [] : [{ label: t("properties"), run: () => {
          this.#styleOpen = true;
          this.#showCard();
        } }]),
        ...(o.kind === "point" && !o.free && o.defined ? [{ label: t("detach"), run: () => this.#tell(() => this.#fig.detach(id)) }] : []),
        ...(this.#active && this.#fig.facing(id) ? [{ label: t("faceIt"), run: () => void this.face(o.name, true) }] : []),
        ...(ids.length > 1 && ids.length < 5 ? [{ label: t("compare"), run: () => {
          this.#fig.tool("relation");
          this.#act(() => this.#fig.select(new Uint32Array(ids)));
        } }] : []),
        null,
        { label: t("copyIt"), run: () => void copy((clip = this.#fig.copy(new Uint32Array(ids))), this.#ui.root) },
        { label: t("duplicate"), run: () => this.#paste(this.#fig.copy(new Uint32Array(ids))) },
        { label: t("delete2"), run: () => this.#act(() => this.#fig.delete(new Uint32Array(ids))) },
      ]),
    ]);
  }

  /** Commands for a function or a formula with letters */
  #algebraMenu(o: ObjectInfo, at: Element | { x: number; y: number }): void {
    const to = (key: string, cmd: string) => ({ label: this.#t(key), run: () => this.#tell(() => this.#fig.command(cmd)) });
    const all = [to("a.expand", `Expand(${o.name})`), to("a.factor", `Factor(${o.name})`), to("a.simplify", `Simplify(${o.name})`)];
    // The command goes without the variable: with a slider t, s(t) = 0 asks about that number.
    const f = `${o.name}(${o.var})`;
    this.#menu(at, [
      { label: h("b", {}, `${this.#t("algebra")} `, ...rich(o.name)) }, ...all,
      ...(o.kind === "function" ? [null, to("a.derivative", `Derivative(${o.name})`), to("a.integral", `Integral(${o.name})`), { ...to("a.limit", `Limit(${o.name}, ∞)`), label: this.#t("a.limit").replace("x", o.var ?? "x") }, null, { ...to("a.zero", `Solve(${o.name} = 0)`), label: h("span", {}, ...rich(`${f} = 0`)) }] : []),
    ]);
  }

  // ------------------------------------------------------------------ style editor

  #showCard(): void {
    const card = this.#ui.card;
    const t = this.#t;
    this.#ui.style.setAttribute("aria-pressed", String(this.#styleOpen));
    if (this.#styleOpen && this.#table) this.#closeTable();
    if (this.#styleOpen) this.#closeStudy();
    if (!this.#styleOpen || this.readOnly) {
      card.hidden = true;
      card.replaceChildren();
      return;
    }
    const list = this.#state!.selected.flatMap((i) => this.#nameOf(i) ?? []).filter((o) => !unseen(o));
    const chosen = list.map((o) => o.id);
    const key = JSON.stringify([this.#lang, list.map((o) => [o.id, o.name, o.color, o.fill, o.width, o.size, o.dash, o.label, o.caption, o.fixed, o.ticks, o.trace, o.range, o.when])]);
    card.hidden = false;
    card.style.right = "8px";
    card.style.top = "8px";
    card.setAttribute("aria-label", t("style"));
    if (card.dataset["key"] === key && card.childElementCount) return;
    // A change that comes from the card itself must not replace what is under the pointer.
    const same = this.#styling && card.dataset["ids"] === String(chosen);
    card.dataset["key"] = key;
    card.dataset["ids"] = String(chosen);
    if (same) return;
    const x = h("button", { type: "button", class: "b", style: "width:28px;height:28px", "aria-label": t("close"), click: () => {
      this.#styleOpen = false;
      this.#showCard();
      this.#focus();
    } }, icon("close"));
    const o = list[0];
    if (!o) return void card.replaceChildren(h("div", { class: "head" }, t("style"), x), h("div", {}, t("noSelection")));

    let fresh = true;
    const set = (p: object, live = false) => {
      this.#styling = true;
      this.#act(() => this.#fig.style(new Uint32Array(chosen), JSON.stringify(p), fresh));
      this.#styling = false;
      fresh = !live;
    };
    const field = (label: string, el: Node) => h("label", { class: "field" }, h("span", {}, t(label)), el);
    const range = (key: "width" | "size" | "fill", min: number, max: number, step: number) => {
      const i = h("input", { type: "range", min, max, step, input: () => set({ [key]: +i.value }, true), change: () => (fresh = true) });
      i.value = String(o[key]);
      return i;
    };
    const seg = <V extends string | number>(key: string, vals: [V, string, string?][], now: V) => {
      const box = h("div", { class: "seg", role: "radiogroup", "aria-label": t(key) });
      for (const [v, s, name] of vals) {
        box.append(h("button", { type: "button", role: "radio", "aria-label": name, "aria-checked": String(v === now), click: () => {
          set({ [key]: v });
          box.querySelectorAll("button").forEach((b, i) => b.setAttribute("aria-checked", String(vals[i]![0] === v)));
        } }, s));
      }
      return box;
    };
    const has = (f: (o: ObjectInfo) => boolean) => list.some((o) => !isInput(o) && f(o));
    const area = (k: ObjectInfo) => k.area || ["polygon", "circle", "arc", "conic", "plane", "sphere", "solid", "angle", "curve"].includes(k.kind);
    const custom = h("input", { type: "color", "aria-label": t("color"), input: () => set({ color: custom.value }, true), change: () => (fresh = true) });
    custom.value = o.color;
    const colors = h("div", { class: "colors", role: "radiogroup", "aria-label": t("color") },
      ...COLORS.map((c, i) => h("button", { type: "button", role: "radio", "--c": c, "aria-label": t("c." + i), title: t("c." + i), "aria-checked": String(c === o.color), click: (e: Event) => {
        set({ color: c });
        colors.querySelectorAll("button").forEach((b) => b.setAttribute("aria-checked", String(b === e.currentTarget)));
      } })), h("label", {}, custom));
    const label = h("select", { change: () => set({ label: label.value }) },
      ...(["none", "name", "value", "both", "caption"] as const).map((v) => h("option", { value: v, selected: v === o.label }, t("l." + v))));
    const caption = h("input", { type: "text", change: () => {
      set({ caption: caption.value, ...(caption.value && { label: "caption" }) });
      if (caption.value) label.value = "caption";
    } });
    caption.value = o.caption;
    const fixed = h("input", { type: "checkbox", change: () => set({ fixed: fixed.checked }) });
    fixed.checked = o.fixed;
    const trace = h("input", { type: "checkbox", change: () => set({ trace: trace.checked }) });
    trace.checked = o.trace;
    const wrong = h("div", { class: "err", role: "alert" });
    const when = h("input", { type: "text", placeholder: "a > 2", spellcheck: "false", autocapitalize: "off", autocomplete: "off", change: () => {
      wrong.textContent = "";
      this.#styling = true;
      try {
        this.#try(() => this.#fig.when(new Uint32Array(chosen), when.value, true));
      } catch (e) {
        const text = (wrong.textContent = (e as Error).message);
        // A click into the drawing leaves the field and closes the card.
        setTimeout(() => this.#alive && !when.matches(":focus") && this.#say(text));
      }
      this.#sync();
      this.#styling = false;
    } });
    when.value = o.when ?? "";
    const limits = () => {
      const deg = o.kind === "angle" ? 180 / Math.PI : 1;
      const el = o.range!.map((v, i) => h("input", { type: "text", inputmode: "decimal", "aria-label": t(["min", "max", "step"][i]!), value: Number((v * deg).toPrecision(9)), change: () => {
        const r = el.map((e) => Number(e.value.replace(",", ".")) / deg);
        if (r.every(Number.isFinite) && r[0]! < r[1]! && r[2]! > 0) set({ range: r });
      } }));
      return ["min", "max", "step"].map((k, i) => field(k, el[i]!));
    };
    const kids: (Node | false)[] = [
      h("div", { class: "head" }, h("span", {}, ...(list.length > 1 ? [t("many", { n: list.length })] : [`${t("k." + o.kind)} `, ...rich(o.name)])), x),
      colors,
      has((k) => k.kind === "point") && field("size", range("size", 2, 12, 0.5)),
      has((k) => k.kind === "text") && !has((k) => k.kind === "point") && field("textSize", range("size", 2, 16, 0.5)),
      has((k) => k.area || !["point", "text", "number"].includes(k.kind)) && field("width", range("width", 0.5, 8, 0.5)),
      has(area) && field("fill", range("fill", 0, 1, 0.05)),
      has((k) => k.area || !["point", "text", "number", "angle"].includes(k.kind)) && field("dash", seg("dash", [[0, "—", t("d.0")], [1, "- -", t("d.1")], [2, "···", t("d.2")]], o.dash)),
      has((k) => k.kind === "segment" || k.kind === "angle") && field("ticks", seg("ticks", [[0, "0"], [1, "1"], [2, "2"], [3, "3"]], o.ticks)),
      o.kind !== "text" && !isInput(o) && field("showLabel", label),
      list.length === 1 && o.kind !== "text" && field("caption", caption),
      ...(list.length === 1 && o.range ? limits() : []),
      has((k) => k.movable || k.fixed) && field("fixed", fixed),
      has(canTrace) && field("trace", trace),
      field("when", when), wrong,
    ];
    card.replaceChildren(...kids.filter((k): k is Node => !!k));
  }

  // ------------------------------------------------------------------ table of values

  /** Without `ids`, the table is about all functions that can be seen. */
  #table?: { ids: number[]; from: string; to: string; step: string };
  #tableNow = "";
  #openTable(ids: number[]): void {
    this.#table = { from: "-5", to: "5", step: "1", ...this.#table, ids };
    this.#styleOpen = false;
    this.#closeStudy();
    this.#showCard();
    this.#showTable();
    this.#ui.sheet.querySelector<HTMLElement>("input")?.focus({ preventScroll: true });
  }
  #closeTable(): void {
    const inside = this.#ui.sheet.contains(this.shadowRoot!.activeElement);
    this.#table = undefined;
    this.#showTable();
    if (inside) this.#focus();
  }
  #showTable(): void {
    const box = this.#ui.sheet;
    const t = this.#t;
    const q = this.#table;
    box.hidden = !q;
    if (!q) return box.replaceChildren();
    if (!box.childElementCount) {
      const title = t("table").split("|")[0]!;
      box.setAttribute("aria-label", title);
      const field = (k: "from" | "to" | "step") => {
        const i = h("input", { type: "text", value: q[k], spellcheck: "false", autocapitalize: "off", autocomplete: "off", change: () => {
          if (this.#table) this.#table[k] = i.value;
          this.#showTable();
        } });
        return h("label", {}, t(k), i);
      };
      box.onkeydown = (e) => {
        if (e.key === "Escape") e.preventDefault(), e.stopPropagation(), this.#closeTable();
      };
      box.replaceChildren(
        h("div", { class: "head" }, title, h("button", { type: "button", class: "btn", click: () => this.#copyTable() }, t("copyIt")),
          h("button", { type: "button", class: "b", style: "width:28px;height:28px", "aria-label": t("close"), click: () => this.#closeTable() }, icon("close"))),
        h("div", { class: "from" }, field("from"), field("to"), field("step")),
        h("div", { class: "err", role: "alert" }),
        h("div", { class: "cells", tabindex: "0", role: "region", "aria-label": title }));
      this.#tableNow = "";
    }
    // Lines of a drawing are only wanted if somebody asks for them, or if there is nothing else.
    let list = this.#objects.filter((o) => q.ids.includes(o.id) && ["function", "line", "circle", "conic"].includes(o.kind));
    for (const all of [this.#objects.filter((o) => o.kind === "function"), this.#objects.filter((o) => o.graph)]) {
      if (!list.length) list = all.filter((o) => o.visible);
      if (!list.length) list = all;
    }
    const cells = box.querySelector(".cells")!;
    const err = box.querySelector(".err")!;
    let text = "";
    let wrong = "";
    try {
      if (list.length) text = this.#try(() => this.#fig.table(new Uint32Array(list.map((o) => o.id)), point(q.from), point(q.to), point(q.step)));
    } catch (e) {
      wrong = (e as Error).message;
    }
    if (err.textContent !== wrong) err.textContent = wrong;
    const now = text + list.map((o) => o.color);
    if (now === this.#tableNow && cells.childElementCount) return;
    this.#tableNow = now;
    if (!text) return cells.replaceChildren(...(wrong ? [] : [h("p", { style: "padding:10px" }, t("table.none"))]));
    const data = JSON.parse(text) as Table;
    const cell = (v: string | null) =>
      v === null ? h("td", { class: "gap", title: t("table.gap") }, "–") : h("td", { title: v === "?" ? t("unsure") : v.startsWith("≈") ? t("about") : null }, v);
    cells.replaceChildren(h("table", {},
      h("thead", {}, h("tr", {}, h("th", { scope: "col" }, "x"), ...data.columns.map((c, i) => h("th", { scope: "col", "--c": list[i]!.color }, h("i"), ...rich(c.name))))),
      h("tbody", {}, ...data.x.map((x, i) => h("tr", {}, h("th", { scope: "row" }, x), ...data.columns.map((c) => cell(c.values[i]!)))))));
  }
  /** In the form that spreadsheets take */
  #copyTable(): void {
    const rows = [...this.#ui.sheet.querySelectorAll("tr")].map((r) => [...r.children].map((c) => (c.classList.contains("gap") ? "" : c.textContent!.replace(/−/g, "-"))).join("\t"));
    if (rows.length) void copy(rows.join("\n"), this.#ui.root).then((ok) => ok && this.#say(this.#t("copied")));
  }

  // ------------------------------------------------------------------ function study

  /** The study that is shown large, with everything that was found */
  #study?: number;
  #studyNow = "";
  /** Shows the study of a function, which is made if there is none yet. */
  #studyOf(o: ObjectInfo): void {
    const def = `Study(${o.name})`;
    let id = this.#objects.find((k) => k.kind === "study" && k.def === def)?.id;
    if (id === undefined) this.#tell(() => ([id] = this.#fig.command(def)));
    if (id !== undefined) this.#openStudy(id);
  }
  #openStudy(id: number): void {
    if (this.#table) this.#closeTable();
    this.#styleOpen = false;
    this.#showCard();
    this.#study = id;
    this.#showStudy();
    this.#ui.study.focus({ preventScroll: true });
  }
  #closeStudy(): void {
    if (this.#study === undefined) return;
    const inside = this.#ui.study.contains(this.shadowRoot!.activeElement);
    const row = this.#rows.get(this.#study)?.draw;
    this.#study = undefined;
    this.#showStudy();
    if (inside) row?.offsetParent ? row.focus({ preventScroll: true }) : this.#focus();
  }
  #showStudy(): void {
    const box = this.#ui.study;
    const t = this.#t;
    const o = this.#study === undefined ? undefined : this.#nameOf(this.#study);
    box.hidden = !o;
    if (!o) {
      const inside = box.contains(this.shadowRoot!.activeElement);
      this.#study = undefined;
      this.#studyNow = "";
      box.replaceChildren();
      if (inside) this.#focus();
      return;
    }
    const text = this.#fig.study(o.id) ?? "";
    const pic = text && this.#fig.studySvg(o.id, "currentColor")!;
    const s = text ? (JSON.parse(text) as Study) : undefined;
    const f = s && this.#objects.find((k) => k.kind === "function" && `${k.name}(${k.var})` === s.label);
    const now = [o.name, text, pic, f?.formula].join();
    if (now === this.#studyNow) return;
    this.#studyNow = now;
    const title = `${t("k.study")} ${s ? s.label : o.def}`;
    box.setAttribute("aria-label", title);
    box.onkeydown = (e) => {
      if (e.key === "Escape") e.preventDefault(), e.stopPropagation(), this.#closeStudy();
    };
    const save = (kind: string, about: string, run: () => unknown) => h("button", { type: "button", class: "btn", title: about, "aria-label": about, click: run }, kind);
    const name = `geopen-${o.name}`;
    const paper = () => this.studySvg(o.name, "#000", "#fff")!;
    const focus = box.contains(this.shadowRoot!.activeElement) && this.shadowRoot!.activeElement !== box;
    const scroll = box.querySelector(".wide")?.scrollLeft ?? 0;
    const wide = s && h("div", { class: "wide", tabindex: "0", role: "region", "aria-label": t("s.table") }, picture(pic), this.#spoken(s));
    wide?.querySelector("svg")!.setAttribute("aria-hidden", "true");
    box.replaceChildren(
      h("div", { class: "head" }, h("span", {}, ...rich(f ? `${s.label} = ${f.formula}` : title)),
        ...(s ? [
          save("PNG", t("png"), () => pixels(picture(paper()), 3).toBlob((b) => b && saveFile(name + ".png", b))),
          save("SVG", t("svg"), () => saveFile(name + ".svg", new Blob([paper()], { type: "image/svg+xml" }))),
          save("LaTeX", t("s.tex"), () => void copy(this.studyTikz(o.name)!, box).then((ok) => ok && this.#say(t("copied")))),
        ] : []),
        h("button", { type: "button", class: "b", style: "width:28px;height:28px", "aria-label": t("close"), click: () => this.#closeStudy() }, icon("close"))),
      ...(s ? [wide!, this.#found(s)] : [h("p", {}, t("s.undefined"))]));
    if (wide) wide.scrollLeft = scroll;
    if (focus) box.focus({ preventScroll: true });
  }
  /** The table for somebody who cannot see it */
  #spoken(s: Study): HTMLElement {
    const t = this.#t;
    const beside = (c: Study["columns"][0]) =>
      [c.left !== undefined && (c.slope === "far" ? c.left : t("s.before", { d: c.left })), c.y, c.right !== undefined && (c.slope === "far" ? c.right : t("s.after", { d: c.right }))].filter(Boolean).join(", ") || t("s.gap");
    const mark = { "0": "0", any: "", far: "", none: t("s.noslope"), gap: t("s.gap") };
    const sign = { up: "+", down: "−", flat: "0", none: t("s.gap") };
    const way = { up: t("s.up"), down: t("s.down"), flat: t("s.flat"), none: t("s.gap") };
    const row = (head: string, on: (c: Study["columns"][0]) => string, between: (k: Study["spans"][0]) => string) =>
      h("tr", {}, h("th", { scope: "row" }, head), ...s.columns.flatMap((c, i) => [h("td", {}, on(c)), ...(i < s.spans.length ? [h("td", {}, between(s.spans[i]!))] : [])]));
    return h("div", { class: "sr" }, h("table", {}, row(s.var, (c) => c.x, () => "…"), row(s.slope, (c) => mark[c.slope], (k) => sign[k]), row(s.label, beside, (k) => way[k])));
  }
  /** Everything else that was found, in words */
  #found(s: Study): HTMLElement {
    const t = this.#t;
    const is = (x: string, v: string) => (v.startsWith("≈") ? `${x} ${v}` : `${x} = ${v}`);
    const at = (y: string, xs: string[]) => t("s.at", { y: is("y", y), x: is(s.var, xs[0]!) + xs.slice(1).map((x, i) => (i === xs.length - 2 ? ` ${t("and")} ` : ", ") + is(s.var, x)).join("") });
    const parts = (v: [string, string][]) => v.map(([a, b]) => t("s.part", { a, b })).join(", ");
    const most = (v?: string[] | "?") => (v === "?" ? t("unsure") : v ? at(v[0]!, v.slice(1)) : t("s.none"));
    const side = (k?: string) => (k ? ` (${s.var} → ${k === "both" ? "±" : k === "left" ? "−" : "+"}∞)` : "");
    const line = (l: Study["lines"][0]) => (l.kind === "unknown" ? t("unsure") : `${t("s." + l.kind)}: ${l.text}`) + side(l.side);
    const zero = (v: string) => v.endsWith("= 0");
    const symmetry = s.axis ? t("s.axis", { d: s.axis }) + (zero(s.axis) ? `, ${t("s.even")}` : "") : s.center ? t("s.center", { d: s.center }) + (s.center === "(0, 0)" ? `, ${t("s.odd")}` : "") : "";
    const fact = (key: string, ...v: (string | undefined)[]) => {
      const list = v.filter((x) => x);
      return list.length ? [h("dt", {}, t("s." + key)), h("dd", {}, ...list.flatMap((x, i) => (i ? [h("br"), x!] : [x!])))] : [];
    };
    const ends = [s.columns[0]!.x, s.columns[s.columns.length - 1]!.x] as const;
    return h("dl", {},
      ...(s.ranged ? [h("p", {}, t("s.only", { a: ends[0], b: ends[1] }))] : []),
      ...fact("domain", s.domain === undefined ? t("everything") : this.#words(s.domain)),
      ...fact("symmetry", symmetry),
      ...fact("zeros", s.zeros === undefined ? t("unsure") : s.zeros === "∅" ? t("s.none") : this.#words(s.zeros)),
      ...fact("start", s.start && is("y", s.start)),
      ...fact("slope", `${s.slope} = ${s.derivative}`),
      ...fact("period", s.period),
      ...(s.period ? [h("p", {}, t("s.once"))] : []),
      ...fact("rising", parts(s.rising)), ...fact("falling", parts(s.falling)), ...fact("constant", parts(s.constant)),
      ...fact("max", ...s.max.map(([x, y]) => at(y, [x]))), ...fact("min", ...s.min.map(([x, y]) => at(y, [x]))),
      ...fact("largest", most(s.largest)), ...fact("smallest", most(s.smallest)),
      ...fact("limits", ...s.limits.map(([x, y]) => `${s.var} → ${x}: ${is("y", y).replace("=", "→")}`)),
      ...fact("lines", ...(s.lines.length ? s.lines.map(line) : [t("s.none")])));
  }

  // ------------------------------------------------------------------ command line

  #forms?: { name: string; args: string }[];
  #suggest(show = true): void {
    const { cmd, sugg } = this.#ui;
    const word = /[A-Za-z]{2,}$/.exec(cmd.value.slice(0, cmd.selectionStart ?? cmd.value.length))?.[0].toLowerCase();
    this.#forms ??= commandForms().map((s) => ({ name: s.slice(0, s.indexOf("(")), args: s.slice(s.indexOf("(") + 1, -1) })).sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
    const hits = show && word ? this.#forms.filter((f) => f.name.toLowerCase().startsWith(word)).slice(0, 14) : [];
    sugg.hidden = !hits.length;
    cmd.setAttribute("aria-expanded", String(!!hits.length));
    cmd.removeAttribute("aria-activedescendant");
    sugg.replaceChildren(...hits.map((f) =>
      h("button", { type: "button", role: "option", tabindex: "-1", pointerdown: (e: Event) => e.preventDefault(), click: () => this.#complete(f.name, word!) },
        f.name, h("small", {}, ` (${f.args.split(",").map((a) => this.#argName(a)).join(", ")})`))));
  }
  #argName(a: string): string {
    const k: Record<string, string> = { P: "point", L: "line", S: "segment", V: "vector", Pl: "plane", F: "plane", C: "circle", G: "polygon", Sphere: "sphere", Solid: "solid", N: "number", B: "boolean", Path: "line", Fx: "function", Fn: "function", Formula: "formula", Equation: "equation", X: "" };
    return a in k ? (k[a] ? this.#t("k." + k[a]).toLowerCase() : "…") : a;
  }
  #complete(name: string, word: string): void {
    const { cmd } = this.#ui;
    const at = cmd.selectionStart ?? cmd.value.length;
    cmd.setRangeText(name + "()", at - word.length, at, "end");
    cmd.selectionStart = cmd.selectionEnd = at - word.length + name.length + 1;
    cmd.focus();
    this.#suggest(false);
  }
  #history: string[] = [];
  #back = 0;
  #cmdKey(e: KeyboardEvent): void {
    e.stopPropagation();
    const { cmd, err, sugg } = this.#ui;
    const opts = [...sugg.querySelectorAll("button")];
    const hot = opts.findIndex((b) => b.classList.contains("hot"));
    if (e.isComposing) return;
    if (e.key === "Enter") {
      e.preventDefault();
      if (hot >= 0 && !sugg.hidden) return opts[hot]!.click();
      if (!cmd.value.trim()) return;
      try {
        this.run(cmd.value);
        this.#history.push(cmd.value);
        this.#back = this.#history.length;
        cmd.value = err.textContent = "";
      } catch (x) {
        err.textContent = (x as Error).message;
      }
      this.#suggest(false);
    } else if (e.key === "Tab" && !sugg.hidden && !e.shiftKey) {
      e.preventDefault();
      opts[Math.max(hot, 0)]!.click();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      const d = e.key === "ArrowDown" ? 1 : -1;
      e.preventDefault();
      if (!sugg.hidden) {
        opts[hot]?.classList.remove("hot");
        // The first press upwards goes to the last one.
        const n = opts[hot < 0 && d < 0 ? opts.length - 1 : (hot + d + opts.length) % opts.length]!;
        n.classList.add("hot");
        // The focus stays in the field; this is how screen readers know what is chosen.
        opts.forEach((o) => (o.id = o === n ? "hot" : "", o.setAttribute("aria-selected", String(o === n))));
        cmd.setAttribute("aria-activedescendant", "hot");
        n.scrollIntoView({ block: "nearest" });
      } else {
        this.#back = Math.max(0, Math.min(this.#history.length, this.#back + d));
        cmd.value = this.#history[this.#back] ?? "";
      }
    } else if (e.key === "Escape") {
      if (sugg.hidden) this.#focus();
      this.#suggest(false);
    } else err.textContent = "";
  }

  // ------------------------------------------------------------------ keyboard

  #key(e: KeyboardEvent): void {
    const target = e.composedPath()[0] as HTMLElement;
    const mod = e.ctrlKey || e.metaKey;
    if (e.defaultPrevented || target.matches("select, textarea, input:not([type=range], [type=checkbox], [type=color])")) return;
    if (target.localName === "input" && !mod && e.key !== "Escape") return; // the keys of the slider itself
    const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
    const view = this.#views[this.#active]!;
    const canvas = target.localName === "canvas";
    const zoom = (f: number) => this.#fig.zoom(this.#active, view.w / 2, view.h / 2, f);
    const run = (f: () => unknown) => {
      e.preventDefault();
      this.#act(f);
    };
    if (mod && !e.altKey) {
      if (k === "z") run(() => (e.shiftKey ? this.#fig.redo() : this.#fig.undo()));
      else if (k === "y") run(() => this.#fig.redo());
      else if (k === "d" && this.#state!.selected.length && !this.readOnly) {
        e.preventDefault();
        this.#paste(this.#fig.copy(new Uint32Array(this.#state!.selected)));
      } else if (k === "a" && canvas) run(() => this.#fig.select(new Uint32Array(this.#objects.filter((o) => o.visible).map((o) => o.id))));
      return;
    }
    if (e.altKey) return;
    if (k === "Escape") {
      if (this.#close()) e.preventDefault(); // not the dialog of the page as well
      else if (this.#cancel) e.preventDefault(), this.#cancel();
      else run(() => this.#fig.escape());
      return;
    }
    if ((k === "Delete" || k === "Backspace") && !this.readOnly) return run(() => this.#fig.deleteSelected());
    if (!canvas) return;
    const arrow = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[k] as [number, number] | undefined;
    if (arrow) {
      const f = e.shiftKey ? 10 : 1;
      const [dx, dy] = arrow;
      return run(() => {
        const up = this.#active && this.#state!.vertical;
        if (this.#fig.nudge(this.#active, dx * f, up ? 0 : dy * f, up ? dy * f : 0)) return;
        if (this.#active) this.#fig.orbit(-dx * 12, dy * 12);
        else this.#fig.pan(0, -dx * 40, dy * 40);
      });
    }
    if (k === "+" || k === "=") run(() => zoom(1.25));
    else if (k === "-") run(() => zoom(0.8));
    else if (k === "Enter") run(() => this.#fig.finish());
  }

  // ------------------------------------------------------------------ pointer

  #listen(c: HTMLCanvasElement, i: 0 | 1): void {
    const mods = (e: PointerEvent | MouseEvent) =>
      (e.shiftKey ? 1 : 0) | (e.ctrlKey || e.metaKey ? 2 : 0) | (e.altKey ? 4 : 0) | ((e as PointerEvent).pointerType === "touch" ? 8 : 0);
    const cancelPress = () => clearTimeout(this.#press);

    c.addEventListener("focus", () => this.#activate(i));
    // A second finger on the other view does nothing.
    const stray = (e: PointerEvent) => e.pointerType === "touch" && !this.#pointers.has(e.pointerId);
    c.addEventListener("pointerdown", (e) => {
      if (!this.#alive) return;
      if (e.pointerType === "touch") {
        if (e.isPrimary) this.#release(); // the first finger: nothing can be left of earlier ones
        if (this.#pointers.size && this.#touched !== i) return;
        this.#touched = i;
      }
      this.#turning++;
      this.#activate(i);
      c.focus({ preventScroll: true });
      if (e.pointerType === "touch") {
        this.#pointers.set(e.pointerId, { x: spot(e)[0], y: spot(e)[1] });
        if (this.#pointers.size === 2) {
          // The second finger starts a pinch and ends whatever the first one did.
          cancelPress();
          this.#act(() => this.#fig.stop());
          this.#pinch = this.#spread();
          return;
        }
        if (this.#pointers.size > 2) return;
      }
      // Drags go on outside of the canvas. A pointer that is gone already cannot be captured.
      try {
        c.setPointerCapture(e.pointerId);
      } catch { /* nothing to capture */ }
      const pan = e.button === 1 || e.button === 2;
      this.#act(() => this.#fig.down(i, ...spot(e), pan ? 1 : 0, mods(e)));
      cancelPress();
      if (e.pointerType === "touch" && this.tool === "move") {
        const [x, y] = spot(e);
        // The finger has to rest for 600 ms, counted in steps: while a slow phone draws, movements of the finger wait and a
        // single timer would come before them. This way a page that is busy uses up one step, however long it takes.
        const rest = (steps: number) => {
          this.#press = setTimeout(() => {
            if (steps > 1) return rest(steps - 1);
            this.#fig.stop();
            this.#contextMenu(i, x, y, true);
          }, 100) as unknown as number;
        };
        rest(6);
      }
    });
    c.addEventListener("pointermove", (e) => {
      if (!this.#alive || stray(e) || !c.clientWidth) return; // a figure that is hidden now has no positions
      const p = this.#pointers.get(e.pointerId);
      if (p) {
        if (Math.hypot(spot(e)[0] - p.x, spot(e)[1] - p.y) > 8) cancelPress();
        if (this.#pinch) {
          [p.x, p.y] = spot(e);
          if (this.#pointers.size !== 2) return;
          const [a, b] = [this.#pinch, this.#spread()];
          this.#pinch = b;
          this.#act(() => {
            this.#fig.pan(i, b.x - a.x, b.y - a.y);
            this.#fig.zoom(i, b.x, b.y, b.d / a.d);
          });
          return;
        }
      }
      this.#act(() => this.#fig.move(i, ...spot(e), e.buttons !== 0, mods(e)));
      if (e.pointerType !== "touch" && !e.buttons) c.style.cursor = this.#cursor(i, e);
    });
    const end = (e: PointerEvent) => {
      cancelPress();
      const pinching = !!this.#pinch;
      this.#pointers.delete(e.pointerId);
      if (!this.#pointers.size) this.#pinch = undefined;
      return pinching;
    };
    c.addEventListener("pointerup", (e) => {
      if (!this.#alive || stray(e) || end(e)) return;
      if (!c.clientWidth) return this.#act(() => this.#fig.stop());
      this.#act(() => this.#fig.up(i, ...spot(e), mods(e)));
    });
    c.addEventListener("pointercancel", (e) => {
      if (this.#alive && !stray(e) && !end(e)) this.#act(() => this.#fig.stop());
    });
    c.addEventListener("pointerleave", () => this.#alive && this.#act(() => this.#fig.leave()));
    c.addEventListener("dblclick", () => this.#act(() => this.#fig.finish()));
    c.addEventListener("touchstart", (e) => {
      // A figure that is only looked at lets the page scroll, except when an object is touched.
      const r = c.getBoundingClientRect();
      const t = e.touches[0]!;
      const k = r.width / c.offsetWidth || 1;
      if (this.#alive && (!this.readOnly || this.#nameOf(this.#fig.at(i, (t.clientX - r.left) / k, (t.clientY - r.top) / k, true) ?? -1)?.movable) && e.cancelable) e.preventDefault();
    }, { passive: false });
    c.addEventListener("wheel", (e) => {
      if (!this.#alive || (this.readOnly && !e.ctrlKey && this.shadowRoot!.activeElement !== c)) return;
      e.preventDefault();
      const px = e.deltaY * (e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 400 : 1);
      this.#act(() => this.#fig.zoom(i, ...spot(e), Math.exp(-Math.max(-240, Math.min(240, px)) * (e.ctrlKey ? 0.01 : 0.0018))));
    }, { passive: false });
    // Some systems send the menu event on press, others on release. The right button may also
    // shift the view, so its menu opens on release if there was no movement.
    let right: { x: number; y: number } | undefined;
    c.addEventListener("mousedown", (e) => {
      right = e.button === 2 ? { x: e.clientX, y: e.clientY } : undefined;
      if (e.button === 1) e.preventDefault(); // no automatic scrolling
    });
    c.addEventListener("mouseup", (e) => {
      if (e.button === 2 && right && Math.hypot(e.clientX - right.x, e.clientY - right.y) < 5) this.#contextMenu(i, ...spot(e), false);
    });
    c.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      // Control and click on a Mac, or the menu key
      if (e.button !== 2 && (e as PointerEvent).pointerType !== "touch") {
        const key = e.button < 0 || (!e.offsetX && !e.offsetY);
        this.#contextMenu(i, key ? c.clientWidth / 2 : spot(e)[0], key ? c.clientHeight / 2 : spot(e)[1], false);
        if (key) this.#pop?.el.querySelector<HTMLElement>("button")?.focus();
      }
    });
  }
  #spread(): { x: number; y: number; d: number } {
    const [a, b] = [...this.#pointers.values()] as [{ x: number; y: number }, { x: number; y: number }];
    return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, d: Math.max(20, Math.hypot(a.x - b.x, a.y - b.y)) };
  }
  #cursor(i: number, e: PointerEvent): string {
    if (this.tool !== "move") return "crosshair";
    const id = this.#fig.at(i, ...spot(e), false);
    if (id === undefined) {
      const axis = !i && e.shiftKey ? this.#fig.axis(...spot(e)) : undefined;
      return axis === undefined ? "" : axis ? "ns-resize" : "ew-resize";
    }
    return this.#nameOf(id)?.movable ? "move" : "pointer";
  }
  #contextMenu(i: 0 | 1, x: number, y: number, touch: boolean): void {
    const R = this.#ui.root.getBoundingClientRect();
    const c = this.#views[i]!.canvas.getBoundingClientRect();
    const k = R.width / this.#ui.root.offsetWidth || 1;
    const at = { x: x + (c.left - R.left) / k, y: y + (c.top - R.top) / k };
    const id = this.#fig.at(i, x, y, touch);
    if (id !== undefined) return this.#objectMenu(id, at);
    const s = this.settings;
    const [ax, gr] = i ? (["axes3", "grid3"] as const) : (["axes", "grid"] as const);
    this.#menu(at, [
      { label: this.#t("axes"), on: s[ax], run: () => (this.settings = { [ax]: !s[ax] }) },
      { label: this.#t("grid"), on: s[gr], run: () => (this.settings = { [gr]: !s[gr] }) },
      { label: this.#t("snap"), on: s.snap, run: () => (this.settings = { snap: !s.snap }) },
      null,
      ...(clip && !this.readOnly ? [{ label: this.#t("paste"), run: () => this.#paste(clip) }] : []),
      ...(this.#state!.traces ? [{ label: this.#t("clearTraces"), run: () => this.#act(() => this.#fig.clearTraces()) }] : []),
      { icon: "fit", label: this.#t("fit"), run: () => this.#act(() => this.#fit(i)) },
      { icon: "home", label: this.#t("home"), run: () => this.#act(() => this.#fig.home(i)) },
      ...(!i && this.ratio !== 1 ? [{ label: `${this.#t("ratio")} = 1 : 1`, run: () => void (this.ratio = 1) }] : []),
    ]);
  }

  // ------------------------------------------------------------------ animation

  #play(id: number, b: HTMLElement): void {
    const on = !this.#playing.delete(id);
    if (on) {
      this.#fig.mark();
      this.#playing.set(id, { dir: 1, last: 0 });
    }
    this.#showPlay(b, on);
    this.#touch(OBJECTS | VIEW2 | VIEW3);
  }
  #animate(now: number): void {
    if (!this.#playing.size) return;
    for (const [id, p] of this.#playing) {
      const o = this.#nameOf(id);
      if (!o?.range) {
        this.#playing.delete(id);
        continue;
      }
      const [min, max] = o.range;
      const dt = p.last ? Math.min(now - p.last, 100) / 1000 : 0;
      p.last = now;
      let v = (this.#fig.numbers(id)?.[0] ?? min) + (p.dir * (max - min) * dt) / 6;
      if (o.kind === "angle" && max - min > 6.28) v = v > max ? min + (v - max) : v; // full turns go on
      else if (v >= max) (v = max), (p.dir = -1);
      else if (v <= min) (v = min), (p.dir = 1);
      this.#guard(() => this.#fig.set(id, v, 0, 0, false));
    }
    queueMicrotask(() => {
      this.#sync();
      this.#touch(VIEW2 | VIEW3);
    });
  }
}

/** What the CSS property `zoom` does to an element. Safari does not tell. */
const zoomOf = (el: Element): number => {
  const now = (el as { currentCSSZoom?: number }).currentCSSZoom;
  if (now) return now;
  let k = 1;
  for (let n: Element | null = el; n; n = n.parentElement ?? (n.getRootNode() as ShadowRoot).host ?? null) k *= Number(getComputedStyle(n).zoom) || 1;
  return k;
};
/** Position of the pointer in the canvas. Browsers do not take `zoom` out of `offsetX`. */
const spot = (e: MouseEvent): [number, number] => {
  const k = zoomOf(e.currentTarget as Element);
  return [e.offsetX / k, e.offsetY / k];
};
/** Many languages write 2,5 for 2.5. */
const point = (s: string): string => s.replace(/^(\s*-?\d+),(\d+\s*°?\s*)$/, "$1.$2");
/** Puts a slider where its number is. */
const slide = (i: HTMLInputElement, o: ObjectInfo): void => {
  // A number may be outside of its range, as in `r = 20`. It must not jump as soon as somebody touches the slider.
  if (o.num! > +i.max) i.max = String(o.num);
  if (o.num! < +i.min) i.min = String(o.num);
  if (Number(i.value) !== o.num) i.value = String(o.num);
  i.setAttribute("aria-valuetext", o.value);
};
/** Sliders and check boxes are not drawn, so most of the style means nothing for them. */
const isInput = (o: ObjectInfo): boolean => o.num !== undefined || o.on !== undefined;
/** There is nothing to be seen of these in the drawing. */
const unseen = (o: ObjectInfo): boolean => o.kind === "formula" || o.kind === "study";
const canTrace = (o: ObjectInfo): boolean => !isInput(o) && !["number", "text", "plane", "solid"].includes(o.kind);

/** Lines and `;` separate commands, except inside brackets and quotes. `//` starts a comment. */
export function splitCommands(text: string): string[] {
  const out: string[] = [];
  let depth = 0, quote = false, cur = "";
  for (let i = 0; i < text.length; i++) {
    if (!quote && text.startsWith("//", i)) i = (text.indexOf("\n", i) + 1 || text.length + 1) - 1;
    const c = text[i];
    if (c === undefined) break;
    if (c === '"') quote = !quote;
    if (!quote) depth += c === "(" || c === "{" ? 1 : c === ")" || c === "}" ? -1 : 0;
    if (!quote && (c === "\n" || (c === ";" && depth <= 0))) {
      out.push(cur);
      cur = "";
      depth = 0;
    } else cur += c;
  }
  out.push(cur);
  if (quote) {
    // A quote that is never closed spoils its own line only.
    const end = cur.indexOf("\n", cur.lastIndexOf('"'));
    if (end >= 0) out.splice(-1, 1, cur.slice(0, end), ...splitCommands(cur.slice(end)));
  }
  return out.map((s) => s.trim()).filter(Boolean);
}
