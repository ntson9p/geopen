/** Types of the `geopen` package. */

export type Layout = "2d" | "3d" | "split";

export interface ObjectInfo {
  id: number;
  name: string;
  /** number, angle, text, point, vector, line, ray, segment, plane, circle, arc, conic, polygon, sphere, solid, curve */
  kind: string;
  /** Definition in the command language, for example `Circle(A, 3)`. */
  def: string;
  /** Current value as text. */
  value: string;
  defined: boolean;
  free: boolean;
  movable: boolean;
  num?: number;
  range?: [min: number, max: number, step: number];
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

export type Look = Partial<Pick<ObjectInfo, "color" | "fill" | "width" | "size" | "dash" | "visible" | "label" | "caption" | "fixed" | "ticks" | "range">>;

/** Thrown for commands that cannot be carried out. `message` is in the language of the figure. */
export class GeoPenError extends Error {
  /** syntax, type, arguments, unknown, equation, circular, kind, copy, name, taken, empty, file, version, readOnly, crash */
  readonly key: string;
  readonly detail: string;
}

/**
 * `<geo-pen>`. Attributes: `view` (2d, 3d, split), `readonly`, `toolbar`, `panel`, `controls`, `axes`, `grid` (`off` to hide),
 * `theme` (light, dark, auto), `lang` (en, vi), `src` (address of a saved drawing or of a text with commands).
 * Text inside the element is run as commands.
 *
 * Events: `ready`, `change` (`detail.dragging` is true while something moves), `error`.
 */
export class GeoPen extends HTMLElement {
  readonly ready: Promise<void>;
  readonly readOnly: boolean;
  layout: Layout;
  tool: string;
  get settings(): Settings;
  set settings(s: Partial<Settings>);
  readonly objects: readonly ObjectInfo[];
  /** Runs commands, one per line. Returns the names of the new objects. */
  run(commands: string): string[];
  /** Coordinates of a point or vector, or the value of a number (angles in radians). */
  value(name: string): number | number[] | undefined;
  /** Moves a free point or changes a free number. */
  set(name: string, value: number | readonly number[]): boolean;
  setStyle(names: string | readonly string[], look: Look): void;
  select(names: readonly string[]): void;
  delete(names: string | readonly string[]): void;
  undo(): boolean;
  redo(): boolean;
  clear(): void;
  fit(): void;
  /** Direction of the spatial view in degrees. */
  look(yaw: number, pitch: number): void;
  save(): string;
  load(data: string | object): void;
  svg(view?: "2d" | "3d"): string;
  png(options?: { view?: "2d" | "3d"; scale?: number }): Promise<Blob>;
  /** HTML that shows this drawing on another page. */
  embedCode(): string;
}

/** Address of `geopen.wasm`, if it is not next to the script. Call it before the first figure appears. */
export function setWasmUrl(url: string | URL): void;
export function splitCommands(text: string): string[];
export const LANGS: Record<string, { name: string; dict: Record<string, string> }>;

declare global {
  interface HTMLElementTagNameMap {
    "geo-pen": GeoPen;
  }
}
