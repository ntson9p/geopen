//! What the flat and the spatial view have in common: settings, labels, marks, hits.

use crate::doc::*;
use crate::draw::*;
use crate::expr::Id;
use crate::function::Fun;
use crate::json::{Json, ObjW};
use crate::math::*;
use crate::ops::{Kind, Op};
use crate::show;
use crate::value::*;
use std::sync::Arc;

/// Settings that are saved with a construction.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub axes: [bool; 2],
    pub grid: [bool; 2],
    /// New and moved points stick to grid crossings that are close
    pub snap: bool,
    /// Decimal places of shown values
    pub digits: u8,
    pub font: f32,
    pub perspective: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { axes: [true, true], grid: [true, true], snap: true, digits: 2, font: 15.0, perspective: false }
    }
}

impl Settings {
    pub fn write(&self, out: &mut String) {
        let mut o = ObjW::new(out);
        o.bool("axes", self.axes[0])
            .bool("axes3", self.axes[1])
            .bool("grid", self.grid[0])
            .bool("grid3", self.grid[1])
            .bool("snap", self.snap)
            .num("digits", self.digits as f64)
            .num("font", self.font as f64)
            .bool("perspective", self.perspective);
        o.end();
    }
    /// Applies the fields that are present.
    pub fn read(&mut self, j: &Json) {
        let ([a, a3], [g, g3]) = (&mut self.axes, &mut self.grid);
        for (k, f) in [
            ("axes", a),
            ("axes3", a3),
            ("grid", g),
            ("grid3", g3),
            ("snap", &mut self.snap),
            ("perspective", &mut self.perspective),
        ] {
            if let Some(v) = j.bool(k) {
                *f = v;
            }
        }
        if let Some(v) = j.num("digits") {
            self.digits = v.clamp(0.0, 12.0) as u8;
        }
        if let Some(v) = j.num("font") {
            self.font = v.clamp(8.0, 48.0) as f32;
        }
    }
}

/// Everything besides the construction that changes how it is painted.
pub struct Scene<'a> {
    pub doc: &'a Doc,
    pub set: &'a Settings,
    pub theme: Theme,
    pub selected: &'a [Id],
    pub hover: Option<Id>,
    /// Earlier positions of objects that leave a trace
    pub traces: &'a [(Id, Value)],
}

impl Scene<'_> {
    /// Colour and extra width of the glow behind an object.
    pub fn glow(&self, id: Id) -> Option<(u32, f32)> {
        if self.selected.contains(&id) {
            Some((self.theme.accent, 0.45))
        } else {
            (self.hover == Some(id)).then_some((self.theme.accent, 0.22))
        }
    }
}

/// Maps the construction to the screen.
pub trait Proj {
    fn at(&self, p: V3) -> [f64; 2];
    /// Pixels per unit near a point
    fn px(&self, p: V3) -> f64;
    /// Is a point in front of the viewer?
    fn sees(&self, _: V3) -> bool {
        true
    }
    /// Part of a line that is visible, as parameters
    fn clip(&self, l: &Line, margin: f64) -> Option<(f64, f64)>;
    /// Width and height of the window
    fn window(&self) -> [f64; 2];
    /// The part of the drawing plane in the window, where graphs are drawn
    fn frame(&self) -> Option<crate::graph::Frame> {
        None
    }
}

/// An object under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub id: Id,
    /// 0 points, 1 texts and marks, 2 lines and curves, 3 areas
    pub rank: u8,
    /// Distance in pixels
    pub d: f64,
    /// Closest point of the object
    pub at: V3,
    /// Larger is closer to the viewer
    pub depth: f64,
    /// Side or face of a polygon or solid, counted from 1
    pub part: Option<(Op, u32)>,
}

pub fn sort_hits(v: &mut [Hit]) {
    v.sort_by(|a, b| {
        let key = |h: &Hit| (h.rank, if h.rank < 3 { h.d } else { -h.depth });
        let (x, y) = (key(a), key(b));
        x.0.cmp(&y.0).then(x.1.total_cmp(&y.1)).then(b.id.cmp(&a.id))
    });
}

/// `sure` tells whether the value is proven.
/// Above the last place of a graph on the right that is not too close to the border, and further left than `x` pixels
fn on_graph(pr: &impl Proj, f: &Fun, x: f64) -> Option<[f64; 2]> {
    let [w, h] = pr.window();
    let v = pr.frame()?;
    let runs: Vec<_> = f.plot(&v).runs.iter().flat_map(|r| crate::graph::clip(r, v.y0, v.y1)).collect();
    let inside = |p: &[f64; 2]| p[0] > 24.0 && p[0] < x.min(w - 24.0) && p[1] > 24.0 && p[1] < h - 24.0;
    let at = |p: &(f64, f64)| pr.at(v3(p.0, p.1, 0.0));
    let steps = runs.iter().flat_map(|r| r.windows(2)).filter(|w| w.iter().all(|p| pr.sees(v3(p.0, p.1, 0.0)))).filter_map(|w| {
        // A long step can leave the window.
        let (p, q) = (at(&w[0]), at(&w[1]));
        let n = (hypot(q[0] - p[0], q[1] - p[1]) / 8.0).ceil().clamp(1.0, 400.0) as usize;
        let on = (0..=n).rev().map(|i| i as f64 / n as f64).map(|t| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]).find(inside)?;
        Some((on, [q[0] - p[0], q[1] - p[1]]))
    });
    let (p, d) = steps.max_by(|a, b| a.0[0].total_cmp(&b.0[0]))?;
    let l = hypot(d[0], d[1]).max(1e-9);
    // To the upper left of it
    let (nx, ny) = (d[1] / l, -d[0].abs() / l);
    let nx = if d[0] < 0.0 { -nx } else { nx };
    Some([p[0] + nx * 13.0, p[1] + ny * 13.0])
}
pub fn label_text(s: &Settings, n: &Node, v: &Value, sure: bool) -> Option<String> {
    let d = s.digits as usize;
    let about = if sure { "" } else { "≈ " };
    match (n.style.label, v) {
        (_, Value::Undef) | (Label::None, _) => None,
        (_, Value::Text { s, .. }) => Some(s.clone()),
        (Label::Name, _) => Some(marked(&n.name)),
        (Label::Value, _) => Some(show::value(v, d)).filter(|s| !s.is_empty()).map(|s| format!("{about}{s}")),
        (Label::NameValue, Value::Function(f)) => Some(format!("{}({}) = {}", marked(&n.name), n.var(), f.text)),
        (Label::NameValue, Value::Point(_)) => Some(format!("{} {}", marked(&n.name), show::value(v, d))),
        (Label::NameValue, _) => Some(format!("{} {} {}", marked(&n.name), if sure { "=" } else { "≈" }, show::value(v, d))),
        (Label::Caption, _) if n.style.caption.is_empty() => Some(marked(&n.name)),
        (Label::Caption, _) => Some(n.style.caption.replace("%n", &marked(&n.name)).replace("%v", &show::value(v, d))),
    }
}

pub const ANGLE_R: f64 = 26.0;

pub fn is_right(a: &Angle) -> bool {
    (a.v - PI / 2.0).abs() < 1e-9
}

/// Outline of an angle mark as points, starting and ending on the sides.
pub fn angle_outline(a: &Angle, r: f64) -> Vec<V3> {
    if is_right(a) {
        let (u, w) = (a.u * (r * 0.55), a.u.rotated(a.n, a.v) * (r * 0.55));
        return vec![a.at + u, a.at + u + w, a.at + w];
    }
    let n = (a.v / 0.12).ceil().max(1.0) as usize;
    (0..=n).map(|i| a.at + a.u.rotated(a.n, a.v * i as f64 / n as f64) * r).collect()
}

/// Screen position and alignment of a label before the user's own offset.
pub fn label_place(pr: &impl Proj, n: &Node, v: &Value) -> Option<([f64; 2], Anchor)> {
    let beside = |p: V3, q: V3| {
        // Next to the middle of a segment, on its upper or left side. If it ends behind the
        // viewer, next to the middle of the part in the window.
        let (p, q) = if pr.sees(p) && pr.sees(q) {
            (p, q)
        } else {
            let l = Line { p, d: q - p, ext: Extent::Segment };
            let (a, b) = pr.clip(&l, 0.0)?;
            (l.at(a), l.at(b))
        };
        let (a, b) = (pr.at(p), pr.at(q));
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = hypot(dx, dy).max(1e-9);
        let (mut nx, mut ny) = (dy / l, -dx / l);
        if ny > 0.05 || (ny.abs() <= 0.05 && nx < 0.0) {
            (nx, ny) = (-nx, -ny);
        }
        Some(([(a[0] + b[0]) / 2.0 + nx * 14.0, (a[1] + b[1]) / 2.0 + ny * 13.0], Anchor::Middle))
    };
    let near = |p: V3, dx: f64, dy: f64| {
        let q = pr.at(p);
        pr.sees(p).then_some(([q[0] + dx, q[1] + dy], Anchor::Left))
    };
    let mid = |p: V3| pr.sees(p).then(|| (pr.at(p), Anchor::Middle));
    Some(match v {
        Value::Undef | Value::Bool(_) | Value::Formula(_) | Value::Study(_) => return None,
        Value::Area(a) => mid(a.at)?,
        Value::Function(f) => (on_graph(pr, f, f64::INFINITY)?, Anchor::Middle),
        Value::Point(p) => near(*p, 4.0 + n.style.size as f64 * 0.8, -6.0 - n.style.size as f64 * 0.8)?,
        Value::Text { at, .. } => (pr.at(*at), Anchor::Left),
        Value::Num(k) => match n.op {
            Op::Distance => near(k.at?, 6.0, -12.0)?,
            _ => mid(k.at?)?,
        },
        Value::Line(l) if l.ext == Extent::Segment => beside(l.p, l.p + l.d)?,
        Value::Line(l) => {
            let (a, b) = pr.clip(l, -24.0)?;
            // Near the upper end.
            let (p, q) = (pr.at(l.at(a)), pr.at(l.at(b)));
            let t = if p[1] < q[1] { a + (b - a) * 0.04 } else { b - (b - a) * 0.04 };
            near(l.at(t), 8.0, 0.0)?
        }
        Value::Vector { at, v } => beside(*at, *at + *v)?,
        Value::Conic(c) => {
            let t = match (c.kind, c.arc) {
                (_, Some((s, w))) => s + w / 2.0,
                (ConicKind::Hyperbola, _) => 1.6,
                (ConicKind::Parabola, _) => 1.0,
                _ => PI * 0.3,
            };
            near(c.at(t), 5.0, -10.0)?
        }
        Value::Polygon(p) => mid(middle_of(p))?,
        Value::Curve { runs, .. } => {
            let r = runs.iter().max_by_key(|r| r.len())?;
            near(*r.get(r.len() / 3)?, 6.0, -10.0)?
        }
        Value::Angle(a) => {
            let r = (11.0 / (a.v / 2.0).sin().abs().max(0.05)).clamp(ANGLE_R + 15.0, ANGLE_R + 50.0);
            mid(a.at + a.u.rotated(a.n, a.v / 2.0) * (r / pr.px(a.at)))?
        }
        Value::Plane(_) => return None,
        Value::Sphere { c, r } => near(*c, r * pr.px(*c) * 0.72, -r * pr.px(*c) * 0.72)?,
        Value::Solid(s) => mid(s.center())?,
    })
}

pub fn middle_of(p: &[V3]) -> V3 {
    p.iter().fold(ORIGIN, |s, &q| s + q) * (1.0 / p.len().max(1) as f64)
}

/// What is drawn near points, so that their names can keep clear of it.
#[derive(Default)]
pub struct Strokes {
    seg: Vec<[[f64; 2]; 2]>,
    /// Angle marks: the corner and the direction of the middle
    marks: Vec<[[f64; 2]; 2]>,
    /// The window in square cells with the numbers of the strokes in them
    cells: Vec<Vec<u32>>,
    cols: usize,
    /// Labels of graphs and areas that others would cover, and how far they give way
    moves: Vec<(Id, [f64; 2])>,
}
/// Side of a cell in pixels
const CELL: f64 = 40.0;
/// Strokes that are closer to a point than this belong to it.
const NEAR: f64 = 3.0;

impl Strokes {
    pub fn new<'a>(pr: &impl Proj, axes: &[(V3, V3)], shown: impl Iterator<Item = (&'a Node, &'a Value)>) -> Strokes {
        let mut st = Strokes::default();
        let mut marks = vec![];
        for &(a, b) in axes {
            st.seg.push([pr.at(a), pr.at(b)]);
        }
        let mut chain = |p: &mut dyn Iterator<Item = V3>, closed: bool| {
            let q: Vec<_> = p.map(|p| pr.at(p)).collect();
            st.seg.extend(q.windows(2).map(|w| [w[0], w[1]]));
            if let (true, [a, .., b]) = (closed, &q[..]) {
                st.seg.push([*b, *a]);
            }
        };
        for (_, v) in shown {
            match v {
                Value::Line(l) => {
                    if let Some((a, b)) = pr.clip(l, 40.0) {
                        chain(&mut [l.at(a), l.at(b)].into_iter(), false);
                    }
                }
                Value::Vector { at, v } => chain(&mut [*at, *at + *v].into_iter(), false),
                Value::Conic(c) => {
                    let (a, w) = c.arc.unwrap_or(if c.kind == ConicKind::Ellipse { (0.0, TAU) } else { (-3.0, 6.0) });
                    chain(&mut (0..=72).map(|i| c.at(a + w * i as f64 / 72.0)), false);
                }
                Value::Polygon(p) => chain(&mut p.iter().copied(), true),
                Value::Function(f) => {
                    if let Some(v) = pr.frame() {
                        for r in f.plot(&v).runs.iter().filter(|r| r.len() < 4000).flat_map(|r| crate::graph::clip(r, v.y0, v.y1)) {
                            chain(&mut r.iter().map(|p| v3(p.0, p.1, 0.0)), false);
                        }
                    }
                }
                Value::Curve { runs, closed } => runs.iter().filter(|r| r.len() < 400).for_each(|r| chain(&mut r.iter().copied(), *closed)),
                Value::Solid(s) => {
                    if let Solid::Poly { verts, .. } = s {
                        for (a, b) in s.edges() {
                            chain(&mut [verts[a as usize], verts[b as usize]].into_iter(), false);
                        }
                    }
                }
                Value::Angle(a) => marks.push([pr.at(a.at), pr.at(a.at + a.u.rotated(a.n, a.v / 2.0) * (ANGLE_R / pr.px(a.at)))]),
                _ => {}
            }
        }
        st.marks = marks;
        st.sort_into_cells(pr.window());
        st
    }
    /// Finds room for the labels of graphs and areas, which often have the same place: one below the other for
    /// areas, and further back on the same graph. Labels that the user has moved stay where they are.
    pub fn spread(mut self, pr: &impl Proj, doc: &Doc, s: &Settings, shown: &[(&Node, &Value)]) -> Strokes {
        let of = |graph: bool| shown.iter().filter(move |(_, v)| if graph { matches!(v, Value::Function(_)) } else { matches!(v, Value::Area(_)) });
        if of(true).count() + of(false).count() == 0 {
            return self;
        }
        let around = |p: &V3| (pr.at(*p), 6.0);
        let dots = shown.iter().filter_map(|(_, v)| if let Value::Point(p) = v { Some(around(p)) } else { None });
        let mut taken: Vec<[f64; 4]> = dots.map(|(p, r)| [p[0] - r, p[1] - r, p[0] + r, p[1] + r]).collect();
        for (n, v) in of(true).chain(of(false)) {
            let Some(text) = label_text(s, n, v, !doc.in_doubt(n.id)) else { continue };
            let Some((p, anchor)) = label_place(pr, n, v) else { continue };
            let font = s.font as f64;
            let place = |d: [f64; 2]| label_box([p[0] + d[0], p[1] + d[1]], anchor, &text, font);
            let own = n.style.off.map(f64::from);
            if own != [0.0; 2] {
                taken.push(place(own));
                continue;
            }
            let free = |d: &[f64; 2]| {
                let b = place(*d);
                !taken.iter().any(|t| b[0] < t[2] && t[0] < b[2] && b[1] < t[3] && t[1] < b[3])
            };
            let to = match v {
                Value::Function(f) => std::iter::successors(Some(p), |q| on_graph(pr, f, q[0] - 12.0)).take(20).map(|q| [q[0] - p[0], q[1] - p[1]]).find(free),
                _ => (0..14).map(|i| [0.0, font * 1.35 * f64::from((i + 1) / 2) * if i % 2 == 1 { -1.0 } else { 1.0 }]).find(free),
            };
            let to = to.unwrap_or([0.0; 2]);
            taken.push(place(to));
            if to != [0.0; 2] {
                self.moves.push((n.id, to));
            }
        }
        self
    }
    fn sort_into_cells(&mut self, [w, h]: [f64; 2]) {
        self.cols = (w / CELL) as usize + 1;
        let rows = (h / CELL) as usize + 1;
        self.cells = vec![vec![]; self.cols * rows];
        let cell = |v: f64, n: usize| ((v / CELL).floor().max(0.0) as usize).min(n - 1);
        for (i, [a, b]) in self.seg.iter().enumerate() {
            let (a, b) = if a[1] <= b[1] { (a, b) } else { (b, a) };
            if b[1] < -NEAR || a[1] > h + NEAR || a[0].min(b[0]) > w + NEAR || a[0].max(b[0]) < -NEAR {
                continue;
            }
            for r in cell(a[1] - NEAR, rows)..=cell(b[1] + NEAR, rows) {
                // Where the stroke is while it crosses this row
                let x = |y: f64| if b[1] - a[1] > 1e-9 { a[0] + (b[0] - a[0]) * ((y - a[1]) / (b[1] - a[1])).clamp(0.0, 1.0) } else { a[0] };
                let (mut p, mut q) = (x(r as f64 * CELL - NEAR), x((r + 1) as f64 * CELL + NEAR));
                if b[1] - a[1] <= 1e-9 {
                    (p, q) = (a[0], b[0]);
                }
                if p.max(q) < -NEAR || p.min(q) > w + NEAR {
                    continue;
                }
                for c in cell(p.min(q) - NEAR, self.cols)..=cell(p.max(q) + NEAR, self.cols) {
                    self.cells[r * self.cols + c].push(i as u32);
                }
            }
        }
    }
    /// Strokes that may be close to a point of the window
    fn around(&self, p: [f64; 2]) -> &[u32] {
        if p[0] < 0.0 || p[1] < 0.0 {
            return &[];
        }
        let c = (p[0] / CELL) as usize;
        if c >= self.cols { &[] } else { self.cells.get((p[1] / CELL) as usize * self.cols + c).map_or(&[], |v| v) }
    }

    /// Free direction around a screen point, preferably up and to the right.
    fn free(&self, p: [f64; 2]) -> [f64; 2] {
        let mut dirs: Vec<f64> = vec![];
        for &i in self.around(p) {
            let [a, b] = self.seg[i as usize];
            let d = [b[0] - a[0], b[1] - a[1]];
            let l2 = d[0] * d[0] + d[1] * d[1];
            let t = if l2 > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
            if hypot(a[0] + d[0] * t - p[0], a[1] + d[1] * t - p[1]) < NEAR {
                for e in [a, b] {
                    let (x, y) = (e[0] - p[0], e[1] - p[1]);
                    if hypot(x, y) > 5.0 {
                        dirs.push(y.atan2(x));
                    }
                }
            }
        }
        for [c, d] in &self.marks {
            if hypot(c[0] - p[0], c[1] - p[1]) < NEAR {
                dirs.push((d[1] - c[1]).atan2(d[0] - c[0]));
            }
        }
        let apart = |a: f64, b: f64| {
            // Both are at most one and a half turns apart.
            let d = (a - b).abs();
            (d - if d > TAU { TAU } else { 0.0 }).min((TAU - d).abs())
        };
        let mut best = (f64::MIN, -PI / 4.0);
        for i in 0..16 {
            let a = -PI / 4.0 + TAU * i as f64 / 16.0;
            let clear = dirs.iter().fold(1.1, |m: f64, &d| m.min(apart(a, d)));
            let score = clear - 0.16 * apart(a, -PI / 4.0);
            if score > best.0 + 1e-9 {
                best = (score, a);
            }
        }
        [best.1.cos(), best.1.sin()]
    }
}

/// Offset of a label: where the user dragged it, or for points a place next to the lines.
fn label_off(pr: &impl Proj, s: &Settings, n: &Node, v: &Value, t: &str, st: &Strokes) -> Option<[f64; 2]> {
    let o = n.style.off.map(f64::from);
    if let Some(m) = st.moves.iter().find(|m| m.0 == n.id) {
        return Some(m.1);
    }
    let (Value::Point(p), true) = (v, o == [0.0; 2]) else { return Some(o) };
    let p = pr.at(*p);
    let d = st.free(p);
    let (hw, hh) = (text_width(t, s.font as f64) / 2.0, s.font as f64 * 0.46);
    let gap = n.style.size as f64 * 0.8 + 2.5;
    let k = ((hw + gap) / d[0].abs().max(1e-9)).min((hh + gap) / d[1].abs().max(1e-9));
    let (base, _) = label_place(pr, n, v)?;
    Some([p[0] + d[0] * k - hw - base[0], p[1] + d[1] * k - base[1]])
}

pub struct Tag {
    pub at: [f64; 2],
    pub anchor: Anchor,
    pub text: String,
    pub off: [f32; 2],
}

pub fn label(pr: &impl Proj, doc: &Doc, s: &Settings, n: &Node, v: &Value, st: &Strokes) -> Option<Tag> {
    let text = label_text(s, n, v, !doc.in_doubt(n.id))?;
    let off = label_off(pr, s, n, v, &text, st)?;
    let (p, anchor) = label_place(pr, n, v)?;
    Some(Tag { at: [p[0] + off[0], p[1] + off[1]], anchor, text, off: off.map(|v| v as f32) })
}

/// Label under the pointer, for dragging it.
pub fn label_box(p: [f64; 2], a: Anchor, t: &str, font: f64) -> [f64; 4] {
    let w = text_width(t, font);
    let x = match a {
        Anchor::Left => p[0],
        Anchor::Middle => p[0] - w / 2.0,
        Anchor::Right => p[0] - w,
    };
    let lines = t.split('\n').count() as f64;
    [x, p[1] - font * 0.65, x + w, p[1] - font * 0.65 + font * 1.3 * lines]
}

/// Size of a text: texts are as large as labels unless their point size was changed.
pub fn font_of(s: &Settings, n: &Node) -> f64 {
    if n.kind == Kind::Text { s.font as f64 * (n.style.size as f64 / 4.0).clamp(0.4, 6.0) } else { s.font as f64 }
}

pub fn draw_label(out: &mut DrawList, pr: &impl Proj, sc: &Scene, n: &Node, v: &Value, st: &Strokes) {
    let Some(Tag { at: p, anchor: a, text: t, .. }) = label(pr, sc.doc, sc.set, n, v, st) else { return };
    let size = font_of(sc.set, n);
    if let Some((c, k)) = sc.glow(n.id).filter(|_| matches!(v, Value::Text { .. } | Value::Num(_) | Value::Area(_))) {
        let b = label_box(p, a, &t, size);
        out.begin();
        out.poly(&[[b[0] - 4.0, b[1] - 2.0], [b[2] + 4.0, b[1] - 2.0], [b[2] + 4.0, b[3] + 2.0], [b[0] - 4.0, b[3] + 2.0]], true);
        out.fill(c, k * 0.5);
    }
    let color = match n.kind {
        Kind::Text | Kind::Num | Kind::Point if n.style.color == default_style(n.op, n.kind).color => sc.theme.ink,
        _ => sc.theme.color(n.style.color),
    };
    out.text(p, size as f32, color, 1.0, a, true, &t);
}

/// Short strokes across the middle of a segment that mark equal lengths.
pub fn ticks(a: [f64; 2], b: [f64; 2], n: u8) -> Vec<[[f64; 2]; 2]> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = hypot(dx, dy);
    if l < 14.0 {
        return vec![];
    }
    let (ux, uy) = (dx / l, dy / l);
    let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    (0..n)
        .map(|i| {
            let o = (i as f64 - (n as f64 - 1.0) / 2.0) * 5.0;
            let c = [m[0] + ux * o, m[1] + uy * o];
            [[c[0] - uy * 6.0, c[1] + ux * 6.0], [c[0] + uy * 6.0, c[1] - ux * 6.0]]
        })
        .collect()
}

/// Filled arrow head at `b`. Returns where the shaft should end.
pub fn arrow(a: [f64; 2], b: [f64; 2], width: f64) -> ([[f64; 2]; 3], [f64; 2]) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = hypot(dx, dy).max(1e-9);
    let (ux, uy) = (dx / l, dy / l);
    let s = (8.0 + 2.0 * width).min(l * 0.7);
    let back = [b[0] - ux * s, b[1] - uy * s];
    let w = s * 0.38;
    ([b, [back[0] - uy * w, back[1] + ux * w], [back[0] + uy * w, back[1] - ux * w]], [b[0] - ux * s * 0.8, b[1] - uy * s * 0.8])
}

/// Mark that a moving point leaves behind.
pub fn draw_trace_point(out: &mut DrawList, sc: &Scene, n: &Node, p: [f64; 2]) {
    out.dot(p, n.style.size as f64 * 0.45);
    out.fill(sc.theme.color(n.style.color), 0.55);
}

/// The end of a graph: a circle if the point does not belong to it
pub fn draw_mark(out: &mut DrawList, sc: &Scene, n: &Node, p: [f64; 2], m: &crate::graph::Mark, alpha: f32) {
    let color = sc.theme.color(n.style.color);
    let a = if m.sure { alpha } else { 0.4 * alpha };
    out.dot(p, 2.2 + 0.7 * f64::from(n.style.width));
    if m.open {
        out.fill(sc.theme.paper, 1.0);
        out.stroke(color, a, 1.6, 0);
    } else {
        out.fill(color, a);
    }
}

pub fn draw_point(out: &mut DrawList, sc: &Scene, n: &Node, p: [f64; 2], alpha: f32) {
    let r = n.style.size as f64;
    if let Some((c, k)) = sc.glow(n.id) {
        out.dot(p, r + 5.0);
        out.fill(c, k);
    }
    out.dot(p, r + 0.5);
    out.fill(sc.theme.color(n.style.color), alpha);
    out.stroke(sc.theme.paper, 0.9 * alpha, 1.2, 0);
}

/// 1, 2 or 5 times a power of ten, at least `min`.
pub fn nice_step(min: f64) -> f64 {
    let p = 10f64.powf(min.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|k| k * p).find(|&s| s >= min * (1.0 - 1e-9)).unwrap_or(10.0 * p)
}

pub fn segment_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> (f64, f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
    (hypot(a[0] + dx * t - p[0], a[1] + dy * t - p[1]), t)
}

/// Even-odd test on the screen.
pub fn inside(p: &[[f64; 2]], q: [f64; 2]) -> bool {
    let mut r = false;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0] {
            r = !r;
        }
    }
    r
}

/// Part `[t0, t1]` of a line inside a half space list `k + t·m ≥ 0`.
pub fn clip_half(planes: &[(f64, f64)], range: (f64, f64)) -> Option<(f64, f64)> {
    let (mut a, mut b) = range;
    for &(k, m) in planes {
        if m == 0.0 {
            if k < 0.0 {
                return None;
            }
        } else if m > 0.0 {
            a = a.max(-k / m);
        } else {
            b = b.min(-k / m);
        }
    }
    (a < b && a.is_finite() && b.is_finite()).then_some((a, b))
}

/// Balls that together contain the visible bounded objects.
pub fn extent(doc: &Doc, keep: impl Fn(&Node, &Value) -> bool) -> Vec<(V3, f64)> {
    let mut out: Vec<(V3, f64)> = vec![];
    let ring = |c: &Conic| (0..24).map(|i| c.at(TAU * i as f64 / 24.0)).collect::<Vec<_>>();
    for (n, v) in doc.iter().filter(|(n, v)| doc.is_shown(n) && keep(n, v)) {
        let mut each = |p: &[V3]| out.extend(p.iter().map(|&p| (p, 0.0)));
        match v {
            Value::Point(p) => each(&[*p]),
            Value::Text { at, .. } => each(&[*at]),
            Value::Vector { at, v } => each(&[*at, *at + *v]),
            Value::Line(l) if l.ext == Extent::Segment => each(&[l.p, l.p + l.d]),
            Value::Line(l) if n.op == Op::Expr => each(&[l.p]),
            Value::Conic(c) if c.kind == ConicKind::Ellipse => each(&ring(c)),
            Value::Conic(c) => each(&[c.c, c.at(1.5)]),
            Value::Polygon(p) => each(p),
            Value::Sphere { c, r } => out.push((*c, *r)),
            Value::Area(a) => {
                each(&[v3(a.from, 0.0, 0.0), v3(a.to, 0.0, 0.0), a.at]);
                // Its height, but not that of a peak without end
                let x = |i: u32| a.from + (a.to - a.from) * f64::from(i) / 16.0;
                let of = |f: &Arc<Fun>| (0..=16).map(|i| v3(x(i), f.tape.val(x(i)), 0.0)).collect::<Vec<_>>();
                let mut p = of(&a.f);
                p.extend(a.g.iter().flat_map(of));
                p.extend(a.bars.iter().flat_map(|b| [v3(b[0], b[2], 0.0), v3(b[1], b[3], 0.0)]));
                p.retain(|p| p.y.is_finite());
                p.sort_by(|p, q| p.y.abs().total_cmp(&q.y.abs()));
                let most = p.get(p.len() / 2).map_or(0.0, |p| 100.0 * p.y.abs());
                p.retain(|p| p.y.abs() <= most);
                each(&p);
            }
            Value::Solid(Solid::Poly { verts, .. }) => each(verts),
            Value::Solid(k) => {
                k.rims().iter().for_each(|c| each(&ring(c)));
                each(k.tip().as_slice());
            }
            // A locus may run off to infinity.
            Value::Curve { runs, .. } if n.op != Op::Locus => runs.iter().for_each(|r| each(r)),
            _ => {}
        }
    }
    out
}

/// What controls cover, in pixels: width and height of the lower left corner, and the width
/// of a column on the right.
pub type Cover = [f64; 3];

/// The part of the drawing that stays in the window when its size changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub mid: V3,
    /// Half of the width and the height
    pub half: [f64; 2],
    pub cover: Cover,
}

impl Frame {
    /// The scale, and how far the middle of the frame is to the right of and above the middle
    /// of the window, in pixels.
    pub fn place(&self, w: f64, h: f64) -> (f64, [f64; 2]) {
        let [cw, ch, right] = self.cover;
        let right = if right < 0.25 * w { right } else { 0.0 };
        let k = |w: f64, h: f64| ((w - right) / (2.0 * self.half[0]).max(1e-300)).min(h / (2.0 * self.half[1]).max(1e-300));
        // To the left of the column on the right, but only as far as it is necessary
        let aside = |k: f64, w: f64| -(self.half[0] * k - (w / 2.0 - right)).clamp(0.0, right / 2.0);
        // The drawing goes above the controls or beside them, wherever there is more room.
        let (above, beside) = (k(w, h - ch), k(w - cw, h));
        match (ch > 0.0 && ch < 0.5 * h, cw > 0.0 && cw < 0.5 * w) {
            (true, b) if !b || above >= beside => (above, [aside(above, w), ch / 2.0]),
            (_, true) => (beside, [cw / 2.0 + aside(beside, w - cw), 0.0]),
            _ => (k(w, h), [aside(k(w, h), w), 0.0]),
        }
    }
}

/// Bounding ball of all visible bounded objects, `None` for an empty construction.
pub fn bounds(doc: &Doc, keep: impl Fn(&Node, &Value) -> bool) -> Option<(V3, f64)> {
    around(&extent(doc, keep))
}
/// The middle of some balls, and how far away they reach
pub fn around(balls: &[(V3, f64)]) -> Option<(V3, f64)> {
    let mut lo = v3(f64::MAX, f64::MAX, f64::MAX);
    let mut hi = -lo;
    for &(p, r) in balls {
        lo = v3(lo.x.min(p.x - r), lo.y.min(p.y - r), lo.z.min(p.z - r));
        hi = v3(hi.x.max(p.x + r), hi.y.max(p.y + r), hi.z.max(p.z + r));
    }
    (lo.x <= hi.x).then(|| (lo.lerp(hi, 0.5), lo.dist(hi) / 2.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_hold_every_stroke_near_a_point() {
        let mut x = 7u64;
        let mut rnd = |lo: f64, hi: f64| {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            lo + (hi - lo) * (x >> 40) as f64 / (1u64 << 24) as f64
        };
        let mut found = 0;
        for round in 0..60 {
            let mut st = Strokes::default();
            for i in 0..60 {
                let a = [rnd(-300.0, 900.0), rnd(-300.0, 700.0)];
                // Long, short, level, upright and vanishing strokes
                let b = match i % 6 {
                    0 => [a[0], rnd(-300.0, 700.0)],
                    1 => [rnd(-1e6, 1e6), a[1]],
                    2 => a,
                    3 => [a[0] + rnd(-9.0, 9.0), a[1] + rnd(-9.0, 9.0)],
                    _ => [rnd(-300.0, 900.0), rnd(-300.0, 700.0)],
                };
                st.seg.push([a, b]);
            }
            let (w, h) = if round % 2 == 0 { (613.0, 407.0) } else { (640.0, 400.0) };
            st.sort_into_cells([w, h]);
            for k in 0..400 {
                // Half of the points lie right next to a stroke.
                let [a, b] = st.seg[k % 60];
                let t = rnd(0.0, 1.0);
                let near = [a[0] + (b[0] - a[0]) * t + rnd(-3.0, 3.0), a[1] + (b[1] - a[1]) * t + rnd(-3.0, 3.0)];
                let p = if k % 2 == 0 { near } else { [rnd(0.0, w), rnd(0.0, h)] };
                if p[0] < 0.0 || p[1] < 0.0 || p[0] > w || p[1] > h {
                    continue;
                }
                for (i, [a, b]) in st.seg.iter().enumerate() {
                    let (d, _) = segment_dist(p, *a, *b);
                    if d < NEAR {
                        found += 1;
                        assert!(st.around(p).contains(&(i as u32)), "{p:?} {a:?} {b:?}");
                    }
                }
            }
        }
        assert!(found > 5000, "{found}");
    }

    #[test]
    fn lengths_of_all_sizes() {
        assert_eq!(norm(3.0, 4.0, 12.0), 13.0);
        assert_eq!(hypot(0.0, 0.0), 0.0);
        for k in [1e-300, 1e-200, 1e-140, 1.0, 1e140, 1e200, 1e300] {
            assert!((hypot(3.0 * k, 4.0 * k) / (5.0 * k) - 1.0).abs() < 1e-15, "{k}");
        }
        assert!(norm(f64::INFINITY, 1.0, 0.0).is_infinite() && norm(f64::NAN, 1.0, 0.0).is_nan());
    }
}
