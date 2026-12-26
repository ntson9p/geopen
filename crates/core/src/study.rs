//! What the commands know about functions: zeros, extrema, common points, tangents, asymptotes,
//! areas and sums. Everything rests on proofs from [`calculus`]; what is not proven raises a
//! [`doubt`].

use std::cell::RefCell;
use std::sync::Arc;

use crate::calculus::{Spot, Spots, asymptotes, bound, integral, spots, steps, value};
use crate::formula::{Op as F, Tape};
use crate::function::{Fun, digits, doubt, enough};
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
    /// So many at the start have a number of their own, even if others could be missing.
    pub first: usize,
}

/// More bars than anybody can see
pub const BARS: f64 = 2000.0;
/// Polygons with more sides are sampled curves.
const SIDES: usize = 64;

/// Command, number of decimals, arguments, result
type Answer = (Op, usize, Vec<Value>, Arc<Found>);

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
    let known = LAST.with_borrow(|l| l.iter().find(|e| e.0 == op && e.1 == digits() && e.2 == a).map(|e| e.3.clone()));
    if known.is_some() {
        return known;
    }
    let r = Arc::new(search(op, a)?);
    if crate::calculus::is_brief() {
        return Some(r);
    }
    LAST.with_borrow_mut(|l| {
        if l.len() > 15 {
            l.remove(0);
        }
        l.push((op, digits(), a.to_vec(), r.clone()));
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
    doubt(r.all || i <= r.first as f64);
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

/// Slope and height of a line in the drawing plane that is not vertical
fn slope(l: &Line) -> Option<(F, F)> {
    let flat = l.d.z.abs() <= 1e-12 * l.d.len() && l.p.z.abs() <= 1e-9 * (1.0 + l.p.mag());
    if !flat || l.d.x.abs() <= 1e-12 * l.d.len() {
        return None;
    }
    let m = l.d.y / l.d.x;
    Some((F::meant(m, 0.0), F::meant(l.p.y - m * l.p.x, l.p.y.abs() + (m * l.p.x).abs())))
}

/// The numbers a, b and c of a line or a parabola y = ax² + bx + c
pub fn numbers(v: &Value) -> Option<[f64; 3]> {
    match v {
        Value::Line(l) if l.ext == Extent::Line => slope(l).map(|_| {
            let m = l.d.y / l.d.x;
            [0.0, m, l.p.y - m * l.p.x]
        }),
        Value::Conic(c) if function(v).is_some() => {
            let k = c.u.y.signum() / (4.0 * c.a);
            Some([k, -2.0 * k * c.c.x, k * c.c.x * c.c.x + c.c.y])
        }
        _ => None,
    }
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
            let [a, b, d] = [F::meant(k, 0.0), F::meant(-2.0 * k * x, 0.0), F::meant(k * x * x + y, (k * x * x).abs() + y.abs())];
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
        // Proven, or only as far as the numbers of the machine can tell?
        return Err(if s.all { "flat" } else { "flat?" });
    }
    if s.list.len() > crate::geo::MAX_SLOTS || s.crowd && s.list.is_empty() { Err("many") } else { Ok(s) }
}

fn found(s: Result<Spots, &'static str>, mut f: impl FnMut(&Spot) -> Option<(Value, bool)>) -> Found {
    match s {
        Err(e) => Found { why: Some(e), ..Found::default() },
        Ok(s) => {
            let list: Vec<_> = s.list.iter().filter_map(&mut f).collect();
            Found { all: s.all && list.len() == s.list.len(), list, ..Found::default() }
        }
    }
}

/// Is a place certain, in all digits that are shown?
fn fine(s: &Spot) -> bool {
    s.sure && enough(s.p.i)
}

/// The point of the graph at a place
fn on(t: &Tape, s: &Spot) -> Option<(Value, bool)> {
    match value(t, s) {
        Some((y, ok)) => Some((Value::Point(v3(s.x(), y.best(), 0.0)), fine(s) && ok && enough(y))),
        // It is there, but where?
        None => Some((Value::Undef, false)),
    }
}

fn search(op: Op, a: &[Value]) -> Option<Found> {
    let fun = |i: usize| a.get(i).and_then(function);
    Some(match op {
        Op::Root => {
            let f = fun(0)?;
            found(hunt(&f.tape, 0, range(&a[1..])?), |s| Some((Value::Point(v3(s.x(), 0.0, 0.0)), fine(s))))
        }
        Op::Extremum | Op::Inflection => {
            let f = fun(0)?;
            found(hunt(&f.tape, if op == Op::Extremum { 1 } else { 2 }, range(&a[1..])?), |s| on(&f.tape, s))
        }
        Op::AsymptoteF => {
            let (f, r) = (fun(0)?, range(&a[1..])?);
            let Some(r) = asymptotes(&f.tape, r) else { return Some(Found { why: Some("range"), ..Found::default() }) };
            let line = |p: V3, d: V3| Value::Line(Line { p, d, ext: Extent::Line });
            let up = r.vertical.iter().map(|s| (line(v3(s.x(), 0.0, 0.0), Y), fine(s)));
            let others = r.others.iter().map(|(m, b, sure)| (line(v3(0.0, b.best(), 0.0), v3(1.0, m.best(), 0.0)), *sure && enough(*m) && enough(*b)));
            Found { list: up.chain(others).collect(), all: r.all, ..Found::default() }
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
    let (m, known) = value(&d, s)?;
    Some((Value::Line(Line { p: v3(s.x(), y.best(), 0.0), d: v3(1.0, m.best(), 0.0), ext: Extent::Line }), fine(s) && ok && known && enough(y) && enough(m)))
}

/// The tangent at `x`, also a vertical one like that of ∛x at 0
pub fn tangent(f: &Fun, x: f64) -> Option<Value> {
    let y = f.at(x, 0)?;
    let line = |d: V3| Some(Value::Line(Line { p: v3(x, y, 0.0), d, ext: Extent::Line }));
    if let Some(m) = f.at(x, 1) {
        return line(v3(1.0, m, 0.0));
    }
    let d = f.derivative(1);
    let side = |dir| look(&d, Place::Beside(Point::meant(x), dir));
    let (l, r) = (side(-1), side(1));
    if matches!((l.lim, r.lim), (Lim::Pole(a), Lim::Pole(b)) if a == b) {
        doubt(l.sure && r.sure);
        line(Y)
    } else {
        None
    }
}

/// Is a point on the graph? Fractions tell it exactly, other numbers as far as they can.
fn is_on(f: &Fun, p: V3) -> bool {
    let Some((y, _)) = crate::function::with_doubt(|| f.on(Point::meant(p.x), 0)).0 else { return false };
    let q = Point::meant(p.y);
    let known = Point::meant(p.x).q.known() && q.q.known();
    let near = if known { 16.0 * f64::EPSILON } else { 1e-9 };
    p.z.abs() <= 1e-9 && !y.widened(near * (y.mag() + p.y.abs() + if known { 0.0 } else { 1.0 })).and(q.i).is_empty()
}

/// A function with its pieces: the formula of each, and the same only where it is used
fn pieces(f: &Fun) -> Vec<(Tape, Fun)> {
    let ops = &f.tape.ops;
    let Some(starts) = f.tape.pieces() else { return vec![((*f.tape).clone(), Fun::of((*f.tape).clone()))] };
    let last = ops.len() - 1;
    let part = |i: usize| &ops[starts[i]..starts.get(i + 1).copied().unwrap_or(last)];
    // Condition and value in turns, and perhaps a value for the rest
    let is_value = |i: usize| i % 2 == 1 || i == starts.len() - 1;
    (0..starts.len())
        .filter(|&i| is_value(i))
        .map(|i| {
            let mut only: Vec<F> = (0..starts.len()).flat_map(|j| if j == i || !is_value(j) { part(j).to_vec() } else { vec![F::Con(NONE, Q::NONE)] }).collect();
            only.push(ops[last].clone());
            (Tape::new(part(i).to_vec()), Fun::of(Tape::new(only)))
        })
        .collect()
}

/// All tangents through a point. If it is on the graph, the one that touches there comes first.
fn tangents(f: &Fun, p: V3, r: Option<(f64, f64)>) -> Found {
    if p.z.abs() > 1e-9 {
        return Found { all: true, ..Found::default() };
    }
    let here = is_on(f, p);
    let own = crate::function::with_doubt(|| tangent(f, p.x));
    let own = if let (Some(v), unsure) = own { Some((v, !unsure)) } else { None };
    let (px, py) = (F::meant(p.x, 0.0), F::meant(p.y, 0.0));
    let near = |x: f64| here && (x - p.x).abs() <= 1e-7 * (1.0 + p.x.abs());
    // f(x) + f'(x) (p − x) − q
    let through = |g: &std::sync::Arc<Tape>| {
        Tape::new(vec![F::X, F::Call(g.clone(), 0), F::X, F::Call(g.clone(), 1), px.clone(), F::X, F::Sub, F::Mul, F::Add, py.clone(), F::Sub])
    };
    let mut all = Found { all: true, ..Found::default() };
    let parts = pieces(f);
    for (g, used) in &parts {
        let t = through(&std::sync::Arc::new(g.clone()));
        if let Some((m, b)) = linear(g) {
            // A line is its own tangent, everywhere.
            let off = m.interval().mul(I::at(p.x)).add(b.interval()).sub(I::at(p.y));
            if let F::Con(_, qx) = px
                && let F::Con(_, qy) = py
            {
                let v = m.mul(qx).add(b).sub(qy);
                if (if v.known() { v.is_zero() } else { off.widened(1e-12 * (1.0 + p.y.abs())).has(0.0) })
                    && let Some(x) = defined(used, p.x)
                {
                    let (m, y) = (m.interval().best(), used.tape.val(x));
                    all.list.push((Value::Line(Line { p: v3(x, y, 0.0), d: v3(1.0, m, 0.0), ext: Extent::Line }), v.known()));
                }
            }
            continue;
        }
        let range = r.or_else(|| [bound(&t, 0), bound(&through(&used.tape), 0)].into_iter().flatten().reduce(f64::min).map(|b| (-b, b)));
        let s = match hunt(&t, 0, range) {
            Ok(s) => s,
            Err(why) => {
                all.why = Some(why);
                break;
            }
        };
        all.all &= s.all;
        for s in &s.list {
            if near(s.x()) || used.tape.jet(s.p.i, 1).is_none() {
                continue;
            }
            // At a seam, the whole function decides.
            let (v, unsure) = crate::function::with_doubt(|| touch(f, s));
            match v {
                Some(v) => all.list.push(v),
                None => all.all &= !unsure && s.sure,
            }
        }
    }
    let line = |v: &Value| if let Value::Line(l) = v { *l } else { Line { p: ORIGIN, d: Y, ext: Extent::Line } };
    all.list.sort_by(|a, b| line(&a.0).p.x.total_cmp(&line(&b.0).p.x));
    if let Some(v) = own.filter(|v| here || line(&v.0).d.x == 0.0) {
        // The others are only a bonus. A vertical one goes through every point above it.
        if all.why.is_some() {
            all = Found { all: true, ..Found::default() };
        }
        all.first = usize::from(here);
        let k = if here { 0 } else { all.list.partition_point(|a| line(&a.0).p.x < p.x) };
        all.list.insert(k, v);
    }
    // One line can touch at two places.
    let mut list: Vec<(Value, bool)> = vec![];
    for v in std::mem::take(&mut all.list) {
        let (a, x) = (line(&v.0), 1.0 + p.x.abs());
        let same = |b: &Line| (a.d.x == 0.0) == (b.d.x == 0.0) && a.d.cross(b.d).len() <= 1e-10 * a.d.len() * b.d.len() && b.at(b.param(a.p)).dist(a.p) <= 1e-10 * (x + a.p.mag());
        match list.iter_mut().find(|b| same(&line(&b.0))) {
            Some(b) => b.1 |= v.1,
            None => list.push(v),
        }
    }
    all.list = list;
    all
}
/// Slope and height of a formula that is a line
fn linear(t: &Tape) -> Option<(Q, Q)> {
    let c = crate::calculus::polynomial(t)?;
    let at = |i: usize| c.get(i).copied().unwrap_or(Q::ZERO);
    (c.len() <= 2).then(|| (at(1), at(0)))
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
        Some((Value::Point(v3(s.x(), y.best(), 0.0)), fine(s) && ok && enough(y)))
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
                let x = F::meant(l.p.x, 0.0);
                let F::Con(i, q) = x else { return None };
                if r.is_some_and(|r| i.hi < r.0 || i.lo > r.1) {
                    return Some(Found { all: true, ..Found::default() });
                }
                let here = look(&f.tape, Place::On(Point { i, q }));
                let list = match here.lim {
                    Lim::At(y) if y.is_finite() => vec![(Value::Point(v3(l.p.x, y.best(), 0.0)), here.sure && enough(y))],
                    _ => vec![],
                };
                let all = matches!(here.lim, Lim::At(y) if y.is_finite()) || here.lim == Lim::Undefined && here.sure;
                Found { list: list.into_iter().filter(|v| has(&v.0)).collect(), all, ..Found::default() }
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
    if c.is_circle() {
        // (x − p)² + (f(x) − q)² − r²
        let part = |x: &[F], p: f64| [x, &[F::meant(p, 0.0), F::Sub, F::Pow(2)]].concat();
        return Tape::new([part(&[F::X], c.c.x), part(&f.ops, c.c.y), vec![F::Add, F::meant(c.a * c.a, 0.0), F::Sub]].concat());
    }
    let k = crate::show::equation(c);
    let max = k.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let x2: &[F] = &[F::X, F::Pow(2)];
    let of = |more: &[F]| [&f.ops[..], more].concat();
    let terms = [x2.to_vec(), of(&[F::X, F::Mul]), of(&[F::Pow(2)]), vec![F::X], of(&[]), vec![F::num(-1.0)]];
    let mut ops = vec![];
    for (k, term) in k.iter().map(|k| k / max).zip(terms) {
        // The axes of the conic are rounded, so that a factor 0 can be a little off.
        if k.abs() <= 1e-14 {
            continue;
        }
        let first = ops.is_empty();
        ops.extend(term);
        ops.extend([F::meant(k, 1.0), F::Mul]);
        if !first {
            ops.push(F::Add);
        }
    }
    Tape::new(ops)
}

// ---- Points on graphs ----

/// A place where the function has a value, as close to `x` as a rough search finds one
fn defined(f: &Fun, x: f64) -> Option<f64> {
    let there = |x: &f64| f.tape.val(*x).is_finite();
    let near = [0.0].into_iter().chain((0..60).flat_map(|k| {
        let d = 1e-3 * 1.5f64.powi(k);
        [d, -d]
    }));
    near.map(|d| x + d).find(there).or_else(|| {
        // A short piece somewhere: between two places where something happens
        (0..8).find_map(|k| {
            let w = 10.0 * 8f64.powi(k);
            let t = crate::graph::tears(&f.tape, x - w, x + w, w / 4096.0);
            let at = |s: &crate::graph::Special| s.p.i.mid();
            let mid = t.list.windows(2).map(|s| at(&s[0]) + (at(&s[1]) - at(&s[0])) * 0.5);
            mid.chain(t.list.iter().map(at)).filter(there).min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
        })
    })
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
    if is_on(f, p)
        && let Some(y) = f.at(p.x, 0)
    {
        return Some(v3(p.x, y, 0.0));
    }
    // Surely no farther away than this
    let far = |x: f64| {
        let j = f.tape.jet(I::at(x), 1);
        if j.is_none() || !j.def || !j.c[0].is_finite() { f64::INFINITY } else { hypot(x - p.x, j.c[0].sub(I::at(p.y)).mag()) }
    };
    let wide = (-30..60).flat_map(|k| [1.0, -1.0].map(|s| p.x + s * 2f64.powi(k)));
    let mut r = wide.chain([p.x]).map(far).fold(f64::INFINITY, f64::min);
    if !r.is_finite() {
        let x = defined(f, p.x)?;
        r = hypot(x - p.x, f.tape.val(x) - p.y);
        doubt(r.is_finite());
        if !r.is_finite() {
            return None;
        }
    }
    // Beyond that distance there is nothing nearer.
    for _ in 0..40 {
        let even = (0..=200).map(|i| f64::from(i) / 100.0 - 1.0);
        let steep = (0..60).flat_map(|k| [1.0, -1.0].map(|s| s * 0.6f64.powi(k)));
        let k = even.chain(steep).map(|k| far(p.x + r * k)).filter(|d| d.is_finite()).fold(r, f64::min);
        let done = k > 0.9 * r;
        r = k;
        if done {
            break;
        }
    }
    // Squares of such distances are no numbers any more.
    if r > 1e150 {
        doubt(false);
        return None;
    }
    // Not narrower than what the numbers can tell apart
    let r = r * (1.0 + 1e-9) + 1e-9 * (1.0 + p.x.abs());
    let (px, py) = (F::meant(p.x, 0.0), F::meant(p.y, 0.0));
    let t = Tape::new([&[F::X, px, F::Sub, F::Pow(2)], &f.tape.ops[..], &[py, F::Sub, F::Pow(2), F::Add]].concat());
    let s = spots(&t, 1, p.x - r, p.x + r);
    doubt(s.all);
    let ends = crate::graph::tears(&f.tape, p.x - r, p.x + r, r / 4096.0);
    doubt(ends.crowds.is_empty() && !ends.list.iter().any(|s| s.doubt));
    // How close the graph comes to `p` at an end that does not belong to it
    let open = ends.list.iter().flat_map(|s| s.sides.map(|k| if let Lim::At(y) = k.lim { hypot(s.x() - p.x, y.mid() - p.y) } else { f64::INFINITY })).fold(f64::INFINITY, f64::min);
    // Where the graph surely has no point there is nothing to look at.
    let ends = ends.list.iter().filter(|s| !(s.here.lim == Lim::Undefined && s.here.sure)).map(|s| Spot { p: s.p, sure: s.here.sure });
    let all = s.list.iter().copied().chain(ends).filter_map(|s| {
        if let Some((Value::Point(p), sure)) = on(&f.tape, &s) {
            return Some((p, sure));
        }
        doubt(false);
        None
    });
    // Closer than the best one so far, or that one is all there is.
    let (q, sure) = all.min_by(|a, b| a.0.dist(p).total_cmp(&b.0.dist(p)))?;
    // At an open end the graph comes ever closer, but no point is the closest one.
    if q.dist(p) > r.min(open * (1.0 + 1e-9) + 1e-12) {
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
    doubt(enough(v));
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
    let (from, to, n) = (Point::meant(x), Point::meant(y), k as i128);
    // The places as fractions, if the ends are some: thirds, where the numbers of the machine
    // are beside a jump
    let along = |i: Point| {
        let q = from.q.add(to.q.sub(from.q).mul(i.q).div(Q::int(n)));
        if q.known() { Point::frac(q) } else { Point { i: from.i.add(to.i.sub(from.i).mul(i.i).div(I::at(k))), q } }
    };
    let at = |i: usize| match i as i128 {
        0 => from,
        i if i == n => to,
        i => along(Point::frac(Q::int(i))),
    };
    let ends: Vec<Point> = (0..=k as usize).map(at).collect();
    let x_of = |p: &Point| p.i.mid();
    let w = to.i.sub(from.i).div(I::at(k));
    let height = |p: Point| {
        let (v, sure) = f.on(p, 0)?;
        doubt(sure);
        Some(v)
    };
    let mut total = ZERO;
    let mut bars = vec![];
    match op {
        Op::LowerSum | Op::UpperSum => {
            let (v, sure) = match steps(&f.tape, &ends) {
                Ok(r) => r,
                Err(sure) => {
                    doubt(sure);
                    return None;
                }
            };
            doubt(sure);
            for (e, (min, max)) in ends.windows(2).zip(v) {
                let h = if op == Op::LowerSum { min } else { max };
                total = total.add(h);
                bars.push([x_of(&e[0]), x_of(&e[1]), h.mid(), h.mid()]);
            }
        }
        Op::RectangleSum => {
            let part = if a.len() > 4 { a[4].number()? } else { 0.5 };
            if !(0.0..=1.0).contains(&part) {
                return None;
            }
            let part = Point::meant(part);
            for (i, e) in ends.windows(2).enumerate() {
                let i = Q::int(i as i128);
                let h = height(along(Point { i: part.i.add(i.interval()), q: part.q.add(i) }))?;
                total = total.add(h);
                bars.push([x_of(&e[0]), x_of(&e[1]), h.mid(), h.mid()]);
            }
        }
        _ => {
            let h: Vec<I> = ends.iter().map(|p| height(*p)).collect::<Option<_>>()?;
            for (e, h) in ends.windows(2).zip(h.windows(2)) {
                total = total.add(h[0].add(h[1]).scale(0.5));
                bars.push([x_of(&e[0]), x_of(&e[1]), h[0].mid(), h[1].mid()]);
            }
        }
    }
    let v = number(total.mul(w))?;
    let mid = bars[bars.len() / 2];
    let at = v3(0.5 * (mid[0] + mid[1]), 0.25 * (mid[2] + mid[3]), 0.0);
    Some(Value::Area(Arc::new(Area { v: sign * v, at, from: x, to: y, f, g: None, bars })))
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
                Err(e) => return format!("{} {}", e.key, if src.contains("; ") { "" } else { e.detail.split('\u{1f}').next().unwrap() }).trim().into(),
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

    /// What reviewers found, each case checked by hand
    #[test]
    fn cases_from_reviews() {
        all(&[
            // Zeros so close to a gap, or to each other, that the machine has no numbers between them
            ("Root(ln(x)+1000)", "unproven Root(ln(x)+1000)"),
            ("Root(1/ln(x)+0.001)", "unproven Root(1/ln(x)+0.001)"),
            ("Root(ln(cbrt(x+5))+20)", "unproven Root(ln(cbrt(x+5))+20)"),
            ("Extremum((ln(x)+1000)^2)", "unproven Extremum((ln(x)+1000)^2)"),
            ("Root(x^2-10^-300)", "(0, 0) (0, 0)"),
            ("Root(x+ln(x)+20)", "(0, 0)"),
            // One of them cannot be seen, so the list would not be complete without a range.
            ("InflectionPoint((abs(x)^0.01-0.001)x)", "range InflectionPoint((abs(x)^0.01-0.001)x)"),
            // The number 10⁻⁴⁰⁰ is 0 for the machine: there is no slope to be sure about.
            ("f(x) = If(x<1, x*10^400/10^400, x); f'(0.5)", "-?"),
            ("f(x) = abs(x-10^-400); f'(0)", "-?"),
            // Undefined far out, but not yet where the search starts
            ("Root(sqrt(9-x^2))", "(-3, 0) (3, 0)"),
            ("Extremum(x sqrt(16-x^2))", "(-2.828427, -8) (2.828427, 8)"),
            ("Extremum(sqrt(1-(x-3)^2))", "(3, 1)"),
            ("Root(ln(9-x^2))", "(-2.828427, 0) (2.828427, 0)"),
            ("Root(asin(x-3))", "(3, 0)"),
            ("Root(sqrt(4-x)-sqrt(x-1))", "(2.5, 0)"),
            ("Area(sqrt(9-x^2),-sqrt(9-x^2))", "28.274334"),
            ("f(x) = sqrt(25-x^2); y = 3; Intersect(f, g)", "(-4, 3) (4, 3)"),
            ("f(x) = sqrt(16-x^2); A = (0, 8); Tangent(A, f)", "y=1.732051x+8 y=-1.732051x+8"),
            ("Asymptote(ln(x-3))", "x=3"),
            ("Asymptote(ln(x^2-9))", "x=-3 x=3"),
            ("Asymptote(ln(9-(x-5)^2))", "x=2 x=8"),
            ("Asymptote(1/sqrt(7-x))", "x=7 y=0x+0"),
            ("Asymptote(sqrt(x^2-9))", "y=-1x+0 y=1x+0"),
            ("Integral(acos((1+ln(x))/ln(x)^2), 0, 0.1)", "0.178605"),
            // Lines that the graph approaches faster than any power
            ("Asymptote(1/(1+e^(-x)))", "y=0x+0 y=0x+1"),
            ("Asymptote(1/cosh(x))", "y=0x+0"),
            ("Asymptote(x+e^(1-0.1x))", "y=1x+0"),
            ("Asymptote(tanh(11x))", "y=0x+-1 y=0x+1"),
            ("Asymptote(x+e^(-20x^2))", "y=1x+0"),
            ("Asymptote(x+1/ln(x))", "x=1 y=1x+0"),
            ("Asymptote(x+ln(x))", "x=0"),
            ("Asymptote(x+sin(x))", "none Asymptote(x+sin(x))"),
            ("Asymptote((pi*x^2+x)/x)", "none Asymptote((pi*x^2+x)/x)"),
            // xˣ grows beyond all bounds: there is no line y = 1, as was once said here.
            ("Asymptote(sqrt(x^2+x^x))", "unproven Asymptote(sqrt(x^2+x^x))"),
            ("Asymptote(1/x+1e9)", "x=0 y=0x+1000000000"),
            ("a = 1.234567891; f(x) = x^6/(x-a)-x^5-a x^4-a^2 x^3-a^3 x^2-a^4 x; Asymptote(f)", "x=1.234568 y=0x+2.867972"),
            // Sign and steps are not constant.
            ("f(x) = x sign(x); f'(0)", "-"),
            ("f(x) = 2floor(x); f'(0)", "-"),
            ("f(x) = cos(x) sign(x); f'(0)", "-"),
            // Pieces that fit
            ("f(x) = If(x<1, x^2, 2x-1); f'(1)", "2"),
            ("f(x) = If(x<1, x^2, 2x-1); f''(1)", "-"),
            ("f(x) = x abs(x); f'(0)", "0"),
            ("f(x) = abs(x)^3; f''(0)", "0"),
            // A jump at the end of a bar counts for one side only.
            ("LowerSum(floor(x), 0, 2, 2)", "1"),
            ("UpperSum(ceil(x), 0, 2, 2)", "3"),
            ("UpperSum(If(x<1, x, 0), 0, 2, 2)", "1"),
            ("LowerSum(floor(10x), 0, 1, 10)", "4.5"),
            ("LowerSum(floor(3x), 0, 1, 3)", "1"),
            ("RectangleSum(sign(x-1/3), 0, 1, 3, 0)", "0"),
            ("RectangleSum(If(x<=4/3, -x/3, 3x+1), 1/3, 7/3, 6, 1)", "6.666667"),
            // Calculated numbers are the fractions that they stand for.
            ("f(x) = If(x<=4/3, -x/3, 3x+1); f(4/3)", "-0.444444"),
            ("f(x) = floor(3x-1); f(1/3)", "0"),
            ("f(x) = floor(x); f(0.3/0.1)", "3"),
            ("f(x) = If(x==0.3, 1, 0); f(0.1+0.2)", "1"),
            ("f(x) = 1/(x-1); f(1.0000001)", "10000000"),
            ("a = 1/3; f(x) = floor(3a)+x; f(0)", "1"),
            ("a = 1/3; f(x) = 1/(x-3a); f(1)", "-"),
            ("a = 1/3; f(x) = (3x-1)/(x-a); Root(f)", "none"),
            ("f(x) = 1/x; f(1e-320)", "-?"),
            // 0 divided by something that could be 0
            ("f(x) = (x^2-2)/(x-sqrt(2)); f(sqrt(2))", "-"),
            ("f(x) = sin(x)/(x-pi); f(pi)", "-"),
            ("f(x) = sin(x)/(x-pi); f'(pi)", "-"),
            // No value anywhere
            ("Integral(sqrt(cos(x)-2+sin(3x-4)^2), -5, 5)", "-"),
            ("Integral(x sqrt(cos(x)-2+sin(3x-4)^2), 0, 1)", "-"),
            ("f(x) = floor(x/pi); f'(pi)", "-"),
            ("f(x) = acos(cos(x)); f'(pi)", "-"),
            // The first factor is 0, and so is the slope. But that cannot be seen from numbers.
            ("f(x) = cos(asin(1)) asin(cos(x)) sinh(x-e); f'(pi)", "-?"),
            ("f(x) = (x-x)/(sqrt(3)^2-3); f(3)", "-"),
            // Narrow hills in a wide range, and large numbers with all their digits
            ("Integral(e^(-x^2), -1000, 1000)", "1.772454"),
            ("Integral(e^(-(x-37)^2), -100000, 100000)", "1.772454"),
            ("Integral(x*e^(-x), 0, 100000)", "1"),
            ("Integral(1/x^2, 1, 100000)", "0.99999"),
            ("Integral(sin(x), 0, 1000)", "0.437621"),
            ("Integral(abs(sin(x)), 0, 100)", "63.862319"),
            ("Integral(1/sqrt(x), 0, 1000000)", "2000"),
            // Larger than any number of the machine: this did not end.
            ("ClosestPoint((0, 0), exp(7^4)+ceil(x))", "-?"),
            ("Extremum(floor(x), -1.7*10^308, 1.7*10^308)", "many Extremum(floor(x), -1.7*10^308, 1.7*10^308)"),
            // Endlessly many jumps towards a missing point: there is a sum, but nobody can tell which.
            ("UpperSum(sqrt(x*floor(1/x)), -1, 0, 1)", "-?"),
            ("LowerSum(sqrt(round(4/x)*x), -3, 4, 7)", "-?"),
            ("LowerSum(ln(x), 0, 1, 2)", "-"),
            ("f(x)=asin(tanh(exp(x))); f'(pi)", "-?"),
            ("f(x)=acos(cos(x)); f'(pi)", "-"),
            ("f(x)=asin(sin(x)); f'(pi/2)", "-"),
            ("f(x)=abs(tan(x)-1); f'(pi/4)", "-"),
            // Constants of school are exact.
            ("Asymptote(1/(log(10)-exp(x)))", "x=0 y=0x+1 y=0x+0"),
            ("Asymptote(1/(ln(e^2)-2exp(x)))", "x=0 y=0x+0.5 y=0x+0"),
            ("Asymptote(1/(sqrt(2)^2-2exp(x)))", "x=0 y=0x+0.5 y=0x+0"),
            ("Asymptote(1/(tan(pi/4)-exp(x)))", "x=0 y=0x+1 y=0x+0"),
            ("Asymptote(1/(8^(1/3)-2exp(x)))", "x=0 y=0x+0.5 y=0x+0"),
            ("Asymptote(1/(sin(30°)-0.5exp(x)))", "x=0 y=0x+2 y=0x+0"),
            ("Asymptote(1/(cos(2pi/3)+cosh(x)/2))", "x=0 y=0x+0"),
            ("Asymptote(1/(log(2,8)-3exp(x)))", "x=0 y=0x+0.333333 y=0x+0"),
            ("Asymptote(1/(e^(ln(3))-3exp(x)))", "x=0 y=0x+0.333333 y=0x+0"),
            ("LowerSum(1/(log(10)-exp(x)), 0, 2, 2)", "-"),
            ("Integral(tan(pi/2)*x, 0, 1)", "-"),
            ("Integral(ln(e^(-3))*x, 0, 1)", "-1.5"),
            ("Integral(sqrt(-2)^2*x, 0, 1)", "-"),
            ("Integral(asin(sin(2))*x, 0, 1)", "0.570796"),
            ("Integral(sin(asin(2))*x, 0, 1)", "-"),
            ("Integral(e^(ln(-3))*x, 0, 1)", "-"),
            ("Integral((sin(-7pi/6)+cos(300°)+tan(3pi/4)+tan(-pi))*x, 0, 1)", "0"),
            ("Integral(tan(pi/3)*x, 0, 1)", "0.866025"),
            // The root of something that is always 0
            ("f(x) = sqrt((x-x)+min(x,x)-x); f''(1)", "0"),
            ("f(x) = sqrt(min(x,x)-x)+x^2; f''(1)", "-?"),
            ("f(x) = acos(x)*(x-x); f'(1)", "-"),
            ("f(x) = abs(x)*(x-x); f'(0)", "0"),
            // A condition that changes right beside the place, though the numbers there are not equal
            ("f(x) = If(ceil(x)<1.5, x); f'(1)", "-"),
            ("f(x) = If(ceil(x)^4<=7, 1/x); f'(1)", "-"),
            ("f(x) = If(floor(x)>0.5, x, 7); f'(1)", "-"),
            ("f(x) = If(abs(x)<1, x^2); f'(0)", "0"),
            // Logarithms that grow beyond all bounds
            ("Extremum(ln(x)/x)", "(2.718282, 0.367879)"),
            ("InflectionPoint(ln(x)/x)", "(4.481689, 0.334695)"),
            ("Extremum(ln(x)^2)", "(1, 0)"),
            ("InflectionPoint(ln(x)^2)", "(2.718282, 1)"),
            ("Extremum(x^2 ln(x))", "(0.606531, -0.18394)"),
            ("InflectionPoint(x^2 ln(x))", "(0.22313, -0.074681)"),
            ("Extremum(sqrt(x) ln(x))", "(0.135335, -0.735759)"),
            ("Extremum(x/ln(x))", "(2.718282, 2.718282)"),
            ("Extremum(ln(x+2)/(x+2))", "(0.718282, 0.367879)"),
            ("Extremum(sqrt(3-x) ln(3-x))", "(2.864665, -0.735759)"),
            ("Extremum((x+2) ln(x+2)^2)", "(-1.864665, 0.541341) (-1, 0)"),
            ("Extremum(ln(x)/(x-1))", "none Extremum(ln(x)/(x-1))"),
            ("Asymptote(ln(x)/x)", "x=0 y=0x+0"),
            ("Asymptote(x^2 ln(x))", "none Asymptote(x^2 ln(x))"),
            ("LowerSum(x^2 ln(x), 0, 2, 2)", "-0.18394"),
            ("ClosestPoint((0, 0), x ln(x))", "-"),
            ("ClosestPoint((1, 2), sqrt(x) ln(x))", "(1.985266, 0.966223)"),
            ("Asymptote(sin(x) exp(-x))", "y=0x+0"),
            // Surely nothing
            ("LowerSum(1/x, -1, 1, 5)", "-"),
            ("UpperSum(ln(x), 0, 2, 2)", "-"),
            ("LowerSum(sqrt(x), -1, 1, 5)", "-"),
            ("f(x) = asin(x); f'(1)", "-"),
            ("f(x) = acos(x); f'(-1)", "-"),
            ("f(x) = asin(x); Tangent(-1, f)", "-"),
            ("f(x) = x^1.5; f'(0)", "-"),
            ("f(x) = (1-x^2)^1.5; f'(1)", "-"),
            ("f(x) = x^2.5; Tangent(0, f)", "-"),
            ("f(x) = (x^2)^1.5; f'(0)", "0"),
            ("f(x) = abs(x)^1.5; f'(0)", "0"),
            ("f(x) = (x^2)^1.5; Tangent(0, f)", "y=0x+0"),
            ("Extremum((x^2)^1.5)", "(0, 0)"),
            ("Extremum((x^2-x)^1.5)", "none Extremum((x^2-x)^1.5)"),
            // Nothing on one side of an irrational place: the pole on the other side was overlooked.
            ("Asymptote(1/max(cos(x)+x, 0))", "x=-0.739085 y=0x+0"),
            ("Asymptote(1/max(x^2-2, 0))", "x=-1.414214 x=1.414214 y=0x+0"),
            ("Asymptote(1/max(cos(x)+x, 0), -3, 3)", "x=-0.739085 y=0x+0"),
            ("UpperSum(1/max(x-pi/7, 0), 0.4, 1, 3)", "-"),
            // The inverse of the inverse
            ("f(x) = cos(acos(x)); f(0)", "0"),
            ("f(x) = cos(acos(x)); f(1)", "1"),
            ("f(x) = cos(acos(x)); f(1.1)", "-"),
            ("f(x) = sin(asin(2x)); f'(0.2)", "2"),
            ("f(x) = tan(atan(x^2)); f(3)", "9"),
            ("f(x) = exp(ln(x)); f(-1)", "-"),
            ("f(x) = e^(ln(x)); f(3)", "3"),
            ("f(x) = ln(e^(2x)); f(1000)", "2000"),
            ("Integral(x/cos(acos(x)), 0.5, 1)", "0.5"),
            ("Root(sin(asin(x)) - 0.5)", "(0.5, 0)"),
            ("InflectionPoint(2x+1)", "none InflectionPoint(2x+1)"),
            ("InflectionPoint((x^2-1)/(x-1))", "none InflectionPoint((x^2-1)/(x-1))"),
            ("InflectionPoint((x^4-x^3)/(x-1))", "(0, 0)"),
            ("Root((x^2-1)/(x-1))", "(-1, 0)"),
            ("Extremum((x^3-x^2)/(2x-2))", "(0, 0)"),
            ("Extremum((x^3-x^2)/x)", "(0.5, -0.25)"),
            ("Extremum((2x-2)/(x-1))", "none Extremum((2x-2)/(x-1))"),
            ("InflectionPoint((2x-2)/(x-1))", "none InflectionPoint((2x-2)/(x-1))"),
            ("LowerSum((2x-2)/(x-1), 0, 2, 1)", "4"),
            ("UpperSum(1/cos(sinh(exp(x))), 0.1, 0.7, 3)", "-"),
            ("Extremum((x^3-x)/x)", "none Extremum((x^3-x)/x)"),
            ("Extremum((x^4-2x^3+x-2)/(x-2))", "none Extremum((x^4-2x^3+x-2)/(x-2))"),
            ("Extremum((x^5-3x^3)/(x^2))", "(-1, 2) (1, -2)"),
            ("LowerSum((x^3-x)/x, -1, 1, 2)", "-2"),
            ("Extremum(x-x+3)", "none Extremum(x-x+3)"),
            // |x| / x is the sign of x.
            ("LowerSum(abs(x)/x, 1, 2, 2)", "1"),
            ("UpperSum(abs(x-2)/(x-2), 0, 4, 4)", "0"),
            ("Extremum(abs(x)/x)", "none Extremum(abs(x)/x)"),
            ("Asymptote(x/abs(x))", "none Asymptote(x/abs(x))"),
            ("f(x) = (x+1)/abs(x+1); f(-1)", "-"),
            ("f(x) = abs(x)/x; f'(3)", "0"),
            // The range ends where the domain does.
            ("Extremum(sqrt(x)-x, 0, 2)", "(0.25, 0.25)"),
            ("Extremum(x^(1/3)-x, 0, 2)", "(0.19245, 0.3849)"),
            ("Extremum(sqrt(abs(x)), 0, 2)", "(0, 0)"),
            ("Extremum(abs(x), 0, 2)", "(0, 0)"),
            ("LowerSum(sqrt(x)-x, 0, 2, 1)", "-1.171573"),
            ("LowerSum(sqrt(4-x^2)-x, -2, 2, 2)", "0"),
            // The lowest part is flat.
            ("LowerSum(max(-0.1, x+x^2), -1, 0, 1)", "-0.1"),
            ("LowerSum(max(x-x-0.1, cbrt(x)+x^2), -3, 4, 7)", "20.34225"),
            ("LowerSum(max(-1, 2cos(x)), 0, 6, 1)", "-6"),
            ("UpperSum(min(0.1, x-x^2), -1, 2, 3)", "0.1"),
            ("LowerSum(max(-1, 2cos(x)), 0, 6, 6)", "-2.184365"),
            ("UpperSum(min(1, max(x, 0)), -2, 3, 5)", "3"),
            ("LowerSum(If(x<1, max(x, 0.5), 7), 0, 2, 2)", "7.5"),
            ("LowerSum(If(x<1/3, 0, 1), 0, 1, 3)", "0.666667"),
            // |u| where u changes its sign without a zero
            ("Integral(abs(x^2/x), -1, 1)", "1"),
            ("Integral(abs(x^4/(x^2+x)), -0.5, 0.55)", "0.042434"),
            ("Integral(abs((x^2-2)^2/(x^2-2)), 0, 2)", "2.437903"),
            ("Integral(abs(floor(x)+0.5), -1, 1)", "1"),
            ("Integral(sqrt((x^2/x)^2), -1, 1)", "1"),
            ("Area(x^2/x, -1, 1)", "1"),
            ("Area(sign(x), x/2, -1, 1)", "1.5"),
            ("Area(floor(x), -2.5, 2.5)", "6.5"),
            // The graph comes closer at an end that does not belong to it: then there is no closest point.
            ("ClosestPoint((-3, 0.5), 1/If(2x>0.1, cos(x), 0.1x))", "-"),
            ("ClosestPoint((-3, 0.5), 1/If(2x>=0.1, cos(x), 0.1x))", "(0.05, 1.001251)"),
            ("ClosestPoint((-3, 0.5), If(x>=0.05, 1/cos(x), 10/x))", "(0.05, 1.001251)"),
            ("ClosestPoint((0, 0), If(x>1, x))", "-"),
            // Huge values beside the point
            ("ClosestPoint((-3, 0.5), exp(x^8)-x)", "(-0.711517, 1.779409)"),
            ("ClosestPoint((-3, 0.5), exp(x^8)-If(x<=0.1, x))", "(-0.711517, 1.779409)"),
            ("ClosestPoint((30, 0.5), exp(exp(x)))", "(0.429058, 4.645088)"),
            ("ClosestPoint((0, 0), If(abs(x-1000.123)<0.0001, x))", "-"),
            ("ClosestPoint((0, 0), If(abs(x-1000.125)<=0.0625, x))", "(1000.0625, 1000.0625)"),
            // Values that no number of the machine can hold
            ("Extremum(exp(exp(10))/(x^4+x), -2, 2)", "-?"),
            ("Extremum(exp(exp(10))*(x^2-1))", "-?"),
            ("ClosestPoint((0, -1), (x^2-x)/x)", "-"),
            ("ClosestPoint((1, -1), (x^2-x)/x)", "(0.5, -0.5)"),
            // Must not crash
            ("Root(ln(x+x^x))", "range Root(ln(x+x^x))"),
            ("a = 0; f(x) = e^(x*(e^x)^(a*x)); Root(f)", "none"),
            ("Asymptote(atan(x*sinh(x)^(0x)))", "y=0x+1.570796"),
            // Zeros that rounding hides are shown, but not as proven.
            ("Root(x^2-20000pi*x+100000000pi^2)", "(31415.926536, 0)?"),
            ("Extremum(x-(1+1/10^17)*sin(x), -1, 1)", "unproven Extremum(x-(1+1/10^17)*sin(x), -1, 1)"),
            ("Root(floor(x)*sqrt(0.00000001-(x-0.3)^2), -10, 10)", "flat Root(floor(x)*sqrt(0.00000001-(x-0.3)^2), -10, 10)"),
            ("Root((x-7)^1.5-x+7)", "(7, 0) (8, 0)"),
            // Exactly between two parts of the search
            ("Extremum(If(x<=2, x^8), -1, 1)", "(0, 0)"),
            ("Extremum(cosh(x)*x^8, -1, 1)", "(0, 0)"),
            ("InflectionPoint(cosh(x)*x^9, -1, 1)", "(0, 0)"),
            ("Extremum(cosh(x)*x^9, -1, 1)", "none Extremum(cosh(x)*x^9, -1, 1)"),
            ("LowerSum(If(x<=2, x^8), -1, 1, 5)", "0.013439"),
            ("Extremum(x+sin(x), 0, 10)", "none Extremum(x+sin(x), 0, 10)"),
            // A place that is only known roughly
            ("Integral(floor(sin(x))+5, 1, 2)", "5?"),
            ("Area(atan(x), sin(x), -1, 3)", "0.716387"),
            ("Area(x^2, x^2, 0, 1)", "0"),
            ("Area(sin(2x), 2sin(x)cos(x), 0, 3)", "0"),
            // Large powers
            ("f(x) = x^1001; f(-1)", "-1"),
            ("Extremum(x^1002-1)", "(0, -1)"),
            ("Extremum(x-floor(x))", "none Extremum(x-floor(x))"),
            ("Extremum(x+abs(x-3)*2)", "(3, 3)"),
            ("root(3, 8)", "2"),
            ("f(x) = root(4, x); f(16)", "2"),
            ("f(x) = If(sqrt(-1)<2, 1, x); f(5)", "-"),
            ("f(x) = If(sqrt(-1)>2, 1, x); f(5)", "-"),
            // Tangents
            ("f(x) = If(x<1, x^2, 3-x); A = (2, 1); Tangent(A, f)", "y=-1x+3 y=0.535898x+-0.071797"),
            ("f(x) = cbrt(x); A = (0, 1); Tangent(A, f)", "x=0 y=0.148148x+1"),
            ("f(x) = x^4-2x^2; A = (0, -1); Tangent(A, f)", "y=0x+-1 - - -"),
            ("f(x) = x^2; A = (0, -0.0000000001); Tangent(A, f)", "y=-0.00002x+0 y=0.00002x+0"),
            ("f(x) = sin(x)+x; A = (0, 0); Tangent(A, f)", "y=2x+0"),
            // Crossings
            ("f(x) = x^2; x = -y^2; Intersect(f, c, 0, 5)", "(0, 0)"),
            ("f(x) = floor(x); x*y = 2; Intersect(f, c)", "empty"),
            ("f(x) = floor(x); g(x) = 0.5x^2; Intersect(f, g)", "(0, 0) (1.414214, 1) (2, 2)"),
            ("f(x) = e^(1000x); x = 1; Intersect(f, g)", "unproven"),
            // Distances
            ("f(x) = 0.5x+1; A = (-2.6, -0.3); Distance(A, f)", "0"),
            ("f(x) = x^2, 5<=x<=6; A = (0, 0); Distance(A, f)", "25.495098"),
            ("f(x) = 1/x, 0<x<=2; A = (0, 0); Distance(A, f)", "1.414214"),
            ("f(x) = x^2; A = (1, 1.0000001); Distance(A, f)", "0"),
            ("f(x) = x^2, x>0; A = (-1, 0); Distance(A, f)", "-"),
        ]);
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
            ("UpperSum(x^2, 0, 2, 2.5)", "bars 2.5"),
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
