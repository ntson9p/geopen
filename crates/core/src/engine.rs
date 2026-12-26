//! The whole program behind the user interface: pointer events and commands go in,
//! drawings and state come out.

use crate::doc::*;
use crate::draw::*;
use crate::expr::*;
use crate::function::with_doubt;
use crate::json::*;
use crate::math::*;
use crate::ops::{self, Kind, Op, Ty};
use crate::show;
use crate::tools::*;
use crate::value::*;
use crate::view::*;
use crate::view2::*;
use crate::view3::*;
use std::collections::HashSet;
use std::sync::Arc;

/// 0 is the flat view, 1 the spatial one.
pub type ViewNo = usize;

pub mod button {
    pub const PRIMARY: u8 = 0;
    pub const PAN: u8 = 1;
}

/// Held keys and the kind of pointer.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mods {
    pub shift: bool,
    /// Ctrl or Command
    pub add: bool,
    pub alt: bool,
    pub touch: bool,
}

/// What changed since the last call of [`Engine::take_changes`].
pub mod change {
    pub const VIEW2: u32 = 1;
    pub const VIEW3: u32 = 2;
    pub const DRAW: u32 = 3;
    /// Objects or their values
    pub const OBJECTS: u32 = 4;
    /// Tool, selection, prompt, undo
    pub const STATE: u32 = 8;
    /// Only values, while something is dragged
    pub const VALUES: u32 = 16;
}

struct Pick {
    /// Expression text for the object, for example `A` or `Edge(p, 3)`
    text: String,
    kind: Kind,
    /// Position for previews and for points above others
    at: V3,
    before: Snapshot,
}

enum Drag {
    None,
    Points { ids: Vec<(Id, V3)>, from: V3, vertical: bool },
    Label(Id, [f32; 2]),
    Text(Id, V3, V3),
    Pan,
    Orbit,
    /// Draws with the tool from the start to the end of the drag
    Tool,
    Box,
    /// Stretches the drawing along an axis
    Axis(usize),
}

pub struct Engine {
    pub doc: Doc,
    pub set: Settings,
    pub theme: Theme,
    pub v2: View2,
    pub v3: View3,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    tool: &'static Tool,
    picks: Vec<Pick>,
    /// Form that waits for a number, as an index into the tool's forms
    ask: Option<Ask>,
    pub selected: Vec<Id>,
    hover: Option<Id>,
    preview: Option<Doc>,
    drag: Drag,
    start: [f64; 2],
    last: [f64; 2],
    moved: bool,
    /// The view of the last click
    touched: ViewNo,
    /// Free point that moves up and down in the spatial view
    vertical: Option<Id>,
    style_from: Option<Id>,
    changes: u32,
    list: DrawList,
    read_only: bool,
    traces: Vec<(Id, Value)>,
    /// Shows only the first objects, for playing the construction
    step: Option<usize>,
    /// Message for the user that the last action left
    notice: Option<Error>,
}

#[derive(Clone, Debug, PartialEq)]
enum Ask {
    Number(usize),
    Text(V3),
}

const UNDO_LIMIT: usize = 200;

impl Default for Engine {
    fn default() -> Engine {
        Engine::new()
    }
}

impl Engine {
    pub fn new() -> Engine {
        Engine {
            doc: Doc::new(), set: Settings::default(), theme: LIGHT, v2: View2::default(), v3: View3::default(),
            undo: vec![], redo: vec![], tool: &TOOLS[0], picks: vec![], ask: None, selected: vec![], hover: None,
            preview: None, drag: Drag::None, start: [0.0; 2], last: [0.0; 2], moved: false, touched: 0, vertical: None,
            style_from: None, changes: u32::MAX, list: DrawList::default(), read_only: false,
            traces: vec![], step: None, notice: None,
        }
    }

    /// Bits of [`change`]; each change is reported once.
    pub fn take_changes(&mut self) -> u32 {
        std::mem::take(&mut self.changes)
    }
    fn touch(&mut self, c: u32) {
        self.changes |= c;
    }
    pub fn set_theme(&mut self, dark: bool) {
        self.theme = if dark { DARK } else { LIGHT };
        self.touch(change::DRAW);
    }
    /// Points can still be moved, but nothing can be created, deleted or restyled.
    pub fn set_read_only(&mut self, on: bool) {
        self.read_only = on;
        if on {
            self.set_tool("move");
        }
    }
    pub fn resize(&mut self, view: ViewNo, w: f64, h: f64) {
        let (w, h) = (w.clamp(1.0, 1e5), h.clamp(1.0, 1e5));
        if view == 0 { self.v2.resize(w, h) } else { self.v3.resize(w, h) }
        self.touch(change::DRAW);
    }

    // -------------------------------------------------------------------- drawing

    fn draw_into(&self, view: ViewNo, theme: Theme, plain: bool, out: &mut DrawList) {
        let picked: Vec<Id>;
        let selected: &[Id] = if plain {
            &[]
        } else if self.picks.is_empty() {
            &self.selected
        } else {
            picked = self.picks.iter().filter_map(|p| self.doc.find(&p.text)).collect();
            &picked
        };
        let shown = self.shown();
        let doc = if plain { &*shown } else { self.preview.as_ref().unwrap_or(&shown) };
        let sc = Scene { doc, set: &self.set, theme, selected, hover: self.hover.filter(|_| !plain), traces: &self.traces };
        if view == 0 { self.v2.render(&sc, out) } else { self.v3.render(&sc, out) }
        if let (Drag::Box, true, false) = (&self.drag, self.moved, plain) {
            let (a, b) = (self.start, self.last);
            out.begin();
            out.poly(&[a, [b[0], a[1]], b, [a[0], b[1]]], true);
            out.fill(theme.accent, 0.12);
            out.stroke(theme.accent, 0.8, 1.0, 0);
        }
    }
    pub fn render(&mut self, view: ViewNo) -> &DrawList {
        let mut out = std::mem::take(&mut self.list);
        out.clear();
        self.draw_into(view, self.theme, false, &mut out);
        self.list = out;
        &self.list
    }
    pub fn svg(&self, view: ViewNo) -> String {
        let mut out = DrawList::default();
        self.draw_into(view, self.theme, true, &mut out);
        let (w, h) = if view == 0 { (self.v2.w, self.v2.h) } else { (self.v3.w, self.v3.h) };
        out.to_svg(w, h, &self.theme)
    }
    /// For LaTeX; always in light colours.
    pub fn tikz(&self, view: ViewNo) -> String {
        let mut out = DrawList::default();
        self.draw_into(view, LIGHT, true, &mut out);
        let (w, h) = if view == 0 { (self.v2.w, self.v2.h) } else { (self.v3.w, self.v3.h) };
        out.to_tikz(w, h)
    }
    /// The drawing without selection marks, for image export.
    pub fn render_plain(&mut self, view: ViewNo) -> &DrawList {
        let mut out = std::mem::take(&mut self.list);
        out.clear();
        self.draw_into(view, self.theme, true, &mut out);
        self.list = out;
        &self.list
    }

    fn hits_in(&self, view: ViewNo, s: [f64; 2], tol: f64) -> Vec<Hit> {
        let doc = self.shown();
        if view == 0 { self.v2.hits(&doc, &self.set, s, tol) } else { self.v3.hits(&doc, &self.set, s, tol) }
    }

    // -------------------------------------------------------------------- playing the construction

    /// Objects in the order in which they appear; parts come with their whole, even if that is hidden.
    fn stages(&self) -> Vec<Id> {
        let seen: HashSet<Id> = self.doc.iter().filter(|(n, _)| n.style.visible).map(|(n, _)| n.owner.unwrap_or(n.id)).collect();
        self.doc.iter().map(|(n, _)| n.id).filter(|i| seen.contains(i)).collect()
    }
    /// The construction up to the current step.
    fn shown(&self) -> std::borrow::Cow<'_, Doc> {
        let Some(k) = self.step else { return std::borrow::Cow::Borrowed(&self.doc) };
        let seen = &self.stages()[..k.min(self.stages().len())];
        let mut d = self.doc.clone();
        for (n, _) in self.doc.iter() {
            if !seen.contains(&n.owner.unwrap_or(n.id)) {
                d.set_style(n.id, |s| s.visible = false);
            }
        }
        std::borrow::Cow::Owned(d)
    }
    /// Shows the first `k` steps, or everything.
    pub fn set_step(&mut self, k: Option<usize>) {
        self.step = k.map(|k| k.min(self.stages().len()));
        self.hover = None;
        self.touch(change::DRAW | change::STATE);
    }

    // -------------------------------------------------------------------- traces

    /// Remembers where the objects that leave a trace are now.
    fn leave_traces(&mut self) {
        let doc = &self.doc;
        for (n, v) in doc.iter().filter(|(n, v)| n.style.trace && doc.is_shown(n) && v.is_defined()) {
            if !matches!(v, Value::Num(_) | Value::Area(_) | Value::Text { .. } | Value::Solid(_) | Value::Plane(_))
                && self.traces.iter().rev().take(64).find(|t| t.0 == n.id).is_none_or(|t| t.1 != *v)
            {
                self.traces.push((n.id, v.clone()));
            }
        }
        // A graph has many more lines than anything else.
        let graph = |t: &(Id, Value)| matches!(t.1, Value::Function(_));
        let mut many = self.traces.iter().filter(|t| graph(t)).count().saturating_sub(100);
        self.traces.retain(|t| {
            let old = many > 0 && graph(t);
            many -= usize::from(old);
            !old
        });
        const MAX: usize = 3000;
        if self.traces.len() > MAX {
            self.traces.drain(..self.traces.len() - MAX);
        }
    }
    pub fn clear_traces(&mut self) {
        self.traces.clear();
        self.touch(change::DRAW | change::STATE);
    }

    // -------------------------------------------------------------------- comparing and copying

    /// Relations between objects as a JSON list, see [`crate::relate`].
    pub fn relations(&self, ids: &[Id]) -> String {
        let mut s = String::from("[");
        for (i, r) in crate::relate::relations(&self.doc, ids).iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let mut o = ObjW::new(&mut s);
            o.str("key", r.key).str("detail", &r.detail).bool("now", r.now).bool("always", r.always);
            o.end();
        }
        s.push(']');
        s
    }
    /// The objects and what they are made of as a small construction of their own.
    pub fn copy(&self, ids: &[Id]) -> String {
        let all = self.doc.closure(ids);
        let mut s = String::new();
        let mut o = ObjW::new(&mut s);
        o.str("app", "geopen").num("version", 1.0);
        let mut t = String::new();
        self.doc.write_some(&mut t, |i| all.contains(&i));
        o.raw("objects", &t);
        t.clear();
        t.push('[');
        for (i, n) in ids.iter().filter_map(|&i| self.doc.get(i).filter(|_| i >= FIRST_ID)).enumerate() {
            if i > 0 {
                t.push(',');
            }
            quote(&mut t, &n.name);
        }
        t.push(']');
        o.raw("copied", &t);
        o.end();
        s
    }
    /// Adds a copied part, a little to the side, and selects it.
    pub fn paste(&mut self, view: ViewNo, src: &str) -> Result<(), Error> {
        if self.read_only {
            return err("readOnly", "");
        }
        let j = Json::parse(src).filter(|j| j.str("app") == Some("geopen"));
        let Some(j) = j else { return err("file", "") };
        let part = Doc::read_objects(j.arr("objects").unwrap_or(&[]))?;
        // On an empty page the copy goes where the original was.
        let step = |scale: f64| if self.doc.iter().next().is_none() { 0.0 } else { nice_step(30.0 / scale) };
        let k = step(self.v3.scale);
        let by = if view == 0 { v3(step(self.v2.scale), -step(self.v2.sy()), 0.0) } else { v3(k, k, 0.0) };
        let names: Vec<&str> = j.arr("copied").unwrap_or(&[]).iter().filter_map(Json::as_str).collect();
        let picked: Vec<usize> = part.iter().enumerate().filter(|(_, (n, _))| names.contains(&n.name.as_str())).map(|(i, _)| i).collect();
        let ids = self.edit(|d| Ok(d.insert(&part, by)))?;
        self.set_tool("move");
        self.select(&picked.iter().filter_map(|&i| ids.get(i).copied()).collect::<Vec<_>>());
        Ok(())
    }
    /// Turns a point that depends on others into a free one.
    pub fn free(&mut self, id: Id) -> Result<(), Error> {
        let Value::Point(p) = *self.doc.value(id) else { return err("type", "") };
        self.redefine(id, &format!("({}, {}, {})", show_num(p.x), show_num(p.y), show_num(p.z)))
    }
    /// Direction from which a flat object is seen from the front.
    pub fn facing(&self, id: Id) -> Option<[f64; 2]> {
        let mut n = self.doc.value(id).plane()?.n;
        if n.dot(self.v3.e()) < -1e-9 {
            n = -n;
        }
        // Looking down, x goes to the right.
        let yaw = if hypot(n.x, n.y) < 1e-9 { -PI / 2.0 } else { n.y.atan2(n.x) };
        Some([yaw, n.z.clamp(-1.0, 1.0).asin()])
    }
    /// Forgets the steps that could be undone.
    pub fn forget(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.touch(change::STATE);
    }
    /// Topmost object at a position.
    pub fn object_at(&self, view: ViewNo, x: f64, y: f64, touch: bool) -> Option<Id> {
        self.hits_in(view, [x, y], tolerance(touch)).first().map(|h| h.id)
    }

    // -------------------------------------------------------------------- undo

    fn record(&mut self, before: Snapshot) {
        self.undo.push(before);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.touch(change::DRAW | change::OBJECTS | change::STATE);
    }
    fn after_restore(&mut self) {
        let doc = &self.doc;
        self.selected.retain(|&i| doc.get(i).is_some());
        // The next object may get the number of one that is gone.
        self.traces.retain(|t| doc.get(t.0).is_some_and(|n| n.style.trace));
        self.hover = None;
        self.vertical = None;
        self.style_from = None;
        self.preview = None;
        self.touch(change::DRAW | change::OBJECTS | change::STATE);
    }
    /// Takes back the last click of an unfinished tool, or else the last action.
    pub fn undo(&mut self) -> bool {
        self.ask = None;
        (self.drag, self.moved) = (Drag::None, false);
        if let Some(p) = self.picks.pop() {
            self.doc.restore(&p.before);
            self.after_restore();
            return true;
        }
        let Some(s) = self.undo.pop() else { return false };
        self.redo.push(self.doc.snapshot());
        self.doc.restore(&s);
        self.after_restore();
        true
    }
    pub fn redo(&mut self) -> bool {
        self.cancel();
        let Some(s) = self.redo.pop() else { return false };
        self.undo.push(self.doc.snapshot());
        self.doc.restore(&s);
        self.after_restore();
        true
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() || !self.picks.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Runs a change of the construction as one undoable step.
    fn edit<T>(&mut self, f: impl FnOnce(&mut Doc) -> Result<T, Error>) -> Result<T, Error> {
        self.cancel();
        self.step = None;
        let before = self.doc.snapshot();
        match f(&mut self.doc) {
            Ok(v) => {
                self.record(before);
                self.after_restore();
                Ok(v)
            }
            Err(e) => {
                self.doc.restore(&before);
                Err(e)
            }
        }
    }

    // -------------------------------------------------------------------- commands

    /// Runs one line of input and returns the ids of the new objects.
    pub fn command(&mut self, src: &str) -> Result<Vec<Id>, Error> {
        if self.read_only {
            return err("readOnly", src);
        }
        let line = 1.6 * self.set.font as f64 / self.v2.sy();
        let ids = self.edit(|d| {
            let before = d.next_id();
            let (ids, _) = d.define_with_sliders(src, None)?;
            corners(d, &ids);
            paint(d, &ids.iter().copied().filter(|&i| i >= before).collect::<Vec<_>>());
            // A new text goes below those that are at its place already.
            for &id in &ids {
                if id < before || d.kind(id) != Kind::Text {
                    continue;
                }
                let taken: Vec<V3> = d.iter().filter(|(n, _)| n.id != id).filter_map(|(_, v)| if let Value::Text { at, .. } = v { Some(*at) } else { None }).collect();
                let mut p = ORIGIN;
                while taken.iter().any(|t| t.dist(p) < 0.9 * line) {
                    p.y -= line;
                }
                d.set_state(id, [p.x, p.y, p.z]);
                d.update(&[id]);
            }
            Ok(ids)
        })?;
        self.notice = ids.last().and_then(|&i| self.no_limit(i));
        Ok(ids)
    }
    /// Why there is no limit, if this should have been one
    fn no_limit(&self, id: Id) -> Option<Error> {
        let n = self.doc.get(id).filter(|n| n.op.is_limit() && !self.doc.value(id).is_defined())?;
        match self.doc.limit_text(n.op, &n.args) {
            None => err::<()>("limitless", "").err(),
            Some(t) if t.starts_with('?') => err::<()>("sides", "").err(),
            _ => None,
        }
    }
    pub fn redefine(&mut self, id: Id, src: &str) -> Result<(), Error> {
        self.edit(|d| d.define_with_sliders(src, Some(id)).map(|_| ()))
    }
    pub fn rename(&mut self, id: Id, name: &str) -> Result<(), Error> {
        if self.doc.lookup(name.trim()) == Some(id) {
            return Ok(());
        }
        self.edit(|d| d.rename(id, name))
    }
    pub fn delete(&mut self, ids: &[Id]) {
        if !self.read_only && ids.iter().any(|&i| i >= FIRST_ID && self.doc.get(i).is_some()) {
            let ids = ids.to_vec();
            let _ = self.edit(|d| {
                d.delete(&ids);
                Ok(())
            });
        }
    }
    pub fn delete_selected(&mut self) {
        let ids = std::mem::take(&mut self.selected);
        self.delete(&ids);
        self.touch(change::STATE);
    }
    pub fn clear(&mut self) {
        let digits = self.set.digits as usize;
        let _ = self.edit(|d| {
            *d = Doc::new();
            d.set_digits(digits);
            Ok(())
        });
        self.traces.clear();
        self.selected.clear();
    }
    /// Sets a free number (slider, in radians for angles) or, with several values, a point.
    pub fn set_value(&mut self, id: Id, v: [f64; 3], step: bool) -> bool {
        let Some(n) = self.doc.get(id).filter(|n| matches!(n.op, Op::Free | Op::PointOn | Op::PointIn)) else { return false };
        if n.st == v || v.iter().any(|x| !x.is_finite()) {
            return false;
        }
        let point = n.kind == Kind::Point;
        if step {
            // Points of an unfinished tool are no part of the step.
            let before = self.picks.first().map_or_else(|| self.doc.snapshot(), |p| p.before.clone());
            self.record(before);
        }
        if point {
            self.doc.move_point(id, v3(v[0], v[1], v[2]));
        } else {
            self.doc.set_state(id, v);
        }
        // An unfinished tool goes on, for example while a slider plays. Escape must not take this change back.
        if let Some(n) = self.doc.get(id).map(|n| n.st) {
            for p in &mut self.picks {
                if let Some(old) = p.before.iter_mut().find(|n| n.id == id) {
                    Arc::make_mut(old).st = n;
                }
            }
        }
        self.doc.update(&[id]);
        self.leave_traces();
        self.touch(change::DRAW | change::VALUES);
        true
    }
    /// Coordinates of a point or vector, or the value of a number or angle.
    pub fn numbers(&self, id: Id) -> Option<Vec<f64>> {
        match self.doc.value(id) {
            Value::Point(p) | Value::Vector { v: p, .. } => Some(vec![p.x, p.y, p.z]),
            Value::Num(n) => Some(vec![n.v]),
            Value::Area(a) => Some(vec![a.v]),
            Value::Bool(b) => Some(vec![*b as u8 as f64]),
            Value::Angle(a) => Some(vec![a.v]),
            // ∞ is a number in JavaScript.
            Value::Undef => match &*self.doc.limit_text(self.doc.get(id)?.op, &self.doc.get(id)?.args)? {
                "∞" => Some(vec![f64::INFINITY]),
                "−∞" => Some(vec![f64::NEG_INFINITY]),
                _ => None,
            },
            _ => None,
        }
    }
    /// Remembers the present state, so that a following series of small changes is one step.
    pub fn mark(&mut self) {
        let before = self.doc.snapshot();
        self.record(before);
    }
    /// Shows objects only while a condition is true; an empty text shows them always.
    /// `step` starts a new undo step.
    pub fn set_when(&mut self, ids: &[Id], src: &str, step: bool) -> Result<(), Error> {
        if !src.trim().is_empty() {
            parse_condition(src, &self.doc)?;
        }
        self.edit(|d| ids.iter().try_for_each(|&id| d.set_when(id, src)))?;
        if !step {
            self.undo.pop();
        }
        Ok(())
    }
    /// Changes the look of objects. `step` starts a new undo step.
    pub fn style(&mut self, ids: &[Id], patch: &str, step: bool) -> bool {
        let Some(j) = Json::parse(patch) else { return false };
        self.settle();
        if step {
            self.mark();
        }
        for &id in ids {
            let range = self.doc.get(id).map(|n| n.style.range);
            self.doc.set_style(id, |s| read_style(&j, s));
            if self.doc.get(id).map(|n| n.style.range) != range {
                // Paths follow the slider from end to end.
                self.doc.update(&[id]);
                self.touch(change::VALUES);
            }
            if !self.doc.get(id).is_some_and(|n| n.style.trace) {
                self.traces.retain(|t| t.0 != id);
            }
        }
        self.touch(change::DRAW | change::OBJECTS);
        true
    }
    pub fn settings(&mut self, patch: &str) -> bool {
        let Some(j) = Json::parse(patch) else { return false };
        self.set.read(&j);
        self.doc.set_digits(self.set.digits as usize);
        self.v3.perspective = self.set.perspective;
        self.touch(change::DRAW | change::OBJECTS | change::STATE);
        true
    }
    pub fn select(&mut self, ids: &[Id]) {
        self.selected = ids.iter().copied().filter(|&i| i >= FIRST_ID && self.doc.get(i).is_some()).collect();
        self.vertical = None;
        self.touch(change::DRAW | change::STATE);
    }

    // -------------------------------------------------------------------- views

    pub fn zoom(&mut self, view: ViewNo, x: f64, y: f64, k: f64) {
        if !k.is_finite() || k <= 0.0 {
            return;
        }
        if view == 0 {
            self.v2.zoom([x, y], k);
            self.touch(change::VIEW2);
        } else {
            self.v3.zoom([x, y], k);
            self.touch(change::VIEW3);
        }
    }
    /// Makes a unit on the y-axis of the flat view `ratio` times as large as one on the x-axis.
    pub fn set_ratio(&mut self, ratio: f64) {
        if ratio.is_finite() && ratio > 0.0 {
            let o = self.v2.at(ORIGIN);
            let seen = o[0] >= 0.0 && o[0] <= self.v2.w && o[1] >= 0.0 && o[1] <= self.v2.h;
            self.v2.stretch(if seen { o } else { [self.v2.w / 2.0, self.v2.h / 2.0] }, 1.0, ratio / self.v2.ratio);
            self.touch(change::VIEW2 | change::STATE);
        }
    }
    pub fn pan(&mut self, view: ViewNo, dx: f64, dy: f64) {
        if view == 0 {
            self.v2.pan(dx, dy);
            self.touch(change::VIEW2);
        } else {
            self.v3.pan(dx, dy);
            self.touch(change::VIEW3);
        }
    }
    pub fn orbit(&mut self, dx: f64, dy: f64) {
        self.v3.orbit(dx, dy);
        self.touch(change::VIEW3);
    }
    pub fn look(&mut self, yaw: f64, pitch: f64) {
        self.v3.set(yaw, pitch);
        self.touch(change::VIEW3);
    }
    pub fn fit(&mut self, view: ViewNo) {
        self.fit_beside(view, [0.0; 3]);
    }
    /// Shows everything and leaves room for controls.
    pub fn fit_beside(&mut self, view: ViewNo, cover: Cover) {
        let cover = cover.map(|v| if v.is_finite() { v.max(0.0) } else { 0.0 });
        if view == 0 { self.v2.fit(&self.doc, cover) } else { self.v3.fit(&self.doc, cover) }
        self.touch(change::DRAW | change::STATE);
    }
    pub fn home(&mut self, view: ViewNo) {
        if view == 0 { self.v2.reset() } else { self.v3.reset() }
        self.touch(change::DRAW | change::STATE);
    }

    // -------------------------------------------------------------------- tools

    pub fn tool(&self) -> &'static str {
        self.tool.id
    }
    pub fn set_tool(&mut self, id: &str) -> bool {
        let Some(t) = find_tool(id) else { return false };
        if self.read_only && t.mode != Mode::Move {
            return false;
        }
        self.cancel();
        self.tool = t;
        self.style_from = None;
        self.hover = None;
        self.notice = None;
        if t.mode != Mode::Move {
            self.step = None;
            self.selected.clear();
        }
        self.touch(change::DRAW | change::STATE);
        true
    }
    /// Changes from outside end an unfinished tool first; otherwise Escape would take them back too.
    fn settle(&mut self) {
        if !self.picks.is_empty() {
            self.cancel();
        }
    }
    /// Drops the clicks of an unfinished tool, including the points they created.
    pub fn cancel(&mut self) {
        self.ask = None;
        self.preview = None;
        self.drag = Drag::None;
        if let Some(p) = std::mem::take(&mut self.picks).into_iter().next() {
            self.doc.restore(&p.before);
            self.after_restore();
        }
        self.touch(change::DRAW | change::STATE);
    }
    /// Escape: first the unfinished clicks, then the tool, then the selection.
    pub fn escape(&mut self) {
        if self.moved && matches!(self.drag, Drag::Points { .. } | Drag::Label(..) | Drag::Text(..)) {
            self.undo(); // back to where the movement began
            return;
        }
        if !self.picks.is_empty() || self.ask.is_some() || self.style_from.is_some() {
            self.cancel();
            self.style_from = None;
        } else if self.tool.mode != Mode::Move {
            self.set_tool("move");
        } else {
            self.select(&[]);
        }
    }
    /// Enter or double click finishes a polygon.
    pub fn finish(&mut self) -> bool {
        if matches!(self.tool.mode, Mode::Polygon | Mode::OnPolygon | Mode::Polyline)
            && self.picks.len() >= self.least()
            && self.picks.iter().all(|p| p.kind == Kind::Point)
        {
            self.close_polygon();
            self.preview = None;
            return true;
        }
        false
    }

    fn forms(&self, view: ViewNo) -> impl Iterator<Item = (usize, &'static Form)> + use<> {
        self.tool.forms.iter().enumerate().filter(move |(_, f)| view == 1 || !f.space)
    }
    /// Which argument each pick fills, if this form still fits.
    fn assign(&self, f: &Form) -> Option<Vec<usize>> {
        let mut used = vec![false; f.args.len()];
        self.picks
            .iter()
            .map(|p| {
                let i = (0..f.args.len()).find(|&i| !used[i] && f.args[i].accepts(p.kind))?;
                used[i] = true;
                Some(i)
            })
            .collect()
    }
    /// Argument types that the next click may fill, and whether a new point is fine.
    fn wanted(&self, view: ViewNo) -> (Vec<Ty>, bool) {
        if self.tool.mode == Mode::OnPolygon {
            return match self.picks.first().map(|p| p.kind) {
                None => (vec![Ty::P, Ty::G], true),
                Some(Kind::Point) => (vec![Ty::P], true),
                Some(_) => (vec![Ty::P], true),
            };
        }
        if matches!(self.tool.mode, Mode::Polygon | Mode::Polyline | Mode::Point) {
            return (vec![Ty::P], true);
        }
        let (mut out, mut new_point) = (vec![], false);
        for (_, f) in self.forms(view) {
            let Some(a) = self.assign(f) else { continue };
            let open: Vec<Ty> = (0..f.args.len()).filter(|i| !a.contains(i)).map(|i| f.args[i]).collect();
            new_point |= open.first() == Some(&Ty::P);
            out.extend(open);
        }
        (out, new_point && !self.tool.pick_only)
    }

    /// The object under the pointer that fits the tool, as an expression.
    fn pick_hit(&self, hits: &[Hit], want: &[Ty], view: ViewNo) -> Option<(String, Kind, V3, Id)> {
        for h in hits {
            let n = self.doc.get(h.id)?;
            let fresh = |t: &str| !self.picks.iter().any(|p| p.text == t);
            let fits = |k: Kind| want.iter().any(|t| *t != Ty::N && t.accepts(k));
            // A side or face is more specific than the whole body.
            if let Some((op, i)) = h.part {
                let kind = if op == Op::Edge { Kind::Segment } else { Kind::Polygon };
                let cmd = match (op, n.kind) {
                    (Op::Edge, Kind::Polygon | Kind::Curve) => "Side",
                    (Op::Edge, _) => "Edge",
                    _ => "Face",
                };
                let text = format!("{cmd}({}, {i})", n.name);
                let whole = want.iter().any(|t| matches!(t, Ty::X | Ty::Solid) && t.accepts(n.kind)) || want.contains(&Ty::Path) && op == Op::Edge && n.kind == Kind::Polygon;
                if !whole && fits(kind) && fresh(&text) {
                    return Some((text, kind, h.at, h.id));
                }
            }
            // In the flat view an area only counts when nothing but areas is wanted.
            let area_ok = h.rank < 3 || view == 1 || !want.contains(&Ty::P) || want.contains(&Ty::G) || want.contains(&Ty::X);
            if area_ok && fits(n.kind) && fresh(&n.name) {
                return Some((n.name.clone(), n.kind, h.at, h.id));
            }
        }
        None
    }

    /// Finds or creates the point that a click means and returns its name.
    fn point_at(&mut self, view: ViewNo, s: [f64; 2], hits: &[Hit], alt: bool) -> Option<Id> {
        if let Some(h) = hits.first().filter(|h| h.rank == 0) {
            return Some(h.id);
        }
        let tol = 12.0;
        let dist = |e: &Engine, p: V3| {
            let q = if view == 0 { e.v2.at(p) } else { e.v3.project(p) };
            hypot(q[0] - s[0], q[1] - s[1])
        };
        let name = |e: &Engine, i: Id| e.doc.get(i).map(|n| n.name.clone()).unwrap_or_default();
        let curves: Vec<&Hit> = hits.iter().filter(|h| h.rank == 2).take(4).collect();
        // Corners of polygons and solids that have no point yet
        for h in curves.iter().filter(|h| h.part.is_some()) {
            let pts: &[V3] = match self.doc.value(h.id) {
                Value::Polygon(p) => p,
                Value::Solid(Solid::Poly { verts, .. }) => verts,
                _ => continue,
            };
            let best = (0..pts.len()).min_by(|&a, &b| dist(self, pts[a]).total_cmp(&dist(self, pts[b])));
            if let Some(k) = best.filter(|&k| dist(self, pts[k]) <= tol) {
                return self.reuse(&format!("Vertex({}, {})", name(self, h.id), k + 1));
            }
        }
        // Crossings
        for (i, a) in curves.iter().enumerate() {
            for b in &curves[i + 1..] {
                // Always in the same order, so that a point is found again.
                let (a, b) = if a.id <= b.id { (a, b) } else { (b, a) };
                let (Some(ta), Some(tb)) = (self.part_name(a), self.part_name(b)) else { continue };
                let (x, y) = (self.part_value(a), self.part_value(b));
                let (list, ranged) = ops::crossings(&x, &y, self.range(view));
                let range = if ranged { format!("{}, {}, ", show_num(self.range(view).0), show_num(self.range(view).1)) } else { String::new() };
                let best = list
                    .into_iter()
                    .enumerate()
                    .filter_map(|(k, p)| Some((k, dist(self, p?))))
                    .filter(|q| q.1 <= tol)
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((k, _)) = best
                    && let Some(id) = self.reuse(&format!("Intersect({ta}, {tb}, {range}{})", k + 1))
                {
                    return Some(id);
                }
            }
        }
        // A graph and an axis: a zero, or the value at 0
        if let (true, Some(h)) = (view == 0 && self.set.axes[0], curves.iter().find(|h| self.doc.kind(h.id) == Kind::Function)) {
            let at = self.v2.at(ORIGIN);
            for (i, axis, name) in [(1, AXIS_X, "xAxis"), (0, AXIS_Y, "yAxis")] {
                if (s[i] - at[i]).abs() > 9.0 {
                    continue;
                }
                let range = self.range(view);
                let (list, ranged) = ops::crossings(self.doc.value(h.id), self.doc.value(axis), range);
                let best = list.into_iter().enumerate().filter_map(|(k, p)| Some((k, dist(self, p?)))).min_by(|a, b| a.1.total_cmp(&b.1));
                let range = if ranged { format!("{}, {}, ", show_num(range.0), show_num(range.1)) } else { String::new() };
                if let Some((k, _)) = best.filter(|b| b.1 <= 9.0)
                    && let Some(id) = self.reuse(&format!("Intersect({name}, {}, {range}{})", self.doc.name(h.id), k + 1))
                {
                    return Some(id);
                }
            }
        }
        if is_on_axis(self.tool.id) {
            // A limit on the x-axis
            let mut p = self.free_at(view, s, 0.0, true)?;
            let (step, scale) = self.x_steps(view);
            let grid = tidy(v3((p.x / step).round() * step, 0.0, 0.0), 1.0 / step).x;
            if self.set.snap && !alt && self.set.grid[view] && (grid - p.x).abs() * scale <= 6.0 {
                p.x = grid;
            }
            let id = self.doc.define("Point(xAxis)").ok()?[0];
            self.doc.move_point(id, v3(p.x, 0.0, 0.0));
            self.doc.update(&[id]);
            return Some(id);
        }
        // On one object: always for lines, for surfaces only in space.
        let on = curves.first().copied().or(hits.iter().find(|h| view == 1 && h.rank == 3));
        if let Some(h) = on {
            let k = self.doc.get(h.id)?.kind;
            let solid = matches!(k, Kind::Solid);
            let t = if solid { self.part_name(h)? } else { name(self, h.id) };
            let flat = h.rank == 3 && (matches!(k, Kind::Polygon | Kind::Circle | Kind::Conic | Kind::Arc | Kind::Curve) || h.part.is_some());
            let cmd = if flat { "PointIn" } else { "Point" };
            if ops::Ty::Path.accepts(k)
                && let Ok(ids) = self.doc.define(&format!("{cmd}({t})"))
            {
                self.put(view, ids[0], h.at, alt);
                return Some(ids[0]);
            }
        }
        let p = self.free_at(view, s, 0.0, alt)?;
        Some(self.doc.add(None, Def::point(p)))
    }
    /// The part of the x-axis that can be seen, in round numbers
    pub fn range(&self, view: ViewNo) -> (f64, f64) {
        let f = if view == 0 { self.v2.frame() } else { self.v3.frame() };
        let Some(f) = f else { return (-10.0, 10.0) };
        let s = nice_step((f.x1 - f.x0) / 40.0);
        let round = |v: f64| tidy(v3(v * s, 0.0, 0.0), 1.0 / s).x;
        (round((f.x0 / s).floor()), round((f.x1 / s).ceil()))
    }
    /// Distance between the lines of the grid and pixels per unit, on the x-axis
    fn x_steps(&self, view: ViewNo) -> (f64, f64) {
        if view == 0 { (self.v2.fine_steps()[0], self.v2.scale) } else { (nice_step(34.0 / self.v3.scale) / 2.0, self.v3.scale) }
    }
    /// Moves a point to the place on its path that is closest to `p` in the picture.
    fn put(&mut self, view: ViewNo, id: Id, p: V3, alt: bool) {
        let (flat, space) = (self.v2, self.v3);
        let snap = self.set.snap && !alt && self.set.grid[view];
        let (step, _) = self.x_steps(view);
        self.doc.move_as(id, p, |path, inside, p| match path {
            Value::Function(f) => {
                let w = if view == 0 { flat.frame() } else { space.frame() }?;
                let x = crate::study::near(f, p, &w)?;
                // Round numbers for x: a line of the grid that is close, or less than a pixel away
                let y = |x: f64| f.tape.val(x);
                let away = |q: f64| hypot((q - x) * w.sx, (y(q) - y(x)) * w.sy);
                let grid = tidy(v3((x / step).round() * step, 0.0, 0.0), 1.0 / step).x;
                if snap && away(grid) <= 6.0 {
                    return Some([grid, 0.0, 0.0]);
                }
                let round = (0..12).map(|i| tidy(v3(x, 0.0, 0.0), w.sx * 10f64.powi(i)).x).find(|&q| away(q) <= 1.0);
                Some([round.unwrap_or(x), 0.0, 0.0])
            }
            _ => {
                let on = |p: V3| if view == 0 { flat.project(path, inside, p) } else { ops::project(path, inside, p) };
                let s = on(p)?;
                let q = ops::place(path, inside, s)?;
                // Less than a pixel away: a corner of the grid, or the outermost points of a circle
                let mut round = vec![if view == 0 { flat.snap(q) } else { v3((q.x / step).round() * step, (q.y / step).round() * step, (q.z / step).round() * step) }];
                if let Value::Conic(c) = path
                    && c.is_circle()
                {
                    round.extend([v3(c.a, 0.0, 0.0), v3(-c.a, 0.0, 0.0), v3(0.0, c.a, 0.0), v3(0.0, -c.a, 0.0)].map(|d| c.c + d));
                }
                let near = |r: V3| if view == 0 { flat.apart(q, r) } else { q.dist(r) * space.scale };
                let exact = |r: V3| on(r).filter(|&t| ops::place(path, inside, t).is_some_and(|w| w.dist(r) <= 1e-9 * (1.0 + r.len())));
                round.into_iter().filter(|&r| r != q && near(r) <= 1.0).find_map(exact).or(Some(s))
            }
        });
        self.doc.update(&[id]);
    }
    fn part_name(&self, h: &Hit) -> Option<String> {
        let n = self.doc.get(h.id)?;
        Some(match (h.part, n.kind) {
            (Some((Op::Edge, i)), Kind::Solid) => format!("Edge({}, {i})", n.name),
            (Some((Op::Edge, i)), Kind::Polygon | Kind::Curve) => format!("Side({}, {i})", n.name),
            (Some((Op::Face, i)), _) => format!("Face({}, {i})", n.name),
            _ => n.name.clone(),
        })
    }
    fn part_value(&self, h: &Hit) -> Value {
        let v = self.doc.value(h.id);
        match h.part {
            Some((op, i)) => ops::eval(op, &[v.clone(), Value::num(i as f64)], [0.0; 3]),
            None => v.clone(),
        }
    }
    /// Existing object with this definition, or a new one.
    fn reuse(&mut self, src: &str) -> Option<Id> {
        let (_, mut defs) = self.doc.read(src).ok()?;
        let d = defs.pop()?;
        if let Some((n, _)) = self.doc.iter().find(|(n, _)| n.op == d.op && n.args == d.args && !n.args.is_empty()) {
            return Some(n.id);
        }
        Some(self.doc.add(None, d))
    }

    /// Position for a free point: on the drawing plane, or on the horizontal plane at
    /// height `z`.
    fn free_at(&self, view: ViewNo, s: [f64; 2], z: f64, alt: bool) -> Option<V3> {
        let snap = self.set.snap && !alt;
        if view == 0 {
            let p = self.v2.world(s);
            let q = if snap && self.set.grid[0] { self.v2.snap(p) } else { p };
            return Some(if q == p { self.tidy2(p) } else { tidy(q, 1e6 * self.v2.scale.max(self.v2.sy())) });
        }
        let ray = self.v3.ray(s);
        let t = (z - ray.p.z) / ray.d.z;
        let q = v3(ray.p.x + ray.d.x * t, ray.p.y + ray.d.y * t, z);
        let p = if ray.d.z.abs() > 0.03 && self.v3.in_front(q) {
            q
        } else if self.v3.perspective && self.v3.e().z.abs() > 0.03 {
            return None; // above the horizon
        } else {
            // Seen from the side the horizontal plane is a line: use the plane of the screen.
            let pl = Plane { p: self.v3.target, n: self.v3.e() };
            let mut q = ray.at(crate::geo::line_plane(&ray, &pl)?);
            q.z = z;
            q
        };
        let mut p = tidy(p, self.v3.scale);
        if snap && self.set.grid[1] {
            let step = nice_step(34.0 / self.v3.scale) / 2.0;
            let q = v3((p.x / step).round() * step, (p.y / step).round() * step, p.z);
            let (a, b) = (self.v3.project(p), self.v3.project(q));
            if hypot(a[0] - b[0], a[1] - b[1]) < 6.0 {
                p = q;
            }
        }
        (p.mag() < 1e6 / self.v3.scale.min(1.0) * 10.0).then_some(p)
    }
    /// Coordinates of a point in the flat view, rounded to less than a pixel
    fn tidy2(&self, p: V3) -> V3 {
        v3(tidy(p, self.v2.scale).x, tidy(p, self.v2.sy()).y, p.z)
    }
    /// Position straight above (or below) `base`.
    fn above(&self, base: V3, s: [f64; 2], alt: bool) -> V3 {
        let l = Line { p: base, d: Z, ext: Extent::Line };
        let z = base.z + self.v3.near_ray(&l, s).clamp(-1e6, 1e6);
        let mut p = tidy(v3(base.x, base.y, z), self.v3.scale);
        (p.x, p.y) = (base.x, base.y);
        if self.set.snap && !alt {
            let step = nice_step(34.0 / self.v3.scale) / 2.0;
            let q = (p.z / step).round() * step;
            if (q - p.z).abs() * self.v3.scale < 6.0 {
                p.z = q;
            }
        }
        p
    }

    fn click(&mut self, view: ViewNo, s: [f64; 2], m: Mods) {
        let hits = self.hits_in(view, s, tolerance(m.touch));
        match self.tool.mode {
            Mode::Move => {
                let top = hits.first().map(|h| h.id);
                match top {
                    Some(id) if m.add || m.shift => {
                        if self.selected.contains(&id) {
                            self.selected.retain(|&i| i != id);
                        } else {
                            self.selected.push(id);
                        }
                    }
                    Some(id) => {
                        // A second click on a free point switches to moving up and down.
                        let again = view == 1 && self.selected == [id] && self.doc.get(id).is_some_and(|n| n.is_free() && n.kind == Kind::Point);
                        self.vertical = if again && self.vertical != Some(id) { Some(id) } else { None };
                        self.selected = vec![id];
                    }
                    None if !(m.add || m.shift) => {
                        self.selected.clear();
                        self.vertical = None;
                    }
                    None => {}
                }
                self.touch(change::DRAW | change::STATE);
            }
            Mode::Point => {
                let before = self.doc.snapshot();
                let n = self.doc.len();
                if self.point_at(view, s, &hits, m.alt).is_some() && self.doc.len() > n {
                    self.record(before);
                }
            }
            Mode::Form | Mode::Polygon | Mode::Polyline | Mode::OnPolygon => self.pick(view, s, &hits, m),
            Mode::Relation => {
                match hits.first().map(|h| h.id) {
                    Some(id) if self.selected.contains(&id) => self.selected.retain(|&i| i != id),
                    Some(id) => self.selected.push(id),
                    None => self.selected.clear(),
                }
                self.touch(change::DRAW | change::STATE);
            }
            Mode::Text => {
                let at = if view == 0 { Some(self.v2.world(s)) } else { self.free_at(1, s, 0.0, m.alt) };
                if let Some(p) = at {
                    self.ask = Some(Ask::Text(p));
                    self.touch(change::STATE);
                }
            }
            Mode::Hide => self.click_style(&hits, |s| s.visible = false),
            Mode::Label => self.click_style(&hits, |s| s.label = if s.label == Label::None { Label::Name } else { Label::None }),
            Mode::Delete => {
                if let Some(h) = hits.first() {
                    self.delete(&[h.id]);
                }
            }
            Mode::CopyStyle => {
                let Some(id) = hits.first().map(|h| h.id) else { return };
                match self.style_from.and_then(|i| self.doc.get(i)).map(|n| n.style.clone()) {
                    None => {
                        self.style_from = Some(id);
                        self.selected = vec![id];
                        self.touch(change::DRAW | change::STATE);
                    }
                    Some(f) => self.click_style(&hits, |s| {
                        *s = Style { label: s.label, off: s.off, caption: s.caption.clone(), fixed: s.fixed, range: s.range, visible: true, ..f };
                    }),
                }
            }
        }
    }
    fn click_style(&mut self, hits: &[Hit], f: impl FnOnce(&mut Style)) {
        if let Some(h) = hits.first() {
            let before = self.doc.snapshot();
            self.doc.set_style(h.id, f);
            self.record(before);
            self.hover = None;
        }
    }

    /// One click of a construction tool.
    fn pick(&mut self, view: ViewNo, s: [f64; 2], hits: &[Hit], m: Mods) {
        if self.ask.is_some() {
            return;
        }
        let before = self.doc.snapshot();
        let (want, new_point) = self.wanted(view);
        // A polyline ends with a click on its last point, or closed on its first one.
        if let (Some(h), Mode::Polyline) = (hits.first(), self.tool.mode)
            && let Some(k) = self.picks.iter().position(|p| self.doc.find(&p.text) == Some(h.id))
        {
            let n = self.picks.len();
            if k == 0 && n >= 3 {
                let p = Pick { text: self.picks[0].text.clone(), kind: Kind::Point, at: self.picks[0].at, before };
                self.picks.push(p);
            }
            if k == 0 && n >= 3 || k == n - 1 {
                self.finish();
            }
            return;
        }
        // Clicking the first corner again closes a polygon.
        if let (Some(h), true) = (hits.first(), self.collecting())
            && self.picks.first().is_some_and(|p| self.doc.find(&p.text) == Some(h.id))
        {
            self.finish();
            return;
        }
        let found = self.pick_hit(hits, &want, view).filter(|f| f.1 != Kind::Point || want.contains(&Ty::P) || want.contains(&Ty::X));
        // An axis, if the tool waits for a line and nothing else
        let found = found.or_else(|| {
            let i = self.axis_at(s).filter(|_| view == 0 && !new_point && want.iter().any(|t| t.accepts(Kind::Line)))?;
            let (id, name) = [(AXIS_X, "xAxis"), (AXIS_Y, "yAxis")][i];
            (!self.picks.iter().any(|p| p.text == name)).then(|| (name.to_string(), Kind::Line, self.v2.world(s), id))
        });
        let pick = if let Some((text, kind, at, _)) = found {
            Pick { text, kind, at, before }
        } else if new_point {
            let lifted = self.tool.lift == Some(self.picks.len()) && !self.collecting();
            let id = match self.picks.last() {
                Some(p) if lifted && view == 1 && !hits.iter().any(|h| h.rank == 0) => {
                    let base = p.at;
                    let at = self.over(base, s, m.alt, matches!(p.kind, Kind::Point));
                    Some(self.doc.add(None, Def::point(at)))
                }
                _ => self.point_at(view, s, hits, m.alt),
            };
            let Some(id) = id else { return };
            let Some(n) = self.doc.get(id) else { return };
            let at = if let Value::Point(p) = self.doc.value(id) { *p } else { ORIGIN };
            if self.picks.iter().any(|p| p.text == n.name) {
                self.doc.restore(&before);
                return;
            }
            Pick { text: n.name.clone(), kind: Kind::Point, at, before }
        } else {
            return;
        };
        self.picks.push(pick);
        self.touch(change::DRAW | change::OBJECTS | change::STATE);
        self.advance(view);
    }
    /// Point above a base: exactly above single points, freely above an area.
    fn over(&self, base: V3, s: [f64; 2], alt: bool, exact: bool) -> V3 {
        let p = self.above(base, s, alt);
        let q = self.v3.project(p);
        if exact || (q[0] - s[0]).abs() < 14.0 {
            return p;
        }
        // On the upright plane through the base that faces the viewer.
        let e = self.v3.e();
        let n = v3(e.x, e.y, 0.0).unit().unwrap_or(X);
        let ray = self.v3.ray(s);
        match crate::geo::line_plane(&ray, &Plane { p: base, n }) {
            Some(t) => tidy(ray.at(t), self.v3.scale),
            None => p,
        }
    }
    fn collecting(&self) -> bool {
        match self.tool.mode {
            Mode::Polygon | Mode::Polyline => true,
            Mode::OnPolygon => self.picks.first().is_none_or(|p| p.kind == Kind::Point),
            _ => false,
        }
    }

    /// Points that a polygon or polyline needs at least
    fn least(&self) -> usize {
        if self.tool.mode == Mode::Polyline { 2 } else { 3 }
    }
    fn close_polygon(&mut self) {
        let cmd = if self.tool.mode == Mode::Polyline { "Polyline" } else { "Polygon" };
        let src = format!("{cmd}({})", self.picks.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(", "));
        let Ok(ids) = self.doc.define(&src) else { return };
        let before = self.picks.remove(0).before;
        self.picks.clear();
        if self.tool.mode != Mode::OnPolygon {
            self.record(before);
            return;
        }
        let Some(n) = self.doc.get(ids[0]) else { return };
        let at = if let Value::Polygon(p) = self.doc.value(ids[0]) { middle_of(p) } else { ORIGIN };
        self.picks.push(Pick { text: n.name.clone(), kind: Kind::Polygon, at, before });
        self.touch(change::DRAW | change::OBJECTS | change::STATE);
    }

    /// Runs the tool if everything is there, or asks for the missing number.
    fn advance(&mut self, view: ViewNo) {
        if self.collecting() {
            return;
        }
        let mut ask = None;
        for (i, f) in self.forms(view) {
            let Some(a) = self.assign(f) else { continue };
            let open: Vec<Ty> = (0..f.args.len()).filter(|i| !a.contains(i)).map(|i| f.args[i]).collect();
            if open.is_empty() {
                self.build(i, None);
                return;
            }
            if open == [Ty::N] {
                ask = Some(i);
            }
        }
        if let Some(i) = ask {
            self.ask = Some(Ask::Number(i));
            self.touch(change::STATE);
        }
    }

    /// Runs the commands of a form.
    fn build(&mut self, form: usize, number: Option<&str>) {
        if let Some(e) = self.try_build(form, number).err() {
            // Attaching a point to something that depends on it is the user's mistake.
            debug_assert!(self.tool.id == "attach" || ["range", "flat", "many", "graph", "circular", "nostudy", "novalues"].contains(&e.key), "{} {e:?}", self.tool.id);
            self.cancel();
            self.notice = Some(e);
        }
    }
    fn try_build(&mut self, form: usize, number: Option<&str>) -> Result<(), Error> {
        let f = &self.tool.forms[form];
        let a = self.assign(f).unwrap_or_default();
        let mut args: Vec<String> = vec![String::new(); f.args.len()];
        for (p, &i) in self.picks.iter().zip(&a) {
            args[i] = p.text.clone();
        }
        if let (Some(t), Some(i)) = (number, f.args.iter().position(|t| *t == Ty::N)) {
            args[i] = t.into();
        }
        let start = self.doc.snapshot();
        let mut made: Vec<Id> = vec![];
        if self.tool.id == "derivative"
            && let Some(id) = self.doc.find(&args[0])
        {
            if crate::study::function(self.doc.value(id)).is_none() {
                return err("graph", args[0].clone());
            }
            if self.doc.kind(id) != Kind::Function && self.doc.find(&format!("{}'", args[0])).is_some() {
                // The image of a line has the name that its derivative needs.
                made = self.doc.define(&format!("y(x) = {}(x)", args[0]))?;
                args[0] = self.doc.name(made[0]).into();
            }
        }
        if self.tool.id == "attach" {
            // Keeps the point where it is, as far as the path allows.
            let Some(id) = self.doc.find(&args[0]) else { return err("type", args[0].clone()) };
            let Value::Point(p) = *self.doc.value(id) else { return err("type", args[0].clone()) };
            self.doc.redefine(id, &f.make[0].replace("$2", &args[1]))?;
            self.doc.move_point(id, p);
            self.doc.update(&[id]);
        }
        for src in f.make.iter().filter(|_| self.tool.id != "attach") {
            let mut cmd = src.to_string();
            for (i, t) in args.iter().enumerate() {
                cmd = cmd.replace(&format!("${}", i + 1), t);
            }
            for (i, id) in made.iter().enumerate() {
                cmd = cmd.replace(&format!("%{}", i + 1), self.doc.name(*id));
            }
            let mut done = self.doc.define_new(&cmd);
            let mut only = None;
            if done.as_ref().is_err_and(|e| e.key == "range") {
                // There are endless many, so take what can be seen.
                let (a, b) = self.range(self.touched);
                cmd.insert_str(cmd.len() - 1, &format!(", {}, {}", show_num(a), show_num(b)));
                done = self.doc.define_new(&cmd);
                only = err::<()>("ranged", format!("{} … {}", show::short(a, 2), show::short(b, 2))).err();
            }
            match done {
                Ok(ids) => {
                    self.notice = only.or(self.notice.take());
                    corners(&mut self.doc, &ids);
                    paint(&mut self.doc, &ids);
                    made.extend(ids);
                }
                Err(e) if ["empty", "none", "unproven", "copy"].contains(&e.key) => {
                    // Nothing in common right now: no step to undo, but a word about it.
                    self.cancel();
                    self.notice = Some(e);
                    return Ok(());
                }
                Err(e) => {
                    self.doc.restore(&start);
                    return Err(e);
                }
            }
        }
        if !made.is_empty() && made.iter().all(|&i| !self.doc.value(i).is_defined()) {
            // It exists, but there is nothing to see until something moves.
            let last = *made.last().unwrap_or(&0);
            let limit = self.doc.get(last).is_some_and(|n| n.op.is_limit());
            self.notice = if limit { self.no_limit(last) } else { err::<()>("undefined", "").err() };
        }
        if let Some(p) = std::mem::take(&mut self.picks).into_iter().next() {
            self.record(p.before);
        }
        self.ask = None;
        self.preview = None;
        Ok(())
    }

    /// Reads a number or a formula for one, also `0,5` with a comma. Gives it as it can be used in commands.
    fn number(&self, text: &str) -> Result<(String, Expr), Error> {
        let read = |t: &str| {
            let Stmt::Expr(e) = parse(t, &self.doc)?.1 else { return err("syntax", t) };
            match e.kind(&self.doc)? {
                Kind::Num | Kind::Angle => Ok((t.to_string(), e)),
                k => err("type", k.name()),
            }
        };
        read(text).or_else(|e| with_points(text, &self.doc, Commas::Pairs).and_then(|t| read(&t).ok()).ok_or(e))
    }

    /// Answers a question for a number or a text.
    pub fn answer(&mut self, text: &str) -> Result<(), Error> {
        match self.ask.clone() {
            Some(Ask::Number(form)) => {
                let (text, _) = self.number(text)?;
                self.try_build(form, Some(&format!("({text})")))
            }
            Some(Ask::Text(at)) => {
                if text.trim().is_empty() {
                    return err("syntax", "");
                }
                let before = self.doc.snapshot();
                let (lits, args) = parse_text(text, &self.doc);
                self.doc.add(None, Def { op: Op::Free, kind: Kind::Text, args, st: [at.x, at.y, at.z], lits });
                self.ask = None;
                self.record(before);
                Ok(())
            }
            None => Ok(()),
        }
    }

    // -------------------------------------------------------------------- pointer

    pub fn pointer_down(&mut self, view: ViewNo, x: f64, y: f64, b: u8, m: Mods) {
        let s = [x, y];
        if self.notice.take().is_some() {
            self.touch(change::STATE);
        }
        (self.start, self.last, self.moved) = (s, s, false);
        self.touched = view;
        self.preview = None;
        if b != button::PRIMARY {
            self.drag = Drag::Pan;
            return;
        }
        let hits = self.hits_in(view, s, tolerance(m.touch));
        let empty = if view == 0 { Drag::Pan } else { Drag::Orbit };
        self.drag = match self.tool.mode {
            Mode::Move => self.grab(view, s, &hits, m).unwrap_or(match self.axis_at(s) {
                _ if !m.shift || view != 0 => empty,
                Some(i) => Drag::Axis(i),
                None => Drag::Box,
            }),
            Mode::Point | Mode::Form | Mode::Polygon | Mode::Polyline | Mode::OnPolygon => {
                let (_, new_point) = self.wanted(view);
                let on_point = hits.first().is_some_and(|h| h.rank == 0);
                // Dragging draws from point to point. In space it turns the view unless it starts at a point.
                if new_point && self.ask.is_none() && (view == 0 || on_point) { Drag::Tool } else { empty }
            }
            _ => empty,
        };
        if self.tool.mode == Mode::Move {
            self.hover = hits.first().map(|h| h.id);
            self.touch(change::DRAW);
        }
    }

    /// The axis of the flat view under the pointer: 0 for x, 1 for y
    pub fn axis_at(&self, s: [f64; 2]) -> Option<usize> {
        let o = self.v2.at(ORIGIN);
        [1, 0].into_iter().find(|&i| self.set.axes[0] && (s[i] - o[i]).abs() <= 9.0).map(|i| 1 - i)
    }
    /// What a drag that starts here moves.
    fn grab(&self, view: ViewNo, s: [f64; 2], hits: &[Hit], m: Mods) -> Option<Drag> {
        let top = hits.first();
        let shown = self.shown();
        let label = if view == 0 { self.v2.label_at(&shown, &self.set, s) } else { self.v3.label_at(&shown, &self.set, s) };
        if let (Some((id, off)), false) = (label, self.read_only)
            && top.is_none_or(|h| h.rank != 0)
        {
            return Some(Drag::Label(id, off));
        }
        let h = top?;
        let n = self.doc.get(h.id)?;
        // A body can fill the window. Dragging it turns the view unless it was selected before.
        if view == 1 && (h.rank == 3 || n.kind == Kind::Solid) && !self.selected.contains(&h.id) {
            return None;
        }
        if n.kind == Kind::Text {
            let Value::Text { at, .. } = self.doc.value(h.id) else { return None };
            return (!n.style.fixed && !self.read_only).then(|| Some(Drag::Text(h.id, *at, self.plane_point(view, s, at.z)?))).flatten();
        }
        let ids: Vec<Id> = if h.rank == 0 && self.selected.contains(&h.id) && self.selected.len() > 1 {
            self.selected.iter().copied().filter(|&i| self.doc.get(i).is_some_and(|n| n.is_free() && n.is_movable() && n.kind == Kind::Point)).collect()
        } else if n.kind == Kind::Point {
            if !n.is_movable() {
                return None;
            }
            vec![h.id]
        } else {
            self.carriers(h.id)?
        };
        let pts: Vec<(Id, V3)> = ids
            .into_iter()
            .filter_map(|i| if let Value::Point(p) = self.doc.value(i) { Some((i, *p)) } else { None })
            .collect();
        let vertical = view == 1 && (m.shift || self.vertical == Some(h.id));
        (!pts.is_empty()).then_some(Drag::Points { ids: pts, from: h.at, vertical })
    }
    /// Free points that carry an object, if they alone decide where it is.
    fn carriers(&self, id: Id) -> Option<Vec<Id>> {
        let n = self.doc.get(id)?;
        // Moving points does not move a graph as a whole.
        if n.is_free() || n.style.fixed || n.kind == Kind::Function {
            return None;
        }
        let mut out = vec![];
        let mut todo = n.deps().to_vec();
        while let Some(i) = todo.pop() {
            let n = self.doc.get(i)?;
            match n.kind {
                Kind::Num | Kind::Angle => continue,
                Kind::Point if n.is_free() => {
                    if n.style.fixed {
                        return None;
                    }
                    if !out.contains(&i) {
                        out.push(i);
                    }
                }
                // Bodies stand on polygons and circles that stand on points.
                Kind::Polygon | Kind::Circle if !n.deps().is_empty() => todo.extend(n.deps()),
                _ => return None,
            }
        }
        (!out.is_empty()).then_some(out)
    }
    /// The point of a horizontal plane under the pointer; none above the horizon.
    fn plane_point(&self, view: ViewNo, s: [f64; 2], z: f64) -> Option<V3> {
        if view == 0 {
            return Some(self.v2.world(s));
        }
        let r = self.v3.ray(s);
        let q = if self.v3.e().z.abs() > 0.08 { r.at((z - r.p.z) / r.d.z) } else { r.at(r.param(self.v3.target)) };
        Some(q).filter(|&q| q.is_finite() && self.v3.in_front(q))
    }

    /// Pointer movement, with or without a pressed button. `pressed` ends stale drags.
    pub fn pointer_move(&mut self, view: ViewNo, x: f64, y: f64, pressed: bool, m: Mods) {
        let s = [x, y];
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        if !pressed {
            self.drag = Drag::None;
            self.last = s;
            self.look_around(view, s, m);
            return;
        }
        let d = [s[0] - self.last[0], s[1] - self.last[1]];
        if !self.moved {
            if hypot(s[0] - self.start[0], s[1] - self.start[1]) < if m.touch { 9.0 } else { 3.5 } {
                return;
            }
            self.moved = true;
            match &self.drag {
                Drag::Points { .. } | Drag::Label(..) | Drag::Text(..) => {
                    let before = self.doc.snapshot();
                    self.record(before);
                }
                Drag::Tool => {
                    let (n, before) = (self.doc.len(), self.doc.snapshot());
                    self.click(view, self.start, m);
                    if self.tool.mode == Mode::Point {
                        // The new point follows the pointer.
                        let hits = self.hits_in(view, self.start, tolerance(m.touch));
                        self.drag = match hits.first().filter(|h| h.rank == 0) {
                            Some(h) if self.doc.get(h.id).is_some_and(Node::is_movable) => {
                                if self.doc.len() == n {
                                    // It existed before: moving it is a step of its own.
                                    self.record(before);
                                }
                                Drag::Points { ids: vec![(h.id, h.at)], from: h.at, vertical: false }
                            }
                            _ => Drag::None,
                        };
                    }
                }
                _ => {}
            }
        }
        self.last = s;
        match &self.drag {
            Drag::None => {}
            Drag::Pan => self.pan(view, d[0], d[1]),
            Drag::Orbit => self.orbit(d[0], d[1]),
            Drag::Box => self.touch(change::DRAW),
            &Drag::Axis(i) => {
                // The number that was grabbed stays under the pointer.
                let o = self.v2.at(ORIGIN);
                let (was, now) = (s[i] - d[i] - o[i], s[i] - o[i]);
                if was.abs() > 8.0 && now * was.signum() > 8.0 {
                    let k = now / was;
                    self.v2.stretch(o, if i == 0 { k } else { 1.0 }, if i == 1 { k } else { 1.0 });
                    self.touch(change::VIEW2 | change::STATE);
                }
            }
            Drag::Tool => self.look_around(view, s, m),
            &Drag::Label(id, off) => {
                let o = [off[0] + (s[0] - self.start[0]) as f32, off[1] + (s[1] - self.start[1]) as f32];
                self.doc.set_style(id, |st| st.off = o);
                self.touch(change::DRAW);
            }
            &Drag::Text(id, at, from) => {
                let Some(q) = self.plane_point(view, s, at.z) else { return };
                let p = at + (q - from);
                self.doc.set_state(id, [p.x, p.y, at.z]);
                self.doc.update(&[id]);
                self.touch(change::DRAW);
            }
            Drag::Points { ids, from, vertical } => {
                let (ids, from, vertical) = (ids.clone(), *from, *vertical || view == 1 && m.shift);
                self.drag_points(view, s, &ids, from, vertical, m.alt);
            }
        }
    }

    fn drag_points(&mut self, view: ViewNo, s: [f64; 2], ids: &[(Id, V3)], from: V3, vertical: bool, alt: bool) {
        // Keeps the distance between pointer and point from the start of the drag.
        let off = if view == 0 { self.v2.at(from) } else { self.v3.project(from) };
        let s = [s[0] + off[0] - self.start[0], s[1] + off[1] - self.start[1]];
        if let [(id, p0)] = ids {
            let Some(n) = self.doc.get(*id) else { return };
            let to = if n.is_free() {
                match view {
                    0 => self.free_at(0, s, 0.0, alt).map(|p| v3(p.x, p.y, 0.0)),
                    _ if vertical => Some(self.above(*p0, s, alt)),
                    _ if self.v3.e().z.abs() < 0.08 => Some(tidy(self.v3.ray(s).at(self.v3.ray(s).param(*p0)), self.v3.scale)),
                    _ => self.free_at(1, s, p0.z, alt),
                }
            } else {
                let path = n.args[0].eval(&self.doc);
                match (view, n.op == Op::PointIn) {
                    (0, _) => Some(self.v2.world(s)),
                    (_, true) => {
                        let ray = self.v3.ray(s);
                        path.plane().and_then(|p| crate::geo::line_plane(&ray, &p)).map(|t| ray.at(t)).filter(|&q| self.v3.in_front(q))
                    }
                    _ => self.v3.pick_on(&path, s),
                }
            };
            if let Some(p) = to {
                self.put(view, *id, p, alt);
            }
        } else {
            let d = match (view, vertical) {
                (0, _) => self.v2.world(s) - v3(from.x, from.y, 0.0),
                (_, true) => self.above(from, s, true) - from,
                _ if self.v3.e().z.abs() < 0.08 => self.v3.ray(s).at(self.v3.ray(s).param(from)) - from,
                _ => {
                    let r = self.v3.ray(s);
                    let q = r.at((from.z - r.p.z) / r.d.z);
                    if r.d.z.abs() < 0.03 || !self.v3.in_front(q) {
                        return; // above the horizon
                    }
                    q - from
                }
            };
            if d.mag() > 1e9 {
                return;
            }
            // The grid catches the first point; the others keep their distance.
            let first = ids[0].1;
            let q = first + d;
            let grid = self.set.snap && !alt && view == 0 && self.set.grid[0];
            let q = if grid { self.v2.snap(q) } else { q };
            let d = if view == 0 { self.tidy2(q - first) } else { tidy(q - first, self.v3.scale) };
            for &(id, p) in ids {
                self.doc.move_point(id, p + d);
            }
            self.doc.update(&ids.iter().map(|x| x.0).collect::<Vec<_>>());
        }
        self.leave_traces();
        self.touch(change::DRAW | change::VALUES);
    }

    /// Hover highlight and preview of the next click.
    fn look_around(&mut self, view: ViewNo, s: [f64; 2], m: Mods) {
        let hits = self.hits_in(view, s, tolerance(m.touch));
        let hover = match self.tool.mode {
            Mode::Move | Mode::Hide | Mode::Label | Mode::Delete | Mode::CopyStyle | Mode::Relation => hits.first().map(|h| h.id),
            Mode::Text => None,
            Mode::Point => hits.first().filter(|h| h.rank < 3 || view == 1).map(|h| h.id),
            _ => {
                let (want, new_point) = self.wanted(view);
                let hit = self.pick_hit(&hits, &want, view).map(|h| h.3);
                hit.or(hits.first().filter(|h| new_point && (h.rank == 0 || h.rank == 2)).map(|h| h.id))
            }
        };
        if hover != self.hover {
            self.hover = hover;
            self.touch(change::DRAW);
        }
        let building = !self.picks.is_empty() && self.ask.is_none();
        if building || self.preview.is_some() {
            self.preview = if building { self.foresee(view, s, m) } else { None };
            self.touch(change::DRAW);
        }
    }

    /// The construction as it would be after a click here.
    fn foresee(&self, view: ViewNo, s: [f64; 2], m: Mods) -> Option<Doc> {
        let mut sim = Engine {
            doc: self.doc.clone(), set: self.set.clone(), v2: self.v2, v3: self.v3, tool: self.tool,
            picks: self.picks.iter().map(|p| Pick { text: p.text.clone(), kind: p.kind, at: p.at, before: vec![] }).collect(),
            ..Engine::new()
        };
        let hits = self.hits_in(view, s, tolerance(m.touch));
        sim.pick(view, s, &hits, m);
        if self.collecting() && sim.picks.len() > self.picks.len() {
            // The outline so far
            let t: Vec<&str> = sim.picks.iter().map(|p| p.text.as_str()).collect();
            let cmd = if t.len() == 2 { "Segment" } else if self.tool.mode == Mode::Polyline { "Polyline" } else { "Polygon" };
            let src = format!("{cmd}({})", t.join(", "));
            let _ = sim.doc.define(&src);
        }
        Some(sim.doc)
    }

    pub fn pointer_up(&mut self, view: ViewNo, x: f64, y: f64, m: Mods) {
        let s = [x, y];
        if s != self.last && !matches!(self.drag, Drag::None) {
            // Browsers may leave out the last movement before the button comes up.
            self.pointer_move(view, x, y, true, m);
        }
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        self.preview = None;
        if !self.moved {
            if !matches!(drag, Drag::None) {
                self.click(view, s, m);
            }
        } else {
            match drag {
                Drag::Tool => {
                    // A drag that comes back to its start is just a click.
                    self.click(view, s, m);
                }
                Drag::Box => self.select_box(self.start, s),
                Drag::Points { .. } | Drag::Label(..) | Drag::Text(..) => self.touch(change::OBJECTS | change::STATE),
                _ => {}
            }
        }
        self.moved = false;
        if m.touch {
            self.hover = None;
        }
        self.touch(change::DRAW);
    }
    /// The pointer was taken over, for example by a second finger.
    pub fn pointer_cancel(&mut self) {
        if self.moved && matches!(self.drag, Drag::Points { .. } | Drag::Label(..) | Drag::Text(..)) {
            self.touch(change::OBJECTS | change::STATE);
        }
        self.drag = Drag::None;
        self.moved = false;
        self.preview = None;
        self.hover = None;
        self.touch(change::DRAW);
    }
    pub fn pointer_leave(&mut self) {
        if matches!(self.drag, Drag::None) && (self.hover.is_some() || self.preview.is_some()) {
            self.hover = None;
            self.preview = None;
            self.touch(change::DRAW);
        }
    }

    fn select_box(&mut self, a: [f64; 2], b: [f64; 2]) {
        let (lo, hi) = ([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])]);
        let inside = |p: V3| {
            let q = self.v2.at(p);
            q[0] >= lo[0] && q[0] <= hi[0] && q[1] >= lo[1] && q[1] <= hi[1]
        };
        self.selected = self
            .doc
            .iter()
            .filter(|(n, v)| {
                self.doc.is_shown(n) && is_flat(v)
                    && match v {
                        Value::Point(p) => inside(*p),
                        Value::Line(l) if l.ext == Extent::Segment => inside(l.p) && inside(l.p + l.d),
                        Value::Polygon(p) => p.iter().all(|&p| inside(p)),
                        Value::Conic(c) if c.kind == ConicKind::Ellipse => (0..8).all(|i| inside(c.at(i as f64 * PI / 4.0))),
                        Value::Text { at, .. } => inside(*at),
                        Value::Angle(a) => inside(a.at),
                        Value::Vector { at, v } => inside(*at) && inside(*at + *v),
                        _ => false,
                    }
            })
            .map(|(n, _)| n.id)
            .collect();
        self.touch(change::DRAW | change::STATE);
    }

    /// Moves the selected free points and numbers with the keyboard.
    pub fn nudge(&mut self, view: ViewNo, dx: f64, dy: f64, dz: f64) -> bool {
        let unit = |scale: f64| nice_step(4.9 / scale);
        let unit = if view == 0 { v3(unit(self.v2.scale), unit(self.v2.sy()), unit(self.v2.scale)) } else { v3(1.0, 1.0, 1.0) * unit(self.v3.scale) };
        let ids: Vec<Id> = self.selected.iter().copied().filter(|&i| self.doc.get(i).is_some_and(|n| n.is_movable() && !matches!(n.kind, Kind::Text | Kind::Bool))).collect();
        if ids.is_empty() {
            return false;
        }
        let before = self.doc.snapshot();
        for &id in &ids {
            let Some(n) = self.doc.get(id) else { continue };
            if matches!(n.kind, Kind::Num | Kind::Angle) {
                let [lo, hi, step] = n.style.range;
                let v = (n.st[0] + (dx + dy) * step).clamp(lo.min(n.st[0]), hi.max(n.st[0]));
                self.doc.set_state(id, [(v / step).round() * step, 0.0, 0.0]);
            } else if let (Op::PointOn, Some(Value::Function(f))) = (n.op, n.args.first().map(|a| a.eval(&self.doc))) {
                // Along the x-axis, over places without a value
                let x = |k: f64| ((n.st[0] + k * (dx + dy) * unit.x) / unit.x * 1e6).round() / 1e6 * unit.x;
                if let Some(x) = (1..200).map(|k| tidy(v3(x(f64::from(k)), 0.0, 0.0), 1e6 / unit.x).x).find(|&x| f.tape.val(x).is_finite()) {
                    self.doc.set_state(id, [x, 0.0, 0.0]);
                }
            } else if let Value::Point(p) = *self.doc.value(id) {
                let r = |v: f64, unit: f64| {
                    let k = (1e6 / unit).round().max(1.0);
                    (v * k).round() / k
                };
                self.doc.move_point(id, v3(r(p.x + dx * unit.x, unit.x), r(p.y + dy * unit.y, unit.y), r(p.z + dz * unit.z, unit.z)));
            }
        }
        self.doc.update(&ids);
        self.leave_traces();
        self.record(before);
        true
    }

    // -------------------------------------------------------------------- state for the interface

    pub fn state(&self) -> String {
        let mut s = String::new();
        let mut o = ObjW::new(&mut s);
        o.str("tool", self.tool.id).num("picks", self.picks.len() as f64);
        o.raw("selected", &format!("{:?}", self.selected));
        o.bool("canUndo", self.can_undo()).bool("canRedo", self.can_redo());
        o.bool("canFinish", self.collecting() && self.picks.len() >= self.least());
        o.num("steps", self.stages().len() as f64).bool("traces", !self.traces.is_empty());
        if let Some(k) = self.step {
            o.num("step", k as f64);
        }
        if let Some(e) = &self.notice {
            o.str("notice", &format!("{}|{}", e.key, e.detail));
        }
        match &self.ask {
            Some(Ask::Number(_)) => o.str("ask", if self.tool.default.contains('°') { "angle" } else { "number" }).str("default", self.tool.default),
            Some(Ask::Text(_)) => o.str("ask", "text").str("default", ""),
            None => &mut o,
        };
        o.bool("vertical", self.vertical.is_some());
        o.num("ratio", self.v2.ratio);
        o.num("yaw", self.v3.yaw).num("pitch", self.v3.pitch);
        let mut t = String::new();
        self.set.write(&mut t);
        o.raw("settings", &t);
        o.end();
        s
    }

    /// Values of functions from `from` to `to`, as JSON: `x` with the numbers and `columns` with the
    /// name and the values of each function; `null` where it has none. The limits may be terms.
    pub fn table(&self, ids: &[Id], from: &str, to: &str, step: &str) -> Result<String, Error> {
        let num = |s: &str| -> Result<f64, Error> {
            match self.number(s)?.1.eval(&self.doc).number().filter(|v| v.is_finite()) {
                Some(v) => Ok(v),
                None => err("syntax", s),
            }
        };
        let (a, b, d) = (num(from)?, num(to)?, num(step)?);
        let (a, b) = (a.min(b), a.max(b));
        if d <= 0.0 {
            return err("step", step);
        }
        let n = ((b - a) / d * (1.0 + 1e-12)).floor();
        if n >= 1000.0 {
            return err("rows", "");
        }
        // Steps like 0.1 have to give 0.3 and not 0.30000000000000004.
        let round = |v: f64| {
            let p = format!("{v:.12}").parse().unwrap_or(v);
            if (p - v).abs() <= 1e-13 * (a.abs() + b.abs()) { p } else { v }
        };
        let x: Vec<f64> = (0..=n as u32).map(|i| round(a + d * f64::from(i))).collect();
        let digits = self.set.digits as usize;
        crate::function::set_digits(digits);
        let list = |items: Vec<Option<String>>| {
            let mut t = String::from("[");
            for (i, v) in items.iter().enumerate() {
                t.push_str(if i > 0 { "," } else { "" });
                match v {
                    Some(v) => quote(&mut t, v),
                    None => t.push_str("null"),
                }
            }
            t + "]"
        };
        let mut s = String::new();
        let mut o = ObjW::new(&mut s);
        o.raw("x", &list(x.iter().map(|&v| Some(show::short(v, digits))).collect()));
        let mut columns = String::from("[");
        // Every one of them gets a column, also a parabola that a slider has made an ellipse.
        for (n, v) in self.doc.iter().filter(|(n, _)| ids.contains(&n.id) && ops::Ty::Fx.accepts(n.kind)) {
            let f = crate::study::function(v);
            let at = |&x: &f64| match with_doubt(|| f.as_ref()?.at(x, 0)) {
                (Some(y), doubt) => Some(format!("{}{}", if doubt { "≈ " } else { "" }, show::number(y, digits))),
                (None, doubt) => doubt.then(|| "?".into()),
            };
            let t = list(x.iter().map(at).collect());
            columns.push_str(if columns.len() > 1 { "," } else { "" });
            let mut c = ObjW::new(&mut columns);
            c.num("id", n.id as f64).str("name", &format!("{}({})", n.name, n.var())).raw("values", &t);
            c.end();
        }
        columns.push(']');
        o.raw("columns", &columns);
        o.end();
        Ok(s)
    }
    /// Value of a function at `x`
    pub fn at(&self, id: Id, x: f64) -> Option<f64> {
        crate::study::function(self.doc.value(id))?.at(x, 0)
    }

    fn value_text(&self, n: &Node, v: &Value) -> String {
        let s = show::value(v, self.set.digits as usize);
        // Somebody wants to see √8 in its shortest form, not as 2.83.
        if n.op.is_algebra()
            && matches!(v, Value::Num(_))
            && let Some(t) = self.doc.exact_text(n.id)
        {
            // ∞ is only ∞.
            return if t == s { t } else { format!("{t} ≈ {s}") };
        }
        let s = if v.is_defined() { s } else { self.doc.limit_text(n.op, &n.args).unwrap_or(s) };
        if self.doc.in_doubt(n.id) && !matches!(v, Value::Text { .. }) { format!("≈ {s}") } else { s }
    }

    /// Everything the object list and the style editor show.
    pub fn objects(&self) -> String {
        let mut s = String::from("[");
        for (i, (n, v)) in self.doc.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let mut o = ObjW::new(&mut s);
            o.num("id", n.id as f64).str("name", &n.name).str("kind", n.kind.name()).str("def", &self.doc.show_def(n));
            let value = self.value_text(n, v);
            // ∞ is something that a limit can be.
            o.str("value", &value).bool("defined", v.is_defined() || n.op.is_limit() && value.ends_with('∞'));
            if n.kind == Kind::Function {
                // A formula without sliders is shown once only.
                let plain = n.deps().iter().all(|&d| self.doc.kind(d) == Kind::Function);
                o.str("var", n.var()).bool("plain", plain).str("formula", &self.doc.formula(n));
            }
            if crate::study::function(v).is_some() {
                o.bool("graph", true);
            }
            if AREAS.contains(&n.op) {
                o.bool("area", true);
            }
            o.bool("free", n.is_free()).bool("movable", n.is_movable());
            if let (true, Kind::Num | Kind::Angle) = (n.is_free(), n.kind) {
                o.num("num", n.st[0]);
                o.raw("range", &format!("[{},{},{}]", n.style.range[0], n.style.range[1], n.style.range[2]));
            }
            if n.kind == Kind::Bool {
                o.bool("on", *v == Value::Bool(true));
            }
            if let Some(p) = n.owner {
                o.num("owner", p as f64);
            }
            if let Some(e) = &n.style.when {
                o.str("when", &e.show(&self.doc));
            }
            let st = &n.style;
            o.str("color", &format!("#{:06x}", st.color)).num("fill", st.fill as f64).num("width", st.width as f64);
            o.num("size", st.size as f64).num("dash", st.dash as f64).bool("visible", st.visible);
            o.str("label", st.label.key()).str("caption", &st.caption).bool("fixed", st.fixed).num("ticks", st.ticks as f64).bool("trace", st.trace);
            o.end();
        }
        s.push(']');
        s
    }
    /// The exact value of an object, if there is a short formula for it: √2 for 1.41. This can take a while.
    pub fn exact(&self, id: Id) -> Option<String> {
        self.doc.exact_text(id).or_else(|| {
            let n = self.doc.get(id).filter(|_| !self.doc.value(id).is_defined())?;
            self.doc.limit_text(n.op, &n.args).filter(|t| t.ends_with('∞'))
        })
    }
    fn studied(&self, id: Id) -> Option<&crate::table::Studied> {
        match self.doc.value(id) {
            Value::Study(s) if self.doc.get(id).is_some() => Some(s),
            _ => None,
        }
    }
    /// The table of variation and everything else that `Study(f)` has found, as JSON
    pub fn study(&self, id: Id) -> Option<String> {
        self.studied(id).map(|s| s.json(self.set.digits as usize))
    }
    /// The table as a picture in the color `ink`, on `paper` if there is one
    pub fn study_svg(&self, id: Id, ink: &str, paper: Option<&str>) -> Option<String> {
        self.studied(id).map(|s| s.svg(self.set.digits as usize, ink, paper))
    }
    /// The table for LaTeX documents that use the package `tkz-tab`
    pub fn study_tikz(&self, id: Id) -> Option<String> {
        self.studied(id).map(|s| s.tikz(self.set.digits as usize))
    }
    /// This text is another one if the exact value can have changed.
    pub fn exact_key(&self, id: Id) -> String {
        self.doc.exact_key(id)
    }
    /// Objects that their condition hides at the moment.
    pub fn unmet(&self) -> Vec<Id> {
        self.doc.iter().filter(|(n, _)| !self.doc.is_met(n)).map(|(n, _)| n.id).collect()
    }
    /// Only the value texts, in the order of [`Engine::objects`].
    pub fn values(&self) -> String {
        let mut s = String::from("[");
        for (i, (n, v)) in self.doc.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            quote(&mut s, &self.value_text(n, v));
        }
        s.push(']');
        s
    }

    // -------------------------------------------------------------------- files

    pub fn save(&self) -> String {
        // Points of an unfinished tool are not part of the construction.
        let mut clean;
        let doc = match self.picks.first() {
            Some(p) => {
                clean = self.doc.clone();
                clean.restore(&p.before);
                &clean
            }
            None => &self.doc,
        };
        let mut s = String::new();
        let mut o = ObjW::new(&mut s);
        o.str("app", "geopen").num("version", 1.0);
        let mut t = String::new();
        self.set.write(&mut t);
        o.raw("settings", &t);
        let v = &self.v2;
        // The ratio of the axes only if it is not 1
        let ratio = if v.ratio == 1.0 { String::new() } else { format!(",{}", v.ratio) };
        o.raw("view2", &format!("[{},{},{},{},{}{ratio}]", v.x, v.y, v.scale, v.w, v.h));
        let v = &self.v3;
        o.raw("view3", &format!("[{},{},{},{},{},{},{},{}]", v.yaw, v.pitch, v.target.x, v.target.y, v.target.z, v.scale, v.w, v.h));
        t.clear();
        doc.write_objects(&mut t);
        o.raw("objects", &t);
        o.end();
        s
    }

    /// Replaces the construction. Nothing changes if the file is damaged.
    pub fn load(&mut self, src: &str) -> Result<(), Error> {
        let Some(j) = Json::parse(src) else { return err("file", "JSON") };
        if j.str("app") != Some("geopen") {
            return err("file", "app");
        }
        if j.num("version").is_none_or(|v| v > 1.0) {
            return err("version", "");
        }
        let doc = Doc::read_objects(j.arr("objects").unwrap_or(&[]))?;
        self.cancel();
        let before = self.doc.snapshot();
        self.doc = doc;
        self.record(before);
        self.selected.clear();
        self.traces.clear();
        self.step = None;
        self.after_restore();
        self.set = Settings::default();
        if let Some(s) = j.get("settings") {
            self.set.read(s);
        }
        self.doc.set_digits(self.set.digits as usize);
        self.v3.perspective = self.set.perspective;
        let nums = |k: &str, n: usize| -> Option<Vec<f64>> {
            let v: Vec<f64> = j.arr(k)?.iter().filter_map(Json::as_f64).collect();
            (v.len() >= n).then_some(v)
        };
        // The window may be smaller than the one that the drawing was made in.
        let frame = |v: &[f64], scale: f64, mid: V3| match *v {
            [w, h, ..] if w >= 1.0 && h >= 1.0 => Some(Frame { mid, half: [w / scale / 2.0, h / scale / 2.0], cover: [0.0; 3] }),
            _ => None,
        };
        if let Some(v) = nums("view2", 3).filter(|v| v[2] > 0.0) {
            (self.v2.x, self.v2.y) = (v[0].clamp(-1e12, 1e12), v[1].clamp(-1e12, 1e12));
            self.v2.scale = v[2].clamp(1e-6, 1e10);
            self.v2.ratio = v.get(5).copied().filter(|r| *r > 0.0).unwrap_or(1.0).clamp(1e-9, 1e9);
            self.v2.frame = frame(&v[3..], self.v2.scale, v3(self.v2.x, self.v2.y, 0.0)).map(|f| Frame { half: [f.half[0], f.half[1] / self.v2.ratio], ..f });
            if v.get(3..5) != Some(&[self.v2.w, self.v2.h]) {
                self.v2.resize(self.v2.w, self.v2.h);
            }
        }
        if let Some(v) = nums("view3", 6).filter(|v| v[5] > 0.0) {
            self.v3.set(v[0], v[1]);
            self.v3.target = v3(v[2], v[3], v[4]);
            self.v3.scale = v[5].clamp(1e-5, 1e7);
            self.v3.frame = frame(&v[6..], self.v3.scale, self.v3.target);
            if v[6..] != [self.v3.w, self.v3.h] {
                self.v3.resize(self.v3.w, self.v3.h);
            }
        }
        Ok(())
    }
}

/// A new graph gets the first colour that no other one has.
fn paint(d: &mut Doc, ids: &[Id]) {
    for &id in ids {
        if d.kind(id) != Kind::Function {
            continue;
        }
        let used: Vec<u32> = d.iter().filter(|(n, _)| n.kind == Kind::Function && n.id != id).map(|(n, _)| n.style.color).collect();
        if let Some(&c) = GRAPHS.iter().min_by_key(|&c| used.iter().filter(|u| *u == c).count()) {
            d.set_style(id, |s| s.color = c);
        }
        // Another way to write f has the same graph, which would lie over the one of f.
        let f = |e: &Expr| matches!(e, Expr::Ref(_)) || matches!(e, Expr::Call(_, 0, a) if **a == Expr::Var(0));
        if d.get(id).is_some_and(|n| matches!(&n.args[..], [Expr::Cmd(Op::Simplify | Op::Expand | Op::Factor, _, v)] if v.first().is_some_and(f))) {
            d.set_style(id, |s| s.visible = false);
        }
    }
}

/// Corners that a new body or regular polygon adds get points with names.
fn corners(d: &mut Doc, ids: &[Id]) {
    for &id in ids {
        let Some(n) = d.get(id) else { continue };
        if let (Op::Net, Some(&Expr::Ref(t))) = (n.op, n.args.get(1)) {
            // Folding goes from 0 to 1.
            d.set_style(t, |s| s.range = if s.range == [-5.0, 5.0, 0.1] { [0.0, 1.0, 0.01] } else { s.range });
            continue;
        }
        if n.op == Op::Half {
            // The parts take the place of the whole and are told apart by their colours. Without any
            // part, for example of a cone that is cut askew, the whole has to stay.
            if !ids.iter().any(|&i| d.value(i).is_defined()) {
                continue;
            }
            let whole = n.args.iter().find_map(|a| if let Expr::Ref(k) = a { Some(*k).filter(|&k| d.get(k).is_some_and(|k| k.kind == Kind::Solid)) } else { None });
            whole.into_iter().for_each(|k| d.set_style(k, |s| s.visible = false));
            if ids.len() == 2 && id == ids[1] {
                d.set_style(id, |s| s.color = ORANGE);
            }
            continue;
        }
        let first = match n.op {
            Op::Cube | Op::Tetra | Op::Octa | Op::Dodeca | Op::Icosa | Op::RegPoly | Op::RegPolyIn => 2,
            Op::Prism | Op::PrismH | Op::Pyramid | Op::PyramidH | Op::Frustum => {
                match n.args[0].eval(d) {
                    Value::Polygon(p) => p.len() + usize::from(n.op == Op::Pyramid),
                    _ => continue,
                }
            }
            _ => continue,
        };
        let top = if n.op == Op::Prism {
            // The top corner that was clicked exists already.
            Some(first)
        } else {
            None
        };
        let count = match d.value(id) {
            Value::Polygon(p) => p.len(),
            Value::Solid(Solid::Poly { verts, .. }) => verts.len(),
            _ => continue,
        };
        // Corners above A, B, C are called A', B', C'.
        let base: Vec<String> = match (n.op, n.args.first()) {
            (Op::Prism | Op::PrismH | Op::Frustum, Some(Expr::Ref(p))) => d
                .get(*p)
                .filter(|p| p.op == Op::Polygon)
                .map(|p| p.args.iter().map(|a| a.show(d)).collect())
                .unwrap_or_default(),
            _ => vec![],
        };
        let name = n.name.clone();
        for k in first..count.min(first + 40) {
            if top == Some(k) {
                continue;
            }
            let want = base.get(k - first).map(|b| format!("{b}'"));
            let src = format!("Vertex({name}, {})", k + 1);
            if let Ok((_, mut defs)) = d.read(&src)
                && let Some(def) = defs.pop()
            {
                let v = d.add(want, def);
                d.set_owner(v, id);
            }
        }
    }
}

fn tolerance(touch: bool) -> f64 {
    if touch { 20.0 } else { 9.0 }
}

/// Rounds coordinates to about a third of a pixel, which gives short numbers.
fn tidy(p: V3, scale: f64) -> V3 {
    let k = 10f64.powf((scale * 3.0).log10().ceil().clamp(-12.0, 12.0));
    let r = |v: f64| {
        let x = (v * k).round() / k;
        if x == 0.0 { 0.0 } else { x }
    };
    v3(r(p.x), r(p.y), r(p.z))
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: Mods = Mods { shift: false, add: false, alt: false, touch: false };

    struct Rig(Engine);
    impl Rig {
        fn new(lines: &[&str]) -> Rig {
            let mut e = Engine::new();
            for l in lines {
                e.command(l).unwrap_or_else(|x| panic!("{l}: {x:?}"));
            }
            Rig(e)
        }
        fn screen(&self, view: ViewNo, p: V3) -> [f64; 2] {
            if view == 0 { self.0.v2.at(p) } else { self.0.v3.project(p) }
        }
        fn click(&mut self, view: ViewNo, p: V3) {
            let s = self.screen(view, p);
            self.0.pointer_move(view, s[0], s[1], false, M);
            self.0.pointer_down(view, s[0], s[1], 0, M);
            self.0.pointer_up(view, s[0], s[1], M);
        }
        fn drag(&mut self, view: ViewNo, a: V3, b: V3) {
            let (a, b) = (self.screen(view, a), self.screen(view, b));
            self.0.pointer_down(view, a[0], a[1], 0, M);
            for i in 1..=5 {
                let t = i as f64 / 5.0;
                self.0.pointer_move(view, a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, true, M);
            }
            self.0.pointer_up(view, b[0], b[1], M);
        }
        fn point(&self, n: &str) -> V3 {
            match self.0.doc.find(n).map(|i| self.0.doc.value(i)) {
                Some(Value::Point(p)) => *p,
                v => panic!("{n}: {v:?} in {}", self.defs()),
            }
        }
        fn defs(&self) -> String {
            self.0.doc.iter().map(|(n, _)| format!("{} = {}", n.name, self.0.doc.show_def(n))).collect::<Vec<_>>().join("; ")
        }
        fn last(&self) -> (&Node, &Value) {
            self.0.doc.iter().last().unwrap()
        }
    }
    fn p(x: f64, y: f64) -> V3 {
        v3(x, y, 0.0)
    }

    #[test]
    fn a_triangle_with_its_circumcircle() {
        let mut r = Rig::new(&[]);
        r.0.set_tool("polygon");
        for q in [p(0.0, 0.0), p(4.0, 0.0), p(1.0, 3.0), p(0.0, 0.0)] {
            r.click(0, q);
        }
        assert_eq!(r.defs(), "A = (0, 0); B = (4, 0); C = (1, 3); poly1 = Polygon(A, B, C)");
        r.0.set_tool("circle3");
        for q in [p(0.0, 0.0), p(4.0, 0.0), p(1.0, 3.0)] {
            r.click(0, q);
        }
        assert_eq!(r.0.doc.show_def(r.last().0), "Circle(A, B, C)");
        // Drag C, then undo step by step.
        r.0.set_tool("move");
        r.drag(0, p(1.0, 3.0), p(2.0, 4.0));
        assert_eq!(r.point("C"), p(2.0, 4.0));
        assert!(r.0.undo());
        assert_eq!(r.point("C"), p(1.0, 3.0));
        assert!(r.0.undo() && r.0.doc.len() == 4 && r.0.undo() && r.0.doc.is_empty() && !r.0.undo());
        assert!(r.0.redo() && r.0.redo() && r.0.redo() && !r.0.redo());
        assert_eq!(r.point("C"), p(2.0, 4.0));
    }

    #[test]
    fn points_stick_to_what_is_under_the_pointer() {
        let mut r = Rig::new(&["A = (0, 0)", "B = (4, 0)", "s = Segment(A, B)", "c = Circle(B, 2)"]);
        r.0.set_tool("point");
        r.click(0, p(1.02, 0.03)); // on the segment
        r.click(0, p(2.0, 0.0)); // crossing with the circle
        r.click(0, p(4.0, 2.0)); // on the circle
        r.click(0, p(4.0, 0.0)); // existing point: nothing new
        r.click(0, p(-3.0, 1.0)); // free
        assert_eq!(
            r.defs(),
            "A = (0, 0); B = (4, 0); s = Segment(A, B); c = Circle(B, 2); C = Point(s); D = Intersect(s, c, 1); E = Point(c); F = (-3, 1)"
        );
        r.0.set_tool("move");
        r.drag(0, r.point("E"), p(8.0, 0.0));
        assert!(r.point("E").dist(p(6.0, 0.0)) < 1e-9);
    }

    #[test]
    fn tools_ask_for_numbers_and_can_be_cancelled() {
        let mut r = Rig::new(&[]);
        r.0.set_tool("circleRadius");
        r.click(0, p(1.0, 1.0));
        assert!(r.0.state().contains("\"ask\":\"number\""));
        assert_eq!(r.0.answer("x+").unwrap_err().key, "syntax");
        assert_eq!(r.0.answer("Q").unwrap_err().key, "unknown");
        r.0.answer("2.5").unwrap();
        assert_eq!(r.defs(), "A = (1, 1); c = Circle(A, 2.5)");
        r.click(0, p(-3.0, 1.0));
        r.0.escape();
        assert_eq!(r.0.doc.len(), 2, "the centre of the cancelled circle is gone");
        r.0.undo();
        assert!(r.0.doc.is_empty());
    }

    #[test]
    fn drawing_by_dragging() {
        let mut r = Rig::new(&[]);
        r.0.set_tool("segment");
        r.drag(0, p(0.0, 0.0), p(3.0, 2.0));
        assert_eq!(r.defs(), "A = (0, 0); B = (3, 2); f = Segment(A, B)");
        r.0.set_tool("move");
        r.drag(0, p(1.5, 1.0), p(2.5, 1.0)); // the whole segment
        assert_eq!((r.point("A"), r.point("B")), (p(1.0, 0.0), p(4.0, 2.0)));
        r.0.undo();
        r.0.undo();
        assert!(r.0.doc.is_empty());
    }

    #[test]
    fn a_pyramid_in_space() {
        let mut r = Rig::new(&[]);
        r.0.set_tool("pyramid");
        for q in [p(-2.0, -2.0), p(2.0, -2.0), p(2.0, 2.0), p(-2.0, 2.0), p(-2.0, -2.0), v3(0.0, 0.0, 4.0)] {
            r.click(1, q);
        }
        assert!(r.defs().ends_with("poly1 = Polygon(A, B, C, D); E = (0, 0, 4); pyramid1 = Pyramid(poly1, E)"), "{}", r.defs());
        // The apex moves up and down after a second click.
        r.0.set_tool("move");
        r.click(1, v3(0.0, 0.0, 4.0));
        r.drag(1, v3(0.0, 0.0, 4.0), v3(1.0, 1.0, 4.0));
        assert_eq!(r.point("E"), v3(1.0, 1.0, 4.0));
        r.click(1, v3(1.0, 1.0, 4.0));
        r.drag(1, v3(1.0, 1.0, 4.0), v3(1.0, 1.0, 5.0));
        assert_eq!(r.point("E"), v3(1.0, 1.0, 5.0));
        // Midpoint of an edge that is not an object of its own
        r.0.set_tool("midpoint");
        let e = v3(1.0, 1.0, 5.0).lerp(p(2.0, -2.0), 0.3);
        r.click(1, e);
        assert!(r.0.doc.show_def(r.last().0).starts_with("Midpoint(Edge(pyramid1"), "{}", r.defs());
        // Removing the pyramid's base removes the pyramid.
        r.0.delete(&[r.0.doc.find("poly1").unwrap()]);
        assert!(r.0.doc.find("pyramid1").is_none());
    }

    #[test]
    fn paths_follow_the_range_of_their_slider() {
        let mut e = Engine::new();
        for c in ["r = 1", "P = (r, r)", "k = Locus(P, r)"] {
            e.command(c).unwrap();
        }
        let id = |e: &Engine, n: &str| e.doc.find(n).unwrap();
        let end = |e: &Engine| match e.doc.value(id(e, "k")) {
            Value::Curve { runs, .. } => runs.iter().flatten().map(|p| p.x).fold(f64::MIN, f64::max),
            v => panic!("{v:?}"),
        };
        assert_eq!(end(&e), 5.0);
        e.style(&[id(&e, "r")], "{\"range\":[0,12,0.1]}", true);
        assert_eq!(end(&e), 12.0);
        let file = e.save();
        e.undo();
        assert_eq!(end(&e), 5.0);
        e.redo();
        assert_eq!(end(&e), 12.0);
        let mut f = Engine::new();
        f.load(&file).unwrap();
        assert_eq!(end(&f), 12.0);
    }

    #[test]
    fn texts_from_commands_stand_below_each_other() {
        let mut e = Engine::new();
        for c in ["\"one\"", "\"two\"", "t = \"three\"", "t = \"four\""] {
            e.command(c).unwrap();
        }
        let y: Vec<f64> = e.doc.iter().filter_map(|(_, v)| if let Value::Text { at, .. } = v { Some(at.y) } else { None }).collect();
        assert!(y.len() == 3 && y[0] == 0.0 && y[1] < -0.3 && y[2] < y[1] - 0.3, "{y:?}");
    }

    #[test]
    fn a_drag_ends_where_the_button_comes_up() {
        let mut r = Rig::new(&["A = (1,1)"]);
        let (a, b) = (r.screen(0, v3(1.0, 1.0, 0.0)), r.screen(0, v3(3.0, 2.0, 0.0)));
        r.0.pointer_down(0, a[0], a[1], button::PRIMARY, Mods::default());
        r.0.pointer_up(0, b[0], b[1], Mods::default());
        assert_eq!(r.point("A"), v3(3.0, 2.0, 0.0));
    }

    #[test]
    fn a_frame_stays_in_the_window() {
        let mut e = Engine::new();
        e.resize(0, 1000.0, 500.0);
        e.resize(1, 1000.0, 500.0);
        for c in ["A = (-4, -2)", "B = (4, 2)", "q = Cube(A, B)"] {
            e.command(c).unwrap();
        }
        let inside = |e: &Engine| {
            [A, B].iter().all(|&p| {
                let (s, t) = (e.v2.at(p), e.v3.project(p));
                s[0] > 0.0 && s[1] > 0.0 && s[0] < e.v2.w && s[1] < e.v2.h && t[0] > 0.0 && t[1] > 0.0 && t[0] < e.v3.w && t[1] < e.v3.h
            })
        };
        const A: V3 = v3(-4.0, -2.0, 0.0);
        const B: V3 = v3(4.0, 2.0, 0.0);
        e.fit(0);
        e.fit(1);
        assert!(inside(&e));
        let file = e.save();
        // Smaller window, then the old one again
        let (k2, k3) = (e.v2.scale, e.v3.scale);
        e.resize(0, 300.0, 400.0);
        e.resize(1, 300.0, 400.0);
        assert!(inside(&e) && e.v2.scale < k2 && e.v3.scale < k3);
        e.load(&file).unwrap();
        assert!(inside(&e) && e.v2.scale < k2 && e.v3.scale < k3);
        e.resize(0, 1000.0, 500.0);
        e.resize(1, 1000.0, 500.0);
        assert!((e.v2.scale / k2 - 1.0).abs() < 1e-9 && (e.v3.scale / k3 - 1.0).abs() < 1e-9);
        // The same window shows exactly the same.
        e.load(&file).unwrap();
        assert_eq!(e.save(), file);
        // Controls in the corner stay free, in every window and direction.
        for (w, h) in [(300.0, 400.0), (900.0, 300.0), (400.0, 300.0)] {
            e.resize(0, 500.0, 500.0);
            e.resize(1, 500.0, 500.0);
            e.fit_beside(0, [200.0, 100.0, 0.0]);
            e.fit_beside(1, [200.0, 100.0, 0.0]);
            e.resize(0, w, h);
            e.resize(1, w, h);
            for turn in 0..8 {
                e.look(turn as f64, 0.3);
                assert!(inside(&e));
                for p in [e.v2.at(A), e.v2.at(B)] {
                    assert!(p[0] > 200.0 || p[1] < h - 100.0, "{w} × {h}: {p:?}");
                }
                let c = e.v3.project(e.v3.frame.unwrap().mid);
                assert!((c[0] - w / 2.0).abs() < 1e-6 && (c[1] - (h - 100.0) / 2.0).abs() < 1e-6 || (c[0] - (w + 200.0) / 2.0).abs() < 1e-6 && (c[1] - h / 2.0).abs() < 1e-6);
            }
        }
        // A column on the right stays free as well, and costs nothing where there is room.
        for (w, h, more) in [(300.0, 400.0, [0.0, 0.0]), (300.0, 400.0, [200.0, 100.0]), (900.0, 300.0, [0.0, 0.0])] {
            e.resize(0, w, h);
            e.resize(1, w, h);
            e.fit_beside(0, [more[0], more[1], 50.0]);
            e.fit_beside(1, [more[0], more[1], 50.0]);
            assert!(inside(&e) && e.v2.at(B)[0] < w - 50.0 && e.v3.project(B)[0] < w - 50.0);
            assert!(w < 500.0 || (e.v2.x - e.v2.frame.unwrap().mid.x).abs() < 1e-9);
        }
        e.resize(0, 1000.0, 500.0);
        e.resize(1, 1000.0, 500.0);
        e.load(&file).unwrap();
        // A view that was moved by hand keeps its scale.
        e.zoom(0, 10.0, 10.0, 2.0);
        let k = e.v2.scale;
        e.resize(0, 500.0, 500.0);
        assert_eq!(e.v2.scale, k);
    }

    #[test]
    fn dragging_a_body_turns_the_view_first() {
        let mut r = Rig::new(&["A = (0,0,0)", "B = (2,0,0)", "q = Cube(A, B)"]);
        let (yaw, face) = (r.0.v3.yaw, v3(2.0, 1.0, 1.0));
        r.0.v3.scale = 120.0;
        r.drag(1, face, v3(2.0, 1.0, 1.6));
        assert_eq!(r.point("A"), ORIGIN);
        r.drag(1, face, v3(2.0, 1.6, 1.0));
        assert!((r.0.v3.yaw - yaw).abs() > 0.1);
        r.click(1, face);
        r.drag(1, face, v3(2.0, 2.0, 1.0));
        assert!(r.point("A").y > 0.5);
    }

    #[test]
    fn bodies_get_named_corners() {
        let mut r = Rig::new(&["A = (0, 0)", "B = (2, 0)", "C = (0, 2)", "t = Polygon(A, B, C)"]);
        r.0.command("Prism(t, 3)").unwrap();
        assert_eq!(r.point("A'"), v3(0.0, 0.0, 3.0));
        r.0.command("Cube(A, B)").unwrap();
        assert_eq!(r.0.doc.iter().filter(|(n, _)| n.op == Op::Vertex).count(), 3 + 6);
        let mut again = Engine::new();
        again.load(&r.0.save()).unwrap();
        assert_eq!(again.save(), r.0.save());
    }

    /// Clicks through every form of every tool in a scene that has all kinds of objects.
    #[test]
    fn every_tool_builds_something() {
        let scene = [
            "P1 = (-6, 4)", "P2 = (-4, 5)", "P3 = (-5, 2)", "P4 = (-2, 4.5)", "P5 = (-1, 1)", "f = Line((-7, -4), (7, -3))",
            "g = Segment((5, 4), (7, 0))", "g2 = Segment((1, 5), (4, 5.5))", "u = Vector((-7, 0), (-6, 1))", "c = Circle((3, 2), 1)", "c2 = Circle((-3, -1.5), 0.8)",
            "G1 = Polygon((1, -1), (3, -1), (2, -2.5))", "M = Point(c)", "N = Midpoint(M, P5)", "pl = Plane((0, 0, 5), (1, 0, 5), (0, 1, 5.5))",
            "pl2 = Plane((0, 0, 5), (1, 0, 5), (0, 1, 7))", "sp = Sphere((0, 0, 5), 1)", "sp2 = Sphere((1, 0, 5), 1)", "so = Pyramid(G1, (2, -1.5, 6))",
            "k1(x) = (x^3 - x)/(x^2 + 1)", "k2(x) = 0.2x",
        ];
        for t in TOOLS {
            for (i, f) in t.forms.iter().enumerate() {
                let mut r = Rig::new(&scene);
                let n = r.0.doc.len();
                r.0.set_tool(t.id);
                let mut used: Vec<String> = vec![];
                for ty in f.args.iter().filter(|t| **t != Ty::N) {
                    let ty = if *ty == Ty::Fx { &Ty::Fn } else { ty };
                    let pick = r.0.doc.iter().find(|(n, _)| ty.accepts(n.kind) && !used.contains(&n.name) && (*ty != Ty::F || n.kind != Kind::Curve)).map(|(n, _)| (n.name.clone(), n.kind));
                    let (text, kind) = pick.unwrap_or_else(|| panic!("{ty:?}"));
                    used.push(text.clone());
                    let before = r.0.doc.snapshot();
                    r.0.picks.push(Pick { text, kind, at: ORIGIN, before });
                }
                let number = f.args.contains(&Ty::N).then_some(if t.default.contains('°') { "30°" } else { "3" });
                r.0.try_build(i, number).unwrap_or_else(|e| panic!("{} form {i}: {e:?}", t.id));
                assert!(r.0.doc.len() > n || t.id == "attach", "{} form {i} made nothing", t.id);
                let s = r.0.save();
                let mut e = Engine::new();
                e.load(&s).unwrap_or_else(|x| panic!("{} form {i}: {x:?}", t.id));
                assert_eq!(e.save(), s);
                r.0.undo();
                assert_eq!(r.0.doc.len(), n);
            }
        }
    }

    #[test]
    fn polylines_nets_traces_and_steps() {
        let mut r = Rig::new(&[]);
        r.0.set_tool("polyline");
        for q in [p(0.0, 0.0), p(2.0, 0.0), p(2.0, 2.0), p(2.0, 2.0)] {
            r.click(0, q);
        }
        for q in [p(-2.0, 0.0), p(-4.0, 0.0), p(-4.0, 2.0), p(-2.0, 0.0)] {
            r.click(0, q);
        }
        assert_eq!(r.defs(), "A = (0, 0); B = (2, 0); C = (2, 2); path1 = Polyline(A, B, C); D = (-2, 0); E = (-4, 0); F = (-4, 2); path2 = Polyline(D, E, F, D)");
        r.0.command("l = Length(path1)").unwrap();
        assert_eq!(r.0.numbers(r.last().0.id), Some(vec![4.0]));

        let b = r.0.doc.find("B").unwrap();
        r.0.style(&[b], "{\"trace\":true}", true);
        r.0.set_tool("move");
        r.drag(0, p(2.0, 0.0), p(3.0, 1.0));
        assert_eq!(r.0.traces.len(), 5);
        assert!(r.0.state().contains("\"traces\":true"));
        r.0.style(&[b], "{\"trace\":false}", true);
        assert!(r.0.traces.is_empty());

        r.0.set_step(Some(4));
        assert_eq!(r.0.shown().iter().filter(|(n, _)| n.style.visible).count(), 4);
        let s = r.screen(0, p(-4.0, 0.0));
        assert_eq!(r.0.object_at(0, s[0], s[1], false), None);
        assert!(r.0.save().contains("path2") && !r.0.save().contains("\"visible\":false"));
        r.0.command("Z = (9, 9)").unwrap();
        assert_eq!(r.0.step, None);

        // The corners stay when the parts take the place of the whole solid.
        let mut r = Rig::new(&["q = Cube((0,0,0), (2,0,0))", "p = Plane((0,0,1), xOyPlane)", "d = Cut(q, p)"]);
        let seen = |r: &Rig| r.0.shown().iter().filter(|(n, _)| n.style.visible).map(|(n, _)| n.id).collect::<Vec<_>>();
        let all = seen(&r);
        assert_eq!(r.0.stages().len(), 4);
        r.0.set_step(Some(4));
        assert_eq!(seen(&r), all);
        r.0.set_step(Some(1));
        assert!(!seen(&r).is_empty() && seen(&r).len() + 3 == all.len());
        // A cone that cannot be divided askew stays.
        let r = Rig::new(&["k = Cone((0,0,0), (0,0,4), 2)", "p = Plane((0,0,1), (1,0,1.5), (0,1,1))", "d = Cut(k, p)"]);
        assert!(r.0.doc.get(r.0.doc.find("k").unwrap()).unwrap().style.visible);

        // The net of a cube is flat, has six squares and the surface of the cube.
        let mut r = Rig::new(&["q = Cube((0,0,0), (2,0,0))", "t = 1", "k = Net(q, t)", "a = Area(k)"]);
        let Value::Curve { runs, .. } = r.0.doc.value(r.0.doc.find("k").unwrap()) else { panic!() };
        assert_eq!(runs.len(), 6);
        assert!(runs.iter().flatten().all(|p| p.z.abs() < 1e-9));
        assert_eq!(r.0.numbers(r.0.doc.find("a").unwrap()).map(|v| (v[0] * 1e6).round() / 1e6), Some(24.0));
        let t = r.0.doc.find("t").unwrap();
        assert_eq!(r.0.doc.get(t).unwrap().style.range, [0.0, 1.0, 0.01]);
        r.0.set_value(t, [0.0; 3], true);
        let Value::Curve { runs, .. } = r.0.doc.value(r.0.doc.find("k").unwrap()) else { panic!() };
        assert!(runs.iter().flatten().all(|p| [p.x, p.y, p.z].iter().all(|c| c.abs() < 1e-9 || (c - 2.0).abs() < 1e-9)));
    }

    #[test]
    fn attaching_copying_and_messages() {
        let mut r = Rig::new(&["A = (0, 0)", "c = Circle(A, 2)", "B = (3, 0)", "f = Line(B, (3, 1))"]);
        r.0.set_tool("attach");
        r.click(0, p(3.0, 0.0));
        r.click(0, p(0.0, 2.0));
        assert_eq!(r.0.doc.show_def(r.0.doc.get(r.0.doc.find("B").unwrap()).unwrap()), "Point(c)");
        assert_eq!(r.point("B"), p(2.0, 0.0));
        r.0.free(r.0.doc.find("B").unwrap()).unwrap();
        assert!(r.0.doc.get(r.0.doc.find("B").unwrap()).unwrap().is_free());
        // A centre cannot sit on its own circle.
        r.0.set_tool("attach");
        r.click(0, p(0.0, 0.0));
        r.click(0, p(0.0, 2.0));
        assert!(r.0.state().contains("\"notice\":\"circular|A\""), "{}", r.0.state());
        r.0.set_tool("intersect");
        r.0.command("g = Line((-5, 5), (5, 5))").unwrap();
        r.0.set_tool("intersect");
        r.click(0, p(0.0, 2.0));
        r.click(0, p(-2.0, 5.0));
        assert!(r.0.state().contains("\"notice\":\"undefined|"), "{}", r.0.state());

        let n = r.0.doc.len();
        let part = r.0.copy(&[r.0.doc.find("c").unwrap()]);
        r.0.paste(0, &part).unwrap();
        assert_eq!(r.0.doc.len(), n + 2);
        let c = r.0.selected[0];
        let Value::Conic(k) = r.0.doc.value(c) else { panic!() };
        assert!(k.a == 2.0 && k.c.x > 0.1 && k.c.y < -0.1, "{k:?}");
        r.0.undo();
        assert_eq!(r.0.doc.len(), n);
        // Into another drawing, names and places stay.
        let mut e = Engine::new();
        e.paste(0, &part).unwrap();
        assert_eq!(Rig(e).defs(), "A = (0, 0); c = Circle(A, 2)");
    }

    #[test]
    fn seen_from_the_front() {
        let mut r = Rig::new(&["A = (0,0,0)", "B = (1,0,0)", "C = (0,1,1)", "q = Plane(A,B,C)"]);
        let [y, t] = r.0.facing(r.last().0.id).unwrap();
        r.0.look(y, t);
        let (a, b, c) = (r.screen(1, p(0.0, 0.0)), r.screen(1, p(1.0, 0.0)), r.screen(1, v3(0.0, 1.0, 1.0)));
        let d = |a: [f64; 2], b: [f64; 2]| hypot(a[0] - b[0], a[1] - b[1]) / r.0.v3.scale;
        assert!((d(a, b) - 1.0).abs() < 1e-9 && (d(a, c) - 2f64.sqrt()).abs() < 1e-9);
    }

    /// Random use of the whole program: nothing may panic, files must round-trip and
    /// undo must lead back.
    #[test]
    fn random_use() {
        // More with SEEDS=2000, others with FIRST=1000
        let env = |k: &str| std::env::var(k).ok().and_then(|s| s.parse::<u64>().ok());
        let first = env("FIRST").unwrap_or(0);
        for seed in first..first + env("SEEDS").unwrap_or(60) {
            let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
            let mut rnd = |n: u64| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x >> 11) % n
            };
            let mut e = Engine::new();
            let mut spots: Vec<[f64; 2]> = vec![[400.0, 300.0]];
            // Half of the drawings begin with graphs.
            const GRAPHS: [&str; 12] = [
                "f(x) = a x^2 - 1", "g(x) = sin(x) + a", "h(x) = 1/x, x < 4", "k(x) = If(x < 1, x, 3 - x)", "m(x) = f'(x) + 1", "I = Integral(f, 0, 2)",
                "n(x) = floor(x)", "R = Root(f)", "U = UpperSum(g, -2, 1, 6)", "t = Tangent(1, f)", "s = Asymptote(h)", "q = Area(f, g, -1, 1)",
            ];
            for _ in 0..seed % 4 * 4 {
                let _ = e.command(GRAPHS[rnd(12) as usize]);
            }
            for _ in 0..220 {
                let view = (seed % 2) as usize;
                let s = if rnd(3) == 0 { spots[rnd(spots.len() as u64) as usize] } else { [150.0 + rnd(500) as f64, 100.0 + rnd(400) as f64] };
                spots.push(s);
                let m = Mods { shift: rnd(9) == 0, add: rnd(9) == 0, alt: rnd(5) == 0, touch: rnd(4) == 0 };
                match rnd(32) {
                    24 => {
                        let ids: Vec<Id> = e.doc.iter().map(|(n, _)| n.id).filter(|_| rnd(3) == 0).take(4).collect();
                        let _ = (e.relations(&ids), e.facing(ids.first().copied().unwrap_or(9)), e.tikz(view));
                        let part = e.copy(&ids);
                        if e.doc.len() < 120 {
                            e.paste(view, &part).unwrap_or_else(|x| panic!("seed {seed}: {x:?}\n{part}"));
                        }
                    }
                    25 => e.set_step(Some(rnd(12) as usize)),
                    26 => e.set_step(None),
                    27 => {
                        let ids: Vec<Id> = e.doc.iter().map(|(n, _)| n.id).filter(|_| rnd(2) == 0).collect();
                        e.style(&ids, if rnd(2) == 0 { "{\"trace\":true}" } else { "{\"trace\":false}" }, true);
                    }
                    28 => drop(e.nudge(view, 1.0, 0.0, 0.0)),
                    29 => e.free(e.doc.iter().last().map_or(9, |x| x.0.id)).unwrap_or(()),
                    30 => {
                        let _ = e.command(GRAPHS[rnd(12) as usize]).map(|_| e.set_ratio([1.0, 0.3, 20.0, 1.0][rnd(4) as usize]));
                        let _ = e.command(["true", "1.5", "If(1 < 2, 3, 4)", "A == B", "x(A) > 0 || true"][rnd(5) as usize]);
                    }
                    31 => {
                        let all: Vec<(Id, String)> = e.doc.iter().map(|(n, _)| (n.id, n.name.clone())).collect();
                        let ids: Vec<Id> = all.iter().map(|a| a.0).filter(|_| rnd(3) == 0).collect();
                        let n = all.get(rnd(all.len().max(1) as u64) as usize).map_or("A", |a| a.1.as_str());
                        let when = [n.to_string(), format!("{n} > 1"), format!("x({n}) < 1 && !(y({n}) > 0)"), format!("{n} != {n}"), String::new()];
                        let _ = e.set_when(&ids, &when[rnd(5) as usize], rnd(2) == 0);
                    }
                    0..=5 => {
                        e.set_tool(TOOLS[rnd(TOOLS.len() as u64) as usize].id);
                    }
                    6..=15 => {
                        e.pointer_move(view, s[0], s[1], false, m);
                        e.pointer_down(view, s[0], s[1], 0, m);
                        if rnd(3) == 0 {
                            e.pointer_move(view, s[0] + 30.0, s[1] + rnd(60) as f64, true, m);
                            e.pointer_up(view, s[0] + 30.0, s[1] + 20.0, m);
                        } else {
                            e.pointer_up(view, s[0], s[1], m);
                        }
                    }
                    16 | 17 => {
                        let _ = e.answer(["2", "3", "40°", "0", "-1", "\"", "A", "t = {1 + 1}"][rnd(8) as usize]);
                    }
                    18 => drop(e.undo()),
                    19 => drop(e.redo()),
                    20 => e.escape(),
                    21 => drop(e.finish()),
                    22 => e.zoom(view, s[0], s[1], 0.5 + rnd(20) as f64 / 10.0),
                    _ => e.orbit(rnd(100) as f64 - 50.0, rnd(100) as f64 - 50.0),
                }
                e.render(0);
                let ok = e.render(1).ops.iter().all(|v| v.is_finite());
                assert!(ok, "seed {seed}");
            }
            e.cancel();
            for (n, v) in e.doc.iter() {
                assert!(v.is_finite(), "{}", n.name);
            }
            let s = e.save();
            let mut f = Engine::new();
            f.load(&s).unwrap_or_else(|x| panic!("seed {seed}: {x:?}\n{s}"));
            assert_eq!(f.save(), s, "seed {seed}");
            assert_eq!(e.values(), f.values(), "seed {seed}");
            while e.undo() {}
            assert!(e.doc.is_empty() || e.undo.is_empty());
        }
    }
}
