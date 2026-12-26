//! Derivatives as formulas

use super::check::{Nobody, letters, with};
use super::form::*;
use super::int::Rat;
use super::read::*;
use super::simplify::{bin, covers, forms, missing, neat, only, pieces};
use super::solve::truth;
use super::write::{cost, rat, too_large};
use super::zeros::{Set, continuous, has, order};
use crate::expr::{Expr, Func};
use crate::function::{Fun, with_doubt};
use crate::interval::I;
use crate::limits::Point;
use crate::ops::Op;
use crate::rational::Q;
use crate::value::Value;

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
    parted(e, v, letter_of(v)?, n)
}
fn letter_of(v: &Expr) -> Option<K> {
    match v {
        Expr::Var(i) => Some(number_of(Kernel::Var(*i))),
        Expr::Letter(c) => Some(number_of(Kernel::Letter((**c).into()))),
        _ => None,
    }
}
/// The `n`-th derivative of a formula with one `max(u, w)` or `min(u, w)`: that of the formula with u where u > w, and with w
/// where u < w
pub fn by_cases(e: &Expr, v: &Expr, n: u32) -> Option<Expr> {
    let mut found: Vec<Expr> = vec![];
    super::check::change(e, &mut |e| {
        if matches!(e, Expr::Fn(Func::Min | Func::Max, _)) && !found.contains(e) {
            found.push(e.clone());
        }
        None
    });
    let [m @ Expr::Fn(f, p)] = &found[..] else { return None };
    let [u, w] = &p[..] else { return None };
    let (above, below) = if *f == Func::Max { ('>', '<') } else { ('<', '>') };
    let of = |op, by| Some((bin(op, u.clone(), w.clone()), derivative(&with(e, m, by), v, n)?));
    opposite(vec![of(above, u)?, of(below, w)?], (u, w), letter_of(v)?)
}
/// Does a formula change without jumps along x, wherever it has a value? These are its conditions.
fn no_jumps(e: &Expr, x: K) -> Option<Vec<Cond>> {
    let mut r = Reader::default();
    let f = r.read(e)?;
    let calm = [&f.n, &f.d].iter().all(|s| s.kernels().iter().all(|k| !has(*k, x) || continuous(*k, x)));
    calm.then_some(r.conds)
}
/// Two pieces: one where u > w, the other where u < w. If neither u nor w jumps, no piece touches the other one.
fn opposite(parts: Vec<(Expr, Expr)>, (u, w): (&Expr, &Expr), x: K) -> Option<Expr> {
    // ln(x) > 2 is only true where ln(x) has a value, so that x > 0 needs not be said again.
    let known = [no_jumps(u, x)?, no_jumps(w, x)?].concat();
    let said = |more: &Expr| super::zeros::region(x, &known, None).zip(truth(more, x, None).ok()).and_then(|(a, b)| a.with(&b, |a, b| a && !b)).is_some_and(|s| s.is_empty());
    let mut out = vec![];
    for (c, d) in parts {
        let (c, d) = match &d {
            Expr::Cmd(Op::If, _, p) if let [more, d] = &p[..] && !matches!(d, Expr::Cmd(..)) => (if said(more) { c } else { bin('∧', c, more.clone()) }, d.clone()),
            // One piece with pieces of its own would be hard to read.
            Expr::Cmd(..) => return None,
            _ => (c, d),
        };
        out.extend([c, d]);
    }
    Some(Expr::Cmd(Op::If, crate::ops::Kind::Num, out))
}
/// The same for a function which already has two such pieces, like {cos(x), sin(x) > ln(x); 1/x, sin(x) < ln(x)}
fn apart(e: &Expr, v: &Expr, x: K, n: u32) -> Option<Expr> {
    let Expr::Cmd(Op::If, _, p) = e else { return None };
    let [c, a, d, b] = &p[..] else { return None };
    let list = |c: &Expr| {
        let (mut todo, mut out) = (vec![c.clone()], vec![]);
        while let Some(c) = todo.pop() {
            match c {
                Expr::Bin('∧', a, b) => todo.extend([*b, *a]),
                Expr::Bin('<', a, b) => out.push((*b, *a)),
                Expr::Bin('>', a, b) => out.push((*a, *b)),
                _ => return None,
            }
        }
        Some(out)
    };
    let (first, second) = (list(c)?, list(d)?);
    let (u, w) = first.iter().find(|(u, w)| second.iter().any(|s| s.0 == *w && s.1 == *u))?;
    for e in first.iter().chain(&second).flat_map(|c| [&c.0, &c.1]) {
        no_jumps(e, x)?;
    }
    opposite(vec![(c.clone(), derivative(a, v, n)?), (d.clone(), derivative(b, v, n)?)], (u, w), x)
}
/// The derivative of a formula without pieces
fn smooth(e: &Expr, x: K, n: u32) -> Option<Expr> {
    super::attempt(usize::MAX, || in_order(e, x, n)).or_else(|| {
        // Too long as a quotient of polynomials, but the rules still help.
        if n != 1 {
            return None;
        }
        let mut r = Reader::default();
        r.read(e)?;
        if r.conds.iter().any(|c| parts(c).iter().any(|k| has(*k, x) && !continuous(*k, x))) {
            return None;
        }
        let short = by_rules(e, x, 1, 0).filter(|e| !too_large(e))?;
        Some(only(missing(&short, &r.conds, Some(x))?, short))
    })
}
/// The same as a quotient of polynomials, then in its shortest form
fn in_order(e: &Expr, x: K, n: u32) -> Option<Expr> {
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
    if n > 0 && let Some(w) = roots_apart(&u, &r.conds) {
        u = w;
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
    let other = super::attempt(super::STEPS / 12, || {
        let mut r = Reader::default();
        let u = r.read(&e)?;
        let other = forms(&u, &r.conds).into_iter().filter(|e| !too_large(e)).min_by_key(cost);
        other.filter(|o| cost(o) < cost(&e) && no_new_gap(o, &e, &r.conds))
    });
    other.unwrap_or(e)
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
        // (uᵏ)′ = k uᵏ⁻¹ u′ and (eᵘ)′ = u′ eᵘ
        Expr::Bin('^', u, k) if let Expr::Num(k) = **k && k.fract() == 0.0 && k >= 2.0 => {
            let below = if k == 2.0 { (**u).clone() } else { bin('^', (**u).clone(), Expr::Num(k - 1.0)) };
            chain(times(Expr::Num(k), below), of(u)?)
        }
        Expr::Bin('^', b, u) if **b == Expr::E => chain(e.clone(), of(u)?),
        // (aᵘ)′ = u′ aᵘ ln a
        Expr::Bin('^', b, u) if of(b)? == Expr::Num(0.0) => chain(times(e.clone(), Expr::Fn(Func::Ln, vec![(**b).clone()])), of(u)?),
        // (uʳ)′ = r uʳ⁻¹ u′
        Expr::Bin('^', u, k) if let Some(k) = Reader::default().read(k)?.as_rat() => {
            let less = k.sub(&Rat::int(1));
            chain(times(rat(&k), bin('^', (**u).clone(), rat(&less))), of(u)?)
        }
        Expr::Fn(f, v) if let [u] = &v[..] => {
            let fun = |f: Func| Expr::Fn(f, vec![u.clone()]);
            let (one, two) = (Expr::Num(1.0), Expr::Num(2.0));
            let outer = match f {
                Func::Abs => bin('/', fun(Func::Abs), u.clone()),
                Func::Sqrt => bin('/', one, times(two, e.clone())),
                Func::Exp => e.clone(),
                Func::Ln => bin('/', one, u.clone()),
                Func::Sin => fun(Func::Cos),
                Func::Cos => minus(fun(Func::Sin)),
                Func::Tan => bin('/', one, bin('^', fun(Func::Cos), two)),
                Func::Atan => bin('/', one.clone(), bin('+', bin('^', u.clone(), two), one)),
                Func::Asin | Func::Acos => {
                    let r = bin('/', one.clone(), Expr::Fn(Func::Sqrt, vec![bin('-', one, bin('^', u.clone(), two))]));
                    if *f == Func::Asin { r } else { minus(r) }
                }
                Func::Cbrt => bin('/', one, times(Expr::Num(3.0), bin('^', e.clone(), two))),
                Func::Log => bin('/', one, times(u.clone(), Expr::Fn(Func::Ln, vec![Expr::Num(10.0)]))),
                Func::Sinh => fun(Func::Cosh),
                Func::Cosh => fun(Func::Sinh),
                Func::Tanh => bin('/', one, bin('^', fun(Func::Cosh), two)),
                _ => return None,
            };
            chain(outer, of(u)?)
        }
        _ => return None,
    })
}
/// The slope of the outer function times that of the inner one
fn chain(outer: Expr, inner: Expr) -> Expr {
    if inner == Expr::Num(0.0) { inner } else { shortest(times(inner, outer)) }
}
/// The shorter one of the derivative at once and the one by the rules
fn slope(e: &Expr, x: K, n: u32, depth: u32) -> Option<Expr> {
    let at_once = || {
        let mut r = Reader::default();
        let mut u = r.read(e)?;
        for _ in 0..n {
            u = derive(&u, x)?;
        }
        forms(&u, &r.conds).into_iter().filter(|e| !too_large(e)).min_by_key(cost)
    };
    let short = super::attempt(super::STEPS / 4, at_once);
    if short.as_ref().is_some_and(|e| cost(e) <= PLAIN) {
        return short;
    }
    let other = by_rules(e, x, n, depth);
    match (short, other) {
        (Some(a), Some(b)) => Some(if cost(&b) < cost(&a) { b } else { a }),
        (a, b) => a.or(b),
    }
}
fn minus(e: Expr) -> Expr {
    match e {
        Expr::Neg(a) => *a,
        Expr::Num(0.0) => e,
        Expr::Bin('-', a, b) if !matches!(*a, Expr::Neg(_)) => bin('-', *b, *a),
        // −(2 − x)/3 is (x − 2)/3.
        Expr::Bin('/', a, b) if matches!(*a, Expr::Neg(_) | Expr::Bin('-', ..)) => bin('/', minus(*a), *b),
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
        (Expr::Bin('/', a, c), Expr::Bin('/', b, d)) => bin('/', times(*a, *b), times(*d, *c)),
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
    joined(e, v, x, n).or_else(|| apart(e, v, x, n))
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
/// The slope where two pieces meet, if both go on smoothly beyond that place: with exact values, so that eˣ and e·x are seen
/// to meet at 1 with the same slope. `Some(None)` if there surely is none
fn meeting(p: &Frac, old: &[(Set, &Expr)], new: &[(Set, Expr)], v: &Expr, x: K) -> Option<Option<I>> {
    if super::zeros::is_rough(p) {
        return None;
    }
    let at = neat(p);
    // floor(x) is 1 at 1, but not right before it.
    let calm = |e: &Expr| {
        let mut r = Reader::default();
        r.read(e).is_some_and(|u| u.kernels().into_iter().chain(r.conds.iter().flat_map(parts)).all(|k| !has(k, x) || continuous(k, x)))
    };
    if !old.iter().all(|o| calm(o.1)) {
        return None;
    }
    let value = |e: &Expr| {
        let mut e = with(e, v, &at);
        // 1/2 for {1/2, 2 > 0}
        while let Expr::Cmd(Op::If, _, p) = &e {
            let mut pick = None;
            for p in p.chunks(2) {
                match &p[..p.len() - 1] {
                    [c] => match c.eval(&Nobody) {
                        Value::Bool(true) => pick = Some(p[1].clone()),
                        Value::Bool(false) => continue,
                        _ => return None,
                    },
                    _ => pick = Some(p[0].clone()),
                }
                break;
            }
            e = pick?;
        }
        let i = match with_doubt(|| Fun::new(&e, &Nobody).on(Point::frac(Q::ZERO), 0)) {
            (Some((i, true)), false) => i,
            _ => return None,
        };
        Some((e, i))
    };
    let same = |a: &(Expr, I), b: &(Expr, I)| {
        if a.1.and(b.1).is_empty() {
            return Some(false);
        }
        let d = bin('-', a.0.clone(), b.0.clone());
        super::simplify::rewrite(&d, super::simplify::Way::Simple).filter(|d| *d == Expr::Num(0.0)).map(|_| true)
    };
    // The piece on the left, at the place itself, and on the right
    let around = old.iter().map(|o| o.0.around(p)).collect::<Option<Vec<_>>>()?;
    let [Some(l), Some(h), Some(r)] = [0, 1, 2].map(|k| around.iter().position(|a| a[k])) else { return Some(None) };
    let [a, b, c] = [value(old[l].1)?, value(old[h].1)?, value(old[r].1)?];
    if !same(&a, &b)? || !same(&b, &c)? {
        return Some(None);
    }
    let [a, c] = [value(&new[l].1)?, value(&new[r].1)?];
    Some(same(&a, &c)?.then_some(a.1))
}
/// The pieces of a derivative. Where two pieces meet, there is a slope only if both have the same one, and no gap is
/// between them. The engine is asked about these places.
fn joined(e: &Expr, v: &Expr, x: K, n: u32) -> Option<Expr> {
    if letters(e).iter().any(|l| l != v) {
        return None;
    }
    let mut old = vec![];
    places(e, Set { at: vec![], on: vec![], open: vec![true], step: None }, x, &mut old)?;
    let mut parts = old.iter().map(|(s, e)| Some((s.clone(), smooth(e, x, n)?))).collect::<Option<Vec<_>>>()?;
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
        let slope = match there(&f, n as u8) {
            Some(s) => s,
            None if n == 1 => meeting(p, &old, &parts, v, x)?,
            None => return None,
        };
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
