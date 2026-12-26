//! Antiderivatives: the rules of the school books, and every answer is checked by taking its derivative. An answer
//! must also have a value wherever the function has one: 2 arctan(tan(x/2)/√3)/√3 jumps, so it is none for 1/(2 + cos x).

use super::deep::{pythagoras, same};
use super::derive::derive;
use super::form::*;
use super::int::{Int, Rat};
use super::read::*;
use super::simplify::{forms, multiples, only};
use super::write::{Writer, cost};
use super::zeros::{Set, depends, has, into, is_rough, order, region};
use super::{attempt, spend};
use crate::expr::{Expr, Func};
use crate::ops::Op;

/// Coefficients of a polynomial, from the constant on
type Coef = Vec<Frac>;

fn moving(u: &Frac, v: K) -> Vec<K> {
    u.kernels().into_iter().filter(|k| has(*k, v)).collect()
}
/// The same with something else for one kernel
fn swap(u: &Frac, k: K, by: &Frac) -> Option<Frac> {
    u.map(&mut |j, e| if j == k { if e.d == 1 { by.pow(e.n.try_into().ok()?) } else { None } } else { Frac::power_of(j, e) })
}
fn half() -> Rat {
    Rat::frac(1, 2)
}
fn letter(v: K) -> Frac {
    Frac::sum(Sum::kernel(v))
}
/// A polynomial in `v`. None if it is something else.
fn coefficients(u: &Frac, v: K) -> Option<Coef> {
    if depends(&Frac::sum(u.d.clone()), v) {
        return None;
    }
    let mut out = vec![];
    for (e, c) in u.n.along(v) {
        let c = Frac::sum(c);
        if e.d != 1 || depends(&c, v) || e.n > 400 {
            return None;
        }
        out.resize(e.n as usize + 1, Frac::int(0));
        out[e.n as usize] = c.div(&Frac::sum(u.d.clone()))?;
    }
    Some(out)
}
/// A polynomial and what is left
pub fn whole_part(u: &Frac, v: K) -> Option<(Frac, Frac)> {
    let (n, d) = (coefficients(&Frac::sum(u.n.clone()), v)?, coefficients(&Frac::sum(u.d.clone()), v)?);
    let (q, r) = divide(&n, &d)?;
    Some((build(&q, v)?, build(&r, v)?.div(&Frac::sum(u.d.clone()))?))
}
fn build(c: &[Frac], v: K) -> Option<Frac> {
    c.iter().enumerate().try_fold(Frac::int(0), |s, (i, c)| s.add(&c.mul(&letter(v).pow(i as i32)?)?))
}
/// a and b of a v + b
fn linear(u: &Frac, v: K) -> Option<(Frac, Frac)> {
    match &coefficients(u, v)?[..] {
        [b, a] => Some((a.clone(), b.clone())),
        _ => None,
    }
}
fn at(c: &[Frac], i: usize) -> Frac {
    c.get(i).cloned().unwrap_or(Frac::int(0))
}

/// The logarithm of the absolute value, without a constant
fn log(u: &Frac, conds: &[Cond]) -> Option<Frac> {
    ln(&abs(&Frac::new(u.n.primitive(), u.d.clone())?, conds, false)?)
}

/// An antiderivative with respect to `v`
pub fn integral(u: &Frac, v: K, conds: &[Cond], depth: u32) -> Option<Frac> {
    spend(200)?;
    if depth > 8 {
        return None;
    }
    if !depends(u, v) {
        return u.mul(&letter(v));
    }
    // What does not contain v comes out. √2 can come back when the rest is written in its own way, so there is an end to it.
    let (mut u, mut out) = (u.clone(), Frac::int(1));
    for _ in 0..3 {
        let c = constant(&u, v)?;
        if c.as_rat().is_some_and(|c| c.is_one()) {
            break;
        }
        (u, out) = (u.div(&c)?, out.mul(&c)?);
    }
    moved(&u, v, conds, depth)?.mul(&out)
}
/// The factor that does not contain v
fn constant(u: &Frac, v: K) -> Option<Frac> {
    let (mut top, mut below) = (Frac::int(1), Frac::int(1));
    for (s, out) in [(&u.n, &mut top), (&u.d, &mut below)] {
        for (k, e) in s.common() {
            if !has(k, v) {
                *out = out.mul(&Frac::power_of(k, e)?)?;
            }
        }
    }
    Some(top.div(&below)?.scale(&u.n.content()))
}
/// The same without such a factor
fn moved(u: &Frac, v: K, conds: &[Cond], depth: u32) -> Option<Frac> {
    if moving(u, v) == [v] {
        return rational(u, v, conds);
    }
    let fine = |f: &Frac| fits(f, u, v, conds);
    // One term after the other
    if u.n.0.len() > 1 && depth < 5 {
        let whole = || u.n.0.iter().try_fold(Frac::int(0), |s, t| {
            let t = Frac::new(Sum(vec![t.clone()]), u.d.clone())?;
            s.add(&integral(&t, v, conds, depth + 1)?)
        });
        if let Some(s) = attempt(usize::MAX, whole).filter(fine) {
            return Some(s);
        }
    }
    let ways: [Rule; 11] = [waves, secant, powers, line_root, square_root, size, by_parts, substitution, tangent, half_angle, ansatz];
    let mut all = ways.iter().filter_map(|w| attempt(usize::MAX, || w(u, v, conds, depth)).filter(fine));
    if depth > 1 {
        return all.next();
    }
    // The shortest of the first ones
    all.take(3).min_by_key(|f| length(f, v, conds))
}
type Rule = fn(&Frac, K, &[Cond], u32) -> Option<Frac>;
fn fits(f: &Frac, u: &Frac, v: K, conds: &[Cond]) -> bool {
    let Some(d) = derive(f, v) else { return false };
    let positive = conds.iter().any(|c| matches!(c, Cond::Pos(p) if !depends(&Frac::sum(p.clone()), v)));
    same(&d, u) || positive && split_roots(&d, conds).zip(split_roots(u, conds)).is_some_and(|(d, u)| same(&d, &u))
}
/// √(a (a − x²)) = √a √(a − x²) for a > 0
fn split_roots(u: &Frac, conds: &[Cond]) -> Option<Frac> {
    u.map(&mut |k, e| {
        let Kernel::Root(n, s) = &*kernel(k) else { return Frac::power_of(k, e) };
        let (c, f) = factors(s)?;
        let mut out = Frac::int(1);
        let mut rest = Sum::rat(c);
        for (f, p) in f {
            if p.d == 1 && surely(&f, conds) == Sign::Pos {
                out = out.mul(&root(*n, &Frac::sum(f), conds)?.pow(p.n.try_into().ok()?)?)?;
            } else {
                rest = rest.mul(&f.pow(p.n.try_into().ok()?)?)?;
            }
        }
        out.mul(&root(*n, &Frac::sum(rest), conds)?)?.pow(e.n.try_into().ok()?)
    })
    .map(|u| super::simplify::no_sizes(&u, conds))
}
// ---- Quotients of polynomials ----

/// c pⁿ p' for a polynomial p: (2x + 1)⁵, x/(x² + 1)²
fn chain(u: &Frac, v: K) -> Option<Frac> {
    let (a, b) = (factors(&u.n)?.1, factors(&u.d)?.1);
    let powers = a.into_iter().map(|(f, e)| (f, e.n)).chain(b.into_iter().map(|(f, e)| (f, -e.n)));
    for (f, n) in powers.filter(|p| p.1.abs() > 1 && p.0.0.len() > 1) {
        let f = Frac::sum(f);
        let q = u.div(&f.pow(n as i32)?.mul(&derive(&f, v)?)?)?;
        if !depends(&q, v) {
            return Some(q.mul(&f.pow(n as i32 + 1)?)?.scale(&Rat::frac(1, n + 1)));
        }
    }
    None
}
/// Splits what has no factors with fractions: x⁴ + 1 = (x² + √2·x + 1)(x² − √2·x + 1), x³ − 2 with ∛2
fn split(p: Coef, conds: &[Cond]) -> Option<Vec<Coef>> {
    let lead = p.last()?.clone();
    let one = Frac::int(1);
    let c: Coef = p.iter().map(|c| c.div(&lead)).collect::<Option<_>>()?;
    let mut out = match &c[..] {
        _ if c.len() <= 3 => return Some(vec![p]),
        [q, a, b, _] if a.is_zero() && b.is_zero() => {
            let r = root(3, q, conds)?;
            vec![vec![r.clone(), one.clone()], vec![r.mul(&r)?, r.neg(), one]]
        }
        [q, a, m, b, _] if a.is_zero() && b.is_zero() => {
            let d = m.mul(m)?.sub(&q.scale(&Rat::int(4)))?;
            if surely(&d.n.mul(&d.d)?, conds).at_least_0() {
                let r = root(2, &d, conds)?;
                [m.add(&r)?, m.sub(&r)?].iter().map(|z| vec![z.scale(&half()), Frac::int(0), one.clone()]).collect()
            } else {
                let k = root(2, q, conds)?;
                let a = root(2, &k.scale(&Rat::int(2)).sub(m)?, conds)?;
                vec![vec![k.clone(), a.clone(), one.clone()], vec![k, a.neg(), one]]
            }
        }
        _ => return None,
    };
    for c in &mut out[0] {
        *c = c.mul(&lead)?;
    }
    Some(out)
}

fn rational(u: &Frac, v: K, conds: &[Cond]) -> Option<Frac> {
    if let Some(f) = chain(u, v) {
        return Some(f);
    }
    let (n, d) = (coefficients(&Frac::sum(u.n.clone()), v)?, coefficients(&Frac::sum(u.d.clone()), v)?);
    let (q, mut r) = divide(&n, &d)?;
    let mut out = Frac::int(0);
    for (i, c) in q.iter().enumerate() {
        out = out.add(&c.mul(&letter(v).pow(i as i32 + 1)?)?.scale(&Rat::frac(1, i as i64 + 1)))?;
    }
    while r.last().is_some_and(Frac::is_zero) {
        r.pop();
    }
    if r.is_empty() {
        return Some(out);
    }
    // Partial fractions: r/d = Σ (… )/pʲ
    let fs = factors(&u.d)?.1;
    let mut parts: Vec<(Coef, u32)> = vec![];
    for (f, e) in &fs {
        let f = Frac::sum(f.clone());
        if !depends(&f, v) {
            continue;
        }
        parts.extend(split(coefficients(&f, v)?, conds)?.into_iter().map(|p| (p, e.n as u32)));
    }
    if d.len() > 14 {
        return None;
    }
    let size = d.len() - 1;
    let mut rows: Vec<Coef> = vec![vec![Frac::int(0); size + 1]; size];
    let mut col = 0;
    let mut names = vec![];
    for (p, e) in &parts {
        for j in 1..=*e {
            // d / pʲ without a rest
            let (q, r) = divide(&d, &power(p, j)?)?;
            if r.iter().any(|c| !same(c, &Frac::int(0))) {
                return None;
            }
            for t in 0..p.len() - 1 {
                for (i, c) in q.iter().enumerate() {
                    if i + t < size {
                        rows[i + t][col] = c.clone();
                    }
                }
                names.push((p.clone(), j, t));
                col += 1;
            }
        }
    }
    for (i, row) in rows.iter_mut().enumerate() {
        row[size] = at(&r, i);
    }
    let x = solve(rows)?;
    let mut i = 0;
    while i < names.len() {
        let (p, j, _) = &names[i];
        if p.len() == 2 {
            out = out.add(&over_line(&x[i], p, *j, v, conds)?)?;
            i += 1;
        } else {
            out = out.add(&over_square(&x[i + 1], &x[i], p, *j, v, conds)?)?;
            i += 2;
        }
    }
    Some(out)
}
fn power(p: &Coef, n: u32) -> Option<Coef> {
    let mut out = vec![Frac::int(1)];
    for _ in 0..n {
        let mut next = vec![Frac::int(0); out.len() + p.len() - 1];
        for (i, a) in out.iter().enumerate() {
            for (j, b) in p.iter().enumerate() {
                next[i + j] = next[i + j].add(&a.mul(b)?)?;
            }
        }
        out = next;
    }
    Some(out)
}
fn divide(n: &Coef, d: &Coef) -> Option<(Coef, Coef)> {
    let mut r = n.clone();
    let mut q = vec![Frac::int(0); (n.len() + 1).saturating_sub(d.len())];
    while r.len() >= d.len() {
        let i = r.len() - d.len();
        let c = r.last()?.div(d.last()?)?;
        for (j, b) in d.iter().enumerate() {
            r[i + j] = r[i + j].sub(&c.mul(b)?)?;
        }
        q[i] = c;
        r.pop();
    }
    Some((q, r))
}
/// The solution of a system of linear equations with exactly one
pub fn solve(mut m: Vec<Coef>) -> Option<Coef> {
    let n = m.len();
    for i in 0..n {
        let j = (i..n).find(|&j| !m[j][i].is_zero())?;
        m.swap(i, j);
        let p = m[i][i].clone();
        for c in m[i].iter_mut().skip(i) {
            *c = c.div(&p)?;
        }
        for j in (0..n).filter(|j| *j != i) {
            let k = m[j][i].clone();
            if k.is_zero() {
                continue;
            }
            for c in i..=n {
                let t = k.mul(&m[i][c])?;
                m[j][c] = m[j][c].sub(&t)?;
            }
        }
    }
    Some(m.into_iter().map(|r| r[n].clone()).collect())
}
/// c / (a v + b)ʲ
fn over_line(c: &Frac, p: &Coef, j: u32, v: K, conds: &[Cond]) -> Option<Frac> {
    let u = build(p, v)?;
    if c.is_zero() {
        return Some(Frac::int(0));
    }
    let c = c.div(&p[1])?;
    if j == 1 { c.mul(&log(&u, conds)?) } else { c.div(&u.pow(j as i32 - 1)?.scale(&Rat::int(1 - i64::from(j)))) }
}
/// (m v + n) / (a v² + b v + c)ʲ
fn over_square(m: &Frac, n: &Frac, p: &Coef, j: u32, v: K, conds: &[Cond]) -> Option<Frac> {
    let u = build(p, v)?;
    let (a, b, c) = (&p[2], &p[1], &p[0]);
    let two = Rat::int(2);
    let slope = a.scale(&two).mul(&letter(v))?.add(b)?;
    let disc = a.mul(c)?.scale(&Rat::int(4)).sub(&b.mul(b)?)?;
    let sign = surely(&disc.n.mul(&disc.d)?, conds);
    // The part with the derivative of the denominator
    let k = m.div(&a.scale(&two))?;
    let mut out = if k.is_zero() {
        Frac::int(0)
    } else if j == 1 {
        // x² − √2·x + 1 is never negative.
        k.mul(&if sign == Sign::Pos && sign_of(a) == Some(1) { ln(&u)? } else { log(&u, conds)? })?
    } else {
        k.div(&u.pow(j as i32 - 1)?.scale(&Rat::int(1 - i64::from(j))))?
    };
    let mut n = n.sub(&k.mul(b)?)?;
    let mut j = i64::from(j);
    while j > 1 && !n.is_zero() {
        let k = n.div(&disc.scale(&Rat::int(j - 1)))?;
        out = out.add(&k.mul(&slope)?.div(&u.pow(j as i32 - 1)?)?)?;
        n = k.mul(a)?.scale(&Rat::int(2 * (2 * j - 3)));
        j -= 1;
    }
    if n.is_zero() {
        return Some(out);
    }
    let t = if sign.at_least_0() {
        let r = no_size(&root(2, &disc, conds)?)?;
        Reader::default().apply(Func::Atan, &[slope.div(&r)?])?.scale(&two).div(&r)?
    } else if sign.at_most_0() {
        let r = no_size(&root(2, &disc.neg(), conds)?)?;
        log(&slope.sub(&r)?, conds)?.sub(&log(&slope.add(&r)?, conds)?)?.div(&r)?
    } else {
        return None;
    };
    out.add(&n.mul(&t)?)
}

/// a in the place of |a|, where the sign does not matter: arctan(x/a)/a
fn no_size(u: &Frac) -> Option<Frac> {
    u.map(&mut |k, e| match &*kernel(k) {
        Kernel::Abs(s) if e.d == 1 => Frac::sum(s.clone()).pow(e.n as i32),
        _ => Frac::power_of(k, e),
    })
}

// ---- Powers, waves and growth ----

/// (a v + b)ⁿ, also for other numbers n: e to the power of n ln(a v + b)
fn powers(u: &Frac, v: K, conds: &[Cond], _: u32) -> Option<Frac> {
    let k = moving(u, v).into_iter().find(|k| matches!(&*kernel(*k), Kernel::Exp(_)))?;
    let Kernel::Exp(w) = &*kernel(k) else { return None };
    let (_, base, n) = super::write::under_log(w)?;
    let (a, _) = linear(&base, v)?;
    if depends(&n, v) {
        return None;
    }
    let e = u.n.degree(k);
    let n = n.scale(&if e.n > 0 { e } else { Power { n: -u.d.degree(k).n, d: u.d.degree(k).d } }.rat());
    let whole = |n: &Frac| exp(&n.mul(&ln(&base)?)?, conds);
    let rest = u.div(&whole(&n)?)?;
    if rest.is_fixed() && !rest.is_zero() || !depends(&rest, v) {
        let m = n.add(&Frac::int(1))?;
        return rest.mul(&if m.is_zero() { ln(&base)? } else { whole(&n)?.mul(&base)?.div(&m)? })?.div(&a);
    }
    // v · vⁿ as one power, for powers of v itself
    let one = coefficients(&rest, v).or_else(|| coefficients(&Frac::int(1).div(&rest)?, v))?;
    let minus = coefficients(&rest, v).is_none();
    if base != letter(v) || one.iter().filter(|c| !c.is_zero()).count() != 1 {
        return None;
    }
    let i = if minus { 1 - one.len() as i32 } else { one.len() as i32 - 1 };
    let m = n.add(&Frac::int(i64::from(i) + 1))?;
    let c = if minus { Frac::int(1).div(one.last()?)? } else { one.last()?.clone() };
    c.mul(&if m.is_zero() { ln(&base)? } else { whole(&n)?.mul(&letter(v).pow(i + 1)?)?.div(&m)? })
}

/// Polynomials times e^(a v + b) times a sine or cosine
fn waves(u: &Frac, v: K, _: &[Cond], _: u32) -> Option<Frac> {
    let hyper = moving(u, v).into_iter().filter(|k| matches!(&*kernel(*k), Kernel::Fn(Func::Sinh | Func::Cosh, _))).count() == 1;
    // Without products of sines, and without powers of e in the denominator
    match multiples(u) {
        Some(m) if !hyper => one_wave(&m, v),
        m => one_wave(u, v).or_else(|| one_wave(&m?, v)),
    }
}
fn one_wave(u: &Frac, v: K) -> Option<Frac> {
    let mut out = Frac::int(0);
    let known = |s: &Sum| -> Option<Mono> {
        let [(m, c)] = &s.0[..] else { return None };
        (c.is_one()).then(|| m.clone())
    };
    let below = known(&u.d)?;
    for (m, c) in &u.n.0 {
        let mut rest = Frac::rat(c.clone());
        let mut grow = Frac::int(0);
        let mut wave: Option<(Func, Frac)> = None;
        let mut n = 0i64;
        for (list, sign) in [(m, 1i64), (&below, -1)] {
            for (k, e) in list {
                let e = Power { n: e.n * sign, d: e.d };
                match &*kernel(*k) {
                    _ if !has(*k, v) => rest = rest.mul(&Frac::power_of(*k, e)?)?,
                    _ if *k == v && e.d == 1 && e.n > 0 => n = e.n,
                    Kernel::Exp(w) => grow = grow.add(&w.scale(&e.rat()))?,
                    Kernel::Fn(f @ (Func::Sin | Func::Cos | Func::Sinh | Func::Cosh), a) if e == Power::ONE && wave.is_none() => wave = Some((*f, a[0].clone())),
                    _ => return None,
                }
            }
        }
        if n > 60 {
            return None;
        }
        let a = if depends(&grow, v) { linear(&grow, v)?.0 } else { Frac::int(0) };
        let b = match &wave {
            Some((_, w)) => linear(w, v)?.0,
            None => Frac::int(0),
        };
        let e = exp(&grow, &[])?;
        if a.is_zero() && b.is_zero() {
            out = out.add(&rest.mul(&letter(v).pow(n as i32 + 1)?)?.scale(&Rat::frac(1, n + 1)))?;
            continue;
        }
        // ∫ e^(av)(p sin + q cos) = e^(av)((ap + bq) sin + (aq − bp) cos)/(a² + b²), and nearly the same for sinh and cosh
        let round = !matches!(wave, Some((Func::Sinh | Func::Cosh, _)));
        let sign = Rat::int(if round { 1 } else { -1 });
        let below = a.mul(&a)?.add(&b.mul(&b)?.scale(&sign))?;
        if below.is_zero() {
            return None;
        }
        let (mut p, mut q) = match &wave {
            Some((Func::Cos | Func::Cosh, _)) | None => (Frac::int(0), Frac::int(1)),
            _ => (Frac::int(1), Frac::int(0)),
        };
        let (mut sin, mut cos) = (Frac::int(0), Frac::int(0));
        let mut c = Frac::int(1);
        for i in 0..=n {
            (p, q) = (a.mul(&p)?.add(&b.mul(&q)?.scale(&sign))?.div(&below)?, a.mul(&q)?.sub(&b.mul(&p)?)?.div(&below)?);
            let t = c.mul(&letter(v).pow((n - i) as i32)?)?;
            sin = sin.add(&t.mul(&p)?)?;
            cos = cos.add(&t.mul(&q)?)?;
            c = c.scale(&Rat::int(i - n));
        }
        let sum = match &wave {
            Some((_, w)) if round => sin.mul(&sine(w, false)?)?.add(&cos.mul(&sine(w, true)?)?)?,
            Some((_, w)) => {
                let mut rd = Reader::default();
                sin.mul(&rd.apply(Func::Sinh, std::slice::from_ref(w))?)?.add(&cos.mul(&rd.apply(Func::Cosh, std::slice::from_ref(w))?)?)?
            }
            None => cos,
        };
        out = out.add(&rest.mul(&e)?.mul(&sum)?)?;
    }
    Some(out)
}

// ---- Roots ----

/// Everything with v and one root of a v + b: v = (yⁿ − b)/a
fn line_root(u: &Frac, v: K, conds: &[Cond], depth: u32) -> Option<Frac> {
    let ks: Vec<K> = moving(u, v).into_iter().filter(|k| *k != v).collect();
    let [k] = ks[..] else { return None };
    let Kernel::Root(n, s) = &*kernel(k) else { return None };
    let (a, b) = linear(&Frac::sum(s.clone()), v)?;
    let (y, yk) = fresh(depth);
    let x = y.pow(*n as i32)?.sub(&b)?.div(&a)?;
    let w = swap(&swap(u, k, &y)?, v, &x)?.mul(&y.pow(*n as i32 - 1)?)?.scale(&Rat::int(i64::from(*n))).div(&a)?;
    let more = if n % 2 == 0 { vec![Cond::NonNeg(Sum::kernel(yk))] } else { vec![] };
    back(&integral(&w, yk, &more, depth + 1)?, yk, &Frac::sum(Sum::kernel(k)), conds)
}
fn fresh(depth: u32) -> (Frac, K) {
    let y = Kernel::Letter(format!("\u{1}u{depth}").into());
    (Frac::of(y.clone()), number_of(y))
}
/// Puts the old formula in the place of the new letter.
fn back(f: &Frac, y: K, by: &Frac, conds: &[Cond]) -> Option<Frac> {
    into(f, y, by, &mut Reader { conds: conds.to_vec(), nowhere: false })
}

/// Polynomials and one square root of a v² + b v + c
fn square_root(u: &Frac, v: K, conds: &[Cond], depth: u32) -> Option<Frac> {
    let ks: Vec<K> = moving(u, v).into_iter().filter(|k| *k != v).collect();
    let [k] = ks[..] else { return None };
    let Kernel::Root(2, s) = &*kernel(k) else { return None };
    let sf = Frac::sum(s.clone());
    let c = coefficients(&sf, v)?;
    let [_, b, a] = &c[..] else { return None };
    if has_kernel(&u.d, k) {
        return None;
    }
    let part = |e: i64| u.n.along(k).into_iter().find(|p| p.0 == Power::int(e)).map(|p| p.1);
    let rest = match part(0) {
        Some(p) => integral(&Frac::new(p, u.d.clone())?, v, conds, depth + 1)?,
        None => Frac::int(0),
    };
    // p · √s / d = (p s / d) / √s
    let p = Frac::new(part(1)?, u.d.clone())?.mul(&sf)?;
    let mut r = coefficients(&p, v)?;
    let r2 = letter_of(k);
    let ds = derive(&sf, v)?.scale(&half());
    let mut q = Frac::int(0);
    while r.len() > 1 {
        let j = r.len() - 2;
        let c = r.last()?.div(&a.scale(&Rat::int(j as i64 + 1)))?;
        let t = c.mul(&letter(v).pow(j as i32)?)?;
        let gone = derive(&t, v)?.mul(&sf)?.add(&t.mul(&ds)?)?;
        q = q.add(&t)?;
        r = coefficients(&build(&r, v)?.sub(&gone)?, v)?;
        if r.len() > j + 1 {
            return None;
        }
    }
    let mut out = rest.add(&q.mul(&r2)?)?;
    if let Some(l) = r.first().filter(|l| !l.is_zero()) {
        let slope = a.scale(&Rat::int(2)).mul(&letter(v))?.add(b)?;
        let sign = surely(&a.n.mul(&a.d)?, conds);
        let one = if sign == Sign::Pos {
            let ra = root(2, a, conds)?;
            log(&slope.div(&ra.scale(&Rat::int(2)))?.add(&r2)?, conds)?.div(&ra)?
        } else if sign == Sign::Neg {
            let ra = root(2, &a.neg(), conds)?;
            let d = b.mul(b)?.sub(&a.mul(&c[0])?.scale(&Rat::int(4)))?;
            Reader::default().apply(Func::Asin, &[slope.neg().div(&root(2, &d, conds)?)?])?.div(&ra)?
        } else {
            return None;
        };
        out = out.add(&l.mul(&one)?)?;
    }
    Some(out)
}
fn letter_of(k: K) -> Frac {
    Frac::sum(Sum::kernel(k))
}
fn has_kernel(s: &Sum, k: K) -> bool {
    s.kernels().contains(&k)
}

/// |a v + b| times something: the integral must not jump where it is 0.
fn size(u: &Frac, v: K, conds: &[Cond], depth: u32) -> Option<Frac> {
    let k = moving(u, v).into_iter().find(|k| matches!(&*kernel(*k), Kernel::Abs(_)))?;
    let Kernel::Abs(s) = &*kernel(k) else { return None };
    let sf = Frac::sum(s.clone());
    let (a, b) = linear(&sf, v)?;
    if has_kernel(&u.d, k) {
        return None;
    }
    let mut out = Frac::int(0);
    for (e, c) in u.n.along(k) {
        let c = Frac::new(c, u.d.clone())?;
        if e.n == 0 {
            out = out.add(&integral(&c, v, conds, depth + 1)?)?;
            continue;
        }
        let g = integral(&c.mul(&sf)?, v, conds, depth + 1)?;
        let edge = b.neg().div(&a)?;
        let g = match super::zeros::put(&g, v, &edge) {
            Ok(h) => g.sub(&h)?,
            Err(_) => g,
        };
        out = out.add(&letter_of(k).mul(&g)?.div(&sf)?)?;
    }
    Some(out)
}

// ---- Substitution ----

/// y in the place of a formula with v, so that v is gone everywhere
struct Swap {
    v: K,
    /// This is y.
    w: Frac,
    y: Frac,
    /// y to the power of this is the kernel.
    own: Option<(K, i64)>,
    /// Which power of which kernel is which formula with y? x² = y² − 1 for y = √(x² + 1), eˣ = y² + 1 for y = √(eˣ − 1)
    inverse: Option<(K, i64, Frac)>,
    rd: Reader,
}
impl Swap {
    fn new(v: K, w: Frac, own: Option<(K, i64)>, y: K) -> Option<Swap> {
        let more = own.and_then(|(k, _)| match &*kernel(k) {
            Kernel::Exp(_) => Some(Cond::Pos(Sum::kernel(y))),
            Kernel::Abs(_) => Some(Cond::NonNeg(Sum::kernel(y))),
            Kernel::Root(n, _) if n % 2 == 0 => Some(Cond::NonNeg(Sum::kernel(y))),
            _ => None,
        });
        let conds: Vec<Cond> = more.into_iter().collect();
        let y = letter(y);
        let from = |s: &Sum, y: &Frac| {
            let k = if let [k] = moving(&Frac::sum(s.clone()), v)[..] { k } else { return None };
            let (m, a, b) = binomial(s, k)?;
            Some((k, m, y.sub(&b)?.div(&a)?))
        };
        let mut inverse = if w.d.is_one() { from(&w.n, &y) } else { None };
        if let (None, [(m, c)], true) = (&inverse, &w.n.0[..], w.d.is_one())
            && let [(k, e)] = m[..]
        {
            let z = y.scale(&c.inv());
            inverse = match &*kernel(k) {
                Kernel::Root(n, s) if e == Power::ONE => from(s, &z.pow(*n as i32)?),
                Kernel::Exp(u) if u.d.is_one() => from(&u.n, &ln(&z)?.scale(&e.rat().inv())),
                Kernel::Fn(Func::Ln, u) if e == Power::ONE && u[0].d.is_one() => from(&u[0].n, &exp(&z, &[])?),
                _ => None,
            };
        }
        Some(Swap { v, w, y, own, inverse, rd: Reader { conds, nowhere: false } })
    }
    fn to(&mut self, q: &Frac) -> Option<Frac> {
        q.map(&mut |k, e| {
            if !has(k, self.v) {
                return Frac::power_of(k, e);
            }
            if let Some((o, step)) = self.own && o == k {
                return if step % e.d == 0 { self.y.pow((e.n * step / e.d).try_into().ok()?) } else { None };
            }
            if let Some((o, m, z)) = &self.inverse && *o == k && e.d == 1 && e.n % m == 0 {
                return z.pow((e.n / m).try_into().ok()?);
            }
            if k == self.v {
                return None;
            }
            let r = match &*kernel(k) {
                Kernel::Exp(z) => return exp(&self.part(z)?.scale(&e.rat()), &self.rd.conds),
                Kernel::Root(n, s) => {
                    let z = self.part(&Frac::sum(s.clone()))?;
                    if n % 2 == 0 {
                        self.rd.not_negative(&z)?;
                    }
                    root(*n, &z, &self.rd.conds)?
                }
                Kernel::Abs(s) => abs(&self.part(&Frac::sum(s.clone()))?, &self.rd.conds, false)?,
                Kernel::Fn(Func::Sin, a) => sine(&self.part(&a[0])?, false)?,
                Kernel::Fn(Func::Cos, a) => sine(&self.part(&a[0])?, true)?,
                Kernel::Fn(f, a) if a.len() == 1 => {
                    let z = self.part(&a[0])?;
                    self.rd.apply(*f, &[z])?
                }
                _ => return None,
            };
            r.pow(e.n.try_into().ok()?)
        })
    }
    /// A formula inside of another one, also a multiple of w and a constant
    fn part(&mut self, z: &Frac) -> Option<Frac> {
        let line = || -> Option<Frac> {
            let (m, c) = self.w.n.0.iter().find(|t| t.0.iter().any(|p| has(p.0, self.v)))?;
            let d = z.n.0.iter().find(|t| t.0 == *m)?.1.div(c);
            let rest = z.sub(&self.w.scale(&d))?;
            if depends(&rest, self.v) { None } else { self.y.scale(&d).add(&rest) }
        };
        line().or_else(|| self.to(z))
    }
}
/// m, a and b of a vᵐ + b
fn binomial(s: &Sum, v: K) -> Option<(i64, Frac, Frac)> {
    match &s.along(v)[..] {
        [(m, a), (e0, b)] | [(e0, b), (m, a)] if e0.n == 0 && m.d == 1 => Some((m.n, Frac::sum(a.clone()), Frac::sum(b.clone()))),
        [(m, a)] if m.d == 1 && m.n > 0 => Some((m.n, Frac::sum(a.clone()), Frac::int(0))),
        _ => None,
    }.filter(|(_, a, b)| !depends(a, v) && !depends(b, v))
}

/// Something times the derivative of a part of it: sin⁵(x) cos(x), ln(x)/x, eˣ/(eˣ + 1), x e^(x²), sin(√x)/√x
fn substitution(u: &Frac, v: K, conds: &[Cond], depth: u32) -> Option<Frac> {
    // The denominator first: tan(x) = sin(x)/cos(x)
    let mut ks = moving(&Frac::sum(u.d.clone()), v);
    for k in moving(u, v) {
        if !ks.contains(&k) {
            ks.push(k);
        }
    }
    let mut list: Vec<(Frac, Option<(K, i64)>)> = vec![];
    for &k in ks.iter().filter(|k| **k != v) {
        // Powers of e can be fractions: y = e^(x/2)
        let powers = u.n.0.iter().chain(&u.d.0).flat_map(|t| &t.0).filter(|p| p.0 == k);
        let step = powers.fold(1, |s, p| s / Int::of(s).gcd(&Int::of(p.1.d)).small().unwrap_or(1) * p.1.d);
        list.push((Frac::power_of(k, Power::new(1, step)?)?, Some((k, step))));
    }
    for &k in ks.iter().filter(|k| **k != v) {
        let mut push = |w: &Frac| {
            if depends(w, v) && *w != letter(v) && !list.iter().any(|l| l.0 == *w) {
                list.push((w.clone(), None));
            }
        };
        match &*kernel(k) {
            Kernel::Exp(w) => push(w),
            Kernel::Root(_, s) | Kernel::Abs(s) => push(&Frac::sum(s.clone())),
            Kernel::Fn(_, a) => a.iter().for_each(push),
            _ => {}
        }
    }
    let mut found: Vec<Frac> = vec![];
    for (w, own) in list {
        let q = u.div(&derive(&w, v)?)?;
        let mut tries = vec![q.clone()];
        if let Some((k, _)) = own {
            match &*kernel(k) {
                Kernel::Fn(Func::Sin | Func::Sinh, _) => tries.extend(pythagoras(&q, Func::Cos)),
                Kernel::Fn(Func::Cos | Func::Cosh, _) => tries.extend(pythagoras(&q, Func::Sin)),
                _ => {}
            }
        }
        let (_, yk) = fresh(depth);
        for q in tries {
            let one = || {
                let mut s = Swap::new(v, w.clone(), own, yk)?;
                let g = s.to(&q)?;
                back(&integral(&g, yk, &s.rd.conds, depth + 1)?, yk, &w, conds)
            };
            if let Some(f) = attempt(usize::MAX, one).filter(|f| fits(f, u, v, conds)) {
                found.push(f);
                break;
            }
        }
        if !found.is_empty() && depth > 0 || found.len() > 2 {
            break;
        }
    }
    found.into_iter().min_by_key(|f| length(f, v, conds))
}

// ---- By parts ----

/// ln(x), x arctan(x), x² ln(x)², x/cos²(x)
fn by_parts(u: &Frac, v: K, conds: &[Cond], depth: u32) -> Option<Frac> {
    let is = |k: &K| matches!(&*kernel(*k), Kernel::Fn(Func::Ln | Func::Atan | Func::Asin | Func::Acos, _));
    let Some(k) = moving(u, v).into_iter().find(is) else {
        // xⁿ times something with a known antiderivative
        let e = u.n.common().into_iter().find(|p| p.0 == v)?.1;
        let g = u.div(&Frac::power_of(v, e)?)?;
        if depth > 3 || e.n > 6 {
            return None;
        }
        let g = integral(&g, v, conds, depth + 2)?;
        let p = letter(v);
        return p.pow(e.n as i32)?.mul(&g)?.sub(&integral(&p.pow(e.n as i32 - 1)?.mul(&g)?, v, conds, depth + 2)?.scale(&Rat::int(e.n)));
    };
    if has_kernel(&u.d, k) || u.n.0.len() > 1 && u.n.along(k).len() > 1 {
        return None;
    }
    let list = u.n.along(k);
    let [(e, p)] = &list[..] else { return None };
    let (e, p) = (*e, Frac::new(p.clone(), u.d.clone())?);
    if e.d != 1 || e.n > 12 {
        return None;
    }
    let mut q = integral(&p, v, conds, depth + 1)?;
    if let Kernel::Fn(Func::Ln, w) = &*kernel(k)
        && let Some((a, b)) = linear(&w[0], v)
        && coefficients(&q, v).is_some()
    {
        // The constant that makes the rest simple: (x + 1) ln(x + 1) − x
        q = q.sub(&super::zeros::put(&q, v, &b.neg().div(&a)?).ok()?)?;
    }
    let l = letter_of(k);
    let next = q.mul(&l.pow(e.n as i32 - 1)?)?.mul(&derive(&l, v)?)?.scale(&Rat::int(e.n));
    q.mul(&l.pow(e.n as i32)?)?.sub(&integral(&next, v, conds, depth + 1)?)
}

/// The angle, sine and cosine that are the only ones
fn angle(u: &Frac, v: K) -> Option<(Frac, K, K)> {
    let mut angle: Option<Frac> = None;
    for k in moving(u, v) {
        let Kernel::Fn(Func::Sin | Func::Cos, a) = &*kernel(k) else { return None };
        if angle.as_ref().is_some_and(|w| *w != a[0]) {
            return None;
        }
        angle = Some(a[0].clone());
    }
    let w = angle?;
    linear(&w, v)?;
    let k = |f| number_of(Kernel::Fn(f, vec![w.clone()]));
    let (s, c) = (k(Func::Sin), k(Func::Cos));
    Some((w, s, c))
}
/// An antiderivative in y = tan(t), as one in t. The arctan of tan(t) is t, and arctan(c tan(t)) does not jump either when
/// it is written as t + arctan(…).
fn from_tangent(f: &Frac, yk: K, t: &Frac, conds: &[Cond]) -> Option<Frac> {
    let double = t.scale(&Rat::int(2));
    let (s, c) = (sine(&double, false)?, sine(&double, true)?);
    let one = Frac::int(1);
    let f = f.map(&mut |k, e| {
        if let Kernel::Fn(Func::Atan, z) = &*kernel(k)
            && let Some((a, d)) = linear(&z[0], yk)
        {
            let minus = sign_of(&a)? < 0;
            let (a, d) = if minus { (a.neg(), d.neg()) } else { (a, d) };
            let mut top = a.sub(&one)?.mul(&s)?.add(&d.mul(&one.add(&c)?)?)?;
            let mut below = a.add(&one)?.add(&one.sub(&a)?.mul(&c)?)?.add(&d.mul(&s)?)?;
            // sin(x)/(cos(x) + 2 + √3) without numbers in front
            if d.is_zero() && a != one {
                let k = one.sub(&a)?;
                let plain = |f: Frac| super::simplify::no_roots_below(&f).unwrap_or(f);
                (top, below) = (s.neg(), c.add(&plain(one.add(&a)?.div(&k)?))?);
            }
            let r = t.add(&Reader::default().apply(Func::Atan, &[top.div(&below)?])?)?;
            return (if minus { r.neg() } else { r }).pow(e.n as i32);
        }
        Frac::power_of(k, e)
    })?;
    let f = back(&f, yk, &sine(t, false)?.div(&sine(t, true)?)?, conds)?;
    // ln(1 + tan²(t)) = −ln(cos²(t))
    let terms = |z: &Frac| z.n.0.len() + z.d.0.len();
    f.map(&mut |k, e| {
        if let Kernel::Fn(Func::Ln, z) = &*kernel(k)
            && let Some(z) = pythagoras(&z[0], Func::Sin).filter(|p| terms(p) < terms(&z[0]))
        {
            return ln(&z)?.pow(e.n.try_into().ok()?);
        }
        Frac::power_of(k, e)
    })
}
/// 1/cos(x): ln|tan(x/2 + π/4)|
fn secant(u: &Frac, v: K, conds: &[Cond], _: u32) -> Option<Frac> {
    let (w, _, c) = angle(u, v)?;
    if !u.n.is_one() || u.d != Sum::kernel(c) {
        return None;
    }
    let t = w.scale(&half()).add(&pi().scale(&Rat::frac(1, 4)))?;
    log(&sine(&t, false)?.div(&sine(&t, true)?)?, conds)?.div(&linear(&w, v)?.0)
}
/// Quotients of sines and cosines where the signs of both can change together, as functions of the tangent
fn tangent(u: &Frac, v: K, conds: &[Cond], depth: u32) -> Option<Frac> {
    let (w, s, c) = angle(u, v)?;
    let (y, yk) = fresh(depth);
    let below = Frac::int(1).add(&y.pow(2)?)?;
    let of = |m: &Mono| m.iter().filter(|p| p.0 == s || p.0 == c).map(|p| p.1.n).sum::<i64>();
    let odd = |s0: &Sum| -> Option<i64> {
        let first = of(&s0.0.first()?.0).rem_euclid(2);
        s0.0.iter().all(|t| of(&t.0).rem_euclid(2) == first).then_some(first)
    };
    let p = odd(&u.n)?;
    if odd(&u.d)? != p {
        return None;
    }
    // sin = y cos, and cos² = 1/(1 + y²)
    let to = |s0: &Sum| s0.0.iter().try_fold(Frac::int(0), |out, (m, k)| {
        let f = m.iter().try_fold(Frac::rat(k.clone()), |f, (k, e)| {
            if *k == s { f.mul(&y.pow(e.n as i32)?) } else if *k == c { Some(f) } else { f.mul(&Frac::power_of(*k, *e)?) }
        })?;
        out.add(&f.div(&below.pow(((of(m) + p) / 2) as i32)?)?)
    });
    let g = to(&u.n)?.div(&to(&u.d)?)?.div(&below)?.div(&linear(&w, v)?.0)?;
    from_tangent(&integral(&g, yk, &[], depth + 1)?, yk, &w, conds)
}
/// All other quotients, as functions of y = tan(w/2) = sin(w)/(1 + cos(w))
fn half_angle(u: &Frac, v: K, conds: &[Cond], depth: u32) -> Option<Frac> {
    let (w, s, c) = angle(u, v)?;
    let (y, yk) = fresh(depth);
    let one = Frac::int(1);
    let below = one.add(&y.pow(2)?)?;
    let sin = y.scale(&Rat::int(2)).div(&below)?;
    let cos = one.sub(&y.pow(2)?)?.div(&below)?;
    let g = swap(&swap(u, s, &sin)?, c, &cos)?.mul(&sin)?.div(&y)?.div(&linear(&w, v)?.0)?;
    from_tangent(&integral(&g, yk, &[], depth + 1)?, yk, &w.scale(&half()), conds)
}

// ---- Everything else ----

/// Supposes how the answer looks, with unknown numbers in front of everything that could be in it, and finds the numbers:
/// eˣ/x for (x − 1) eˣ/x²
fn ansatz(u: &Frac, v: K, _: &[Cond], depth: u32) -> Option<Frac> {
    if depth > 1 {
        return None;
    }
    let mut ks = moving(u, v);
    let mut i = 0;
    while i < ks.len() {
        for k in moving(&derive(&letter_of(ks[i]), v)?, v) {
            if !ks.contains(&k) {
                ks.push(k);
            }
        }
        i += 1;
    }
    if !ks.contains(&v) {
        ks.push(v);
    }
    let special = |k: K| matches!(&*kernel(k), Kernel::Exp(_) | Kernel::Root(..) | Kernel::Abs(_));
    let (mut below, mut logs) = (Frac::int(1), vec![]);
    for (f, e) in factors(&u.d)?.1 {
        let one = if let [(m, _)] = &f.0[..] { m.first().copied() } else { None };
        let f = Frac::sum(f);
        if !depends(&f, v) {
            continue;
        }
        if one.is_some_and(|(k, _)| special(k)) {
            below = below.mul(&Frac::power_of(one?.0, e)?)?;
        } else {
            below = below.mul(&f.pow(e.n as i32 - 1)?)?;
            logs.push(log(&f, &[])?);
        }
    }
    let below_n = below.n.clone();
    let mut tops = vec![Frac::int(1)];
    let size = |s: &Sum, k: K| s.degree(k).floor();
    let mut total = 0;
    for &k in &ks {
        let grows = k == v || matches!(&*kernel(k), Kernel::Fn(Func::Ln | Func::Atan | Func::Asin | Func::Acos, _));
        let most = (size(&u.n, k) + i64::from(grows)).max(size(&below_n, k)).max(i64::from(matches!(&*kernel(k), Kernel::Fn(Func::Sin | Func::Cos, _))));
        total = total.max(most);
        let mut next = vec![];
        for t in &tops {
            for e in 0..=most {
                next.push(t.mul(&letter_of(k).pow(e as i32)?)?);
            }
        }
        tops = next;
        if tops.len() > 60 {
            return None;
        }
    }
    let mut basis = tops.into_iter().filter(|t| depends(t, v) || !below.is_fixed()).map(|t| t.div(&below)).collect::<Option<Vec<_>>>()?;
    basis.extend(logs);
    let mut all = basis.iter().map(|b| derive(b, v)).collect::<Option<Vec<_>>>()?;
    all.push(u.clone());
    // All over the same denominator
    let mut d = Sum::one();
    for f in &all {
        d = d.mul(&f.d.div_exact(&gcd(&d, &f.d)?)?)?;
    }
    let mut rows: Vec<(Mono, Coef)> = vec![];
    let n = all.len();
    for (i, f) in all.iter().enumerate() {
        let s = circle(&f.n.mul(&d.div_exact(&f.d)?)?)?;
        for (m, c) in s.0 {
            let (still, m): (Mono, Mono) = m.into_iter().partition(|p| !has(p.0, v));
            let c = Frac::sum(Sum(vec![(still, c)]));
            let j = rows.iter().position(|r| r.0 == m).unwrap_or_else(|| {
                rows.push((m, vec![Frac::int(0); n]));
                rows.len() - 1
            });
            rows[j].1[i] = rows[j].1[i].add(&c)?;
        }
    }
    let x = any_solution(rows.into_iter().map(|r| r.1).collect())?;
    x.iter().zip(&basis).filter(|p| !p.0.is_zero()).try_fold(Frac::int(0), |s, (c, b)| s.add(&c.mul(b)?))
}
/// Without higher powers of cosines: cos² = 1 − sin², cosh² = 1 + sinh²
fn circle(s: &Sum) -> Option<Sum> {
    let mut s = s.clone();
    for k in s.kernels() {
        let (other, sign) = match &*kernel(k) {
            Kernel::Fn(Func::Cos, a) => (Kernel::Fn(Func::Sin, a.clone()), -1),
            Kernel::Fn(Func::Cosh, a) => (Kernel::Fn(Func::Sinh, a.clone()), 1),
            _ => continue,
        };
        if s.degree(k).n < 2 {
            continue;
        }
        let q = Sum::one().add(&Sum::kernel(number_of(other)).pow(2)?.scale(&Rat::int(sign)));
        let mut out = Sum::zero();
        for (e, c) in s.along(k) {
            let c = c.mul(&q.pow((e.n / 2) as u32)?)?;
            out = out.add(&if e.n % 2 == 1 { c.mul(&Sum::kernel(k))? } else { c });
        }
        s = out;
    }
    Some(s)
}
/// One solution of a system of linear equations, with zeros where everything is possible
pub fn any_solution(mut m: Vec<Coef>) -> Option<Coef> {
    let n = m.first()?.len() - 1;
    let mut at = vec![];
    for c in 0..n {
        let i = at.len();
        let Some(j) = (i..m.len()).find(|&j| !m[j][c].is_zero()) else { continue };
        m.swap(i, j);
        let p = m[i][c].clone();
        for x in &mut m[i] {
            *x = x.div(&p)?;
        }
        let row = m[i].clone();
        for (_, r) in m.iter_mut().enumerate().filter(|r| r.0 != i) {
            let k = r[c].clone();
            if k.is_zero() {
                continue;
            }
            for (x, y) in r.iter_mut().zip(&row).filter(|p| !p.1.is_zero()) {
                *x = x.sub(&k.mul(y)?)?;
            }
        }
        at.push(c);
    }
    if m[at.len()..].iter().any(|r| !r[n].is_zero()) {
        return None;
    }
    let mut out = vec![Frac::int(0); n];
    for (i, c) in at.into_iter().enumerate() {
        out[c] = m[i][n].clone();
    }
    Some(out)
}

/// (e²ˣ − e⁻²ˣ)/2 = sinh(2x)
fn hyperbolic(f: &Frac) -> Option<Frac> {
    // With all powers of e in the numerator
    let [(below, c)] = &f.d.0[..] else { return None };
    let mut out = Frac::int(0);
    let mut list: Vec<(Frac, Frac)> = vec![];
    for (m, k) in &f.n.0 {
        let (mut up, mut rest) = (Frac::int(0), Frac::rat(k.div(c)));
        for (list, sign) in [(m, 1), (below, -1)] {
            for (k, e) in list {
                let e = Power { n: e.n * sign, d: e.d };
                match &*kernel(*k) {
                    Kernel::Exp(w) => up = up.add(&w.scale(&e.rat()))?,
                    _ => rest = rest.mul(&Frac::power_of(*k, e)?)?,
                }
            }
        }
        if up.is_zero() { out = out.add(&rest)? } else { list.push((up, rest)) }
    }
    while let Some((up, c)) = list.pop() {
        let minus = up.neg();
        let i = list.iter().position(|l| l.0 == minus)?;
        let d = list.remove(i).1;
        let (up, sign) = if minus_first(&up) { (minus, 1) } else { (up, -1) };
        // c eᵘ + d e⁻ᵘ
        let f = if c == d { Func::Cosh } else if c == d.neg() { Func::Sinh } else { return None };
        let k = if f == Func::Sinh { c.scale(&Rat::int(-2 * sign)) } else { c.scale(&Rat::int(2)) };
        out = out.add(&k.mul(&Reader::default().apply(f, &[up])?)?)?;
    }
    Some(out)
}

/// About how long an antiderivative is, without a look at every way to write it
fn length(f: &Frac, v: K, conds: &[Cond]) -> usize {
    let w = Writer(conds);
    let all = w.expanded(f).into_iter().chain(w.terms(f, v)).chain(w.factored(f, true));
    all.map(|e| cost(&e)).min().unwrap_or(usize::MAX)
}
/// Different ways to write an antiderivative, the best first. In school it is a sum: x³/3 + x², not x²(x + 3)/3.
fn written(f: &Frac, v: K, conds: &[Cond]) -> Vec<Expr> {
    let w = Writer(conds);
    let terms = w.terms(f, v);
    let mut list = vec![];
    if moving(f, v) == [v] && f.d.is_fixed() {
        // (2x + 1)⁶/12
        if factors(&f.n).is_some_and(|f| f.1.iter().any(|f| f.1.n > 2 && f.0.0.len() > 1)) {
            list.extend(w.factored(f, true));
        }
    } else {
        list.extend(forms(f, conds));
    }
    list.sort_by_key(cost);
    let i = terms.as_ref().map(|t| cost(t).saturating_sub(5)).map_or(0, |c| list.iter().position(|e| cost(e) >= c).unwrap_or(list.len()));
    list.splice(i..i, terms);
    list
}

/// An antiderivative of an expression, without the constant
pub fn antiderivative(e: &Expr, x: &Expr) -> Option<Expr> {
    let v = super::solve::unknown(x)?;
    plain_waves(e, x, v).or_else(|| parted(e, x, v, &[])).or_else(|| by_cases(e, x, v, &[]))
}
/// sin(2x) is written as 2 sin(x) cos(x) inside, and its antiderivative is sin²(x). But who writes sin(2x) wants −cos(2x)/2.
fn plain_waves(e: &Expr, x: &Expr, v: K) -> Option<Expr> {
    let mut terms: Vec<(Expr, bool)> = vec![];
    let mut todo = vec![(e.clone(), false)];
    while let Some((e, minus)) = todo.pop() {
        match e {
            Expr::Bin('+', a, b) => todo.extend([(*b, minus), (*a, minus)]),
            Expr::Bin('-', a, b) => todo.extend([(*b, !minus), (*a, minus)]),
            Expr::Neg(a) => todo.push((*a, !minus)),
            e => terms.push((e, minus)),
        }
    }
    // c · sin(n x + b)
    let wave = |e: &Expr| -> Option<Expr> {
        let (mut c, mut f) = (vec![], None);
        let mut todo = vec![e];
        while let Some(e) = todo.pop() {
            match e {
                Expr::Bin('*', a, b) => todo.extend([&**b, &**a]),
                Expr::Fn(g @ (Func::Sin | Func::Cos), u) if f.is_none() => f = Some((*g, u[0].clone())),
                e if !super::check::letters(e).contains(x) => c.push(e.clone()),
                _ => return None,
            }
        }
        let (g, u) = f?;
        let (a, _) = linear(&Reader::default().read(&u)?, v)?;
        if a.as_rat().is_none_or(|a| a.abs().is_one()) {
            return None;
        }
        let k = c.iter().try_fold(Frac::int(1), |k, c| k.mul(&Reader::default().read(c)?))?.div(&a)?;
        let (k, by) = if g == Func::Sin { (k.neg(), Func::Cos) } else { (k, Func::Sin) };
        let minus = k.n.0.len() == 1 && k.n.0[0].1.sign() < 0;
        let k = if minus { k.neg() } else { k };
        let w = Expr::Fn(by, vec![u]);
        let top = |t: &Sum| super::write::Writer(&[]).frac(&Frac::sum(t.clone()));
        let scale = k.n.content().d;
        let (n, d) = (k.n.scale(&Rat::whole(scale.clone())), k.d.scale(&Rat::whole(scale)));
        let w = if n.is_one() { w } else { Expr::Bin('*', Box::new(top(&n)), Box::new(w)) };
        let w = if d.is_one() { w } else { Expr::Bin('/', Box::new(w), Box::new(top(&d))) };
        Some(if minus { super::write::neg(w) } else { w })
    };
    if !terms.iter().any(|t| wave(&t.0).is_some()) {
        return None;
    }
    let mut out: Option<Expr> = None;
    for (t, minus) in &terms {
        let f = match wave(t) {
            Some(f) => f,
            None => smooth(t, x, v, &[]).filter(|f| !matches!(f, Expr::Cmd(..)))?,
        };
        let f = if *minus { super::write::neg(f) } else { f };
        out = Some(match out {
            Some(o) => super::write::sum_of(o, f),
            None => f,
        });
    }
    let out = out?;
    let mut r = Reader::default();
    let u = r.read(e)?;
    if !fits(&Reader::default().read(&out)?, &u, v, &r.conds) {
        return None;
    }
    everywhere(&out, &r.conds, &[], v, &mut vec![])
}
/// 1/(x² + a) has another antiderivative for a > 0 than for a < 0.
fn by_cases(e: &Expr, x: &Expr, v: K, known: &[Cond]) -> Option<Expr> {
    if known.len() > 1 || matches!(e, Expr::Cmd(..)) || super::check::letters(e).iter().all(|l| l == x) {
        return None;
    }
    let mut r = Reader { conds: known.to_vec(), nowhere: false };
    let u = r.read(e)?;
    let mut list: Vec<Sum> = vec![];
    let mut add = |f: &Frac| {
        if let Some([c, b, a]) = coefficients(f, v).as_deref()
            && let Some(d) = a.mul(c).and_then(|d| d.scale(&Rat::int(4)).sub(&b.pow(2)?))
        {
            for s in [&d, a] {
                if let Some(s) = s.n.mul(&s.d).map(|s| s.scale(&s.content().abs().inv())) && !s.is_fixed() && surely(&s, &r.conds) == Sign::Unknown && !list.contains(&s) {
                    list.push(s);
                }
            }
        }
    };
    factors(&u.d)?.1.iter().for_each(|f| add(&Frac::sum(f.0.clone())));
    for k in moving(&u, v) {
        if let Kernel::Root(2, s) = &*kernel(k) {
            add(&Frac::sum(s.clone()));
        }
    }
    for s in list {
        let side = |s: Sum| -> Option<Vec<Expr>> {
            let c = Cond::Pos(s);
            let known = [known, std::slice::from_ref(&c)].concat();
            let f = attempt(1_500_000, || smooth(e, x, v, &known)).or_else(|| by_cases(e, x, v, &known))?;
            let c = super::simplify::all('∧', super::solve::said(vec![c], &[]))?;
            Some(match f {
                Expr::Cmd(Op::If, _, p) => p.chunks(2).map(|p| if let [d, f] = p { Some([Expr::Bin('∧', Box::new(c.clone()), Box::new(d.clone())), f.clone()]) } else { None }).collect::<Option<Vec<_>>>()?.concat(),
                f => vec![c, f],
            })
        };
        // √(a − x²) has values for a > 0 only.
        let dead = |s: Sum| {
            let mut r = Reader { conds: [known, &[Cond::Pos(s)]].concat(), nowhere: false };
            r.read(e).is_none() && r.nowhere
        };
        for s in [s.clone(), s.neg()] {
            if dead(s.neg()) {
                return Some(Expr::Cmd(Op::If, crate::ops::Kind::Num, side(s)?));
            }
        }
        if let (Some(a), Some(b)) = (side(s.clone()), side(s.neg())) {
            if a.len() == 2 && b.len() == 2 && a[1] == b[1] {
                return Some(only(super::simplify::all('∧', super::solve::said(vec![Cond::NonZero(s)], &[])), a[1].clone()));
            }
            return Some(Expr::Cmd(Op::If, crate::ops::Kind::Num, [a, b].concat()));
        }
    }
    None
}
/// The same for a function in pieces, if these conditions are known
fn parted(e: &Expr, x: &Expr, v: K, known: &[Cond]) -> Option<Expr> {
    let Expr::Cmd(Op::If, k, p) = e else { return smooth(e, x, v, known) };
    if let [c, a] = &p[..] {
        let mut r = Reader { conds: known.to_vec(), nowhere: false };
        learn(c, &mut r);
        return Some(only(Some(c.clone()), parted(a, x, v, &r.conds)?));
    }
    if p[..p.len() / 2 * 2].iter().step_by(2).all(|c| !super::check::letters(c).contains(x)) {
        let part = |(i, a): (usize, &Expr)| if i % 2 == 1 || i + 1 == p.len() { parted(a, x, v, known) } else { Some(a.clone()) };
        return Some(Expr::Cmd(Op::If, *k, p.iter().enumerate().map(part).collect::<Option<_>>()?));
    }
    joined(e, x, v)
}
/// What a condition says about signs
fn learn(c: &Expr, r: &mut Reader) {
    let Expr::Bin(o, a, b) = c else { return };
    if *o == '∧' {
        learn(a, r);
        return learn(b, r);
    }
    let read = |a: &Expr, b: &Expr| Reader::default().read(a)?.sub(&Reader::default().read(b)?);
    let before = r.conds.clone();
    let ok = match o {
        '>' | '≥' | '≠' => read(a, b),
        '<' | '≤' => read(b, a),
        _ => None,
    }.and_then(|u| match o {
        '>' | '<' => r.positive(&u),
        '≠' => r.nonzero(&u),
        _ => r.not_negative(&u),
    });
    if ok.is_none() {
        r.conds = before;
    }
}
/// Pieces that go over into each other. Where the function jumps, it has no antiderivative.
fn joined(e: &Expr, x: &Expr, v: K) -> Option<Expr> {
    let Expr::Cmd(_, kind, _) = e else { return None };
    if super::check::letters(e).iter().any(|l| l != x) {
        return None;
    }
    let mut parts = vec![];
    super::derive::places(e, Set { at: vec![], on: vec![], open: vec![true], step: None }, v, &mut parts)?;
    let mut edges: Vec<Frac> = vec![];
    for p in parts.iter().flat_map(|p| &p.0.at) {
        let mut i = 0;
        while i < edges.len() && order(&edges[i], p)? < 0 {
            i += 1;
        }
        if i == edges.len() || order(&edges[i], p)? != 0 {
            edges.insert(i, p.clone());
        }
    }
    if parts.iter().any(|p| p.0.step.is_some()) || edges.is_empty() || edges.iter().any(is_rough) {
        return None;
    }
    let one = Frac::int(1);
    // Which piece is it between two edges?
    let mut owner: Vec<Option<usize>> = vec![];
    for i in 0..=edges.len() {
        let mid = match (i.checked_sub(1).map(|i| &edges[i]), edges.get(i)) {
            (None, Some(b)) => b.sub(&one)?,
            (Some(a), Some(b)) => a.add(b)?.scale(&half()),
            (Some(a), None) => a.add(&one)?,
            _ => Frac::int(0),
        };
        let mut o = None;
        for (j, p) in parts.iter().enumerate() {
            if p.0.has(&mid)? {
                o = Some(j);
            }
        }
        owner.push(o);
    }
    let read = |e: &Expr| Reader::default().read(e);
    let mut whole: Vec<Option<(Expr, Frac)>> = vec![];
    for (j, p) in parts.iter().enumerate() {
        whole.push(if owner.contains(&Some(j)) {
            let f = smooth(p.1, x, v, &[])?;
            let u = read(&f)?;
            Some((f, u))
        } else {
            None
        });
    }
    let value = |u: &Frac, p: &Frac| super::zeros::put(u, v, p).ok();
    let equal = |a: &Frac, b: &Frac| a.sub(b).is_some_and(|d| super::deep::vanishes(&d));
    let mut plus: Vec<Frac> = vec![Frac::int(0)];
    let mut homes: Vec<Option<usize>> = vec![];
    for (i, p) in edges.iter().enumerate() {
        let mut here = None;
        for (s, e) in &parts {
            if s.has(p)? {
                here = Some(value(&read(e)?, p)?);
            }
        }
        let step = if let (Some(a), Some(b)) = (owner[i], owner[i + 1]) {
            let ends = value(&read(parts[a].1)?, p).zip(value(&read(parts[b].1)?, p)).filter(|(a, b)| equal(a, b) && here.as_ref().is_none_or(|h| equal(h, a)));
            if ends.is_none() && here.is_some() {
                return None;
            }
            let (f, g) = (&whole[a].as_ref()?.1, &whole[b].as_ref()?.1);
            ends.and_then(|_| plus[i].add(&value(f, p)?.sub(&value(g, p)?)?))
        } else {
            None
        };
        if step.is_none() && here.is_some() && owner[i].is_some() && owner[i + 1].is_some() {
            return None;
        }
        // The edge belongs to a piece beside it, if it has a value at all.
        homes.push(if let (Some(h), Some(o)) = (&here, owner[i].xor(owner[i + 1])) {
            // At the end of the function: a value there that does not fit, like that of {√x, √x > 0; −1} at 0, is a jump.
            if !(parts[o].0.has(p)? || value(&read(parts[o].1)?, p).is_some_and(|v| equal(&v, h))) {
                return None;
            }
            Some(if owner[i].is_some() { i } else { i + 1 })
        } else {
            here.map(|_| if owner[i].is_some_and(|o| parts[o].0.has(p) == Some(true)) || owner[i + 1].is_none() { i } else { i + 1 })
        });
        plus.push(step.unwrap_or(Frac::int(0)));
    }
    // The same formula once only
    let mut list: Vec<(Set, Expr)> = vec![];
    for (i, o) in owner.iter().enumerate() {
        let Some(o) = *o else { continue };
        let f = &whole[o].as_ref()?.0;
        let c = super::simplify::neat(&plus[i]);
        let f = if plus[i].is_zero() { f.clone() } else { super::write::sum_of(f.clone(), c) };
        let ends: Vec<usize> = [i.checked_sub(1), Some(i).filter(|i| *i < edges.len())].into_iter().flatten().collect();
        let mut open = vec![false; ends.len() + 1];
        open[usize::from(i > 0)] = true;
        let s = Set { at: ends.iter().map(|&e| edges[e].clone()).collect(), on: ends.iter().map(|&e| homes[e] == Some(i)).collect(), open, step: None };
        match list.iter_mut().find(|p| p.1 == f) {
            Some(p) => p.0 = p.0.with(&s, |a, b| a || b)?,
            None => list.push((s, f)),
        }
    }
    let mut out = vec![];
    for (s, f) in list {
        match s.write(x, None)? {
            Some(c) => out.extend([c, f]),
            None => return Some(f),
        }
    }
    if out.is_empty() { None } else { Some(Expr::Cmd(Op::If, *kind, out)) }
}
fn smooth(e: &Expr, x: &Expr, v: K, known: &[Cond]) -> Option<Expr> {
    let mut r = Reader { conds: known.to_vec(), nowhere: false };
    let u = r.read(e)?;
    let u = super::simplify::no_sizes(&u, &r.conds);
    let mut tries = vec![u.clone()];
    // xᵃ · xᵇ = xᵃ⁺ᵇ
    let mut one = None;
    if let ([(m, c)], [(n, d)]) = (&u.n.0[..], &u.d.0[..]) {
        let (mut up, mut rest, mut many) = (Frac::int(0), Frac::rat(c.div(d)), 0);
        for (k, p) in m.iter().copied().chain(n.iter().map(|(k, p)| (*k, Power { n: -p.n, d: p.d }))) {
            match &*kernel(k) {
                Kernel::Exp(w) if has(k, v) => {
                    up = up.add(&w.scale(&p.rat()))?;
                    many += 1;
                }
                _ => rest = rest.mul(&Frac::power_of(k, p)?)?,
            }
        }
        if many > 1 {
            one = Some(rest.mul(&exp(&up, &r.conds)?)?);
            tries.splice(0..0, one.clone());
        }
    }
    let other = |f: Option<Frac>, tries: &mut Vec<Frac>| if let Some(f) = f && !tries.contains(&f) { tries.push(f) };
    other(attempt(300_000, || super::deep::deep(&u, &r.conds)), &mut tries);
    other(attempt(300_000, || super::simplify::no_roots_below(&u)), &mut tries);
    for w in tries {
        let Some(mut f) = attempt(1_500_000, || integral(&w, v, &r.conds, 0)).filter(|f| fits(f, if one.as_ref() == Some(&w) { &w } else { &u }, v, &r.conds)) else { continue };
        // Any constant can be added, so none is.
        if !depends(&Frac::sum(f.d.clone()), v) {
            let g = Frac::new(Sum(f.n.0.iter().filter(|t| t.0.iter().any(|p| has(p.0, v))).cloned().collect()), f.d.clone())?;
            if g != f && length(&g, v, &r.conds) <= length(&f, v, &r.conds) {
                f = g;
            }
        }
        if moving(&u, v).iter().any(|k| matches!(&*kernel(*k), Kernel::Fn(Func::Sinh | Func::Cosh, _))) {
            f = hyperbolic(&f).unwrap_or(f);
        }
        // Most ways to write it have the same gaps, if there are any.
        let mut gaps = vec![];
        if let Some(f) = written(&f, v, &r.conds).into_iter().find_map(|f| everywhere(&without_constant(&f, x), &r.conds, known, v, &mut gaps)) {
            return Some(f);
        }
    }
    None
}
/// Any constant can be added to an antiderivative, so none is.
fn without_constant(e: &Expr, x: &Expr) -> Expr {
    let fixed = |e: &Expr| !super::check::letters(e).contains(x);
    match e {
        Expr::Bin(o @ ('+' | '-'), a, b) if !fixed(e) => {
            if fixed(b) {
                without_constant(a, x)
            } else if fixed(a) {
                let b = without_constant(b, x);
                if *o == '-' { super::write::neg(b) } else { b }
            } else {
                Expr::Bin(*o, Box::new(without_constant(a, x)), b.clone())
            }
        }
        e => e.clone(),
    }
}
/// Only a formula with a value wherever the function has one counts. What it says about other letters is kept: a ≠ 0.
/// And where the function has no value on a whole part of the axis, like √x² for x < 0, this is said as well.
/// `gaps` are conditions that are already known to be too much.
fn everywhere(f: &Expr, conds: &[Cond], known: &[Cond], v: K, gaps: &mut Vec<Vec<Cond>>) -> Option<Expr> {
    let mut r = Reader { conds: known.to_vec(), nowhere: false };
    r.read(f)?;
    let own = r.conds.clone();
    let on = |c: &Cond| match c {
        Cond::NonZero(s) | Cond::NonNeg(s) | Cond::Pos(s) => depends(&Frac::sum(s.clone()), v),
        Cond::Power(a, b) => depends(a, v) || depends(b, v),
    };
    let (mut mine, others): (Vec<Cond>, Vec<Cond>) = r.conds.into_iter().partition(on);
    // a x − √−a is not 0 where a x² + 1 is not.
    let whole = Reader { conds: conds.to_vec(), nowhere: false };
    mine.retain(|c| !matches!(c, Cond::NonZero(p) if without_root(p).is_some_and(|q| whole.known(&q).is_some())));
    if !mine.is_empty() {
        if gaps.iter().any(|g| g.iter().all(|c| mine.contains(c))) {
            return None;
        }
        if super::simplify::covers(&mine, conds).is_none() {
            gaps.push(mine);
            return None;
        }
    }
    let clear = |c: &Cond| match c {
        // a ≠ 1 for 1 − a² > 0
        Cond::NonZero(p) => {
            matches!(surely(p, conds), Sign::Pos | Sign::Neg) || conds.iter().any(|c| matches!(c, Cond::Pos(q) | Cond::NonZero(q) if q.div_exact(p).is_some()))
        }
        Cond::NonNeg(p) => surely(p, conds).at_least_0(),
        Cond::Pos(p) => surely(p, conds) == Sign::Pos,
        _ => false,
    };
    let mut more: Vec<Expr> = others.iter().filter(|c| !conds.contains(c) && !clear(c)).map(super::simplify::cond).collect();
    let said = |c: &Cond| known.contains(c) || own.iter().any(|d| super::simplify::follows(c, d));
    // The edges do not matter: 2√x for 1/√x.
    let edge = |c: &Cond| match c {
        Cond::NonZero(_) => true,
        Cond::Pos(p) => own.contains(&Cond::NonNeg(p.clone())),
        Cond::Power(a, _) => own.iter().any(|d| matches!(d, Cond::Power(b, _) if a == b)),
        _ => false,
    };
    let (left, fixed): (Vec<&Cond>, Vec<&Cond>) = conds.iter().filter(|c| !said(c)).partition(|c| on(c));
    more.extend(fixed.into_iter().map(super::simplify::cond));
    let left: Vec<&Cond> = left.into_iter().filter(|c| !edge(c)).collect();
    if !left.is_empty() {
        let whole: Vec<Cond> = conds.iter().filter(|c| on(c)).cloned().collect();
        match (region(v, &whole, None), region(v, &mine, None)) {
            (Some(a), Some(b)) if b.with(&a, |b, a| b && !a).is_some_and(|s| s.is_thin()) => {}
            (Some(a), _) if a.is_exact() && a.step.is_none() => more.extend(a.write(&super::simplify::name(v), None)?),
            _ => more.extend(left.into_iter().map(super::simplify::cond)),
        }
    }
    Some(only(super::simplify::all('∧', more), f.clone()))
}
