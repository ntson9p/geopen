//! A second opinion. Every formula that algebra finds is compared with what was asked by the engine for graphs, which
//! knows nothing about algebra: values and gaps at many places must be the same.

use std::sync::Arc;

use super::int::Rat;
use crate::expr::{Expr, Func, Id, Scope};
use crate::formula::work;
use crate::function::{Fun, with_doubt};
use crate::interval::I;
use crate::limits::Point;
use crate::ops::{Kind, Op};
use crate::rational::Q;
use crate::value::Value;

/// Formulas here have no objects.
pub struct Nobody;
impl Scope for Nobody {
    fn lookup(&self, _: &str) -> Option<Id> {
        None
    }
    fn kind(&self, _: Id) -> Kind {
        Kind::Num
    }
    fn value(&self, _: Id) -> &Value {
        &Value::Undef
    }
    fn name(&self, _: Id) -> &str {
        ""
    }
}

/// Builds the same expression with something else for some of its parts.
pub fn change(e: &Expr, f: &mut dyn FnMut(&Expr) -> Option<Expr>) -> Expr {
    if let Some(r) = f(e) {
        return r;
    }
    let mut one = |a: &Expr| Box::new(change(a, f));
    match e {
        Expr::Deg(a) => Expr::Deg(one(a)),
        Expr::Neg(a) => Expr::Neg(one(a)),
        Expr::Not(a) => Expr::Not(one(a)),
        Expr::Lambda(a) => Expr::Lambda(one(a)),
        Expr::Call(i, d, a) => Expr::Call(*i, *d, one(a)),
        Expr::Bin(o, a, b) => {
            let a = one(a);
            Expr::Bin(*o, a, one(b))
        }
        Expr::Fn(g, v) => Expr::Fn(*g, v.iter().map(|a| *one(a)).collect()),
        Expr::Tuple(v) => Expr::Tuple(v.iter().map(|a| *one(a)).collect()),
        Expr::Cmd(o, k, v) => Expr::Cmd(*o, *k, v.iter().map(|a| *one(a)).collect()),
        e => e.clone(),
    }
}
/// All letters and variables in an expression
pub fn letters(e: &Expr) -> Vec<Expr> {
    let mut out = vec![];
    change(e, &mut |e| {
        if matches!(e, Expr::Letter(_) | Expr::Var(_)) && !out.contains(e) {
            out.push(e.clone());
        }
        None
    });
    out
}

/// The letters of several formulas, without x
pub fn names(args: &[Expr]) -> Vec<Expr> {
    letters(&Expr::Tuple(args.to_vec())).into_iter().filter(|l| matches!(l, Expr::Letter(_))).collect()
}

/// Numbers that look like chance, but are always the same
pub struct Chance(pub u64);
impl Chance {
    pub fn next(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % n
    }
    pub fn fraction(&mut self) -> Q {
        let d = [1, 2, 3, 7, 10, 64][self.next(6) as usize];
        let size = [2, 5, 20][self.next(3) as usize];
        Q::frac(i128::from(self.next(2 * size * d + 1) as i64 - (size * d) as i64), i128::from(d))
    }
}

/// What the comparison says
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Same,
    /// Surely not the same: a mistake
    Other,
    /// The same, but somewhere it has no value where the original has one
    Gap,
    Unknown,
}

/// How much work the comparison at irrational places may be
const ENOUGH: u64 = 30_000_000;

/// Has `b` the same values as the `d`-th derivative of `a` with respect to `x`, and the same gaps? `at` are places where
/// something special happens.
pub fn compare(a: &Expr, d: u8, b: &Expr, x: &Expr, at: &[I]) -> Verdict {
    look(a, d, b, x, at, false)
}
/// Is `a` an antiderivative of `b`? It must have a value wherever `b` has one, and can have more.
pub fn primitive(a: &Expr, b: &Expr, x: &Expr) -> Verdict {
    look(a, 1, b, x, &[], true)
}
fn look(a: &Expr, d: u8, b: &Expr, x: &Expr, at: &[I], more: bool) -> Verdict {
    let start = work();
    match look_at(a, d, b, x, at, more, false, start) {
        Verdict::Unknown => look_at(a, d, b, x, at, more, true, start),
        v => v,
    }
}
/// The cases of a formula for other letters than x, such as a > 0 and a < 0: what is true in each of them, and what is not
fn cases(e: &Expr, x: &Expr) -> Vec<(Vec<Expr>, Vec<Expr>)> {
    let Expr::Cmd(Op::If, _, v) = e else { return vec![] };
    let (mut out, mut before) = (vec![], vec![]);
    for p in v.chunks(2) {
        if p.len() == 2 && letters(&p[0]).contains(x) {
            return vec![];
        }
        out.push((p[..p.len() - 1].to_vec(), before.clone()));
        before.extend_from_slice(&p[..p.len() - 1]);
    }
    out
}
#[allow(clippy::too_many_arguments)]
fn look_at(a: &Expr, d: u8, b: &Expr, x: &Expr, at: &[I], more: bool, wide: bool, start: u64) -> Verdict {
    let mut names = letters(a);
    for l in letters(b) {
        if !names.contains(&l) {
            names.push(l);
        }
    }
    let mut c = Chance(0x9e37_79b9_7f4a_7c15);
    let mut good = 0;
    let others: Vec<Expr> = names.iter().filter(|n| *n != x).cloned().collect();
    // Without other letters, one look is enough.
    let rounds = if others.is_empty() { 1 } else { 6 };
    let mut bare = 0;
    let mut gap = false;
    // Every case must be looked at.
    let (own, theirs) = (cases(a, x), cases(b, x));
    let all: Vec<_> = own.iter().chain(&theirs).filter(|c| c.0.len() + c.1.len() > 0).collect();
    let mut unseen = false;
    for r in 0..rounds + 2 * all.len() {
        let case = r.checked_sub(rounds).map(|i| all[i / 2]);
        let mut v: Vec<Expr> = vec![];
        let put_in = |e: &Expr, v: &[Expr]| {
            change(e, &mut |e| if e == x { Some(Expr::Var(0)) } else { others.iter().position(|o| o == e).and_then(|i| v.get(i).cloned()) })
        };
        let is = |c: &Expr, v: &[Expr]| put_in(c, v).eval(&Nobody);
        let found = (0..if case.is_some() { 100 } else { 1 }).any(|t| {
            // 0 is something special for most letters, and whole numbers are in an exponent: (−2)ⁿ has no value for others.
            v = others.iter().map(|_| {
                let d = [7, 11, 13][c.next(3) as usize];
                let q = Q::frac(i128::from(c.next(6) * d + 1 + c.next(d - 1)) * if c.next(3) == 0 { -1 } else { 1 }, i128::from(d));
                // What is left behind a > 0 and a < 0
                let q = if t < 50 { q } else { Q::int(i128::from(c.next(4)) - 1) };
                Rat::of(q).map_or(Expr::Num(1.5), |r| Expr::Big(Arc::new(r)))
            }).collect();
            let Some((yes, no)) = case else { return true };
            // n = −1 is not found by chance.
            for (i, l) in others.iter().enumerate() {
                let mut same = None;
                yes.iter().for_each(|c| {
                    change(c, &mut |e| {
                        if let Expr::Bin('≡', p, q) = e
                            && let Some(n) = if **p == *l { Some(q) } else if **q == *l { Some(p) } else { None }
                            && !letters(n).contains(l)
                        {
                            same = Some(put_in(n, &v));
                        }
                        None
                    });
                });
                v[i] = same.unwrap_or_else(|| v[i].clone());
            }
            yes.iter().all(|c| is(c, &v) == Value::Bool(true)) && !no.iter().any(|c| is(c, &v) == Value::Bool(true))
        });
        if !found {
            unseen = true;
            continue;
        }
        let put = |e: &Expr| put_in(e, &v);
        // xᵃ⁺¹/(a + 1) says that it is not for a = −1.
        if more && !own.is_empty() && own.iter().all(|c| !c.0.is_empty() && c.0.iter().all(|c| is(c, &v) == Value::Bool(false))) {
            continue;
        }
        let before = bare;
        let (f, g) = (Fun::new(&put(a), &Nobody), Fun::new(&put(b), &Nobody));
        let mut places: Vec<Point> = [0, 1, -1, 2, -2, 3, 10, -10].iter().map(|n| Point::frac(Q::int(*n))).collect();
        places.extend([(1, 2), (-1, 2), (1, 3), (7, 5), (-9, 4), (101, 100), (999, 1000), (1, 1000), (-1, 1000)].map(|(n, d)| Point::frac(Q::frac(n, d))));
        places.extend((0..12).map(|_| Point::frac(c.fraction())));
        if wide {
            // √(x − 100) has values only far away, and √(0.001 − x²) only close to 0.
            places.extend((-6i32..=6).flat_map(|k| [3, -3, 7, -7].map(|n| Point::frac(if k < 0 { Q::frac(n, 2 * 10i128.pow(-k as u32)) } else { Q::frac(n * 10i128.pow(k as u32), 2) }))));
        }
        if r == 0 {
            for i in at {
                let q = Q::within(*i);
                places.push(if q.known() && i.width() == 0.0 { Point::frac(q) } else { Point { i: *i, q: Q::NONE } });
                // Close to it on both sides, and between two of them
                let step = 1e-3 * (1.0 + i.mag());
                places.extend([i.lo - step, i.hi + step].map(Point::at));
            }
            places.extend(at.windows(2).map(|w| Point::at(0.5 * (w[0].hi + w[1].lo))));
        }
        // Where one piece ends and another begins
        for e in [&put(a), &put(b)] {
            change(e, &mut |e| {
                if let Expr::Bin('<' | '>' | '≤' | '≥' | '≡' | '≠', l, r) = e
                    && let [Expr::Var(0), n] | [n, Expr::Var(0)] = [&**l, &**r]
                    && !n.has_vars()
                    && places.len() < 200
                {
                    places.extend(n.eval(&Nobody).number().map(Point::meant));
                }
                None
            });
        }
        let (mut n, mut dim) = (0, vec![]);
        let multiples = [0.5, 1.0, -0.5, 1.5, 0.25].map(|t| Point::meant(t * std::f64::consts::PI));
        for (p, more_places) in places.into_iter().map(|p| (p, false)).chain(multiples.map(|p| (p, true))) {
            // Whether max(∛x, ∛x) changes from one to the other at π is a long question, and there are enough other places.
            if more_places && work() - start > ENOUGH {
                break;
            }
            let ((u, du), (w, dw)) = (with_doubt(|| f.on(p, d)), with_doubt(|| g.on(p, 0)));
            match (u, w) {
                (Some((u, true)), Some((w, true))) => {
                    if u.and(w).is_empty() {
                        return Verdict::Other;
                    }
                    if u.width() <= 1e-6 * (1.0 + u.mag()) && w.width() <= 1e-6 * (1.0 + w.mag()) {
                        n += 1;
                    }
                }
                (None, None) if !du && !dw => bare += 1,
                (None, Some((_, true))) if more => {
                    // At the end of its domain, √x³ has no slope on both sides. It must have a value and just begin.
                    let here = with_doubt(|| f.on(p, 0));
                    let beside = [-1.0, 1.0].map(|s| with_doubt(|| g.on(Point::at(p.i.mid() + s * 1e-9 * (1.0 + p.i.mag())), 0)));
                    if here == (None, false) || !du && beside.iter().all(|s| s.0.is_some_and(|s| s.1)) {
                        return Verdict::Other;
                    }
                }
                (Some(_), None) if more => {}
                (None, Some((_, true))) if !du => return Verdict::Other,
                (Some(_), None) if !dw => gap = true,
                // Perhaps 0/0, which nobody can see from numbers. At a single place, or close to 0 and far away, it can be
                // that the numbers are not fine enough or too large: e^(1/x) for x = 1/1000.
                (Some(_), None) if (0.2..12.0).contains(&p.i.mag()) && !is_large(&put(b), p) => dim.push(p.q),
                _ => {}
            }
        }
        good += n;
        // (1 + x)⁴⁰ without parentheses has a value at −9/4, but it is lost between much larger ones. Exact numbers see it.
        if !gap && dim.len() > 3 {
            let g = put(b);
            gap = dim.iter().filter(|q| !Rat::of(**q).is_some_and(|q| has_value(&g, q))).take(4).count() == 4;
        }
        unseen |= case.is_some() && n == 0 && bare - before < 10;
    }
    if gap {
        return Verdict::Gap;
    }
    if !unseen && (good >= if wide { 3 } else { 5 } || good + bare >= 25 && good > 0) { Verdict::Same } else { Verdict::Unknown }
}

/// Do exact numbers show that a formula has a value at a place?
fn has_value(e: &Expr, at: Rat) -> bool {
    let e = with(e, &Expr::Var(0), &Expr::Big(Arc::new(at)));
    super::alone(|| {
        let mut r = super::read::Reader::default();
        r.read(&e).is_some() && r.conds.is_empty()
    })
}
/// Is something in the formula too large for the numbers of the engine at this place, or too close to 0? 3⁸⁶⁴ is, so that
/// x⁸⁶⁴/x⁸⁶⁴ is not known at 3, and so is sinh(1000). That is no gap.
fn is_large(e: &Expr, p: Point) -> bool {
    let size = |e: &Expr| with_doubt(|| Fun::new(e, &Nobody).on(p, 0)).0.map_or(0.0, |v| v.0.mag());
    let mut large = false;
    change(e, &mut |e| {
        large = large
            || match e {
                Expr::Fn(Func::Exp | Func::Sinh | Func::Cosh | Func::Tanh, v) => size(&v[0]) > 700.0,
                Expr::Bin('^', a, n) => size(&Expr::Bin('*', n.clone(), Box::new(Expr::Fn(Func::Ln, vec![Expr::Fn(Func::Abs, vec![(**a).clone()])])))) > 700.0,
                _ => false,
            };
        None
    });
    large
}

/// The formula with something else in the place of a letter
pub fn with(e: &Expr, x: &Expr, by: &Expr) -> Expr {
    change(e, &mut |e| if e == x { Some(by.clone()) } else { None })
}

/// Are two numbers equal, as far as can be seen?
pub fn equal(a: &Expr, b: &Expr) -> Verdict {
    let f = |e: &Expr| {
        let f = Fun::new(e, &Nobody);
        with_doubt(|| f.on(Point::frac(Q::ZERO), 0))
    };
    match (f(a), f(b)) {
        ((Some((u, true)), _), (Some((w, true)), _)) => {
            if u.and(w).is_empty() { Verdict::Other } else if u.width() <= 1e-6 * (1.0 + u.mag()) && w.width() <= 1e-6 * (1.0 + w.mag()) { Verdict::Same } else { Verdict::Unknown }
        }
        ((None, false), (None, false)) => Verdict::Same,
        ((None, false), (Some((_, true)), _)) | ((Some((_, true)), _), (None, false)) => Verdict::Other,
        _ => Verdict::Unknown,
    }
}
