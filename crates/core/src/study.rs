//! What the commands know about functions: zeros, extrema, common points, tangents, asymptotes,
//! areas and sums. Everything rests on proofs from [`calculus`]; what is not proven raises a
//! [`doubt`].

use std::cell::RefCell;
use std::sync::Arc;

use crate::calculus::{Spot, Spots, asymptotes, bound, integral, spots, steps, value};
use crate::formula::{Op as F, Tape};
use crate::function::{Fun, doubt};
use crate::geo::{outline, plane_plane, plane_sphere, section};
use crate::graph::Frame;
use crate::interval::*;
use crate::limits::{Lim, Place, Point, look};
use crate::math::*;
use crate::ops::Op;
use crate::rational::Q;
use crate::value::*;

/// All results of a command that can have several
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub list: Vec<(Value, bool)>,
    /// Are there surely no others?
    pub all: bool,
    /// Why there is no list
    pub why: Option<&'static str>,
}

/// More bars than anybody can see
const BARS: f64 = 2000.0;
/// Polygons with more sides are sampled curves.
const SIDES: usize = 64;

type Answer = (Op, Vec<Value>, Arc<Found>);

thread_local! {
    /// The last answers: every result of a command asks the same question again.
    static LAST: RefCell<Vec<Answer>> = const { RefCell::new(vec![]) };
}

/// Does [`find`] answer this command?
pub fn is_for(op: Op) -> bool {
    matches!(op, Op::Root | Op::Extremum | Op::Inflection | Op::AsymptoteF | Op::TangentF | Op::TangentParF | Op::Meet)
}

/// All results of a command, from left to right, without the number of the result. None if an
/// argument is not a function or not defined.
pub fn find(op: Op, a: &[Value]) -> Option<Arc<Found>> {
    let known = LAST.with_borrow(|l| l.iter().find(|e| e.0 == op && e.1 == a).map(|e| e.2.clone()));
    if known.is_some() {
        return known;
    }
    let r = Arc::new(search(op, a)?);
    LAST.with_borrow_mut(|l| {
        if l.len() > 15 {
            l.remove(0);
        }
        l.push((op, a.to_vec(), r.clone()));
    });
    Some(r)
}

/// Result number `k`
pub fn pick(op: Op, a: &[Value], k: f64) -> Option<Value> {
    let r = find(op, a)?;
    if r.why.is_some() {
        doubt(false);
        return None;
    }
    let i = k.round();
    if !(i >= 1.0 && (k - i).abs() < 1e-9) {
        return None;
    }
    // If one could be missing, nobody knows their numbers.
    doubt(r.all);
    let (v, sure) = r.list.get(i as usize - 1)?;
    doubt(*sure);
    v.is_defined().then(|| v.clone())
}

/// How many results there can be at most, whatever the values of the sliders are, for polynomials
pub fn most(op: Op, a: &[Value]) -> usize {
    let deg = |i: usize| a.get(i).and_then(function).and_then(|f| degree(&f.tape));
    let n = match (op, deg(0), deg(1)) {
        (Op::Root, Some(n), _) => n,
        (Op::Extremum, Some(n), _) => n.saturating_sub(1),
        (Op::Inflection, Some(n), _) => n.saturating_sub(2),
        (Op::Meet, Some(n), Some(m)) => n.max(m),
        (Op::TangentF, _, Some(n)) => n,
        (Op::TangentParF, _, Some(n)) => n.saturating_sub(1),
        _ => 0,
    };
    if n > 12 { 0 } else { n }
}

/// The highest power there can be in a polynomial, seen from how it is written
fn degree(t: &Tape) -> Option<usize> {
    let mut st: Vec<usize> = vec![];
    for op in &t.ops {
        let n = match op {
            F::X => 1,
            F::Con(..) => 0,
            F::Add | F::Sub => st.pop()?.max(st.pop()?),
            F::Mul => st.pop()? + st.pop()?,
            F::Div if *st.last()? == 0 => {
                st.pop();
                st.pop()?
            }
            F::Neg => st.pop()?,
            F::Pow(k) => st.pop()? * *k as usize,
            F::Call(f, d) => degree(f)?.saturating_sub(usize::from(*d)) * st.pop()?,
            _ => return None,
        };
        st.push(n.min(1000));
    }
    st.pop()
}

// ---- Functions from other objects ----

/// A number that was calculated from others: the short decimal or fraction it is meant to be, or
/// all numbers that it can be because of rounding.
fn meant(v: f64, off: f64) -> F {
    if v == v.round() && v.abs() < 1e9 {
        return F::num(v);
    }
    let i = I::at(v).widened(8.0 * f64::EPSILON * (v.abs() + off));
    let s = if i.has(0.0) { 0.0 } else { i.simplest() };
    let q = Q::decimal(s);
    if q.known() && q.d <= 1_000_000_000 && q.n.abs() <= 1_000_000_000_000 {
        return F::frac(q);
    }
    let q = Q::within(i);
    if q.known() && q.d <= 10_000 && q.n.abs() <= 100_000_000 { F::frac(q) } else { F::Con(i, Q::NONE) }
}

/// Slope and height of a line in the drawing plane that is not vertical
fn slope(l: &Line) -> Option<(F, F)> {
    let flat = l.d.z.abs() <= 1e-12 * l.d.len() && l.p.z.abs() <= 1e-9 * (1.0 + l.p.mag());
    if !flat || l.d.x.abs() <= 1e-12 * l.d.len() {
        return None;
    }
    let m = l.d.y / l.d.x;
    Some((meant(m, 0.0), meant(l.p.y - m * l.p.x, l.p.y.abs() + (m * l.p.x).abs())))
}

/// A graph, a line or a parabola as a function
pub fn function(v: &Value) -> Option<Arc<Fun>> {
    let ops = match v {
        Value::Function(f) => return Some(f.clone()),
        Value::Line(l) if l.ext == Extent::Line => {
            let (m, b) = slope(l)?;
            vec![F::X, m, F::Mul, b, F::Add]
        }
        Value::Conic(c) if c.kind == ConicKind::Parabola && c.u.x.abs() <= 1e-12 && c.u.z.abs() <= 1e-12 && c.c.z.abs() <= 1e-9 => {
            // Through the coefficients, because those were typed
            let k = c.u.y.signum() / (4.0 * c.a);
            let (x, y) = (c.c.x, c.c.y);
            let [a, b, d] = [meant(k, 0.0), meant(-2.0 * k * x, 0.0), meant(k * x * x + y, (k * x * x).abs() + y.abs())];
            vec![a, F::X, F::Pow(2), F::Mul, b, F::X, F::Mul, F::Add, d, F::Add]
        }
        _ => return None,
    };
    Some(Arc::new(Fun::of(Tape::new(ops))))
}

// ---- Zeros and what comes from them ----

/// An end of a range. The number π/2 of the machine is a little smaller than the real one.
fn end(v: f64, dir: f64) -> f64 {
    let q = Q::decimal(v);
    if q.known() && q.d <= 1_000_000_000 { v } else { v + dir * 2.0 * f64::EPSILON * v.abs() }
}

/// The range a command was given
fn range(a: &[Value]) -> Option<Option<(f64, f64)>> {
    match a {
        [] => Some(None),
        [a, b] => {
            let (a, b) = (a.number()?, b.number()?);
            Some(Some((end(a.min(b), -1.0), end(a.max(b), 1.0))))
        }
        _ => None,
    }
}

/// Everything in the range, or on the whole axis if there is a bound for that
fn hunt(t: &Tape, d: usize, r: Option<(f64, f64)>) -> Result<Spots, &'static str> {
    let (a, b) = match r {
        Some(r) => r,
        None => match bound(t, d) {
            Some(b) => (-b, b),
            None => {
                let zero = |dir| matches!(look(t, Place::Far(dir)), s if s.flat && s.lim == Lim::At(ZERO));
                return Err(if d == 0 && (zero(-1) || zero(1)) { "flat" } else { "range" });
            }
        },
    };
    let s = spots(t, d, a, b);
    if s.flat {
        return Err("flat");
    }
    if s.list.len() > crate::geo::MAX_SLOTS { Err("many") } else { Ok(s) }
}

fn found(s: Result<Spots, &'static str>, mut f: impl FnMut(&Spot) -> Option<(Value, bool)>) -> Found {
    match s {
        Err(e) => Found { why: Some(e), ..Found::default() },
        Ok(s) => Found { list: s.list.iter().filter_map(&mut f).collect(), all: s.all, why: None },
    }
}

/// The point of the graph at a place
fn on(t: &Tape, s: &Spot) -> Option<(Value, bool)> {
    match value(t, s) {
        Some((y, ok)) => Some((Value::Point(v3(s.x(), y.best(), 0.0)), s.sure && ok)),
        // It is there, but where?
        None => Some((Value::Undef, false)),
    }
}

fn search(op: Op, a: &[Value]) -> Option<Found> {
    let fun = |i: usize| a.get(i).and_then(function);
    Some(match op {
        Op::Root => {
            let f = fun(0)?;
            found(hunt(&f.tape, 0, range(&a[1..])?), |s| Some((Value::Point(v3(s.x(), 0.0, 0.0)), s.sure)))
        }
        Op::Extremum | Op::Inflection => {
            let f = fun(0)?;
            found(hunt(&f.tape, if op == Op::Extremum { 1 } else { 2 }, range(&a[1..])?), |s| on(&f.tape, s))
        }
        Op::AsymptoteF => {
            let (f, r) = (fun(0)?, range(&a[1..])?);
            let Some(r) = asymptotes(&f.tape, r) else { return Some(Found { why: Some("range"), ..Found::default() }) };
            let line = |p: V3, d: V3| Value::Line(Line { p, d, ext: Extent::Line });
            let up = r.vertical.iter().map(|s| (line(v3(s.x(), 0.0, 0.0), Y), s.sure));
            let others = r.others.iter().map(|(m, b, sure)| (line(v3(0.0, b.best(), 0.0), v3(1.0, m.best(), 0.0)), *sure));
            Found { list: up.chain(others).collect(), all: r.all, why: None }
        }
        Op::Meet => {
            let (f, o, r) = match (a.first()?, a.get(1)?) {
                (Value::Function(f), o) | (o, Value::Function(f)) => (f.clone(), o, range(&a[2..])?),
                // A line or parabola that stands for a function
                (v, o) => match function(v) {
                    Some(f) => (f, o, range(&a[2..])?),
                    None => (function(o)?, v, range(&a[2..])?),
                },
            };
            meet(&f, o, r)?
        }
        Op::TangentF => {
            let (Value::Point(p), f, r) = (a.first()?, fun(1)?, range(&a[2..])?) else { return None };
            tangents(&f, *p, r)
        }
        Op::TangentParF => {
            let (l, f, r) = (if let Value::Line(l) = a.first()? { l } else { return None }, fun(1)?, range(&a[2..])?);
            let Some((m, _)) = slope(&Line { p: ORIGIN, ..*l }) else { return Some(Found { all: true, ..Found::default() }) };
            let g = Tape::new(vec![F::X, F::Call(f.tape.clone(), 1), m, F::Sub]);
            found(hunt(&g, 0, r), |s| touch(&f, s))
        }
        _ => return None,
    })
}

/// The tangent at a place of the graph
fn touch(f: &Fun, s: &Spot) -> Option<(Value, bool)> {
    let (y, ok) = value(&f.tape, s)?;
    let d = Tape::new(vec![F::X, F::Call(f.tape.clone(), 1)]);
    let (m, fine) = value(&d, s)?;
    Some((Value::Line(Line { p: v3(s.x(), y.best(), 0.0), d: v3(1.0, m.best(), 0.0), ext: Extent::Line }), s.sure && ok && fine))
}

/// The tangent at `x`, also a vertical one like that of ∛x at 0
pub fn tangent(f: &Fun, x: f64) -> Option<Value> {
    let y = f.at(x, 0)?;
    let line = |d: V3| Some(Value::Line(Line { p: v3(x, y, 0.0), d, ext: Extent::Line }));
    if let Some(m) = f.at(x, 1) {
        return line(v3(1.0, m, 0.0));
    }
    let F::Con(i, q) = F::num(x) else { return None };
    let d = f.derivative(1);
    let side = |dir| look(&d, Place::Beside(Point { i, q }, dir));
    let (l, r) = (side(-1), side(1));
    doubt(l.sure && r.sure);
    if matches!((l.lim, r.lim), (Lim::Pole(a), Lim::Pole(b)) if a == b) { line(Y) } else { None }
}

/// Is a point on the graph, as far as numbers can tell?
fn is_on(f: &Fun, p: V3) -> bool {
    let y = f.tape.val(p.x);
    p.z.abs() <= 1e-9 && y.is_finite() && (y - p.y).abs() <= 1e-9 * (1.0 + y.abs() + p.y.abs())
}

/// All tangents through a point. If it is on the graph, the one that touches there comes first.
fn tangents(f: &Fun, p: V3, r: Option<(f64, f64)>) -> Found {
    if p.z.abs() > 1e-9 {
        return Found { all: true, ..Found::default() };
    }
    let here = is_on(f, p);
    let first = here.then(|| crate::function::with_doubt(|| tangent(f, p.x))).and_then(|(v, doubt)| Some((v?, !doubt)));
    // f(x) + f'(x) (p − x) − q
    let t = Tape::new(vec![
        F::X, F::Call(f.tape.clone(), 0), F::X, F::Call(f.tape.clone(), 1), meant(p.x, 0.0), F::X, F::Sub, F::Mul, F::Add, meant(p.y, 0.0), F::Sub,
    ]);
    let near = |s: &Spot| here && (s.x() - p.x).abs() <= 1e-7 * (1.0 + p.x.abs());
    let mut all = found(hunt(&t, 0, r), |s| if near(s) { None } else { touch(f, s) });
    if let Some(v) = first {
        // The others are only a bonus.
        if all.why.is_some() {
            all = Found { all: true, ..Found::default() };
        }
        all.list.insert(0, v);
    }
    all
}

/// Common points of a graph and something else in the plane, from left to right
fn meet(f: &Arc<Fun>, o: &Value, r: Option<(f64, f64)>) -> Option<Found> {
    let ground = Plane { p: ORIGIN, n: Z };
    let bent;
    let o = match o {
        Value::Plane(p) => {
            bent = Value::Line(plane_plane(p, &ground)?);
            &bent
        }
        Value::Sphere { c, r } => {
            let Some(c) = plane_sphere(&ground, *c, *r) else { return Some(Found { all: true, ..Found::default() }) };
            bent = Value::Conic(c);
            &bent
        }
        Value::Solid(s) => {
            let Some(c) = section(&ground, s) else { return Some(Found { all: true, ..Found::default() }) };
            bent = c;
            &bent
        }
        _ => o,
    };
    let both = |s: &Spot, g: &Tape| {
        let (y, ok) = value(&f.tape, s)?;
        let y = match value(g, s) {
            Some((z, _)) if !y.and(z).is_empty() => y.and(z),
            _ => y,
        };
        Some((Value::Point(v3(s.x(), y.best(), 0.0)), s.sure && ok))
    };
    Some(match o {
        Value::Function(g) => found(hunt(&f.tape.minus(&g.tape), 0, r), |s| both(s, &g.tape)),
        Value::Line(l) => {
            if l.d.z.abs() > 1e-12 * l.d.len() || l.p.z.abs() > 1e-9 * (1.0 + l.p.mag()) {
                return None;
            }
            let has = |v: &Value| if let Value::Point(p) = v { l.has(l.param(*p)) } else { true };
            if let Some((m, b)) = slope(l) {
                let g = Arc::new(Tape::new(vec![F::X, m, F::Mul, b, F::Add]));
                // Only as far as the segment goes, so that nothing else has to be proven
                let (s, e) = l.range();
                let x = |t: f64| if t.is_finite() { l.at(t).x } else { t * l.d.x.signum() };
                let (s, e) = (x(s).min(x(e)), x(s).max(x(e)));
                let r = match r {
                    Some((a, b)) => Some((a.max(end(s, -1.0)), b.min(end(e, 1.0)))),
                    None if s.is_finite() && e.is_finite() => Some((end(s, -1.0), end(e, 1.0))),
                    None => None,
                };
                if r.is_some_and(|r| r.0 > r.1) {
                    return Some(Found { all: true, ..Found::default() });
                }
                found(hunt(&f.tape.minus(&g), 0, r), |s| both(s, &g).filter(|v| has(&v.0)))
            } else {
                let x = meant(l.p.x, 0.0);
                let F::Con(i, q) = x else { return None };
                if r.is_some_and(|r| i.hi < r.0 || i.lo > r.1) {
                    return Some(Found { all: true, ..Found::default() });
                }
                let here = look(&f.tape, Place::On(Point { i, q }));
                let list = match here.lim {
                    Lim::At(y) => vec![(Value::Point(v3(l.p.x, y.best(), 0.0)), here.sure)],
                    _ => vec![],
                };
                Found { list: list.into_iter().filter(|v| has(&v.0)).collect(), all: here.lim != Lim::Unknown, why: None }
            }
        }
        Value::Conic(c) => {
            if c.c.z.abs() > 1e-9 || !parallel(c.n(), Z) {
                return None;
            }
            let has = |v: &Value| if let (Value::Point(p), Some(_)) = (v, c.arc) { c.has(on_arc(c, *p)) } else { true };
            let g = substituted(c, &f.tape);
            // A circle does not reach further than this.
            let r = if c.kind == ConicKind::Ellipse {
                let w = hypot(c.a * c.u.x, c.b * c.v.x) * (1.0 + 1e-12);
                let (a, b) = r.unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
                let (a, b) = (a.max(c.c.x - w - 1e-12), b.min(c.c.x + w + 1e-12));
                if a > b {
                    return Some(Found { all: true, ..Found::default() });
                }
                Some((a, b))
            } else {
                r
            };
            found(hunt(&g, 0, r), |s| on(&f.tape, s).filter(|v| has(&v.0)))
        }
        Value::Polygon(_) | Value::Curve { .. } => {
            let mut all = Found { all: true, ..Found::default() };
            let runs = outline(o)?;
            let sides = runs.iter().flat_map(|(p, closed)| (0..p.len().saturating_sub(usize::from(!closed))).map(move |i| (p[i], p[(i + 1) % p.len()])));
            let sides: Vec<_> = sides.filter(|(a, b)| a != b).collect();
            if sides.len() > SIDES {
                return None;
            }
            for (a, b) in sides {
                let part = meet(f, &Value::Line(Line { p: a, d: b - a, ext: Extent::Segment }), r)?;
                if part.why.is_some() {
                    return Some(part);
                }
                all.all &= part.all;
                for v in part.list {
                    // A corner belongs to two sides.
                    let same = |q: &(Value, bool)| matches!((&q.0, &v.0), (Value::Point(p), Value::Point(q)) if p.dist(*q) <= 1e-9 * (1.0 + p.mag()));
                    if !all.list.iter().any(same) {
                        all.list.push(v);
                    }
                }
            }
            let x = |v: &Value| if let Value::Point(p) = v { p.x } else { 0.0 };
            all.list.sort_by(|a, b| x(&a.0).total_cmp(&x(&b.0)));
            all
        }
        _ => return None,
    })
}

fn on_arc(c: &Conic, p: V3) -> f64 {
    let (x, y) = c.local(p);
    (y / c.b).atan2(x / c.a)
}

/// The equation of a conic with f(x) instead of y
fn substituted(c: &Conic, f: &Tape) -> Tape {
    let mut ops = vec![];
    // x·u + y·v in the axes of the conic
    let along = |u: V3| {
        let mut v: Vec<F> = vec![];
        let mut part = |k: f64, what: &[F], c: f64| {
            if k.abs() <= 1e-15 {
                return;
            }
            let first = v.is_empty();
            v.extend_from_slice(what);
            v.extend([meant(c, 0.0), F::Sub]);
            if k != 1.0 {
                v.extend([meant(k, 0.0), F::Mul]);
            }
            if !first {
                v.push(F::Add);
            }
        };
        part(u.x, &[F::X], c.c.x);
        part(u.y, &f.ops, c.c.y);
        v
    };
    let (x, y) = (along(c.u), along(c.v));
    let (aa, bb) = (meant(c.a * c.a, 0.0), meant(c.b * c.b, 0.0));
    if c.kind == ConicKind::Parabola {
        // y² − 4 a x
        ops.extend(y);
        ops.push(F::Pow(2));
        ops.extend(x);
        ops.extend([meant(4.0 * c.a, 0.0), F::Mul, F::Sub]);
        return Tape::new(ops);
    }
    // x² b² ± y² a² − a² b²; for circles without the factor
    ops.extend(x);
    ops.push(F::Pow(2));
    if !c.is_circle() {
        ops.extend([bb.clone(), F::Mul]);
    }
    ops.extend(y);
    ops.push(F::Pow(2));
    if !c.is_circle() {
        ops.extend([aa.clone(), F::Mul]);
    }
    ops.push(if c.kind == ConicKind::Hyperbola { F::Sub } else { F::Add });
    ops.push(aa);
    if !c.is_circle() {
        ops.extend([bb, F::Mul]);
    }
    ops.push(F::Sub);
    Tape::new(ops)
}

// ---- Points on graphs ----

/// A place where the function has a value, as close to `x` as a rough search finds one
fn defined(f: &Fun, x: f64) -> Option<f64> {
    let near = [0.0].into_iter().chain((0..60).flat_map(|k| {
        let d = 1e-3 * 1.5f64.powi(k);
        [d, -d]
    }));
    near.map(|d| x + d).find(|&x| f.tape.val(x).is_finite())
}

/// The point of the graph in the picture that is nearest to `p`: distance in pixels, x and y
pub fn nearest(f: &Fun, p: V3, v: &Frame) -> Option<(f64, f64, f64)> {
    let plot = f.plot(v);
    let mut best: Option<(f64, f64, f64)> = None;
    let mut test = |x: f64, y: f64| {
        let d = hypot((x - p.x) * v.sx, (y - p.y) * v.sy);
        if best.is_none_or(|b| d < b.0) {
            best = Some((d, x, y));
        }
    };
    for r in &plot.runs {
        for w in r.windows(2) {
            let ((a, c), (b, d)) = (w[0], w[1]);
            let (ux, uy, px, py) = ((b - a) * v.sx, (d - c) * v.sy, (p.x - a) * v.sx, (p.y - c) * v.sy);
            let l = ux * ux + uy * uy;
            let t = if l > 0.0 { ((ux * px + uy * py) / l).clamp(0.0, 1.0) } else { 0.0 };
            test(a + (b - a) * t, c + (d - c) * t);
        }
    }
    plot.marks.iter().filter(|m| !m.open).for_each(|m| test(m.x, m.y));
    for b in &plot.bands {
        test(p.x.clamp(b.x0, b.x1), p.y.clamp(b.y0, b.y1));
    }
    best
}

/// The place of the point of the graph that is nearest to `p` in the picture
pub fn near(f: &Fun, p: V3, v: &Frame) -> Option<f64> {
    if f.tape.val(p.x) == p.y {
        return Some(p.x);
    }
    let x = nearest(f, p, v).map(|b| b.1).or_else(|| defined(f, p.x))?;
    // Right at an open end there is nothing.
    let w = (v.x1 - v.x0) * 1e-6;
    [0.0, w, -w, 100.0 * w, -100.0 * w].into_iter().map(|d| x + d).find(|&x| f.tape.val(x).is_finite())
}

/// The part of an area that can be seen, as polygons: the bars, or what is between the graph and
/// the axis or the other graph
pub fn region(k: &Area, v: &Frame) -> Vec<Vec<(f64, f64)>> {
    if !k.bars.is_empty() {
        return k.bars.iter().map(|b| vec![(b[0], 0.0), (b[0], b[2]), (b[1], b[3]), (b[1], 0.0)]).collect();
    }
    let (from, to) = (k.from.max(v.x0), k.to.min(v.x1));
    if from >= to {
        return vec![];
    }
    let h = v.y1 - v.y0;
    let f = k.f.plot(v);
    let g = k.g.as_ref().map(|g| (g, g.plot(v)));
    // Where the graph is above or below the window, there is no line, but there is an area.
    let far = |f: &Fun, x: f64| f.tape.val(x).clamp(v.y0 - h, v.y1 + h);
    let edge = |f: &Fun, plot: &crate::graph::Plot, a: f64, b: f64| {
        let mut p: Vec<(f64, f64)> = vec![];
        for r in &plot.runs {
            for w in r.windows(2).filter(|w| w[1].0 >= a && w[0].0 <= b) {
                let ((x0, y0), (x1, y1)) = (w[0], w[1]);
                let at = |x: f64| if x1 > x0 { y0 + (y1 - y0) * ((x - x0) / (x1 - x0)).clamp(0.0, 1.0) } else { y0 };
                for q in [if x0 < a { (a, at(a)) } else { (x0, y0) }, if x1 > b { (b, at(b)) } else { (x1, y1) }] {
                    if p.last() != Some(&q) {
                        p.push(q);
                    }
                }
            }
        }
        for (i, x) in [(0, a), (1, b)] {
            let end = if i == 0 { p.first() } else { p.last() };
            if end.is_none_or(|e| (e.0 - x).abs() * v.sx > 0.5) {
                let y = far(f, x);
                if y.is_finite() {
                    p.insert(if i == 0 { 0 } else { p.len() }, (x, y));
                }
            }
        }
        p
    };
    // Waves that are too dense for a line are drawn as columns, which are part of the area.
    let mut dense: Vec<(f64, f64, f64, f64)> = vec![];
    let mut columns = |plot: &crate::graph::Plot, other: &dyn Fn(f64) -> f64| {
        for b in plot.bands.iter().filter(|b| b.x1 > from && b.x0 < to) {
            let (a, c) = (b.x0.max(from), b.x1.min(to));
            let y = other(a + (c - a) / 2.0);
            if y.is_finite() {
                dense.push((a, c, b.y0.min(y), b.y1.max(y)));
            }
        }
    };
    columns(&f, &|x| g.as_ref().map_or(0.0, |g| far(g.0, x)));
    if let Some(g) = &g {
        columns(&g.1, &|x| far(&k.f, x));
    }
    dense.sort_by(|p, q| p.0.total_cmp(&q.0));
    let mut out = vec![];
    let mut part = |a: f64, b: f64| {
        if (b - a) * v.sx < 1e-3 {
            return;
        }
        let mut p = edge(&k.f, &f, a, b);
        let floor = g.as_ref().map_or(vec![(a, 0.0), (b, 0.0)], |g| edge(g.0, &g.1, a, b));
        p.extend(floor.into_iter().rev());
        out.push(p);
    };
    let mut a = from;
    for &(x0, x1, ..) in &dense {
        part(a, x0);
        a = a.max(x1);
    }
    part(a, to);
    out.extend(dense.into_iter().map(|(a, b, lo, hi)| vec![(a, lo), (a, hi), (b, hi), (b, lo)]));
    out
}

/// The frame to look at when nobody says which one
pub fn around(p: V3) -> Frame {
    Frame { x0: p.x - 10.0, x1: p.x + 10.0, y0: p.y - 10.0, y1: p.y + 10.0, sx: 40.0, sy: 40.0 }
}

/// The point of the graph that is nearest to `p`
pub fn closest(f: &Fun, p: V3) -> Option<V3> {
    let far = |x: f64| hypot(x - p.x, f.tape.val(x) - p.y);
    let mut x = defined(f, p.x)?;
    let mut r = far(x);
    // Beyond that distance there is nothing nearer.
    for _ in 0..4 {
        let k = (0..=200).map(|i| p.x + r * (f64::from(i) / 100.0 - 1.0)).filter(|&x| far(x).is_finite()).min_by(|a, b| far(*a).total_cmp(&far(*b)))?;
        if far(k) >= r {
            break;
        }
        (x, r) = (k, far(k));
    }
    if r == 0.0 {
        return Some(v3(x, f.at(x, 0)?, 0.0));
    }
    let r = r * (1.0 + 1e-9);
    let (px, py) = (meant(p.x, 0.0), meant(p.y, 0.0));
    let t = Tape::new([&[F::X, px, F::Sub, F::Pow(2)], &f.tape.ops[..], &[py, F::Sub, F::Pow(2), F::Add]].concat());
    let s = spots(&t, 1, p.x - r, p.x + r);
    doubt(s.all);
    let ends = crate::graph::tears(&f.tape, p.x - r, p.x + r, r / 4096.0);
    doubt(ends.crowds.is_empty() && !ends.list.iter().any(|s| s.doubt));
    let ends = ends.list.iter().map(|s| Spot { p: s.p, sure: s.here.sure });
    let all = s.list.iter().copied().chain(ends).filter_map(|s| on(&f.tape, &s));
    let all = all.filter_map(|(v, sure)| if let Value::Point(p) = v { Some((p, sure)) } else { None });
    // Closer than the best one so far, or that one is all there is.
    let (q, sure) = all.min_by(|a, b| a.0.dist(p).total_cmp(&b.0.dist(p)))?;
    // At an open end the graph comes ever closer, but no point is the closest one.
    if q.dist(p) > r * (1.0 + 1e-9) {
        return None;
    }
    doubt(sure);
    Some(q)
}

// ---- Areas and sums ----

fn number(v: I) -> Option<f64> {
    if !v.is_finite() || v.width() > 1e-3 * (1.0 + v.mag()) {
        doubt(false);
        return None;
    }
    doubt(v.width() <= 1e-9 * (1.0 + v.mag()));
    // Around 0, nothing but rounding is left of a tiny number.
    Some(if v.has(0.0) && v.width() < 1e-9 { 0.0 } else { v.best() })
}

/// The absolute value of a function
fn size(t: Tape) -> Tape {
    Tape::new([&t.ops[..], &[F::Abs]].concat())
}

/// `Integral(f, a, b)`, `Area(f, a, b)`, `Area(f, g, a, b)` and `Area(f, g)`
pub fn area(op: Op, a: &[Value]) -> Option<Value> {
    let f = function(a.first()?)?;
    let g = a.get(1).and_then(function);
    let n = |i: usize| a.get(i).and_then(Value::number);
    let whole = match &g {
        Some(g) => f.tape.minus(&g.tape),
        None => (*f.tape).clone(),
    };
    let k = if g.is_some() { 2 } else { 1 };
    let (x, y) = match a.len() - k {
        2 => (n(k)?, n(k + 1)?),
        0 => {
            // From the first common point to the last one
            let r = find(Op::Meet, &a[..2])?;
            if r.why.is_some() {
                doubt(false);
                return None;
            }
            doubt(r.all && r.list.iter().all(|v| v.1));
            let x = |v: Option<&(Value, bool)>| if let Some((Value::Point(p), _)) = v { Some(p.x) } else { None };
            if r.list.len() < 2 {
                return None;
            }
            (x(r.list.first())?, x(r.list.last())?)
        }
        _ => return None,
    };
    let signed = op == Op::Integral;
    let sign = if signed && x > y { -1.0 } else { 1.0 };
    let (x, y) = (x.min(y), x.max(y));
    let t = if signed { whole } else { size(whole) };
    let v = match integral(&t, x, y, (end(x, -1.0), end(y, 1.0))) {
        Ok(v) => number(v)?,
        Err(sure) => {
            doubt(sure);
            return None;
        }
    };
    let mid = x + (y - x) * 0.5;
    let half = |f: &Fun| f.tape.val(mid);
    let top = half(&f);
    let at = v3(mid, 0.5 * (top + g.as_ref().map_or(0.0, |g| half(g))), 0.0);
    let at = if at.is_finite() { at } else { v3(mid, 0.0, 0.0) };
    Some(Value::Area(Arc::new(Area { v: sign * v, at, from: x, to: y, f, g, bars: vec![] })))
}

/// Sums of rectangles or trapezoids
pub fn sum(op: Op, a: &[Value]) -> Option<Value> {
    let f = function(a.first()?)?;
    let n = |i: usize| a.get(i).and_then(Value::number);
    let (x, y, k) = (n(1)?, n(2)?, n(3)?);
    if !((1.0..=BARS).contains(&k.round()) && (k - k.round()).abs() < 1e-9) {
        return None;
    }
    let sign = if x > y { -1.0 } else { 1.0 };
    let (x, y, k) = (x.min(y), x.max(y), k.round());
    let w = I::at(y).sub(I::at(x)).div(I::at(k));
    let at = |i: f64| if i == k { y } else { x + (y - x) * i / k };
    let exact = |i: f64| I::at(x).add(w.mul(I::at(i)));
    let mut total = ZERO;
    let mut bars = vec![];
    match op {
        Op::LowerSum | Op::UpperSum => {
            let Some((v, sure)) = steps(&f.tape, x, y, (end(x, -1.0), end(y, 1.0)), k as usize) else {
                doubt(false);
                return None;
            };
            doubt(sure);
            for (i, (min, max)) in v.into_iter().enumerate() {
                let h = if op == Op::LowerSum { min } else { max };
                total = total.add(h);
                bars.push([at(i as f64), at(i as f64 + 1.0), h.mid(), h.mid()]);
            }
        }
        Op::RectangleSum => {
            let part = if a.len() > 4 { n(4)? } else { 0.5 };
            if !(0.0..=1.0).contains(&part) {
                return None;
            }
            for i in 0..k as usize {
                let h = height(&f, exact(i as f64 + part), at(i as f64 + part))?;
                total = total.add(h);
                bars.push([at(i as f64), at(i as f64 + 1.0), h.mid(), h.mid()]);
            }
        }
        _ => {
            let h: Vec<I> = (0..=k as usize).map(|i| height(&f, exact(i as f64), at(i as f64))).collect::<Option<_>>()?;
            for (i, h) in h.windows(2).enumerate() {
                total = total.add(h[0].add(h[1]).scale(0.5));
                bars.push([at(i as f64), at(i as f64 + 1.0), h[0].mid(), h[1].mid()]);
            }
        }
    }
    let v = number(total.mul(w))?;
    let mid = bars[bars.len() / 2];
    let at = v3(0.5 * (mid[0] + mid[1]), 0.25 * (mid[2] + mid[3]), 0.0);
    Some(Value::Area(Arc::new(Area { v: sign * v, at, from: x, to: y, f, g: None, bars })))
}

/// The value at a place that is a third of something: at a jump, only the place itself counts.
fn height(f: &Fun, x: I, near: f64) -> Option<I> {
    let j = f.tape.jet(x, 2);
    if j.def && j.cont && j.c[0].is_finite() {
        let m = x.mid();
        let v = if j.smooth > 0 { j.c[0].and(f.tape.range(I::at(m)).add(j.c[1].mul(x.sub(I::at(m))))) } else { j.c[0] };
        return Some(v);
    }
    let q = Q::within(x);
    f.at(if q.known() { q.interval().mid() } else { near }, 0).map(I::at)
}

#[cfg(test)]
mod tests {
    use crate::doc::Doc;
    use crate::value::*;

    /// Runs the lines and shows what the last one made; `?` marks what is not proven.
    fn run(src: &str) -> String {
        let mut d = Doc::new();
        let mut last = vec![];
        for l in src.split("; ") {
            match d.define(l) {
                Ok(ids) => last = ids,
                Err(e) => return format!("{} {}", e.key, if src.contains("; ") { "" } else { &e.detail }).trim().into(),
            }
        }
        let n = |v: f64| {
            let s = format!("{v:.6}");
            let s = s.trim_end_matches('0').trim_end_matches('.');
            if s == "-0" { "0".to_string() } else { s.to_string() }
        };
        let show = |v: &Value| match v {
            Value::Point(p) => format!("({}, {})", n(p.x), n(p.y)),
            Value::Line(l) if l.d.x.abs() < 1e-12 => format!("x={}", n(l.p.x)),
            Value::Line(l) => format!("y={}x+{}", n(l.d.y / l.d.x), n(l.p.y - l.p.x * l.d.y / l.d.x)),
            v => v.number().map_or("-".into(), n),
        };
        last.iter().map(|&i| show(d.value(i)) + if d.in_doubt(i) { "?" } else { "" }).collect::<Vec<_>>().join(" ")
    }
    fn all(list: &[(&str, &str)]) {
        let wrong: String = list.iter().filter_map(|(f, want)| Some(run(f)).filter(|r| r != want).map(|r| format!("{f}: {r}, not {want}\n"))).collect();
        assert!(wrong.is_empty(), "\n{wrong}");
    }

    #[test]
    fn zeros_and_extrema() {
        all(&[
            ("f(x) = x^3 - 3x + 2; Root(f)", "(-2, 0) (1, 0)"),
            ("f(x) = x^3 - 3x + 2; Extremum(f)", "(-1, 4) (1, 0)"),
            ("f(x) = x^3 - 3x + 2; InflectionPoint(f)", "(0, 2)"),
            ("f(x) = x^3 - 3x + 2; Root(f')", "(-1, 0) (1, 0)"),
            ("Root(x^2 - 2)", "(-1.414214, 0) (1.414214, 0)"),
            ("Root(x^2 + 1)", "none Root(x^2 + 1)"),
            ("Root(sin(x))", "range Root(sin(x))"),
            ("Root(sin(x), 0, pi)", "(0, 0) (3.141593, 0)"),
            ("Root(sin(x), 7, -1)", "(0, 0) (3.141593, 0) (6.283185, 0)"),
            ("Extremum(cos(x), -4, 4)", "(-3.141593, -1) (0, 1) (3.141593, -1)"),
            ("Root(abs(x) - x)", "flat Root(abs(x) - x)"),
            ("Root(sin(x), 0, 1000)", "many Root(sin(x), 0, 1000)"),
            ("Root(sin(1/x), 0, 1)", "many Root(sin(1/x), 0, 1)"),
            ("Extremum(sin(1/x), 0, 1)", "many Extremum(sin(1/x), 0, 1)"),
            ("f(x) = sin(1/x); Intersect(f, x, 0, 1)", "many"),
            ("Root(ln(x) - 5)", "(148.413159, 0)"),
            ("Root(x e^x - 1)", "(0.567143, 0)"),
            ("Extremum(x + 1/x)", "(-1, -2) (1, 2)"),
            ("Extremum(abs(x - 2))", "(2, 0)"),
            ("Extremum((x^2 + 3)/(x - 1))", "(-1, -2) (3, 6)"),
            ("InflectionPoint(x^4 - 6x^2)", "(-1, -5) (1, -5)"),
            ("y = x^2 - 4x + 3; Root(c)", "(1, 0) (3, 0)"),
            // The missing ones come back when the slider moves.
            ("a = 5; f(x) = x^2 + a; Root(f)", "- -"),
            ("a = 0; f(x) = x^3 - 3a x + 1; Extremum(f)", "- -"),
            ("Root(x^2 + y^2)", "arguments Root(number)"),
        ]);
    }

    #[test]
    fn crossings_and_tangents() {
        all(&[
            ("f(x) = x^3; g(x) = x; Intersect(f, g)", "(-1, -1) (0, 0) (1, 1)"),
            ("f(x) = x^3; y = 2x - 1; Intersect(f, g)", "(-1.618034, -4.236068) (0.618034, 0.236068) (1, 1)"),
            ("f(x) = x^4; y = 4x - 3; Intersect(f, g)", "(1, 1)"),
            ("f(x) = x^3; x = 2; Intersect(f, g)", "(2, 8)"),
            ("f(x) = 1/x; x^2 + y^2 = 2; Intersect(f, c)", "(-1, -1) (1, 1)"),
            ("f(x) = 1/x; x^2 + y^2 = 4; Intersect(f, c)", "(-1.931852, -0.517638) (-0.517638, -1.931852) (0.517638, 1.931852) (1.931852, 0.517638)"),
            ("f(x) = sin(x); A = (0, 0); B = (3, 0); s = Segment(A, B); Intersect(f, s)", "(0, 0)"),
            ("f(x) = sin(x); y = 0; Intersect(f, g)", "range"),
            ("f(x) = sin(x); y = 0; Intersect(f, g, -4, 4)", "(-3.141593, 0) (0, 0) (3.141593, 0)"),
            ("f(x) = e^x; Intersect(f, x + 1)", "(0, 1)"),
            ("f(x) = x^3/3; A = (0, -1); B = (3, -1); C = (3, 2); D = (0, 2); p = Polygon(A, B, C, D); Intersect(f, p)", "(0, 0) (1.817121, 2)"),
            ("f(x) = sqrt(x); y = x^2; Intersect(f, c)", "(0, 0) (1, 1)"),
            ("f(x) = x^3; Tangent(2, f)", "y=12x+-16"),
            ("f(x) = x^3; A = (1, 1); Tangent(A, f)", "y=3x+-2 y=0.75x+0.25 -"),
            ("f(x) = x^3; A = Point(f); Tangent(A, f)", "y=3x+-2"),
            ("f(x) = x^3 - 3x; A = (2, -6); Tangent(A, f)", "y=-3x+0 y=24x+-54 -"),
            ("f(x) = x^3 - 3x; y = 9x; Tangent(g, f)", "y=9x+16 y=9x+-16"),
            ("f(x) = cbrt(x); Tangent(0, f)", "x=0"),
            ("f(x) = abs(x); Tangent(0, f)", "-"),
            ("f(x) = sin(x); A = Point(f); B = (0, 0); Tangent(B, f)", "y=1x+0"),
            ("Asymptote((2x + 1)/(x - 1))", "x=1 y=0x+2"),
            ("Asymptote((x^2 + 1)/(x - 1))", "x=1 y=1x+1"),
            ("Asymptote(tan(x))", "range Asymptote(tan(x))"),
            ("Asymptote(tan(x), -2, 2)", "x=-1.570796 x=1.570796"),
            ("Asymptote(x^2)", "none Asymptote(x^2)"),
            ("f(x) = 1/x; A = (0, 0); ClosestPoint(f, A)", "(-1, -1)"),
            ("f(x) = x^2; A = (0, 1); Distance(A, f)", "0.866025"),
            ("f(x) = x, 0 <= x < 3; A = (5, 5); ClosestPoint(f, A)", "-"),
            ("f(x) = x, 0 <= x <= 3; A = (5, 5); ClosestPoint(f, A)", "(3, 3)"),
        ]);
    }

    #[test]
    fn areas_and_sums() {
        all(&[
            ("Integral(x^2, 0, 3)", "9"),
            ("Integral(x^2, 3, 0)", "-9"),
            ("Integral(sin(x), 0, pi)", "2"),
            ("Integral(sin(x), 0, 2pi)", "0"),
            ("Area(sin(x), 0, 2pi)", "4"),
            ("Integral(tan(x), 0, pi/2)", "-"),
            ("Integral(1/x, -1, 1)", "-"),
            ("Integral(1/sqrt(x), 0, 4)", "4"),
            ("2 * Integral(x, 0, 1) + 1", "2"),
            ("a = Integral(x, 0, 1); a * 2", "1"),
            ("f(x) = x^2; g(x) = x; Area(f, g)", "0.166667"),
            ("f(x) = x^3; g(x) = x; Area(f, g)", "0.5"),
            ("f(x) = x^2; g(x) = x; Area(f, g, 0, 2)", "1"),
            ("f(x) = x^2; y = x + 2; Area(f, g)", "4.5"),
            ("y = x^2; y = x + 2; Area(c, f)", "4.5"),
            ("f(x) = x^2; g(x) = x^2 + 1; Area(f, g)", "-"),
            ("f(x) = sin(x); g(x) = cos(x); Area(f, g)", "range"),
            ("LowerSum(x^2, 0, 2, 4)", "1.75"),
            ("UpperSum(x^2, 0, 2, 4)", "3.75"),
            ("RectangleSum(x^2, 0, 2, 4, 0)", "1.75"),
            ("RectangleSum(x^2, 0, 2, 4, 1)", "3.75"),
            ("RectangleSum(x^2, 0, 2, 4)", "2.625"),
            ("TrapezoidalSum(x^2, 0, 2, 4)", "2.75"),
            ("UpperSum(tan(x), 0, pi/2, 4)", "-?"),
            ("UpperSum(x^2, 0, 2, 2.5)", "-"),
            ("f(x) = tan(x); f(pi/2)", "-"),
            ("f(x) = sqrt(pi - x); f(pi)", "0"),
            ("f(x) = floor(x/pi); f(3pi)", "3?"),
            ("f(x) = 1/cos(x); f(pi/2)", "-"),
            ("f(x) = cos(x); f(pi/2)", "0"),
            ("f(x) = cos(x); f'(pi/3)", "-0.866025"),
            ("LowerSum(x^2, 2, 0, 4)", "-1.75"),
        ]);
    }
}
