//! Derivatives as formulas

use super::check::{Nobody, letters, with};
use super::form::*;
use super::int::Rat;
use super::read::*;
use super::simplify::{bin, covers, forms, missing, only, pieces};
use super::solve::truth;
use super::write::{cost, too_large};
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
    parted(e, v, x, n)
}
/// The derivative of a formula without pieces
fn smooth(e: &Expr, x: K, n: u32) -> Option<Expr> {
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
    let mut short = forms(&u, &r.conds).into_iter().filter(|e| !too_large(e)).min_by_key(cost)?;
    // (eˣ − 1 − x·eˣ)/(eˣ − 1)² + 1/√(2x) rather than everything over one denominator
    if n > 0
        && cost(&short) > PLAIN
        && let Some(e) = by_rules(e, x, n, 0).filter(|e| cost(e) < cost(&short) && !too_large(e))
        && no_new_gap(&e, &short, &r.conds)
    {
        short = e;
    }
    Some(only(missing(&short, &r.conds, (n > 0).then_some(x))?, short))
}

// ---- The rules from school ----

/// What is not longer than this needs no other form.
const PLAIN: usize = 14;

/// Has `new` a value wherever `old` has one?
fn no_new_gap(new: &Expr, old: &Expr, conds: &[Cond]) -> bool {
    let (mut a, mut b) = (Reader::default(), Reader { conds: conds.to_vec(), nowhere: false });
    a.read(new).is_some() && b.read(old).is_some() && covers(&a.conds, &b.conds).is_some()
}
/// The shortest form of something
fn shortest(e: Expr) -> Expr {
    let mut r = Reader::default();
    let Some(u) = r.read(&e) else { return e };
    let other = forms(&u, &r.conds).into_iter().filter(|e| !too_large(e)).min_by_key(cost);
    other.filter(|o| cost(o) < cost(&e) && no_new_gap(o, &e, &r.conds)).unwrap_or(e)
}
/// The derivative with the parts of a sum, a product and a quotient one by one
fn by_rules(e: &Expr, x: K, n: u32, depth: u32) -> Option<Expr> {
    if depth > 6 {
        return None;
    }
    let of = |e: &Expr| slope(e, x, n, depth + 1);
    Some(match e {
        Expr::Neg(a) => minus(of(a)?),
        Expr::Bin(o @ ('+' | '-'), a, b) => {
            let b = of(b)?;
            plus(of(a)?, if *o == '-' { minus(b) } else { b })
        }
        _ if n != 1 => return None,
        Expr::Bin('*', a, b) => {
            let (p, q) = (of(a)?, of(b)?);
            plus(shortest(times(p, (**b).clone())), shortest(times((**a).clone(), q)))
        }
        Expr::Bin('/', a, b) => {
            // (u/vᵏ)′ = (u′v − k u v′)/vᵏ⁺¹
            let (v, k) = match &**b {
                Expr::Bin('^', v, k) if let Expr::Num(k) = **k && k.fract() == 0.0 && (2.0..100.0).contains(&k) => ((**v).clone(), k),
                b => (b.clone(), 1.0),
            };
            let (p, q) = (of(a)?, of(&v)?);
            if q == Expr::Num(0.0) {
                return Some(shortest(bin('/', p, (**b).clone())));
            }
            let right = shortest(times(times(Expr::Num(k), (**a).clone()), q));
            let top = plus(shortest(times(p, v.clone())), minus(right));
            let (sign, top) = if let Expr::Neg(t) = top { (true, *t) } else { (false, top) };
            let r = bin('/', top, bin('^', v, Expr::Num(k + 1.0)));
            if sign { minus(r) } else { r }
        }
        _ => return None,
    })
}
/// The shorter one of the derivative at once and the one by the rules
fn slope(e: &Expr, x: K, n: u32, depth: u32) -> Option<Expr> {
    let mut r = Reader::default();
    let mut u = r.read(e)?;
    for _ in 0..n {
        u = derive(&u, x)?;
    }
    let short = forms(&u, &r.conds).into_iter().filter(|e| !too_large(e)).min_by_key(cost)?;
    if cost(&short) <= PLAIN {
        return Some(short);
    }
    Some(by_rules(e, x, n, depth).filter(|e| cost(e) < cost(&short)).unwrap_or(short))
}
fn minus(e: Expr) -> Expr {
    match e {
        Expr::Neg(a) => *a,
        Expr::Num(0.0) => e,
        Expr::Bin('-', a, b) if !matches!(*a, Expr::Neg(_)) => bin('-', *b, *a),
        e => Expr::Neg(Box::new(e)),
    }
}
fn plus(a: Expr, b: Expr) -> Expr {
    match (a, b) {
        (Expr::Num(0.0), b) => b,
        (a, Expr::Num(0.0)) => a,
        // −a + b is b − a.
        (Expr::Neg(a), b) if !matches!(b, Expr::Neg(_)) => bin('-', b, *a),
        (a, Expr::Neg(b)) => bin('-', a, *b),
        (a, b) => bin('+', a, b),
    }
}
fn times(a: Expr, b: Expr) -> Expr {
    match (a, b) {
        (Expr::Num(0.0), _) | (_, Expr::Num(0.0)) => Expr::Num(0.0),
        (Expr::Num(1.0), e) | (e, Expr::Num(1.0)) => e,
        (Expr::Neg(a), b) => minus(times(*a, b)),
        (a, Expr::Neg(b)) => minus(times(a, *b)),
        (Expr::Bin('/', a, c), b) => bin('/', times(*a, b), *c),
        (a, Expr::Bin('/', b, c)) => bin('/', times(a, *b), *c),
        (a, b) => bin('*', a, b),
    }
}
/// The same for a function in pieces
fn parted(e: &Expr, v: &Expr, x: K, n: u32) -> Option<Expr> {
    let Expr::Cmd(Op::If, k, p) = e else { return smooth(e, x, n) };
    if n == 0 {
        return pieces(e, &mut |e| smooth(e, x, 0));
    }
    // Pieces for a > 0 and for a < 0 do not meet anywhere along x.
    if p[..p.len() / 2 * 2].iter().step_by(2).all(|c| !letters(c).contains(v)) {
        let part = |(i, a): (usize, &Expr)| if i % 2 == 1 || i + 1 == p.len() { parted(a, v, x, n) } else { Some(a.clone()) };
        return Some(Expr::Cmd(Op::If, *k, p.iter().enumerate().map(part).collect::<Option<_>>()?));
    }
    joined(e, v, x, n)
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

/// Where each piece stands, also those inside of others
pub fn places<'a>(e: &'a Expr, within: Set, x: K, out: &mut Vec<(Set, &'a Expr)>) -> Option<()> {
    let Expr::Cmd(Op::If, _, v) = e else {
        out.push((within, e));
        return Some(());
    };
    let mut rest = within;
    for p in v.chunks(2) {
        let [c, a] = p else { return places(&p[0], rest, x, out) };
        // Where a condition has no value, like ln(x) > 1 for x < 0, its opposite has none either.
        let (yes, no) = super::command::both(c).ok()?;
        let (yes, no) = (truth(&yes, x, None).ok()?, truth(&no, x, None).ok()?);
        places(a, yes.with(&rest, |a, b| a && b)?, x, out)?;
        rest = rest.with(&no, |a, b| a && b)?;
    }
    Some(())
}
/// The pieces of a derivative. Where two pieces meet, there is a slope only if both have the same one, and no gap is
/// between them. The engine is asked about these places.
fn joined(e: &Expr, v: &Expr, x: K, n: u32) -> Option<Expr> {
    if letters(e).iter().any(|l| l != v) {
        return None;
    }
    let mut old = vec![];
    places(e, Set { at: vec![], on: vec![], open: vec![true], step: None }, x, &mut old)?;
    let mut parts = old.into_iter().map(|(s, e)| Some((s, smooth(e, x, n)?))).collect::<Option<Vec<_>>>()?;
    if parts.iter().any(|p| p.0.step.is_some()) {
        return None;
    }
    let mut edges: Vec<Frac> = vec![];
    for p in parts.iter().flat_map(|s| &s.0.at) {
        if !edges.iter().any(|q| order(p, q) == Some(0)) {
            edges.push(p.clone());
        }
    }
    let fun = |e: &Expr| Fun::new(&with(e, v, &Expr::Var(0)), &Nobody);
    let f = fun(e);
    let slopes: Vec<Fun> = parts.iter().map(|p| fun(&p.1)).collect();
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
        for ((s, _), d) in parts.iter_mut().zip(&slopes) {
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
    let Expr::Cmd(Op::If, k, v2) = e else { return None };
    let nested = v2.iter().skip(1).any(|e| matches!(e, Expr::Cmd(Op::If, ..)));
    let twice = (1..parts.len()).any(|i| parts[..i].iter().any(|p| p.1 == parts[i].1));
    if !gaps && !nested && !twice {
        return pieces(e, &mut |e| smooth(e, x, n));
    }
    // The same formula once only
    let mut list: Vec<(Set, Expr)> = vec![];
    for (s, e) in parts.into_iter().filter(|p| !p.0.is_empty()) {
        match list.iter_mut().find(|p| p.1 == e) {
            Some(p) => p.0 = p.0.with(&s, |a, b| a || b)?,
            None => list.push((s, e)),
        }
    }
    let mut out = vec![];
    for (s, e) in list {
        out.push(s.write(v, None)?.unwrap_or(Expr::Bool(true)));
        out.push(e);
    }
    match &out[..] {
        [] => None,
        [Expr::Bool(true), e] => Some(e.clone()),
        _ => Some(Expr::Cmd(Op::If, *k, out)),
    }
}
