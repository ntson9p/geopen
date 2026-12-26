//! From an expression to a quotient of polynomials. What has to hold for the expression to have a value is kept as a
//! list of conditions: `(x² − 1)/(x − 1)` is `x + 1` with `x − 1 ≠ 0`.

use super::form::*;
use super::int::{Int, Rat};
use super::{poly, spend};
use crate::expr::{Expr, Func};
use crate::interval::I;

/// What has to hold for a formula to have a value
#[derive(Clone, Debug, PartialEq)]
pub enum Cond {
    NonZero(Sum),
    NonNeg(Sum),
    Pos(Sum),
    /// A power with letters in the exponent: the base is positive, or it is 0 and the exponent is positive.
    Power(Frac, Frac),
}

/// What is known about the sign of a formula wherever it has a value
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Neg,
    NonPos,
    Zero,
    NonNeg,
    Pos,
    Unknown,
}

impl Sign {
    pub fn other(self) -> Sign {
        match self {
            Sign::Neg => Sign::Pos,
            Sign::NonPos => Sign::NonNeg,
            Sign::NonNeg => Sign::NonPos,
            Sign::Pos => Sign::Neg,
            s => s,
        }
    }
    fn times(self, o: Sign) -> Sign {
        match (self, o) {
            (Sign::Zero, _) | (_, Sign::Zero) => Sign::Zero,
            (Sign::Unknown, _) | (_, Sign::Unknown) => Sign::Unknown,
            (Sign::Pos, s) | (s, Sign::Pos) => s,
            (Sign::Neg, s) | (s, Sign::Neg) => s.other(),
            (Sign::NonNeg, s) | (s, Sign::NonNeg) => s,
            _ => Sign::NonNeg,
        }
    }
    fn plus(self, o: Sign) -> Sign {
        match (self, o) {
            (Sign::Zero, s) | (s, Sign::Zero) => s,
            (Sign::Pos | Sign::NonNeg, Sign::Pos) | (Sign::Pos, Sign::NonNeg) => Sign::Pos,
            (Sign::NonNeg, Sign::NonNeg) => Sign::NonNeg,
            (Sign::Neg | Sign::NonPos, Sign::Neg) | (Sign::Neg, Sign::NonPos) => Sign::Neg,
            (Sign::NonPos, Sign::NonPos) => Sign::NonPos,
            _ => Sign::Unknown,
        }
    }
    pub fn at_least_0(self) -> bool {
        matches!(self, Sign::Zero | Sign::NonNeg | Sign::Pos)
    }
    pub fn at_most_0(self) -> bool {
        matches!(self, Sign::Zero | Sign::NonPos | Sign::Neg)
    }
}

/// The sign of a number: −1, 0 or 1. None if it is so close to 0 that this cannot be told.
pub fn sign_of(v: &Frac) -> Option<i32> {
    if v.is_zero() {
        return Some(0);
    }
    let i = v.interval()?;
    match i.sign() {
        0 if super::deep::vanishes(v) => Some(0),
        // e⁻¹⁰⁰⁰ and 10⁻⁴⁰⁰ are too small for the numbers of the machine, but surely not 0.
        0 if i.mag() < 1e-200 => {
            let one = |s: &Sum| {
                let [(m, c)] = &s.0[..] else { return None };
                m.iter().try_fold(c.sign(), |s, (k, e)| {
                    let i = match &*kernel(*k) {
                        Kernel::Exp(_) => 1,
                        _ => Sum(vec![(vec![(*k, *e)], Rat::ONE)]).interval()?.sign(),
                    };
                    (i != 0).then_some(s * i)
                })
            };
            Some(one(&v.n)? * if v.d.is_one() { 1 } else { one(&v.d)? })
        }
        // tanh(20) − 1 is −e⁻²⁰/cosh(20), and arctan(10²⁰) − π/2 is −arctan(10⁻²⁰).
        0 => {
            let w = v.map(&mut |k, e| {
                let k = match &*kernel(k) {
                    Kernel::Fn(f @ (Func::Sinh | Func::Cosh | Func::Atan), u) if u[0].is_fixed() && u[0].interval()?.mig() > 1.0 => {
                        let s = Rat::int(u[0].interval()?.sign().into());
                        if *f != Func::Atan {
                            let (a, b) = (exp(&u[0], &[])?, exp(&u[0].neg(), &[])?);
                            if *f == Func::Sinh { a.sub(&b)? } else { a.add(&b)? }.scale(&half())
                        } else {
                            Frac::of(Kernel::Pi).scale(&half()).scale(&s).sub(&Frac::of(Kernel::Fn(Func::Atan, vec![Frac::int(1).div(&u[0])?])))?
                        }
                    }
                    _ => return Frac::power_of(k, e),
                };
                k.pow(e.n.try_into().ok().filter(|_| e.d == 1)?)
            }).filter(|w| w != v)?;
            match w.interval()?.sign() {
                0 => None,
                s => Some(s),
            }
        }
        s => Some(s),
    }
}

/// The sign of a polynomial, if it is the same everywhere where the conditions hold
pub fn surely(s: &Sum, conds: &[Cond]) -> Sign {
    if s.is_zero() {
        return Sign::Zero;
    }
    if s.is_fixed() {
        return match sign_of(&Frac::sum(s.clone())) {
            Some(1) => Sign::Pos,
            Some(-1) => Sign::Neg,
            Some(_) => Sign::Zero,
            None => Sign::Unknown,
        };
    }
    // One of the conditions says it.
    let known = |s: &Sum| {
        let c = s.content();
        let p = s.scale(&c.abs().inv());
        conds.iter().filter_map(|c| match c {
            Cond::Pos(q) if *q == p => Some(Sign::Pos),
            Cond::NonNeg(q) if *q == p => Some(Sign::NonNeg),
            Cond::Pos(q) if q.neg() == p => Some(Sign::Neg),
            Cond::NonNeg(q) if q.neg() == p => Some(Sign::NonPos),
            _ => None,
        }).max_by_key(|s| matches!(s, Sign::Pos | Sign::Neg))
    };
    if let Some(k) = known(s) {
        return k;
    }
    let factor = |k: K, e: Power| {
        let odd = e.d % 2 == 1 && e.n % 2 == 1;
        let sign = match &*kernel(k) {
            Kernel::Pi | Kernel::Base(_) => Sign::Pos,
            // x to the power of π is 0 at 0.
            Kernel::Exp(u) => {
                let above = |b: &Frac| b.n.mul(&b.d).is_some_and(|b| surely(&b, conds) == Sign::Pos);
                if super::write::bases(u).iter().all(|b| above(&b.0)) { Sign::Pos } else { Sign::NonNeg }
            }
            Kernel::Abs(_) => Sign::NonNeg,
            Kernel::Root(n, _) if n % 2 == 0 => Sign::NonNeg,
            Kernel::Root(_, u) => surely(u, conds),
            Kernel::Fn(Func::Cosh, _) => Sign::Pos,
            Kernel::Fn(Func::Acos, _) => Sign::NonNeg,
            _ if is_fixed(k) => value(k, Power::ONE).map_or(Sign::Unknown, |v| match v.sign() {
                1 => Sign::Pos,
                -1 => Sign::Neg,
                _ => Sign::Unknown,
            }),
            _ => known(&Sum::kernel(k)).unwrap_or(Sign::Unknown),
        };
        match sign {
            s if odd => s,
            Sign::Pos | Sign::Neg => Sign::Pos,
            _ if conds.iter().any(|c| matches!(c, Cond::NonZero(q) if *q == Sum::kernel(k))) => Sign::Pos,
            _ => Sign::NonNeg,
        }
    };
    let term = |(m, c): &(Mono, Rat)| m.iter().fold(if c.sign() > 0 { Sign::Pos } else { Sign::Neg }, |t, p| t.times(factor(p.0, p.1)));
    let all = s.0.iter().fold(Sign::Zero, |a, t| {
        let t = term(t);
        // What is unknown once stays unknown.
        if t == Sign::Unknown || a == Sign::Unknown { Sign::Unknown } else { a.plus(t) }
    });
    if all != Sign::Unknown {
        return all;
    }
    // 1 − sin²(x): a sine is between −1 and 1.
    let is_wave = |p: &(K, Power)| matches!(&*kernel(p.0), Kernel::Fn(Func::Sin | Func::Cos, _)) && p.1.d == 1 && p.1.n > 0;
    if s.0.iter().any(|t| t.0.iter().any(is_wave)) {
        // It is not below this number.
        let least = |s: &Sum| s.0.iter().try_fold(Rat::int(0), |a, t| match t {
            (m, c) if m.is_empty() => Some(a.add(c)),
            t if term(t).at_least_0() => Some(a),
            (m, c) if m.iter().all(is_wave) => Some(a.sub(&c.abs())),
            _ => None,
        }).filter(|a| a.sign() >= 0).map(|a| a.sign());
        match (least(s), least(&s.neg())) {
            (Some(1), _) => return Sign::Pos,
            (Some(_), _) => return Sign::NonNeg,
            (_, Some(1)) => return Sign::Neg,
            (_, Some(_)) => return Sign::NonPos,
            _ => {}
        }
    }
    // A polynomial without zeros, like x² + x + 1
    if let Some((_, p, c, _)) = s.in_one()
        && poly::degree(&p) % 2 == 0
        && poly::degree(&p) <= 12
        && super::poly_zeros(&p).is_some_and(|z| z.is_empty())
    {
        let up = p.last().map_or(0, Int::sign) * c.sign();
        return if up > 0 { Sign::Pos } else { Sign::Neg };
    }
    Sign::Unknown
}

fn half() -> Rat {
    Rat::frac(1, 2)
}
pub fn pi() -> Frac {
    Frac::of(Kernel::Pi)
}
fn func(f: Func, u: Frac) -> Frac {
    Frac::of(Kernel::Fn(f, vec![u]))
}
/// Is the first term, as it is written, negative?
pub fn minus_first(u: &Frac) -> bool {
    super::write::first(&u.n).is_some_and(|c| c.sign() < 0)
}

/// `n` as a product of prime numbers; a rest without small factors counts as one of them.
pub fn primes(n: &Int) -> Option<Primes> {
    if n.bits() < 24 {
        return new_primes(n);
    }
    // Like the factors of a polynomial, this costs the same number of steps every time.
    if let Some((r, k)) = PRIMES.with_borrow(|m| m.get(n).cloned()) {
        super::spend(k)?;
        return Some(r);
    }
    let (r, k) = super::measured(|| new_primes(n));
    let r = r?;
    PRIMES.with_borrow_mut(|m| {
        if m.len() >= 500 {
            m.clear();
        }
        m.insert(n.clone(), (r.clone(), k));
    });
    Some(r)
}
type Primes = Vec<(Int, i64)>;
thread_local! {
    static PRIMES: std::cell::RefCell<std::collections::HashMap<Int, (Primes, usize)>> = std::cell::RefCell::default();
}
fn new_primes(n: &Int) -> Option<Primes> {
    let mut n = n.abs();
    let mut out: Vec<(Int, i64)> = vec![];
    let mut p = 2i64;
    while p < 60_000 {
        spend(1)?;
        if n.is_one() {
            return Some(out);
        }
        if n.mod_small(p as u32) == 0 {
            // By p, p², p⁴, … as long as there is no remainder, and again: 3¹⁰⁰⁰⁰⁰ takes a while otherwise.
            let (mut k, mut q, mut j) = (0, Int::of(p), 1);
            loop {
                spend(1)?;
                if let Some(r) = n.div_exact(&q) {
                    (n, k, q, j) = (r, k + j, q.mul(&q), 2 * j);
                } else if j > 1 {
                    (q, j) = (Int::of(p), 1);
                } else {
                    break;
                }
            }
            out.push((Int::of(p), k));
        }
        if n.small().is_some_and(|n| n > 1 && n < p * p) {
            break;
        }
        p += if p == 2 { 1 } else { 2 };
    }
    if !n.is_one() {
        let (b, k) = n.power();
        out.push((b, i64::from(k)));
    }
    Some(out)
}

/// A positive fraction to the power of a fraction
fn number_power(c: &Rat, e: Power) -> Option<Frac> {
    if c.is_one() {
        return Some(Frac::int(1));
    }
    if e.d == 1 {
        spend(c.bits() * e.n.unsigned_abs() as usize / 16)?;
        return Some(Frac::rat(c.pow(e.n.try_into().ok()?)));
    }
    let mut r = Rat::ONE;
    let mut m: Mono = vec![];
    for (v, s) in [(&c.n, 1), (&c.d, -1)] {
        for (p, k) in primes(v)? {
            let x = Power::new(s * k * e.n, e.d)?;
            let n = x.floor();
            spend(p.bits() * n.unsigned_abs() as usize / 16)?;
            r = r.mul(&Rat::whole(p.clone()).pow(n.try_into().ok()?));
            let rest = x.add(Power::int(-n))?;
            if rest.n > 0 {
                m.push((number_of(Kernel::Base(p)), rest));
            }
        }
    }
    m.sort_by_key(|p| p.0);
    Some(Frac::sum(Sum(vec![(m, r)])))
}

/// e to the power of `u`
pub fn exp(u: &Frac, conds: &[Cond]) -> Option<Frac> {
    let one = |v: Frac, c: &Rat| {
        // x^((ln 3 − ln 2)/π) is 0 at 0, but one divided by x^((ln 2 − ln 3)/π) has no value there.
        let turned = super::write::under_log(&v).is_some_and(|(_, b, w)| !b.is_fixed() && w.is_fixed() && sign_of(&w).is_some_and(|s| s < 0));
        let (v, c) = if turned { (v.neg(), c.neg()) } else { (v, c.clone()) };
        Frac::power_of(number_of(Kernel::Exp(v)), Power::of(&c)?)
    };
    if !u.d.is_one() {
        // e to the power of (6x + 2)/(x − 1) is the second power of the one with (3x + 1)/(x − 1).
        let c = u.n.content();
        return one(Frac { n: u.n.scale(&c.inv()), d: u.d.clone() }, &c);
    }
    let mut out = Frac::int(1);
    for (m, c) in &u.n.0 {
        // e to the power of 2 ln(x) is x².
        let f = match &m[..] {
            [(k, Power::ONE)] if let Kernel::Fn(Func::Ln, v) = &*kernel(*k) => power(&v[0], Power::of(c)?, conds)?,
            _ => one(Frac::sum(Sum(vec![(m.clone(), Rat::ONE)])), c)?,
        };
        out = out.mul(&f)?;
    }
    Some(out)
}

/// The logarithm of something positive
pub fn ln(u: &Frac) -> Option<Frac> {
    if let Some(r) = u.as_rat() {
        if r.sign() <= 0 {
            return None;
        }
        let one = |v: &Int| if v.is_one() { Frac::int(0) } else { func(Func::Ln, Frac::rat(Rat::whole(v.clone()))) };
        return one(&r.n).sub(&one(&r.d));
    }
    // ln(e²ˣ · u) = 2x + ln(u)
    let pull = |s: &Sum| -> Option<(Frac, Sum)> {
        let mut out = Frac::int(0);
        let mut rest = s.clone();
        let single = s.0.len() == 1 && s.is_fixed();
        for (k, e) in s.common() {
            match &*kernel(k) {
                Kernel::Exp(v) => out = out.add(&v.scale(&e.rat()))?,
                Kernel::Base(v) if single => out = out.add(&func(Func::Ln, Frac::rat(Rat::whole(v.clone()))).scale(&e.rat()))?,
                _ => continue,
            }
            rest = rest.div_exact(&Sum(vec![(vec![(k, e)], Rat::ONE)]))?;
        }
        Some((out, rest))
    };
    let ((a, n), (b, d)) = (pull(&u.n)?, pull(&u.d)?);
    let out = a.sub(&b)?;
    let rest = Frac::new(n, d)?;
    let l = if rest.as_rat().is_some() {
        ln(&rest)?
    } else if let (Some(r), false) = (rest.n.as_rat(), rest.d.is_one()) {
        func(Func::Ln, Frac::new(rest.d.clone(), Sum::rat(r))?).neg()
    } else {
        func(Func::Ln, rest)
    };
    out.add(&l)
}

/// sin(tπ) for the angles with short values
fn known_sine(t: &Rat) -> Option<Frac> {
    // Between 0 and 1/2, with the sign
    let two = Rat::int(2);
    let mut t = t.sub(&Rat::whole(t.div(&two).floor()).mul(&two));
    let minus = t >= Rat::ONE;
    if minus {
        t = t.sub(&Rat::ONE);
    }
    if t > half() {
        t = Rat::ONE.sub(&t);
    }
    let k = t.mul(&Rat::int(60)).small()?;
    let r = |list: &[(i64, i64)], d: i64| {
        let s = list.iter().try_fold(Frac::int(0), |s, &(c, r)| s.add(&number_power(&Rat::int(r), Power { n: 1, d: 2 })?.scale(&Rat::int(c))))?;
        Some(s.scale(&Rat::frac(1, d)))
    };
    let v = match k {
        0 => Frac::int(0),
        5 => r(&[(1, 6), (-1, 2)], 4)?,
        6 => r(&[(1, 5), (-1, 1)], 4)?,
        10 => Frac::rat(half()),
        15 => r(&[(1, 2)], 2)?,
        18 => r(&[(1, 5), (1, 1)], 4)?,
        20 => r(&[(1, 3)], 2)?,
        25 => r(&[(1, 6), (1, 2)], 4)?,
        30 => Frac::int(1),
        _ => return None,
    };
    Some(if minus { v.neg() } else { v })
}

/// The sine, or the cosine if `cos` is set
pub fn sine(u: &Frac, cos: bool) -> Option<Frac> {
    // u = tπ + r
    let p = number_of(Kernel::Pi);
    let t = if u.d.is_one() { u.n.0.iter().find(|t| t.0 == [(p, Power::ONE)]).map_or(Rat::ZERO, |t| t.1.clone()) } else { Rat::ZERO };
    let r = u.sub(&pi().scale(&t))?;
    if r.is_zero() {
        let t = if cos { t.add(&half()) } else { t };
        if let Some(v) = known_sine(&t) {
            return Some(v);
        }
        // Between 0 and 1/4: sin(3π/7) = cos(π/14)
        let two = Rat::int(2);
        let mut t = t.sub(&Rat::whole(t.div(&two).floor()).mul(&two));
        let minus = t >= Rat::ONE;
        if minus {
            t = t.sub(&Rat::ONE);
        }
        if t > half() {
            t = Rat::ONE.sub(&t);
        }
        let v = if t > Rat::frac(1, 4) { func(Func::Cos, pi().scale(&half().sub(&t))) } else { func(Func::Sin, pi().scale(&t)) };
        return Some(if minus { v.neg() } else { v });
    }
    if minus_first(&r) {
        let v = sine(&u.neg(), cos)?;
        return Some(if cos { v } else { v.neg() });
    }
    // Quarters of a turn: sin(r + π/2) = cos(r)
    let twice = t.mul(&Rat::int(2));
    // sin(x + π/3) stays a sine and does not become cos(x − π/6).
    let quarters = if twice.is_whole() { twice.n } else { t.add(&half()).floor().mul(&Int::of(2)) };
    let t = t.sub(&Rat::whole(quarters.clone()).mul(&half()));
    let q = quarters.mod_small(4) + u32::from(cos);
    let v = r.add(&pi().scale(&t))?;
    let (f, minus) = match q % 4 {
        0 => (Func::Sin, false),
        1 => (Func::Cos, false),
        2 => (Func::Sin, true),
        _ => (Func::Cos, true),
    };
    let v = match of_arc(f, &v) {
        Some(w) => w?,
        None => func(f, v),
    };
    Some(if minus { v.neg() } else { v })
}

/// sin(arcsin(x)) = x, cos(arcsin(x)) = √(1 − x²), cos(arctan(x)) = 1/√(1 + x²)
fn of_arc(f: Func, u: &Frac) -> Option<Option<Frac>> {
    let ([(m, c)], true) = (&u.n.0[..], u.d.is_one()) else { return None };
    let [(k, Power::ONE)] = m[..] else { return None };
    let Kernel::Fn(arc @ (Func::Asin | Func::Acos | Func::Atan), z) = &*kernel(k) else { return None };
    if !c.is_one() {
        return None;
    }
    let z = z[0].clone();
    let other = |plus: bool| {
        let z = z.mul(&z)?;
        root(2, &Frac::int(1).add(&if plus { z } else { z.neg() })?, &[])
    };
    Some(match (arc, f) {
        (Func::Asin, Func::Sin) | (Func::Acos, Func::Cos) => Some(z),
        (Func::Atan, Func::Sin) => other(true).and_then(|r| z.div(&r)),
        (Func::Atan, _) => other(true).and_then(|r| Frac::int(1).div(&r)),
        _ => other(false),
    })
}

/// Angles with short sines (or tangents), as parts of π
fn known_arc(u: &Frac, tan: bool) -> Option<Rat> {
    let list: &[(i64, i64)] = if tan { &[(0, 1), (1, 12), (1, 6), (1, 4), (1, 3), (5, 12)] } else { &[(0, 1), (1, 12), (1, 10), (1, 6), (1, 4), (3, 10), (1, 3), (5, 12), (1, 2)] };
    for (n, d) in list {
        let t = Rat::frac(*n, *d);
        let s = known_sine(&t)?;
        let v = if tan { s.div(&known_sine(&t.add(&half()))?)? } else { s };
        if v == *u {
            return Some(t);
        }
        if v.neg() == *u {
            return Some(t.neg());
        }
    }
    None
}

/// The angle from −π/2 to π/2 with a sine (or tangent) that is written as the one of another angle: arcsin(sin(2)) is π − 2.
fn turned(u: &Frac, tan: bool) -> Option<Frac> {
    if !u.is_fixed() {
        return None;
    }
    let half_pi = pi().scale(&half());
    // Is it a sine (or a cosine) of what, and is there a minus in front?
    let one = |s: &Sum| {
        let [(m, c)] = &s.0[..] else { return None };
        let [(k, Power::ONE)] = m[..] else { return None };
        let Kernel::Fn(f @ (Func::Sin | Func::Cos), a) = &*kernel(k) else { return None };
        (c.abs() == Rat::ONE).then(|| (*f == Func::Sin, a[0].clone(), c.sign() < 0))
    };
    let (sine, mut a, minus) = one(&u.n)?;
    match (tan, u.d.is_one()) {
        (false, true) => {}
        (true, false) if one(&u.d).is_some_and(|d| d.0 != sine && d.1 == a && !d.2) => {}
        _ => return None,
    }
    if !sine {
        a = half_pi.sub(&a)?;
    }
    if minus {
        a = a.neg();
    }
    let turn = if tan { pi() } else { pi().scale(&Rat::int(2)) };
    let n = (a.interval()?.mid() / turn.interval()?.mid()).round();
    a = a.sub(&turn.scale(&exact(n)?))?;
    for _ in 0..2 {
        let (above, below) = (sign_of(&a.sub(&half_pi)?)?, sign_of(&a.add(&half_pi)?)?);
        if above <= 0 && below >= 0 {
            return Some(a);
        }
        // sin(π − a) = sin(a)
        a = if above > 0 { pi() } else { pi().neg() }.sub(&a)?;
        if tan {
            return None;
        }
    }
    None
}

/// The absolute value. `fine` splits it into the ones of all factors.
pub fn abs(u: &Frac, conds: &[Cond], fine: bool) -> Option<Frac> {
    let one = |s: &Sum| -> Option<Frac> {
        let sign = surely(s, conds);
        if sign.at_least_0() {
            return Some(Frac::sum(s.clone()));
        }
        if sign.at_most_0() {
            return Some(Frac::sum(s.neg()));
        }
        let (c, f) = factors(s)?;
        let mut out = Sum::rat(c.abs());
        let mut left = Sum::one();
        for (f, e) in f {
            let sign = surely(&f, conds);
            let known = sign.at_least_0() || sign.at_most_0();
            if known {
                out = out.mul(&power_sum(&if sign.at_least_0() { f } else { f.neg() }, e)?)?;
            } else if e.d > 1 {
                // A power of a kernel with a root in it: √x is never negative
                out = out.mul(&power_sum(&f, e)?)?;
            } else {
                out = out.mul(&f.pow((e.n - e.n % 2) as u32)?)?;
                if e.n % 2 == 1 && fine {
                    out = out.mul(&Sum::kernel(number_of(Kernel::Abs(positive(&f)))))?;
                } else if e.n % 2 == 1 {
                    left = left.mul(&f)?;
                }
            }
        }
        if !left.is_one() {
            out = out.mul(&Sum::kernel(number_of(Kernel::Abs(positive(&left)))))?;
        }
        Some(Frac::sum(out))
    };
    let n = one(&u.n)?;
    if u.d.is_one() { Some(n) } else { n.div(&one(&u.d)?) }
}
/// With a plus in front of the first term, as it is written
fn positive(s: &Sum) -> Sum {
    if super::write::first(s).is_some_and(|c| c.sign() < 0) { s.neg() } else { s.clone() }
}
/// A power of a factor from [`factors`]; only single kernels have ones that are not whole.
fn power_sum(f: &Sum, e: Power) -> Option<Sum> {
    if e.d == 1 {
        return f.pow(e.n as u32);
    }
    let [(m, _)] = &f.0[..] else { return None };
    let [(k, _)] = m[..] else { return None };
    Sum(vec![(vec![(k, e)], Rat::ONE)]).reduce()
}

/// The `n`-th root. For an even `n`, the conditions say that `u` is not negative.
pub fn root(n: u32, u: &Frac, conds: &[Cond]) -> Option<Frac> {
    if n == 1 || u.is_zero() {
        return Some(u.clone());
    }
    let e = Power::new(1, n.into())?;
    if let Some(r) = u.as_rat() {
        return match r.sign() {
            1 => number_power(&r, e),
            _ if n % 2 == 1 => Some(number_power(&r.abs(), e)?.neg()),
            _ => None,
        };
    }
    if u.is_fixed() {
        let sign = sign_of(u)?;
        if sign < 0 {
            return if n % 2 == 1 { Some(root(n, &u.neg(), conds)?.neg()) } else { None };
        }
        // A product: √(2π) = √2 · √π, √(e²) = e
        if let ([(m, c)], [(md, cd)]) = (&u.n.0[..], &u.d.0[..]) {
            let mut out = number_power(&c.div(cd), e)?;
            for (list, s) in [(m, 1), (md, -1)] {
                for (k, p) in list {
                    let q = Power::new(p.n * s, p.d * i64::from(n))?;
                    out = out.mul(&match &*kernel(*k) {
                        Kernel::Base(_) | Kernel::Exp(_) => Frac::power_of(*k, q)?,
                        // The square root of π³ is π√π.
                        _ if p.d == 1 && value(*k, Power::ONE).is_some_and(|v| v.sign() > 0) => {
                            let r = Frac::sum(Sum::kernel(number_of(Kernel::Root(n, Sum::kernel(*k)))));
                            let whole = Frac::power_of(*k, Power::int((p.n * s).div_euclid(n.into())))?;
                            whole.mul(&r.pow((p.n * s).rem_euclid(n.into()) as i32)?)?
                        }
                        _ => return plain_root(n, u, conds),
                    })?;
                }
            }
            return Some(out);
        }
        // √(3 + 2√2) = 1 + √2
        if n == 2 && let Some(r) = denested(u) {
            return Some(r);
        }
        let c = u.n.content();
        let d = u.d.as_rat()?;
        let k = c.abs().div(&d);
        let rest = Frac::sum(u.n.scale(&c.abs().inv()));
        let r = Frac::sum(Sum::kernel(number_of(Kernel::Root(n, rest.n))));
        return number_power(&k, e)?.mul(&r);
    }
    plain_root(n, u, conds)
}
/// √(a + b√c) as a sum of two roots, if a² − b²c is a square
fn denested(u: &Frac) -> Option<Frac> {
    let d = u.d.as_rat()?;
    let [(m, a), (w, b)] = &u.n.0[..] else { return None };
    if !m.is_empty() || a.sign() < 0 || !w.iter().all(|p| p.1 == Power { n: 1, d: 2 } && matches!(&*kernel(p.0), Kernel::Base(_))) {
        return None;
    }
    let c = Sum(vec![(w.clone(), Rat::ONE)]).pow(2)?.as_rat()?;
    let (a, b) = (a.div(&d), b.div(&d));
    let s = a.mul(&a).sub(&b.mul(&b).mul(&c));
    let r = Rat { n: s.n.root(2)?, d: s.d.root(2)? };
    let part = |v: Rat| number_power(&v.mul(&half()), Power { n: 1, d: 2 });
    if r >= a {
        return None;
    }
    let (p, q) = (part(a.add(&r))?, part(a.sub(&r))?);
    if b.sign() > 0 { p.add(&q) } else { p.sub(&q) }
}
/// Do the conditions say that none of the factors is 0?
fn is_not_0(s: &Sum, conds: &[Cond]) -> bool {
    let of = |f: &Sum| conds.iter().any(|c| matches!(c, Cond::NonZero(q) | Cond::Pos(q) if q.primitive() == f.primitive())) || surely(f, conds) == Sign::Pos;
    !conds.is_empty() && (of(s) || factors(s).is_some_and(|f| f.1.iter().all(|f| of(&f.0))))
}
/// Roots of roots in simpler parts where a derivative has a value: the one of √(x √(x + 1)) has none at −1, so ⁴√(x + 1) √x
/// may stand in it.
pub fn roots_apart(u: &Frac, conds: &[Cond]) -> Option<Frac> {
    let nested = |k: K| matches!(&*kernel(k), Kernel::Root(n, s) if n % 2 == 0 && s.kernels().iter().any(|k| matches!(&*kernel(*k), Kernel::Root(..))));
    if !u.kernels().into_iter().any(nested) {
        return Some(u.clone());
    }
    let mut conds = conds.to_vec();
    conds.extend(factors(&u.d)?.1.into_iter().map(|f| Cond::NonZero(f.0)));
    u.map(&mut |k, e| match &*kernel(k) {
        Kernel::Root(n, s) if nested(k) => root(*n, &Frac::sum(s.clone()), &conds)?.pow(e.n.try_into().ok().filter(|_| e.d == 1)?),
        _ => Frac::power_of(k, e),
    })
}
/// The root of a formula. What is a power comes out of it: √(8x²) = 2√2 · |x|.
fn plain_root(n: u32, u: &Frac, conds: &[Cond]) -> Option<Frac> {
    let e = Power::new(1, n.into())?;
    let even = n.is_multiple_of(2);
    // No denominator under the root: √(a/b) = √(ab) / |b|
    let under = u.n.mul(&u.d.pow(n - 1)?)?;
    let below = if even { abs(&Frac::sum(u.d.clone()), conds, false)? } else { Frac::sum(u.d.clone()) };
    let (c, f) = factors(&under)?;
    // √(e²ˣ) = eˣ, and roots of roots
    let mut out = Frac::int(1);
    let mut rest: Vec<(Sum, i64)> = vec![];
    // √(√a · b) is ⁴√a · √b only if b is not negative where a is 0: with a value there, √(√(x + 1)·x) is 0 at −1, but √x has none.
    let safe = |i: usize, zero: Option<&Sum>| {
        if !even || f.len() == 1 && c.sign() > 0 || surely(&f[i].0, conds) == Sign::Pos || zero.is_some_and(|z| is_not_0(z, conds)) {
            return true;
        }
        let others = f.iter().enumerate().filter(|o| o.0 != i && surely(&o.1.0, conds) != Sign::Pos).try_fold(Sum::rat(Rat::int(c.sign().into())), |s, (_, (f, p))| {
            if p.d == 1 { s.mul(&f.pow(p.n.try_into().ok()?)?) } else { None }
        });
        others.is_some_and(|o| surely(&o, conds).at_least_0() || zero.is_some_and(|z| fits_at(z, &o)))
    };
    let mut c = c.clone();
    for (i, (f, p)) in f.iter().enumerate() {
        let (f, p) = (f.clone(), *p);
        let k = if let [(m, _)] = &f.0[..] && let [(k, _)] = m[..] { Some(k) } else { None };
        let x = k.map(kernel);
        match (k, x.as_deref()) {
            (Some(k), Some(Kernel::Exp(_) | Kernel::Base(_))) if p.d > 1 || safe(i, None) => out = out.mul(&Frac::power_of(k, p.mul(e)?)?)?,
            (_, Some(Kernel::Root(m, v))) if (m % 2 == 0 || !even || surely(v, conds).at_least_0()) && safe(i, Some(v)) => {
                out = out.mul(&root(m * n, &Frac::sum(v.clone()), conds)?.pow(p.n.try_into().ok()?)?)?;
            }
            _ if p.d > 1 => return None,
            _ => rest.push((f, p.n)),
        }
    }
    // √(x⁴ + …) with a common step: the fourth root of x² is √|x|.
    let g = rest.iter().fold(Int::of(n.into()), |g, f| g.gcd(&Int::of(f.1))).small()?;
    if g > 1 && !rest.is_empty() {
        let inside = rest.iter().try_fold(Sum::one(), |s, (f, k)| s.mul(&f.pow((k / g) as u32)?))?;
        let inside = if even && g % 2 == 0 { abs(&Frac::sum(inside), conds, false)? } else { Frac::sum(inside).scale(&Rat::int(c.sign().into())) };
        let r = root(n / g as u32, &inside, conds)?;
        return out.mul(&number_power(&c.abs(), e)?)?.mul(&r)?.div(&below);
    }
    // Powers come out if this does not take a point away: √(x²(x − 1)) has a value at 0, but |x|√(x − 1) has none.
    let whole = |s: &[(Sum, i64)]| s.iter().try_fold(Sum::one(), |s, (f, k)| s.mul(&f.pow((*k % i64::from(n)) as u32)?));
    for i in 0..rest.len() {
        let (f, k) = rest[i].clone();
        let times = k / i64::from(n);
        if times == 0 {
            continue;
        }
        let left = whole(&rest)?.scale(&Rat::int(c.sign().into()));
        // √(1 − x²/a²) is √(a² − x²)/|a|, because a is not 0.
        let known = conds.iter().any(|c| matches!(c, Cond::NonZero(q) if q.primitive() == f.primitive())) || !u.d.is_fixed() && u.d.div_exact(&f).is_some();
        let safe = !even || known || k % i64::from(n) > 0 || matches!(surely(&f, conds), Sign::Pos | Sign::Neg) || surely(&left, conds).at_least_0() || fits_at(&f, &left);
        if !safe {
            continue;
        }
        let p = Frac::sum(f.pow(times as u32)?);
        out = out.mul(&if even { abs(&p, conds, false)? } else { p })?;
        rest[i].1 = k % i64::from(n);
    }
    let minus = !even && c.sign() < 0;
    if minus {
        c = c.neg();
    }
    let inside = rest.iter().try_fold(Sum::one(), |s, (f, k)| s.mul(&f.pow(*k as u32)?))?;
    if inside.is_one() && c.sign() > 0 {
        out = out.mul(&number_power(&c, e)?)?;
    } else {
        // Whole numbers without powers stay under the root: √(2x)
        let k = Frac::rat(c.abs());
        let r = number_power(&c.abs(), e)?;
        let out_of = Rat { n: r.n.content().abs().n, d: r.n.content().d.clone() };
        let stay = k.as_rat()?.div(&out_of.pow(n as i32));
        let stay = if stay.is_whole() { stay } else { return None };
        let inside = inside.scale(&stay).scale(&Rat::int(c.sign().into()));
        out = out.mul(&Frac::sum(Sum::kernel(number_of(Kernel::Root(n, inside)))))?.scale(&out_of);
    }
    let out = if minus { out.neg() } else { out };
    out.div(&below)
}
/// Is `left` not negative wherever `f` is 0?
pub fn fits_at(f: &Sum, left: &Sum) -> bool {
    let (Some((k, p, _, 1)), Some((j, q, c, 1))) = (f.in_one(), left.in_one()) else { return false };
    let q: poly::Poly = if c.sign() < 0 { poly::scale(&q, &Int::of(-1)) } else { q };
    let Some(z) = (if k == j && matches!(&*kernel(k), Kernel::Var(_) | Kernel::Letter(_)) { super::poly_zeros(&p) } else { None }) else { return false };
    let w = Rat::new(Int::ONE, Int::of(10).pow(20));
    z.iter().all(|r| {
        // No zero of the other one may be close.
        poly::closer(&p, r, &w).is_some_and(|(a, b)| {
            poly::sign_at(&q, &a) > 0 && poly::sign_at(&q, &b) > 0 && super::poly_zeros(&q).is_some_and(|z| z.iter().all(|s| s.1 < a || s.0 > b))
        })
    })
}

/// A power with a fraction as exponent. The base is not negative if the exponent is not whole.
pub fn power(u: &Frac, e: Power, conds: &[Cond]) -> Option<Frac> {
    if e.d == 1 { u.pow(e.n.try_into().ok()?) } else { root(e.d.try_into().ok()?, u, conds)?.pow(e.n.try_into().ok()?) }
}

/// Reads expressions and collects their conditions.
#[derive(Default, Debug)]
pub struct Reader {
    pub conds: Vec<Cond>,
    /// The formula surely has no value anywhere, like 1/0.
    pub nowhere: bool,
}

/// a² − b²s for a + b√s. If this is not 0, a + b√s is not 0 either.
pub fn without_root(f: &Sum) -> Option<Sum> {
    let ks: Vec<K> = f.kernels().into_iter().filter(|k| matches!(&*kernel(*k), Kernel::Root(2, _))).collect();
    let [k] = ks[..] else { return None };
    let Kernel::Root(_, s) = &*kernel(k) else { return None };
    match &f.along(k)[..] {
        [(z, a), (Power::ONE, b)] if z.n == 0 => Some(a.pow(2)?.sub(&b.pow(2)?.mul(s)?)),
        _ => None,
    }
}
/// What stands between the bars of |s|
fn size_of(f: &Sum) -> Option<Sum> {
    match &f.0[..] {
        [(m, _)] if m.len() == 1 => match &*kernel(m[0].0) {
            Kernel::Abs(s) if !s.is_fixed() => Some(s.clone()),
            _ => None,
        },
        _ => None,
    }
}
/// What must be positive so that a power is not 0: x for x to the power of π
pub fn bases_of(f: &Sum) -> Vec<Frac> {
    match &f.0[..] {
        [(m, _)] if m.len() == 1 && let Kernel::Exp(u) = &*kernel(m[0].0) => super::write::bases(u).into_iter().map(|b| b.0).collect(),
        _ => vec![],
    }
}
impl Reader {
    fn gone<T>(&mut self) -> Option<T> {
        self.nowhere = true;
        None
    }
    fn add(&mut self, c: Cond) {
        if !self.conds.contains(&c) {
            self.conds.push(c);
        }
    }
    /// Is it surely not 0, with what is known?
    pub fn known(&self, s: &Sum) -> Option<()> {
        if s.is_zero() {
            return None;
        }
        factors(s)?.1.iter().all(|(f, _)| {
            let same = |p: &Sum| p.primitive() == f.primitive();
            matches!(surely(f, &self.conds), Sign::Pos | Sign::Neg) || self.conds.iter().any(|c| matches!(c, Cond::NonZero(p) | Cond::Pos(p) if same(p)))
        }).then_some(())
    }
    /// The formula must not be 0.
    pub fn nonzero(&mut self, u: &Frac) -> Option<()> {
        if u.is_fixed() {
            return if sign_of(u)? == 0 { self.gone() } else { Some(()) };
        }
        if super::deep::vanishes(u) {
            return self.gone();
        }
        // (x + 1)⁻ˣ is 1/(x + 1)ˣ here, and it is 0 at −1.
        for (f, _) in if u.d.is_one() { vec![] } else { factors(&u.d)?.1 } {
            bases_of(&f).iter().try_for_each(|b| self.positive(b))?;
        }
        for (f, _) in factors(&u.n)?.1 {
            // a + √(a² − b²) = 0 needs b² = 0.
            if without_root(&f).is_some_and(|d| self.known(&d).is_some()) {
                continue;
            }
            // |x| ≠ 0 is x ≠ 0.
            if let Some(s) = size_of(&f) {
                self.nonzero(&Frac::sum(s))?;
            } else if let v @ [_, ..] = &bases_of(&f)[..] {
                v.iter().try_for_each(|b| self.positive(b))?;
            } else if let [(m, _)] = &f.0[..]
                && let [(k, _)] = m[..]
                && let Kernel::Root(_, s) = &*kernel(k)
                && !s.is_fixed()
            {
                // √a ≠ 0 is a ≠ 0.
                self.nonzero(&Frac::sum(s.clone()))?;
            } else if !f.is_fixed() && !matches!(surely(&f, &self.conds), Sign::Pos | Sign::Neg) {
                self.add(Cond::NonZero(f));
            }
        }
        Some(())
    }
    fn sign(&mut self, u: &Frac, strict: bool) -> Option<()> {
        self.sign_of_product(&[&u.n, &u.d], strict)
    }
    fn sign_of_product(&mut self, parts: &[&Sum], strict: bool) -> Option<()> {
        let s = parts.iter().try_fold(Sum::one(), |a, b| a.mul(b))?;
        match surely(&s, &self.conds) {
            Sign::Pos => return Some(()),
            Sign::NonNeg | Sign::Zero if !strict => return Some(()),
            Sign::Neg => return self.gone(),
            Sign::Zero | Sign::NonPos if strict => return self.gone(),
            _ if s.is_fixed() => return None,
            _ => {}
        }
        // x³ ≥ 0 is x ≥ 0, and x²(x − 1) > 0 is x − 1 > 0 and x ≠ 0.
        // Every part for itself: the factors of a product would have to be found again.
        let mut out = Sum::one();
        let mut todo = vec![];
        for p in parts.iter().rev() {
            let (c, f) = factors(p)?;
            if c.sign() < 0 {
                out = out.neg();
            }
            todo.extend(f.into_iter().rev());
        }
        let mut list: Vec<(Sum, Power)> = vec![];
        while let Some((f, e)) = todo.pop() {
            let inner = if let [(m, _)] = &f.0[..]
                && let [(k, _)] = m[..]
            {
                match &*kernel(k) {
                    // √a and |a| have the sign of a², and ∛a that of a.
                    Kernel::Root(n, s) if !s.is_fixed() => Some((s.clone(), if n % 2 == 0 { Power::int(2) } else { e })),
                    Kernel::Abs(s) if !s.is_fixed() => Some((s.clone(), Power::int(2))),
                    _ => None,
                }
            } else {
                None
            };
            if let Some((s, e)) = inner {
                let (c, more) = factors(&s)?;
                if c.sign() < 0 && e.n % 2 == 1 {
                    out = out.neg();
                }
                for (f, n) in more.into_iter().rev() {
                    todo.push((f, n.mul(e)?));
                }
                continue;
            }
            match list.iter_mut().find(|l| l.0 == f) {
                Some(l) => l.1 = l.1.add(e)?,
                None => list.push((f, e)),
            }
        }
        let mut even = vec![];
        for (f, e) in list {
            let bases = bases_of(&f);
            for b in &bases {
                if strict {
                    self.positive(b)?;
                } else if surely(&b.n.mul(&b.d)?, &self.conds) != Sign::Pos {
                    // xᵖ is 0 at 0 for a positive p.
                    even.push(b.n.mul(&b.d)?);
                }
            }
            if !bases.is_empty() {
                continue;
            }
            match surely(&f, &self.conds) {
                Sign::Pos => continue,
                Sign::NonNeg if self.conds.contains(&Cond::NonZero(f.clone())) => continue,
                Sign::Neg => {
                    if e.n % 2 == 1 {
                        out = out.neg();
                    }
                    continue;
                }
                _ => {}
            }
            let single = |f: &Sum, e: Power| Sum(f.0.iter().map(|(m, c)| (m.iter().map(|p| (p.0, e)).collect(), c.clone())).collect());
            if e.d > 1 {
                out = out.mul(&single(&f, e))?;
            } else if e.n % 2 == 1 {
                out = out.mul(&f)?;
            } else if strict {
                self.nonzero(&Frac::sum(f))?;
            } else if !self.conds.contains(&Cond::NonZero(f.clone())) {
                even.push(f);
            }
        }
        // (a − b)² ≥ 0 says nothing, but a²(a − 1) ≥ 0 is right for a = 0, too.
        if out.as_rat().is_none_or(|r| r.sign() < 0) {
            for f in even {
                // a²(1 − a) ≥ 0 is 1 − a ≥ 0, because this is right for a = 0 as well.
                if let [(m, _)] = &f.0[..]
                    && let [(k, _)] = m[..]
                    && matches!(&*kernel(k), Kernel::Var(_) | Kernel::Letter(_))
                    && !out.kernels().iter().any(|j| *j != k && super::zeros::has(*j, k))
                    && surely(&Sum(out.0.iter().filter(|t| t.0.iter().all(|p| p.0 != k)).cloned().collect()), &self.conds).at_least_0()
                {
                    continue;
                }
                out = out.mul(&f)?.mul(&f)?;
            }
        }
        match (out.as_rat().map(|r| r.sign()), strict) {
            (Some(1), _) => return Some(()),
            (Some(_), _) => return self.gone(),
            _ => {}
        }
        self.add(if strict { Cond::Pos(out) } else { Cond::NonNeg(out) });
        Some(())
    }
    pub fn positive(&mut self, u: &Frac) -> Option<()> {
        self.sign(u, true)
    }
    pub fn not_negative(&mut self, u: &Frac) -> Option<()> {
        self.sign(u, false)
    }
    /// u v ≤ 0
    pub fn not_same_sign(&mut self, u: &Frac, v: &Frac) -> Option<()> {
        self.sign_of_product(&[&u.n.neg(), &u.d, &v.n, &v.d], false)
    }

    pub fn read(&mut self, e: &Expr) -> Option<Frac> {
        spend(1)?;
        Some(match e {
            Expr::Num(v) => Frac::rat(decimal(*v)?),
            Expr::Big(r) => Frac::rat((**r).clone()),
            Expr::Near(v) => number(*v)?,
            Expr::Deg(a) => self.read(a)?.mul(&pi().scale(&Rat::frac(1, 180)))?,
            Expr::Pi => pi(),
            Expr::E => exp(&Frac::int(1), &[])?,
            Expr::Var(i) => Frac::of(Kernel::Var(*i)),
            Expr::Letter(c) => Frac::of(Kernel::Letter((**c).into())),
            Expr::Neg(a) => self.read(a)?.neg(),
            Expr::Bin(op, a, b) => {
                let (u, v) = (self.read(a)?, self.read(b)?);
                match op {
                    '+' => u.add(&v)?,
                    '-' => u.sub(&v)?,
                    '*' => u.mul(&v)?,
                    '/' => {
                        self.nonzero(&v)?;
                        u.div(&v)?
                    }
                    '^' => self.power(&u, &v, b.has_vars() || super::write::has_letters(b))?,
                    _ => return None,
                }
            }
            Expr::Fn(f, v) => {
                let v: Vec<Frac> = v.iter().map(|a| self.read(a)).collect::<Option<_>>()?;
                self.apply(*f, &v)?
            }
            _ => return None,
        })
    }
    /// If there are letters in the exponent, even in x^(1 + a − a), the base must not be negative.
    fn power(&mut self, u: &Frac, v: &Frac, letters: bool) -> Option<Frac> {
        // 0^(a − a) is 0⁰, which is 1 here.
        if letters && let Some(r) = v.as_rat().filter(|r| !u.is_zero() || !r.is_zero()) {
            if r.sign() > 0 { self.not_negative(u)? } else { self.positive(u)? }
        }
        if let Some(r) = v.as_rat() {
            if r.is_zero() {
                return Some(Frac::int(1));
            }
            if r.is_whole() {
                if r.sign() < 0 {
                    self.nonzero(u)?;
                }
            } else if r.sign() < 0 {
                self.positive(u)?;
            } else {
                self.not_negative(u)?;
            }
            return power(u, Power::of(&r)?, &self.conds);
        }
        // e itself, or another positive number
        let fixed = u.is_fixed();
        if v.is_fixed() {
            if sign_of(v)? > 0 { self.not_negative(u)? } else { self.positive(u)? }
            // 0 to the power of π
            if u.is_zero() {
                return Some(Frac::int(0));
            }
        } else if let sign = surely(&u.n.mul(&u.d)?, &self.conds) && sign != Sign::Pos {
            if !fixed && sign == Sign::Neg {
                return self.gone();
            }
            // (−|x|) to the power of 2ˣ has only one value, at 0, and its logarithm would be that of |x|.
            if fixed || matches!(sign, Sign::NonPos | Sign::Zero) {
                // 0 or a negative number with x in the exponent
                return None;
            }
            // x to the power of x: 0 to the power of 0 has no value.
            if v.div(u).and_then(|r| r.as_rat()).is_some_and(|r| r.sign() > 0) {
                self.positive(u)?;
            } else {
                self.add(Cond::Power(u.clone(), v.clone()));
            }
        }
        if u.is_zero() {
            return None;
        }
        exp(&v.mul(&ln(u)?)?, &self.conds)
    }
    pub fn apply(&mut self, f: Func, v: &[Frac]) -> Option<Frac> {
        let u = v.first()?;
        let odd = |f: Func, u: &Frac| if minus_first(u) { func(f, u.neg()).neg() } else { func(f, u.clone()) };
        Some(match f {
            Func::Sqrt => {
                if !super::deep::is_square_of_waves(u) {
                    self.not_negative(u)?;
                }
                root(2, u, &self.conds)?
            }
            Func::Cbrt => root(3, u, &self.conds)?,
            // root(n, x)
            Func::Root => {
                let n = u.as_rat()?.small().filter(|n| (1..=1 << 20).contains(n))? as u32;
                if n % 2 == 0 {
                    self.not_negative(&v[1])?;
                }
                root(n, &v[1], &self.conds)?
            }
            Func::Sin => sine(u, false)?,
            Func::Cos => sine(u, true)?,
            Func::Tan | Func::Cot | Func::Sec | Func::Csc => {
                let (s, c) = (sine(u, false)?, sine(u, true)?);
                let below = if matches!(f, Func::Tan | Func::Sec) { &c } else { &s };
                self.nonzero(below)?;
                match f {
                    Func::Tan => s.div(&c)?,
                    Func::Cot => c.div(&s)?,
                    _ => Frac::int(1).div(below)?,
                }
            }
            Func::Asin | Func::Acos => {
                // 1 − u² ≥ 0
                self.not_negative(&Frac::int(1).sub(&u.mul(u)?)?)?;
                match known_arc(u, false).map(|t| pi().scale(&t)).or_else(|| turned(u, false)) {
                    Some(t) if f == Func::Asin => t,
                    Some(t) => pi().scale(&half()).sub(&t)?,
                    None if f == Func::Asin => odd(f, u),
                    None => func(f, u.clone()),
                }
            }
            Func::Atan => match known_arc(u, true).map(|t| pi().scale(&t)).or_else(|| turned(u, true)) {
                Some(t) => t,
                None => odd(f, u),
            },
            Func::Sinh if u.is_zero() => Frac::int(0),
            Func::Sinh => odd(f, u),
            Func::Cosh if u.is_zero() => Frac::int(1),
            Func::Cosh => func(f, if minus_first(u) { u.neg() } else { u.clone() }),
            Func::Tanh => self.apply(Func::Sinh, v)?.div(&self.apply(Func::Cosh, v)?)?,
            Func::Abs => {
                if u.is_fixed() {
                    return Some(if sign_of(u)? < 0 { u.neg() } else { u.clone() });
                }
                abs(u, &self.conds, false)?
            }
            Func::Sign => {
                let s = surely(&u.n.mul(&u.d)?, &self.conds);
                match s {
                    Sign::Pos => Frac::int(1),
                    Sign::Neg => Frac::int(-1),
                    Sign::Zero => Frac::int(0),
                    _ if u.is_fixed() => return None,
                    _ => odd(f, u),
                }
            }
            Func::Floor | Func::Ceil | Func::Round => {
                let step = |x: &Rat| match f {
                    Func::Floor => x.floor(),
                    Func::Ceil => x.neg().floor().neg(),
                    // Halves are rounded away from 0.
                    _ if x.sign() < 0 => x.neg().add(&half()).floor().neg(),
                    _ => x.add(&half()).floor(),
                };
                if let Some(r) = u.as_rat() {
                    return Some(Frac::rat(Rat::whole(step(&r))));
                }
                if u.is_fixed() {
                    let i = u.interval().filter(|i| i.is_finite())?;
                    let (a, b) = (step(&exact(i.lo)?), step(&exact(i.hi)?));
                    return (a == b).then(|| Frac::rat(Rat::whole(a)));
                }
                func(f, u.clone())
            }
            Func::Ln | Func::Log | Func::LogB => {
                let x = if f == Func::LogB { &v[1] } else { u };
                self.positive(x)?;
                let l = ln(x)?;
                match f {
                    Func::Ln => l,
                    Func::Log => l.div(&ln(&Frac::int(10))?)?,
                    _ => {
                        self.positive(u)?;
                        let b = ln(u)?;
                        self.nonzero(&b)?;
                        l.div(&b)?
                    }
                }
            }
            Func::Exp => exp(u, &self.conds)?,
            Func::Min | Func::Max => {
                let w = v.get(1)?;
                let d = u.sub(w)?;
                if d.is_zero() {
                    return Some(u.clone());
                }
                let s = surely(&d.n.mul(&d.d)?, &self.conds);
                match (s.at_most_0(), s.at_least_0()) {
                    (true, _) => if f == Func::Min { u.clone() } else { w.clone() },
                    (_, true) => if f == Func::Min { w.clone() } else { u.clone() },
                    _ if d.is_fixed() => return None,
                    _ => Frac::of(Kernel::Fn(f, v.to_vec())),
                }
            }
            Func::X | Func::Y | Func::Z => return None,
        })
    }
}

/// The decimal number that was typed, without any rounding
pub fn decimal(v: f64) -> Option<Rat> {
    if !v.is_finite() {
        return None;
    }
    if v.fract() == 0.0 && v.abs() < 9e15 {
        return Some(Rat::int(v as i64));
    }
    // The shortest text that stands for this number
    let s = format!("{v}");
    let (a, b) = s.split_once('.').unwrap_or((&s, ""));
    Some(Rat::new(Int::parse(&format!("{a}{b}"))?, Int::of(10).pow(b.len() as u32)))
}
/// The number of the machine itself
pub fn exact(v: f64) -> Option<Rat> {
    if !v.is_finite() {
        return None;
    }
    let bits = v.to_bits();
    let e = (bits >> 52 & 0x7ff) as i32;
    let m = Int::of(((bits & ((1 << 52) - 1)) | if e > 0 { 1 << 52 } else { 0 }) as i64);
    let m = if v < 0.0 { m.neg() } else { m };
    let e = e.max(1) - 1075;
    Some(if e >= 0 { Rat::whole(m.shl(e as usize)) } else { Rat::new(m, Int::ONE.shl(-e as usize)) })
}
/// A number that was calculated or measured. If it is a short decimal, this is what is meant.
pub fn number(v: f64) -> Option<Frac> {
    use crate::formula::Op;
    match Op::measured(v, 0.0) {
        Op::Con(_, q) if q.known() => Some(Frac::rat(Rat::of(q)?)),
        _ if v.is_finite() && v != 0.0 => {
            let k = Frac::of(Kernel::Real(v.abs().to_bits()));
            Some(if v < 0.0 { k.neg() } else { k })
        }
        _ => None,
    }
}
/// Both limits as fractions
pub fn limits(i: I) -> Option<(Rat, Rat)> {
    Some((exact(i.lo)?, exact(i.hi)?))
}
