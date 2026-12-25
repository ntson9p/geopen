//! Derivatives as formulas

use super::form::*;
use super::int::Rat;
use super::read::*;
use super::simplify::{forms, missing, only, pieces};
use super::write::cost;
use super::zeros::has;
use crate::expr::{Expr, Func};
use crate::ops::Op;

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
    let v = match v {
        Expr::Var(i) => number_of(Kernel::Var(*i)),
        Expr::Letter(c) => number_of(Kernel::Letter((**c).into())),
        _ => return None,
    };
    let e2 = pieces(e, &mut |e| {
        let mut r = Reader::default();
        let mut u = r.read(e)?;
        for _ in 0..n {
            u = derive(&u, v)?;
        }
        let e = forms(&u, &r.conds).into_iter().min_by_key(cost)?;
        Some(only(missing(&e, &r.conds, (n > 0).then_some(v))?, e))
    })?;
    if n == 0 || !matches!(e, Expr::Cmd(Op::If, ..)) {
        return Some(e2);
    }
    let Expr::Cmd(Op::If, k, mut p) = e2 else { return None };
    // The slope at the edges of the pieces is another question.
    for i in (0..p.len() - 1).step_by(2) {
        p[i] = inner(&p[i])?;
    }
    Some(Expr::Cmd(Op::If, k, p))
}
/// A condition without its edges
fn inner(c: &Expr) -> Option<Expr> {
    Some(match c {
        Expr::Bin('≤', a, b) => Expr::Bin('<', a.clone(), b.clone()),
        Expr::Bin('≥', a, b) => Expr::Bin('>', a.clone(), b.clone()),
        Expr::Bin(o @ ('∧' | '∨'), a, b) => Expr::Bin(*o, Box::new(inner(a)?), Box::new(inner(b)?)),
        Expr::Bin('<' | '>' | '≠', ..) => c.clone(),
        _ => return None,
    })
}
