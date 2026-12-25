//! Derivatives as formulas

use super::check::{Nobody, letters, with};
use super::form::*;
use super::int::Rat;
use super::read::*;
use super::simplify::{forms, missing, only, pieces};
use super::solve::truth;
use super::write::cost;
use super::zeros::{Set, continuous, has, order};
use crate::expr::{Expr, Func};
use crate::function::{Fun, with_doubt};
use crate::limits::Point;
use crate::ops::Op;
use crate::rational::Q;

/// The derivative. Where it has a value and the function goes through, this is the slope there.
pub fn derive(u: &Frac, v: K) -> Option<Frac> {
    let n = sum(&u.n, v)?;
    if u.d.is_one() {
        return Some(n);
    }
    let d = sum(&u.d, v)?;
    let (top, below) = (Frac::sum(u.n.clone()), Frac::sum(u.d.clone()));
    n.sub(&top.mul(&d)?.div(&below)?)?.div(&below)
}
fn sum(s: &Sum, v: K) -> Option<Frac> {
    let mut out = Frac::int(0);
    for k in s.kernels().into_iter().filter(|k| has(*k, v)) {
        // How much every power of the kernel changes: k' for k, e k' / k for others
        let inner = inside(k, v)?;
        let mut t = Frac::int(0);
        for (e, c) in s.along(k) {
            if e.n == 0 {
                continue;
            }
            let c = Frac::sum(c.scale(&e.rat()));
            t = t.add(&match &inner {
                Inner::Itself(d) => c.mul(&Frac::power_of(k, e.add(Power::int(-1))?)?)?.mul(d)?,
                Inner::Share(d) => c.mul(&Frac::power_of(k, e)?)?.mul(d)?,
            })?;
        }
        out = out.add(&t)?;
    }
    Some(out)
}
enum Inner {
    /// The derivative of the kernel
    Itself(Frac),
    /// The derivative divided by the kernel
    Share(Frac),
}
fn inside(k: K, v: K) -> Option<Inner> {
    if k == v {
        return Some(Inner::Itself(Frac::int(1)));
    }
    Some(match &*kernel(k) {
        Kernel::Exp(u) => Inner::Share(derive(u, v)?),
        Kernel::Root(n, s) => Inner::Share(sum(s, v)?.div(&Frac::sum(s.clone()))?.scale(&Rat::frac(1, i64::from(*n)))),
        Kernel::Abs(s) => Inner::Share(sum(s, v)?.div(&Frac::sum(s.clone()))?),
        Kernel::Fn(f, a) => {
            let u = &a[0];
            let d = derive(u, v)?;
            let kernel = |f: Func| Frac::of(Kernel::Fn(f, vec![u.clone()]));
            let one = Frac::int(1);
            Inner::Itself(match f {
                Func::Ln => d.div(u)?,
                Func::Sin => d.mul(&kernel(Func::Cos))?,
                Func::Cos => d.mul(&kernel(Func::Sin))?.neg(),
                Func::Asin | Func::Acos => {
                    let r = d.div(&root(2, &one.sub(&u.mul(u)?)?, &[])?)?;
                    if *f == Func::Asin { r } else { r.neg() }
                }
                Func::Atan => d.div(&one.add(&u.mul(u)?)?)?,
                Func::Sinh => d.mul(&kernel(Func::Cosh))?,
                Func::Cosh => d.mul(&kernel(Func::Sinh))?,
                Func::Min | Func::Max => {
                    // min(a, b) = (a + b − |a − b|)/2
                    let w = &a[1];
                    let e = derive(w, v)?;
                    let diff = u.sub(w)?;
                    let size = abs(&diff, &[], false)?;
                    let part = derive(&size, v)?;
                    let s = d.add(&e)?;
                    (if *f == Func::Max { s.add(&part)? } else { s.sub(&part)? }).scale(&Rat::frac(1, 2))
                }
                _ => return None,
            })
        }
        _ => return None,
    })
}

/// The `n`-th derivative with respect to a letter
pub fn derivative(e: &Expr, v: &Expr, n: u32) -> Option<Expr> {
    let x = match v {
        Expr::Var(i) => number_of(Kernel::Var(*i)),
        Expr::Letter(c) => number_of(Kernel::Letter((**c).into())),
        _ => return None,
    };
    let e2 = pieces(e, &mut |e| {
        let mut r = Reader::default();
        let mut u = r.read(e)?;
        for i in 0..n {
            u = derive(&u, x)?;
            if i + 1 < n && has_letter(&u.d, x) {
                // Where |x| has no slope, there is no second derivative either.
                r.nonzero(&Frac::sum(u.d.clone()))?;
            }
        }
        // Where 1/ceil(x) ends, it has a value but no slope.
        if n > 0 && r.conds.iter().any(|c| parts(c).iter().any(|k| has(*k, x) && !continuous(*k, x))) {
            return None;
        }
        let e = forms(&u, &r.conds).into_iter().min_by_key(cost)?;
        Some(only(missing(&e, &r.conds, (n > 0).then_some(x))?, e))
    })?;
    if n == 0 || !matches!(e, Expr::Cmd(Op::If, ..)) { Some(e2) } else { joined(e, &e2, v, x) }
}
fn parts(c: &Cond) -> Vec<K> {
    match c {
        Cond::NonZero(s) | Cond::NonNeg(s) | Cond::Pos(s) => s.kernels(),
        Cond::Power(u, w) => [u.kernels(), w.kernels()].concat(),
    }
}
fn has_letter(s: &Sum, v: K) -> bool {
    s.kernels().iter().any(|k| has(*k, v))
}

/// The pieces of a derivative. Where two pieces meet, there is a slope only if both have the same one, and no gap is
/// between them. The engine is asked about these places.
fn joined(e: &Expr, d: &Expr, v: &Expr, x: K) -> Option<Expr> {
    let (Expr::Cmd(Op::If, _, old), Expr::Cmd(Op::If, k, new)) = (e, d) else { return None };
    let conds: Vec<&Expr> = old[..old.len() / 2 * 2].iter().step_by(2).collect();
    if conds.iter().all(|c| !letters(c).contains(v)) {
        return Some(d.clone());
    }
    if letters(e).iter().any(|l| l != v) {
        return None;
    }
    // Where each piece stands
    let whole = Set { at: vec![], on: vec![], open: vec![true], step: None };
    let (mut rest, mut parts) = (whole.clone(), vec![]);
    for c in conds {
        // Where a condition has no value, like ln(x) > 1 for x < 0, its opposite has none either.
        let c = super::command::plain(c).ok()?;
        let (yes, no) = (truth(&c, x, None).ok()?, truth(&super::command::opposite(&c).ok()?, x, None).ok()?);
        parts.push(yes.with(&rest, |a, b| a && b)?);
        rest = rest.with(&no, |a, b| a && b)?;
    }
    if old.len() % 2 == 1 {
        parts.push(rest);
    }
    if parts.iter().any(|s| s.step.is_some()) {
        return None;
    }
    let mut edges: Vec<Frac> = vec![];
    for p in parts.iter().flat_map(|s| &s.at) {
        if !edges.iter().any(|q| order(p, q) == Some(0)) {
            edges.push(p.clone());
        }
    }
    let fun = |e: &Expr| Fun::new(&with(e, v, &Expr::Var(0)), &Nobody);
    let f = fun(e);
    let slopes: Vec<Fun> = (0..parts.len()).map(|i| fun(&new[(2 * i + 1).min(new.len() - 1)])).collect();
    let mut gaps = false;
    for p in &edges {
        let at = Point { i: p.interval()?, q: p.as_rat().map_or(Q::NONE, |r| r.q()) };
        let there = |f: &Fun, k: u8| match with_doubt(|| f.on(at, k)) {
            (Some((i, true)), false) => Some(Some(i)),
            (None, false) => Some(None),
            _ => None,
        };
        let one = Set { at: vec![p.clone()], on: vec![true], open: vec![false, false], step: None };
        let slope = there(&f, 1)?;
        for (s, d) in parts.iter_mut().zip(&slopes) {
            if !s.has(p)? {
                continue;
            }
            // The piece to which the place belongs has to show the slope there.
            match slope {
                Some(i) if there(d, 0)?.is_some_and(|j| !i.and(j).is_empty()) => {}
                Some(_) => return None,
                None if there(d, 0)?.is_none() => {}
                None => {
                    *s = s.with(&one, |a, b| a && !b)?;
                    gaps = true;
                }
            }
        }
    }
    if !gaps {
        return Some(d.clone());
    }
    let mut out = vec![];
    for (i, s) in parts.iter().enumerate().filter(|p| !p.1.is_empty()) {
        out.push(s.write(v, None)?.unwrap_or(Expr::Bool(true)));
        out.push(new[(2 * i + 1).min(new.len() - 1)].clone());
    }
    if out.is_empty() { None } else { Some(Expr::Cmd(Op::If, *k, out)) }
}
