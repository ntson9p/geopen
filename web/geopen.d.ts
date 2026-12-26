/** Types of the `geopen` package. */

export type Layout = "2d" | "3d" | "split";

/** What a function study has found. Numbers are texts, like everything that can be exact: `√2`, `≈ 1.53`. */
export interface Study {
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
  rising: [string, string][];
  falling: [string, string][];
  constant: [string, string][];
  /** x and y of the local extrema */
  max: [string, string][]; min: [string, string][];
  /** y and all x where it is, or `?` if it is not known. Missing if there is none. */
  largest?: string[] | "?"; smallest?: string[] | "?";
  /** Where x goes, and where the function goes */
  limits: [string, string][];
  lines: { kind: "vertical" | "horizontal" | "oblique" | "unknown"; text?: string; side?: "left" | "right" | "both" }[];
  axis?: string; center?: string; period?: string; zeros?: string; start?: string;
}

export interface ObjectInfo {
  id: number;
  name: string;
  /** number, angle, boolean, text, point, vector, line, ray, segment, plane, circle, arc, conic, polygon, sphere, solid, curve, function,
   *  formula (with letters that have no value, or the solutions of an equation), study (a table of variation) */
  kind: string;
  /** Definition in the command language, for example `Circle(A, 3)`. */
  def: string;
  /** Current value as text. It starts with `≈` if it could not be proven, and is `≈ ?` if nothing is known. */
  value: string;
  defined: boolean;
  free: boolean;
  movable: boolean;
  num?: number;
  range?: [min: number, max: number, step: number];
  /** Of a `function`: the name of its variable, its formula with the names of sliders, and whether that contains none */
  var?: string;
  formula?: string;
  plain?: boolean;
  /** This number is drawn as an area, like an integral. */
  area?: boolean;
  /** Value of a `boolean` */
  on?: boolean;
  /** The object is drawn only while this is true, for example `a > 2`. */
  when?: string;
  /** The object that this one is a part of, such as the polygon of a side. */
  owner?: number;
  color: string;
  fill: number;
  width: number;
  size: number;
  /** 0 solid, 1 dashed, 2 dotted */
  dash: number;
  visible: boolean;
  label: "none" | "name" | "value" | "both" | "caption";
  caption: string;
  fixed: boolean;
  /** Marks on segments and angles that show equal sizes. */
  ticks: number;
  /** Leaves marks behind when it moves. */
  trace: boolean;
}

export interface Relation {
  /** same, on, parallel, perpendicular, sameLine, coplanar, equalLength, equalRadius, concentric, tangent, center, inside, equalArea,
   *  congruent, similar, equalVolume, equal, complementary, supplementary, collinear, concyclic, concurrent, ratio */
  key: string;
  /** The ratio, for example `1 : 2` */
  detail: string;
  /** Holds in the drawing as it is. */
  now: boolean;
  /** Holds in all random positions that were tried, which is strong evidence but not a proof. */
  always: boolean;
}

export interface Settings {
  axes: boolean;
  axes3: boolean;
  grid: boolean;
  grid3: boolean;
  snap: boolean;
  digits: number;
  font: number;
  perspective: boolean;
}

export type Look = Partial<Pick<ObjectInfo, "color" | "fill" | "width" | "size" | "dash" | "visible" | "label" | "caption" | "fixed" | "ticks" | "trace" | "range" | "when">>;

/** Thrown for commands that cannot be carried out. `message` is in the language of the figure. */
export class GeoPenError extends Error {
  /** syntax, type, arguments, unknown, command, equation, circular, kind, copy, name, taken, empty, condition, file, version, readOnly, crash,
   *  and for functions: none (nothing was found), range (it needs one), many (too many results), flat (true everywhere on a part of the axis),
   *  graph (not the graph of a function), infunction (a command that cannot stand in a formula), rows (too many rows in a table) */
  readonly key: string;
  readonly detail: string;
}

/**
 * `<geo-pen>`. Attributes: `view` (2d, 3d, split), `readonly`, `toolbar` (`off`, or
 * a list such as `move | point intersect | segment line | circle`), `panel`, `controls`, `axes`, `grid` (`off` to hide),
 * `steps` (buttons that play the construction), `theme` (light, dark, auto), `lang` (en, vi), `src` (address of a saved drawing or of a text with commands).
 * Text inside the element is run as commands.
 *
 * Events: `ready`, `change` (`detail.dragging` is true while something moves), `error`. A command in the content that is wrong gives an
 * `error` event and a message; the others are carried out.
 */
export class GeoPen extends HTMLElement {
  readonly ready: Promise<void>;
  /** The attribute `readonly` */
  readOnly: boolean;
  /** These four can be set before the figure is ready. All methods have to wait for `ready`. */
  layout: Layout;
  tool: string;
  get settings(): Settings;
  set settings(s: Partial<Settings>);
  readonly objects: readonly ObjectInfo[];
  /** Runs commands, one per line. `//` starts a comment. Returns the names of the new objects. */
  run(commands: string): string[];
  /** Coordinates of a point or vector, the value of a number (angles in radians), or true or false. For functions, `at` is the x:
   *  `value("f", 2)`, undefined where the function has no value. */
  value(name: string, at?: number): number | boolean | number[] | undefined;
  /** The exact value of a number or a point, for example `√2` or `(π/6, 1/2)`. Undefined if there is no short formula for it,
   *  or if the decimal number is exact. */
  exact(name: string): string | undefined;
  /** Everything that `Study(f)` has found, by the name of the study. Undefined if there is no table at the moment. */
  study(name: string): Study | undefined;
  /** The table of variation as an SVG picture. `ink` is the colour of the lines. Without `paper`, the picture is transparent. */
  studySvg(name: string, ink?: string, paper?: string): string | undefined;
  /** The table of variation for LaTeX documents that use the package `tkz-tab`. */
  studyTikz(name: string): string | undefined;
  /** Moves a free point, or changes a free number or a check box. */
  set(name: string, value: number | boolean | readonly number[]): boolean;
  /** Changes the look. `when: "a > 2"` shows objects only under a condition, `when: ""` always. */
  setStyle(names: string | readonly string[], look: Look): void;
  select(names: readonly string[]): void;
  delete(names: string | readonly string[]): void;
  undo(): boolean;
  redo(): boolean;
  clear(): void;
  fit(): void;
  /** Length of 1 on the y-axis compared with the x-axis, in the plane view. 1 is usual; functions like 100 x² need less. */
  ratio: number;
  /** Direction of the spatial view in degrees. */
  look(yaw: number, pitch: number, smooth?: boolean): void;
  /** Shows a flat object of the spatial view from the front. */
  face(name: string, smooth?: boolean): boolean;
  /** What two to four objects have to do with each other. */
  relations(names: readonly string[]): Relation[];
  /** Number of steps of the construction. Setting it changes the attribute `steps`. */
  get steps(): number;
  set steps(shown: boolean | string | null | undefined);
  /** The last step that is shown; `undefined` for the whole drawing. */
  step: number | undefined;
  save(): string;
  load(data: string | object): void;
  svg(view?: "2d" | "3d"): string;
  /** The drawing for LaTeX documents that use the package `tikz`. */
  tikz(view?: "2d" | "3d"): string;
  png(options?: { view?: "2d" | "3d"; scale?: number }): Promise<Blob>;
  /** HTML that shows this drawing on another page. */
  embedCode(): string;
}

/** Address of `geopen.wasm`, if it is not next to the script. Call it before the first figure appears. */
export function setWasmUrl(url: string | URL): void;
export function splitCommands(text: string): string[];
/** Texts of the interface. Add a language with `LANGS.fr = { name: "Français", dict: { … } }` before the first figure appears. */
export const LANGS: Record<string, { name: string; dict: Record<string, string> }>;
/** Names of all icons, tools and commands (with the kinds of their arguments), and the standard toolbars. */
export const ICONS: string[];
export function toolNames(): string[];
export function commandForms(): string[];
export const TOOLBARS: Record<"2d" | "3d", { id: string; tools: string[] }[]>;

declare global {
  interface HTMLElementTagNameMap {
    "geo-pen": GeoPen;
  }
}
