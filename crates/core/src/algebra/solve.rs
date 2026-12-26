//! Equations, inequalities and systems. The solutions come from algebra; the engine for graphs, which can prove that
//! there are no others, looks at each of them.

use std::rc::Rc;

use super::check::{Chance, Nobody};
use super::deep::vanishes;
use super::form::*;
use super::int::Rat;
use super::read::*;
use super::simplify::{forms, letter, all, bin, cond, equals, name, neat, only, turns};
use super::spend;
use super::write::{Writer, cost};
use super::zeros::*;
use crate::calculus::{Spot, Spots, bound, shared, spots};
use crate::expr::{Expr, Func};
use crate::formula::Tape;
use crate::function::{Fun, with_doubt};
use crate::interval::I;
use crate::graph::tears;
use crate::limits::{Lim, Place, Point, look};
use crate::rational::Q;

/// What was found
#[derive(Clone, Debug, PartialEq)]
pub struct Solved {
    /// Conditions like x = 1 ∨ x = 2, `false` if there is no solution, `true` if everything is one
    pub e: Expr,
    /// The letter that stands for all whole numbers, if there is one
    pub k: Option<Expr>,
}
/// Why there is no answer
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// No way to solve this is known.
    Hard,
    /// There can be solutions without end, and no rule for them is known.
    Range,
    /// Algebra and the engine do not agree. This must not happen.
    Mistake,
}

/// An unknown as a kernel
pub fn unknown(x: &Expr) -> Option<K> {
    Some(number_of(match x {
        Expr::Var(i) => Kernel::Var(*i),
        Expr::Letter(c) => Kernel::Letter((**c).into()),
        _ => return None,
    }))
}

pub fn test_of(op: char) -> Option<Test> {
    Some(match op {
        '<' => Test::Less,
        '≤' => Test::AtMost,
        '≡' => Test::Equal,
        '≠' => Test::Not,
        '≥' => Test::AtLeast,
        '>' => Test::More,
        _ => return None,
    })
}

/// What is raised to a power with letters in it, if it can be negative. As a function, (−2)ˣ has no values, but x = 2
/// is a solution of (−2)ˣ = 4 anyway.
pub fn doubtful(e: &Expr, xs: &[Expr]) -> Vec<Expr> {
    let (mut out, _) = bases(e, xs);
    out.dedup();
    out
}
/// Those with only other letters: aˣ = 8 gets the condition a > 0.
pub fn assumed(e: &Expr, xs: &[Expr], must: &mut Vec<Cond>) -> Option<()> {
    let mut rd = Reader { conds: std::mem::take(must), nowhere: false };
    for b in bases(e, xs).1 {
        let u = Reader::default().read(&b)?;
        rd.positive(&u)?;
    }
    *must = rd.conds;
    Some(())
}
fn bases(e: &Expr, xs: &[Expr]) -> (Vec<Expr>, Vec<Expr>) {
    let (mut out, mut others) = (vec![], vec![]);
    super::check::change(e, &mut |e| {
        if let Expr::Bin('^', a, b) = e {
            let (inside, up) = (super::check::letters(a), super::check::letters(b));
            let positive = || Reader::default().read(a).and_then(|u| u.n.mul(&u.d)).is_some_and(|s| surely(&s, &[]).at_least_0());
            if !up.is_empty() && **a != Expr::E && !positive() {
                let own = inside.is_empty() || inside.iter().any(|x| xs.contains(x) || up.contains(x));
                if own { &mut out } else { &mut others }.push((**a).clone());
            }
        }
        None
    });
    (out, others)
}
/// Is it true, or so close to it that nobody can tell?
fn close_to_true(e: &Expr) -> bool {
    match e {
        Expr::Bin('∧', a, b) => close_to_true(a) && close_to_true(b),
        Expr::Bin('∨', a, b) => close_to_true(a) || close_to_true(b),
        Expr::Bin(o, a, b) => match (test_of(*o), a.eval(&Nobody).number(), b.eval(&Nobody).number()) {
            (Some(t), Some(a), Some(b)) => t.of(0) && (a - b).abs() <= 1e-9 * (a.abs() + b.abs()) || t.of((a - b).signum() as i32),
            _ => false,
        },
        _ => false,
    }
}
/// Is every power of a negative number one with a whole exponent? With ln(0) = −∞, (−2)^ln(0) would be 0.
fn whole_powers(e: &Expr) -> bool {
    let mut all = true;
    super::check::change(e, &mut |e| {
        if let Expr::Bin('^', a, b) = e {
            let of = |e: &Expr| e.eval(&Nobody).number().unwrap_or(f64::NAN);
            all &= of(a) >= 0.0 || of(b).is_finite() && of(b).fract() == 0.0;
        }
        None
    });
    all
}
/// Solves an equation, an inequality, or several with ∧ and ∨ between them, for `x`.
pub fn solve(e: &Expr, x: &Expr) -> Result<Solved, Why> {
    let bases = doubtful(e, std::slice::from_ref(x));
    if bases.iter().any(|b| super::check::letters(b).is_empty()) {
        return Err(Why::Hard);
    }
    let s = solve_it(e, x, &bases)?;
    // Whole numbers for which a base is negative
    for n in -20i32..=20 {
        let at = |e: &Expr| super::check::with(e, x, &Expr::Num(f64::from(n)));
        if bases.iter().any(|b| at(b).eval(&Nobody).number().is_some_and(|v| v < 0.0)) && whole_powers(&at(e)) && close_to_true(&at(e)) {
            return Err(Why::Hard);
        }
    }
    Ok(s)
}
fn solve_it(e: &Expr, x: &Expr, bases: &[Expr]) -> Result<Solved, Why> {
    let v = unknown(x).ok_or(Why::Hard)?;
    // A letter for whole numbers that is not taken
    let names = super::check::letters(e);
    let k = ["k", "n", "m", "j", "p", "q", "t"].iter().map(|c| Expr::Letter((*c).into())).find(|c| !names.contains(c)).ok_or(Why::Hard)?;
    if names.iter().any(|n| n != x) {
        if super::letters::is_inequality(e) {
            return super::letters::inequality(e, x, v);
        }
        return with_letters(e, x, v, bases, &k);
    }
    if let Expr::Bin('≡', l, r) = e {
        return equation(l, r, x, v, &k);
    }
    let set = truth(e, v, None)?;
    let w = set.write(x, Some(&k)).ok_or(Why::Hard)?;
    Ok(Solved { e: w.unwrap_or(Expr::Bool(true)), k: set.step.is_some().then_some(k) })
}

/// Where a condition holds. With a range, only what is in it has to be right.
pub(super) fn truth(e: &Expr, v: K, range: Option<&(Frac, Frac)>) -> Result<Set, Why> {
    match e {
        Expr::Bin('∨', a, b) => {
            let (a, b) = (truth(a, v, range)?, truth(b, v, range)?);
            a.with(&b, |a, b| a || b).ok_or(Why::Hard)
        }
        Expr::Bin('∧', ..) => {
            let (mut todo, mut parts) = (vec![e], vec![]);
            while let Some(e) = todo.pop() {
                if let Expr::Bin('∧', a, b) = e { todo.extend([&**b, &**a]) } else { parts.push(e) }
            }
            // First what gives a range, like 0 ≤ x ≤ 2π. In it, sin(x) = 1/2 has only a few solutions.
            let mut set = Set { at: vec![], on: vec![], open: vec![true], step: None };
            let mut later = vec![];
            for p in parts {
                match truth(p, v, range) {
                    Ok(s) if s.step.is_none() => set = set.with(&s, |a, b| a && b).ok_or(Why::Hard)?,
                    r => later.push((p, r)),
                }
            }
            let ends = set.ends();
            for (p, r) in later {
                let s = match (&ends, r) {
                    _ if set.is_empty() => break,
                    (Some(r), _) => truth(p, v, Some(r))?,
                    (None, r) => r?,
                };
                set = set.with(&s, |a, b| a && b).ok_or(Why::Range)?;
            }
            Ok(set)
        }
        Expr::Bool(b) => Ok(Set { at: vec![], on: vec![], open: vec![*b], step: None }),
        Expr::Bin(o, l, r) => {
            let test = test_of(*o).ok_or(Why::Hard)?;
            // Where x < a depends on more than x.
            if super::check::letters(e).iter().any(|n| unknown(n) != Some(v)) {
                return Err(Why::Hard);
            }
            let mut rd = Reader::default();
            let mut read = || {
                let (a, b) = (rd.read(l)?, rd.read(r)?);
                a.sub(&b)
            };
            let Some(u) = read() else {
                return if rd.nowhere { truth(&Expr::Bool(false), v, None) } else { Err(Why::Hard) };
            };
            let set = match where_true(v, &rd.conds, &u, test, range, 0) {
                Some(s) => s,
                None => match by_parts(l, r, &u, &rd.conds, test, v, range) {
                    Some(s) => s,
                    None => return by_engine(l, r, &u, &rd.conds, test, v, range),
                },
            };
            if disagrees(&set, l, r, test, v, range) {
                return Err(Why::Mistake);
            }
            match range {
                Some((a, b)) => set.unrolled(a, b).ok_or(Why::Hard),
                None => Ok(set),
            }
        }
        _ => Err(Why::Hard),
    }
}
fn where_true(v: K, conds: &[Cond], u: &Frac, test: Test, range: Option<&(Frac, Frac)>, depth: u32) -> Option<Set> {
    if vanishes(u) {
        return if test.of(0) { region_in(v, conds, None, range) } else { Some(Set { at: vec![], on: vec![], open: vec![false], step: None }) };
    }
    if let Some(s) = region_in(v, conds, Some((u, test)), range) {
        return Some(s);
    }
    // |x| > x: where x is not negative, x > x, and −x > x elsewhere
    if depth > 3 {
        return None;
    }
    let (k, s) = u.kernels().into_iter().find_map(|k| match &*kernel(k) {
        Kernel::Abs(s) if has(k, v) => Some((k, s.clone())),
        _ => None,
    })?;
    let side = |s: &Sum, c: Cond| {
        let mut conds = conds.to_vec();
        conds.push(c);
        let w = u.map(&mut |j, e| if j == k { Some(Frac::sum(s.pow(e.n as u32)?)) } else { Frac::power_of(j, e) })?;
        where_true(v, &conds, &w, test, range, depth + 1)
    };
    side(&s, Cond::NonNeg(s.clone()))?.with(&side(&s.neg(), Cond::Pos(s.neg()))?, |a, b| a || b)
}
/// Where does the engine see it? This gives decimal numbers, like those of eˣ > 3x.
fn by_engine(l: &Expr, r: &Expr, u: &Frac, conds: &[Cond], test: Test, v: K, range: Option<&(Frac, Frac)>) -> Result<Set, Why> {
    let to = |e: &Expr| super::check::with(e, &name(v), &Expr::Var(0));
    let e = bin('-', to(l), to(r));
    let f = Fun::new(&e, &Nobody);
    let ends = match range {
        // A little more than the range, so that its ends lie in it
        Some((a, b)) => a.interval().zip(b.interval()).map(|(a, b)| {
            let more = 1e-3 * (b.hi - a.lo).max(1e-3 * a.mag().max(b.mag())).max(1e-3);
            (a.lo - more, b.hi + more)
        }),
        None => match with_doubt(|| bound(&f.tape, 0)).0 {
            None => return Err(Why::Range),
            Some(b) => Some((-b, b)),
        },
    };
    let Some((a, b)) = ends.filter(|(a, b)| a.abs().max(b.abs()) < 1e9) else { return Err(Why::Hard) };
    let key = [a.to_bits(), b.to_bits()];
    let s = seen_so_far(|s| s.signs.iter().find(|s| s.0 == e && s.1 == key).map(|s| s.2.clone())).unwrap_or_else(|| {
        let r = seen(&f, u, conds, v, a, b);
        seen_so_far(|s| s.signs.push((e, key, r.clone())));
        r
    });
    let Signs { at, on, open } = s.ok_or(Why::Hard)?;
    let of = |s: Vec<Option<i32>>| s.into_iter().map(|s| s.is_some_and(|s| test.of(s))).collect();
    let mut set = Set { at, on: of(on), open: of(open), step: None };
    set.tidy();
    Ok(set)
}
/// Where a sum is above 0 (which says nothing where it is 0 or has no value), and where it is 0
pub(super) struct Signed {
    more: Set,
    zero: Set,
}
/// Where a quotient has values, if its lower part is not 0, and the signs of both of its parts
pub(super) struct Parts {
    there: Set,
    n: Signed,
    d: Signed,
}
/// The quotient, its conditions, its letter and the range
pub(super) type PartsOf = (Frac, Vec<Cond>, K, Option<(Frac, Frac)>);
/// The sign of a product from those of its factors, each of which may be easy alone. Only where all of `conds` hold, it has to be
/// right.
fn signed(s: &Sum, conds: &[Cond], v: K, range: Option<&(Frac, Frac)>) -> Option<Signed> {
    let (c, list) = factors(s)?;
    let all = |b: bool| Set { at: vec![], on: vec![], open: vec![b], step: None };
    let mut out = Signed { more: all(c.sign() > 0), zero: all(false) };
    for (f, e) in list {
        let part = |t: Test| {
            let u = Frac::sum(f.clone());
            let set = where_true(v, &[], &u, t, range, 0).or_else(|| if conds.is_empty() { None } else { where_true(v, conds, &u, t, range, 0) }).or_else(|| by_engine(&neat(&u), &Expr::Num(0.0), &u, &[], t, v, range).ok())?;
            // Outside of a range, nothing is known.
            range.map_or_else(|| Some(set.clone()), |(a, b)| set.cut(a, b))
        };
        let above = |s: Signed| Some(Signed { more: s.zero.with(&s.zero, |z, _| !z)?, zero: s.zero });
        let one = match &f.0[..] {
            [(m, _)] if let [(k, Power::ONE)] = &m[..] => match &*kernel(*k) {
                Kernel::Abs(s) => above(signed(s, conds, v, range)?),
                Kernel::Root(_, s) => signed(s, conds, v, range),
                // x^π is 0 at 0, although it is written with a logarithm.
                Kernel::Exp(u) => {
                    let mut zero = all(false);
                    for (b, w) in super::write::bases(u).iter().filter(|b| depends(&b.0, v)) {
                        let (n, d) = (signed(&w.n, conds, v, range)?, signed(&w.d, conds, v, range)?);
                        let up = n.more.with(&d.more, |a, b| a == b)?.with(&n.zero.with(&d.zero, |a, b| a || b)?, |a, z| a && !z)?;
                        zero = zero.with(&signed(&b.n, conds, v, range)?.zero.with(&up, |a, b| a && b)?, |a, b| a || b)?;
                    }
                    Some(Signed { more: all(true), zero })
                }
                _ => None,
            },
            _ => None,
        };
        let one = match one {
            Some(s) => s,
            None => Signed { more: part(Test::More)?, zero: part(Test::Equal)? },
        };
        let one = if e.d == 1 && e.n % 2 == 0 { above(one)? } else { one };
        out = Signed { more: out.more.with(&one.more, |a, b| a == b)?, zero: out.zero.with(&one.zero, |a, b| a || b)? };
    }
    Some(out)
}
/// The sign of `l` − `r` at a place, from both sides as they are written
fn anew(l: &Expr, r: &Expr, v: K, p: &Frac) -> Option<i32> {
    let mut rd = Reader::default();
    let mut read = |e: &Expr| rd.read(&super::check::with(e, &name(v), &neat(p)));
    if is_rough(p) { None } else { sign_of(&read(l)?.sub(&read(r)?)?) }
}
/// The sign of a quotient from those of its factors. At π, the engine cannot tell the sign of
/// (2 cos³x + 4 cos²x + sin x − 2)/(cos x + 1)², but that of the upper part it can. And only so, a zero of x³ − eˣ that is known
/// by its digits is the same place for |x³ − eˣ| and its derivative.
fn by_parts(l: &Expr, r: &Expr, u: &Frac, conds: &[Cond], test: Test, v: K, range: Option<&(Frac, Frac)>) -> Option<Set> {
    let (key, left) = ((u.clone(), conds.to_vec(), v, range.cloned()), super::left());
    let p = match seen_so_far(|m| m.parts.iter().rev().find(|p| p.0 == key).map(|p| p.1.clone())) {
        Some(Ok(p)) => p,
        // With about as many steps, they are not found again.
        Some(Err(steps)) if left <= steps + steps / 4 => return None,
        _ => {
            let p = parts(u, conds, v, range).map(Rc::new);
            seen_so_far(|m| m.parts.push((key, p.clone().ok_or(left))));
            p?
        }
    };
    let Parts { there, n, d } = &*p;
    if vanishes(u) {
        let all = test.of(0);
        return there.with(there, |a, _| a && all);
    }
    let set = n.more.with(&d.more, |a, b| a == b)?.with(&n.zero, |more, zero| test.of(if zero { 0 } else if more { 1 } else { -1 }))?;
    let set = set.with(&d.zero, |a, z| a && !z)?.with(there, |a, b| a && b)?;
    // x^(π − 1) is 0 at 0, but as x^π/x it has no value there. So it is read again with this number.
    let mut lost = d.zero.with(there, |a, b| a && b)?;
    if lost.is_empty() {
        return Some(set);
    }
    if !lost.is_thin() || lost.step.is_some() {
        return None;
    }
    for (p, on) in lost.at.iter().zip(&mut lost.on).filter(|p| *p.1) {
        *on = test.of(anew(l, r, v, p)?);
    }
    set.with(&lost, |a, b| a || b)
}
fn parts(u: &Frac, conds: &[Cond], v: K, range: Option<&(Frac, Frac)>) -> Option<Parts> {
    let mut there = Set { at: vec![], on: vec![], open: vec![true], step: None };
    for (i, c) in conds.iter().enumerate() {
        let (Cond::NonZero(s) | Cond::NonNeg(s) | Cond::Pos(s)) = c else { return None };
        let s = signed(s, &conds[..i], v, range)?;
        let s = match c {
            Cond::NonZero(_) => s.zero.with(&s.zero, |z, _| !z),
            Cond::NonNeg(_) => s.more.with(&s.zero, |a, z| a || z),
            _ => s.more.with(&s.zero, |a, z| a && !z),
        };
        there = there.with(&s?, |a, b| a && b)?;
    }
    // If it is 0 everywhere, the parts do not matter.
    let of = |s: &Sum| if vanishes(u) { Some(Signed { more: there.clone(), zero: there.clone() }) } else { signed(s, conds, v, range) };
    let (n, d) = (of(&u.n)?, of(&u.d)?);
    Some(Parts { there, n, d })
}
fn seen(f: &Fun, u: &Frac, conds: &[Cond], v: K, from: f64, to: f64) -> Option<Signs> {
    let (s, t) = with_doubt(|| (spots(&f.tape, 0, from, to), tears(&f.tape, from, to, (to - from) * 1e-5))).0;
    let sure = |s: &Spot| s.sure || recognized(&u.n, v, conds, s.p.i).is_some_and(|c| is_single(&u.n, v, &c, s.p.i));
    if !s.all || s.flat || !t.crowds.is_empty() || s.list.len() + t.list.len() > 64 || !s.list.iter().all(sure) || !t.list.iter().all(|t| t.known()) {
        return None;
    }
    let mut exact = some(&u.n, v, 0).map_or(vec![], |s| s.0);
    // Where there is no value: also −√7 and √7 in ln(x)/(7 − x²)
    let edges = conds.iter().filter_map(|c| if let Cond::NonZero(s) | Cond::NonNeg(s) | Cond::Pos(s) = c { Some(s) } else { None });
    let edges: Vec<One> = [&u.d].into_iter().chain(edges).filter_map(|s| some(s, v, 0)).flat_map(|s| s.0).collect();
    exact.extend(edges);
    // Places from left to right, and the sign there
    let mut list: Vec<(I, Q, Option<i32>)> = s.list.iter().map(|s| (s.p.i, s.p.q, Some(0))).collect();
    for t in &t.list {
        let here = match t.here.lim {
            Lim::Undefined => None,
            Lim::At(v) if v.sign() != 0 => Some(v.sign()),
            Lim::At(v) if v.width() == 0.0 => Some(0),
            _ => return None,
        };
        if !list.iter().any(|p| p.0.lo <= t.p.i.hi && t.p.i.lo <= p.0.hi) {
            list.push((t.p.i, t.p.q, here));
        }
    }
    list.sort_by(|a, b| a.0.lo.total_cmp(&b.0.lo));
    if list.windows(2).any(|w| w[0].0.hi >= w[1].0.lo) {
        return None;
    }
    let mut set = Signs { at: vec![], on: vec![], open: vec![] };
    for i in 0..=list.len() {
        let x = match (i.checked_sub(1).and_then(|i| list.get(i)), list.get(i)) {
            (None, None) => 0.5 * (from + to),
            (None, Some(b)) => (b.0.lo - 1.0).max(0.5 * (b.0.lo + from.min(b.0.lo))),
            (Some(a), None) => (a.0.hi + 1.0).min(0.5 * (a.0.hi + to.max(a.0.hi))),
            (Some(a), Some(b)) => 0.5 * (a.0.hi + b.0.lo),
        };
        let (y, doubt) = with_doubt(|| f.on(Point::at(x), 0));
        set.open.push(match y {
            None if !doubt => None,
            Some((y, true)) if y.sign() != 0 => Some(y.sign()),
            _ => return None,
        });
        if let Some((p, q, on)) = list.get(i) {
            // Two exact places can be so close together that both could be this one. Then the next one from the left is taken.
            let mut known: Option<Frac> = None;
            for z in exact.iter().filter_map(|z| closest(z, *p).filter(|z| z.interval().is_some_and(|z| z.lo <= p.hi && p.lo <= z.hi))) {
                if set.at.last().map_or(Some(-1), |a| order(a, &z))? < 0 && known.as_ref().map_or(Some(-1), |k| order(&z, k))? < 0 {
                    known = Some(z);
                }
            }
            let at = match (known, Rat::of(*q)) {
                (_, Some(r)) => Frac::rat(r),
                (Some(z), _) => z,
                _ => recognized(&u.n, v, conds, *p).unwrap_or_else(|| rough(if *on == Some(0) { Some(&u.n) } else { None }, f, *p)),
            };
            if let Some(a) = set.at.last()
                && order(a, &at)? >= 0
            {
                return None;
            }
            set.at.push(at);
            set.on.push(*on);
        }
    }
    // 1/∛x² − 10⁹ is above 0 beside its pole and below 0 a little further: what is between them was too close to be seen.
    for t in &t.list {
        let Some(i) = list.iter().position(|p| p.0.lo <= t.p.i.hi && t.p.i.lo <= p.0.hi) else { continue };
        let differs = |s: &crate::limits::Side, open: Option<i32>| s.sure && match open {
            None => s.sign != 0,
            Some(o) => s.lim == Lim::Undefined || s.sign == -o,
        };
        if differs(&t.sides[0], set.open[i]) || differs(&t.sides[1], set.open[i + 1]) {
            return None;
        }
    }
    Some(set)
}
/// Is a sum surely 0 at a place? If the place is known only by its digits, it is a zero of what it was found with.
pub(super) fn is_zero_at(s: &Sum, v: K, p: &Frac) -> bool {
    let old: Vec<Sum> = seen_so_far(|m| m.places.iter().filter(|m| m.2 == *p && !m.0.is_zero()).map(|m| m.0.clone()).collect());
    old.iter().any(|o| s.div_exact(o).is_some()) || put(&Frac::sum(s.clone()), v, p).is_ok_and(|u| vanishes(&u))
}
/// A place that is known only by its digits, perhaps a zero of a formula. If the same formula, perhaps with another factor, was
/// 0 there before, it is the same place: between both, there is no room for two zeros.
fn rough(s: Option<&Sum>, f: &Fun, p: I) -> Frac {
    let s = s.map_or(Sum(vec![]), Sum::primitive);
    let single = |x: I| {
        let j = f.tape.jet(x, 2);
        j.def && j.der(1).is_finite() && !j.der(1).has(0.0)
    };
    let old = seen_so_far(|m| m.places.iter().find(|m| !s.is_zero() && m.1.lo <= p.hi && p.lo <= m.1.hi && (m.0 == s || m.0 == s.neg()) && single(m.1.or(p))).map(|m| m.2.clone()));
    old.unwrap_or_else(|| seen_so_far(|m| {
        let z = Frac::of(Kernel::Zero(vec![], m.places.len() as u32, [p.lo.to_bits(), p.hi.to_bits()]));
        m.places.push((s, p, z.clone()));
        z
    }))
}
/// The solution among those with steps between them that is closest to a place
fn closest(z: &One, i: I) -> Option<Frac> {
    let Some(t) = &z.step else { return Some(z.at.clone()) };
    let n = ((i.mid() - z.at.interval()?.mid()) / t.interval()?.mid()).round();
    z.at.add(&t.scale(&exact(n)?))
}
/// Does the engine find a number for which the answer is another one?
fn disagrees(set: &Set, l: &Expr, r: &Expr, test: Test, v: K, range: Option<&(Frac, Frac)>) -> bool {
    let to = |e: &Expr| super::check::with(e, &name(v), &Expr::Var(0));
    let e = bin('-', to(l), to(r));
    let f = Fun::new(&e, &Nobody);
    // Every place where the engine is sure to see 0 has to be there, and what is between two of them is looked at below.
    let (from, to) = range.and_then(|(a, b)| Some((a.interval()?.lo, b.interval()?.hi))).filter(|r| r.0.abs().max(r.1.abs()) < 1e9).unwrap_or((-10.0, 10.0));
    let key = [from.to_bits(), to.to_bits()];
    let zeros = seen_so_far(|s| s.spots.iter().find(|s| s.0 == e && s.1 == key).map(|s| s.2.clone())).unwrap_or_else(|| {
        let list = Rc::new(with_doubt(|| shared(4, || spots(&f.tape, 0, from, to))).0.list);
        seen_so_far(|s| s.spots.push((e, key, list.clone())));
        list
    });
    for p in zeros.iter().filter(|p| p.sure) {
        let edge = set.at.iter().zip(&set.on).find(|(at, _)| {
            let near = closest(&One { at: (*at).clone(), step: set.step.clone() }, p.p.i).and_then(|a| a.interval());
            near.is_some_and(|a| a.lo <= p.p.i.hi && p.p.i.lo <= a.hi)
        });
        let is = edge.map(|e| *e.1).or_else(|| set.has(&Frac::rat(exact(p.p.i.mid())?)));
        if is.is_some_and(|is| is != test.of(0)) {
            return true;
        }
    }
    let mut c = Chance(0x1234_5678_9abc_def1);
    let mut places: Vec<(Frac, Point)> = vec![];
    // Outside of a range, the set can be wrong.
    let mut add = |r: Rat| if r.q().known() {
        let p = Point::frac(r.q());
        if range.is_none() || p.i.lo >= from && p.i.hi <= to {
            places.push((Frac::rat(r), p));
        }
    };
    for i in 0..24 {
        if let Some(r) = Rat::of(c.fraction()) {
            add(r);
        }
        if range.is_some() && let Some(r) = exact(from + (to - from) * f64::from(2 * i + 1) / 48.0) {
            add(r);
        }
    }
    for w in zeros.windows(2) {
        if let Some(r) = exact((0.5 * (w[0].p.i.hi + w[1].p.i.lo) * 1024.0).round() / 1024.0) {
            add(r);
        }
    }
    for p in &set.at {
        if let Some(r) = p.as_rat() {
            add(r);
        }
        if let Some((a, b)) = p.interval().and_then(limits) {
            for d in [Rat::frac(1, 1000), Rat::frac(1, 10)] {
                add(Rat::whole(a.sub(&d).mul(&Rat::int(10_000)).floor()).div(&Rat::int(10_000)));
                add(Rat::whole(b.add(&d).mul(&Rat::int(10_000)).floor()).div(&Rat::int(10_000)));
            }
        }
    }
    places.iter().any(|(p, at)| {
        let (u, doubt) = with_doubt(|| f.on(*at, 0));
        let is = match u {
            None if !doubt => false,
            Some((u, true)) if u.sign() != 0 => test.of(u.sign()),
            Some((u, true)) if u.lo == 0.0 && u.hi == 0.0 => test.of(0),
            _ => return false,
        };
        set.has(p).is_some_and(|s| s != is)
    })
}

/// The solutions of an equation without other letters
fn equation(l: &Expr, r: &Expr, x: &Expr, v: K, k: &Expr) -> Result<Solved, Why> {
    let no = Solved { e: Expr::Bool(false), k: None };
    let mut rd = Reader::default();
    let mut read = || {
        let (a, b) = (rd.read(l)?, rd.read(r)?);
        a.sub(&b)
    };
    let u = match read() {
        None if rd.nowhere => return Ok(no),
        Some(u) if vanishes(&u) => {
            // True for every number with a value
            let set = region(v, &rd.conds, None);
            let e = match &set {
                Some(s) => s.write(x, Some(k)).ok_or(Why::Hard)?,
                None => all('∧', rd.conds.iter().map(cond).collect()),
            };
            return Ok(Solved { e: e.unwrap_or(Expr::Bool(true)), k: set.and_then(|s| s.step).map(|_| k.clone()) });
        }
        u => u,
    };
    let mut found = vec![];
    let mut whole = false;
    let mut read = || {
        let (list, all) = some(&u.as_ref()?.n, v, 0)?;
        whole = all;
        for z in list {
            let all: Vec<Frac> = rd.conds.iter().flat_map(|c| match c {
                Cond::NonZero(s) | Cond::NonNeg(s) | Cond::Pos(s) => vec![Frac::sum(s.clone())],
                Cond::Power(u, w) => vec![u.clone(), w.clone()],
            }).collect();
            let Some(parts) = lasting(&z, v, &all.iter().collect::<Vec<_>>()) else {
                whole = false;
                continue;
            };
            for z in parts {
                let below = &u.as_ref()?.d;
                match fits(&rd.conds, v, &z) {
                    // x^π = x² has the zero 0, but x^(π − 1) = 1 does not.
                    Some(true) if depends(&Frac::sum(below.clone()), v) && is_zero_at(below, v, &z.at) => match anew(l, r, v, &z.at) {
                        Some(0) if z.step.is_none() => found.push(z),
                        Some(_) if z.step.is_none() => {}
                        _ => whole = false,
                    },
                    Some(true) => found.push(z),
                    Some(false) => {}
                    None => whole = false,
                }
            }
        }
        Some(())
    };
    if read().is_none() {
        whole = false;
    }
    // |x| = x holds for whole parts of the axis.
    if !whole
        && let Some(u) = &u
        && let Some(s) = where_true(v, &rd.conds, u, Test::Equal, None, 0)
        && !disagrees(&s, l, r, Test::Equal, v, None)
    {
        let e = s.write(x, Some(k)).ok_or(Why::Hard)?;
        return Ok(Solved { e: e.unwrap_or(Expr::Bool(true)), k: s.step.map(|_| k.clone()) });
    }
    // Now the engine.
    let to = |e: &Expr| super::check::with(e, x, &Expr::Var(0));
    let f = Fun::new(&bin('-', to(l), to(r)), &Nobody);
    let far = with_doubt(|| bound(&f.tape, 0)).0;
    if !whole && far.is_none() {
        return Err(Why::Range);
    }
    let steps = found.iter().any(|z| z.step.is_some());
    let edge = far.unwrap_or_else(|| found.iter().filter_map(|z| Some(3.0 * z.step.as_ref()?.interval()?.mag())).fold(30.0, f64::max));
    let s = if edge < 1e9 { with_doubt(|| spots(&f.tape, 0, -edge, edge)).0 } else { Spots::default() };
    let near = |z: &One, i: I| -> bool {
        closest(z, i).and_then(|p| p.interval()).is_some_and(|p| p.lo <= i.hi + 1e-9 * (1.0 + i.mag()) && i.lo <= p.hi + 1e-9 * (1.0 + i.mag()))
    };
    if whole {
        let missed = s.list.iter().any(|p| p.sure && !found.iter().any(|z| near(z, p.p.i)));
        // Is the function surely not 0 at one of them, or is there one that the engine is sure not to have seen?
        let mut open = false;
        let wrong = found.iter().any(|z| {
            let Some(i) = z.at.interval() else { return false };
            let q = z.at.as_rat().map_or(Q::NONE, |r| r.q());
            let (y, doubt) = with_doubt(|| f.on(Point { i, q }, 0));
            let wrong = match y {
                None => !doubt,
                Some((y, sure)) => sure && !y.has(0.0) || s.all && far.is_some() && z.step.is_none() && !s.list.iter().any(|p| near(z, p.p.i)),
            };
            // A number that close to a gap, an end or a corner is taken for that place. But e⁻⁶⁰ − 5 is not −5, and only the
            // exact formula can tell.
            let torn = |t: &Tape| !tears(t, i.lo.next_down(), i.hi.next_up(), 0.0).list.is_empty();
            let close = || f.plain(i).is_some_and(|y| y.has(0.0));
            if wrong && !q.known() && (close() || torn(&f.tape) || torn(&f.derivative(1))) {
                open |= !u.as_ref().is_some_and(|u| put(u, v, &z.at).is_ok_and(|u| vanishes(&u)));
                return false;
            }
            wrong
        });
        // 0 to the power of something positive is 0, but the formula with a logarithm does not show it.
        if missed && rd.conds.iter().any(|c| matches!(c, Cond::Power(..))) {
            return Err(Why::Hard);
        }
        if missed || wrong || s.flat && s.all {
            return Err(Why::Mistake);
        }
        if open {
            return Err(Why::Hard);
        }
        return Ok(Solved { e: list(x, &found, Some(k)).ok_or(Why::Hard)?, k: steps.then(|| k.clone()) });
    }
    if s.flat || s.crowd || !s.all || s.list.len() > 64 {
        return Err(Why::Hard);
    }
    // Decimal numbers, but exact ones where they are known
    let (mut parts, mut exact): (Vec<Expr>, Vec<Frac>) = (vec![], vec![]);
    for p in &s.list {
        let same = |z: &&One| z.at.interval().is_some_and(|i| !i.and(p.p.i).is_empty());
        let z = found.iter().filter(|z| z.step.is_none()).find(same).or_else(|| found.iter().find(|z| near(z, p.p.i)));
        let at = match z {
            Some(z) if z.step.is_none() => Some(z.at.clone()),
            _ if p.p.q.known() && p.sure => Some(Frac::rat(Rat::of(p.p.q).ok_or(Why::Hard)?)),
            _ => u.as_ref().and_then(|u| recognized(&u.n, v, &rd.conds, p.p.i).filter(|c| p.sure || is_single(&u.n, v, c, p.p.i))),
        };
        if at.is_none() && !p.sure {
            // Only a place where the engine cannot tell. For x (arcsin(1/x) + x) this is 0, where there is no value at all.
            let no_zero = |d: i32| {
                let s = look(&f.tape, Place::Beside(p.p, d));
                s.sure && (s.lim == Lim::Undefined || s.sign != 0)
            };
            if p.p.q.known() && with_doubt(|| f.on(p.p, 0)) == (None, false) && no_zero(-1) && no_zero(1) {
                continue;
            }
            return Err(Why::Hard);
        }
        parts.push(at.as_ref().map_or_else(|| bin('≈', x.clone(), Expr::Near(p.p.i.known())), |z| written(x, z)));
        exact.extend(at);
    }
    // Each of them once, and all that are known exactly: else some are too close together.
    let twice = exact.iter().enumerate().any(|(i, a)| exact[..i].iter().any(|b| order(a, b).is_none_or(|o| o == 0)));
    if twice || found.iter().any(|z| z.step.is_none() && !exact.iter().any(|a| order(a, &z.at) == Some(0))) {
        return Err(Why::Hard);
    }
    Ok(Solved { e: all('∨', parts).unwrap_or(Expr::Bool(false)), k: None })
}
/// The zero of a sum that the engine has found in a narrow interval, as a formula: e for x ln(x) = e. It is one only if the
/// sum with it is exactly 0.
fn recognized(s: &Sum, v: K, conds: &[Cond], i: I) -> Option<Frac> {
    let short = |i: I| Some(Q::within(i)).filter(|q| q.known() && *q != Q::ZERO && q.d <= 12 && q.n.abs() <= 1000).and_then(Rat::of);
    let number = |e: Expr| Reader::default().read(&e);
    let (one, pi) = (Frac::int(1), number(Expr::Pi)?);
    let list = [
        short(i).map(Frac::rat),
        short(i.div(crate::interval::PI_I)).map(|q| pi.scale(&q)),
        short(i.div(crate::interval::E_I)).and_then(|q| Some(exp(&one, &[])?.scale(&q))),
        short(i.ln()).and_then(|q| exp(&Frac::rat(q), &[])),
        short(i.exp()).and_then(|q| ln(&Frac::rat(q))),
        short(i.powi(2)).and_then(|q| Some(root(2, &Frac::rat(q), &[])?.scale(&Rat::int(i64::from(i.sign()))))),
    ];
    list.into_iter().flatten().find(|c| {
        let mut r = Reader::default();
        c.interval().is_some_and(|c| !c.and(i.widened(1e-12)).is_empty())
            && into_sum(s, v, c, &mut r).is_some_and(|u| u.is_zero())
            && r.conds.is_empty()
            && fits(conds, v, &One { at: c.clone(), step: None }) == Some(true)
    })
}
/// Is there no other zero beside one that is known, but where the engine is not sure? If the first m − 1 derivatives are
/// exactly 0 there as well, and the next one is not 0 anywhere around it, then it is the only one: x = π for π − x = sin(x).
fn is_single(s: &Sum, v: K, at: &Frac, i: I) -> bool {
    let go = || {
        let mut d = Frac::sum(s.clone());
        for m in 1..=6 {
            d = super::derive::derive(&d, v)?;
            if put(&d, v, at).ok()?.is_zero() {
                continue;
            }
            // So close to it, the values are too small to be told from 0.
            let far = 2.0 * i.width() + 4.0 * 1e-15f64.powf(1.0 / f64::from(m)) * (1.0 + i.mag());
            let e = super::check::with(&Writer(&[]).frac(&d), &name(v), &Expr::Var(0));
            let j = Fun::new(&e, &Nobody).tape.jet(I { lo: i.lo - far, hi: i.hi + far }, 1);
            return Some(j.def && j.der(0).is_finite() && !j.der(0).has(0.0));
        }
        None
    };
    go().unwrap_or(false)
}
/// Is it `at` and a whole number of steps?
fn is_one_of(p: &Frac, at: &Frac, step: &Frac) -> bool {
    p.sub(at).and_then(|d| d.div(step)).and_then(|q| q.as_rat()).is_some_and(|q| q.is_whole())
}
/// x = 1, or x ≈ 1.32 if there is no short formula
fn written(x: &Expr, p: &Frac) -> Expr {
    bin(equals(p), x.clone(), neat(p))
}
fn list(x: &Expr, found: &[One], k: Option<&Expr>) -> Option<Expr> {
    let mut one: Vec<Frac> = vec![];
    for z in found.iter().filter(|z| z.step.is_none()) {
        let i = one.iter().position(|o| order(&z.at, o).is_some_and(|c| c < 0)).unwrap_or(one.len());
        one.insert(i, z.at.clone());
    }
    // π/2 + 2πk and −π/2 + 2πk are π/2 + πk.
    let mut steps: Vec<(Frac, Frac)> = found.iter().filter_map(|z| Some((z.at.clone(), z.step.clone()?))).collect();
    // 0 is one of kπ.
    one.retain(|p| !steps.iter().any(|s| is_one_of(p, &s.0, &s.1)));
    'again: loop {
        for i in 0..steps.len() {
            for j in 0..steps.len() {
                let (a, b) = (&steps[i], &steps[j]);
                let half = a.1.scale(&Rat::frac(1, 2));
                if i != j && a.1 == b.1 && b.0.sub(&a.0)? == half {
                    steps[i] = (near_zero(&a.0, &half)?, half);
                    steps.remove(j);
                    continue 'again;
                }
            }
        }
        break;
    }
    steps.sort_by(|a, b| order(&a.0, &b.0).unwrap_or(0).cmp(&0));
    let mut parts: Vec<Expr> = one.iter().map(|p| written(x, p)).collect();
    for (at, t) in &steps {
        let turn = turns(t, k?);
        let e = if at.is_zero() { turn } else { bin('+', neat(at), turn) };
        parts.push(bin(equals(at), x.clone(), e));
    }
    Some(all('∨', parts).unwrap_or(Expr::Bool(false)))
}
/// Do the conditions hold at a solution? They must be the same after every step.
fn fits(conds: &[Cond], v: K, z: &One) -> Option<bool> {
    let sign = |u: &Frac| match put(u, v, &z.at) {
        Ok(u) => sign_of(&u).map(Some),
        Err(true) => Some(None),
        Err(false) => None,
    };
    for c in conds {
        let (s, t) = match c {
            Cond::NonZero(s) => (s, Test::Not),
            Cond::NonNeg(s) => (s, Test::AtLeast),
            Cond::Pos(s) => (s, Test::More),
            Cond::Power(u, w) => {
                let (Some(a), Some(b)) = (sign(u)?, sign(w)?) else { return Some(false) };
                if a > 0 || a == 0 && b > 0 {
                    continue;
                }
                return Some(false);
            }
        };
        if !sign(&Frac::sum(s.clone()))?.is_some_and(|s| t.of(s)) {
            return Some(false);
        }
    }
    Some(true)
}

/// All solutions with their conditions. Those that all of them have are written once behind them. If one of `must` does
/// not hold, there can be other solutions; for the others, it only means that this solution is none.
pub fn together(mut parts: Vec<(Expr, Vec<Cond>)>, must: Vec<Cond>, assumed: &[Expr]) -> Expr {
    // x = ln((b − √(b² + 8))/2) is never a solution.
    parts.retain(|p| !is_impossible(&[&p.1[..], &must].concat()));
    let mut shared = must;
    if let Some(p) = parts.first() {
        let more: Vec<Cond> = p.1.iter().filter(|c| !shared.contains(c) && parts.iter().all(|p| p.1.contains(c))).cloned().collect();
        shared.extend(more);
    }
    let singly: Vec<(Expr, Vec<Cond>)> = parts.into_iter().map(|(e, c)| (e, c.into_iter().filter(|c| !shared.contains(c)).collect())).collect();
    // 0 ≤ a ≤ 2 behind one of them and a ≥ 5 behind the other: a ≥ 0 behind both is not said again.
    let of = |c: &Cond| letter(std::slice::from_ref(c));
    let mut twice: Vec<K> = shared.iter().filter_map(of).collect();
    twice.retain(|l| !singly.is_empty() && singly.iter().all(|p| p.1.iter().any(|c| of(c) == Some(*l)) && ranged(*l, &p.1, &shared).is_some()));
    let mut own: Vec<(Expr, Vec<Expr>)> = singly.into_iter().map(|(e, c)| (e, said(c, &shared))).collect();
    let mut last = said(shared.iter().filter(|c| of(c).is_none_or(|l| !twice.contains(&l))).cloned().collect(), &[]);
    // x = −√(a − 1) ∧ a ≥ 1 ∨ x = √(a − 1) ∧ a ≥ 1
    if let Some(c) = own.first().map(|p| p.1.clone())
        && !c.is_empty()
        && own.iter().all(|p| p.1 == c)
    {
        last = said(shared.clone(), &shared).into_iter().filter(|s| !c.contains(s)).collect();
        // What the others say already
        let letters = |e: &[Expr]| e.iter().flat_map(super::check::letters).collect::<Vec<_>>();
        let l = letters(&c);
        last.retain(|s| letters(std::slice::from_ref(s)).iter().any(|x| !l.contains(x)));
        last.extend(c);
        own.iter_mut().for_each(|p| p.1.clear());
    }
    let own = own.into_iter().map(|(e, c)| c.into_iter().fold(e, |a, b| bin('∧', a, b))).collect();
    let e = all('∨', own).unwrap_or(Expr::Bool(false));
    // a > 0, because a is the base of a power, but only if nothing else says so
    let new = |b: &Expr| {
        let mut rd = Reader::default();
        let known = rd.read(b).and_then(|u| rd.positive(&u)).is_some() && rd.conds.iter().all(|c| shared.contains(c));
        if known { None } else { Some(bin('>', b.clone(), Expr::Num(0.0))) }
    };
    let assumed: Vec<Expr> = assumed.iter().filter_map(new).filter(|a| !last.contains(a)).collect();
    only(all('∧', assumed.into_iter().chain(last).collect()), e)
}
/// Numbers for a letter that were left out, although the conditions of the solutions say something else: behind
/// x = (a − 1)/2, a ≤ −1 nobody sees that a = 0 was not looked at. With a ≠ 0 it can be seen.
fn left_out(parts: &[(Expr, Vec<Cond>)], must: &[Cond]) -> Option<Vec<(K, Frac)>> {
    let mut out: Vec<(K, Frac)> = vec![];
    for c in must.iter().filter(|_| !parts.is_empty()) {
        let (Cond::NonZero(u), own) = (c, std::slice::from_ref(c)) else { continue };
        let Some(l) = letter(own) else { continue };
        let Some(holes) = region(l, own, None).filter(|s| s.step.is_none()) else { continue };
        // ln(a) ≠ 0 leaves out a = 1, and a = 0 is no matter of it.
        for p in holes.at.into_iter().filter(|p| put(&Frac::sum(u.clone()), l, p).is_ok_and(|z| z.is_zero())) {
            // aˣ is a function only for a > 0, so nobody asks for a = 0.
            let asked: Vec<Cond> = must.iter().filter(|c| !matches!(c, Cond::NonZero(_)) && letter(std::slice::from_ref(c)) == Some(l)).cloned().collect();
            let mut seen = !asked.is_empty() && region(l, &asked, None).is_none_or(|s| s.has(&p) != Some(true));
            for (_, q) in parts {
                let all: Vec<Cond> = q.iter().chain(must).filter(|c| letter(std::slice::from_ref(c)) == Some(l)).cloned().collect();
                // Without a range, all of them are written as they are.
                let Some(s) = region(l, &all, None).filter(|s| s.step.is_none() && s.is_exact()) else {
                    seen = true;
                    break;
                };
                let mut hole = false;
                for (i, a) in s.at.iter().enumerate() {
                    hole |= order(a, &p)? == 0 && s.open[i] && s.open[i + 1];
                }
                seen |= hole;
            }
            if !seen && !out.iter().any(|o| o.0 == l && o.1 == p) {
                out.push((l, p));
            }
        }
    }
    Some(out)
}
/// a b > 0 says a ≠ 0 as well. But if nothing was said about a = 0, this must be seen: b/x² = a has the solution √(b/a), and
/// for a = b = 0 everything but 0 is one. `none` tells when there is surely no solution with something in the place of a letter.
fn hidden(parts: &[(Expr, Vec<Cond>)], must: &[Cond], turn: Option<K>, none: &dyn Fn(K, &Frac) -> Option<Vec<Expr>>) -> Vec<Expr> {
    let strong: Vec<Vec<Cond>> = parts.iter().map(|p| stronger([&p.1[..], must].concat(), &[])).collect();
    let is_swallowed = |u: &Sum| strong.iter().flatten().any(|c| matches!(c, Cond::Pos(q) if letter(std::slice::from_ref(c)).is_none() && q.div_exact(u).is_some()));
    let mut all: Vec<&Sum> = vec![];
    for c in must.iter().chain(parts.iter().flat_map(|p| &p.1)) {
        if let Cond::NonZero(u) = c && !all.contains(&u) && !turn.is_some_and(|t| depends(&Frac::sum(u.clone()), t)) {
            all.push(u);
        }
    }
    let (mut left, mut seen): (Vec<&Sum>, Vec<&Sum>) = all.into_iter().partition(|u| is_swallowed(u));
    // Only what is really written
    seen.retain(|u| strong.iter().all(|s| s.iter().any(|c| matches!(c, Cond::NonZero(q) if q == *u))));
    left.sort_by_key(|u| u.0.len());
    let mut out = vec![];
    for u in left {
        // The letter that is a number or a formula of the others then
        let zero = |l: &K| match &u.along(*l)[..] {
            [(Power::ONE, _)] => Some((*l, Frac::int(0))),
            [(e, a), (Power::ONE, b)] if e.n == 0 && b.as_rat().is_some() => Some((*l, Frac::sum(a.neg()).div(&Frac::sum(b.clone()))?)),
            _ => None,
        };
        let is_letter = |k: &K| matches!(&*kernel(*k), Kernel::Letter(_));
        let is_said = |(l, p): (K, Frac)| {
            // t = u is no case of its own if t ≠ 0 is said and there are only solutions for u = 0.
            let known: Vec<Sum> = seen.iter().filter_map(|s| Some(put(&Frac::sum((*s).clone()), l, &p).ok()?.n)).filter(|s| !s.is_zero()).collect();
            none(l, &p)?.iter().all(|w| match w {
                Expr::Bin('≠', a, b) => {
                    let mut rd = Reader::default();
                    let w = rd.read(a).and_then(|a| a.sub(&rd.read(b)?));
                    w.is_some_and(|w| known.iter().any(|s| s.div_exact(&w.n.primitive()).is_some()))
                }
                _ => false,
            }).then_some(())
        };
        if u.kernels().iter().filter(|k| is_letter(k)).find_map(zero).and_then(is_said).is_none() {
            out.push(cond(&Cond::NonZero(u.clone())));
            seen.push(u);
        }
    }
    out
}
/// k ≠ −5/12 says nothing about a whole number.
fn is_never_whole(c: &Cond, turn: K) -> bool {
    let Cond::NonZero(u) = c else { return false };
    matches!(&u.along(turn)[..], [(e, a), (Power::ONE, b)] if e.n == 0 && Frac::sum(a.clone()).div(&Frac::sum(b.clone())).and_then(|q| q.as_rat()).is_some_and(|q| !q.is_whole()))
}
/// Conditions that hold only for one number: −3a² ≥ 0 for a = 0
fn only_place(conds: &[Cond]) -> Option<(K, Frac)> {
    let l = letter(conds)?;
    let s = region(l, conds, None)?;
    if s.step.is_none() && s.at.len() == 1 && s.is_thin() { Some((l, s.at[0].clone())) } else { None }
}
/// Is there surely no number for one of the letters?
fn is_impossible(conds: &[Cond]) -> bool {
    let of = |c: &Cond| letter(std::slice::from_ref(c));
    if never(conds) {
        return true;
    }
    let mut done = vec![];
    conds.iter().filter_map(of).any(|l| {
        let first = !done.contains(&l);
        done.push(l);
        let own: Vec<Cond> = conds.iter().filter(|c| of(c) == Some(l)).cloned().collect();
        first && region(l, &own, None).is_some_and(|s| s.is_empty())
    })
}
/// The range of a letter from some conditions and what else is said about it
fn ranged(l: K, conds: &[Cond], others: &[Cond]) -> Option<Option<Expr>> {
    let full: Vec<Cond> = conds.iter().chain(others).filter(|c| letter(std::slice::from_ref(c)) == Some(l)).cloned().collect();
    region(l, &full, None).filter(|s| s.step.is_none() && s.is_exact()).and_then(|s| s.write(&name(l), None))
}
/// a − √b ≠ 0 and a + √b ≠ 0 is a² − b ≠ 0.
fn without_roots(conds: &mut Vec<Cond>) {
    let roots = |s: &Sum| s.kernels().iter().filter(|k| matches!(&*kernel(**k), Kernel::Root(..))).count();
    let found = |conds: &[Cond]| {
        let get = |i: usize| if let Cond::NonZero(p) = &conds[i] { Some(p).filter(|p| roots(p) > 0) } else { None };
        (0..conds.len()).filter_map(|i| Some((i, get(i)?))).find_map(|(i, p)| {
            (i + 1..conds.len()).filter_map(|j| Some((j, get(j)?))).find_map(|(j, q)| Some((i, j, p.mul(q).filter(|s| roots(s) == 0 && !s.is_zero())?)))
        })
    };
    while let Some((i, j, p)) = found(conds) {
        let Some((_, f)) = factors(&p) else { return };
        conds.remove(j);
        conds.remove(i);
        for (f, _) in f {
            let c = Cond::NonZero(f);
            if !conds.contains(&c) {
                conds.push(c);
            }
        }
    }
}
/// The same condition without factors whose sign is known from the others: a² b > 0 with a ≠ 0 is b > 0. None if there is no
/// such factor.
fn without_factors(p: &Sum, others: &[Cond]) -> Option<Sum> {
    // Several factors at once: a b (a² − b²) ≥ 0 with a² > b²
    if let Some(r) = others.iter().find_map(|c| if let Cond::Pos(q) = c { p.div_exact(q) } else { None }) {
        return Some(r);
    }
    let (c, f) = factors(p)?;
    let mut sign = c.sign();
    let mut left = Sum::one();
    let mut less = false;
    for (f, e) in f {
        let known = others.iter().find_map(|c| match c {
            Cond::NonZero(q) if q.primitive() == f.primitive() => Some(0),
            Cond::Pos(q) if q.primitive() == f.primitive() => Some(ratio_sign(q, &f)?),
            _ => None,
        });
        let n = match known {
            Some(s) if s != 0 && e.d == 1 => {
                sign *= if e.n % 2 == 0 { 1 } else { s };
                0
            }
            Some(0) if e.d == 1 => e.n % 2,
            _ => {
                let f = if e.d == 1 { f.pow(e.n as u32)? } else { Sum(vec![(vec![(f.0.first()?.0.first()?.0, e)], Rat::ONE)]) };
                left = left.times(&f)?;
                continue;
            }
        };
        less |= n != e.n;
        if n > 0 {
            left = left.times(&f)?;
        }
    }
    if less { Some(if sign < 0 { left.neg() } else { left }) } else { None }
}
/// The sign of p/q for two sums that differ only by a number
fn ratio_sign(p: &Sum, q: &Sum) -> Option<i32> {
    Some(p.0.last()?.1.sign() * q.0.last()?.1.sign())
}
/// a b ≥ 0, a ≠ 0 and b ≠ 0 is a b > 0, and a² b > 0 with a ≠ 0 is b > 0. The others are said somewhere else.
fn stronger(mut conds: Vec<Cond>, others: &[Cond]) -> Vec<Cond> {
    let others: Vec<Cond> = others.iter().filter(|c| !conds.contains(c)).cloned().collect();
    let others = if others.is_empty() { others } else { stronger(others, &[]) };
    // What one of them has become can help another one.
    for _ in 0..4 {
        let next = stronger_once(conds.clone(), &others);
        if next == conds {
            break;
        }
        conds = next;
    }
    conds
}
fn stronger_once(mut conds: Vec<Cond>, others: &[Cond]) -> Vec<Cond> {
    without_roots(&mut conds);
    let all: Vec<Cond> = conds.iter().chain(others).cloned().collect();
    conds = conds.into_iter().flat_map(|c| without_waves(&c, &all).unwrap_or_else(|| vec![c])).collect();
    let mut i = 0;
    while i < conds.len() {
        let c = conds.remove(i);
        let own = conds.len();
        conds.extend(others.iter().cloned());
        let new = match &c {
            Cond::Pos(p) => without_factors(p, &conds).map(Cond::Pos),
            Cond::NonNeg(p) => without_factors(p, &conds).map(Cond::NonNeg),
            _ => None,
        };
        let c = new.unwrap_or(c);
        // a b² ≥ 0 says nothing new after a ≥ 0.
        let follows = |p: &Sum| conds.iter().any(|d| matches!(d, Cond::NonNeg(q) | Cond::Pos(q) if p.div_exact(q).is_some_and(|r| surely(&r, &conds).at_least_0())));
        let known = match &c {
            Cond::NonNeg(p) if follows(p) => true,
            Cond::Pos(p) | Cond::NonNeg(p) => p.as_rat().is_some_and(|r| r.sign() > 0),
            // m² + c² is not 0 if m is not.
            Cond::NonZero(p) => matches!(surely(p, &conds), Sign::Pos | Sign::Neg),
            Cond::Power(..) => false,
        };
        conds.truncate(own);
        if !known {
            conds.insert(i, c);
            i += 1;
        }
    }
    let alike = |p: &Sum, q: &Sum| p.primitive() == q.primitive();
    for i in 0..conds.len() {
        let (Cond::NonNeg(p) | Cond::Pos(p)) = &conds[i] else { continue };
        let Some((_, f)) = factors(p) else { continue };
        let zero = |f: &Sum| conds.iter().any(|c| matches!(c, Cond::NonZero(q) if alike(q, f)));
        if f.iter().all(|f| zero(&f.0)) {
            conds[i] = Cond::Pos(p.clone());
        }
    }
    let above: Vec<Sum> = conds.iter().filter_map(|c| if let Cond::Pos(p) = c { Some(factors(p)?.1) } else { None }).flatten().map(|f| f.0).collect();
    conds.retain(|c| !matches!(c, Cond::NonZero(q) if above.iter().any(|f| alike(f, q))));
    conds
}
/// Between −π/2 and π/2, sin(u) has the sign of u, and cos(u) is not negative.
fn without_waves(c: &Cond, conds: &[Cond]) -> Option<Vec<Cond>> {
    let (Cond::NonZero(p) | Cond::NonNeg(p) | Cond::Pos(p)) = c else { return None };
    let [(m, r)] = &p.0[..] else { return None };
    let (&[(k, Power::ONE)], 1) = (&m[..], r.sign()) else { return None };
    let k = kernel(k);
    let Kernel::Fn(f @ (Func::Sin | Func::Cos), a) = &*k else { return None };
    let (u, half) = (&a[0], pi().scale(&Rat::frac(1, 2)));
    let side = |s: &Frac| Some(surely(&s.n.mul(&s.d)?, conds));
    let (a, b) = (side(&half.sub(u)?)?, side(&half.add(u)?)?);
    if !a.at_least_0() || !b.at_least_0() {
        return None;
    }
    if *f == Func::Cos {
        return (matches!(c, Cond::NonNeg(_)) || (a, b) == (Sign::Pos, Sign::Pos)).then(Vec::new);
    }
    let mut rd = Reader::default();
    match c {
        Cond::NonZero(_) => rd.nonzero(u)?,
        Cond::NonNeg(_) => rd.not_negative(u)?,
        _ => rd.positive(u)?,
    }
    Some(rd.conds)
}
/// Conditions for one letter as its range: −1 ≤ a ≤ 1 for a² ≤ 1. The others hold as well: without a > 0, nothing can
/// be said about ln(a) ≠ 0.
pub(super) fn said(mut conds: Vec<Cond>, others: &[Cond]) -> Vec<Expr> {
    let mut out = vec![];
    conds = stronger(conds, others);
    while !conds.is_empty() {
        let l = letter(&conds[..1]);
        let (same, rest): (Vec<Cond>, Vec<Cond>) = conds.into_iter().partition(|c| l.is_some() && letter(std::slice::from_ref(c)) == l);
        conds = rest;
        let Some(l) = l else {
            out.push(cond(&conds.remove(0)));
            continue;
        };
        match ranged(l, &same, others) {
            Some(r) => out.extend(r),
            None => out.extend(same.iter().map(cond)),
        }
    }
    out
}
/// a x = b: x = b/a, a ≠ 0
fn with_letters(e: &Expr, x: &Expr, v: K, bases: &[Expr], k: &Expr) -> Result<Solved, Why> {
    let turn = unknown(k);
    let mut turns = false;
    let Expr::Bin('≡', l, r) = e else { return Err(Why::Hard) };
    let mut rd = Reader::default();
    let mut go = || -> Option<Expr> {
        let (a, b) = (rd.read(l)?, rd.read(r)?);
        let u = a.sub(&b)?;
        let mut parts: Vec<(Expr, Vec<Cond>)> = vec![];
        let mut places: Vec<Frac> = vec![];
        let base = rd.conds.clone();
        // 0 · a · x = 0
        if super::deep::vanishes(&u) {
            return (base.is_empty() && bases.is_empty()).then_some(Expr::Bool(true));
        }
        let mut extra = vec![];
        // The factors of the difference, or one step after the other until x is alone
        let mut all_ways = || -> Option<Vec<Way>> {
            let mut out = vec![];
            for (f, _) in factors(&u.n)?.1 {
                if depends(&Frac::sum(f.clone()), v) {
                    out.extend(formulas(&f, v, turn, 0)?);
                } else {
                    // a·x = 0 says nothing about x if a = 0.
                    rd.nonzero(&Frac::sum(f))?;
                    extra.extend(rd.conds.iter().filter(|c| !base.contains(c)).cloned());
                }
            }
            Some(out)
        };
        let ways = match all_ways() {
            Some(w) => w,
            None if rd.nowhere => return None,
            None => {
                extra.clear();
                super::letters::rearranged(l, r, x)?
            }
        };
        {
            for Way { at, mut conds, e: short } in ways {
                turns |= turn.is_some_and(|k| depends(&at, k));
                conds.retain(|c| !turn.is_some_and(|k| is_never_whole(c, k)));
                extra.extend(conds.iter().filter(|c| matches!(c, Cond::NonZero(_))).cloned());
                let mut rd = Reader { conds: conds.clone(), nowhere: false };
                // Everything that must hold for the original, with the solution in it
                let mut keep = true;
                for c in &base {
                    let ok = match c {
                        Cond::NonZero(s) => into_sum(s, v, &at, &mut rd).map(|u| turn.and_then(|t| unturned(&u, t)).unwrap_or(u)).and_then(|u| if turn.is_some_and(|t| in_front(&u, t)) { Some(()) } else { rd.nonzero(&u) }),
                        Cond::NonNeg(s) => into_sum(s, v, &at, &mut rd).and_then(|u| rd.not_negative(&u)),
                        Cond::Pos(s) => into_sum(s, v, &at, &mut rd).and_then(|u| rd.positive(&u)),
                        // aˣ = 8 needs a > 0.
                        Cond::Power(a, _) if !depends(a, v) => rd.positive(a),
                        // For xᵃ only x > 0 is looked at, and this is said with the solution.
                        Cond::Power(a, _) => {
                            let u = a.n.mul(&a.d).and_then(|s| into_sum(&s, v, &at, &mut rd));
                            u.and_then(|u| rd.positive(&u))
                        }
                    };
                    if ok.is_none() {
                        if !rd.nowhere {
                            return None;
                        }
                        keep = false;
                    }
                }
                if !keep {
                    continue;
                }
                let mut all_conds = conds;
                for c in rd.conds {
                    if !all_conds.contains(&c) && !turn.is_some_and(|k| is_never_whole(&c, k)) {
                        all_conds.push(c);
                    }
                }
                if places.iter().zip(&parts).any(|(p, q)| *p == at && q.1 == all_conds) {
                    continue;
                }
                places.push(at.clone());
                let e = turn.and_then(|t| in_turns(&at, t, k, &all_conds)).unwrap_or_else(|| short_form(&at, &all_conds));
                let e = short.filter(|s| cost(s) <= cost(&e)).unwrap_or(e);
                parts.push((bin(equals(&at), x.clone(), e), all_conds));
            }
        }
        // x = b for a ≥ 0 and x = b for a ≤ 0
        let mut i = 0;
        while i < parts.len() {
            let split = |p: &Cond, q: &Cond| match (p, q) {
                (Cond::NonNeg(p), Cond::NonNeg(q) | Cond::Pos(q)) | (Cond::Pos(p), Cond::NonNeg(q)) => *p == q.neg(),
                _ => false,
            };
            let other = (i + 1..parts.len()).find_map(|j| {
                let (p, q) = (&parts[i], &parts[j]);
                let own: Vec<&Cond> = p.1.iter().filter(|c| !q.1.contains(c)).collect();
                let theirs: Vec<&Cond> = q.1.iter().filter(|c| !p.1.contains(c)).collect();
                (p.0 == q.0 && own.len() == 1 && theirs.len() == 1 && split(own[0], theirs[0])).then(|| (j, own[0].clone()))
            });
            match other {
                Some((j, c)) => {
                    parts.remove(j);
                    places.remove(j);
                    parts[i].1.retain(|d| *d != c);
                }
                None => i += 1,
            }
        }
        // x = −a/2, but only for a = 0: then x = a says it already.
        for i in (0..parts.len()).rev() {
            let Some((l, p)) = only_place(&parts[i].1) else { continue };
            let here = |at: &Frac| put(at, l, &p).ok();
            let Some(z) = here(&places[i]) else { continue };
            let again = |j: usize| j != i && here(&places[j]).is_some_and(|w| w == z) && region(l, &parts[j].1, None).is_some_and(|s| s.has(&p) == Some(true));
            if (0..parts.len()).any(again) {
                parts.remove(i);
                places.remove(i);
            }
        }
        // a is one of a + kπ.
        if let Some(t) = turn {
            let rows: Vec<(Frac, Frac, Vec<Cond>)> = places.iter().zip(&parts).filter_map(|(p, q)| match &p.n.along(t)[..] {
                [(z, a), (Power::ONE, b)] if z.n == 0 => {
                    let d = Frac::sum(p.d.clone());
                    Some((Frac::sum(a.clone()).div(&d)?, Frac::sum(b.clone()).div(&d)?, q.1.clone()))
                }
                [(Power::ONE, b)] => Some((Frac::int(0), Frac::sum(b.clone()).div(&Frac::sum(p.d.clone()))?, q.1.clone())),
                _ => None,
            }).collect();
            let mut at = places.iter();
            parts.retain(|q| at.next().is_none_or(|p| depends(p, t) || !rows.iter().any(|r| r.2 == q.1 && is_one_of(p, &r.0, &r.1))));
        }
        // aˣ = −1 has no solution for a > 0, but x = 1 is one for a = −1.
        let mut must: Vec<Cond> = vec![];
        extra.into_iter().for_each(|c| if !must.contains(&c) { must.push(c) });
        assumed(e, std::slice::from_ref(x), &mut must)?;
        // x^a = 2 has two solutions if a = 2, so it is said that only the positive ones are looked for.
        if parts.is_empty() && !bases.is_empty() {
            return None;
        }
        parts.retain(|p| !is_impossible(&[&p.1[..], &must].concat()));
        // Not x and the k of x = 2kπ
        let own = super::check::letters(e);
        let others: Vec<(K, Frac)> = left_out(&parts, &must)?.into_iter().filter(|o| o.0 != v && own.contains(&name(o.0))).collect();
        let mut more = vec![];
        for (l, p) in &others {
            let a = name(*l);
            let s = solve(&super::check::with(e, &a, &neat(p)), x).ok()?;
            if s.k.as_ref().is_some_and(|n| n != k) {
                return None;
            }
            turns |= s.k.is_some();
            let mut all = vec![bin('≡', a, neat(p))];
            match s.e {
                Expr::Bool(false) => continue,
                Expr::Cmd(_, _, v) if v.last() == Some(&Expr::Bool(false)) => continue,
                Expr::Bool(true) => {}
                Expr::Cmd(_, _, v) => all.extend(v.into_iter().rev()),
                e => all.push(e),
            }
            more.push((super::simplify::all('∧', all)?, vec![]));
        }
        if !more.is_empty() {
            let here = |c: &Cond| letter(std::slice::from_ref(c)).is_some_and(|l| others.iter().any(|o| o.0 == l));
            let (own, rest): (Vec<Cond>, Vec<Cond>) = must.into_iter().partition(here);
            must = rest;
            parts.iter_mut().for_each(|p| own.iter().for_each(|c| if !p.1.contains(c) { p.1.push(c.clone()) }));
            parts.extend(more);
        }
        let none = |l: K, p: &Frac| match solve(&super::check::with(e, &name(l), &Writer(&[]).frac(p)), x).ok()?.e {
            Expr::Bool(false) => Some(vec![]),
            Expr::Cmd(_, _, v) if v.last() == Some(&Expr::Bool(false)) => {
                let (mut out, mut left) = (vec![], vec![v[0].clone()]);
                while let Some(e) = left.pop() {
                    if let Expr::Bin('∧', a, b) = e { left.extend([*a, *b]) } else { out.push(e) }
                }
                Some(out)
            }
            _ => None,
        };
        let unseen = hidden(&parts, &must, turn, &none);
        let e = together(parts, must, bases);
        let (first, e) = match e {
            Expr::Cmd(crate::ops::Op::If, _, mut v) if v.len() == 2 => (Some(v.remove(0)), v.remove(0)),
            e => (None, e),
        };
        Some(only(all('∧', unseen.into_iter().chain(first).collect()), e))
    };
    match go() {
        Some(e) => Ok(Solved { e, k: turns.then(|| k.clone()) }),
        // √(aˣ) = −1 has no solution, as long as aˣ is a function.
        None if rd.nowhere && bases.is_empty() => {
            let mut must = vec![];
            assumed(e, std::slice::from_ref(x), &mut must).ok_or(Why::Hard)?;
            Ok(Solved { e: together(vec![], must, &[]), k: None })
        }
        None => Err(Why::Hard),
    }
}
/// sin(2kπ + a) is sin(a), and sin(kπ + a) is sin(a) or −sin(a).
fn unturned(u: &Frac, turn: K) -> Option<Frac> {
    let one = u.n.0.len() == 1;
    u.map(&mut |k, e| match &*kernel(k) {
        Kernel::Fn(f @ (Func::Sin | Func::Cos), w) if has(k, turn) => {
            let c = w[0].n.along(turn);
            let (rest, b) = match &c[..] {
                [(z, a), (Power::ONE, b)] if z.n == 0 => (a.clone(), b),
                [(Power::ONE, b)] => (Sum::zero(), b),
                _ => return None,
            };
            let d = Frac::sum(w[0].d.clone());
            let n = Frac::sum(b.clone()).div(&d)?.div(&pi())?.as_rat().filter(|r| r.is_whole())?;
            if !one && !n.mul(&Rat::frac(1, 2)).is_whole() {
                return None;
            }
            let mut rd = Reader::default();
            super::deep::deep(&rd.apply(*f, &[Frac::sum(rest).div(&d)?])?, &[])?.pow(e.n.try_into().ok()?)
        }
        _ => Frac::power_of(k, e),
    })
}
/// cos(arctan(a) + kπ) is never 0.
fn in_front(u: &Frac, turn: K) -> bool {
    let [(m, _)] = &u.n.0[..] else { return false };
    let &[(k, _)] = &m[..] else { return false };
    let Kernel::Fn(Func::Cos, w) = &*kernel(k) else { return false };
    let c = w[0].n.along(turn);
    let ([(e0, a), (Power::ONE, b)], Some(d)) = (&c[..], w[0].d.as_rat()) else { return false };
    let one = |r: &Rat| r.is_one() || r.neg().is_one();
    let arc = matches!(&a.0[..], [(m, r)] if m.len() == 1 && m[0].1 == Power::ONE && one(&r.div(&d)) && matches!(&*kernel(m[0].0), Kernel::Fn(Func::Atan, _)));
    let half = Frac::sum(b.clone()).div(&Frac::rat(d)).and_then(|b| b.div(&pi())).and_then(|r| r.as_rat()).is_some_and(|r| r.is_whole());
    e0.n == 0 && arc && half
}
pub(super) fn short_form(u: &Frac, conds: &[Cond]) -> Expr {
    // With a b² ≤ b², a ≠ 1 and b ≠ 0, |a − 1| is 1 − a.
    let conds = &[conds, &stronger(conds.to_vec(), &[])].concat();
    let mut v = forms(u, conds);
    v.insert(0, Writer(conds).frac(u));
    v.into_iter().min_by_key(cost).unwrap_or(Expr::Num(0.0))
}
/// arcsin(a) + 2kπ
fn in_turns(at: &Frac, turn: K, k: &Expr, conds: &[Cond]) -> Option<Expr> {
    let c = at.n.along(turn);
    let [(e0, a), (Power::ONE, b)] = &c[..] else { return None };
    let step = Frac::sum(b.clone()).div(&Frac::sum(at.d.clone()))?;
    if e0.n != 0 || !step.is_fixed() {
        return None;
    }
    let a = Frac::sum(a.clone()).div(&Frac::sum(at.d.clone()))?;
    Some(if a.is_zero() { turns(&step, k) } else { bin('+', short_form(&a, conds), turns(&step, k)) })
}
/// A solution as a formula with other letters, when it is one, and perhaps a shorter way to write it
#[derive(Clone)]
pub struct Way {
    pub at: Frac,
    pub conds: Vec<Cond>,
    pub e: Option<Expr>,
}
/// The solutions of c₀ + c₁·yⁿ + c₂·y²ⁿ = 0 for yⁿ, with n
type Powers = (i64, Vec<(Frac, Vec<Cond>)>);
fn of_powers(c: &[(Power, Frac)]) -> Option<Powers> {
    let mut rd = Reader::default();
    let g = c.iter().filter(|c| c.0.n != 0).try_fold(0, |g, (e, _)| (e.d == 1).then(|| gcd(g, e.n)))?;
    if g < 1 {
        return None;
    }
    // A factor that is only a power
    if let [_] = c {
        return Some((1, vec![(Frac::int(0), vec![])]));
    }
    if c.first()?.0.n != 0 {
        return None;
    }
    let at = |n: i64| c.iter().find(|c| c.0 == Power::int(n * g)).map_or(Frac::int(0), |c| c.1.clone());
    let list = match c.last()?.0.n / g {
        1 => {
            rd.nonzero(&at(1))?;
            vec![at(0).neg().div(&at(1))?]
        }
        2 => {
            let a = at(2);
            rd.nonzero(&a)?;
            let d = at(1).pow(2)?.sub(&a.mul(&at(0))?.scale(&Rat::int(4)))?;
            let two = a.scale(&Rat::int(2));
            // x² + ax + a² = 0 has a solution only if −3a² is 0.
            let one = surely(&d.n.mul(&d.d)?, &rd.conds) == Sign::NonPos;
            rd.not_negative(&d)?;
            if one {
                return Some((g, vec![(at(1).neg().div(&two)?, rd.conds)]));
            }
            let r = root(2, &d, &rd.conds)?;
            vec![at(1).neg().sub(&r)?.div(&two)?, at(1).neg().add(&r)?.div(&two)?]
        }
        _ => return None,
    };
    Some((g, list.into_iter().map(|u| (u, rd.conds.clone())).collect()))
}
/// No solution, but only for a ≠ 0: a²x² + √a = 0 is right for every x if a = 0. With a condition that never holds, this
/// is not shown as a solution, and still a ≠ 0 is said.
pub(super) fn no_way(conds: &[Cond]) -> Option<Way> {
    let never = Cond::Pos(Sum::rat(Rat::int(-1)));
    conds.iter().any(|c| matches!(c, Cond::NonZero(_))).then(|| Way { at: Frac::int(0), conds: conds.iter().cloned().chain([never]).collect(), e: None })
}
/// Is one of the conditions never true?
pub(super) fn never(conds: &[Cond]) -> bool {
    conds.iter().any(|c| matches!(c, Cond::Pos(p) if p.as_rat().is_some_and(|r| r.sign() <= 0)))
}
/// The solutions for y itself
fn of_roots((g, list): Powers) -> Option<Vec<Way>> {
    let single = list.len() == 1;
    let mut out: Vec<Way> = vec![];
    for (u, conds) in list {
        if g == 1 {
            out.push(Way { at: u, conds, e: None });
            continue;
        }
        let mut rd = Reader { conds, nowhere: false };
        // x² = −a² has a solution only for a = 0.
        let none = g % 2 == 0 && surely(&u.n.mul(&u.d)?, &rd.conds) == Sign::NonPos;
        if g % 2 == 0 && rd.not_negative(&u).is_none() {
            if rd.nowhere {
                // a x² + 1 = 0 has no solution for a = 0 either.
                if !(single && matches!(surely(&u.n, &[]), Sign::Pos | Sign::Neg)) {
                    out.extend(no_way(&rd.conds));
                }
                continue;
            }
            return None;
        }
        if none {
            out.push(Way { at: Frac::int(0), conds: rd.conds, e: None });
            continue;
        }
        let r = root(g as u32, &u, &rd.conds)?;
        // √(E/m) is shorter than √(Em)/|m|, but √a/2 is better than √(a/4).
        let e = (single && u.d.as_rat().is_none()).then(|| Writer(&rd.conds).frac(&u)).filter(|e| matches!(e, Expr::Bin('/', ..))).map(|e| match g {
            2 => Expr::Fn(Func::Sqrt, vec![e]),
            3 => Expr::Fn(Func::Cbrt, vec![e]),
            n => Expr::Fn(Func::Root, vec![Expr::Num(n as f64), e]),
        });
        if g % 2 == 0 {
            out.push(Way { at: r.neg(), conds: rd.conds.clone(), e: e.clone().map(|e| Expr::Neg(Box::new(e))) });
        }
        out.push(Way { at: r, conds: rd.conds, e });
    }
    Some(out)
}
fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}
/// b·sin(u) − a·cos(u) as b·tan(u) − a
fn tangent(f: &Sum, a: K, b: K) -> Option<(K, Sum)> {
    let (s, c, u) = match (&*kernel(a), &*kernel(b)) {
        (Kernel::Fn(Func::Sin, u), Kernel::Fn(Func::Cos, w)) if u == w => (a, b, u.clone()),
        (Kernel::Fn(Func::Cos, u), Kernel::Fn(Func::Sin, w)) if u == w => (b, a, u.clone()),
        _ => return None,
    };
    let t = number_of(Kernel::Fn(Func::Tan, u));
    let up = |m: &Mono, k: K| m.iter().find(|p| p.0 == k).map_or(Power::int(0), |p| p.1);
    let mut all = None;
    let mut out = Sum(vec![]);
    for (m, r) in &f.0 {
        let n = up(m, s).add(up(m, c))?;
        if *all.get_or_insert(n) != n {
            return None;
        }
        let rest = Sum(vec![(m.iter().filter(|p| p.0 != s && p.0 != c).copied().collect(), r.clone())]);
        out = out.add(&rest.mul(&Frac::power_of(t, up(m, s))?.n)?);
    }
    Some((t, out))
}
/// Adds all solutions of u = 0, or a condition that there are none
fn solutions_of(u: &Frac, conds: &[Cond], v: K, turn: Option<K>, depth: u32, out: &mut Vec<Way>) -> Option<()> {
    let mut rd = Reader { conds: conds.to_vec(), nowhere: false };
    let (with, without): (Vec<_>, Vec<_>) = factors(&u.n)?.1.into_iter().partition(|f| depends(&Frac::sum(f.0.clone()), v));
    for (f, _) in &without {
        rd.nonzero(&Frac::sum(f.clone()))?;
    }
    // If nothing of the unknown is left, this is 0 for some letters and all numbers. So this is no solution, but it says
    // for which letters there are others.
    if with.is_empty() && !without.iter().all(|f| f.0.is_fixed()) {
        out.extend(no_way(&rd.conds));
    }
    for (f, _) in &with {
        for mut w in formulas(f, v, turn, depth + 1)? {
            let more = std::mem::replace(&mut w.conds, rd.conds.clone());
            w.conds.extend(more.into_iter().filter(|c| !rd.conds.contains(c)));
            out.push(w);
        }
    }
    Some(())
}
/// A √s + B = 0 is A² s = B², where A and B do not have the same sign.
fn by_square(f: &Sum, k: K, s: &Sum, v: K, turn: Option<K>, depth: u32) -> Option<Vec<Way>> {
    let (p, q) = match &f.along(k)[..] {
        [(z, q), (Power::ONE, p)] if z.n == 0 => (p.clone(), q.clone()),
        _ => return None,
    };
    let mut all = vec![];
    solutions_of(&Frac::sum(p.mul(&p)?.mul(s)?.sub(&q.mul(&q)?)), &[], v, turn, depth, &mut all)?;
    let mut out = vec![];
    for w in all {
        if never(&w.conds) {
            out.push(w);
            continue;
        }
        let mut rd = Reader { conds: w.conds.clone(), nowhere: false };
        let mut fits = || {
            let (p, q) = (into_sum(&p, v, &w.at, &mut rd)?, into_sum(&q, v, &w.at, &mut rd)?);
            rd.not_same_sign(&p, &q)
        };
        match fits() {
            Some(()) => out.push(Way { conds: rd.conds, ..w }),
            None if rd.nowhere => out.extend(no_way(&w.conds)),
            None => return None,
        }
    }
    Some(out)
}
/// |x − a| = |x − b|, aˣ = bˣ and √(x + a) = x
fn two_kinds(f: &Sum, a: K, b: K, v: K, turn: Option<K>, depth: u32) -> Option<Vec<Way>> {
    let mut out: Vec<Way> = vec![];
    let mut add = |u: &Frac, conds: &[Cond]| solutions_of(u, conds, v, turn, depth, &mut out);
    let coef = |k: K| {
        let p = f.along(k);
        match &p[..] {
            [(z, _), (Power::ONE, c)] if z.n == 0 => Some(Frac::sum(c.clone())),
            [(Power::ONE, c)] => Some(Frac::sum(c.clone())),
            _ => None,
        }
    };
    match (&*kernel(a), &*kernel(b)) {
        (Kernel::Abs(p), Kernel::Abs(q)) if f.0.len() == 2 => {
            let r = coef(b)?.div(&coef(a)?)?.neg();
            if surely(&r.n.mul(&r.d)?, &[]) != Sign::Pos {
                return None;
            }
            let (p, q) = (Frac::sum(p.clone()), Frac::sum(q.clone()).mul(&r)?);
            add(&p.sub(&q)?, &[])?;
            add(&p.add(&q)?, &[])?;
        }
        // a²ˣ = bˣ⁺¹ is 2x·ln(a) = (x + 1)·ln(b).
        (Kernel::Exp(_), Kernel::Exp(_)) if let [s, t] = &f.0[..] => {
            let mut rd = Reader::default();
            for base in [a, b].iter().flat_map(|k| bases_of(&Sum::kernel(*k))) {
                if depends(&base, v) {
                    return None;
                }
                rd.positive(&base)?;
            }
            let side = |t: &(Mono, Rat)| {
                let (mut up, mut c) = (Frac::int(0), Frac::rat(t.1.clone()));
                for (k, e) in &t.0 {
                    match &*kernel(*k) {
                        Kernel::Exp(u) if [a, b].contains(k) => up = up.add(&u.scale(&e.rat()))?,
                        // ln(a³) = 3·ln(a)
                        _ if surely(&Sum::kernel(*k), &rd.conds) == Sign::Pos => up = up.add(&ln(&Frac::power_of(*k, Power::ONE)?)?.scale(&e.rat()))?,
                        _ => c = c.mul(&Frac::power_of(*k, *e)?)?,
                    }
                }
                Some((up, c))
            };
            let ((p, c), (q, d)) = (side(s)?, side(t)?);
            let r = d.div(&c)?.neg();
            if rd.positive(&r).is_none() {
                return rd.nowhere.then(|| no_way(&rd.conds).into_iter().collect());
            }
            add(&p.sub(&q)?.sub(&ln(&r)?)?, &rd.conds)?;
        }
        (Kernel::Root(n, s), _) if b == v && s.along(v).last().is_some_and(|c| c.0 == Power::ONE) => return with_root(f, a, *n, s, v, turn, depth),
        (_, Kernel::Root(n, s)) if a == v && s.along(v).last().is_some_and(|c| c.0 == Power::ONE) => return with_root(f, b, *n, s, v, turn, depth),
        (Kernel::Root(2, s), _) => return by_square(f, a, s, v, turn, depth),
        (_, Kernel::Root(2, s)) => return by_square(f, b, s, v, turn, depth),
        _ => return None,
    }
    Some(out)
}
/// √(x + a) = x with t for the root: t = t² − a
fn with_root(f: &Sum, k: K, n: u32, s: &Sum, v: K, turn: Option<K>, depth: u32) -> Option<Vec<Way>> {
    let (b, a) = match &s.along(v)[..] {
        [(z, b), (Power::ONE, a)] if z.n == 0 => (Frac::sum(b.clone()), Frac::sum(a.clone())),
        [(Power::ONE, a)] => (Frac::int(0), Frac::sum(a.clone())),
        _ => return None,
    };
    if depends(&a, v) || depends(&b, v) {
        return None;
    }
    let mut rd = Reader::default();
    rd.nonzero(&a)?;
    let t = number_of(Kernel::Letter(format!("\u{3}{depth}").into()));
    let back = Frac::of(kernel(t).as_ref().clone()).pow(n as i32)?.sub(&b)?.div(&a)?;
    let g = Frac::sum(f.clone()).map(&mut |j, e| if j == k { Frac::power_of(t, e) } else { Frac::power_of(j, e) })?;
    let g = put(&g, v, &back).ok()?;
    let mut out = vec![];
    for (f, _) in factors(&g.n)?.1.into_iter().filter(|f| depends(&Frac::sum(f.0.clone()), t)) {
        for w in formulas(&f, t, turn, depth + 1)? {
            let mut r = Reader { conds: rd.conds.clone(), nowhere: false };
            w.conds.iter().for_each(|c| if !r.conds.contains(c) { r.conds.push(c.clone()) });
            if n % 2 == 0 && r.not_negative(&w.at).is_none() {
                if r.nowhere {
                    out.extend(no_way(&r.conds));
                    continue;
                }
                return None;
            }
            out.push(Way { at: put(&back, t, &w.at).ok()?, conds: r.conds, e: None });
        }
    }
    Some(out)
}
/// The solutions of f = 0 as formulas with other letters, and when they are some. `turn` stands for whole numbers.
pub fn formulas(f: &Sum, v: K, turn: Option<K>, depth: u32) -> Option<Vec<Way>> {
    spend(100)?;
    if depth > 8 {
        return None;
    }
    let ks: Vec<K> = f.kernels().into_iter().filter(|k| has(*k, v)).collect();
    let (k, f) = match ks[..] {
        [k] => (k, f.clone()),
        [a, b] => match tangent(f, a, b) {
            Some(t) => t,
            None => return two_kinds(f, a, b, v, turn, depth),
        },
        // x, |x| and a root
        [_, _, _] => {
            let k = *ks.iter().find(|k| matches!(&*kernel(**k), Kernel::Root(2, _)))?;
            let Kernel::Root(_, s) = &*kernel(k) else { return None };
            let plain = |k: K| k == v || matches!(&*kernel(k), Kernel::Abs(s) if *s == Sum::kernel(v));
            return if ks.iter().all(|j| *j == k || plain(*j)) { by_square(f, k, s, v, turn, depth) } else { None };
        }
        _ => return None,
    };
    let c: Vec<(Power, Frac)> = f.along(k).into_iter().map(|(e, c)| (e, Frac::sum(c))).collect();
    let (mut n, mut list) = of_powers(&c)?;
    if k == v {
        return of_roots((n, list));
    }
    // a²ˣ = 3 is 2x·ln(a) = ln(3), and cos²(x) = a is x = ±arccos(√a) + kπ.
    let squared = n == 2 && matches!(&*kernel(k), Kernel::Fn(Func::Sin | Func::Cos, _));
    let times = if matches!(&*kernel(k), Kernel::Exp(_)) { std::mem::replace(&mut n, 1) } else { 1 };
    if !squared && n > 1 {
        list = of_roots((n, list))?.into_iter().map(|w| (w.at, w.conds)).collect();
    }
    let mut out: Vec<Way> = vec![];
    for (c, conds) in list {
        let mut rd = Reader { conds, nowhere: false };
        // What is inside, and what it has to be
        let mut left = turn;
        let mut inner = || -> Option<(Frac, Vec<Frac>)> {
            // sin(x) = sin(a) is x = a + 2kπ or x = π − a + 2kπ.
            let of = |s: &Sum, g: Func| match &s.0[..] {
                [(m, r)] if r.is_one() && let [(j, Power::ONE)] = m[..] && let Kernel::Fn(h, w) = &*kernel(j) && *h == g => Some(w.clone()),
                _ => None,
            };
            if let Kernel::Fn(g @ (Func::Sin | Func::Cos | Func::Tan), u) = &*kernel(k)
                && !squared
                && let Some(w) = if *g == Func::Tan { of(&c.n, Func::Sin).filter(|w| of(&c.d, Func::Cos).as_ref() == Some(w)) } else { of(&c.n, *g).filter(|_| c.d.is_one()) }
            {
                let n = Frac::of(kernel(turn?).as_ref().clone()).mul(&pi())?;
                left = None;
                let (a, two) = (&w[0], n.scale(&Rat::int(2)));
                return Some((u[0].clone(), match g {
                    Func::Sin => vec![a.add(&two)?, pi().sub(a)?.add(&two)?],
                    Func::Cos => vec![a.neg().add(&two)?, a.add(&two)?],
                    _ => vec![a.add(&n)?],
                }));
            }
            Some(match &*kernel(k) {
                // x² to the power of a is 0 for x = 0 and a > 0, but aˣ is never 0.
                Kernel::Exp(_) if c.is_zero() && let bases @ [_, ..] = &bases_of(&Sum::kernel(k))[..] => {
                    if !bases.iter().any(|b| depends(b, v)) {
                        bases.iter().try_for_each(|b| rd.positive(b))?;
                        rd.nowhere = true;
                    }
                    return None;
                }
                Kernel::Exp(u) => {
                    rd.positive(&c)?;
                    (u.scale(&Rat::int(times)), vec![ln(&c)?])
                }
                Kernel::Root(n, s) => {
                    if n % 2 == 0 {
                        rd.not_negative(&c)?;
                    }
                    (Frac::sum(s.clone()), vec![c.pow(*n as i32)?])
                }
                Kernel::Abs(s) => {
                    rd.not_negative(&c)?;
                    (Frac::sum(s.clone()), if c.is_zero() { vec![c.clone()] } else { vec![c.neg(), c.clone()] })
                }
                Kernel::Fn(Func::Ln, u) => (u[0].clone(), vec![exp(&c, &rd.conds)?]),
                Kernel::Fn(g @ (Func::Sin | Func::Cos | Func::Tan), u) => {
                    let n = Frac::of(kernel(turn?).as_ref().clone());
                    // Another row inside of it would need another letter.
                    left = None;
                    let at = if c.is_fixed() {
                        // sin(u) = 1 has one row of solutions, sin(u) = 1/2 has two.
                        let w = number_of(Kernel::Letter("\u{2}".into()));
                        let wave = Frac::of(Kernel::Fn(*g, vec![Frac::of(kernel(w).as_ref().clone())])).pow(if squared { 2 } else { 1 })?;
                        let (list, true) = some(&wave.sub(&c)?.n, w, 0)? else { return None };
                        list.into_iter().map(|z| z.at.add(&n.mul(&z.step?)?)).collect::<Option<_>>()?
                    } else if squared {
                        rd.not_negative(&c)?;
                        rd.not_negative(&Frac::int(1).sub(&c)?)?;
                        let a = Frac::of(Kernel::Fn(if *g == Func::Sin { Func::Asin } else { Func::Acos }, vec![root(2, &c, &rd.conds)?]));
                        let half = n.mul(&pi())?;
                        vec![a.neg().add(&half)?, a.add(&half)?]
                    } else {
                        let full = n.mul(&pi().scale(&Rat::int(2)))?;
                        match g {
                            Func::Tan => vec![rd.apply(Func::Atan, std::slice::from_ref(&c))?.add(&n.mul(&pi())?)?],
                            Func::Sin => {
                                let a = rd.apply(Func::Asin, std::slice::from_ref(&c))?;
                                vec![a.add(&full)?, pi().sub(&a)?.add(&full)?]
                            }
                            _ => {
                                let a = rd.apply(Func::Acos, std::slice::from_ref(&c))?;
                                vec![a.neg().add(&full)?, a.add(&full)?]
                            }
                        }
                    };
                    (u[0].clone(), at)
                }
                _ => return None,
            })
        };
        let Some((u, all)) = inner() else {
            if rd.nowhere {
                out.extend(no_way(&rd.conds));
                continue;
            }
            return None;
        };
        for a in all {
            let (with, without): (Vec<_>, Vec<_>) = factors(&u.sub(&a)?.n)?.1.into_iter().partition(|f| depends(&Frac::sum(f.0.clone()), v));
            // x·ln(a) = 0 is x = 0, but only if a is not 1.
            let mut rd = Reader { conds: rd.conds.clone(), nowhere: false };
            without.iter().try_for_each(|f| rd.nonzero(&Frac::sum(f.0.clone())))?;
            let before = out.len();
            for (f, _) in &with {
                for mut w in formulas(f, v, left, depth + 1)? {
                    let more = std::mem::replace(&mut w.conds, rd.conds.clone());
                    for c in more {
                        if !w.conds.contains(&c) {
                            w.conds.push(c);
                        }
                    }
                    out.push(w);
                }
            }
            if out.len() == before && !without.is_empty() {
                return None;
            }
        }
    }
    Some(out)
}
