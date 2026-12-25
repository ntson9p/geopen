//! Equations, inequalities and systems. The solutions come from algebra; the engine for graphs, which can prove that
//! there are no others, looks at each of them.

use super::check::{Chance, Nobody};
use super::deep::vanishes;
use super::form::*;
use super::int::Rat;
use super::read::*;
use super::simplify::{all, bin, cond, name, neat, turns};
use super::spend;
use super::write::Writer;
use super::zeros::*;
use crate::calculus::{Spots, bound, spots};
use crate::expr::Expr;
use crate::function::{Fun, with_doubt};
use crate::interval::I;
use crate::graph::tears;
use crate::limits::{Lim, Point};
use crate::rational::Q;

/// What was found
#[derive(Clone, Debug, PartialEq)]
pub struct Solved {
    /// Conditions like x = 1 ∨ x = 2, `false` if there is no solution, `true` if everything is one
    pub e: Expr,
    /// Is it known that there are no other solutions?
    pub all: bool,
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

fn test_of(op: char) -> Option<Test> {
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

/// Solves an equation, an inequality, or several with ∧ and ∨ between them, for `x`.
pub fn solve(e: &Expr, x: &Expr) -> Result<Solved, Why> {
    let v = unknown(x).ok_or(Why::Hard)?;
    // A letter for whole numbers that is not taken
    let names = super::check::letters(e);
    let k = ["k", "n", "m", "j", "p", "q", "t"].iter().map(|c| Expr::Letter((*c).into())).find(|c| !names.contains(c)).ok_or(Why::Hard)?;
    if names.iter().any(|n| n != x) {
        return with_letters(e, x, v);
    }
    if let Expr::Bin('≡', l, r) = e {
        return equation(l, r, x, v, &k);
    }
    let set = truth(e, v)?;
    let w = set.write(x, Some(&k)).ok_or(Why::Hard)?;
    Ok(Solved { e: w.unwrap_or(Expr::Bool(true)), all: true, k: set.step.is_some().then_some(k) })
}

/// Where a condition holds
fn truth(e: &Expr, v: K) -> Result<Set, Why> {
    match e {
        Expr::Bin(o @ ('∧' | '∨'), a, b) => {
            let (a, b) = (truth(a, v)?, truth(b, v)?);
            a.with(&b, |a, b| if *o == '∧' { a && b } else { a || b }).ok_or(Why::Hard)
        }
        Expr::Bool(b) => Ok(Set { at: vec![], on: vec![], open: vec![*b], step: None }),
        Expr::Bin(o, l, r) => {
            let test = test_of(*o).ok_or(Why::Hard)?;
            let mut rd = Reader::default();
            let mut read = || {
                let (a, b) = (rd.read(l)?, rd.read(r)?);
                a.sub(&b)
            };
            let Some(u) = read() else {
                return if rd.nowhere { truth(&Expr::Bool(false), v) } else { Err(Why::Hard) };
            };
            let set = match where_true(v, &rd.conds, &u, test, 0) {
                Some(s) => s,
                None => return by_engine(l, r, &u, test, v).ok_or(Why::Hard),
            };
            if disagrees(&set, l, r, test, v) { Err(Why::Mistake) } else { Ok(set) }
        }
        _ => Err(Why::Hard),
    }
}
fn where_true(v: K, conds: &[Cond], u: &Frac, test: Test, depth: u32) -> Option<Set> {
    if vanishes(u) {
        return if test.of(0) { region(v, conds, None) } else { Some(Set { at: vec![], on: vec![], open: vec![false], step: None }) };
    }
    if let Some(s) = region(v, conds, Some((u, test))) {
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
        where_true(v, &conds, &w, test, depth + 1)
    };
    side(&s, Cond::NonNeg(s.clone()))?.with(&side(&s.neg(), Cond::Pos(s.neg()))?, |a, b| a || b)
}
/// Where does the engine see it? This gives decimal numbers, like those of eˣ > 3x.
fn by_engine(l: &Expr, r: &Expr, u: &Frac, test: Test, v: K) -> Option<Set> {
    let to = |e: &Expr| super::check::with(e, &name(v), &Expr::Var(0));
    let f = Fun::new(&bin('-', to(l), to(r)), &Nobody);
    let far = with_doubt(|| bound(&f.tape, 0)).0.filter(|b| *b < 1e9)?;
    let (s, t) = with_doubt(|| (spots(&f.tape, 0, -far, far), tears(&f.tape, -far, far, 0.0))).0;
    if !s.all || s.flat || !t.crowds.is_empty() || s.list.len() + t.list.len() > 64 || !s.list.iter().all(|s| s.sure) || !t.list.iter().all(|t| t.known()) {
        return None;
    }
    let exact = some(&u.n, v, 0).map_or(vec![], |s| s.0);
    // Places from left to right, and whether it is true there
    let mut list: Vec<(I, Q, bool)> = s.list.iter().map(|s| (s.p.i, s.p.q, test.of(0))).collect();
    for t in &t.list {
        let here = match t.here.lim {
            Lim::Undefined => false,
            Lim::At(v) if v.sign() != 0 => test.of(v.sign()),
            Lim::At(v) if v.width() == 0.0 => test.of(0),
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
    let mut set = Set { at: vec![], on: vec![], open: vec![], step: None };
    for i in 0..=list.len() {
        let x = match (i.checked_sub(1).and_then(|i| list.get(i)), list.get(i)) {
            (None, None) => 0.0,
            (None, Some(b)) => b.0.lo - 1.0,
            (Some(a), None) => a.0.hi + 1.0,
            (Some(a), Some(b)) => 0.5 * (a.0.hi + b.0.lo),
        };
        let (y, doubt) = with_doubt(|| f.on(Point::at(x), 0));
        set.open.push(match y {
            None if !doubt => false,
            Some((y, true)) if y.sign() != 0 => test.of(y.sign()),
            _ => return None,
        });
        if let Some((p, q, on)) = list.get(i) {
            let known = exact.iter().find(|z| z.step.is_none() && z.at.interval().is_some_and(|z| z.lo <= p.hi && p.lo <= z.hi));
            set.at.push(match (known, Rat::of(*q)) {
                (_, Some(r)) => Frac::rat(r),
                (Some(z), _) => z.at.clone(),
                _ => Frac::of(Kernel::Zero(vec![], i as u32, [p.lo.to_bits(), p.hi.to_bits()])),
            });
            set.on.push(*on);
        }
    }
    set.tidy();
    Some(set)
}
/// Does the engine find a number for which the answer is another one?
fn disagrees(set: &Set, l: &Expr, r: &Expr, test: Test, v: K) -> bool {
    let to = |e: &Expr| super::check::with(e, &name(v), &Expr::Var(0));
    let f = Fun::new(&bin('-', to(l), to(r)), &Nobody);
    let mut c = Chance(0x1234_5678_9abc_def1);
    let mut places: Vec<(Frac, Point)> = vec![];
    let mut add = |r: Rat| if r.q().known() { places.push((Frac::rat(r.clone()), Point::frac(r.q()))) };
    for _ in 0..24 {
        if let Some(r) = Rat::of(c.fraction()) {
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
    let no = Solved { e: Expr::Bool(false), all: true, k: None };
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
            return Ok(Solved { e: e.unwrap_or(Expr::Bool(true)), all: true, k: set.and_then(|s| s.step).map(|_| k.clone()) });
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
                match fits(&rd.conds, v, &z) {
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
        && let Some(s) = where_true(v, &rd.conds, u, Test::Equal, 0)
        && !disagrees(&s, l, r, Test::Equal, v)
    {
        let e = s.write(x, Some(k)).ok_or(Why::Hard)?;
        return Ok(Solved { e: e.unwrap_or(Expr::Bool(true)), all: true, k: s.step.map(|_| k.clone()) });
    }
    // Now the engine.
    let to = |e: &Expr| super::check::with(e, x, &Expr::Var(0));
    let f = Fun::new(&bin('-', to(l), to(r)), &Nobody);
    let far = with_doubt(|| bound(&f.tape, 0)).0;
    let steps = found.iter().any(|z| z.step.is_some());
    let edge = far.unwrap_or_else(|| found.iter().filter_map(|z| Some(3.0 * z.step.as_ref()?.interval()?.mag())).fold(30.0, f64::max));
    let s = if edge < 1e9 { with_doubt(|| spots(&f.tape, 0, -edge, edge)).0 } else { Spots::default() };
    let near = |z: &One, i: I| -> bool {
        // The solution closest to the middle of it
        let n = match &z.step {
            None => 0.0,
            Some(t) => match (z.at.interval(), t.interval()) {
                (Some(a), Some(t)) => ((i.mid() - a.mid()) / t.mid()).round(),
                _ => return false,
            },
        };
        let p = z.step.as_ref().map_or(Some(z.at.clone()), |t| z.at.add(&t.scale(&exact(n)?)));
        p.and_then(|p| p.interval()).is_some_and(|p| p.lo <= i.hi + 1e-9 * (1.0 + i.mag()) && i.lo <= p.hi + 1e-9 * (1.0 + i.mag()))
    };
    if whole {
        let missed = s.list.iter().any(|p| p.sure && !found.iter().any(|z| near(z, p.p.i)));
        // Is the function surely not 0 at one of them, or is there one that the engine is sure not to have seen?
        let wrong = found.iter().any(|z| {
            let Some(i) = z.at.interval() else { return false };
            let q = z.at.as_rat().map_or(Q::NONE, |r| r.q());
            let (u, doubt) = with_doubt(|| f.on(Point { i, q }, 0));
            match u {
                None => !doubt,
                Some((u, sure)) => sure && !u.has(0.0) || s.all && far.is_some() && z.step.is_none() && !s.list.iter().any(|p| near(z, p.p.i)),
            }
        });
        if missed || wrong || s.flat {
            return Err(Why::Mistake);
        }
        return Ok(Solved { e: list(x, &found, Some(k)).ok_or(Why::Hard)?, all: true, k: steps.then(|| k.clone()) });
    }
    if far.is_none() || s.flat || s.crowd || s.list.len() > 64 {
        return Err(if far.is_none() { Why::Range } else { Why::Hard });
    }
    // Decimal numbers, but exact ones where they are known
    let mut parts = vec![];
    for p in &s.list {
        let z = found.iter().find(|z| near(z, p.p.i));
        parts.push(match z {
            Some(z) if z.step.is_none() => written(x, &z.at),
            _ if p.p.q.known() && p.sure => bin('≡', x.clone(), super::write::rat(&Rat::of(p.p.q).ok_or(Why::Hard)?)),
            _ => bin('≈', x.clone(), Expr::Near(p.p.i.best())),
        });
    }
    Ok(Solved { e: all('∨', parts).unwrap_or(Expr::Bool(false)), all: s.all, k: None })
}
/// x = 1, or x ≈ 1.32 if there is no short formula
fn written(x: &Expr, p: &Frac) -> Expr {
    bin(if is_rough(p) { '≈' } else { '≡' }, x.clone(), neat(p))
}
fn list(x: &Expr, found: &[One], k: Option<&Expr>) -> Option<Expr> {
    let mut one: Vec<Frac> = vec![];
    for z in found.iter().filter(|z| z.step.is_none()) {
        let i = one.iter().position(|o| order(&z.at, o).is_some_and(|c| c < 0)).unwrap_or(one.len());
        one.insert(i, z.at.clone());
    }
    let mut parts: Vec<Expr> = one.iter().map(|p| written(x, p)).collect();
    // π/2 + 2πk and −π/2 + 2πk are π/2 + πk.
    let mut steps: Vec<(Frac, Frac)> = found.iter().filter_map(|z| Some((z.at.clone(), z.step.clone()?))).collect();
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
    for (at, t) in &steps {
        let turn = turns(t, k?);
        let e = if at.is_zero() { turn } else { bin('+', neat(at), turn) };
        parts.push(bin('≡', x.clone(), e));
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

/// a x = b: x = b/a, a ≠ 0
fn with_letters(e: &Expr, x: &Expr, v: K) -> Result<Solved, Why> {
    let Expr::Bin('≡', l, r) = e else { return Err(Why::Hard) };
    let mut rd = Reader::default();
    let mut go = || -> Option<Expr> {
        let (a, b) = (rd.read(l)?, rd.read(r)?);
        let u = a.sub(&b)?;
        let mut parts: Vec<Expr> = vec![];
        let base = rd.conds.clone();
        for (f, _) in factors(&u.n)?.1 {
            if !depends(&Frac::sum(f.clone()), v) {
                // 0 = 0 for some values of the other letters
                continue;
            }
            for (at, conds) in formulas(&f, v, 0)? {
                let mut rd = Reader { conds: vec![], nowhere: false };
                // Everything that must hold for the original, with the solution in it
                let mut keep = true;
                for c in &base {
                    let ok = match c {
                        Cond::NonZero(s) => into_sum(s, v, &at, &mut rd).and_then(|u| rd.nonzero(&u)),
                        Cond::NonNeg(s) => into_sum(s, v, &at, &mut rd).and_then(|u| rd.not_negative(&u)),
                        Cond::Pos(s) => into_sum(s, v, &at, &mut rd).and_then(|u| rd.positive(&u)),
                        Cond::Power(..) => None,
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
                    if !all_conds.contains(&c) {
                        all_conds.push(c);
                    }
                }
                let e = Writer(&all_conds).frac(&at);
                let e = bin('≡', x.clone(), e);
                parts.push(all_conds.iter().map(cond).fold(e, |a, b| bin('∧', a, b)));
            }
        }
        Some(all('∨', parts).unwrap_or(Expr::Bool(false)))
    };
    match go() {
        Some(e) => Ok(Solved { e, all: true, k: None }),
        None if rd.nowhere => Ok(Solved { e: Expr::Bool(false), all: true, k: None }),
        None => Err(Why::Hard),
    }
}
/// The solutions of f = 0 as formulas with other letters, and when they are some
fn formulas(f: &Sum, v: K, depth: u32) -> Option<Vec<(Frac, Vec<Cond>)>> {
    spend(100)?;
    if depth > 8 {
        return None;
    }
    let ks: Vec<K> = f.kernels().into_iter().filter(|k| has(*k, v)).collect();
    let [k] = ks[..] else { return None };
    let c: Vec<(Power, Frac)> = f.along(k).into_iter().map(|(e, c)| (e, Frac::sum(c))).collect();
    let mut rd = Reader::default();
    let list: Vec<Frac> = match &c[..] {
        [(e0, a), (e1, b)] if e0.n == 0 && e1.d == 1 => {
            rd.nonzero(b)?;
            let r = a.neg().div(b)?;
            let n = e1.n as u32;
            if n == 1 {
                vec![r]
            } else {
                if n % 2 == 0 {
                    rd.not_negative(&r)?;
                }
                let r = root(n, &r, &rd.conds)?;
                if n % 2 == 0 { vec![r.neg(), r] } else { vec![r] }
            }
        }
        [.., (e, a)] if *e == Power::int(2) => {
            let at = |n| c.iter().find(|c| c.0 == Power::int(n)).map_or(Frac::int(0), |c| c.1.clone());
            rd.nonzero(a)?;
            let d = at(1).pow(2)?.sub(&a.mul(&at(0))?.scale(&Rat::int(4)))?;
            rd.not_negative(&d)?;
            let r = root(2, &d, &rd.conds)?;
            let two = a.scale(&Rat::int(2));
            vec![at(1).neg().sub(&r)?.div(&two)?, at(1).neg().add(&r)?.div(&two)?]
        }
        _ => return None,
    };
    if k == v {
        return Some(list.into_iter().map(|p| (p, rd.conds.clone())).collect());
    }
    let mut out = vec![];
    for c in list {
        let mut rd = Reader { conds: rd.conds.clone(), nowhere: false };
        let (u, a) = match &*kernel(k) {
            Kernel::Exp(u) => {
                rd.positive(&c)?;
                (u.clone(), ln(&c)?)
            }
            Kernel::Root(n, s) => {
                if n % 2 == 0 {
                    rd.not_negative(&c)?;
                }
                (Frac::sum(s.clone()), c.pow(*n as i32)?)
            }
            Kernel::Fn(crate::expr::Func::Ln, u) => (u[0].clone(), exp(&c, &rd.conds)?),
            _ => return None,
        };
        for (f, _) in factors(&u.sub(&a)?.n)?.1.iter().filter(|f| depends(&Frac::sum(f.0.clone()), v)) {
            for (p, more) in formulas(f, v, depth + 1)? {
                let mut all = rd.conds.clone();
                all.extend(more);
                out.push((p, all));
            }
        }
    }
    Some(out)
}
