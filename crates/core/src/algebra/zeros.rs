//! Where a formula with one letter is 0, and where conditions hold, as exact numbers

use super::deep;
use super::form::*;
use super::int::{Int, Rat};
use super::poly::{self, Poly};
use super::read::*;
use super::spend;
use crate::expr::Func;

/// Does a formula contain this letter?
pub fn has(k: K, v: K) -> bool {
    k == v || match &*kernel(k) {
        Kernel::Exp(u) => depends(u, v),
        Kernel::Root(_, s) | Kernel::Abs(s) => s.kernels().iter().any(|k| has(*k, v)),
        Kernel::Fn(_, a) => a.iter().any(|u| depends(u, v)),
        _ => false,
    }
}
pub fn depends(u: &Frac, v: K) -> bool {
    u.kernels().iter().any(|k| has(*k, v))
}
fn moving(s: &Sum, v: K) -> Vec<K> {
    s.kernels().into_iter().filter(|k| has(*k, v)).collect()
}

/// Puts something in the place of a letter. `Err(true)` if there is surely no value then, `Err(false)` if this is not known.
pub fn put(u: &Frac, v: K, by: &Frac) -> Result<Frac, bool> {
    let mut r = Reader::default();
    into(u, v, by, &mut r).ok_or(r.nowhere)
}
/// The same, with a reader that takes care of the conditions
pub fn into(u: &Frac, v: K, by: &Frac, r: &mut Reader) -> Option<Frac> {
    let n = into_sum(&u.n, v, by, r)?;
    if u.d.is_one() {
        return Some(n);
    }
    let d = into_sum(&u.d, v, by, r)?;
    r.nonzero(&d)?;
    n.div(&d)
}
pub fn into_sum(s: &Sum, v: K, by: &Frac, r: &mut Reader) -> Option<Frac> {
    let mut out = Frac::int(0);
    for (m, c) in &s.0 {
        let mut t = Frac::rat(c.clone());
        for &(k, e) in m {
            let f = if k == v {
                match whole(e) {
                    Some(n) => by.pow(n)?,
                    // |x|^1.5 with something else in the place of |x|
                    None => {
                        if e.d % 2 == 0 {
                            r.not_negative(by)?;
                        }
                        root(e.d.try_into().ok()?, by, &r.conds)?.pow(e.n.try_into().ok()?)?
                    }
                }
            } else if !has(k, v) {
                Frac::power_of(k, e)?
            } else {
                match &*kernel(k) {
                    Kernel::Exp(u) => {
                        // x to the power of π is e to the power of π ln(x), but it is 0 at 0.
                        let mut nothing = None;
                        for (b, w) in super::write::bases(u).into_iter().filter(|b| depends(&b.0, v)) {
                            let b = into(&b, v, by, r)?;
                            if b.is_zero() || b.is_fixed() && sign_of(&b)? == 0 {
                                nothing = Some(w);
                                break;
                            }
                        }
                        if let Some(w) = nothing {
                            // x^(x + 3) is x^x · x³ here. That x^x has no value at 0 says nothing about it.
                            let part = depends(&w, v);
                            if sign_of(&into(&w, v, by, r)?)? <= 0 {
                                r.nowhere |= !part;
                                return None;
                            }
                            Frac::int(0)
                        } else if let Some((_, b, w)) = super::write::under_log(u).filter(|p| depends(&p.1, v)) {
                            let (b, w) = (into(&b, v, by, r)?, into(&w, v, by, r)?);
                            r.positive(&b)?;
                            exp(&w.mul(&ln(&b)?)?.scale(&e.rat()), &r.conds)?
                        } else {
                            exp(&into(u, v, by, r)?.scale(&e.rat()), &r.conds)?
                        }
                    }
                    Kernel::Root(n, s) => {
                        let u = into_sum(s, v, by, r)?;
                        if n % 2 == 0 {
                            r.not_negative(&u)?;
                        }
                        root(*n, &u, &r.conds)?.pow(whole(e)?)?
                    }
                    Kernel::Abs(s) => {
                        let u = into_sum(s, v, by, r)?;
                        r.apply(Func::Abs, &[u])?.pow(whole(e)?)?
                    }
                    Kernel::Fn(f, a) => {
                        let a: Vec<Frac> = a.iter().map(|u| into(u, v, by, r)).collect::<Option<_>>()?;
                        r.apply(*f, &a)?.pow(whole(e)?)?
                    }
                    _ => return None,
                }
            };
            t = t.mul(&f)?;
        }
        out = out.add(&t)?;
    }
    Some(out)
}
fn whole(e: Power) -> Option<i32> {
    if e.d == 1 { e.n.try_into().ok() } else { None }
}

/// A solution, or many of them in equal steps
#[derive(Clone, Debug, PartialEq)]
pub struct One {
    pub at: Frac,
    pub step: Option<Frac>,
}
fn one(at: Frac) -> One {
    One { at, step: None }
}
/// Is it a decimal number because there is no short formula for it?
pub fn is_rough(u: &Frac) -> bool {
    u.kernels().iter().any(|k| match &*kernel(*k) {
        Kernel::Zero(..) => true,
        Kernel::Exp(u) => is_rough(u),
        Kernel::Root(_, s) | Kernel::Abs(s) => is_rough(&Frac::sum(s.clone())),
        Kernel::Fn(_, a) => a.iter().any(is_rough),
        _ => false,
    })
}

/// −1, 0 or 1 for two numbers. None if they are too close to tell.
pub fn order(a: &Frac, b: &Frac) -> Option<i32> {
    if a == b {
        return Some(0);
    }
    if let (Some(a), Some(b)) = (a.as_rat(), b.as_rat()) {
        return Some(a.cmp(&b) as i32);
    }
    if let (Some(i), Some(j)) = (a.interval(), b.interval()) {
        if i.hi < j.lo {
            return Some(-1);
        }
        if i.lo > j.hi {
            return Some(1);
        }
    }
    sign_of(&a.sub(b)?)
}

/// The real zeros of a polynomial with whole numbers, from left to right
pub fn numbers(p: &Poly) -> Option<Vec<Frac>> {
    let mut out = vec![];
    for (f, _) in poly::factor(p)?.1 {
        out.extend(of_factor(&f)?);
    }
    sorted(out)
}
pub(super) fn sorted(mut v: Vec<Frac>) -> Option<Vec<Frac>> {
    // A sort that can fail
    for i in 1..v.len() {
        for j in (1..=i).rev() {
            if order(&v[j - 1], &v[j])? <= 0 {
                break;
            }
            v.swap(j - 1, j);
        }
    }
    Some(v)
}
fn of_factor(f: &Poly) -> Option<Vec<Frac>> {
    let n = poly::degree(f);
    let c = |i: usize| Frac::rat(Rat::whole(f[i].clone()));
    match n {
        0 => return Some(vec![]),
        1 => return Some(vec![c(0).neg().div(&c(1))?]),
        2 => return quadratic(&c(2), &c(1), &c(0)),
        _ => {}
    }
    // A polynomial in x², or in (x − 1)³
    let shift = Rat::new(f[n - 1].neg(), f[n].mul(&Int::of(n as i64)));
    for s in [Rat::ZERO, shift] {
        spend(n * n)?;
        let g = if s.is_zero() { f.clone() } else { shifted(f, &s) };
        let m = g.iter().enumerate().filter(|(_, c)| !c.is_zero()).fold(0, |m, (i, _)| gcd(m, i));
        if m < 2 {
            continue;
        }
        let h: Poly = g.iter().step_by(m).cloned().collect();
        let list = numbers(&h)?;
        if list.iter().any(is_rough) {
            continue;
        }
        let mut out = vec![];
        for r in list {
            let sign = sign_of(&r)?;
            if m % 2 == 1 || sign >= 0 {
                let r = root(m as u32, &r, &[])?;
                if m.is_multiple_of(2) && sign > 0 {
                    out.push(Frac::rat(s.clone()).sub(&r)?);
                }
                out.push(Frac::rat(s.clone()).add(&r)?);
            }
        }
        return Some(out);
    }
    let w = Rat::new(Int::ONE, Int::of(10).pow(25));
    poly::zeros(f)?.iter().enumerate().map(|(i, r)| {
        let (a, b) = poly::closer(f, r, &w.mul(&r.0.abs().add(&r.1.abs()).add(&w)))?;
        let i2 = a.interval().or(b.interval());
        Some(Frac::of(Kernel::Zero(f.clone(), i as u32, [i2.lo.to_bits(), i2.hi.to_bits()])))
    }).collect()
}
fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}
/// The polynomial with x + s in place of x, times a number that makes everything whole
fn shifted(f: &Poly, s: &Rat) -> Poly {
    // With s = a/b, it is a polynomial in b x + a with whole numbers. Fractions would grow with every step.
    let powers: Vec<Int> = std::iter::successors(Some(Int::ONE), |p| Some(p.mul(&s.d))).take(f.len()).collect();
    let mut c: Vec<Int> = f.iter().zip(powers.iter().rev()).map(|(c, p)| c.mul(p)).collect();
    for i in 0..c.len() {
        for j in (i..c.len() - 1).rev() {
            c[j] = c[j].add(&c[j + 1].mul(&s.n));
        }
    }
    poly::primitive(&c.iter().zip(&powers).map(|(c, p)| c.mul(p)).collect::<Vec<_>>())
}
fn quadratic(a: &Frac, b: &Frac, c: &Frac) -> Option<Vec<Frac>> {
    let d = b.mul(b)?.sub(&a.mul(c)?.scale(&Rat::int(4)))?;
    let two = a.scale(&Rat::int(2));
    match sign_of(&d)? {
        0 => Some(vec![b.neg().div(&two)?]),
        1 => {
            let r = root(2, &d, &[])?;
            Some(vec![b.neg().sub(&r)?.div(&two)?, b.neg().add(&r)?.div(&two)?])
        }
        _ => Some(vec![]),
    }
}

/// Where is a polynomial in one kernel 0, seen as a letter? Its other parts are numbers.
fn along(f: &Sum, y: K) -> Option<Vec<Frac>> {
    if let Some((_, p, _, step)) = f.in_one() {
        // t² + t − 2 with t = √(eˣ), which is not negative
        let list = numbers(&p)?;
        return if step == 1 { Some(list) } else { powers(list, step) };
    }
    let list = f.along(y);
    let step = list.iter().fold(1, |s, c| s / Int::of(s).gcd(&Int::of(c.0.d)).small().unwrap_or(1) * c.0.d);
    let c: Vec<(i64, Frac)> = list.into_iter().map(|(e, c)| (e.n * step / e.d, Frac::sum(c))).collect();
    let at = |n: i64| c.iter().find(|c| c.0 == n).map_or(Frac::int(0), |c| c.1.clone());
    let top = c.last()?;
    if sign_of(&top.1)? == 0 {
        return None;
    }
    let out = match (&c[..], top.0) {
        (_, 1) => vec![at(0).neg().div(&at(1))?],
        (_, 2) => quadratic(&at(2), &at(1), &at(0))?,
        ([(0, a), (n, b)], _) => power_is(&a.neg().div(b)?, *n)?,
        ([(0, a), (n, b), (m, c)], _) if m == &(2 * n) => {
            let mut out = vec![];
            for r in quadratic(c, b, a)? {
                out.extend(power_is(&r, *n)?);
            }
            out
        }
        _ => return None,
    };
    if step == 1 { sorted(out) } else { powers(out, step) }
}
fn power_is(r: &Frac, n: i64) -> Option<Vec<Frac>> {
    let sign = sign_of(r)?;
    let n = u32::try_from(n).ok()?;
    if n % 2 == 1 {
        return Some(vec![root(n, r, &[])?]);
    }
    if sign < 0 {
        return Some(vec![]);
    }
    let r = root(n, r, &[])?;
    Some(if sign == 0 { vec![r] } else { vec![r.neg(), r] })
}
fn powers(list: Vec<Frac>, step: i64) -> Option<Vec<Frac>> {
    let mut out = vec![];
    for r in list {
        if sign_of(&r)? >= 0 {
            out.push(r.pow(step.try_into().ok()?)?);
        }
    }
    Some(out)
}

/// All places where a formula is 0. None if they cannot be found exactly. The formula must not be 0 everywhere.
pub fn zeros(s: &Sum, v: K) -> Option<Vec<One>> {
    let left = super::left();
    let old = seen_so_far(|m| m.zeros.iter().rev().find(|z| z.1 == v && z.0 == *s).map(|z| z.2.clone()));
    match old {
        Some(Ok(z)) => return Some(z),
        // With about as many steps, they are not found again.
        Some(Err(steps)) if left <= steps + steps / 4 => return None,
        _ => {}
    }
    let r = super::attempt(super::STEPS / 2, || deeper(s, v, 0));
    seen_so_far(|m| m.zeros.push((s.clone(), v, r.clone().ok_or(left))));
    r
}
fn deeper(s: &Sum, v: K, depth: u32) -> Option<Vec<One>> {
    match some(s, v, depth)? {
        (z, true) => Some(z),
        _ => None,
    }
}
/// The same, but also those that were found if there are others. Are these all?
pub fn some(s: &Sum, v: K, depth: u32) -> Option<(Vec<One>, bool)> {
    spend(100)?;
    if depth > 12 {
        return None;
    }
    let mut out: Vec<One> = vec![];
    let mut whole = true;
    let fs = factors(s)?.1;
    let many = fs.len() > 1;
    for (f, _) in fs {
        if moving(&f, v).is_empty() {
            if sign_of(&Frac::sum(f))? == 0 {
                return None;
            }
            continue;
        }
        let Some(list) = of_one(&f, v, depth) else {
            whole = false;
            continue;
        };
        for z in list {
            // The other factors must have a value there: x ln(x) is not 0 at 0.
            if many { with_value(&Frac::sum(s.clone()), v, z, &mut out)? } else { add(&mut out, z)? }
        }
    }
    Some((out, whole))
}
/// Adds a solution if the formula has a value there. If it has steps, but the formula is not the same after them, all of
/// them are added: πk for sin(x) e^(1/x). Then the conditions of the formula have to say that 0 is none, and everyone who
/// asks for solutions looks at them.
fn with_value(u: &Frac, v: K, z: One, out: &mut Vec<One>) -> Option<()> {
    let safe = z.step.is_none() || trouble_free(&u.n, v) && moving(&u.d, v).is_empty();
    let Some(list) = (if safe { Some(vec![z.clone()]) } else { lasting(&z, v, &[u]) }) else { return add(out, z) };
    for z in list {
        match put(u, v, &z.at) {
            Ok(_) => add(out, z)?,
            Err(true) => {}
            Err(false) => return None,
        }
    }
    Some(())
}
/// Does the formula have a value for every number? Only what is known at a glance
fn trouble_free(s: &Sum, v: K) -> bool {
    moving(s, v).iter().all(|k| match &*kernel(*k) {
        Kernel::Var(_) | Kernel::Letter(_) => true,
        Kernel::Exp(u) => u.d.is_one() && trouble_free(&u.n, v),
        Kernel::Root(n, s) => n % 2 == 1 && trouble_free(s, v),
        Kernel::Abs(s) => trouble_free(s, v),
        Kernel::Fn(f, a) => matches!(f, Func::Sin | Func::Cos | Func::Atan | Func::Sinh | Func::Cosh) && a.iter().all(|u| u.d.is_one() && trouble_free(&u.n, v)),
        _ => false,
    })
}
/// Is the formula the same after a step, and does it have values at the same places?
pub fn repeats(u: &Frac, v: K, step: &Frac) -> bool {
    let next = |u: &Frac| put(u, v, &Frac::sum(Sum::kernel(v)).add(step)?).ok();
    if !next(u).is_some_and(|w| deep::same(&w, u)) {
        return false;
    }
    // ln(−cos(x)) and ln(cos(x)) have the same derivative, but nowhere both of them have a value.
    let mut logs = vec![];
    under_logs(u, v, &mut logs);
    logs.iter().all(|l| next(l).is_some_and(|w| logs.iter().any(|l| deep::same(&w, l))))
}
/// All that stands in logarithms
fn under_logs(u: &Frac, v: K, out: &mut Vec<Frac>) {
    for k in u.kernels().into_iter().filter(|k| has(*k, v)) {
        let x = kernel(k);
        match &*x {
            Kernel::Fn(f, a) => {
                if *f == Func::Ln {
                    out.push(a[0].clone());
                }
                a.iter().for_each(|a| under_logs(a, v, out));
            }
            Kernel::Exp(a) => under_logs(a, v, out),
            Kernel::Root(_, s) | Kernel::Abs(s) => under_logs(&Frac::sum(s.clone()), v, out),
            _ => {}
        }
    }
}
/// The same solutions with a step after which the formulas are the same again: for √(sin x), 0 + πk are 0 + 2πk and π + 2πk.
pub fn lasting(z: &One, v: K, all: &[&Frac]) -> Option<Vec<One>> {
    let Some(t) = &z.step else { return Some(vec![z.clone()]) };
    let n = (1..=12i64).find(|n| all.iter().all(|u| repeats(u, v, &t.scale(&Rat::int(*n)))))?;
    let step = t.scale(&Rat::int(n));
    (0..n).map(|i| Some(One { at: near_zero(&z.at.add(&t.scale(&Rat::int(i)))?, &step)?, step: Some(step.clone()) })).collect()
}
/// How many times does one step fit into another one? None if this is no fraction.
pub(super) fn ratio(a: &Frac, b: &Frac) -> Option<Rat> {
    a.div(b)?.as_rat()
}
/// Is it one of the solutions?
pub fn contains(z: &One, p: &Frac) -> Option<bool> {
    let d = p.sub(&z.at)?;
    match &z.step {
        None => Some(sign_of(&d)? == 0),
        Some(t) => {
            let r = d.div(t)?;
            if let Some(r) = r.as_rat() {
                return Some(r.is_whole());
            }
            let i = r.interval()?;
            if (i.lo.ceil()..=i.hi.floor()).is_empty() { return Some(false) }
            Some(sign_of(&r.sub(&Frac::rat(exact(i.lo.ceil())?))?)? == 0)
        }
    }
}
pub fn add(list: &mut Vec<One>, z: One) -> Option<()> {
    for o in list.iter() {
        // A single solution, or all of them, are there already.
        let inside = match (&o.step, &z.step) {
            (_, None) => contains(o, &z.at)?,
            (Some(a), Some(b)) => ratio(b, a).is_some_and(|r| r.is_whole()) && contains(o, &z.at)?,
            _ => false,
        };
        if inside {
            return Some(());
        }
    }
    list.push(z);
    Some(())
}

/// The zeros of one factor
fn of_one(f: &Sum, v: K, depth: u32) -> Option<Vec<One>> {
    let ks = moving(f, v);
    if let [k] = ks[..] {
        let mut out = vec![];
        for c in along(f, k)? {
            for z in invert(k, &settled(c), v, depth)? {
                add(&mut out, z)?;
            }
        }
        return Some(out);
    }
    let kinds: Vec<_> = ks.iter().map(|k| kernel(*k)).collect();
    // Is it a zero of this formula?
    let fits = |list: Vec<One>| -> Option<Vec<One>> {
        let mut out = vec![];
        for z in list {
            if z.step.is_some() && !repeats(&Frac::sum(f.clone()), v, z.step.as_ref()?) {
                return None;
            }
            match put(&Frac::sum(f.clone()), v, &z.at) {
                Ok(u) => match sign_of(&u) {
                    Some(0) => add(&mut out, z)?,
                    Some(_) => {}
                    None => return None,
                },
                Err(true) => {}
                Err(false) => return None,
            }
        }
        Some(out)
    };
    let again = |s: &Sum| deeper(s, v, depth + 1);
    // Another form has the same zeros, but it can have values where this one has none.
    let there = |list: Vec<One>| -> Option<Vec<One>> {
        let u = Frac::sum(f.clone());
        let mut out = vec![];
        for z in list {
            with_value(&u, v, z, &mut out)?;
        }
        Some(out)
    };

    // One root of something simple: x − √x − 2 is y² − y − 2 with y = √x.
    if let Some(i) = kinds.iter().position(|k| matches!(&**k, Kernel::Root(..)))
        && ks.len() == 2
        && ks.contains(&v)
        && let Kernel::Root(n, s) = &*kinds[i]
        && let [(m0, _), (m1, a)] = &s.along(v)[..]
        && (m0.n, *m1) == (0, Power::ONE)
    {
        let y = Kernel::Letter("\u{1}y".into());
        let (yk, b) = (number_of(y.clone()), s.along(v)[0].1.clone());
        let x = Frac::of(y).pow(*n as i32)?.sub(&Frac::sum(b))?.div(&Frac::sum(a.clone()))?;
        let g = f.along(ks[i]).into_iter().try_fold(Frac::int(0), |g, (e, c)| {
            let c = into_sum(&c, v, &x, &mut Reader::default())?;
            g.add(&c.mul(&Frac::power_of(yk, e)?)?)
        })?;
        let mut out = vec![];
        for (g, _) in factors(&g.n)?.1.iter().filter(|g| g.0.kernels().contains(&yk)) {
            for r in along(g, yk)? {
                if n % 2 == 1 || sign_of(&r)? >= 0 {
                    add(&mut out, one(put(&x, yk, &r).ok()?))?;
                }
            }
        }
        return Some(out);
    }
    // √u = w is u = w² for some of its solutions.
    if let Some(i) = kinds.iter().position(|k| matches!(&**k, Kernel::Root(..)))
        && let Kernel::Root(n, s) = &*kinds[i]
    {
        let c = f.along(ks[i]);
        let at = |n: i64| c.iter().find(|c| c.0 == Power::int(n)).map_or(Sum::zero(), |c| c.1.clone());
        let g = match (n, &c[..]) {
            (2, _) => at(0).pow(2)?.sub(&at(1).pow(2)?.mul(s)?),
            (_, [(e0, a), (e, b)]) if e0.n == 0 => {
                // (−a)ⁿ = bⁿ uᵉ
                a.neg().pow(*n)?.sub(&b.pow(*n)?.mul(&s.pow(e.n as u32)?)?)
            }
            (3, _) => {
                let (a, b, c) = (at(0), at(1), at(2));
                let abc = a.mul(&b)?.mul(&c)?.mul(s)?.scale(&Rat::int(3));
                a.pow(3)?.add(&b.pow(3)?.mul(s)?).add(&c.pow(3)?.mul(&s.pow(2)?)?).sub(&abc)
            }
            _ => return None,
        };
        if g.is_zero() {
            return None;
        }
        return fits(again(&g)?);
    }
    // |u| is u or −u.
    if let Some(i) = kinds.iter().position(|k| matches!(&**k, Kernel::Abs(_)))
        && let Kernel::Abs(s) = &*kinds[i]
    {
        let mut out = vec![];
        for s in [s.clone(), s.neg()] {
            let g = f.along(ks[i]).iter().try_fold(Sum::zero(), |g, (e, c)| Some(g.add(&c.mul(&s.pow(e.n as u32)?)?)))?;
            if g.is_zero() {
                // 0 on a whole part of the axis
                return None;
            }
            out.extend(again(&g)?);
        }
        return fits(out);
    }
    // Logarithms with fractions in front of them: ln(x + 1) + ln(x − 1) − ln(3)
    if kinds.iter().all(|k| matches!(&**k, Kernel::Fn(Func::Ln, _)))
        && let Some(z) = logs(f, &ks)
    {
        return fits(again(&z)?);
    }
    // (2 − x)^π = 5 (2 − x)² is y^π = 5 y² with y = 2 − x.
    let bases: Vec<Frac> = kinds.iter().filter_map(|k| match &**k {
        Kernel::Exp(u) => super::write::under_log(u).map(|p| p.1).filter(|b| depends(b, v)),
        _ => None,
    }).collect();
    let own = Frac::sum(Sum::kernel(v));
    if let Some(b) = bases.first()
        && !bases.contains(&own)
        && b.d.is_one()
        && let parts = b.n.along(v)
        && let Some((Power::ONE, a)) = parts.last()
        && a.is_fixed()
        && (parts.len() == 1 || parts.len() == 2 && parts[0].0.n == 0)
    {
        let a = Frac::sum(a.clone());
        let c = b.sub(&a.mul(&own)?)?;
        let back = |y: &Frac| y.sub(&c)?.div(&a);
        let mut out = vec![];
        for z in again(&into_sum(f, v, &back(&own)?, &mut Reader::default())?.n)? {
            if z.step.is_some() {
                return None;
            }
            add(&mut out, one(back(&z.at)?))?;
        }
        return Some(out);
    }
    // x^√2 = 3x: only two powers of x, one of them with an exponent that is no fraction
    if let [a, b] = &f.0[..]
        && let (Some((p, a)), Some((q, b))) = (as_power(a, v), as_power(b, v))
    {
        let (up, r) = (p.sub(&q)?, b.div(&a)?.neg());
        let mut out = vec![];
        if sign_of(&up)? == 0 {
            return None;
        }
        if sign_of(&r)? > 0 {
            out.push(one(settled(exp(&ln(&r)?.div(&up)?, &[])?)));
        }
        if sign_of(&p)? > 0 && sign_of(&q)? > 0 {
            out.push(one(Frac::int(0)));
        }
        return Some(out);
    }
    // Two powers: 2ˣ = 3 · 5ˣ⁺¹
    if kinds.iter().all(|k| matches!(&**k, Kernel::Exp(_))) {
        if let [(m, a), (n, b)] = &f.0[..] {
            let (a, b) = (Sum(vec![(m.clone(), a.clone())]), Sum(vec![(n.clone(), b.clone())]));
            let (sa, sb) = (surely(&a, &[]), surely(&b, &[]));
            return match (sa, sb) {
                (Sign::Pos, Sign::Pos) | (Sign::Neg, Sign::Neg) => Some(vec![]),
                (Sign::Pos, Sign::Neg) => again(&ln(&Frac::sum(a))?.sub(&ln(&Frac::sum(b.neg()))?)?.n),
                (Sign::Neg, Sign::Pos) => again(&ln(&Frac::sum(b))?.sub(&ln(&Frac::sum(a.neg()))?)?.n),
                _ => None,
            };
        }
        // 9ˣ − 5 · 6ˣ + 6 · 4ˣ is a polynomial in (3/2)ˣ.
        if let [a, b] = ks[..]
            && let (Kernel::Exp(u), Kernel::Exp(w)) = (&*kinds[0], &*kinds[1])
        {
            let degree = |m: &Mono| m.iter().filter(|p| p.0 == a || p.0 == b).try_fold(Power::int(0), |s, p| s.add(p.1));
            let first = degree(&f.0[0].0)?;
            if f.0.iter().all(|t| degree(&t.0) == Some(first)) {
                let y = Kernel::Letter("\u{1}y".into());
                let yk = number_of(y);
                let g = f.along(a).into_iter().try_fold(Sum::zero(), |g, (e, c)| {
                    let c = c.along(b).into_iter().try_fold(Sum::zero(), |s, (_, c)| Some(s.add(&c)))?;
                    Some(g.add(&if e.n == 0 { c } else { c.mul(&Sum(vec![(vec![(yk, e)], Rat::ONE)]))? }))
                })?;
                let mut out = vec![];
                for (g, _) in factors(&g)?.1.iter().filter(|g| g.0.kernels().contains(&yk)) {
                    for r in along(g, yk)? {
                        if sign_of(&r)? > 0 {
                            for z in again(&u.sub(w)?.sub(&ln(&r)?)?.n)? {
                                add(&mut out, z)?;
                            }
                        }
                    }
                }
                return Some(out);
            }
        }
    }
    // sin(x) cos(x) = 1/4 is sin(2x) = 1/2.
    let round = |k: &std::rc::Rc<Kernel>| matches!(&**k, Kernel::Fn(Func::Sin | Func::Cos, _));
    if kinds.iter().all(round)
        && let Some(g) = super::simplify::multiples(&Frac::sum(f.clone()))
        && moving(&g.n, v).len() == 1
    {
        return again(&g.n);
    }
    // Sines and cosines of the same angle
    if let Some(u) = one_angle(&kinds) {
        return trigonometric(f, &u, v, depth);
    }
    // In another form, it can be simpler.
    let conds: Vec<Cond> = vec![];
    let d = deep::deep(&Frac::sum(f.clone()), &conds)?;
    if d.is_zero() {
        return None;
    }
    let mut now = moving(&d.n, v);
    now.retain(|k| !ks.contains(k));
    if now.is_empty() {
        return None;
    }
    there(again(&d.n)?)
}
/// c x^p with numbers c and p: these two, p first. Only for terms that have no other factors with x in them.
fn as_power((m, c): &(Mono, Rat), v: K) -> Option<(Frac, Frac)> {
    let mut p = Frac::int(0);
    let mut rest: Mono = vec![];
    for &(k, e) in m {
        if k == v {
            p = p.add(&Frac::rat(e.rat()))?;
        } else if !has(k, v) {
            rest.push((k, e));
        } else {
            let Kernel::Exp(u) = &*kernel(k) else { return None };
            let w = super::write::under_log(u).filter(|(_, b, w)| *b == Frac::sum(Sum::kernel(v)) && !depends(w, v))?.2;
            p = p.add(&w.scale(&e.rat()))?;
        }
    }
    Some((p, Frac::sum(Sum(vec![(rest, c.clone())]))))
}
/// A number with logarithms of prime numbers only: ln(8)/ln(2) = 3
fn settled(c: Frac) -> Frac {
    fn logs(u: &Frac) -> bool {
        u.kernels().iter().any(|k| match &*kernel(*k) {
            Kernel::Fn(Func::Ln, _) => true,
            Kernel::Exp(u) => logs(u),
            _ => false,
        })
    }
    if logs(&c) { deep::deep(&c, &[]).unwrap_or(c) } else { c }
}
/// The formula whose zeros are those of a sum of logarithms
fn logs(f: &Sum, ks: &[K]) -> Option<Sum> {
    let mut list: Vec<(Frac, Frac)> = vec![];
    let mut rest = Sum::zero();
    for (m, c) in &f.0 {
        let l: Vec<_> = m.iter().filter(|p| ks.contains(&p.0)).collect();
        match l[..] {
            [] => rest = rest.add(&Sum(vec![(m.clone(), c.clone())])),
            [(k, Power::ONE)] => {
                let Kernel::Fn(_, a) = &*kernel(*k) else { return None };
                let c = Frac::sum(Sum(vec![(m.iter().filter(|p| p.0 != *k).copied().collect(), c.clone())]));
                match list.iter_mut().find(|l| l.1 == a[0]) {
                    Some(l) => l.0 = l.0.add(&c)?,
                    None => list.push((c, a[0].clone())),
                }
            }
            _ => return None,
        }
    }
    // Whole numbers as factors
    let first = list.first()?.0.clone();
    let by: Vec<Rat> = list.iter().map(|l| ratio(&l.0, &first)).collect::<Option<_>>()?;
    let d = by.iter().fold(Int::ONE, |l, r| l.mul(&r.d.div_rem(&l.gcd(&r.d)).0));
    let (mut top, mut below) = (Frac::int(1), exp(&Frac::sum(rest.neg()).div(&first)?.scale(&Rat::whole(d.clone())), &[])?);
    for ((_, a), r) in list.iter().zip(&by) {
        let n = r.mul(&Rat::whole(d.clone())).small().filter(|n| n.abs() < 50)? as i32;
        if n > 0 { top = top.mul(&a.pow(n)?)? } else { below = below.mul(&a.pow(-n)?)? }
    }
    Some(top.sub(&below)?.n).filter(|s| !s.is_zero())
}
fn one_angle(kinds: &[std::rc::Rc<Kernel>]) -> Option<Frac> {
    let mut out = None;
    for k in kinds {
        let Kernel::Fn(Func::Sin | Func::Cos, a) = &**k else { return None };
        if out.as_ref().is_some_and(|u| *u != a[0]) {
            return None;
        }
        out = Some(a[0].clone());
    }
    out
}
/// A polynomial in the sine and the cosine of `u`
fn trigonometric(f: &Sum, u: &Frac, v: K, depth: u32) -> Option<Vec<One>> {
    let again = |s: &Sum| deeper(s, v, depth + 1);
    let (s, c) = (number_of(Kernel::Fn(Func::Sin, vec![u.clone()])), number_of(Kernel::Fn(Func::Cos, vec![u.clone()])));
    // The same degree everywhere: a polynomial in the tangent
    let degree = |m: &Mono| m.iter().filter(|p| p.0 == s || p.0 == c).map(|p| p.1.n).sum::<i64>();
    let n = degree(&f.0[0].0);
    let tan = f.0.iter().all(|t| degree(&t.0) == n);
    for away in [Func::Cos, Func::Sin] {
        if !tan
            && let Some(g) = deep::pythagoras(&Frac::sum(f.clone()), away)
            && (moving(&g.n, v).len() < 2 || factors(&g.n)?.1.len() > 1)
        {
            return again(&g.n);
        }
    }
    let t = Kernel::Letter("\u{1}t".into());
    let (tk, t) = (number_of(t.clone()), Frac::of(t));
    let below = Frac::int(1).add(&t.pow(2)?)?;
    let (sin, cos) = if tan { (t.clone(), Frac::int(1)) } else { (t.scale(&Rat::int(2)), Frac::int(1).sub(&t.pow(2)?)?) };
    // sin and cos as polynomials in t over the same denominator
    let most = f.0.iter().map(|t| degree(&t.0)).max()?;
    let mut g = Frac::int(0);
    for (m, a) in &f.0 {
        let mut p = Frac::rat(a.clone());
        for (k, e) in m {
            p = p.mul(&if *k == s { sin.pow(whole(*e)?)? } else if *k == c { cos.pow(whole(*e)?)? } else { Frac::power_of(*k, *e)? })?;
        }
        g = g.add(&if tan { p } else { p.mul(&below.pow((most - degree(m)) as i32)?)? })?;
    }
    let mut out = vec![];
    let turn = pi().scale(&Rat::int(if tan { 1 } else { 2 }));
    for (g, _) in factors(&g.n)?.1.iter().filter(|g| g.0.kernels().contains(&tk)) {
        for r in along(g, tk)? {
            if is_rough(&r) {
                return None;
            }
            let a = Reader::default().apply(Func::Atan, &[r])?;
            let a = if tan { a } else { a.scale(&Rat::int(2)) };
            for z in linear(u, &a, Some(&turn), v, depth)? {
                add(&mut out, z)?;
            }
        }
    }
    // Half a turn has no such t.
    if !tan {
        let at = f.0.iter().try_fold(Sum::zero(), |g, (m, a)| {
            if m.iter().any(|p| p.0 == s) {
                return Some(g);
            }
            let sign = if degree(m) % 2 == 0 { Rat::ONE } else { Rat::int(-1) };
            Some(g.add(&Sum(vec![(m.iter().filter(|p| p.0 != c).copied().collect(), a.mul(&sign))])))
        })?;
        if sign_of(&Frac::sum(at))? == 0 {
            for z in linear(u, &pi(), Some(&turn), v, depth)? {
                add(&mut out, z)?;
            }
        }
    }
    Some(out)
}

/// The solutions of u = a, or of u = a + k · step
fn linear(u: &Frac, a: &Frac, step: Option<&Frac>, v: K, depth: u32) -> Option<Vec<One>> {
    let Some(t) = step else {
        let d = u.sub(a)?;
        if d.is_zero() {
            return None;
        }
        let list = deeper(&d.n, v, depth + 1)?;
        // Where the denominator is 0, there is no solution.
        let mut out = vec![];
        for z in list {
            with_value(u, v, z, &mut out)?;
        }
        return Some(out);
    };
    // Only for u = m x + b
    if !u.d.as_rat().is_some_and(|d| d.is_one()) {
        return None;
    }
    let c = u.n.along(v);
    let (m, b) = match &c[..] {
        [(Power::ONE, m)] => (m.clone(), Sum::zero()),
        [(e, b), (Power::ONE, m)] if e.n == 0 => (m.clone(), b.clone()),
        _ => return None,
    };
    let (m, b) = (Frac::sum(m), Frac::sum(b));
    if depends(&m, v) || depends(&b, v) || !m.is_fixed() || !b.is_fixed() {
        return None;
    }
    let mut t = t.div(&m)?;
    if sign_of(&t)? < 0 {
        t = t.neg();
    }
    let at = a.sub(&b)?.div(&m)?;
    Some(vec![One { at: near_zero(&at, &t)?, step: Some(t) }])
}
/// The solution that is closest to 0
pub fn near_zero(p: &Frac, t: &Frac) -> Option<Frac> {
    let r = p.div(t)?;
    let half = Rat::frac(1, 2);
    let n = match r.as_rat() {
        // The upper one of two: π rather than −π
        Some(r) => r.sub(&half).neg().floor().neg(),
        None => {
            let i = r.interval()?;
            let n = (i.mid() - 0.5).ceil();
            exact(n)?.n
        }
    };
    p.sub(&t.scale(&Rat::whole(n)))
}

/// Where does a kernel have this value?
fn invert(k: K, c: &Frac, v: K, depth: u32) -> Option<Vec<One>> {
    if k == v {
        return Some(vec![one(c.clone())]);
    }
    spend(50)?;
    let sign = sign_of(c)?;
    let solve = |u: &Frac, a: &Frac| linear(u, a, None, v, depth);
    let two = |mut a: Vec<One>, b: Vec<One>| {
        for z in b {
            add(&mut a, z)?;
        }
        Some(a)
    };
    let one = Frac::int(1);
    match &*kernel(k) {
        Kernel::Exp(u) if sign == 0 => {
            // x to the power of π is 0 at 0.
            let mut out = vec![];
            for (b, w) in super::write::bases(u).into_iter().filter(|b| depends(&b.0, v)) {
                for z in solve(&b, c)? {
                    if z.step.as_ref().is_some_and(|t| !repeats(&w, v, t)) {
                        return None;
                    }
                    match put(&w, v, &z.at) {
                        Ok(w) if sign_of(&w)? > 0 => add(&mut out, z)?,
                        Err(false) => return None,
                        _ => {}
                    }
                }
            }
            Some(out)
        }
        Kernel::Exp(u) => if sign > 0 { solve(u, &ln(c)?) } else { Some(vec![]) },
        Kernel::Root(n, s) => if sign < 0 && n % 2 == 0 { Some(vec![]) } else { solve(&Frac::sum(s.clone()), &c.pow(*n as i32)?) },
        Kernel::Abs(s) => {
            let s = Frac::sum(s.clone());
            match sign {
                0 => solve(&s, c),
                1 => two(solve(&s, &c.neg())?, solve(&s, c)?),
                _ => Some(vec![]),
            }
        }
        Kernel::Fn(f, a) => {
            let u = &a[0];
            let turn = pi().scale(&Rat::int(2));
            let arc = |g: Func, x: &Frac| Reader::default().apply(g, std::slice::from_ref(x));
            match f {
                Func::Ln => solve(u, &exp(c, &[])?),
                Func::Sin | Func::Cos => {
                    let size = if sign < 0 { c.neg() } else { c.clone() };
                    let edge = order(&size, &one)?;
                    if edge > 0 {
                        return Some(vec![]);
                    }
                    let first = arc(if *f == Func::Sin { Func::Asin } else { Func::Acos }, c)?;
                    let second = if *f == Func::Sin { pi().sub(&first)? } else { first.neg() };
                    if sign == 0 {
                        return linear(u, &first, Some(&pi()), v, depth);
                    }
                    let a = linear(u, &first, Some(&turn), v, depth)?;
                    if edge == 0 { Some(a) } else { two(a, linear(u, &second, Some(&turn), v, depth)?) }
                }
                Func::Asin | Func::Acos | Func::Atan => {
                    let half = pi().scale(&Rat::frac(1, 2));
                    let (lo, hi) = if *f == Func::Acos { (Frac::int(0), pi()) } else { (half.neg(), half) };
                    let (a, b) = (order(c, &lo)?, order(c, &hi)?);
                    if a < 0 || b > 0 || *f == Func::Atan && (a == 0 || b == 0) {
                        return Some(vec![]);
                    }
                    let x = match f {
                        Func::Asin => sine(c, false)?,
                        Func::Acos => sine(c, true)?,
                        _ => sine(c, false)?.div(&sine(c, true)?)?,
                    };
                    solve(u, &x)
                }
                Func::Sinh => solve(u, &ln(&c.add(&root(2, &c.mul(c)?.add(&one)?, &[])?)?)?),
                Func::Cosh => match order(c, &one)? {
                    0 => solve(u, &Frac::int(0)),
                    1 => {
                        let a = ln(&c.add(&root(2, &c.mul(c)?.sub(&one)?, &[])?)?)?;
                        two(solve(u, &a.neg())?, solve(u, &a)?)
                    }
                    _ => Some(vec![]),
                },
                _ => None,
            }
        }
        _ => None,
    }
}

/// Which numbers does a condition allow? Between neighbouring places, and at them, everything stays the same.
#[derive(Clone, Debug)]
pub struct Set {
    pub at: Vec<Frac>,
    /// Do these places belong to it?
    pub on: Vec<bool>,
    /// The parts before each place, and the one after the last. If everything repeats, there is no part after the last:
    /// the first one is it.
    pub open: Vec<bool>,
    pub step: Option<Frac>,
}

/// What a formula has to be
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Test {
    Less,
    AtMost,
    Equal,
    Not,
    AtLeast,
    More,
}
impl Test {
    pub fn of(self, sign: i32) -> bool {
        match self {
            Test::Less => sign < 0,
            Test::AtMost => sign <= 0,
            Test::Equal => sign == 0,
            Test::Not => sign != 0,
            Test::AtLeast => sign >= 0,
            Test::More => sign > 0,
        }
    }
}

struct Table {
    v: K,
    atoms: Vec<(Sum, Vec<One>)>,
}
impl Table {
    fn atom(&mut self, s: &Sum) -> Option<()> {
        if self.atoms.iter().any(|a| a.0 == *s) {
            return Some(());
        }
        for k in moving(s, self.v) {
            if !continuous(k, self.v) {
                return None;
            }
        }
        let z = if moving(s, self.v).is_empty() { vec![] } else { zeros(s, self.v)? };
        self.atoms.push((s.clone(), z));
        moving(s, self.v).into_iter().try_for_each(|k| self.inside(k))
    }
    /// Places where something inside begins or ends: ln(tan(x)) is not only of one sign on both sides of π/4, it has no value
    /// at all between π/2 and π.
    fn inside(&mut self, k: K) -> Option<()> {
        let mut all: Vec<Sum> = vec![];
        let mut inner: Vec<Frac> = vec![];
        match &*kernel(k) {
            Kernel::Root(n, s) if n % 2 == 0 => all.push(s.clone()),
            Kernel::Root(_, s) | Kernel::Abs(s) => inner.push(Frac::sum(s.clone())),
            Kernel::Exp(u) => inner.push(u.clone()),
            Kernel::Fn(Func::Ln | Func::Log | Func::LogB, a) => all.extend(a.iter().flat_map(|u| [u.n.clone(), u.d.clone()])),
            Kernel::Fn(Func::Asin | Func::Acos, a) => all.extend([a[0].d.sub(&a[0].n), a[0].d.add(&a[0].n)]),
            Kernel::Fn(Func::Tan, a) => all.push(Sum::kernel(number_of(Kernel::Fn(Func::Cos, a.clone())))),
            Kernel::Fn(_, a) => inner.extend(a.iter().cloned()),
            _ => {}
        }
        for u in inner {
            all.push(u.d.clone());
            moving(&u.n, self.v).into_iter().try_for_each(|k| self.inside(k))?;
        }
        let v = self.v;
        all.iter().filter(|s| !moving(s, v).is_empty()).try_for_each(|s| self.atom(s))
    }
    /// The sign at a place. `Err(true)` if there is no value
    fn sign(&self, s: &Sum, p: &Frac) -> Result<i32, bool> {
        let a = self.atoms.iter().find(|a| a.0 == *s).ok_or(false)?;
        for z in &a.1 {
            if contains(z, p).ok_or(false)? {
                return Ok(0);
            }
        }
        sign_of(&put(&Frac::sum(s.clone()), self.v, p)?).ok_or(false)
    }
    /// The sign of a quotient. If its denominator is 0 although all conditions hold, like that of x^π/x for x^(π − 1), the value
    /// is not known.
    fn of(&self, u: &Frac, p: &Frac) -> Result<i32, bool> {
        match self.sign(&u.d, p)? {
            0 => Err(false),
            d => Ok(self.sign(&u.n, p)? * d),
        }
    }
    fn holds(&self, c: &Cond, p: &Frac) -> Option<bool> {
        let sign = |s: &Sum, t: Test| match self.sign(s, p) {
            Ok(i) => Some(t.of(i)),
            Err(true) => Some(false),
            Err(false) => None,
        };
        match c {
            Cond::NonZero(s) => sign(s, Test::Not),
            Cond::NonNeg(s) => sign(s, Test::AtLeast),
            Cond::Pos(s) => sign(s, Test::More),
            Cond::Power(u, w) => match (self.of(u, p), self.of(w, p)) {
                (Err(true), _) | (_, Err(true)) => Some(false),
                (Ok(a), Ok(b)) => Some(a > 0 || a == 0 && b > 0),
                _ => None,
            },
        }
    }
}
/// Does it change without jumps, wherever it has a value?
pub fn continuous(k: K, v: K) -> bool {
    match &*kernel(k) {
        Kernel::Fn(Func::Sign | Func::Floor | Func::Ceil | Func::Round, _) => false,
        Kernel::Fn(_, a) => a.iter().all(|u| u.kernels().iter().all(|k| !has(*k, v) || continuous(*k, v))),
        Kernel::Exp(u) => u.kernels().iter().all(|k| !has(*k, v) || continuous(*k, v)),
        Kernel::Root(_, s) | Kernel::Abs(s) => s.kernels().iter().all(|k| !has(*k, v) || continuous(*k, v)),
        _ => true,
    }
}

/// Where do all conditions hold, and the formula has this sign?
pub fn region(v: K, conds: &[Cond], test: Option<(&Frac, Test)>) -> Option<Set> {
    region_in(v, conds, test, None)
}
/// The same, but if there is no step after which everything is the same again, only what lies in a range is right:
/// x sin(x) > 0 for 0 ≤ x ≤ 20.
pub fn region_in(v: K, conds: &[Cond], test: Option<(&Frac, Test)>, range: Option<&(Frac, Frac)>) -> Option<Set> {
    let mut t = Table { v, atoms: vec![] };
    for c in conds {
        match c {
            Cond::NonZero(s) | Cond::NonNeg(s) | Cond::Pos(s) => t.atom(s)?,
            Cond::Power(u, w) => [&u.n, &u.d, &w.n, &w.d].into_iter().try_for_each(|s| t.atom(s))?,
        }
    }
    if let Some((u, _)) = test {
        t.atom(&u.n)?;
        t.atom(&u.d)?;
    }
    let (at, step) = match (places(&t), range) {
        (Some(p), _) => p,
        (None, Some(r)) => (places_in(&t, r)?, None),
        _ => return None,
    };
    // Outside of the range, nothing is known.
    let ranged = step.is_none() && t.atoms.iter().any(|a| a.1.iter().any(|z| z.step.is_some()));
    if at.len() > 200 {
        return None;
    }
    let at = sorted(at)?;
    let truth = |p: &Frac| -> Option<bool> {
        for c in conds {
            if !t.holds(c, p)? {
                return Some(false);
            }
        }
        Some(match test {
            None => true,
            Some((u, k)) => match t.of(u, p) {
                Ok(s) => k.of(s),
                // All conditions hold, so there is a value, like 0 for xˣ⁺¹ at x = 0. But the formula with a logarithm
                // does not show it.
                Err(_) => return None,
            },
        })
    };
    let on = at.iter().map(&truth).collect::<Option<Vec<_>>>()?;
    let limits: Vec<(Rat, Rat)> = at.iter().map(|p| match p.as_rat() {
        Some(r) => Some((r.clone(), r)),
        None => limits(p.interval()?),
    }).collect::<Option<_>>()?;
    let mut open = vec![];
    if at.is_empty() {
        open.push(truth(&Frac::rat(Rat::frac(1, 3)))?);
    } else {
        let after = |r: &Rat| Rat::whole(r.floor()).add(&Rat::ONE);
        open.push(!ranged && truth(&Frac::rat(match &step {
            // Between the last one, a step to the left, and the first
            Some(p) => {
                let last = at.last()?.sub(p)?;
                let last = match last.as_rat() {
                    Some(r) => r,
                    None => self::limits(last.interval()?)?.1,
                };
                between(&last, &limits[0].0)?
            }
            None => after(&limits[0].0.neg()).neg(),
        }))?);
        for w in limits.windows(2) {
            open.push(truth(&Frac::rat(between(&w[0].1, &w[1].0)?))?);
        }
        if step.is_none() {
            open.push(!ranged && truth(&Frac::rat(after(&limits.last()?.1)))?);
        }
    }
    let mut set = Set { at, on, open, step };
    set.tidy();
    Some(set)
}
/// Where the sign of something can change, and a step after which everything is the same again
fn places(t: &Table) -> Option<(Vec<Frac>, Option<Frac>)> {
    let all: Vec<&One> = t.atoms.iter().flat_map(|a| &a.1).collect();
    // A step that all of them have
    let mut step: Option<Frac> = None;
    for z in &all {
        if let Some(s) = &z.step {
            step = Some(match step {
                None => s.clone(),
                Some(t) => {
                    let r = ratio(s, &t)?;
                    t.scale(&Rat::whole(r.n))
                }
            });
        }
    }
    let mut at: Vec<Frac> = vec![];
    if let Some(p) = &mut step {
        if all.iter().any(|z| z.step.is_none()) {
            return None;
        }
        // Half a turn takes sin(x) to −sin(x). And atoms like sin(x) + 2 have no zeros, but their own step.
        let same = |s: &Sum, p: &Frac| moving(s, t.v).is_empty() || repeats(&Frac::sum(s.clone()), t.v, p);
        let n = (1..=12i64).find(|n| t.atoms.iter().all(|a| same(&a.0, &p.scale(&Rat::int(*n)))))?;
        *p = p.scale(&Rat::int(n));
        for z in &all {
            let n = ratio(p, z.step.as_ref()?)?.small().filter(|n| (1..=64).contains(n))?;
            for i in 0..n {
                let q = z.at.add(&z.step.as_ref()?.scale(&Rat::int(i)))?;
                let q = near_zero(&q, p)?;
                if !at.iter().any(|a| order(a, &q) == Some(0)) {
                    at.push(q);
                }
            }
        }
    } else {
        for z in &all {
            if !at.iter().any(|a| order(a, &z.at) == Some(0)) {
                at.push(z.at.clone());
            }
        }
    }
    Some((at, step))
}
/// The ends of a range and the places in it
fn places_in(t: &Table, (from, to): &(Frac, Frac)) -> Option<Vec<Frac>> {
    let mut at = match order(from, to)? {
        -1 => vec![from.clone(), to.clone()],
        0 => vec![from.clone()],
        _ => return None,
    };
    let (a, b) = (from.interval()?, to.interval()?);
    for z in t.atoms.iter().flat_map(|a| &a.1) {
        let p = z.at.interval()?;
        let (first, last) = match &z.step {
            None => (0.0, 0.0),
            Some(s) => {
                let s = s.interval().filter(|s| s.lo > 0.0)?;
                (((a.lo - p.hi) / s.lo).floor() - 1.0, ((b.hi - p.lo) / s.lo).ceil() + 1.0)
            }
        };
        if last - first > 200.0 {
            return None;
        }
        for n in first as i64..=last as i64 {
            let q = match &z.step {
                Some(s) => z.at.add(&s.scale(&Rat::int(n)))?,
                None => z.at.clone(),
            };
            let i = q.interval()?;
            // What is outside does not matter, but it must not be left out if this is not sure.
            if i.hi >= a.lo && i.lo <= b.hi && !at.iter().any(|a| order(a, &q) == Some(0)) {
                at.push(q);
            }
        }
    }
    Some(at)
}
/// A short fraction between two others
fn between(a: &Rat, b: &Rat) -> Option<Rat> {
    if a >= b {
        return None;
    }
    let mut d = Int::ONE;
    loop {
        spend(5)?;
        let n = a.mul(&Rat::whole(d.clone())).floor().add(&Int::ONE);
        let r = Rat::new(n, d.clone());
        if r < *b {
            return Some(r);
        }
        d = d.mul(&Int::of(2));
    }
}

impl Set {
    /// Without places where nothing changes
    pub fn tidy(&mut self) {
        let mut i = 0;
        while i < self.at.len() {
            let next = if i + 1 < self.open.len() { i + 1 } else { 0 };
            if self.on[i] == self.open[i] && self.open[i] == self.open[next] {
                self.at.remove(i);
                self.on.remove(i);
                if self.open.len() > 1 {
                    self.open.remove(i);
                }
            } else {
                i += 1;
            }
        }
        if self.at.is_empty() {
            self.step = None;
        }
        self.shorten();
    }
    /// tan(x) > 1 is the same after half a turn already.
    fn shorten(&mut self) -> Option<()> {
        let len = self.at.len();
        for m in (2..=len).rev().filter(|m| len.is_multiple_of(*m)) {
            let n = len / m;
            let step = self.step.as_ref()?.scale(&Rat::frac(1, m as i64));
            let same = |v: &[bool]| (0..len).all(|i| v[i] == v[(i + n) % len]);
            let shifted = |i: usize| self.at[i + n].sub(&self.at[i]).is_some_and(|d| order(&d, &step) == Some(0));
            if !same(&self.on) || !same(&self.open) || !(0..len - n).all(shifted) {
                continue;
            }
            let mut v: Vec<(Frac, bool, bool)> = (0..n).map(|i| Some((near_zero(&self.at[i], &step)?, self.on[i], self.open[i]))).collect::<Option<_>>()?;
            // They were sorted before, so only the first one has to be found.
            let first = (0..n).find(|&i| (0..n).all(|j| order(&v[i].0, &v[j].0).is_some_and(|c| c <= 0)))?;
            v.rotate_left(first);
            self.at = v.iter().map(|v| v.0.clone()).collect();
            self.on = v.iter().map(|v| v.1).collect();
            self.open = v.iter().map(|v| v.2).collect();
            self.step = Some(step);
            return Some(());
        }
        None
    }
    /// The first and the last place, if nothing outside of them belongs to it
    pub fn ends(&self) -> Option<(Frac, Frac)> {
        let whole = self.step.is_some() || *self.open.first()? || *self.open.last()?;
        if whole { None } else { Some((self.at.first()?.clone(), self.at.last()?.clone())) }
    }
    /// Without steps, but only right between two places
    pub fn unrolled(&self, from: &Frac, to: &Frac) -> Option<Set> {
        let Some(step) = &self.step else { return Some(self.clone()) };
        let (a, b, t) = (from.interval()?, to.interval()?, step.interval()?);
        let (lo, hi) = (self.at.first()?.interval()?, self.at.last()?.interval()?);
        let (first, last) = (((a.lo - hi.hi) / t.lo).floor() - 1.0, ((b.hi - lo.lo) / t.lo).ceil() + 1.0);
        if last - first > 500.0 || (last - first) * self.at.len() as f64 > 500.0 {
            return None;
        }
        let mut s = Set { at: vec![], on: vec![], open: vec![], step: None };
        for n in first as i64..=last as i64 {
            let by = step.scale(&Rat::int(n));
            for p in &self.at {
                s.at.push(p.add(&by)?);
            }
            s.on.extend(&self.on);
            s.open.extend(&self.open);
        }
        s.open.push(self.open[0]);
        Some(s)
    }
    /// Without steps, and without the places outside of a range. Beyond its ends, it goes on as it is right there.
    pub fn cut(&self, from: &Frac, to: &Frac) -> Option<Set> {
        let mut s = self.unrolled(from, to)?;
        while let Some(p) = s.at.first() {
            if order(p, from)? >= 0 {
                break;
            }
            s.at.remove(0);
            s.on.remove(0);
            s.open.remove(0);
        }
        while let Some(p) = s.at.last() {
            if order(p, to)? <= 0 {
                break;
            }
            s.at.pop();
            s.on.pop();
            s.open.pop();
        }
        Some(s)
    }
    /// What is known about one period from −t/2 to t/2 holds for all of them.
    pub fn repeated(&self, t: &Frac) -> Option<Set> {
        let half = t.scale(&Rat::frac(1, 2));
        let mut at = vec![half.neg()];
        at.extend(self.cut(&half.neg(), &half)?.at.into_iter().filter(|p| order(p, &half) == Some(-1) && order(p, &half.neg()) == Some(1)));
        at.push(half);
        let (on, open) = self.along(&at)?;
        let mut s = Set { on: on[1..].to_vec(), open: open[1..at.len()].to_vec(), at: at[1..].to_vec(), step: Some(t.clone()) };
        s.tidy();
        Some(s)
    }
    /// Does it hold right before a place, at the place and right after it?
    pub fn around(&self, p: &Frac) -> Option<[bool; 3]> {
        let mut i = 0;
        while i < self.at.len() && self.step.is_none() {
            match order(&self.at[i], p)? {
                0 => return Some([self.side(i), self.on[i], self.side(i + 1)]),
                1 => break,
                _ => i += 1,
            }
        }
        self.step.is_none().then(|| [self.side(i); 3])
    }
    /// The truth about a place between those of the set, seen from the number of places below it
    fn side(&self, i: usize) -> bool {
        self.open[if i < self.open.len() { i } else { 0 }]
    }
    /// The places of both sets, and what `f` says about each part
    pub fn with(&self, o: &Set, f: impl Fn(bool, bool) -> bool) -> Option<Set> {
        let step = match (&self.step, &o.step) {
            (None, None) => None,
            (Some(a), None) if o.at.is_empty() => Some(a.clone()),
            (None, Some(b)) if self.at.is_empty() => Some(b.clone()),
            (Some(a), Some(b)) if order(a, b)? == 0 => Some(a.clone()),
            _ => return None,
        };
        let mut at = self.at.clone();
        for p in &o.at {
            if !at.iter().any(|a| order(a, p) == Some(0)) {
                at.push(p.clone());
            }
        }
        let at = sorted(at)?;
        let (mut a, mut b) = (self.along(&at)?, o.along(&at)?);
        if step.is_some() && !at.is_empty() {
            a.1.pop();
            b.1.pop();
        }
        let both = |a: &[bool], b: &[bool]| a.iter().zip(b).map(|(a, b)| f(*a, *b)).collect::<Vec<_>>();
        let mut s = Set { on: both(&a.0, &b.0), open: both(&a.1, &b.1), at, step };
        s.tidy();
        Some(s)
    }
    /// The truth at sorted places, among them all of its own, and before, between and after them
    pub fn along(&self, at: &[Frac]) -> Option<(Vec<bool>, Vec<bool>)> {
        let (mut on, mut open, mut i) = (vec![], vec![], 0);
        for p in at {
            open.push(self.side(i));
            if i < self.at.len() && order(&self.at[i], p)? == 0 {
                on.push(self.on[i]);
                i += 1;
            } else {
                on.push(self.side(i));
            }
        }
        open.push(self.side(i));
        Some((on, open))
    }
    /// Seen in a mirror that stands at a place. Not for sets with a step
    pub fn mirrored(&self, c: &Frac) -> Option<Set> {
        if self.step.is_some() {
            return None;
        }
        let twice = c.scale(&Rat::int(2));
        let mut s = Set { at: self.at.iter().map(|p| twice.sub(p)).collect::<Option<_>>()?, ..self.clone() };
        s.at.reverse();
        s.on.reverse();
        s.open.reverse();
        Some(s)
    }
    /// Without the places at its edges
    pub fn interior(&self) -> Set {
        let mut s = self.clone();
        for i in 0..s.at.len() {
            s.on[i] = s.on[i] && s.side(i) && s.side(i + 1);
        }
        s.tidy();
        s
    }
    /// Does a number belong to it?
    pub fn has(&self, p: &Frac) -> Option<bool> {
        let p = match &self.step {
            Some(s) => near_zero(p, s)?,
            None => p.clone(),
        };
        let mut i = 0;
        for (a, on) in self.at.iter().zip(&self.on) {
            match order(a, &p)? {
                0 => return Some(*on),
                -1 => i += 1,
                _ => break,
            }
        }
        Some(self.side(i))
    }
    /// Only single places, no matter how many
    pub fn is_thin(&self) -> bool {
        !self.open.contains(&true)
    }
    pub fn is_all(&self) -> bool {
        self.at.is_empty() && self.open == [true]
    }
    pub fn is_empty(&self) -> bool {
        self.at.is_empty() && self.open == [false]
    }
    pub fn same(&self, o: &Set) -> Option<bool> {
        if self.at.len() != o.at.len() || self.on != o.on || self.open != o.open || self.step.is_some() != o.step.is_some() {
            return Some(false);
        }
        for (a, b) in self.at.iter().zip(&o.at) {
            if order(a, b)? != 0 {
                return Some(false);
            }
        }
        match (&self.step, &o.step) {
            (Some(a), Some(b)) => Some(order(a, b)? == 0),
            _ => Some(true),
        }
    }
}
