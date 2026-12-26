//! Zeros, extrema, inflection points, asymptotes and integrals with a proof, or marked as unsure.
//!
//! Three ways lead to zeros. Polynomials are split with exact fractions into parts that have only
//! simple zeros. Products, quotients and powers are 0 where one of their parts is. Everything else
//! is searched with intervals: a part of the axis is only left out if the function is surely not 0
//! there, and a zero only counts if the function surely changes its sign and is rising or falling.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::formula::{FREE, Jet, Op, Tape, is_over, work};
use crate::graph::{Special, Tears, tears};
use crate::interval::*;
use crate::limits::{Lim, Place, Point, Side, look, look_in, mass};
use crate::rational::Q;

/// A place that was looked for
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub p: Point,
    /// Proven, or only what the numbers suggest? Then there can also be several here, or none.
    pub sure: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spots {
    /// From left to right
    pub list: Vec<Spot>,
    /// Are there surely no others?
    pub all: bool,
    /// The function is 0 on whole parts of the axis.
    pub flat: bool,
    /// Those parts
    pub flats: Vec<I>,
    /// There are more than could be looked at.
    pub crowd: bool,
}

impl Spot {
    /// The number to work with: the shortest one that cannot be told from the place
    pub fn x(&self) -> f64 {
        if self.p.q.known() { self.p.q.interval().mid() } else { self.p.i.best() }
    }
}

/// How exactly a place has to be known to count as proven
fn close(i: I, size: f64) -> bool {
    i.width() <= 1e-10 * (i.mag() + size.min(1.0))
}

/// All places in the interval where the function (`d` = 0) is 0, has an extremum (1) or an
/// inflection point (2).
pub fn spots(t: &Tape, d: usize, a: f64, b: f64) -> Spots {
    let mut r = Spots { all: true, ..Spots::default() };
    if !(a <= b && a.is_finite() && b.is_finite()) || t.cost > 4000 {
        r.all = false;
        return r;
    }
    if let Some(c) = polynomial(t) {
        let mut c = c;
        for _ in 0..d {
            c = derived(&c);
        }
        if c.is_empty() {
            r.flat = d == 0;
            r.flats.push(I::new(a, b));
            return r;
        }
        if let Some(parts) = squarefree(&c) {
            // Where the derivative keeps its sign is no extremum.
            for (h, _) in parts.iter().filter(|p| d == 0 || p.1 % 2 == 1) {
                let t = horner(h);
                let mut h = Hunt::new(&t, 0, a, b);
                h.search(a, b);
                r.join(h.out);
            }
            r.tidy(t, d);
            return r;
        }
    }
    if d > 0
        && let Some((c, below)) = cancelled(t).filter(|c| !c.0.is_empty())
    {
        // Only the places where there is a value count.
        r = spots(&horner(&c), d, a, b);
        let below = horner(&below);
        r.list.retain_mut(|s| {
            let gone = s.p.q.known() && below.exact(s.p.q).0.is_zero();
            s.sure &= gone || !below.range(s.p.i).has(0.0);
            !gone
        });
        return r;
    }
    if d == 0
        && let Some(parts) = split(t)
    {
        for (part, others) in parts {
            let mut s = spots(&part, 0, a, b);
            let mut close = false;
            s.list.retain_mut(|s| {
                let kept = others.iter().try_fold(*s, |s, (o, zero)| there(t, o, *zero, s));
                // Perhaps the zeros are only beside this place: ((x + 2)² − 10⁻²⁰)/(x + 2)
                close |= kept.is_none() && !s.sure;
                *s = kept.unwrap_or(*s);
                kept.is_some()
            });
            s.all &= !close;
            if s.flat && !others.is_empty() {
                // Is it still 0 there with the other parts?
                let (flats, sure) = both_there(&s.flats, &others);
                (s.flat, s.all) = (!flats.is_empty(), s.all && sure);
                s.flats = flats;
            }
            r.join(s);
        }
        r.tidy(t, d);
        return r;
    }
    if d == 1
        && let Some(s) = peeled(t, a, b)
    {
        return s;
    }
    let mut h = Hunt::new(t, d, a, b);
    h.run();
    r = h.out;
    r.tidy(t, d);
    r
}

/// The parts of the axis where the other formulas have values, too (other than 0, if asked for), as
/// far as a quick look shows. And is that all?
fn both_there(flats: &[I], others: &[(Tape, bool)]) -> (Vec<I>, bool) {
    let (mut out, mut sure, mut left) = (vec![], true, 2000);
    let mut todo: std::collections::VecDeque<I> = flats.iter().copied().collect();
    while let Some(x) = todo.pop_front() {
        let j: Vec<(Jet, bool)> = others.iter().map(|(o, nonzero)| (o.jet(x, 1), *nonzero)).collect();
        if j.iter().any(|(j, nonzero)| j.is_none() || *nonzero && j.def && j.c[0] == ZERO) {
            continue;
        }
        if j.iter().all(|(j, nonzero)| j.def && !(*nonzero && j.c[0].has(0.0))) {
            out.push(x);
            // One is enough to know it. The rest can be coarser.
            left = left.min(200);
            continue;
        }
        let m = x.mid();
        if left == 0 || m <= x.lo || m >= x.hi {
            sure &= !out.is_empty();
            continue;
        }
        left -= 1;
        todo.push_back(I::new(x.lo, m));
        todo.push_back(I::new(m, x.hi));
    }
    (out, sure)
}

/// arcsin u, √u, e^u, −u and u + 3 are highest or lowest where u is, |u| and u² also where u is 0.
fn peeled(t: &Tape, a: f64, b: f64) -> Option<Spots> {
    let (last, rest) = t.ops.split_last()?;
    let con = |r: &[Op]| matches!(r, [Op::Con(v, _)] if !v.is_empty() && !v.has(0.0));
    let (u, even) = match last {
        Op::Neg | Op::Exp | Op::Ln | Op::Log10 | Op::Sinh | Op::Tanh | Op::Asin | Op::Acos | Op::Atan | Op::Root(_) => (rest, false),
        Op::Real(e, _) if !e.has(0.0) => (rest, false),
        Op::Pow(n) if *n > 0 => (rest, n % 2 == 0),
        Op::Abs | Op::Cosh => (rest, true),
        Op::Add | Op::Sub | Op::Mul | Op::Div => {
            let (p, q) = rest.split_at(t.operand()?);
            let shift = matches!(last, Op::Add | Op::Sub);
            match (p, q) {
                (p, [Op::Con(v, _)]) if shift && !v.is_empty() || con(q) => (p, false),
                ([Op::Con(v, _)], q) if shift && !v.is_empty() || con(p) => (q, false),
                _ => return None,
            }
        }
        Op::Call(f, 0) if rest == [Op::X] => (&f.ops[..], false),
        _ => return None,
    };
    let u = Tape::new(u.to_vec());
    let mut s = spots(&u, 1, a, b);
    if even {
        let zeros = spots(&u, 0, a, b);
        // With jumps, |u| can go on where u does not.
        if u.torn || zeros.flat {
            return None;
        }
        s.join(zeros);
    }
    s.list = s.list.iter().filter_map(|s| smooth_at(t, s.p).map(|sure| Spot { sure: s.sure && sure, ..*s })).collect();
    s.tidy(t, 1);
    Some(s)
}
/// Has the function values on both sides of a place, without a jump? Perhaps (`false`), or no (`None`)
fn smooth_at(t: &Tape, p: Point) -> Option<bool> {
    let near = |k: f64| t.jet(p.i.widened(k * (1.0 + p.i.mag())), 1);
    if [1e-3, 1e-6, 1e-9, 1e-12].into_iter().map(near).any(|j| j.def && j.cont) {
        return Some(true);
    }
    let s = [Place::Beside(p, -1), Place::On(p), Place::Beside(p, 1)].map(|at| look(t, at));
    let there = |s: &Side| matches!(s.lim, Lim::At(_));
    let one = |a: &Side, b: &Side| matches!((a.lim, b.lim), (Lim::At(a), Lim::At(b)) if !a.and(b).is_empty());
    match s.iter().all(|s| s.sure) {
        true => (s.iter().all(there) && one(&s[0], &s[1]) && one(&s[1], &s[2])).then_some(true),
        false => (!s.iter().any(|s| s.sure && !there(s))).then_some(false),
    }
}

/// How far from 0 zeros, extrema or inflection points can be, if there is a bound for that at all
pub fn bound(t: &Tape, d: usize) -> Option<f64> {
    if let Some(mut c) = polynomial(t).or_else(|| Some(cancelled(t)?.0)) {
        for _ in 0..d {
            c = derived(&c);
        }
        if d > 0 && c.is_empty() {
            // The same everywhere, or a line: there is nothing to look for.
            return Some(1.0);
        }
        let (last, rest) = c.split_last()?;
        // Cauchy
        let top = rest.iter().map(|q| q.div(*last).interval().mag()).fold(0.0, f64::max);
        return (top.is_finite()).then_some((1.0 + top).next_up());
    }
    let g = Tape::new(vec![Op::X, Op::Call(std::sync::Arc::new(t.clone()), d as u8)]);
    let g = if d == 0 { t } else { &g };
    let mut r = 1.0f64;
    for dir in [-1, 1] {
        // ln x − 5 needs a look from further away than x − 5. But if nothing is known from here, or if that
        // takes long, one look from the furthest place is enough.
        let mut k = 0;
        let looks = std::iter::from_fn(|| {
            let start = work();
            let s = (k < 12).then(|| look_in(g, Place::Far(dir), 0.5 * 0.0625f64.powi(k), f64::INFINITY))?;
            k = if s.sure && work() - start < 10_000_000 || k == 11 { k + 1 } else { 11 };
            Some(s)
        });
        let s = looks.into_iter().find(|s| {
            let quiet = s.sign != 0 || s.lim == Lim::Undefined || d > 0 && s.flat && matches!(s.lim, Lim::At(v) if v == ZERO);
            // Jumps do not matter: only where the graph is in one piece, there can be an extremum.
            s.sure && quiet && s.reach.is_finite() && s.reach > 0.0
        })?;
        r = r.max(s.reach);
    }
    Some(r)
}

impl Spots {
    fn join(&mut self, o: Spots) {
        self.list.extend(o.list);
        self.all &= o.all;
        self.flat |= o.flat;
        self.flats.extend(o.flats);
        self.crowd |= o.crowd;
    }
    /// Sorted, each place once, and as fractions where they are some
    fn tidy(&mut self, t: &Tape, d: usize) {
        let mut g = Some(t.clone());
        for _ in 0..d {
            g = g.and_then(|g| g.derived());
        }
        for s in self.list.iter_mut().filter(|s| !s.p.q.known()) {
            let q = Q::within(s.p.i);
            if q.known() && g.as_ref().is_some_and(|g| g.exact(q).0.is_zero()) {
                *s = Spot { p: Point::frac(q), sure: true };
            }
        }
        self.list.sort_by(|p, q| p.p.i.mid().total_cmp(&q.p.i.mid()));
        let mut list: Vec<Spot> = vec![];
        for s in std::mem::take(&mut self.list) {
            match list.last_mut() {
                Some(p) if p.p.i.hi >= s.p.i.lo && !(p.p.q.known() && s.p.q.known() && p.p.q != s.p.q) => {
                    if (s.sure, s.p.q.known()) > (p.sure, p.p.q.known()) {
                        *p = s;
                    }
                }
                _ => list.push(s),
            }
        }
        self.list = list;
    }
}

// ---- Polynomials ----

/// The coefficients of a polynomial, from the constant on, if all are fractions
pub fn polynomial(t: &Tape) -> Option<Vec<Q>> {
    fn run(t: &Tape, x: &[Q]) -> Option<Vec<Q>> {
        let mut st: Vec<Vec<Q>> = vec![];
        for op in &t.ops {
            let v = match op {
                Op::X => x.to_vec(),
                Op::Con(_, q) => trim(vec![*q])?,
                Op::Add | Op::Sub | Op::Mul | Op::Div => {
                    let (b, a) = (st.pop()?, st.pop()?);
                    match op {
                        Op::Add => sum(&a, &b, Q::ONE)?,
                        Op::Sub => sum(&a, &b, Q::ONE.neg())?,
                        Op::Mul => times(&a, &b)?,
                        _ if b.len() == 1 => times(&a, &[Q::ONE.div(b[0])])?,
                        _ => return None,
                    }
                }
                Op::Neg => times(&st.pop()?, &[Q::int(-1)])?,
                Op::Pow(n) => {
                    let a = st.pop()?;
                    if a.len().saturating_mul(*n as usize) > 200 {
                        return None;
                    }
                    (0..*n).try_fold(vec![Q::ONE], |r, _| times(&r, &a))?
                }
                Op::Call(f, k) => {
                    let u = st.pop()?;
                    let mut c = run(f, &[Q::ZERO, Q::ONE])?;
                    for _ in 0..*k {
                        c = derived(&c);
                    }
                    c.iter().rev().try_fold(vec![], |r, q| sum(&times(&r, &u)?, &trim(vec![*q])?, Q::ONE))?
                }
                _ => return None,
            };
            if v.len() > 31 {
                return None;
            }
            st.push(v);
        }
        st.pop()
    }
    run(t, &[Q::ZERO, Q::ONE])
}
/// Without zeros at the end. None if a number is not known
fn trim(mut c: Vec<Q>) -> Option<Vec<Q>> {
    while c.last().is_some_and(|q| q.is_zero()) {
        c.pop();
    }
    c.iter().all(|q| q.known()).then_some(c)
}
fn sum(a: &[Q], b: &[Q], k: Q) -> Option<Vec<Q>> {
    let at = |v: &[Q], i: usize| v.get(i).copied().unwrap_or(Q::ZERO);
    trim((0..a.len().max(b.len())).map(|i| at(a, i).add(at(b, i).mul(k))).collect())
}
fn times(a: &[Q], b: &[Q]) -> Option<Vec<Q>> {
    let mut r = vec![Q::ZERO; (a.len() + b.len()).saturating_sub(1)];
    for (i, p) in a.iter().enumerate() {
        for (j, q) in b.iter().enumerate() {
            r[i + j] = r[i + j].add(p.mul(*q));
        }
    }
    trim(r)
}
fn derived(c: &[Q]) -> Vec<Q> {
    c.iter().enumerate().skip(1).map(|(i, q)| q.mul(Q::int(i as i128))).collect()
}
/// Quotient and rest
fn over(a: &[Q], b: &[Q]) -> Option<(Vec<Q>, Vec<Q>)> {
    let (last, n) = (*b.last()?, b.len());
    let mut r = a.to_vec();
    let mut q = vec![Q::ZERO; (a.len() + 1).saturating_sub(n)];
    for i in (0..q.len()).rev() {
        q[i] = r[i + n - 1].div(last);
        for j in 0..n {
            r[i + j] = r[i + j].sub(q[i].mul(b[j]));
        }
        r[i + n - 1] = Q::ZERO.mul(r[i + n - 1]);
    }
    Some((trim(q)?, trim(r)?))
}
fn monic(c: Vec<Q>) -> Option<Vec<Q>> {
    let Some(last) = c.last().copied() else { return Some(c) };
    trim(c.iter().map(|q| q.div(last)).collect())
}
fn common(a: &[Q], b: &[Q]) -> Option<Vec<Q>> {
    let (mut a, mut b) = (monic(a.to_vec())?, monic(b.to_vec())?);
    while !b.is_empty() {
        let r = monic(over(&a, &b)?.1)?;
        (a, b) = (b, r);
    }
    Some(a)
}
/// The parts that have each zero once, and how often they are in the polynomial. None if the
/// fractions become too long
fn squarefree(c: &[Q]) -> Option<Vec<(Vec<Q>, u32)>> {
    // Yun
    let d = derived(c);
    let mut a = common(c, &d)?;
    let (mut b, mut out) = (over(c, &a)?.0, vec![]);
    let mut e = sum(&over(&d, &a)?.0, &derived(&b), Q::int(-1))?;
    for i in 1..=c.len() as u32 {
        if b.len() < 2 {
            break;
        }
        a = common(&b, &e)?;
        if a.len() > 1 {
            out.push((a.clone(), i));
        }
        b = over(&b, &a)?.0;
        e = sum(&over(&e, &a)?.0, &derived(&b), Q::int(-1))?;
    }
    Some(out)
}
/// `c₀ + x (c₁ + x (c₂ + …))`
pub fn horner(c: &[Q]) -> Tape {
    let con = |q: &Q| Op::Con(q.interval(), *q);
    let mut ops: Vec<Op> = c.last().map(con).into_iter().collect();
    for q in c.iter().rev().skip(1) {
        ops.extend([Op::X, Op::Mul]);
        if !q.is_zero() {
            ops.extend([con(q), Op::Add]);
        }
    }
    Tape::new(ops)
}

// ---- Parts of a formula ----

/// Formulas that make the whole one 0 where they are 0, if the others have values there. Those
/// marked with `true` must not be 0 themselves.
type Parts = Vec<(Tape, Vec<(Tape, bool)>)>;

fn split(t: &Tape) -> Option<Parts> {
    let (last, rest) = t.ops.split_last()?;
    let tape = |r: &[Op]| Tape::new(r.to_vec());
    let con = |t: &Tape| matches!(t.ops[..], [Op::Con(v, _)] if !v.is_empty() && !v.has(0.0));
    if let Some(p) = sines(&t.ops) {
        return Some(p);
    }
    Some(match last {
        Op::Exp => vec![],
        Op::Ln | Op::Log10 | Op::Acos => vec![(tape(&[rest, &[Op::at(1.0), Op::Sub]].concat()), vec![])],
        Op::Neg | Op::Abs | Op::Root(_) | Op::Pow(1..) | Op::Sinh | Op::Tanh | Op::Asin | Op::Atan => vec![(tape(rest), vec![])],
        Op::Real(e, _) if e.lo > 0.0 => vec![(tape(rest), vec![])],
        Op::Mul | Op::Div => {
            let k = t.operand()?;
            let (a, b) = (tape(&rest[..k]), tape(&rest[k..]));
            if *last == Op::Div {
                return Some(vec![(a, vec![(b, true)])]);
            }
            [(a.clone(), b.clone()), (b, a)].into_iter().filter(|(p, _)| !con(p)).map(|(p, o)| (p, if con(&o) { vec![] } else { vec![(o, false)] })).collect()
        }
        Op::Call(f, 0) if rest == [Op::X] => vec![((**f).clone(), vec![])],
        // A domain
        Op::If(1, false) => {
            let k = t.operand()?;
            vec![(tape(&rest[k..]), vec![(tape(&[&rest[..k], &[Op::at(1.0), last.clone()]].concat()), false)])]
        }
        _ => return None,
    })
}

/// `2 cos² v + 3 sin v − 3` is a polynomial in sin v. Where that is 0 for sin v = 1, the graph only touches
/// the axis, which no search can prove. But sin v = 1 where sin(v/2 − π/4) changes its sign.
fn sines(ops: &[Op]) -> Option<Parts> {
    let (mut v, mut c) = (None, None);
    for of in [Op::Sin, Op::Cos] {
        v = None;
        // Without the other one
        if let Some([a, b]) = in_sine(ops, &of, &mut v)
            && b.is_empty()
        {
            c = Some((a, of));
            break;
        }
    }
    let ((mut c, of), v) = (c?, v?);
    if c.is_empty() {
        return Some(vec![(Tape::new(vec![Op::frac(Q::ZERO)]), vec![(Tape::new(v), false)])]);
    }
    let mut parts: Parts = vec![];
    let with = |more: &[Op]| Tape::new([&v[..], more].concat());
    for one in [1, -1] {
        let (mut some, by) = (false, [Q::int(-one), Q::ONE]);
        while let Some((q, _)) = over(&c, &by).filter(|(_, rest)| rest.is_empty()) {
            (c, some) = (q, true);
        }
        if some {
            let half = Op::frac(Q::frac(1, 2));
            let quarter = Op::Con(PI_I.scale(0.25), Q::NONE);
            parts.push((
                match (&of, one) {
                    (Op::Sin, 1) => with(&[half, Op::Mul, quarter, Op::Sub, Op::Sin]),
                    (Op::Sin, _) => with(&[half, Op::Mul, quarter, Op::Add, Op::Sin]),
                    (_, 1) => with(&[half, Op::Mul, Op::Sin]),
                    _ => with(&[half, Op::Mul, Op::Cos]),
                },
                vec![],
            ));
        }
    }
    let rest = squarefree(&c)?;
    if parts.is_empty() && rest.iter().all(|p| p.1 == 1) {
        return None;
    }
    parts.extend(rest.iter().map(|(h, _)| (with(&[of.clone(), Op::Call(std::sync::Arc::new(horner(h)), 0)]), vec![])));
    Some(parts)
}
/// A formula as `a(s) + c b(s)`, where `s` is the sine of `v` and `c` its cosine, or the other way round
fn in_sine(ops: &[Op], of: &Op, v: &mut Option<Vec<Op>>) -> Option<[Vec<Q>; 2]> {
    let (last, rest) = ops.split_last()?;
    let two = |v: &mut Option<Vec<Op>>| {
        let (a, b) = rest.split_at(Tape::new(ops.to_vec()).operand()?);
        Some((in_sine(a, of, v)?, in_sine(b, of, v)?))
    };
    let mul = |[a, b]: &[Vec<Q>; 2], [p, q]: &[Vec<Q>; 2]| {
        // c² = 1 − s²
        let square = times(&times(b, q)?, &[Q::ONE, Q::ZERO, Q::int(-1)])?;
        let r = [sum(&times(a, p)?, &square, Q::ONE)?, sum(&times(a, q)?, &times(b, p)?, Q::ONE)?];
        (r[0].len().max(r[1].len()) <= 31).then_some(r)
    };
    match last {
        Op::Con(_, q) => Some([trim(vec![*q])?, vec![]]),
        Op::Sin | Op::Cos => {
            if v.get_or_insert_with(|| rest.to_vec()) != rest {
                return None;
            }
            Some(if last == of { [vec![Q::ZERO, Q::ONE], vec![]] } else { [vec![], vec![Q::ONE]] })
        }
        Op::Neg => {
            let [a, b] = in_sine(rest, of, v)?;
            Some([times(&a, &[Q::int(-1)])?, times(&b, &[Q::int(-1)])?])
        }
        Op::Pow(n) if *n <= 30 => {
            let u = in_sine(rest, of, v)?;
            (0..*n).try_fold([vec![Q::ONE], vec![]], |r, _| mul(&r, &u))
        }
        // The line y = 0 x + 1
        Op::Mul if matches!(rest, [Op::X, Op::Con(_, q)] | [Op::Con(_, q), Op::X] if q.is_zero()) => Some([vec![], vec![]]),
        Op::Mul => two(v).and_then(|(a, b)| mul(&a, &b)),
        Op::Add | Op::Sub => {
            let ([a, b], [p, q]) = two(v)?;
            let k = if *last == Op::Add { Q::ONE } else { Q::int(-1) };
            Some([sum(&a, &p, k)?, sum(&b, &q, k)?])
        }
        Op::Div => {
            let ([a, b], [p, q]) = two(v)?;
            let k = if q.is_empty() && p.len() == 1 { Q::ONE.div(p[0]) } else { return None };
            Some([times(&a, &[k])?, times(&b, &[k])?])
        }
        Op::Call(f, 0) if rest == [Op::X] => in_sine(&f.ops, of, v),
        _ => None,
    }
}

/// Has `o` a value at a place (one other than 0, if asked for)? Then the place stays.
fn there(t: &Tape, o: &Tape, nonzero: bool, s: Spot) -> Option<Spot> {
    if s.p.q.known() {
        let v = o.exact(s.p.q).0;
        if v.known() {
            return (!nonzero || !v.is_zero()).then_some(s);
        }
    }
    let j = o.jet(s.p.i, 1);
    if j.is_none() {
        return None;
    }
    if j.def && !(nonzero && j.c[0].has(0.0)) {
        return Some(s);
    }
    let unsure = Some(Spot { sure: false, ..s });
    let here = look(o, Place::On(s.p));
    match here.lim {
        Lim::At(v) if here.sure && !(nonzero && v.has(0.0)) => return Some(s),
        Lim::At(v) if here.sure && v == ZERO => return None,
        Lim::Undefined if here.sure => return None,
        _ => {}
    }
    // If the function goes somewhere else there, it cannot be 0 with a denominator that is not.
    let away = |s: Side| match s.lim {
        Lim::At(v) => !v.has(0.0) && s.sure,
        Lim::Pole(_) => true,
        _ => false,
    };
    if nonzero && [-1, 1].into_iter().any(|dir| away(look(t, Place::Beside(s.p, dir)))) {
        return None;
    }
    unsure
}

// ---- Search with intervals ----

struct Hunt<'a> {
    t: &'a Tape,
    d: usize,
    a: f64,
    b: f64,
    /// How many coefficients are used
    n: usize,
    /// The work that was done before
    start: u64,
    rest: Vec<I>,
    /// Places where a quotient can be 0/0
    holes: Vec<Point>,
    out: Spots,
}

/// How much work (see [`work`]) the search in all pieces of a graph may be. Each piece gets half of what is left.
const PIECES: u64 = 80_000_000;
/// The same for a look at all places where a graph can be torn
const TORN: u64 = 40_000_000;
/// For an integral with up to 13, 8 and 3 digits
const DIGITS: [u64; 3] = [80_000_000, 20_000_000, 40_000_000];
thread_local! {
    static SHARE: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
}
pub fn is_brief() -> bool {
    SHARE.get() > 1
}
/// Searches and integrals in `f` give up early. This is for a suggestion, which can also be left out.
pub fn brief<T>(f: impl FnOnce() -> T) -> T {
    shared(8, f)
}
/// The same with only a part of the work, for one of several
pub fn shared<T>(parts: u64, f: impl FnOnce() -> T) -> T {
    let before = SHARE.replace(SHARE.get() * parts);
    let r = f();
    SHARE.set(before);
    r
}
/// Nobody reads longer lists.
const MANY: usize = 100;

impl<'a> Hunt<'a> {
    fn new(t: &'a Tape, d: usize, a: f64, b: f64) -> Hunt<'a> {
        Hunt { t, d, a, b, n: d + 5, start: work(), rest: vec![], holes: vec![], out: Spots { all: true, ..Spots::default() } }
    }
    fn jet(&mut self, x: I) -> Jet {
        self.t.jet(x, self.n)
    }
    fn size(&self) -> f64 {
        (self.b - self.a).min(1.0)
    }
    /// Is it too much work, or are there too many places? Then some are missing in the list.
    fn stops(&mut self, enough: u64) -> bool {
        let many = self.out.list.len() > MANY;
        self.out.crowd |= many;
        let over = work() > enough || is_over();
        self.out.all &= !many && !over;
        many || over
    }

    /// The `k`-th derivative and the one after it in an interval, much narrower than from the
    /// interval alone: the Taylor polynomial at the middle, and the largest rest
    fn tight(&self, at: &Jet, j: &Jet, k: usize, h: I) -> (I, I) {
        let n = self.n;
        let (g, dg) = (j.der(k), j.der(k + 1));
        if !(j.def && j.cont && usize::from(j.smooth) >= n) {
            return (g, dg);
        }
        let sum = |k: usize| {
            let binom = |i: usize| (i - k + 1..=i).map(|v| v as f64).product::<f64>();
            (k..n).rev().fold(ZERO, |s, i| s.mul(h).add(if i == n - 1 { j.c[i] } else { at.c[i] }.scale(binom(i))))
        };
        (g.and(sum(k)), dg.and(sum(k + 1)))
    }
    fn both(&mut self, x: I, k: usize) -> (Jet, I, I) {
        let (j, m) = (self.jet(x), I::at(x.mid()));
        if j.is_none() {
            return (j, NONE, NONE);
        }
        let at = self.jet(m);
        let (g, dg) = self.tight(&at, &j, k, x.sub(m));
        (j, g, dg)
    }
    /// Sign of the `k`-th derivative at a number, 0 if it cannot be told
    fn sign(&mut self, x: f64, k: usize) -> i32 {
        let v = self.jet(I::at(x));
        if v.is_none() || usize::from(v.smooth) < k { 0 } else { v.der(k).sign() }
    }

    /// Are there surely more places than anybody reads, closer and closer to one of the ends, like for sin(1/x)?
    fn crowded(&mut self, a: f64, b: f64) -> bool {
        [(a, b - a), (b, a - b)].into_iter().any(|(end, d)| {
            let (mut n, mut last, mut dark) = (0, (0, 0.0), 0);
            for i in 1..=12 * MANY as i32 {
                let x = end + d * (f64::from(i) * -0.04).exp2();
                let s = self.sign(x, self.d);
                dark = if s == 0 { dark + 1 } else { 0 };
                if x == end || x <= a || x >= b || dark > 20 || is_over() {
                    break;
                }
                if s * last.0 < 0 {
                    // Not at a pole
                    let j = self.jet(I::new(x.min(last.1), x.max(last.1)));
                    n += usize::from(j.def && j.cont && usize::from(j.smooth) >= self.d && j.der(self.d).is_finite());
                }
                last = (s, x);
                if n > MANY {
                    return true;
                }
            }
            false
        })
    }

    /// The `d`-th derivative with a 0/0 nearby taken out: x/tan x right beside 0
    fn beside(&mut self, x: I) -> I {
        let k = self.holes.partition_point(|p| p.i.hi < x.lo);
        let near = [k.checked_sub(1), Some(k)].into_iter().flatten().filter_map(|k| self.holes.get(k)).map(|p| p.i);
        match near.min_by(|p, q| (p.mid() - x.mid()).abs().total_cmp(&(q.mid() - x.mid()).abs())) {
            Some(p) if (p.mid() - x.mid()).abs() < 64.0 * x.width() => {
                let j = self.t.near(x, p, self.d + 6);
                if usize::from(j.smooth) >= self.d { j.der(self.d) } else { ALL }
            }
            _ => ALL,
        }
    }

    fn run(&mut self) {
        // Is it 0 everywhere, as far as the numbers can tell, like the derivative of asin x + acos x?
        let v: Vec<Jet> = (0..12).map(|i| self.jet(I::at(self.a + (self.b - self.a) * (f64::from(i) + 0.317) / 12.0))).filter(|j| !j.is_none()).collect();
        let zero = |j: &Jet| usize::from(j.smooth) > self.d && j.der(self.d).has(0.0) && j.der(self.d).mag() < 1e-6;
        if v.len() > 2 && v.iter().all(zero) && v.iter().any(|j| j.der(self.d) != ZERO) {
            self.out.flat = self.d == 0;
            self.out.flats.push(I::new(self.a, self.b));
            self.out.all = false;
            return;
        }
        let f = tears(self.t, self.a, self.b, (self.b - self.a) / 4096.0);
        self.out.crowd = !f.crowds.is_empty();
        self.out.all &= !self.out.crowd && !f.list.iter().any(|s| s.doubt);
        self.holes = f.list.iter().map(|s| s.p).collect();
        let g = Tape::new(vec![Op::X, Op::Call(std::sync::Arc::new(self.t.clone()), self.d as u8)]);
        let t = self.t;
        let g = if self.d == 0 { t } else { &g };
        let (mut a, mut b, mut sure) = (self.a, self.b, true);
        if self.d > 0 {
            // Where the domain ends exactly at the end of the range, like that of √x − x from 0 to 2, nothing is torn in the range,
            // but the slope can be infinite there.
            for dir in [1, -1] {
                let p = Point::meant(if dir > 0 { self.a } else { self.b });
                if self.sign(p.i.mid(), self.d) != 0 || f.list.iter().any(|s| !s.p.i.and(p.i).is_empty()) {
                    continue;
                }
                let out = look(t, Place::Beside(p, -dir));
                if !(out.sure && out.lim == Lim::Undefined) {
                    continue;
                }
                let near = f.list.iter().map(|s| (s.p.i.mid() - p.i.mid()).abs()).fold(self.b - self.a, f64::min) * 0.5;
                let size = (0.125 * (1.0 + p.i.mag())).min(near);
                let s = [1.0, 0.1, 0.01].iter().map(|k| look_in(g, Place::Beside(p, dir), size * k, f64::INFINITY)).find(|s| s.sign != 0 && s.sure);
                match s.map(|s| s.reach.min(size)) {
                    Some(r) if dir > 0 => a = (p.i.hi + r).max(a),
                    Some(r) => b = (p.i.lo - r).min(b),
                    None => {}
                }
            }
        }
        // At a hundred poles, one closer than the other, this is a lot of work.
        let start = work();
        for (i, s) in f.list.iter().enumerate() {
            if self.stops(start + TORN / SHARE.get()) {
                return;
            }
            // The function is surely not 0 beside many of these places.
            let gap = |o: Option<&Special>, end: f64| (o.map_or(end, |o| o.p.i.mid()) - s.p.i.mid()).abs() * 0.5;
            // How far, and whether the numbers up to the next one of the machine are among them
            let mut skip = |dir: i32, gap: f64| {
                let size = (0.125 * (1.0 + s.p.i.mag())).min(gap);
                if size <= 0.0 {
                    return (0.0, true);
                }
                let next = if dir < 0 { I::at(s.p.i.hi).sub(I::at(s.p.i.lo.next_down())) } else { I::at(s.p.i.hi.next_up()).sub(I::at(s.p.i.lo)) }.hi;
                // Closer to the place if the next zero is just as far away
                let mut flat = false;
                let near = [1.0, 0.1, 0.01].iter().map(|k| look_in(g, Place::Beside(s.p, dir), size * k, f64::INFINITY));
                let near = near.inspect(|s| flat |= s.sure && s.flat && s.lim == Lim::At(ZERO));
                let Some(s) = { near }.find(|s| s.sign != 0 || s.sure && s.lim == Lim::Undefined) else { return (0.0, flat) };
                // Rounding can hide whether two poles cancel. Then a closer look shows nothing either.
                sure &= s.sure;
                (s.reach.min(size), s.reach >= next)
            };
            let (left, right) = (skip(-1, gap(i.checked_sub(1).map(|i| &f.list[i]), self.a)), skip(1, gap(f.list.get(i + 1), self.b)));
            let end = (s.p.i.lo - left.0).min(s.p.i.lo.next_down());
            if end > a {
                self.search(a, end);
            }
            self.special(s, g);
            a = (s.p.i.hi + right.0).max(s.p.i.hi.next_up());
            // ln(x) + 1000 is 0 at e⁻¹⁰⁰⁰, between 0 and the first number of the machine.
            for (seen, x) in [(left.1, I::new(s.p.i.lo.next_down(), s.p.i.hi)), (right.1, I::new(s.p.i.lo, s.p.i.hi.next_up()))] {
                let (j, y, _) = if seen { continue } else { self.both(x, self.d) };
                self.out.all &= j.is_none() || y.is_empty() || !y.has(0.0) || self.d == 0 && j.nonzero();
            }
        }
        self.out.all &= sure;
        if a < b || f.list.is_empty() {
            self.search(a, b);
        }
        // Where only the limit at a jump is 0, or at the place itself, rounding shows a zero right beside it.
        let old = self.out.list.len();
        let beside = |x: I| f.list.iter().any(|s| (s.p.i.mid() - x.mid()).abs() <= 1e-9 * (1.0 + x.mag()) && s.p.i != x && s.p.q.known());
        self.out.list.retain(|s| s.sure || self.d > 0 || !beside(s.p.i));
        self.out.all &= self.out.list.len() == old;
    }

    /// A place where the function has a gap, a jump or changes its formula
    fn special(&mut self, s: &Special, g: &Tape) {
        if s.p.i.hi < self.a || s.p.i.lo > self.b {
            return;
        }
        let sure = s.here.sure && s.sides.iter().all(|s| s.sure);
        if self.d == 0 {
            let v = if s.p.q.known() { self.t.exact(s.p.q).0 } else { Q::NONE };
            if v.known() {
                if v.is_zero() {
                    self.out.list.push(Spot { p: s.p, sure: true });
                }
                return;
            }
            if let Lim::At(v) = s.here.lim
                && v.has(0.0)
                && v.mag() < 1e-6
            {
                self.out.list.push(Spot { p: s.p, sure: s.here.sure && v == ZERO });
            }
            return;
        }
        if !s.joined() {
            return;
        }
        let side = [-1, 1].map(|dir| look(g, Place::Beside(s.p, dir)));
        let known = side.iter().all(|s| s.sign != 0 || s.flat);
        if side[0].sign * side[1].sign < 0
            && let Some(same) = self.straight(s.p)
        {
            self.out.list.push(Spot { p: s.p, sure: sure && known && same && side.iter().all(|s| s.sure) });
        }
        self.out.all &= known;
    }
    /// Has the graph the same direction on both sides, and is that proven? A corner is no inflection point.
    /// If neither is known, others can be missing in the list.
    fn straight(&mut self, p: Point) -> Option<bool> {
        if self.d < 2 {
            return Some(true);
        }
        let g = Tape::new(vec![Op::X, Op::Call(std::sync::Arc::new(self.t.clone()), 1)]);
        let s = [-1, 1].map(|dir| look(&g, Place::Beside(p, dir)));
        let sure = s[0].sure && s[1].sure;
        let same = match (s[0].lim, s[1].lim) {
            (Lim::At(a), Lim::At(b)) => !a.widened(1e-12 * a.mag()).and(b).is_empty(),
            (Lim::Pole(a), Lim::Pole(b)) => a == b,
            _ => false,
        };
        self.out.all &= same || sure;
        same.then_some(sure)
    }

    /// Looks for places between `a` and `b`, where the function has no gaps.
    fn search(&mut self, a: f64, b: f64) {
        let d = self.d;
        let tiny = |x: f64| 4.0 * f64::EPSILON * x.abs() + (b - a) * 1e-16;
        // Not round numbers, so that places do not sit on the seams
        let n = (16.0 * (b - a) / (self.b - self.a)).ceil().clamp(1.0, 16.0) as usize;
        let at = |i: usize| if i == 0 { a } else if i == n { b } else { a + (b - a) * (i as f64 + 0.137) / n as f64 };
        let mut todo: Vec<(f64, f64)> = (0..n).rev().map(|i| (at(i), at(i + 1))).collect();
        self.rest.clear();
        let enough = work() + (self.start + PIECES / SHARE.get()).saturating_sub(work()) / 2;
        while let Some((l, r)) = todo.pop() {
            if self.stops(enough) {
                break;
            }
            let x = I::new(l, r);
            let (j, g, dg) = self.both(x, d);
            // A corner at the end of the interval belongs to it.
            let corner = d > 0 && !(j.def && j.cont && usize::from(j.smooth) >= d);
            if g.is_empty() || !g.has(0.0) && !corner || d == 0 && j.nonzero() {
                continue;
            }
            if g == ZERO && j.def && l < r {
                self.out.flat |= d == 0;
                self.out.flats.push(x);
                continue;
            }
            if d > 0 && !corner && (g.lo >= 0.0 || g.hi <= 0.0) {
                // 1 + cos x can be 0, but does not change its sign. At the end of this part it still can:
                // the other sign can begin there.
                for e in [l, r] {
                    if self.sign(e, d) == 0 {
                        match self.rest.last_mut() {
                            Some(p) if p.hi >= e - tiny(e) => p.hi = p.hi.max(e),
                            _ => self.rest.push(I::at(e)),
                        }
                    }
                }
                continue;
            }
            if j.def && j.cont && usize::from(j.smooth) > d && !dg.has(0.0) && dg.is_finite() {
                // Rising or falling: one zero at most
                let (p, q) = (self.sign(l, d), self.sign(r, d));
                if p * q > 0 {
                    continue;
                }
                if p * q < 0 {
                    let i = self.newton(x, d);
                    self.found(i);
                    continue;
                }
                // On the seam or within rounding: look a little further on that side.
                let w = (r - l) * 0.01 + 1e-15 * x.mag();
                let u = I::new(if p == 0 { l - w } else { l }, if q == 0 { r + w } else { r });
                let (j, _, dg) = self.both(u, d);
                if j.def && j.cont && usize::from(j.smooth) > d && !dg.has(0.0) && self.sign(u.lo, d) * self.sign(u.hi, d) < 0 {
                    let i = self.newton(u, d);
                    if i.hi >= self.a && i.lo <= self.b {
                        self.found(i);
                    }
                    continue;
                }
            }
            if !self.beside(x).has(0.0) {
                continue;
            }
            let m = x.mid();
            // Below the rounding errors, further steps show nothing new.
            let noise = self.jet(I::at(m)).der(d);
            let mut lost = noise.has(0.0) && noise.width() > 0.0 && g.width() < 4.0 * noise.width();
            // Beside a corner like the one of arccos(cos x) at π, rounding does the same.
            lost |= corner && [0.5, 0.27].iter().all(|k| usize::from(self.jet(I::at(l + (r - l) * k)).smooth) < d);
            if r - l <= tiny(m) || m <= l || m >= r || lost {
                match self.rest.last_mut() {
                    Some(p) if p.hi >= l - tiny(l) => p.hi = r,
                    _ => self.rest.push(x),
                }
                continue;
            }
            todo.push((m, r));
            todo.push((l, m));
        }
        // Why there are some missing is only for somebody who has time for it.
        self.out.crowd |= work() > enough && !is_over() && !is_brief() && self.crowded(a, b);
        for x in std::mem::take(&mut self.rest) {
            if self.stops(enough) {
                break;
            }
            self.cluster(x, b - a);
        }
    }

    /// There surely is one in this interval, but perhaps it is not known where exactly.
    fn found(&mut self, i: I) {
        self.out.list.push(Spot { p: Point { i, q: Q::NONE }, sure: close(i, self.size()) });
    }
    /// A small part of the axis where nothing could be decided
    fn cluster(&mut self, x: I, range: f64) {
        self.n = self.d + 9;
        self.decide(x, range);
        self.n = self.d + 5;
    }
    fn decide(&mut self, mut x: I, range: f64) {
        let (d, small) = (self.d, x);
        let scale = x.mag() + self.size();
        let (mut signs, mut at, mut wide): ((i32, i32), Option<(I, usize)>, I) = ((0, 0), None, x);
        for k in [0.0, 1e-15, 1e-14, 1e-12, 1e-10, 1e-8, 1e-6, 1e-4] {
            let w = if k == 0.0 { small } else { small.widened(k * scale) };
            let (j, _, dg) = self.both(w, d);
            if !(j.def && j.cont) {
                break;
            }
            let s = (self.sign(w.lo, d), self.sign(w.hi, d));
            if s.0 * s.1 == 0 {
                continue;
            }
            wide = w;
            if signs == (0, 0) {
                signs = s;
                if s.0 * s.1 < 0 {
                    // Somewhere in here, not only in the smaller part
                    x = w;
                }
            }
            if usize::from(j.smooth) <= d {
                break;
            }
            if !dg.has(0.0) && dg.is_finite() {
                if s.0 * s.1 < 0 {
                    let i = self.newton(w, d);
                    self.found(i);
                }
                return;
            }
            // A zero of higher order: then the next derivatives are 0 there, too.
            for m in d + 1..self.n - 1 {
                let g = self.both(w, m).2;
                if !g.has(0.0) && g.is_finite() {
                    if self.sign(w.lo, m) * self.sign(w.hi, m) < 0 {
                        at = Some((self.newton(w, m), m));
                    }
                    break;
                }
            }
            if at.is_some() {
                break;
            }
        }
        if let Some((i, m)) = at {
            let j = self.jet(i);
            if (d..m).any(|k| !j.der(k).has(0.0)) {
                at = None;
                if m == d + 1 && signs.0 * signs.1 > 0 && !j.der(d).has(0.0) {
                    // The lowest point is not 0. If it is below, there is a zero on both sides: x² − 10⁻³⁰⁰
                    if j.der(d).sign() != signs.0 {
                        let two = [I::new(wide.lo, i.lo), I::new(i.hi, wide.hi)].map(|x| self.newton(x, d));
                        if two.iter().all(|x| x.and(i).is_empty()) {
                            two.into_iter().for_each(|i| self.found(i));
                        } else {
                            // Too close together: (x + 2)² − 10⁻³⁰⁰
                            self.out.list.push(Spot { p: Point { i, q: Q::NONE }, sure: false });
                            self.out.all = false;
                        }
                    }
                    return;
                }
            }
        }
        if signs == (0, 0) && x.width() > 1e-3 * range {
            // 0 as far as the numbers of the machine can tell, like sin² + cos² − 1? Or can they tell nothing,
            // like for sin(x + 10¹⁷)?
            if d == 0 && self.jet(I::at(x.mid())).der(d).mag() < 1e-6 {
                self.out.flat = true;
                self.out.flats.push(x);
            }
            self.out.all = false;
            return;
        }
        // In a wider part, two places close together could hide.
        self.out.all &= x.width() <= 1e-6 * range;
        let i = at.map_or(x, |a| a.0);
        let p = Point { i, q: Q::NONE };
        if signs.0 * signs.1 < 0 {
            // It surely changes its sign, between these two.
            let (mut same, mut p) = (true, p);
            if !self.smooth(x) {
                p = self.exact(x);
                match self.straight(p) {
                    Some(sure) => same = sure,
                    None => return,
                }
            }
            if at.is_none() && p.i == x && usize::from(self.jet(x).smooth) >= d {
                // Beside 0 the numbers of the machine are much closer together than here.
                p.i = self.newton(x, d);
            }
            // Only one of them is in the list, so it is sure only if there are no others.
            let same = same && self.alone(p, x, signs);
            self.out.list.push(Spot { p, sure: same && (close(x, self.size()) || p.i != x && self.turns(p) == Some(true)) });
        } else if d == 0 {
            let q = self.exact(i);
            if q.q.known() {
                let sure = self.alone(q, x, signs);
                self.out.list.push(Spot { p: q, sure });
            } else {
                // Not more than rounding errors away from 0?
                let (v, noise) = (self.t.jet(i, 1).c[0].mag(), self.t.jet(I::at(i.mid()), 1).c[0].width());
                if v < 1e-6 || v <= 64.0 * noise {
                    self.out.list.push(Spot { p, sure: false });
                } else {
                    self.out.all = false;
                }
            }
        } else if signs == (0, 0) {
            // A corner that is a tear in the derivative
            let p = self.exact(x);
            if let Some(sure) = self.turns(p)
                && let Some(same) = self.straight(p)
            {
                self.out.list.push(Spot { p, sure: sure && same && close(p.i, self.size()) && self.t.jet(p.i, 1).cont });
            }
            self.out.all &= self.alone(p, x, signs);
        } else {
            // The same sign on both sides. In between, it could change twice, like for x − 1.0001 sin x.
            let p = self.exact(i);
            self.out.all &= self.alone(p, x, signs);
        }
    }
    /// Keeps the `d`-th derivative its signs from a place up to both ends of an interval? If not, there can be more places in it:
    /// 10⁹ (x + 2) − ∛(x + 2) is 0 at −2, and also so close to it that the numbers of the machine do not show it.
    fn alone(&mut self, p: Point, x: I, signs: (i32, i32)) -> bool {
        let (d, g) = (self.d, self.derivative());
        let side = |p: Point, dir: i32| {
            let s = look(&g, Place::Beside(p, dir));
            // As far as it looked, there are other signs. But closer to the place?
            let open = |s: &Side| s.sure && s.sign == 0 && !s.flat && matches!(s.lim, Lim::At(_));
            let closer = [1e-3, 1e-6, 1e-10, 1e-14, 1e-18, 1e-24, 1e-40].iter().map(|k| look_in(&g, Place::Beside(p, dir), *k, f64::INFINITY));
            if open(&s) { { closer }.find(|s| !open(s)).unwrap_or(s) } else { s }
        };
        // Rounding makes many places beside a jump special. From there, it is known what they are.
        let near = 1e-14 * (1.0 + x.mag());
        for h in &self.holes {
            let (dir, gap, far) = if h.i.hi < x.lo { (1, x.lo - h.i.hi, x.hi - h.i.lo) } else { (-1, h.i.lo - x.hi, h.i.hi - x.lo) };
            if gap > 0.0 && gap <= near {
                let s = side(*h, dir);
                if s.sure && (s.sign != 0 || s.flat) && s.reach >= far {
                    return true;
                }
            }
        }
        // Rising or falling around the place: right beside it, rounding hides the sign.
        let i = p.i.widened(8.0 * p.i.width() + 16.0 * f64::EPSILON * p.i.mag()).and(x);
        let (j, _, dg) = self.both(i, d);
        let turns = j.def && j.cont && usize::from(j.smooth) > d && dg.is_finite() && !dg.has(0.0);
        let mut left = 400;
        [(-1, signs.0, p.i.hi, i.lo, x.lo), (1, signs.1, p.i.lo, i.hi, x.hi)].into_iter().all(|(dir, sign, from, near, to)| {
            let s = side(p, dir);
            let known = s.sure && if sign == 0 { s.sign != 0 || s.flat } else { s.sign == sign };
            // Up to here, it is known.
            let reach = if known { s.reach * (1.0 - 1e-9) } else { -1.0 };
            if reach >= (to - from).abs() {
                return true;
            }
            let mut a = match (from + f64::from(dir) * reach, turns) {
                (a, true) if reach < 0.0 || (a - from).abs() < (near - from).abs() => near,
                (a, _) if reach > 0.0 && a != from => a,
                _ => return false,
            };
            // And then piece by piece: larger and larger ones, as far as that goes
            let mut w = (a - from).abs().max(f64::EPSILON * a.abs());
            while (to - a) * f64::from(dir) > 0.0 {
                left -= 1;
                let b = if dir < 0 { (a - w).max(to) } else { (a + w).min(to) };
                if left < 0 || b == a {
                    return false;
                }
                let g = self.both(I::new(a.min(b), a.max(b)), d).1;
                if g.is_empty() || g.has(0.0) {
                    w *= 0.125;
                } else {
                    (a, w) = (b, w * 16.0);
                }
            }
            true
        })
    }
    /// The `d`-th derivative as a formula
    fn derivative(&self) -> Tape {
        Tape::new(vec![Op::X, Op::Call(std::sync::Arc::new(self.t.clone()), self.d as u8)])
    }
    /// Does the derivative change its sign at a place, and is that proven?
    fn turns(&self, p: Point) -> Option<bool> {
        let g = self.derivative();
        let s = [-1, 1].map(|dir| look(&g, Place::Beside(p, dir)));
        (s[0].sign * s[1].sign < 0).then_some(s[0].sure && s[1].sure)
    }
    fn smooth(&mut self, x: I) -> bool {
        self.jet(x).smooth > 0
    }
    /// The fraction in the interval where the function is 0, or where its formula changes. Or a corner
    /// like those of arcsin(cos x): where the inner part turns
    fn exact(&self, x: I) -> Point {
        let q = Q::within(x);
        if q.known() {
            let (v, torn) = self.t.exact(q);
            if if self.d > 0 { torn } else { v.is_zero() } {
                return Point::frac(q);
            }
        }
        let i = if self.d > 0 { self.t.ops.iter().enumerate().filter_map(|(i, op)| self.turn(i, op, x)).next() } else { None };
        Point { i: i.unwrap_or(x), q: Q::NONE }
    }
    /// The only place in `x` where the part that the step `i` works on is highest or lowest
    fn turn(&self, i: usize, op: &Op, x: I) -> Option<I> {
        if !matches!(op, Op::Asin | Op::Acos | Op::Root(_) | Op::Real(..) | Op::Abs) {
            return None;
        }
        let u = Tape::new(self.t.ops[self.t.start(i)?..i].to_vec());
        let mut h = Hunt::new(&u, 1, x.lo, x.hi);
        // Rounding at the ends of a narrow interval hides the signs.
        let w = x.widened(x.width() + 1e-9 * (x.mag() + self.size()));
        let (j, _, dg) = h.both(w, 1);
        let rises = j.def && j.cont && j.smooth > 1 && !dg.has(0.0) && dg.is_finite();
        if !rises || h.sign(w.lo, 1) * h.sign(w.hi, 1) >= 0 {
            return None;
        }
        let i = h.newton(w, 1).and(x);
        (!i.is_empty() && i.width() < x.width()).then_some(i)
    }

    /// Narrows down the only zero of the `k`-th derivative in `x`, never losing it: interval Newton
    /// steps, or halving.
    fn newton(&mut self, mut x: I, k: usize) -> I {
        let left = self.sign(x.lo, k);
        // From 1 to the smallest number of the machine, it is halved a thousand times.
        for _ in 0..1200 {
            let m = x.mid();
            let at = self.jet(I::at(m));
            let (g, j) = (at.der(k), self.jet(x));
            let dg = self.tight(&at, &j, k, x.sub(I::at(m))).1;
            let mut new = I::at(m).sub(g.div(dg)).and(x);
            if new.is_empty() || new.width() > x.width() * 0.5 {
                // Its sign in the middle tells the half.
                new = match g.sign() * left {
                    1 => I::new(m, x.hi),
                    -1 => I::new(x.lo, m),
                    _ => new,
                };
            }
            if new.is_empty() || new.width() >= x.width() * 0.99 {
                break;
            }
            x = new;
        }
        x
    }
}

// ---- Values ----

/// The value of a function at a place, and whether it is known exactly enough
pub fn value(t: &Tape, s: &Spot) -> Option<(I, bool)> {
    if s.p.q.known() {
        let v = t.exact(s.p.q).0;
        if v.known() {
            return Some((v.interval(), s.sure));
        }
    }
    let j = t.jet(s.p.i, 2);
    if j.is_none() {
        return None;
    }
    let mut v = j.c[0];
    if j.def && j.cont && j.smooth > 0 {
        let m = I::at(s.p.i.mid());
        v = v.and(t.range(m).add(j.c[1].mul(s.p.i.sub(m))));
    }
    let fine = v.width() <= 1e-9 * (1.0 + v.mag());
    if v.is_empty() || !v.is_finite() || !j.def || !fine {
        // Where two pieces meet, `v` contains the values of both.
        let here = look(t, Place::On(s.p));
        if let Lim::At(w) = here.lim
            && w.is_finite()
            && (w.width() < v.width() || !v.is_finite() || !j.def)
        {
            return Some((w, s.sure && here.sure));
        }
        if v.is_empty() || !v.is_finite() || !j.def {
            return None;
        }
    }
    Some((v, s.sure && fine))
}

// ---- Integrals ----

/// The integral from `a` to `b` as an interval that surely contains it. `Err(true)` if there is no
/// value: the function has gaps, or grows too fast beyond all bounds. `Err(false)` if that is not
/// known. The real ends may be anywhere up to `around`: the number π/2 of the machine is a little
/// smaller than the place where tan has a pole.
pub fn integral(t: &Tape, a: f64, b: f64, around: (f64, f64)) -> Result<I, bool> {
    if !(a.is_finite() && b.is_finite() && a <= b) || t.cost > 4000 {
        return Err(false);
    }
    if a == b {
        return if t.jet(I::at(a), 1).is_none() { Err(true) } else { Ok(ZERO) };
    }
    if let Some(c) = polynomial(t) {
        // Exactly, if the ends are fractions
        let [p, q] = [Point::meant(a), Point::meant(b)];
        let whole = |x: Q| c.iter().rev().zip((1..=c.len()).rev()).fold(Q::ZERO, |s, (c, k)| s.add(c.div(Q::int(k as i128))).mul(x));
        let v = whole(q.q).sub(whole(p.q));
        if v.known() || c.is_empty() {
            return Ok(if c.is_empty() { ZERO } else { v.interval() });
        }
    }
    // Between two graphs: from one crossing to the next, |u| is u or −u.
    if let Some((Op::Abs, u)) = t.ops.split_last() {
        let u = Tape::new(u.to_vec());
        let s = spots(&u, 0, a, b);
        if s.flat
            && let Some(v) = nothing(&u, a, b)
        {
            return Ok(v);
        }
        // It also changes its sign where it jumps, and at a hole: x²/x at 0.
        let jumps = tears(&u, a, b, (b - a) / 4096.0);
        if s.all && !s.flat && s.list.len() + jumps.list.len() <= 20 && jumps.crowds.is_empty() {
            let mut places: Vec<I> = s.list.iter().map(|s| s.p.i).chain(jumps.list.iter().map(|s| s.p.i)).collect();
            places.sort_by(|p, q| p.lo.total_cmp(&q.lo));
            places.dedup_by(|q, p| {
                let same = !p.and(*q).is_empty();
                if same {
                    *p = p.or(*q);
                }
                same
            });
            let mut sum = ZERO;
            let mut from = a;
            let start = work();
            for x in places.into_iter().filter(|x| x.lo > a && x.hi < b).chain([I::at(b)]) {
                let to = x.mid();
                let ends = (if from == a { around.0 } else { from }, if to == b { around.1 } else { to });
                // The more work it has been so far, the less is left for the others.
                let v = shared(1 + (work() - start) / (DIGITS[0] / 4), || integral(&u, from, to, ends))?;
                sum = sum.add(I::new(v.mig(), v.mag()));
                // The crossing is not exactly there.
                let off = t.range(x).mul(I::new(0.0, 2.0 * x.width()));
                sum = sum.add(if x.width() > 0.0 { off } else { ZERO });
                from = to;
            }
            if sum.is_finite() {
                return Ok(sum);
            }
        }
    }
    let special = tears(t, around.0, around.1, (b - a) / 4096.0);
    let (mut a, mut b) = (a, b);
    for s in &special.list {
        if around.0 < a && s.p.i.lo <= a {
            a = s.p.i.lo;
        }
        if around.1 > b && s.p.i.hi >= b {
            b = s.p.i.hi;
            break;
        }
    }
    // About how large it is
    let y = (0..64).map(|i| t.val(a + (b - a) * (f64::from(i) + 0.5) / 64.0).abs()).filter(|y| y.is_finite());
    let size = (y.fold(0.0, |s, y| s + y) / 64.0 * (b - a)).max(least(t, a, b)).max(f64::MIN_POSITIVE);
    if size > 1e200 {
        return Err(false);
    }
    // sin 2x − 2 sin x cos x: nothing but rounding
    let mut noise: Vec<f64> = (0..15).map(|i| t.range(I::at(a + (b - a) * (f64::from(i) + 0.37) / 15.0)).width()).filter(|w| w.is_finite()).collect();
    noise.sort_by(f64::total_cmp);
    let size = size.max(1e14 * noise.get(noise.len() / 2).map_or(0.0, |w| (w * (b - a)).min(1e-14)));
    // Accuracy, most work, terms of the series, and what is good enough. If the first try fails, more terms hardly help.
    // Ten decimals of a large number need more.
    let fine = (size * 1e-13).min((size * 3e-15).max(4e-12));
    let mut best = ALL;
    for (tol, enough, n, good) in [(fine, DIGITS[0], 14, 1e-6), (size * 1e-8, DIGITS[1], 8, 1e-4), (size * 1e-3, DIGITS[2], 5, 2e-3)] {
        let (v, reached) = match area(t, a, b, &special, tol, enough / SHARE.get(), n) {
            Ok(v) => v,
            Err(Stop::Nothing) => return Err(true),
            Err(Stop::Hard) => continue,
        };
        best = Some(best.and(v)).filter(|w| !w.is_empty()).unwrap_or(v);
        if reached || best.width() <= size * good {
            return Ok(best);
        }
    }
    Err(false)
}

/// The integral of |t| is at least this. Finds narrow hills: e^(−x²) from −1000 to 1000 is 0 almost everywhere.
fn least(t: &Tape, a: f64, b: f64) -> f64 {
    // A piece, the smallest |t| in it and how much more there can be, times its width
    let part = |l: f64, r: f64| {
        let j = t.jet(I::new(l, r), 1);
        let y = if j.def { j.c[0].scale(r - l) } else { ALL };
        (l, r, y.mig(), y.mag() - y.mig())
    };
    let mut parts = vec![part(a, b)];
    for i in 0..200 {
        // The largest one without bounds or the one with the most to find, in turns
        let wild = parts.iter().enumerate().filter(|p| !p.1.3.is_finite()).max_by(|p, q| (p.1.1 - p.1.0).total_cmp(&(q.1.1 - q.1.0)));
        let calm = parts.iter().enumerate().filter(|p| p.1.3.is_finite() && p.1.3 > 0.0).max_by(|p, q| p.1.3.total_cmp(&q.1.3));
        let Some((k, &(l, r, ..))) = (if i % 2 == 0 { wild.or(calm) } else { calm.or(wild) }) else { break };
        let m = l + (r - l) * 0.5;
        if m <= l || m >= r {
            break;
        }
        parts[k] = part(l, m);
        parts.push(part(m, r));
    }
    parts.iter().map(|p| p.2).filter(|v| v.is_finite()).sum()
}

/// The integral of |t| if there is nothing but rounding, like in sin 2x − 2 sin x cos x
fn nothing(t: &Tape, a: f64, b: f64) -> Option<I> {
    let (cells, n) = (64, 12);
    let mut top = 0.0;
    for i in 0..cells {
        let at = |i: i32| a + (b - a) * f64::from(i) / f64::from(cells);
        let x = I::new(at(i), at(i + 1));
        let h = x.sub(I::at(x.mid())).mag();
        let (all, mid) = (t.jet(x, n), t.jet(I::at(x.mid()), n));
        if !(all.def && all.cont && usize::from(all.smooth) >= n) {
            return None;
        }
        let y = (0..n).rev().fold(0.0, |s, k| s * h + if k == n - 1 { all.c[k] } else { mid.c[k] }.mag());
        top += y * x.width() * (1.0 + 1e-9);
    }
    (top < 1e-9).then(|| I::new(0.0, top))
}

enum Stop {
    /// There is no value.
    Nothing,
    /// Too much work for this accuracy
    Hard,
}

/// Adds many numbers like a tournament: with n of them, each one is only rounded log n times.
#[derive(Default)]
struct Sum(Vec<(u32, I)>);

impl Sum {
    fn add(&mut self, v: I) {
        let mut v = (0, v);
        while let Some(w) = self.0.pop_if(|w| w.0 == v.0) {
            v = (v.0 + 1, w.1.add(v.1));
        }
        self.0.push(v);
    }
    fn total(&self) -> I {
        self.0.iter().rev().fold(ZERO, |s, v| s.add(v.1))
    }
}

/// And is it as close as `tol`, apart from what rounding hides?
fn area(t: &Tape, a: f64, b: f64, f: &Tears, tol: f64, enough: u64, n: usize) -> Result<(I, bool), Stop> {
    let (mut sum, start) = (Sum::default(), work());
    let mut parts = vec![];
    let mut from = a;
    for (i, s) in f.list.iter().enumerate() {
        let near = [i.checked_sub(1).map_or(a, |i| f.list[i].p.i.hi), f.list.get(i + 1).map_or(b, |s| s.p.i.lo)];
        let mut ends = [s.p.i.lo.next_down(), s.p.i.hi.next_up()];
        // The place itself is only known to lie in here.
        let place = I::new(ends[0], ends[1]);
        let w = I::new(0.0, (ends[1] - ends[0]).next_up());
        // How far the end of a part can be from where it should be
        let off = |end: f64, d: f64| I::at(end).sub(s.p.i).sub(I::at(d)).mag();
        let mut open = false;
        for (k, dir) in [-1, 1].into_iter().enumerate() {
            let space = (near[k] - s.p.i.mid()).abs() * 0.5;
            if (near[k] - ends[k]) * f64::from(dir) <= 0.0 {
                continue;
            }
            // No values on this side, up to the next place: acos(floor(atan(x))) left of −tan 1
            if s.sides[k].lim == Lim::Undefined {
                let m = I::at(near[k] + (s.p.i.mid() - near[k]) * 0.5);
                let none = s.sides[k].sure || f.crowds.is_empty() && t.jet(m, 1).is_none();
                return Err(if none { Stop::Nothing } else { Stop::Hard });
            }
            // Close to the place the function is a series, and that has an integral.
            match mass(t, s.p, dir, space.min(0.125 * (1.0 + s.p.i.mag())), tol * 0.01) {
                Some(Ok((v, d))) => {
                    sum.add(v);
                    ends[k] = if dir < 0 { s.p.i.lo - d } else { s.p.i.hi + d };
                    let off = off(ends[k], d * f64::from(dir));
                    let y = t.range(I::at(ends[k]).widened(off)).mag();
                    sum.add(I::new(-y, y).scale(off));
                }
                Some(Err(())) => return Err(Stop::Nothing),
                None => open = true,
            }
        }
        if open {
            sum.add(t.range(place).mul(w));
            if !sum.total().is_finite() {
                return Err(Stop::Hard);
            }
        }
        if ends[0] > from {
            parts.push((from, ends[0]));
        }
        from = ends[1];
    }
    if from < b {
        parts.push((from, b));
    }
    // Between the places there are no gaps, unless there is no value at all: √(cos(x) − 2 + sin²(3x − 4)) begins and ends
    // nowhere, because it is nowhere.
    let mut whole = f.crowds.is_empty() && !f.list.iter().any(|s| s.doubt);
    for (l, r) in &parts {
        let mut looks = [0.5, 0.41, 0.77, 0.13].iter().map(|k| t.jet(I::at(l + (r - l) * k), 1));
        if whole && !looks.clone().any(|j| j.def) {
            if looks.any(|j| j.is_none()) {
                return Err(Stop::Nothing);
            }
            whole = false;
        }
    }
    // What is known about the integral from l to r
    let part = |l: f64, r: f64| -> Result<Part, Stop> {
        let (m, h) = (l + (r - l) * 0.5, I::at(r).sub(I::at(l)).scale(0.5));
        let x = t.jet(I::new(l, r), n);
        if x.is_none() {
            return Err(Stop::Nothing);
        }
        // As close as numbers get
        let mut last = m <= l || m >= r || r - l < 1e-13 * (b - a);
        let mut v = match x.def || whole {
            true if last => x.c[0].or(ZERO).mul(h).scale(2.0),
            true => x.c[0].mul(h).scale(2.0),
            false => ALL,
        };
        if x.def && x.cont && usize::from(x.smooth) >= n {
            // Taylor polynomial at the middle, whose odd parts cancel, and the largest rest
            let c = t.jet(I::at(m), n);
            let mut s = ZERO;
            let top = (n - 1) / 2 * 2;
            for k in (0..=top).step_by(2) {
                let c = if k == top { x.c[k] } else { c.c[k] };
                s = s.add(c.mul(h.powi(k as u32 + 1)).div(I::at(k as f64 + 1.0)));
            }
            let s = s.scale(2.0);
            // Beside a corner like that of arccos(cos x), more is hidden by rounding than elsewhere. Smaller pieces
            // would not change that.
            last |= s.width() <= 4.0 * c.c[0].width() * (r - l);
            let both = v.and(s);
            v = if both.is_empty() { s } else { both };
        }
        let miss = if v.is_finite() { v.width() } else { f64::INFINITY };
        Ok(Part { l, r, v, miss, last })
    };
    // The part that is known worst is cut in half, so whenever the work ends, the result is as good as it can be.
    // Those without bounds are counted, the others added.
    let (mut heap, mut done) = (BinaryHeap::new(), vec![]);
    let (mut wild, mut miss, mut lost) = (0, 0.0, 0.0);
    let mut fresh = parts;
    loop {
        for (l, r) in fresh.drain(..) {
            let p = part(l, r)?;
            if p.last {
                if !p.v.is_finite() {
                    return Err(Stop::Hard);
                }
                lost += p.miss;
                done.push(p);
                continue;
            }
            if p.miss.is_finite() { miss += p.miss } else { wild += 1 }
            heap.push(p);
        }
        if wild == 0 && miss <= f64::max(tol, lost * 0.1) || work() - start > enough {
            break;
        }
        let Some(p) = heap.pop() else { break };
        if p.miss.is_finite() { miss -= p.miss } else { wild -= 1 }
        let m = p.l + (p.r - p.l) * 0.5;
        fresh.extend([(p.l, m), (m, p.r)]);
    }
    done.extend(heap);
    done.sort_by(|p, q| p.l.total_cmp(&q.l));
    done.iter().for_each(|p| sum.add(p.v));
    let v = sum.total();
    if v.is_finite() { Ok((v, wild == 0 && miss <= f64::max(tol, lost * 0.1) && lost <= tol * 1e3)) } else { Err(Stop::Hard) }
}

/// A part of an area
struct Part {
    l: f64,
    r: f64,
    v: I,
    /// The width of `v`
    miss: f64,
    /// Nothing would be better in halves.
    last: bool,
}

impl Ord for Part {
    fn cmp(&self, o: &Part) -> Ordering {
        self.miss.total_cmp(&o.miss).then((self.r - self.l).total_cmp(&(o.r - o.l))).then(o.l.total_cmp(&self.l))
    }
}
impl PartialOrd for Part {
    fn partial_cmp(&self, o: &Part) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl PartialEq for Part {
    fn eq(&self, o: &Part) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Part {}

/// The values in a narrow interval where the function has no gap, closer than from the interval alone
pub fn close_range(t: &Tape, x: I) -> Option<I> {
    let j = t.jet(x, 2);
    if !(j.def && j.cont && j.c[0].is_finite()) {
        return None;
    }
    let m = I::at(x.mid());
    let v = if j.smooth > 0 { j.c[0].and(t.range(m).add(j.c[1].mul(x.sub(m)))) } else { j.c[0] };
    v.is_finite().then_some(v)
}

/// The polynomial that a quotient like (x² − 1) / (x − 1) is equal to wherever it has a value, and what is below
fn cancelled(t: &Tape) -> Option<(Vec<Q>, Vec<Q>)> {
    let (Op::Div, rest) = t.ops.split_last()? else { return None };
    let (a, b) = rest.split_at(t.operand()?);
    let [a, b] = [a, b].map(|v| polynomial(&Tape::new(v.to_vec())));
    let b = b?;
    let (q, rest) = over(&a?, &b)?;
    rest.is_empty().then_some((q, b))
}
/// The smallest and the largest value (or limit) between two neighbouring places. `Err(true)` if the function
/// surely has gaps or no bounds, `Err(false)` if that is not known.
pub fn steps(t: &Tape, ends: &[Point]) -> Result<(Vec<(I, I)>, bool), bool> {
    let (Some(first), Some(last)) = (ends.first(), ends.last()) else { return Err(false) };
    let (a, b) = (first.i.lo, last.i.hi);
    let special = tears(t, a, b, (b - a) / 4096.0);
    let mut sure = !special.list.iter().any(|s| s.doubt);
    // Left of an end, on it or right of it? None if the numbers do not tell.
    let order = |p: &Point, e: &Point| {
        if p.i.hi < e.i.lo {
            Some(Ordering::Less)
        } else if p.i.lo > e.i.hi {
            Some(Ordering::Greater)
        } else {
            p.q.cmp(e.q).filter(|_| p.q.known() && e.q.known())
        }
    };
    let mut bars: Vec<Vec<I>> = vec![vec![]; ends.len() - 1];
    // Jumps and gaps: the limits count for the bar on that side.
    let mut torn = vec![false; ends.len()];
    let first = |p: &Point| ends.partition_point(|e| order(p, e) == Some(Ordering::Greater));
    for s in &special.list {
        let k = first(&s.p);
        let (mut left, mut right) = (k.checked_sub(1), (k < ends.len() - 1).then_some(k));
        match ends.get(k).map(|e| order(&s.p, e)) {
            // Inside of a bar, or outside of all of them
            Some(Some(Ordering::Less)) | None => right = left,
            o => {
                torn[k] = true;
                sure &= o == Some(Some(Ordering::Equal));
            }
        }
        if ends.get(k).is_none() {
            (left, right) = (None, None);
        }
        for (side, bar) in [(&s.sides[0], left), (&s.sides[1], right), (&s.here, left), (&s.here, right)] {
            let Some(bar) = bar else { continue };
            match side.lim {
                Lim::At(y) => {
                    sure &= side.sure;
                    bars[bar].push(y);
                }
                // A single missing point does not matter.
                Lim::Undefined if std::ptr::eq(side, &s.here) && side.sure => {}
                Lim::Pole(_) | Lim::Undefined => return Err(side.sure && !(torn[k.min(ends.len() - 1)] && !sure)),
                Lim::Unknown => return Err(false),
            }
        }
    }
    for (i, e) in ends.iter().enumerate().filter(|e| !torn[e.0]) {
        // A missing point alone does not matter. Beside endlessly many jumps nobody has looked for more than that.
        let crowd = special.crowds.iter().any(|c| !c.and(e.i).is_empty());
        let v = close_range(t, e.i).ok_or_else(|| !crowd && t.jet(e.i, 1).is_none())?;
        for k in [i.checked_sub(1), (i < bars.len()).then_some(i)].into_iter().flatten() {
            bars[k].push(v);
        }
    }
    let turns = spots(t, 1, a, b);
    if !turns.all || !special.crowds.is_empty() {
        return Err(false);
    }
    // Extrema: at an end, it does not matter to which bar they count.
    for s in &turns.list {
        if special.list.iter().any(|o| !o.p.i.and(s.p.i).is_empty()) {
            continue;
        }
        let (v, ok) = value(t, s).ok_or(false)?;
        sure &= ok;
        for (i, e) in ends.windows(2).enumerate() {
            if order(&s.p, &e[0]) != Some(Ordering::Less) && order(&s.p, &e[1]) != Some(Ordering::Greater) {
                bars[i].push(v);
            }
        }
    }
    // Where the function stays the same on a whole part, that part is no extremum, but it can be the lowest: max(x² + x, −0.1)
    let mut flats = turns.flats.clone();
    flats.sort_by(|p, q| p.lo.total_cmp(&q.lo));
    flats.dedup_by(|q, p| {
        let next = p.hi >= q.lo;
        if next {
            p.hi = p.hi.max(q.hi);
        }
        next
    });
    for x in flats {
        let from = ends[1..].partition_point(|e| e.i.lo <= x.lo);
        for (bar, e) in bars.iter_mut().zip(ends.windows(2)).skip(from) {
            let (l, r) = (x.lo.max(e[0].i.hi), x.hi.min(e[1].i.lo));
            if x.hi <= e[0].i.hi {
                break;
            }
            if l < r {
                // One of these can be a hole.
                let v = [0.5, 0.41].map(|k| t.range(I::at(l + (r - l) * k))).into_iter().find(|v| v.is_finite());
                bar.push(v.ok_or(false)?);
            }
        }
    }
    let low = |v: &[I]| v.iter().copied().reduce(|m, v| I::new(m.lo.min(v.lo), m.hi.min(v.hi)));
    let high = |v: &[I]| v.iter().copied().reduce(|m, v| I::new(m.lo.max(v.lo), m.hi.max(v.hi)));
    let out = bars.iter().map(|v| Some((low(v)?, high(v)?))).collect::<Option<Vec<_>>>().ok_or(false)?;
    Ok((out, sure))
}

// ---- Asymptotes ----

/// Vertical ones, from left to right, and the others as slope and height
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asymptotes {
    pub vertical: Vec<Spot>,
    pub others: Vec<(I, I, bool)>,
    pub all: bool,
}

/// On the whole axis, or the vertical ones in a range. None if a range is needed.
pub fn asymptotes(t: &Tape, range: Option<(f64, f64)>) -> Option<Asymptotes> {
    let mut r = Asymptotes { all: true, ..Asymptotes::default() };
    let far = [-1, 1].map(|dir| {
        let s = look(t, Place::Far(dir));
        // x + e^(1 − x/10): the rest gets small only further out.
        let slant = || [1e-3, 1e-5, 1e-8].iter().find_map(|&size| look_in(t, Place::Far(dir), size, f64::INFINITY).slant);
        Side { slant: s.slant.or_else(|| matches!(s.lim, Lim::Pole(_)).then(slant).flatten()), ..s }
    });
    if polynomial(t).is_some() {
        return Some(r);
    }
    for (s, dir) in far.iter().zip([-1, 1]) {
        let Some((line, sure)) = slant(t, dir, s) else {
            r.all = false;
            continue;
        };
        r.all &= sure || line.is_some();
        let Some((m, b)) = line else { continue };
        let same = |p: &(I, I, bool)| !p.0.and(m).is_empty() && !p.1.and(b).is_empty();
        match if s.flat { Some(true) } else { straight(t, dir, (m, b)) } {
            Some(true) => {}
            Some(false) if r.others.iter().any(same) => {}
            Some(false) => r.others.push((m, b, sure)),
            None => r.all = false,
        }
    }
    if !t.torn {
        return Some(r);
    }
    // Beyond that, there are no poles.
    let end = |s: &Side| if s.sure && (s.whole || s.lim == Lim::Undefined) && s.reach.is_finite() && s.reach > 0.0 { Some(s.reach) } else { None };
    let (a, b) = match (range, end(&far[0]), end(&far[1])) {
        (Some(r), ..) => r,
        (_, Some(a), Some(b)) => (-a.max(1.0), b.max(1.0)),
        _ => return None,
    };
    let f = tears(t, a, b, (b - a) / 65536.0);
    r.all &= f.crowds.is_empty() && !f.list.iter().any(|s| s.doubt);
    for s in &f.list {
        if s.sides.iter().any(|s| matches!(s.lim, Lim::Pole(_))) {
            r.vertical.push(Spot { p: s.p, sure: s.sides.iter().all(|s| s.sure) });
        }
    }
    Some(r)
}

/// The line that the graph approaches far out, or that there is none, and whether that is proven
type Slant = (Option<(I, I)>, bool);

/// None if nothing is known
fn slant(t: &Tape, dir: i32, s: &Side) -> Option<Slant> {
    if let Some(line) = s.slant {
        return Some((Some(line), s.sure));
    }
    if s.lim == Lim::Undefined {
        return Some((None, s.sure));
    }
    let far = |t: &Tape| look(t, Place::Far(dir));
    // The parts of a sum one by one, like for x + 1 / ln x
    if let Some((op @ (Op::Add | Op::Sub), rest)) = t.ops.split_last()
        && let Some(k) = t.operand()
    {
        let part = |r: &[Op]| {
            let t = Tape::new(r.to_vec());
            slant(&t, dir, &far(&t))
        };
        if let (Some((a, p)), Some((b, q))) = (part(&rest[..k]), part(&rest[k..])) {
            match (a, b) {
                (Some(a), Some(b)) if *op == Op::Add => return Some((Some((a.0.add(b.0), a.1.add(b.1))), p && q)),
                (Some(a), Some(b)) => return Some((Some((a.0.sub(b.0), a.1.sub(b.1))), p && q)),
                (Some(_), None) | (None, Some(_)) => return Some((None, p && q)),
                _ => {}
            }
        }
    }
    if let Lim::Pole(_) = s.lim {
        // The slope is the limit of f(x) / x, the height that of f(x) − m x.
        let g = far(&Tape::new([&t.ops[..], &[Op::X, Op::Div]].concat()));
        match g.lim {
            Lim::Pole(_) => return Some((None, g.sure)),
            Lim::At(m) => {
                let q = if g.q.known() { g.q } else { Q::within(m) };
                let sure = g.sure && (g.q.known() || m.lo == m.hi);
                let m = if q.known() { q.interval() } else { m };
                let h = far(&Tape::new([&t.ops[..], &[Op::Con(m, q), Op::X, Op::Mul, Op::Sub]].concat()));
                match h.lim {
                    Lim::At(b) => return Some((Some((m, b)), sure && h.sure)),
                    Lim::Pole(_) => return Some((None, sure && h.sure)),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    // Waves and steps go on for ever: the graph keeps bending by the same amounts.
    let bend = |x: f64| {
        let at = |k: f64| t.range(I::at(f64::from(dir) * (x + k)));
        [0.7, 1.0, 2.3].iter().map(|k| at(0.0).add(at(2.0 * k)).sub(at(*k).scale(2.0))).filter(|v| !v.is_empty()).map(|v| v.mig()).fold(0.0, f64::max)
    };
    // Or by more and more, like e^x sin x, which has no values that a number can hold further out
    let more = [20.0, 60.0, 180.0, 540.0].map(bend);
    let grows = more[0] > 1e-3 && more.windows(2).all(|w| w[1].is_finite() && w[1] > 2.0 * w[0]);
    (grows || [1e4, 1e5, 1e6, 1e7].iter().all(|x| bend(*x) > 1e-3)).then_some((None, true))
}
/// A line is not its own asymptote. None if that is not known.
pub fn straight(t: &Tape, dir: i32, (m, b): (I, I)) -> Option<bool> {
    let even = |t: &Tape| look(&Tape::new(vec![Op::X, Op::Call(std::sync::Arc::new(t.clone()), 1)]), Place::Far(dir)).flat;
    if even(t) {
        return Some(true);
    }
    // 10²⁰ + 1/x is a line if 1/x is one, and only that shows how close it comes.
    if let Some((Op::Add | Op::Sub, rest)) = t.ops.split_last()
        && let Some(k) = t.operand()
    {
        let (u, w) = (Tape::new(rest[..k].to_vec()), Tape::new(rest[k..].to_vec()));
        if let Some(w) = if even(&u) { Some(w) } else if even(&w) { Some(u) } else { None }
            && let Some((Some(line), _)) = slant(&w, dir, &look(&w, Place::Far(dir)))
        {
            return straight(&w, dir, line);
        }
    }
    // (x² − 4) / (x − 2): exactly, at more places than such a formula can have in common with a line
    let (p, q) = (Q::within(m), Q::within(b));
    let same = |k: i128| {
        let x = Q::frac(i128::from(dir) * (1001 + 130 * k), 11);
        let y = t.exact(x).0;
        y.known() && y == p.mul(x).add(q)
    };
    if (0..40).all(same) {
        return Some(true);
    }
    if Q::within(m).known() && Q::within(b).known() {
        return Some(false);
    }
    // Rounding can hide that. But who comes close to a line is not on it from the start.
    const PLACES: [f64; 8] = [0.013, 0.11, 0.37, 1.7, 3.1, 7.3, 19.9, 101.3];
    const MORE: [f64; 8] = [1.1e-9, 1.3e-6, 1.7e-3, 511.3, 2001.7, 1.3e4, 1.1e6, 1.7e9];
    let off = |x: f64| {
        let y = t.range(I::at(x));
        !y.is_empty() && !y.sub(m.mul(I::at(x)).add(b)).has(0.0)
    };
    let to = f64::from(dir);
    if PLACES.iter().any(|x| off(x * to) || t.range(I::at(x * to)).is_empty()) {
        return Some(false);
    }
    // tanh(2x + 20) − π is so close to 1 − π from the start that the numbers of the machine show no difference, but it is not
    // on that line further to the left. If there is no gap and no corner in between, it is on it nowhere.
    // If there is no difference anywhere, it may be such a line, like ln(πˣ), or the step is somewhere else.
    if MORE.iter().any(|x| off(x * to)) {
        return Some(false);
    }
    let x = PLACES.iter().chain(&MORE).find(|x| off(-**x * to))?;
    let j = t.jet(if dir > 0 { I { lo: -x, hi: f64::INFINITY } } else { I { lo: f64::NEG_INFINITY, hi: *x } }, 1);
    (j.def && j.cont && j.smooth == FREE).then_some(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Doc;
    use crate::value::Value;
    use std::f64::consts::{E, PI, SQRT_2};

    fn tape(f: &str) -> std::sync::Arc<Tape> {
        let mut d = Doc::new();
        let id = d.define(&format!("f(x) = {f}")).unwrap_or_else(|e| panic!("{f}: {e:?}"))[0];
        let Value::Function(g) = d.value(id).clone() else { panic!("{f}") };
        g.tape.clone()
    }
    /// What is wrong, if anything
    fn check(f: &str, d: usize, a: f64, b: f64, want: &[f64]) -> String {
        let r = spots(&tape(f), d, a, b);
        let x: Vec<f64> = r.list.iter().map(Spot::x).collect();
        if x.len() == want.len() && x.iter().zip(want).all(|(x, w)| (x - w).abs() <= 1e-12 * (1.0 + w.abs())) && r.all && !r.flat && r.list.iter().all(|s| s.sure) {
            return String::new();
        }
        format!("{f}: {x:?}, not {want:?} {r:?}\n")
    }

    /// Three places so close together that the numbers of the machine show only one: it does not count as proven.
    #[test]
    fn places_that_hide_others() {
        for (f, d, sure) in [
            ("10^10 (x + 2/5) - cbrt(x + 2/5)", 0, false), ("x - sin(x)", 0, true), ("(x - pi) - sin(x - pi)", 0, false),
            ("cbrt(x + 2/5)", 0, true), ("10^10 x - cbrt(x)", 0, true), ("max(-1, 2cos(x)) + x", 0, true),
        ] {
            let r = spots(&tape(f), d, -3.7, 3.9);
            assert_eq!((r.all && r.list.iter().all(|s| s.sure), r.list.is_empty()), (sure, false), "{f}: {r:?}");
        }
    }
    #[test]
    fn zeros() {
        let mut wrong = String::new();
        for (f, want) in [
            ("x^2 - 2", vec![-SQRT_2, SQRT_2]),
            ("x^2", vec![0.0]),
            ("x^2 - 2x + 1", vec![1.0]),
            ("x^2 + 1", vec![]),
            ("x^4 - 4x^2 + 4", vec![-SQRT_2, SQRT_2]),
            ("(x^2 - 2)^2 e^x", vec![-SQRT_2, SQRT_2]),
            ("x^7-7x^6+21x^5-35x^4+35x^3-21x^2+7x-1", vec![1.0]),
            ("(x - 0.1)^3", vec![0.1]),
            ("x^3 - x", vec![-1.0, 0.0, 1.0]),
            ("sin(x)", vec![-PI, 0.0, PI]),
            ("cos(x) - 1", vec![0.0]),
            ("sin(x)/x", vec![-PI, PI]),
            ("(x^2 - 4)/(x - 2)", vec![-2.0]),
            ("(x^2 - 2)/(x^4 - 4)", vec![]),
            ("ln(x)", vec![1.0]),
            ("ln(x)^2", vec![1.0]),
            ("e^x", vec![]),
            ("e^x - 3", vec![3f64.ln()]),
            ("1/x", vec![]),
            ("tan(x)", vec![-PI, 0.0, PI]),
            ("abs(x) - 1", vec![-1.0, 1.0]),
            ("abs(x - 1)", vec![1.0]),
            ("abs(x^2 - 2)", vec![-SQRT_2, SQRT_2]),
            ("sqrt(x)", vec![0.0]),
            ("sqrt(x) - x", vec![0.0, 1.0]),
            ("sqrt(x^2 - 2)", vec![-SQRT_2, SQRT_2]),
            ("cbrt(x)", vec![0.0]),
            ("x sqrt(x - 1)", vec![1.0]),
            ("sign(x)", vec![0.0]),
            ("If(x < 1, x, 2 - x)", vec![0.0, 2.0]),
            ("If(0 < x <= 2, x^2 - 4)", vec![2.0]),
            ("If(0 < x < 2, x^2 - 4)", vec![]),
            ("If(x < 1, x, x > 1, 4 - x, 0)", vec![0.0, 1.0, 4.0]),
            ("x ln(x)", vec![1.0]),
            ("x - 0.1", vec![0.1]),
            ("(x - 1)(x - 1.000001)", vec![1.0, 1.000001]),
            ("x^2 - 25", vec![-5.0, 5.0]),
            ("sqrt(3) x - x^2 e", vec![0.0, 3f64.sqrt() / E]),
            ("(1 - cos(x)) e^x sqrt(2)", vec![0.0]),
            // The graph touches the axis at places that are no fractions, or has a corner there.
            ("sin(x) - 1", vec![-1.5 * PI, PI / 2.0]),
            ("cos(2x) + 1", vec![-1.5 * PI, -PI / 2.0, PI / 2.0, 1.5 * PI]),
            ("2 cos(x)^2 + 3 sin(x) - 3", vec![-1.5 * PI, -7.0 * PI / 6.0, PI / 6.0, PI / 2.0, 5.0 * PI / 6.0]),
            ("(2 sin(x) - 1)^2", vec![-7.0 * PI / 6.0, PI / 6.0, 5.0 * PI / 6.0]),
            ("sin(x) - 2", vec![]),
            ("acos(sin(x))", vec![-1.5 * PI, PI / 2.0]),
            ("ln(sin(x))", vec![-1.5 * PI, PI / 2.0]),
            ("asin(cos(x))", vec![-1.5 * PI, -PI / 2.0, PI / 2.0, 1.5 * PI]),
            ("sqrt(1 - cos(x)^2)", vec![-PI, 0.0, PI]),
            // Without a value anywhere
            ("asin(2 + cosh(1)) x", vec![]),
        ] {
            wrong += &check(f, 0, -5.0, 5.0, &want);
        }
        assert!(wrong.is_empty(), "{wrong}");
        assert!(spots(&tape("floor(x)"), 0, -5.0, 5.0).flat);
        assert!(spots(&tape("x - x"), 0, -5.0, 5.0).flat);
        let s = spots(&tape("sin(x + 10^17)"), 0, -5.0, 5.0);
        assert!(!s.flat && !s.all && s.list.iter().all(|s| !s.sure));
        assert!(spots(&tape("sin(x)^2 + cos(x)^2 - 1"), 0, -5.0, 5.0).flat);
        assert!(!spots(&tape("sin(1/x)"), 0, -5.0, 5.0).all);
        // Touching at a place that is no fraction, not visible in the formula: found, not proven
        let r = spots(&tape("e^x - e x"), 0, -5.0, 5.0);
        assert!(r.list.len() == 1 && (r.list[0].x() - 1.0).abs() < 1e-9 && !r.list[0].sure, "{r:?}");
    }

    #[test]
    fn extrema_and_inflection_points() {
        let mut wrong = String::new();
        for (f, want) in [
            ("x^2", vec![0.0]),
            ("x^3", vec![]),
            ("x^4", vec![0.0]),
            ("x^3 - 3x", vec![-1.0, 1.0]),
            ("(x - 1)^4 e^x", vec![-3.0, 1.0]),
            ("x^3 - 2x", vec![-(2f64 / 3.0).sqrt(), (2f64 / 3.0).sqrt()]),
            ("sin(x)", vec![-1.5 * PI, -PI / 2.0, PI / 2.0, 1.5 * PI]),
            ("abs(x)", vec![0.0]),
            ("abs(x^2 - 2)", vec![-SQRT_2, 0.0, SQRT_2]),
            ("asin(cos(x))", vec![-PI, 0.0, PI]),
            ("2 acos(cos(4 - x))/3 + 1", vec![4.0 - 2.0 * PI, 4.0 - PI, 4.0]),
            ("sqrt((x - 1/3)^2) + x/2", vec![1.0 / 3.0]),
            ("cbrt((x^2 - 2)^3)", vec![0.0]),
            ("sqrt(sin(x)^2)", vec![-1.5 * PI, -PI, -PI / 2.0, 0.0, PI / 2.0, PI, 1.5 * PI]),
            ("sqrt(x^2 - 4x + 5)", vec![2.0]),
            ("1/(x^2 - 4x)", vec![2.0]),
            ("e^(-x^2)", vec![0.0]),
            ("sqrt(x^2 - 1)", vec![]),
            ("abs(1/x)", vec![]),
            ("cbrt(x^2)", vec![0.0]),
            ("cbrt(x)", vec![]),
            ("1/x", vec![]),
            ("1/x^2", vec![]),
            ("x + 1/x", vec![-1.0, 1.0]),
            ("x ln(x)", vec![1.0 / E]),
            ("x e^(-x)", vec![1.0]),
            ("sqrt(x)", vec![]),
            ("2", vec![]),
            ("floor(x)", vec![]),
            ("If(x < 1, x, 2 - x)", vec![1.0]),
            ("If(x < 1, x, 3 - x)", vec![]),
            ("x^2/(x - 1)", vec![0.0, 2.0]),
        ] {
            wrong += &check(f, 1, -5.0, 5.0, &want);
        }
        for (f, want) in [
            ("x^2", vec![]),
            ("x^3", vec![0.0]),
            ("x^4", vec![]),
            ("x^5 - 5x^4", vec![3.0]),
            ("x^3 - 3x^2 + 1", vec![1.0]),
            ("sin(x)", vec![-PI, 0.0, PI]),
            ("e^(-x^2)", vec![-SQRT_2 / 2.0, SQRT_2 / 2.0]),
            ("cbrt(x)", vec![0.0]),
            ("x abs(x)", vec![0.0]),
            ("abs(x^2 - 1)", vec![]),
            ("1/x", vec![]),
            ("atan(x)", vec![0.0]),
        ] {
            wrong += &check(f, 2, -5.0, 5.0, &want);
        }
        assert!(wrong.is_empty(), "{wrong}");
    }

    #[test]
    fn integrals() {
        let mut wrong = String::new();
        for (f, a, b, want) in [
            ("x^2", 0.0f64, 3.0f64, 9.0),
            ("sin(x)", 0.0, PI, 2.0),
            ("sin(x)", -1.0, 1.0, 0.0),
            ("1/x", 1.0, 2.0, 2f64.ln()),
            ("1/x", -2.0, -1.0, -(2f64.ln())),
            ("e^(-x^2)", -1.0, 1.0, 1.493648265624854),
            ("sqrt(x)", 0.0, 1.0, 2.0 / 3.0),
            ("sqrt(1 - x^2)", -1.0, 1.0, PI / 2.0),
            ("1/sqrt(x)", 0.0, 1.0, 2.0),
            ("abs(x - 0.3)", 0.0, 1.0, 0.29),
            ("floor(x)", 0.0, 3.5, 4.5),
            ("sin(x)/x", 0.0, 1.0, 0.946083070367183),
            ("(x^2 - 4)/(x - 2)", 0.0, 4.0, 16.0),
            ("x ln(x)", 0.0, 1.0, -0.25),
            ("If(x < 1, x, 3)", 0.0, 2.0, 3.5),
            ("cbrt(x)", -1.0, 8.0, 11.25),
            ("x^2", 2.0, 2.0, 0.0),
            ("sin(200x)^2", 0.0, PI, PI / 2.0),
            ("acos(cos(x))", 0.0, 4.0 * PI, 2.0 * PI * PI),
            // Many corners at places that are no fractions are so much work that some digits are left out.
            ("acos(cos(x))", 0.0, 14.0 * PI, 7.0 * PI * PI),
        ] {
            let v = integral(&tape(f), a, b, (a, b));
            let most = if b > 40.0 { 1e-6 } else { 1e-10 };
            if !v.is_ok_and(|v| (v.widened(1e-15).has(want) || (v.mid() - want).abs() < 1e-14) && v.width() < most) {
                wrong += &format!("{f}: {v:?}, not {want}\n");
            }
        }
        assert!(wrong.is_empty(), "{wrong}");
        for (f, a, b) in [
            ("floor(If(exp(x) > 4, x - x))", 0.4, 1.6),("1/x", -1.0, 1.0), ("1/x", 0.0, 1.0), ("1/x^2", 0.0, 1.0), ("tan(x)", 0.0, 2.0), ("sqrt(x)", -1.0, 1.0), ("ln(x)", -1.0, 1.0), ("If(x < 1, x, x > 2, x)", 0.0, 3.0)] {
            assert_eq!(integral(&tape(f), a, b, (a, b)), Err(true), "{f}");
        }
        // Endless waves: less exact, but right
        // The number π/2 of the machine is smaller than the real one.
        let half = PI / 2.0;
        assert_eq!(integral(&tape("tan(x)"), 0.0, half, (0.0, half.next_up())), Err(true));
        // No values at all left of −tan 1, and nothing but the constant π on its right
        for (l, r) in [(-5.10465659512898, 5.704164522812888), (-5.0, 5.0), (-1.6, 0.0)] {
            assert_eq!(integral(&tape("acos(floor(atan(x)))"), l, r, (l, r)), Err(true));
            assert_eq!(integral(&tape("sqrt(ceil(sinh(x))/2)"), l, r, (l, r)), Err(true));
        }
        assert!(integral(&tape("cos(x)^0.5"), 0.0, half, (0.0, half.next_up())).is_ok_and(|v| v.has(1.1981402347355922) && v.width() < 1e-9));
        let v = integral(&tape("sin(1/x)"), 0.0, 1.0, (0.0, 1.0)).unwrap();
        assert!(v.has(0.5040670619069284) && v.width() < 1e-3, "{v:?}");
    }

    #[test]
    fn corners_that_are_no_fractions() {
        // Not proven, but found, and never called certain at a wrong place
        let r = spots(&tape("x/2 + asin(sin(x))"), 1, -5.0, 5.0);
        let want = [-1.5 * PI, -PI / 2.0, PI / 2.0, 1.5 * PI];
        assert!(r.list.len() == 4 && r.list.iter().zip(want).all(|(s, w)| (s.x() - w).abs() < if s.sure { 1e-12 } else { 1e-6 }), "{r:?}");
        // Far out, tanh is flatter than its own rounding errors.
        let r = spots(&tape("tanh(2x/sin(2x))"), 2, 5.0, 5.5);
        assert!(r.list.len() == 1 && r.list[0].sure && (r.list[0].x() - 5.343203987485943).abs() < 1e-9, "{r:?}");
    }

    #[test]
    fn asymptotes_and_bounds() {
        let show = |f: &str| {
            let r = asymptotes(&tape(f), None).unwrap();
            let sure = r.all && r.vertical.iter().all(|s| s.sure) && r.others.iter().all(|s| s.2);
            let v: Vec<String> = r.vertical.iter().map(|s| format!("x={}", s.x())).collect();
            let o = r.others.iter().map(|(m, b, _)| format!("{},{}", m.simplest(), b.simplest()));
            v.into_iter().chain(o).chain((!sure).then(|| format!("{r:?}"))).collect::<Vec<_>>().join(" ")
        };
        let mut wrong = String::new();
        for (f, want) in [
            ("1/x", "x=0 0,0"),
            ("(2x + 1)/(x - 1)", "x=1 0,2"),
            ("(x^2 + 1)/(x - 1)", "x=1 1,1"),
            ("x^2", ""),
            ("2x + 1", ""),
            ("1/(x^2 - 1)", "x=-1 x=1 0,0"),
            ("e^x", "0,0"),
            ("ln(x)", "x=0"),
            ("sqrt(x^2 + 1)", "-1,0 1,0"),
            ("(x^2 - 4)/(x - 2)", ""),
            ("sin(x)/x", "0,0"),
            ("x + 1/x", "x=0 1,0"),
            // Close to 0, x has far more digits than x − 4.
            ("1/(pi^(x - 4) - 0.01)", "x=-0.02293173517612157 0,-100 0,0"),
        ] {
            if show(f) != want {
                wrong += &format!("{f}: {}, not {want}\n", show(f));
            }
        }
        assert!(wrong.is_empty(), "{wrong}");
        // So close to 1 − π that no number of the machine lies between them, even at 0; and a line itself
        for (f, want) in [("tanh(2x + 20) - pi", 2), ("1/(1 + e^(-x - 40)) - pi", 2), ("pi x + e^(-x - 40)", 1), ("pi abs(x)", 0), ("pi x + x", 0), ("ln(pi^x)", 0), ("tanh(x) - pi", 2)] {
            let r = asymptotes(&tape(f), None).unwrap();
            assert!(r.all && r.others.len() == want, "{f}: {r:?}");
        }
        // What is added is so large that nobody sees the rest in the sum, or the step is so far away that no place shows it.
        for (f, want) in [("10^20 + 1/x", 1), ("cosh(6)^9 + (x + 1) pi/x^2", 1), ("pi x + tanh(x + 300)", 2), ("pi 10^30 + sqrt(x^2 + 1)", 2)] {
            let r = asymptotes(&tape(f), None).unwrap();
            assert!(r.others.len() == want, "{f}: {r:?}");
        }
        for f in ["tanh(x + 1000)", "pi + tanh(x - 1000)", "pi x + 1/(1 + e^(-x - 1000))"] {
            assert!(asymptotes(&tape(f), None).is_none_or(|r| !r.all || r.others.len() == 2), "{f}");
        }
        assert!(asymptotes(&tape("tan(x)"), None).is_none());
        assert!(asymptotes(&tape("tan(x)"), Some((-5.0, 5.0))).is_some_and(|r| r.all && r.vertical.len() == 4));
        for (f, d, want) in [("x^2 - 100", 0, true), ("sin(x)", 0, false), ("ln(x) - 5", 0, true), ("e^x - 1", 0, true), ("sqrt(9 - x^2)", 1, true), ("x^3 - 300x", 1, true)] {
            let r = bound(&tape(f), d);
            assert_eq!(r.is_some(), want, "{f}: {r:?}");
        }
        assert!(bound(&tape("ln(x) - 5"), 0).is_some_and(|r| r > 149.0));
        // It grows beyond all bounds, but at first it is below 0.
        for (f, zero) in [("6^(x - 5) - 1/3", 4.3868), ("10^(x - 9) - 1/2", 8.6989), ("e^(2x - 10) - 1/3", 4.4506), ("e^(0.5x - 30) - 0.01", 50.789)] {
            assert!(bound(&tape(f), 0).is_some_and(|r| r > zero), "{f}");
        }
    }

    fn ends(a: f64, b: f64, n: usize) -> Vec<Point> {
        (0..=n).map(|i| a + (b - a) * i as f64 / n as f64).map(|x| if x == PI { Point { i: PI_I, q: Q::NONE } } else { Point::frac(Q::decimal(x)) }).collect()
    }

    #[test]
    fn sums() {
        let sum = |f: &str, a: f64, b: f64, n: usize| {
            let (v, sure) = steps(&tape(f), &ends(a, b, n)).unwrap_or_else(|_| panic!("{f}"));
            assert!(sure, "{f}");
            let h = (b - a) / n as f64;
            let s = v.iter().fold((0.0, 0.0), |s, v| (s.0 + v.0.mid() * h, s.1 + v.1.mid() * h));
            // Without −0
            let [a, b] = [s.0, s.1].map(|v| (v * 1e6).round() / 1e6 + 0.0);
            format!("{a:.6} {b:.6}")
        };
        assert_eq!(sum("x^2", 0.0, 2.0, 4), "1.750000 3.750000");
        assert_eq!(sum("x^2", -1.0, 2.0, 2), "0.375000 7.500000");
        assert_eq!(sum("sin(x)", 0.0, PI, 1), "0.000000 3.141593");
        assert_eq!(sum("floor(x)", 0.0, 2.0, 1), "0.000000 4.000000");
        // A jump at the end of a bar: the limit counts for one side only.
        assert_eq!(sum("floor(x)", 0.0, 2.0, 2), "1.000000 3.000000");
        assert_eq!(sum("ceil(x)", 0.0, 2.0, 2), "1.000000 3.000000");
        assert_eq!(sum("If(x < 1, x, 0)", 0.0, 2.0, 2), "0.000000 1.000000");
        for (f, a, b) in [("1/x", 0.0, 1.0), ("1/x", -1.0, 1.0), ("sqrt(x)", -1.0, 1.0), ("sqrt(x)", -3.0, -1.0), ("ln(x)", 0.0, 2.0), ("tan(x)", 1.0, 2.0)] {
            assert_eq!(steps(&tape(f), &ends(a, b, 4)).err(), Some(true), "{f}: surely none");
        }
    }
}
