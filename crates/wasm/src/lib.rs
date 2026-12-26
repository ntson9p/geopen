//! Browser bindings: a thin wrapper around [`geopen_core::engine::Engine`].

use geopen_core::engine::{Engine, Mods};
use geopen_core::expr::Error;
use geopen_core::{ops, tools};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
#[derive(Default)]
pub struct Figure {
    e: Engine,
    texts: Vec<String>,
}

/// `key|detail`; the page translates the key.
fn text(e: Error) -> String {
    format!("{}|{}", e.key, e.detail)
}

/// Bits: 1 shift, 2 ctrl or command, 4 alt, 8 touch.
fn mods(m: u32) -> Mods {
    Mods { shift: m & 1 > 0, add: m & 2 > 0, alt: m & 4 > 0, touch: m & 8 > 0 }
}

#[wasm_bindgen]
impl Figure {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Figure {
        Figure::default()
    }

    // Drawing
    pub fn resize(&mut self, view: usize, w: f64, h: f64) {
        self.e.resize(view, w, h);
    }
    pub fn changes(&mut self) -> u32 {
        self.e.take_changes()
    }
    /// Drawing commands; the texts they refer to are returned by `texts` afterwards.
    pub fn render(&mut self, view: usize, plain: bool) -> Vec<f32> {
        let l = if plain { self.e.render_plain(view) } else { self.e.render(view) };
        self.texts.clone_from(&l.texts);
        l.ops.clone()
    }
    pub fn texts(&mut self) -> Vec<String> {
        std::mem::take(&mut self.texts)
    }
    pub fn svg(&self, view: usize) -> String {
        self.e.svg(view)
    }
    pub fn tikz(&self, view: usize) -> String {
        self.e.tikz(view)
    }
    pub fn dark(&mut self, on: bool) {
        self.e.set_theme(on);
    }
    pub fn paper(&self) -> u32 {
        self.e.theme.paper
    }

    // Pointer and keys
    pub fn down(&mut self, view: usize, x: f64, y: f64, button: u8, m: u32) {
        self.e.pointer_down(view, x, y, button, mods(m));
    }
    #[wasm_bindgen(js_name = move)]
    pub fn move_to(&mut self, view: usize, x: f64, y: f64, pressed: bool, m: u32) {
        self.e.pointer_move(view, x, y, pressed, mods(m));
    }
    pub fn up(&mut self, view: usize, x: f64, y: f64, m: u32) {
        self.e.pointer_up(view, x, y, mods(m));
    }
    pub fn stop(&mut self) {
        self.e.pointer_cancel();
    }
    pub fn leave(&mut self) {
        self.e.pointer_leave();
    }
    pub fn at(&self, view: usize, x: f64, y: f64, touch: bool) -> Option<u32> {
        self.e.object_at(view, x, y, touch)
    }
    pub fn zoom(&mut self, view: usize, x: f64, y: f64, k: f64) {
        self.e.zoom(view, x, y, k);
    }
    /// How much larger a unit is on the y-axis than on the x-axis of the flat view
    pub fn ratio(&mut self, r: f64) {
        self.e.set_ratio(r);
    }
    /// The axis of the flat view under the pointer: 0 for x, 1 for y
    pub fn axis(&self, x: f64, y: f64) -> Option<usize> {
        self.e.axis_at([x, y])
    }
    pub fn pan(&mut self, view: usize, dx: f64, dy: f64) {
        self.e.pan(view, dx, dy);
    }
    pub fn orbit(&mut self, dx: f64, dy: f64) {
        self.e.orbit(dx, dy);
    }
    pub fn look(&mut self, yaw: f64, pitch: f64) {
        self.e.look(yaw, pitch);
    }
    /// `w` and `h`: size of the controls that cover the lower left corner; `right`: width of the
    /// buttons on the right.
    pub fn fit(&mut self, view: usize, w: f64, h: f64, right: f64) {
        self.e.fit_beside(view, [w, h, right]);
    }
    pub fn home(&mut self, view: usize) {
        self.e.home(view);
    }
    pub fn nudge(&mut self, view: usize, dx: f64, dy: f64, dz: f64) -> bool {
        self.e.nudge(view, dx, dy, dz)
    }
    pub fn escape(&mut self) {
        self.e.escape();
    }
    pub fn finish(&mut self) -> bool {
        self.e.finish()
    }

    // Construction
    pub fn tool(&mut self, id: &str) -> bool {
        self.e.set_tool(id)
    }
    pub fn answer(&mut self, s: &str) -> Result<(), String> {
        self.e.answer(s).map_err(text)
    }
    pub fn command(&mut self, s: &str) -> Result<Vec<u32>, String> {
        self.e.command(s).map_err(text)
    }
    pub fn redefine(&mut self, id: u32, s: &str) -> Result<(), String> {
        self.e.redefine(id, s).map_err(text)
    }
    pub fn rename(&mut self, id: u32, s: &str) -> Result<(), String> {
        self.e.rename(id, s).map_err(text)
    }
    pub fn delete(&mut self, ids: Vec<u32>) {
        self.e.delete(&ids);
    }
    #[wasm_bindgen(js_name = deleteSelected)]
    pub fn delete_selected(&mut self) {
        self.e.delete_selected();
    }
    pub fn clear(&mut self) {
        self.e.clear();
    }
    /// A part of the construction for pasting it here or elsewhere.
    pub fn copy(&self, ids: Vec<u32>) -> String {
        self.e.copy(&ids)
    }
    pub fn paste(&mut self, view: usize, s: &str) -> Result<(), String> {
        self.e.paste(view, s).map_err(text)
    }
    /// Makes a dependent point free.
    pub fn detach(&mut self, id: u32) -> Result<(), String> {
        self.e.free(id).map_err(text)
    }
    /// Yaw and pitch that show a flat object from the front.
    pub fn facing(&self, id: u32) -> Option<Vec<f64>> {
        self.e.facing(id).map(Vec::from)
    }
    pub fn relations(&self, ids: Vec<u32>) -> String {
        self.e.relations(&ids)
    }
    /// Shows the first `k` steps of the construction; everything for `undefined`.
    pub fn step(&mut self, k: Option<usize>) {
        self.e.set_step(k);
    }
    #[wasm_bindgen(js_name = clearTraces)]
    pub fn clear_traces(&mut self) {
        self.e.clear_traces();
    }
    /// Forgets the undo steps.
    pub fn forget(&mut self) {
        self.e.forget();
    }
    pub fn select(&mut self, ids: Vec<u32>) {
        self.e.select(&ids);
    }
    pub fn find(&self, name: &str) -> Option<u32> {
        self.e.doc.find(name)
    }
    /// Numbers of a value: `[x, y, z]` for points, `[v]` for numbers and angles.
    pub fn numbers(&self, id: u32) -> Option<Vec<f64>> {
        self.e.numbers(id)
    }
    /// Value of a function
    pub fn compute(&self, id: u32, x: f64) -> Option<f64> {
        self.e.at(id, x)
    }
    /// Table of values as JSON, see [`Engine::table`]
    pub fn table(&self, ids: Vec<u32>, from: &str, to: &str, step: &str) -> Result<String, String> {
        self.e.table(&ids, from, to, step).map_err(text)
    }
    pub fn set(&mut self, id: u32, x: f64, y: f64, z: f64, step: bool) -> bool {
        self.e.set_value(id, [x, y, z], step)
    }
    pub fn mark(&mut self) {
        self.e.mark();
    }
    pub fn style(&mut self, ids: Vec<u32>, patch: &str, step: bool) -> bool {
        self.e.style(&ids, patch, step)
    }
    /// Condition for showing objects, see [`Engine::set_when`].
    pub fn when(&mut self, ids: Vec<u32>, src: &str, step: bool) -> Result<(), String> {
        self.e.set_when(&ids, src, step).map_err(text)
    }
    pub fn settings(&mut self, patch: &str) -> bool {
        self.e.settings(patch)
    }
    pub fn undo(&mut self) -> bool {
        self.e.undo()
    }
    pub fn redo(&mut self) -> bool {
        self.e.redo()
    }
    #[wasm_bindgen(js_name = readOnly)]
    pub fn read_only(&mut self, on: bool) {
        self.e.set_read_only(on);
    }

    // State
    pub fn state(&self) -> String {
        self.e.state()
    }
    pub fn objects(&self) -> String {
        self.e.objects()
    }
    pub fn values(&self) -> String {
        self.e.values()
    }
    /// √2 for 1.41, if there is such a formula. Ask for it when nothing else is to be done.
    pub fn exact(&self, id: u32) -> Option<String> {
        self.e.exact(id)
    }
    /// Another text if `exact` can have changed. This is quick.
    #[wasm_bindgen(js_name = exactKey)]
    pub fn exact_key(&self, id: u32) -> String {
        self.e.exact_key(id)
    }
    /// See [`Engine::study`]
    pub fn study(&self, id: u32) -> Option<String> {
        self.e.study(id)
    }
    #[wasm_bindgen(js_name = studySvg)]
    pub fn study_svg(&self, id: u32, ink: &str, paper: Option<String>) -> Option<String> {
        self.e.study_svg(id, ink, paper.as_deref())
    }
    #[wasm_bindgen(js_name = studyTikz)]
    pub fn study_tikz(&self, id: u32) -> Option<String> {
        self.e.study_tikz(id)
    }
    pub fn unmet(&self) -> Vec<u32> {
        self.e.unmet()
    }
    pub fn save(&self) -> String {
        self.e.save()
    }
    pub fn load(&mut self, s: &str) -> Result<(), String> {
        self.e.load(s).map_err(text)
    }
}

/// Names of all commands with their argument types, for completion: `Circle(P,N)`.
#[wasm_bindgen]
pub fn commands() -> Vec<String> {
    let mut v: Vec<String> = ops::CMDS
        .iter()
        .map(|c| {
            let n = c.args.len() - usize::from(c.multi);
            let a: Vec<String> = c.args[..n].iter().map(|t| format!("{t:?}")).collect();
            format!("{}({})", c.name, a.join(","))
        })
        .collect();
    v.push("Polygon(P,P,P,…)".into());
    v.extend(ops::ALGEBRA.iter().filter(|a| !a.1.is_limit()).map(|a| format!("{}({})", a.0, if a.0 == "Solve" { "Equation" } else { "Formula" })));
    v.extend(["Limit(Formula,N)", "LimitAbove(Formula,N)", "LimitBelow(Formula,N)", "Derivative(Formula,N)", "Solve(Equation,N,N)", "Solve(Equation,Equation)"].map(String::from));
    v
}

#[wasm_bindgen]
pub fn tools() -> Vec<String> {
    tools::TOOLS.iter().map(|t| t.id.into()).collect()
}
