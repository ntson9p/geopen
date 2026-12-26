export const CSS = `
:host {
  display: block; position: relative; height: 480px; min-width: 0; min-height: 0; contain: layout paint; container-type: inline-size;
  --bg: #fff; --bar: #f7f8fa; --ink: #1f2733; --soft: #5b6675; --line: #d9dee5; --hover: #e9edf3; --on: #dbe8fd; --accent: #1a66d6; --bad: #b3261e;
  background: var(--bg); direction: ltr; writing-mode: horizontal-tb; contain-intrinsic-inline-size: min(640px, 92vw); max-width: 100%; color-scheme: light;
}
:host([hidden]) { display: none; }
/* Holds the figure open where a page gives it no height, such as 100% of a parent without one. */
:host::before { content: ""; display: block; height: 480px; max-height: 100%; }
:host(.dark) {
  --bg: #14171b; --bar: #1c2026; --ink: #e8ebef; --soft: #a3adba; --line: #323943; --hover: #2a3038; --on: #243a5e; --accent: #8ab8ff; --bad: #ffb4ab;
  color-scheme: dark;
}
* { box-sizing: border-box; }
[hidden] { display: none !important; }
/* The text is set here and not above, where rules of the page such as * { line-height: 2 } come first. */
.root {
  position: absolute; inset: 0; display: flex; flex-direction: column; overflow: hidden;
  color: var(--ink); font: 14px/1.4 system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", sans-serif; -webkit-text-size-adjust: 100%; text-align: left; letter-spacing: normal;
  text-transform: none; text-indent: 0; white-space: normal; word-spacing: normal; text-shadow: none; word-break: normal; hyphens: manual; direction: ltr;
}
button, input, select, textarea { font: inherit; color: inherit; margin: 0; letter-spacing: inherit; }
button { background: none; border: 0; padding: 0; cursor: pointer; touch-action: manipulation; -webkit-tap-highlight-color: transparent; border-radius: 8px; }
button:disabled { opacity: .35; cursor: default; }
:focus { outline: none; }
:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
:where(svg:not(.pic)) { width: 24px; height: 24px; display: block; overflow: visible; }
:where(svg:not(.pic)) path { fill: none; stroke: currentColor; stroke-width: 1.6; stroke-linecap: round; stroke-linejoin: round; }
:where(svg:not(.pic)) path.d { stroke-dasharray: 2 2.6; stroke-width: 1.3; }
:where(svg:not(.pic)) path.a { stroke: var(--accent); stroke-width: 1.8; }
:where(svg:not(.pic)) path.f { fill: var(--accent); fill-opacity: .16; stroke: none; }
:where(svg:not(.pic)) circle { fill: var(--accent); }
:where(svg:not(.pic)) text { fill: currentColor; font-weight: 600; font-family: inherit; }

.top { display: flex; align-items: center; gap: 2px; padding: 4px 6px; background: var(--bar); border-bottom: 1px solid var(--line); flex: none; }
.tools { display: flex; gap: 2px; overflow-x: auto; scrollbar-width: none; flex: 1; min-width: 0; }
.tools::-webkit-scrollbar { display: none; }
.tools.r { mask-image: linear-gradient(to left, #0003, #000 36px); } .tools.l { mask-image: linear-gradient(to right, #0003, #000 36px); }
.tools.l.r { mask-image: linear-gradient(to right, #0003, #000 36px, #000 calc(100% - 36px), #0003); }
.b { width: 40px; height: 40px; display: grid; place-items: center; position: relative; flex: none; }
.b:hover:not(:disabled) { background: var(--hover); }
.b[aria-pressed=true], .b[aria-checked=true], .b[aria-expanded=true] { background: var(--on); }
.b.drop::after { content: ""; position: absolute; right: 4px; bottom: 4px; border: 3px solid transparent; border-right-color: var(--soft); border-bottom-color: var(--soft); }
.b[hidden] + .sep { display: none; }
.sep { width: 1px; height: 24px; background: var(--line); margin: 0 4px; flex: none; }

.main { flex: 1; display: flex; min-height: 0; position: relative; }
.panel { width: 280px; flex: none; display: flex; flex-direction: column; border-right: 1px solid var(--line); background: var(--bg); min-height: 0; }
.rows { flex: 1; overflow: auto; overscroll-behavior: contain; padding: 4px 0; }
.empty { color: var(--soft); padding: 16px; }
.row { display: grid; grid-template-columns: 34px 1fr 34px; align-items: center; min-height: 38px; content-visibility: auto; contain-intrinsic-size: auto 38px; }
/* Three dots are not an accent. */
.row .b circle { fill: var(--soft); }
.row:hover { background: var(--bar); }
.row.sel { background: var(--on); }
.row.off .txt { opacity: .55; }
.row.undef .val { color: var(--bad); }
.eye { width: 34px; height: 38px; display: grid; place-items: center; }
.eye i { width: 14px; height: 14px; border-radius: 50%; border: 2px solid var(--c); background: var(--c); }
:host(.dark) .eye i { filter: brightness(1.7) saturate(.8); }
.eye:disabled { opacity: 1; }
.eye[aria-pressed=false] i { background: transparent; }
.txt { min-width: 0; text-align: left; padding: 6px 2px; border-radius: 4px; overflow-wrap: anywhere; cursor: default; user-select: text; width: 100%; }
.txt b { font-weight: 600; }
.txt .val { color: var(--soft); }
.txt .exact { font-weight: 500; }
.txt sub { font-size: .72em; line-height: 0; }
.slide { grid-column: 1 / -1; display: grid; grid-template-columns: 34px 1fr 34px; align-items: center; padding: 0 0 6px; }
.slide input { grid-column: 2; width: 100%; accent-color: var(--accent); min-height: 24px; }
.slide .tick { grid-column: 2; }
.tick { display: flex !important; gap: 8px; align-items: center; min-height: 26px; cursor: pointer; } .tick input { width: 18px !important; height: 18px; min-height: 0 !important; margin: 0; flex: none; accent-color: var(--accent); }
.slide .b { width: 34px; height: 28px; } .slide .b svg { width: 18px; }
.edit { width: 100%; padding: 5px 6px; border: 1px solid var(--accent); border-radius: 6px; background: var(--bg); }
.cmd { border-top: 1px solid var(--line); padding: 6px; position: relative; }
.cmd input { width: 100%; padding: 8px 10px; border: 1px solid var(--line); border-radius: 8px; background: var(--bg); }
.cmd input:focus { border-color: var(--accent); outline: none; }
.err { color: var(--bad); padding: 4px 6px 0; } .err:empty { display: none; }
.sugg { position: absolute; z-index: 4; left: 6px; right: 6px; bottom: 100%; background: var(--bg); border: 1px solid var(--line); border-radius: 8px; box-shadow: 0 6px 24px #0003; max-height: 220px; overflow: auto; }
.sugg button { display: block; width: 100%; text-align: left; padding: 7px 10px; border-radius: 0; }
.sugg button.hot, .sugg button:hover { background: var(--hover); }
.sugg small { color: var(--soft); }

.views { position: relative; flex: 1; display: flex; min-width: 0; min-height: 0; }
.view { flex: 1; position: relative; min-width: 0; min-height: 0; }
.view:not([hidden]) + .view { border-left: 1px solid var(--line); }
.view[hidden] { display: none; }
canvas { position: absolute; inset: 0; width: 100%; height: 100%; display: block; touch-action: none; user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; }
canvas:focus-visible { outline-offset: -3px; }
.corner { position: absolute; right: 8px; bottom: 8px; display: flex; flex-direction: column; gap: 4px; }
.corner.up { bottom: auto; top: 8px; flex-direction: row; }
.short .corner { flex-direction: row; } .short .corner.up { inset: 8px 8px auto auto; } .tiny .corner { display: none; }
.corner .b { width: 36px; height: 36px; background: var(--bg); border: 1px solid var(--line); opacity: .92; } .corner .b svg { width: 20px; height: 20px; }
.corner .b:hover { background: var(--hover); } .corner .b[aria-pressed=true] { background: var(--on); }
/* In a low view, what is told about the objects goes on over the things below. */
.tips { position: absolute; z-index: 1; inset: 10px 10px auto; display: grid; justify-items: start; gap: 8px; pointer-events: none; }
/* Beside the buttons if there is room */
.hint { max-width: max(100% - 90px, min(100%, 200px)); background: var(--bg); border: 1px solid var(--line); border-radius: 8px; padding: 5px 10px; opacity: .94; }
.corner.up:empty ~ .tips .hint { max-width: 100%; }
.hint b { font-weight: 600; } .hint span { color: var(--soft); } .hint:empty { display: none; }
.hint button { pointer-events: auto; color: var(--accent); font-weight: 600; padding: 4px 8px; margin-left: 6px; }

.pop { position: absolute; z-index: 5; background: var(--bg); border: 1px solid var(--line); border-radius: 12px; box-shadow: 0 8px 32px #0004; padding: 6px; max-height: calc(100% - 16px); overflow: auto; overscroll-behavior: contain; }
.item { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 38px; padding: 4px 12px 4px 8px; text-align: left; white-space: nowrap; }
.item:hover, .item:focus-visible { background: var(--hover); }
.item.pick[aria-checked=true] { background: var(--on); }
.item.wide { justify-content: space-between; } .item.wide input, .item.wide select { max-width: 130px; }
.item .tick { width: 24px; }
hr { border: 0; border-top: 1px solid var(--line); margin: 6px 0; }
.card { width: 272px; padding: 12px; display: grid; gap: 10px; }
.card .head, .sheet .head { font-weight: 700; font-size: 15px; display: flex; justify-content: space-between; align-items: center; overflow-wrap: anywhere; }
.field { display: grid; grid-template-columns: 96px 1fr; align-items: center; gap: 8px; }
.field > span { color: var(--soft); }
.field input[type=range] { width: 100%; accent-color: var(--accent); min-height: 26px; }
.field input:not([type]), .field input[type=text], .field select, .ask input, .ask textarea, .item select, .item input[type=number] { width: 100%; padding: 6px 8px; border: 1px solid var(--line); border-radius: 6px; background: var(--bg); }
.colors { display: grid; grid-template-columns: repeat(9, 1fr); gap: 4px; }
.colors button, .colors label { aspect-ratio: 1; border-radius: 50%; border: 2px solid transparent; background: var(--c); background-clip: padding-box; position: relative; overflow: hidden; cursor: pointer; }
.colors [aria-checked=true] { border-color: var(--ink); }
.colors label { background: conic-gradient(red, #ff0, lime, cyan, blue, #f0f, red); } .colors input { position: absolute; inset: 0; opacity: 0; width: 100%; height: 100%; cursor: pointer; }
.seg { display: flex; border: 1px solid var(--line); border-radius: 8px; overflow: hidden; }
.seg button { flex: 1; min-height: 32px; border-radius: 0; padding: 0 6px; } .seg button[aria-checked=true] { background: var(--on); }
.sheet { width: max-content; min-width: 236px; max-width: calc(100% - 16px); right: 8px; top: 8px; padding: 12px; display: flex; flex-direction: column; gap: 10px; }
.sheet .from { display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px; max-width: 280px; } .sheet .from label { color: var(--soft); }
.sheet .from input { width: 100%; padding: 5px 6px; border: 1px solid var(--line); border-radius: 6px; background: var(--bg); color: var(--ink); }
.sheet .cells { overflow: auto; min-height: 120px; border: 1px solid var(--line); border-radius: 8px; overscroll-behavior: contain; } .sheet .cells:empty { display: none; }
.sheet p { margin: 0; color: var(--soft); max-width: 240px; } .sheet .head .btn { padding: 2px 10px; min-height: 28px; font-weight: 400; font-size: 14px; margin: 0 4px 0 auto; }
table { border-collapse: separate; border-spacing: 0; width: 100%; font-variant-numeric: tabular-nums; }
th, td { padding: 4px 10px; text-align: right; white-space: nowrap; border-bottom: 1px solid var(--line); } tr:last-child > * { border-bottom: 0; }
thead th { position: sticky; top: 0; background: var(--bar); font-weight: 600; border-bottom: 1px solid var(--line) !important; } tbody th { font-weight: 400; background: var(--bar); }
th i { display: inline-block; width: 9px; height: 9px; border-radius: 50%; background: var(--c); margin-right: 5px; } :host(.dark) th i { filter: brightness(1.7) saturate(.8); }
td.gap { color: var(--soft); }
/* Tables of variation */
.pic { display: block; flex: none; } .pic text { font-weight: 400; }
.draw { grid-column: 1 / -1; display: block; width: 100%; padding: 2px 12px 10px; border-radius: 0; overflow-x: auto; overscroll-behavior-x: contain; text-align: left; }
.draw:empty { display: none; }
.study { right: 8px; top: 8px; width: max-content; max-width: calc(100% - 16px); padding: 12px; }
.study .head { font-weight: 700; font-size: 15px; display: flex; align-items: center; gap: 4px; overflow-wrap: anywhere; } .study .head span { flex: 1; margin-right: 8px; min-width: 0; }
.study .head .btn { padding: 2px 10px; min-height: 28px; font-weight: 400; font-size: 14px; }
.study .wide { overflow-x: auto; margin: 10px 0; padding: 2px; overscroll-behavior-x: contain; }
.study dl { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: 5px 14px; margin: 0; width: min-content; min-width: 100%; } .study dt { color: var(--soft); max-width: 130px; } .study dd { margin: 0; overflow-wrap: anywhere; }
.study p { margin: 4px 0 0; color: var(--soft); grid-column: 1 / -1; }
.ask { inset: 0; margin: auto; height: fit-content; width: min(320px, calc(100% - 24px)); padding: 16px; display: grid; gap: 10px; }
.ask label { font-weight: 600; } .ask small { color: var(--soft); }
.acts { display: flex; justify-content: flex-end; gap: 8px; }
.ask .acts { position: sticky; bottom: -16px; margin-bottom: -16px; padding: 6px 0 16px; background: var(--bg); }
.btn { padding: 8px 16px; border: 1px solid var(--line); min-height: 36px; } .btn:hover { background: var(--hover); }
.btn.go { background: var(--accent); border-color: var(--accent); color: var(--bg); font-weight: 600; }
.toast { position: absolute; left: 50%; bottom: 16px; transform: translateX(-50%); background: var(--ink); color: var(--bg); border-radius: 8px; padding: 8px 14px; z-index: 9; pointer-events: none; max-width: 90%; }
.fail { position: absolute; left: 50%; top: 50%; transform: translate(-50%, -50%); width: max-content; max-width: 90%; padding: 8px 16px; border: 1px solid var(--line); border-radius: 8px; background: var(--bg); text-align: center; pointer-events: none; z-index: 1; }
.fail.part { position: static; transform: none; width: auto; max-width: none; border: 0; border-radius: 0; flex: none; max-height: 30%; overflow: auto; pointer-events: auto; padding: 8px 12px; background: var(--bg); color: var(--bad); border-top: 1px solid var(--line); white-space: pre-line; text-align: left; overflow-wrap: anywhere; }
.sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
/* Many sliders scroll and leave room for the drawing. */
.low { position: absolute; left: 10px; bottom: 10px; display: flex; flex-direction: column; gap: 6px; align-items: flex-start; max-width: calc(100% - 70px); max-height: max(60%, 100px); pointer-events: none; }
.low > * { pointer-events: auto; }
.steps { flex: none; display: flex; align-items: center; background: var(--bg); border: 1px solid var(--line); border-radius: 8px; padding: 2px; max-width: 100%; opacity: .95; }
.steps .b { width: 34px; height: 34px; } .steps .b svg { width: 20px; height: 20px; }
.steps span { padding: 0 6px; font-variant-numeric: tabular-nums; white-space: nowrap; }
.steps em { font-style: normal; color: var(--soft); padding-right: 8px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
.row.later { opacity: .4; }
.facts { position: static; width: min(300px, 100%); max-height: none; padding: 10px 14px; animation: none; }
.facts .head { font-weight: 700; margin: 0 0 4px; font-size: 15px; } .facts p { margin: 4px 0; display: grid; grid-template-columns: 24px 1fr; } .facts b { font-weight: 600; }
.facts .yes i { color: #1b7f3b; } .facts .now i { color: #a15c00; } .facts .no { color: var(--soft); } .facts i { font-style: normal; font-weight: 700; } .facts small { color: var(--soft); }
:host(.dark) .facts .yes i { color: #7ddc98; } :host(.dark) .facts .now i { color: #ffc074; }
.sliders { display: flex; flex-wrap: wrap; gap: 2px 16px; max-width: min(320px, 100%); box-sizing: border-box; background: var(--bg); border: 1px solid var(--line); border-radius: 8px; padding: 6px 10px; opacity: .95; min-height: 0; overflow: auto; }
.sliders:empty { display: none; }
.sliders label { display: grid; grid-template-columns: minmax(64px, auto) 1fr; gap: 10px; align-items: center; flex: 1 0 min(200px, 100%); } .sliders .tick { flex: 0 1 auto; } .sliders input { width: 100%; accent-color: var(--accent); min-height: 26px; }

/* The tools get a row of their own as soon as they do not fit beside the other buttons. */
@container (max-width: 800px) {
  .top { flex-wrap: wrap; justify-content: flex-end; }
  .top > .sep { display: none; }
  .tools { order: 9; flex: 0 0 100%; border-top: 1px solid var(--line); padding-top: 4px; }
  .top > .b:first-child { margin-right: auto; }
}
@container (max-width: 640px) {
  .main { flex-direction: column-reverse; }
  .panel { width: 100%; height: 42%; border-right: 0; border-top: 1px solid var(--line); }
  .views { flex-direction: column; }
  .view:not([hidden]) + .view { border-left: 0; border-top: 1px solid var(--line); }
  .hint { max-width: 100%; }
  .corner.up { top: auto; bottom: 8px; right: 52px; }
  .view:not(.short) > .corner.up:not(:empty) ~ .low { bottom: 52px; }
}
/* The system's own colours: what is chosen has to stay visible, and colours that are offered have to be themselves. */
@media (forced-colors: active) {
  .eye i, .colors button, .colors label { forced-color-adjust: none; }
  .colors [aria-checked=true] { border-color: CanvasText; }
  .b[aria-pressed=true], .b[aria-checked=true], .b[aria-expanded=true], .seg button[aria-checked=true], .item.pick[aria-checked=true], .sugg button.hot, .row.sel {
    forced-color-adjust: none; background: Highlight; color: HighlightText; --accent: HighlightText; --soft: HighlightText; --ink: HighlightText; }
}
/* Phones zoom the page when a field with smaller letters gets the focus. */
@media (pointer: coarse) { input, select, textarea { font-size: 16px; } }
/* Two fingers do it better. */
@media (hover: none) { .corner [data-key^=zoom] { display: none; } }
@media (prefers-reduced-motion: no-preference) { .pop { animation: in .1s ease-out; } @keyframes in { from { opacity: 0; } } }
@media print { .top, .panel, .corner, .hint, .steps, .pop { display: none !important; } canvas { object-fit: contain; } }
`;
