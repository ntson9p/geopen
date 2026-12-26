//! What a formula does right beside a point, or far out: limits, poles, jumps, asymptotes.
//!
//! The formula is written as a series in a small number `s > 0`, where `x = p ± sᵐ` or
//! `x = ± s⁻ᵐ`. Each coefficient is an interval that is right for every `s` up to a bound, so
//! the first ones tell the limit, and that is a proof and not a guess from nearby values.
//! Powers of e that grow or vanish faster than every power of `s` are kept as a factor.

use std::sync::Arc;

use crate::formula::{Jet, MAX, Op, Tape, is_over, unary, work, worked};
use crate::interval::*;
use crate::rational::Q;

/// How many coefficients are kept
const TERMS: usize = 14;
/// Something like `e^(-1/s)` in a sum vanishes at least like this power of `s`.
const FLAT: i32 = 12;
/// Every step is 16 times closer to the point than the one before.
const LAST: i32 = 12;
/// The highest power m for x = sᵐ: (√x/∛x)^(1/3) needs 18, and with a root of a root, it is 36.
const FINEST: i32 = 36;
/// How many fractions are kept
const EXACT: i32 = 12;
/// The most work for one look (see [`work`]). Usually it is a hundredth of that.
const LONGEST: u64 = 20_000_000;

/// Limit from one side
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lim {
    /// Not defined on this side
    Undefined,
    At(I),
    /// Grows beyond all bounds, to +∞ or −∞
    Pole(i32),
    /// None, or it could not be found out
    Unknown,
}

/// A place on the axis, and the same as a fraction if it is one
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub i: I,
    pub q: Q,
}

/// Where to look
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// The point itself
    On(Point),
    /// Right (1) or left (−1) of it
    Beside(Point, i32),
    /// Beyond all bounds to the right (1) or left (−1)
    Far(i32),
}

/// What was found out about one side of a point
#[derive(Clone, Copy, Debug)]
pub struct Side {
    pub lim: Lim,
    /// Proven, or only what the numbers suggest?
    pub sure: bool,
    /// Sign of the difference to the limit right beside the point, 0 if unknown or constant
    pub rise: i32,
    /// Constant beside the point
    pub flat: bool,
    /// Sign of the function right beside the point, and up to which distance (beyond which |x|,
    /// far out) that, or that it is undefined, is proven. 0 if unknown
    pub sign: i32,
    pub reach: f64,
    /// Surely defined and continuous up to that distance, and all values there
    pub whole: bool,
    pub all: I,
    /// `y = m x + b` far out: slope and height of the asymptote
    pub slant: Option<(I, I)>,
    /// The limit as a fraction, if that is known
    pub q: Q,
    /// How often it had to go closer: a measure for the work
    pub tries: usize,
}

impl Point {
    pub fn at(v: f64) -> Point {
        Point { i: I::at(v), q: Q::exact(v) }
    }
    pub fn frac(q: Q) -> Point {
        Point { i: q.interval(), q }
    }
    /// The place that a calculated number stands for, see [`Op::meant`]
    pub fn meant(v: f64) -> Point {
        let Op::Con(i, q) = Op::meant(v, 0.0) else { return Point::at(v) };
        Point { i, q }
    }
}

/// A series in powers of `t = sᵐ` whose coefficients are fractions. They are right for all orders
/// before `end`.
#[derive(Clone, Debug, PartialEq)]
struct Exact {
    lo: i32,
    c: Vec<Q>,
    end: i32,
}

impl Exact {
    fn num(q: Q) -> Option<Exact> {
        Exact { lo: 0, c: vec![q], end: i32::MAX }.tidy()
    }
    /// Something that vanishes at least like `t^k`
    fn below(k: i32) -> Option<Exact> {
        Some(Exact { lo: k, c: vec![], end: k })
    }
    fn at(&self, k: i32) -> Q {
        if k >= self.end {
            return Q::NONE;
        }
        usize::try_from(k - self.lo).ok().and_then(|i| self.c.get(i)).copied().unwrap_or(Q::ZERO)
    }
    fn tidy(mut self) -> Option<Exact> {
        if let Some(i) = self.c.iter().position(|q| !q.known()) {
            self.c.truncate(i);
            self.end = self.end.min(self.lo + i as i32);
        }
        let n = self.c.iter().take_while(|q| q.is_zero()).count();
        self.c.drain(..n);
        self.lo += n as i32;
        if self.c.len() as i32 > EXACT {
            self.c.truncate(EXACT as usize);
            self.end = self.end.min(self.lo + EXACT);
        }
        while self.c.last().is_some_and(|q| q.is_zero()) {
            self.c.pop();
        }
        if self.c.is_empty() {
            self.lo = self.end;
        }
        // Nothing is known at all.
        (self.end > -1000).then_some(self)
    }
    fn neg(&self) -> Exact {
        Exact { c: self.c.iter().map(|q| q.neg()).collect(), ..*self }
    }
    fn shift(&self, k: i32) -> Exact {
        Exact { lo: later(self.lo, k), c: self.c.clone(), end: later(self.end, k) }
    }
    fn add(&self, o: &Exact) -> Option<Exact> {
        let end = self.end.min(o.end);
        let top = |e: &Exact| e.lo.saturating_add(e.c.len() as i32);
        let lo = self.lo.min(o.lo).min(end);
        let hi = if self.c.is_empty() { top(o) } else if o.c.is_empty() { top(self) } else { top(self).max(top(o)) }.min(end);
        if hi.saturating_sub(lo) > 400 {
            return None;
        }
        Exact { lo, c: (lo..hi).map(|k| self.at(k).add(o.at(k))).collect(), end }.tidy()
    }
    fn mul(&self, o: &Exact) -> Option<Exact> {
        let end = later(self.end, o.lo).min(later(o.end, self.lo));
        if self.c.is_empty() || o.c.is_empty() {
            return Exact { lo: end, c: vec![], end }.tidy();
        }
        let lo = self.lo + o.lo;
        let n = (self.c.len() + o.c.len() - 1).min(end.saturating_sub(lo).clamp(0, EXACT + 1) as usize);
        worked(20 * n * n);
        let c = (0..n as i32).map(|k| (0..=k).fold(Q::ZERO, |s, j| s.add(self.at(self.lo + j).mul(o.at(o.lo + k - j))))).collect();
        Exact { lo, c, end }.tidy()
    }
    fn div(&self, o: &Exact) -> Option<Exact> {
        let first = *o.c.first()?;
        if self.c.is_empty() {
            return Some(self.shift(-o.lo));
        }
        let lo = self.lo - o.lo;
        let end = later(self.end, -o.lo).min(later(o.end, lo - o.lo));
        let mut c: Vec<Q> = vec![];
        for k in 0..EXACT.min(end.saturating_sub(lo)) {
            let r = (1..=k).fold(self.at(self.lo + k), |s, j| s.sub(o.at(o.lo + j).mul(c[(k - j) as usize])));
            c.push(r.div(first));
        }
        worked(20 * c.len() * c.len());
        let r = Exact { lo, c, end }.tidy()?;
        // Does the division end?
        if end == i32::MAX && r.mul(o).as_ref() == Some(self) {
            return Some(r);
        }
        Exact { end: r.end.min(end).min(lo + EXACT), ..r }.tidy()
    }
    /// `f₀ + f₁ w + f₂ w² + …`, where `w` vanishes at the point
    fn then(&self, f: &[Q]) -> Option<Exact> {
        let w = Exact { lo: self.lo.max(1), ..self.clone() };
        if self.c.is_empty() && self.end == i32::MAX {
            return Exact::num(f[0]);
        }
        let mut r = Exact::below(0)?;
        for q in f.iter().rev() {
            r = r.mul(&w)?.add(&Exact::num(*q)?)?;
        }
        Some(r)
    }
}

/// The Taylor coefficients of a function where they are fractions
fn series(op: &Op, at: Q) -> Vec<Q> {
    let n = EXACT as usize;
    let mut r = vec![Q::NONE; n];
    let zero = at.is_zero();
    let mut fill = |f: &mut dyn FnMut(i128) -> Q| (0..n).for_each(|k| r[k] = f(k as i128));
    let over = |k: i128| Q::frac(1, (1..=k).product());
    let odd = |k: i128| k % 2 == 1;
    let alternate = |k: i128, q: Q| if k / 2 % 2 == 1 { q.neg() } else { q };
    // (1 + w)^e, times c
    let power = |k: i128, e: Q| (0..k).fold(Q::ONE, |s, j| s.mul(e.sub(Q::int(j))).div(Q::int(j + 1)));
    match op {
        Op::Exp if zero => fill(&mut |k| over(k)),
        Op::Sin if zero => fill(&mut |k| if odd(k) { alternate(k, over(k)) } else { Q::ZERO }),
        Op::Cos if zero => fill(&mut |k| if odd(k) { Q::ZERO } else { alternate(k, over(k)) }),
        Op::Sinh if zero => fill(&mut |k| if odd(k) { over(k) } else { Q::ZERO }),
        Op::Cosh if zero => fill(&mut |k| if odd(k) { Q::ZERO } else { over(k) }),
        Op::Atan if zero => fill(&mut |k| if odd(k) { alternate(k, Q::frac(1, k)) } else { Q::ZERO }),
        Op::Asin if zero => fill(&mut |k| match k {
            1 => Q::ONE,
            3 => Q::frac(1, 6),
            5 => Q::frac(3, 40),
            _ if k < 7 => Q::ZERO,
            _ => Q::NONE,
        }),
        Op::Ln if at == Q::ONE => fill(&mut |k| if k == 0 { Q::ZERO } else { Q::frac(if odd(k) { 1 } else { -1 }, k) }),
        Op::Log10 if at == Q::ONE => r[0] = Q::ZERO,
        Op::Real(_, e) if at == Q::ONE => fill(&mut |k| power(k, *e)),
        Op::Root(m) if !zero => {
            let c = at.root(*m);
            let mut p = c;
            fill(&mut |k| {
                if k > 0 {
                    p = p.div(at);
                }
                power(k, Q::frac(1, i128::from(*m))).mul(p)
            });
        }
        _ => {}
    }
    r
}

/// Moves an order. The highest one means that there is no end.
fn later(end: i32, k: i32) -> i32 {
    if end == i32::MAX { end } else { end.saturating_add(k) }
}

/// `e^u (c₀ s^lo + c₁ s^(lo+1) + …)`
#[derive(Clone, Debug)]
struct Near {
    /// Terms that grow beyond all bounds, if there are any
    u: Option<Box<Near>>,
    lo: i32,
    c: Vec<I>,
    /// The coefficients before this order are fixed numbers. The others can depend on `s`, but
    /// stay in their interval.
    end: i32,
    /// The limit, where the coefficients do not show it, like the one of `ln s`
    lim: Lim,
    /// If that is infinite: the absolute value is at least this, with that sign.
    least: f64,
    /// The same series (without `e^u`) in fractions
    q: Option<Exact>,
}

enum Fail {
    /// Try again closer to the point.
    Closer,
    /// Try again with a power `m` that is so many times as high.
    Finer(i32),
    /// There are no values beside the point.
    Undefined,
    Unknown,
}
type Res = Result<Near, Fail>;

impl Near {
    fn num(v: I) -> Near {
        let c = if v == ZERO { vec![] } else { vec![v] };
        Near { u: None, lo: 0, c, end: i32::MAX, lim: Lim::Unknown, least: 0.0, q: None }
    }
    fn series(lo: i32, c: Vec<I>, end: i32) -> Near {
        Near { lo, c, end, ..Near::num(ZERO) }
    }
    /// `v` contains the values for all `s`, but they can differ.
    fn any(lo: i32, v: I) -> Near {
        Near::series(lo, vec![v], lo)
    }
    /// Between two numbers, or not even that; only the limit is known.
    fn wild(v: I, lim: Lim) -> Near {
        Near { lim, ..Near::any(0, v) }
    }
    /// Surely 0 everywhere
    fn is_zero(&self) -> bool {
        self.c.is_empty()
    }
    /// Is the first coefficient a fixed number?
    fn fixed(&self) -> bool {
        self.lo < self.end
    }
    /// Coefficient of `s^k`
    fn at(&self, k: i32) -> I {
        usize::try_from(k - self.lo).ok().and_then(|i| self.c.get(i)).copied().unwrap_or(ZERO)
    }
    /// All values of the series without the factor `s^lo`
    fn range(&self, eps: f64) -> I {
        let s = I::new(0.0, eps);
        self.c.iter().rev().fold(ZERO, |r, c| r.mul(s).add(*c))
    }
    /// All values
    fn values(&self, eps: f64) -> I {
        if self.is_zero() { ZERO } else { self.range(eps).mul(power(eps, self.lo)) }
    }
    /// Can it have values beyond all bounds?
    fn far(&self) -> bool {
        !self.is_zero() && (self.u.is_some() || self.lo < 0 || matches!(self.lim, Lim::Pole(_)) || !self.c[0].is_finite())
    }
    /// Removes zeros at the start and folds everything beyond the last place into it.
    fn tidy(mut self, eps: f64) -> Near {
        let n = self.c.iter().take_while(|c| **c == ZERO).count();
        self.c.drain(..n);
        self.lo += n as i32;
        if self.c.len() > TERMS {
            let rest = Near::series(0, self.c.split_off(TERMS - 1), 0).range(eps);
            self.c.push(rest);
            self.end = self.end.min(self.lo + TERMS as i32 - 1);
        }
        // Something that can be as large as it likes is not smaller because of a factor s, like e^(−ln s) · s.
        // It counts as a term without that factor.
        if self.c.iter().enumerate().any(|(i, c)| !c.is_finite() && (self.lo + i as i32 > 0 || i > 0)) {
            let lo = self.lo.min(0);
            let mut c = vec![ZERO; (1 - lo) as usize];
            for (i, v) in self.c.iter().enumerate() {
                let k = self.lo + i as i32;
                let bound = v.is_finite() && k <= 0;
                let j = if bound { (k - lo) as usize } else { -lo as usize };
                c[j] = c[j].add(if bound { *v } else { v.mul(power(eps, k)) });
            }
            let n = c.iter().take_while(|c| **c == ZERO).count();
            c.drain(..n);
            (self.lo, self.c, self.end) = (lo + n as i32, c, self.end.min(0));
        }
        while self.c.last() == Some(&ZERO) {
            self.c.pop();
        }
        if self.c.is_empty() {
            return Near { q: Exact::num(Q::ZERO), ..Near::num(ZERO) };
        }
        self
    }
    fn neg(&self) -> Near {
        let lim = match self.lim {
            Lim::At(v) => Lim::At(v.neg()),
            Lim::Pole(s) => Lim::Pole(-s),
            l => l,
        };
        Near { c: self.c.iter().map(|c| c.neg()).collect(), lim, q: self.q.as_ref().map(Exact::neg), ..self.clone() }
    }
    fn shift(&self, k: i32, m: i32, eps: f64) -> Near {
        let q = self.q.as_ref().filter(|_| k % m == 0).map(|q| q.shift(k / m));
        let r = Near { lo: self.lo + k, end: later(self.end, k), q, ..self.clone() };
        // xˣ + x = x (1 + xˣ/x), where the second term is not small
        if k > 0 && r.c.iter().any(|c| !c.is_finite()) { r.tidy(eps) } else { r }
    }
    /// Without the first coefficient, if that is the limit
    fn rest(&self, eps: f64) -> Near {
        let mut w = self.clone();
        if w.lo == 0 && !w.c.is_empty() {
            w.c[0] = ZERO;
        }
        let q = self.q.as_ref().and_then(|q| q.add(&Exact::num(q.at(0))?.neg()));
        Near { q, lim: Lim::Unknown, ..w.tidy(eps) }
    }
}

/// The highest order that is used, so that sums and small multiples of orders are never too large for the machine
const WIDE: i32 = 1 << 20;

struct Walk {
    /// `s` runs from 0 to here.
    eps: f64,
    m: i32,
    p: Option<Point>,
    /// The part of the formula that makes a point special that is not a fraction: it is 0 there
    /// by definition.
    pin: Option<Vec<Op>>,
    /// What stands for x in the function that is just being called
    inner: Option<Vec<Op>>,
    sure: bool,
    /// Could there be steps between the point and the bound?
    rough: bool,
    /// Is there a logarithm that grows beyond all bounds, more slowly than every power?
    slow: bool,
    last: bool,
}

impl Walk {
    /// Is a part of the formula 0 at the point because that is what makes the point special?
    fn pinned(&mut self, part: Vec<Op>) -> bool {
        let Some(Point { i: p, q }) = self.p else { return false };
        if q.known() || p.lo == p.hi {
            return false;
        }
        let part = match &self.inner {
            None => part,
            Some(u) => put(&part, u),
        };
        let t = Tape::new(part);
        if let Some(q) = &self.pin {
            // a − b is 0 where b − a is.
            let turned = || {
                let (Op::Sub, rest) = t.ops.split_last()? else { return None };
                let (a, b) = rest.split_at(t.operand()?);
                Some([b, a, &[Op::Sub]].concat())
            };
            return *q == t.ops || turned().is_some_and(|t| *q == t);
        }
        // Its sign has to change there.
        let step = p.mag().max(1e-300) * f64::EPSILON;
        let found = [1.0, 4.0, 16.0, 64.0, 256.0].iter().any(|k| t.range(I::at(p.lo - k * step)).sign() * t.range(I::at(p.hi + k * step)).sign() < 0);
        if found {
            self.pin = Some(t.ops);
        }
        found
    }
    /// Uses what fractions and the point itself tell about the coefficients.
    fn settle(&mut self, mut v: Near, part: impl FnOnce() -> Vec<Op>) -> Near {
        if let Some(q) = &v.q {
            let of = |k: i32| q.at(k).interval();
            if q.end == i32::MAX {
                let mut c = vec![ZERO; q.c.len().saturating_sub(1) * self.m as usize + usize::from(!q.c.is_empty())];
                (0..q.c.len()).for_each(|k| c[k * self.m as usize] = of(q.lo + k as i32));
                let lo = if q.c.is_empty() { 0 } else { q.lo * self.m };
                return Near { lo, c, end: i32::MAX, ..v }.tidy(self.eps);
            }
            for (j, c) in (v.lo..v.end).zip(&mut v.c) {
                let k = j.div_euclid(self.m);
                if k < q.end {
                    *c = if j % self.m == 0 { of(k) } else { ZERO };
                }
            }
            v = v.tidy(self.eps);
        }
        let small = |v: &Near| v.u.is_none() && v.lo == 0 && v.fixed() && v.c.first().is_some_and(|c| c.has(0.0) && c.width() < 1e-6);
        if small(&v) && self.pinned(part()) {
            v.c[0] = ZERO;
            v = v.tidy(self.eps);
        }
        v
    }
    /// Makes the first coefficient one that is surely not 0.
    fn lead(&mut self, mut a: Near) -> Res {
        loop {
            a = a.tidy(self.eps);
            let Some(&c) = a.c.first() else { return Ok(a) };
            if !c.has(0.0) {
                return if a.range(self.eps).has(0.0) { Err(Fail::Closer) } else { Ok(a) };
            }
            if !a.fixed() {
                return Err(Fail::Closer);
            }
            // Rounding hides whether this is 0. If it is as small as rounding errors are, it counts as 0.
            let size = a.c[1..].iter().fold(1.0f64, |m, c| if c.is_finite() { m.max(c.mag()) } else { m });
            if c.mag() > 1e-8 * size {
                return Err(Fail::Unknown);
            }
            self.sure = false;
            a.q = None;
            a.c[0] = ZERO;
        }
    }
    /// Sign right beside the point; 0 only if it is 0 everywhere
    fn sign(&mut self, a: &Near) -> Result<i32, Fail> {
        if let Lim::Pole(s) = a.lim {
            return if a.least > 0.0 { Ok(s) } else { Err(Fail::Closer) };
        }
        let a = self.lead(a.clone())?;
        Ok(a.range(self.eps).sign())
    }
    /// The limit, as far as it is known. Never fails, and never guesses.
    fn limit(&self, a: &Near) -> Lim {
        self.shown(a).unwrap_or(if a.u.is_some() { Lim::Unknown } else { a.lim })
    }
    /// The limit that the coefficients show
    fn shown(&self, a: &Near) -> Option<Lim> {
        let first = a.c.first().copied().unwrap_or(ZERO);
        let sure = || first == ZERO || !first.has(0.0) && !a.range(self.eps).has(0.0);
        if let Some(u) = &a.u {
            return match u.range(self.eps).sign() {
                // (xˣ + x) / 4ˣ: what stands behind e^u has to stay below some power of x.
                -1 if a.range(self.eps).is_finite() => Some(Lim::At(ZERO)),
                1 if sure() => Some(Lim::Pole(first.sign())),
                _ => None,
            };
        }
        if a.is_zero() || a.lo > 0 {
            Some(Lim::At(ZERO))
        } else if a.lo == 0 && a.fixed() {
            Some(Lim::At(first))
        } else {
            (a.lo < 0 && sure()).then(|| Lim::Pole(first.sign()))
        }
    }
    /// Keeps a limit only if the coefficients do not show it anyway.
    fn known(&self, r: Near) -> Near {
        if self.shown(&r).is_none() { r } else { Near { lim: Lim::Unknown, least: 0.0, ..r } }
    }
    /// The terms of a series that grow beyond all bounds, and their sign
    fn growing(&mut self, a: Near) -> Result<Option<(Near, i32)>, Fail> {
        let a = self.lead(Near { lim: Lim::Unknown, ..a })?;
        if a.is_zero() || a.lo >= 0 {
            return Ok(None);
        }
        let s = a.range(self.eps).sign();
        Ok(Some((a, s)))
    }
    /// A factor `e^u` with `u → −∞` is smaller than every power of `s`.
    fn flatten(&mut self, a: &Near) -> Res {
        let Some(u) = &a.u else { return Ok(a.clone()) };
        let r = u.range(self.eps);
        if r.sign() >= 0 {
            return Err(if u.c[0].has(0.0) || u.c[0].sign() < 0 { Fail::Closer } else { Fail::Unknown });
        }
        // u ≤ −k s^(−q), so s^lo e^u ≤ C s^FLAT
        let (k, q, t) = (r.mig(), f64::from(-u.lo), f64::from(FLAT - a.lo));
        let y = if t > 0.0 { (t / (k * q)).powf(1.0 / q).max(1.0 / self.eps) } else { 1.0 / self.eps };
        let c = (t * y.ln() - k * y.powf(q)).exp() * (1.0 + 1e-6);
        if !c.is_finite() || !a.range(self.eps).is_finite() {
            return Err(Fail::Closer);
        }
        let q = Exact::below((FLAT + self.m - 1) / self.m);
        Ok(Near { q, lim: Lim::At(ZERO), ..Near::any(FLAT, I::new(0.0, c.max(1e-300)).mul(a.range(self.eps))) })
    }
    fn add(&mut self, a: &Near, b: &Near) -> Res {
        if a.is_zero() || b.is_zero() {
            return Ok(if a.is_zero() { b.clone() } else { a.clone() });
        }
        if a.u.is_some() || b.u.is_some() {
            let zero = Box::new(Near::num(ZERO));
            let (ua, ub) = (a.u.as_ref().unwrap_or(&zero), b.u.as_ref().unwrap_or(&zero));
            let d = self.add(ub, &ua.neg())?;
            match self.growing(d)? {
                None => {
                    let r = self.add(&Near { u: None, ..a.clone() }, &Near { u: None, ..b.clone() })?;
                    return Ok(Near { u: a.u.clone(), ..r });
                }
                Some((_, 1)) => return self.add(b, a),
                Some((d, _)) => {
                    let b = self.flatten(&Near { u: Some(Box::new(d)), ..b.clone() })?;
                    let r = self.add(&Near { u: None, ..a.clone() }, &b)?;
                    return Ok(Near { u: a.u.clone(), ..r });
                }
            }
        }
        let top = (a.lo + a.c.len() as i32).max(b.lo + b.c.len() as i32);
        let lo = a.lo.min(b.lo);
        if top - lo > 400 {
            return Err(Fail::Unknown);
        }
        worked(200 + 10 * (top - lo) as usize);
        let c = (lo..top).map(|k| a.at(k).add(b.at(k))).collect();
        let q = a.q.as_ref().zip(b.q.as_ref()).and_then(|(a, b)| a.add(b));
        let lim = match (self.limit(a), self.limit(b)) {
            (Lim::At(x), Lim::At(y)) => Lim::At(x.add(y)),
            (Lim::Pole(s), Lim::At(_)) | (Lim::At(_), Lim::Pole(s)) => Lim::Pole(s),
            (Lim::Pole(s), Lim::Pole(t)) if s == t => Lim::Pole(s),
            _ => Lim::Unknown,
        };
        let r = Near { lim, q, ..Near::series(lo, c, a.end.min(b.end)) }.tidy(self.eps);
        // What is left of the bound
        let bound = |x: &Near, y: &Near| if x.least > 0.0 { x.least - y.values(self.eps).mag() } else { 0.0 };
        let least = bound(a, b).max(bound(b, a)) * (1.0 - 1e-12);
        Ok(self.known(Near { least: if least > 0.0 { least } else { 0.0 }, ..r }))
    }
    fn mul(&mut self, a: &Near, b: &Near) -> Res {
        if a.is_zero() || b.is_zero() {
            return Ok(Near { q: Exact::num(Q::ZERO), ..Near::num(ZERO) });
        }
        let u = match (&a.u, &b.u) {
            (Some(x), Some(y)) => {
                let s = self.add(x, y)?;
                self.growing(s)?.map(|g| Box::new(g.0))
            }
            (x, y) => x.clone().or(y.clone()),
        };
        if (a.lo + b.lo).abs() > WIDE {
            return Err(Fail::Unknown);
        }
        worked(200 + 10 * a.c.len() * b.c.len());
        let mut c = vec![ZERO; a.c.len() + b.c.len() - 1];
        for (i, x) in a.c.iter().enumerate().filter(|x| *x.1 != ZERO) {
            for (j, y) in b.c.iter().enumerate().filter(|y| *y.1 != ZERO) {
                c[i + j] = c[i + j].add(x.mul(*y));
            }
        }
        let end = later(a.end, b.lo).min(later(b.end, a.lo));
        let q = a.q.as_ref().zip(b.q.as_ref()).and_then(|(a, b)| a.mul(b));
        let mut r = Near { u, q, ..Near::series(a.lo + b.lo, c, end) }.tidy(self.eps);
        r.lim = match (self.limit(a), self.limit(b)) {
            (Lim::At(x), Lim::At(y)) => Lim::At(x.mul(y)),
            (Lim::Pole(s), Lim::At(x)) | (Lim::At(x), Lim::Pole(s)) if !x.has(0.0) => Lim::Pole(s * x.sign()),
            (Lim::Pole(s), Lim::Pole(t)) => Lim::Pole(s * t),
            _ => Lim::Unknown,
        };
        let bound = |x: &Near, y: &Near| if x.least > 0.0 && y.u.is_none() { x.least * y.values(self.eps).mig() } else { 0.0 };
        r.least = bound(a, b).max(bound(b, a)).max(a.least * b.least) * (1.0 - 1e-12);
        Ok(self.known(r))
    }
    fn div(&mut self, a: &Near, b: &Near) -> Res {
        if b.is_zero() {
            return Err(Fail::Undefined);
        }
        if let Lim::Pole(s) = b.lim {
            // 1 / ln s lies between 0 and its bound.
            if b.least <= 0.0 {
                return Err(Fail::Closer);
            }
            let inv = Near::wild(I::new(0.0, (1.0 / b.least).next_up()), Lim::At(ZERO));
            return self.mul(a, &if s < 0 { inv.neg() } else { inv });
        }
        let b = self.lead(b.clone())?;
        if b.is_zero() {
            return Err(Fail::Undefined);
        }
        // 0 / b is 0 only now that b is not 0.
        if a.is_zero() {
            return Ok(a.clone());
        }
        if (a.lo - b.lo).abs() > WIDE {
            return Err(Fail::Unknown);
        }
        let v = b.range(self.eps);
        let n = TERMS - 1;
        let mut r = a.c.clone();
        r.resize(a.c.len().max(n + b.c.len()), ZERO);
        let mut c = vec![];
        for i in 0..n {
            worked(10 * b.c.len());
            let t = r[i].div(b.c[0]);
            for (j, y) in b.c.iter().enumerate().skip(1).filter(|y| t != ZERO && *y.1 != ZERO) {
                r[i + j] = r[i + j].sub(t.mul(*y));
            }
            c.push(t);
        }
        let rest = Near::series(0, r.split_off(n), 0).range(self.eps);
        c.push(rest.div(v));
        let lo = a.lo - b.lo;
        let end = later(a.end, -b.lo).min(later(b.end, lo - b.lo)).min(if rest == ZERO { i32::MAX } else { lo + n as i32 });
        let u = match (&a.u, &b.u) {
            (x, None) => x.clone(),
            (None, Some(y)) => Some(Box::new(y.neg())),
            (Some(x), Some(y)) => {
                let d = self.add(x, &y.neg())?;
                self.growing(d)?.map(|g| Box::new(g.0))
            }
        };
        let q = a.q.as_ref().zip(b.q.as_ref()).and_then(|(a, b)| a.div(b));
        let lim = match (self.limit(a), self.limit(&b)) {
            (Lim::At(x), Lim::At(y)) if !y.has(0.0) => Lim::At(x.div(y)),
            (Lim::At(_), Lim::Pole(_)) => Lim::At(ZERO),
            (Lim::Pole(s), Lim::At(y)) if v.sign() != 0 && (y == ZERO || !y.has(0.0)) => Lim::Pole(s * v.sign()),
            _ => Lim::Unknown,
        };
        let least = if a.least > 0.0 && b.u.is_none() { a.least / b.values(self.eps).mag() * (1.0 - 1e-12) } else { 0.0 };
        Ok(self.known(Near { u, q, lim, least, ..Near::series(lo, c, end) }.tidy(self.eps)))
    }
    /// `g₀ + g₁ w + … + gₙ wⁿ`, where `w` vanishes at the point and all but the last factor are fixed numbers. The usual
    /// case of the sums in [`Walk::smooth`], and the reason why it is written without the other parts of a series: speed.
    fn powers(&self, g: &[I], last: I, w: &Near) -> Option<Near> {
        if w.u.is_some() || w.lo < 1 || w.lo > 4096 || g.iter().chain(&w.c).chain([&last]).any(|c| !c.is_finite()) {
            return None;
        }
        let (mut r, mut end) = (vec![last], 0);
        for g in g.iter().rev() {
            worked(100 + 10 * r.len() * w.c.len());
            let zeros = r.iter().take_while(|c| **c == ZERO).count();
            if zeros == r.len() {
                (r, end) = (vec![*g], i32::MAX);
                continue;
            }
            let mut p = vec![ZERO; w.lo as usize + r.len() + w.c.len() - 1];
            for (i, x) in r.iter().enumerate().skip(zeros).filter(|x| *x.1 != ZERO) {
                for (y, p) in w.c.iter().zip(&mut p[i + w.lo as usize..]).filter(|y| *y.0 != ZERO) {
                    *p = p.add(x.mul(*y));
                }
            }
            p[0] = *g;
            end = later(end, w.lo).min(later(w.end, zeros as i32));
            // From the first one on that is no fixed number, one interval says as much as many.
            let first = p.iter().take_while(|c| **c == ZERO).count();
            let most = (first + TERMS).min((end as usize).saturating_add(1)).max(first + 1);
            if p.len() > most {
                let rest = Near::series(0, p.split_off(most - 1), 0).range(self.eps);
                p.push(rest);
                end = end.min(most as i32 - 1);
            }
            r = p;
        }
        Some(Near::series(0, r, end).tidy(self.eps))
    }
    /// A function of the values `u`, which stay where the function is smooth: its Taylor series
    /// with the rest from all values
    fn smooth(&mut self, op: Option<&Op>, f: &dyn Fn(I, usize) -> Jet, u: &Near) -> Res {
        let ok = |j: &Jet, n: usize| j.def && j.cont && usize::from(j.smooth) >= n;
        let (u0, w) = (u.at(0), u.rest(self.eps));
        if !u.is_zero() && u.lo == 0 && !u.fixed() || !w.is_zero() && w.lo <= 0 {
            // They stay between two numbers, but the coefficients show no limit.
            let v = f(u.values(self.eps), 1);
            if !ok(&v, 1) {
                return Err(Fail::Closer);
            }
            let lim = match self.limit(u) {
                Lim::At(x) => Lim::At(f(x, 1).c[0]),
                _ => Lim::Unknown,
            };
            return Ok(Near::wild(v.c[0], lim));
        }
        // The same with fractions
        let q = op.zip(u.q.as_ref()).and_then(|(op, q)| {
            let c = q.at(0);
            if c.known() { w.q.as_ref()?.then(&series(op, c)) } else { None }
        });
        if w.is_zero() {
            let v = f(u0, 1);
            return if v.is_none() { Err(Fail::Undefined) } else if v.def { Ok(Near { q, ..Near::num(v.c[0]) }) } else { Err(Fail::Unknown) };
        }
        let n = (TERMS as i32).div_euclid(w.lo).clamp(1, MAX as i32 - 2) as usize;
        worked(300 + 80 * n * n);
        let here = f(u0, n);
        let all = f(u0.or(u0.add(w.values(self.eps))), n + 1);
        if here.is_none() {
            return Err(if all.is_none() { Fail::Undefined } else { Fail::Closer });
        }
        if !ok(&here, n) {
            return Err(Fail::Unknown);
        }
        if !ok(&all, n) {
            return Err(Fail::Closer);
        }
        if let Some(r) = self.powers(&here.c[..n], all.c[n], &w) {
            return Ok(Near { q, ..r });
        }
        let w = Near { q: None, ..w };
        let mut r = Near::any(0, all.c[n]);
        for k in (0..n).rev() {
            r = self.mul(&r, &w)?;
            r = self.add(&r, &Near::num(here.c[k]))?;
        }
        Ok(Near { q, ..r })
    }
    /// `v^e` with a fixed exponent
    fn root(&mut self, op: &Op, v: &Near) -> Res {
        let (e, eq) = match op {
            Op::Root(n) => (ONE.div(I::at(f64::from(*n))), Q::frac(1, i128::from(*n))),
            Op::Real(e, q) => (*e, *q),
            _ => return Err(Fail::Unknown),
        };
        let odd = matches!(op, Op::Root(n) if n % 2 == 1);
        if e == ZERO {
            // Always 1 for numbers above 0
            return if self.sign(v)? > 0 { Ok(Near { q: Exact::num(Q::ONE), ..Near::num(ONE) }) } else { Err(Fail::Undefined) };
        }
        if let Lim::Pole(s) = v.lim {
            // Below 0 in the end, but perhaps not yet here: √(9 − x²)
            if v.least <= 0.0 && !odd {
                return Err(Fail::Closer);
            }
            return match s {
                1 if e.lo > 0.0 => {
                    let least = unary(op, &Jet::<2>::num(I::at(v.least), 1)).c[0].lo;
                    Ok(Near { least: if least > 0.0 { least } else { 0.0 }, ..Near::wild(ALL, v.lim) })
                }
                1 => Ok(Near::wild(I::new(0.0, f64::INFINITY), Lim::At(ZERO))),
                _ if odd => Ok(self.root(op, &v.neg())?.neg()),
                _ => Err(Fail::Undefined),
            };
        }
        let v = match self.lead(v.clone()) {
            Err(Fail::Closer) if v.u.is_none() && !v.fixed() && e.lo > 0.0 && self.limit(v) == Lim::At(ZERO) => {
                // x ln x: only that it goes to 0
                let all = v.values(self.eps);
                if all.lo < 0.0 && !odd {
                    return Err(Fail::Closer);
                }
                return Ok(Near::wild(unary(op, &Jet::<2>::num(all, 1)).c[0], Lim::At(ZERO)));
            }
            v => v?,
        };
        if v.is_zero() {
            return if e.lo > 0.0 { Ok(v) } else { Err(Fail::Undefined) };
        }
        if v.range(self.eps).sign() < 0 {
            return if odd { Ok(self.root(op, &v.neg())?.neg()) } else { Err(Fail::Undefined) };
        }
        let k = v.lo;
        if f64::from(k).abs() * e.mag() > f64::from(WIDE) {
            return Err(Fail::Unknown);
        }
        // s^k to that power needs a finer s, or can only be bounded.
        let whole = |q: i32| {
            let t = if eq.known() { eq.mul(Q::int(i128::from(k * q))).interval() } else { e.scale(f64::from(k * q)) };
            let r = t.mid().round();
            (t.has(r) && t.width() < 1e-9).then_some(r as i32)
        };
        if !eq.known() && e.lo < e.hi && k != 0 && (1..=12).any(|q| whole(q).is_some()) {
            // As close to a whole number as rounding errors are
            self.sure = false;
        }
        let Some(t) = whole(1) else {
            if let Some(q) = (2..=12).find(|&q| whole(q).is_some()) {
                return Err(Fail::Finer(q));
            }
            let t = e.scale(f64::from(k));
            let low = t.lo.floor();
            let r = self.root(op, &v.shift(-k, k.max(1), self.eps))?;
            let rest = I::new(0.0, self.eps.powf(t.lo - low) * (1.0 + 1e-12));
            let lim = if t.lo > 0.0 { Lim::At(ZERO) } else { Lim::Pole(1) };
            let r = self.mul(&r, &Near::any(low as i32, rest))?;
            return Ok(Near { lim: if r.u.is_some() { Lim::Unknown } else { lim }, ..r });
        };
        let u = match &v.u {
            Some(u) => Some(Box::new(self.mul(u, &Near { q: Exact::num(eq), ..Near::num(e) })?)),
            None => None,
        }.filter(|u| !u.is_zero());
        let flat = Near { u: None, ..v.shift(-k, if k % self.m == 0 { self.m } else { i32::MAX }, self.eps) };
        let r = self.smooth(Some(op), &|x, n| unary(op, &Jet::x(x, n)), &flat)?;
        Ok(Near { u, ..r.shift(t, if t % self.m == 0 { self.m } else { i32::MAX }, self.eps) })
    }
    fn exp(&mut self, v: &Near) -> Res {
        if v.u.is_some() {
            let Lim::Pole(s) = self.limit(v) else {
                let v = self.flatten(v)?;
                return self.exp(&v);
            };
            return Ok(if s > 0 { Near::wild(ALL, Lim::Pole(1)) } else { Near::wild(I::new(0.0, 1.0), Lim::At(ZERO)) });
        }
        let own = |x: I, n: usize| unary(&Op::Exp, &Jet::x(x, n));
        if !v.is_zero() && (v.lo < 0 && v.end < 0 || matches!(v.lim, Lim::Pole(_)) || !v.values(self.eps).is_finite() && v.lo == 0) {
            // Only the limit is known, and that everything is above 0.
            let all = I::new(0.0, f64::INFINITY);
            return match self.limit(v) {
                // 6^(x − 5) can still be below 1 here, if nothing is known about how large x − 5 is.
                Lim::Pole(1) => Ok(Near { least: if v.least > 0.0 { I::at(v.least).exp().lo } else { 0.0 }, ..Near::wild(all, Lim::Pole(1)) }),
                Lim::Pole(_) => Ok(Near::wild(all, Lim::At(ZERO))),
                Lim::At(x) => Ok(Near::wild(all, Lim::At(x.exp()))),
                _ => Err(Fail::Unknown),
            };
        }
        if v.is_zero() || v.lo >= 0 {
            return self.smooth(Some(&Op::Exp), &own, v);
        }
        // e^(growing part) times e^(the rest)
        let cut = (-v.lo) as usize;
        let mut head = v.clone();
        let tail = head.c.split_off(cut.min(head.c.len()));
        let part = |q: &Exact, up: bool| {
            let c = (q.lo..q.lo.saturating_add(q.c.len() as i32)).filter(|k| (*k >= 0) == up).map(|k| q.at(k)).collect();
            let end = if up { q.end } else if q.end >= 0 { i32::MAX } else { q.end };
            Exact { lo: if up { q.lo.max(0) } else { q.lo }, c, end }.tidy()
        };
        let tail = Near { q: v.q.as_ref().and_then(|q| part(q, true)), ..Near::series(0, tail, v.end) }.tidy(self.eps);
        let head = Near { end: i32::MAX, q: v.q.as_ref().and_then(|q| part(q, false)), lim: Lim::Unknown, ..head };
        let r = self.smooth(Some(&Op::Exp), &own, &tail)?;
        Ok(match self.growing(head)? {
            None => r,
            Some((u, _)) => Near { u: Some(Box::new(u)), lim: Lim::Unknown, ..r },
        })
    }
    fn ln(&mut self, v: &Near, op: &Op) -> Res {
        let ten = Near::num(I::at(10.0).ln());
        if let Lim::Pole(s) = v.lim {
            if v.least <= 0.0 {
                return Err(Fail::Closer);
            }
            return if s > 0 { Ok(Near::wild(ALL, Lim::Pole(1))) } else { Err(Fail::Undefined) };
        }
        let v = self.lead(v.clone())?;
        if v.is_zero() || v.range(self.eps).sign() < 0 {
            return Err(Fail::Undefined);
        }
        let k = v.lo;
        let flat = Near { u: None, ..v.shift(-k, if k % self.m == 0 { self.m } else { i32::MAX }, self.eps) };
        let mut r = self.smooth(Some(op), &|x, n| unary(op, &Jet::x(x, n)), &flat)?;
        if k != 0 {
            self.slow = true;
            if self.m < 2 {
                return Err(Fail::Finer(2));
            }
            if self.eps > 0.3 {
                return Err(Fail::Closer);
            }
            // k ln s, where s ln s lies between ε ln ε and 0
            let l = I::at(self.eps).ln();
            let mut a = Near::any(-1, I::new(I::at(self.eps).mul(l).lo, 0.0).scale(f64::from(k)));
            (a.lim, a.least) = (Lim::Pole(-k.signum()), l.scale(f64::from(k)).mig());
            if *op == Op::Log10 {
                a = self.div(&a, &ten)?;
            }
            r = self.add(&a, &r)?;
        }
        match v.u {
            None => Ok(r),
            Some(u) => {
                let u = if *op == Op::Log10 { self.div(&u, &ten)? } else { *u };
                self.add(&u, &r)
            }
        }
    }
    /// Functions with steps. `way` is the sign of `v`, if its series does not show that.
    fn step(&mut self, op: &Op, v: &Near, way: i32, part: &[Op]) -> Res {
        if *op == Op::Sign {
            let s = if way != 0 { way } else { self.sign(v)? };
            return Ok(Near { q: Exact::num(Q::int(s.into())), ..Near::num(I::at(f64::from(s))) });
        }
        let f = |x: I| unary(op, &Jet::<2>::x(x, 1)).c[0];
        let one = |r: I| if r.lo == r.hi { Ok(Near { q: Exact::num(Q::exact(r.lo)), ..Near::num(r) }) } else { Err(Fail::Closer) };
        if way != 0 {
            let (all, least) = (v.values(self.eps), f64::from_bits(1));
            return one(f(if way > 0 { I::new(least, all.hi.max(least)) } else { I::new(all.lo.min(-least), -least) }));
        }
        if v.far() {
            self.rough = true;
            return self.add(v, &Near::any(0, I::new(-1.0, 1.0)));
        }
        if !v.is_zero() && v.lo == 0 && !v.fixed() {
            let r = f(v.values(self.eps));
            self.rough |= r.lo < r.hi;
            return Ok(Near::any(0, r));
        }
        let w = self.lead(v.rest(self.eps))?;
        let mut v0 = v.at(0);
        // At a step, as far as the numbers tell?
        let half = if *op == Op::Round { 0.5 } else { 0.0 };
        let near = (v0.mid() - half).round() + half;
        if v0.has(near) && v0.lo < v0.hi && v0.width() < 1e-6 {
            self.sure &= self.pinned([part, &[Op::at(near), Op::Sub]].concat());
            v0 = I::at(near);
        }
        let all = if w.is_zero() {
            v0
        } else {
            // Right beside the limit, but not on it
            let r = v0.add(w.values(self.eps));
            if v0.lo < v0.hi { r } else if w.range(self.eps).sign() > 0 { I::new(v0.hi.next_up(), r.hi) } else { I::new(r.lo, v0.lo.next_down()) }
        };
        one(f(all))
    }

    fn unary(&mut self, op: &Op, v: &Near, part: &[Op]) -> Res {
        match op {
            Op::Neg => return Ok(v.neg()),
            Op::Pow(n) => {
                let (mut n, mut r, mut p) = (*n, Near { q: Exact::num(Q::ONE), ..Near::num(ONE) }, v.clone());
                loop {
                    if n & 1 == 1 {
                        r = self.mul(&r, &p)?;
                    }
                    n >>= 1;
                    if n == 0 {
                        return Ok(r);
                    }
                    p = self.mul(&p, &p.clone())?;
                    // Squares are not negative.
                    p.c.first_mut().filter(|c| c.lo < 0.0).into_iter().for_each(|c| *c = c.and(I::new(0.0, f64::INFINITY)));
                }
            }
            Op::Root(_) | Op::Real(..) => return self.root(op, v),
            Op::Exp => return self.exp(v),
            Op::Ln | Op::Log10 => return self.ln(v, op),
            Op::Abs => {
                return match (self.sign(v), self.limit(v)) {
                    (Ok(s), _) => Ok(if s < 0 { v.neg() } else { v.clone() }),
                    // x ln x: not in which order, but that it goes to 0
                    (Err(_), Lim::At(x)) if v.u.is_none() => {
                        let abs = |v: I| I::new(v.mig(), v.mag());
                        Ok(Near::wild(abs(v.values(self.eps)), Lim::At(abs(x))))
                    },
                    (Err(e), _) => Err(e),
                };
            }
            _ => {}
        }
        // e^(−∞) is a number like others, but e^(+∞) is not.
        let small = v.u.is_some() && self.limit(v) == Lim::At(ZERO);
        // It is never 0, and x ln x is below 0 right beside 0.
        let way = if small && matches!(op, Op::Floor | Op::Ceil | Op::Round | Op::Sign) { self.sign(v)? } else { 0 };
        let whole = v;
        let v = &if small { self.flatten(v)? } else { v.clone() };
        if small && matches!(op, Op::Sin | Op::Asin | Op::Atan | Op::Sinh | Op::Tanh) && v.values(self.eps).mag() <= 0.1 {
            // sin v = v (1 + r) with |r| ≤ v²
            let r = self.mul(v, v)?;
            let r = Near { c: r.c.iter().map(|c| c.or(c.neg())).collect(), ..r };
            let r = self.add(&Near { q: Exact::num(Q::ONE), ..Near::num(ONE) }, &r)?;
            return self.mul(whole, &r);
        }
        let far = v.far();
        let own = |x: I, n: usize| unary(op, &Jet::x(x, n));
        let one = Near { q: Exact::num(Q::ONE), ..Near::num(ONE) };
        let num = |v: f64| Near { q: Exact::num(Q::exact(v)), ..Near::num(I::at(v)) };
        match op {
            Op::Sin | Op::Cos if far => Ok(Near::any(0, I::new(-1.0, 1.0))),
            Op::Tan => {
                let (s, c) = (self.unary(&Op::Sin, whole, part)?, self.unary(&Op::Cos, whole, part)?);
                let c = self.settle(c, || [part, &[Op::Cos]].concat());
                let s = self.settle(s, || [part, &[Op::Sin]].concat());
                self.div(&s, &c)
            }
            Op::Atan if far => {
                // ±π/2 − atan(1/v)
                let s = self.sign(v)?;
                let inv = self.div(&one, v)?;
                if inv.far() {
                    return Err(Fail::Closer);
                }
                let a = self.unary(op, &inv, part)?;
                self.add(&Near::num(PI_I.scale(0.5 * f64::from(s))), &a.neg())
            }
            Op::Sinh | Op::Cosh if far => {
                let (a, b) = (self.exp(v)?, self.exp(&v.neg())?);
                let r = self.add(&a, &if *op == Op::Cosh { b } else { b.neg() })?;
                self.mul(&r, &num(0.5))
            }
            Op::Tanh if far => {
                // ±(1 − 2 / (e^2|v| + 1))
                let s = self.sign(v)?;
                let e = self.exp(&if s < 0 { v.neg() } else { v.clone() })?;
                let e = self.mul(&e, &e.clone())?;
                let e = self.add(&e, &one)?;
                let q = self.div(&num(-2.0), &e)?;
                let r = self.add(&one, &q)?;
                Ok(if s < 0 { r.neg() } else { r })
            }
            Op::Asin | Op::Acos => {
                let end = if v.at(0).has(1.0) { 1.0 } else if v.at(0).has(-1.0) { -1.0 } else { 0.0 };
                if end == 0.0 {
                    if far {
                        return Err(if v.values(self.eps).mig() > 1.0 { Fail::Undefined } else { Fail::Closer });
                    }
                    return self.smooth(Some(op), &own, v);
                }
                // asin v = π/2 − 2 asin √((1 − v) / 2)
                let up = if end < 0.0 { v.neg() } else { v.clone() };
                let d = self.add(&one, &up.neg())?;
                let sign: &[Op] = if end < 0.0 { &[Op::Neg] } else { &[] };
                let d = self.settle(d, || [&[Op::at(1.0)], part, sign, &[Op::Sub]].concat());
                let d = self.mul(&d, &num(0.5))?;
                let r = self.root(&Op::Root(2), &d)?;
                let r = self.smooth(Some(&Op::Asin), &|x, n| unary(&Op::Asin, &Jet::x(x, n)), &r)?;
                let twice = self.mul(&r, &num(2.0))?;
                let half = Near::num(PI_I.scale(0.5));
                match (op, end > 0.0) {
                    (Op::Asin, true) => self.add(&half, &twice.neg()),
                    (Op::Asin, false) => self.add(&twice, &half.neg()),
                    (_, true) => Ok(twice),
                    _ => self.add(&Near::num(PI_I), &twice.neg()),
                }
            }
            Op::Floor | Op::Ceil | Op::Round | Op::Sign => self.step(op, v, way, part),
            _ if far => Err(Fail::Unknown),
            _ => self.smooth(Some(op), &own, v),
        }
    }

    fn run(&mut self, t: &Tape, x: &Near) -> Res {
        // A value that does not exist is no harm in a piece that is not used.
        let mut st: Vec<(Res, usize)> = vec![];
        let mut tr: Vec<(Result<bool, Fail>, usize)> = vec![];
        for (i, op) in t.ops.iter().enumerate() {
            worked(500);
            match op {
                Op::X => st.push((Ok(x.clone()), i)),
                Op::Con(v, q) => st.push((if v.is_empty() { Err(Fail::Undefined) } else { Ok(Near { q: Exact::num(*q), ..Near::num(*v) }) }, i)),
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Power | Op::Min | Op::Max | Op::Less | Op::LessEq | Op::Equal => {
                    let (Some((b, _)), Some((a, s))) = (st.pop(), st.pop()) else { return Err(Fail::Unknown) };
                    let (a, b) = match (a, b) {
                        (Ok(a), Ok(b)) => (a, b),
                        (Err(e), _) | (_, Err(e)) => {
                            if matches!(op, Op::Less | Op::LessEq | Op::Equal) { tr.push((Err(e), s)) } else { st.push((Err(e), s)) }
                            continue;
                        }
                    };
                    let r = match op {
                        Op::Add => self.add(&a, &b),
                        Op::Sub => self.add(&a, &b.neg()),
                        Op::Mul => self.mul(&a, &b),
                        Op::Div => self.div(&a, &b),
                        Op::Power => self.power(&a, &b),
                        _ => {
                            let d = self.add(&a, &b.neg()).and_then(|d| {
                                let d = self.settle(d, || [&t.ops[s..i], &[Op::Sub]].concat());
                                self.sign(&d)
                            });
                            match op {
                                Op::Min => d.map(|d| if d < 0 { a } else { b }),
                                Op::Max => d.map(|d| if d > 0 { a } else { b }),
                                _ => {
                                    let ok = |d: i32| match op { Op::Less => d < 0, Op::LessEq => d <= 0, _ => d == 0 };
                                    tr.push((d.map(ok), s));
                                    continue;
                                }
                            }
                        }
                    };
                    st.push((r, s));
                }
                Op::And | Op::Or => {
                    let (Some((b, _)), Some((a, s))) = (tr.pop(), tr.pop()) else { return Err(Fail::Unknown) };
                    let strong = *op == Op::Or;
                    tr.push((match (a, b) {
                        (Ok(x), _) | (_, Ok(x)) if x == strong => Ok(strong),
                        (Ok(_), Ok(_)) => Ok(!strong),
                        (Err(e), _) | (_, Err(e)) => Err(e),
                    }, s));
                }
                Op::Not => {
                    if let Some((Ok(a), _)) = tr.last_mut() {
                        *a = !*a;
                    }
                }
                Op::If(k, rest) => {
                    let k = usize::from(*k);
                    let (Some(s0), Some(t0)) = (st.len().checked_sub(k + usize::from(*rest)), tr.len().checked_sub(k)) else { return Err(Fail::Unknown) };
                    let from = tr[t0].1;
                    let mut pick = Err(Fail::Undefined);
                    let mut values = st.split_off(s0).into_iter().map(|v| v.0);
                    let mut open = true;
                    for (c, _) in tr.split_off(t0) {
                        let v = values.next().unwrap_or(Err(Fail::Unknown));
                        match c {
                            Ok(false) => continue,
                            Ok(true) => pick = v,
                            Err(e) => pick = Err(e),
                        }
                        open = false;
                        break;
                    }
                    if open && *rest && let Some(v) = values.next() {
                        pick = v;
                    }
                    st.push((pick, from));
                }
                Op::Call(f, d) => {
                    let Some((a, s)) = st.pop() else { return Err(Fail::Unknown) };
                    st.push((a.and_then(|a| self.call(f, *d, &a, &t.ops[s..i])), s));
                }
                _ => {
                    let Some((a, s)) = st.pop() else { return Err(Fail::Unknown) };
                    st.push((a.and_then(|a| self.unary(op, &a, &t.ops[s..i])), s));
                }
            }
            if let Some((r, s)) = st.last_mut() {
                match r {
                    Ok(v) => {
                        let old = std::mem::replace(v, Near::num(ZERO));
                        *v = self.settle(old, || t.ops[*s..=i].to_vec());
                    }
                    // Another try can help, unless this was the last one.
                    Err(Fail::Closer | Fail::Finer(_)) if !self.last => return st.pop().map_or(Err(Fail::Unknown), |s| s.0),
                    _ => {}
                }
            }
            if !self.last && matches!(tr.last(), Some((Err(Fail::Closer | Fail::Finer(_)), _))) {
                return Err(tr.pop().and_then(|t| t.0.err()).unwrap_or(Fail::Unknown));
            }
        }
        st.pop().map_or(Err(Fail::Unknown), |s| s.0)
    }
    /// Another function, or its derivative, at `a`
    fn call(&mut self, f: &Tape, d: u8, a: &Near, part: &[Op]) -> Res {
        let d = usize::from(d);
        if d > 0 && !a.far() && (a.is_zero() || a.fixed()) && a.rest(self.eps).is_zero() {
            // At a point, where the derivative exists or not
            let v = f.jet(a.at(0), d + 1).shifted(d);
            if v.is_none() {
                return Err(Fail::Undefined);
            }
            if !v.def {
                let (r, sure) = seam(f, d, Point { i: a.at(0), q: a.q.as_ref().map_or(Q::NONE, |q| q.at(0)) });
                self.sure &= sure;
                return r;
            }
            return self.smooth(None, &|x, n| f.jet(x, (n + d).min(MAX)).shifted(d).cut(n), a);
        }
        let old = self.inner.take();
        self.inner = Some(match &old {
            None => part.to_vec(),
            Some(u) => put(part, u),
        });
        // Beside it, the derivative is a formula. The function has to have values, too.
        let mut r = self.run(f, a);
        if d > 0 && !matches!(r, Err(Fail::Undefined | Fail::Closer | Fail::Finer(_))) {
            if r.as_ref().is_ok_and(|r| r.u.is_none() && r.end == i32::MAX && (r.is_zero() || r.lo == 0 && r.c.len() == 1)) {
                // A fixed number
                self.inner = old;
                return Ok(Near { q: Exact::num(Q::ZERO), ..Near::num(ZERO) });
            }
            let mut g = f.derived();
            for _ in 1..d {
                g = g.and_then(|g| g.derived());
            }
            r = g.map_or(Err(Fail::Unknown), |g| self.run(&g, a));
            if matches!(r, Err(Fail::Undefined)) {
                // The formula is 0/0, like for √u where u is 0 all along. The derivative itself exists.
                r = Err(Fail::Unknown);
            }
        }
        self.inner = old;
        r
    }
    fn power(&mut self, a: &Near, b: &Near) -> Res {
        // A fixed exponent
        if b.is_zero() || b.u.is_none() && b.lo == 0 && b.c.len() == 1 && b.fixed() {
            return self.root(&Op::Real(b.at(0), b.q.as_ref().map_or(Q::NONE, |q| q.at(0))), a);
        }
        let a = self.lead(a.clone())?;
        if a.is_zero() {
            // 0 to the power of a positive number
            return if self.sign(b)? > 0 { Ok(a) } else { Err(Fail::Undefined) };
        }
        let l = self.ln(&a, &Op::Ln)?;
        let u = self.mul(b, &l)?;
        self.exp(&u)
    }
}

/// The derivative at a place where the pieces of a function meet, like for x |x| at 0: the limit of
/// (f(x) − f(p)) / (x − p), if it is the same from both sides. And is that proven?
fn seam(f: &Tape, d: usize, p: Point) -> (Res, bool) {
    let here = look(f, Place::On(p));
    let (Lim::At(mut y), mut q, mut sure) = (here.lim, here.q, here.sure) else {
        return (Err(if here.lim == Lim::Undefined { Fail::Undefined } else { Fail::Unknown }), here.sure);
    };
    let f = Arc::new(f.clone());
    for k in 0..d {
        // A jump, also one from ln 7 to 7 ln 7, where the numbers of the machine leave the quotient open
        let g = Tape::new(vec![Op::X, Op::Call(f.clone(), k as u8)]);
        let jumps = |s: &Side| s.sure && match s.lim { Lim::At(v) => v.and(y).is_empty(), Lim::Pole(_) => true, _ => false };
        if [-1, 1].iter().any(|dir| jumps(&look(&g, Place::Beside(p, *dir)))) {
            return (Err(Fail::Undefined), sure);
        }
        let t = Tape::new(vec![Op::X, Op::Call(f.clone(), k as u8), Op::Con(y, q), Op::Sub, Op::X, Op::Con(p.i, p.q), Op::Sub, Op::Div]);
        let [l, r] = [-1, 1].map(|dir| look(&t, Place::Beside(p, dir)));
        if [l, r].iter().any(|s| s.lim == Lim::Undefined && s.sure) {
            // The end of the domain
            return (Err(Fail::Undefined), here.sure);
        }
        sure &= l.sure && r.sure;
        let (a, b) = match (l.lim, r.lim) {
            (Lim::At(a), Lim::At(b)) => (a, b),
            (Lim::Unknown, _) | (_, Lim::Unknown) => return (Err(Fail::Unknown), false),
            _ => return (Err(Fail::Undefined), sure),
        };
        // Two numbers that are surely the same: fractions, or the same number of the machine without any rounding
        let known = l.q.known() && r.q.known() || a == b && a.lo == a.hi;
        if a.and(b).is_empty() || known && l.q.known() && r.q.known() && l.q != r.q {
            return (Err(Fail::Undefined), sure);
        }
        sure &= known;
        (y, q) = (a.and(b), if known { l.q } else { Q::NONE });
    }
    (Ok(Near { q: Exact::num(q), ..Near::num(y) }), sure)
}

/// `part` with `u` in the place of x
fn put(part: &[Op], u: &[Op]) -> Vec<Op> {
    part.iter().flat_map(|o| if *o == Op::X { u } else { std::slice::from_ref(o) }).cloned().collect()
}
/// All values of `s^k` for `s` up to `eps`
fn power(eps: f64, k: i32) -> I {
    let s = I::new(0.0, eps);
    if k >= 0 { s.powi(k as u32) } else { ONE.div(s.powi(k.unsigned_abs())) }
}

/// Looks at a formula from a place.
pub fn look(t: &Tape, at: Place) -> Side {
    let size = if let Place::On(p) | Place::Beside(p, _) = at { 0.125 * (1.0 + p.i.mag()) } else { 0.5 };
    look_in(t, at, size, f64::INFINITY)
}

/// The same, but not further away than `size` (or, far out, not closer than 1 / `size`). If there
/// is a limit, all values up to the distance `reach` differ by `tol` at most, if that is possible.
pub fn look_in(t: &Tape, at: Place, size: f64, tol: f64) -> Side {
    let (mut tries, mut slow) = (0, false);
    let r = closer(t, at, size, tol, false, &mut tries, &mut slow);
    let r = if slow && !(r.sure && (r.sign != 0 || r.flat || r.lim == Lim::Undefined)) {
        slower(t, at, size, tol, &r, &mut tries).unwrap_or(r)
    } else {
        r
    };
    Side { tries, ..r }
}

/// The same for formulas with a logarithm that grows beyond all bounds. No series in powers of x shows whether
/// (1 − ln x) / x² is above or below 0. With x = e^(1/s), ln x is 1/s, and the powers of x are factors in front.
fn slower(t: &Tape, at: Place, size: f64, tol: f64, r: &Side, tries: &mut usize) -> Option<Side> {
    let (moved, at) = match at {
        Place::Far(_) => (None, at),
        Place::Beside(p, dir) if p.q.known() => {
            let to = Place::Beside(Point::frac(Q::ZERO), dir);
            (if p.q.is_zero() { None } else { Some(Tape::new(moved(&t.ops, p.q)?)) }, to)
        }
        _ => return None,
    };
    let s = closer(moved.as_ref().unwrap_or(t), at, size, tol, true, tries, &mut false);
    if !s.sure || s.lim == Lim::Unknown {
        return None;
    }
    if !r.sure || r.lim == Lim::Unknown {
        return Some(s);
    }
    // Both are right: what they say together, up to the distance that is good for both
    let reach = if matches!(at, Place::Far(_)) { r.reach.max(s.reach) } else { r.reach.min(s.reach) };
    Some(Side { sign: s.sign, rise: if r.rise == 0 { s.rise } else { r.rise }, reach, ..*r })
}
/// A formula seen from another place: `p + x` stands for x. ln(x − 2) at 2 becomes ln x at 0.
fn moved(ops: &[Op], p: Q) -> Option<Vec<Op>> {
    if !ops.contains(&Op::X) {
        return Some(ops.to_vec());
    }
    let t = Tape::new(ops.to_vec());
    if let Some(c) = crate::calculus::polynomial(&t) {
        // c(p + x), step by step from the highest power
        let mut r: Vec<Q> = vec![];
        for q in c.iter().rev() {
            let low = r.iter().map(|q| q.mul(p)).chain([Q::ZERO]);
            r = low.zip([Q::ZERO].into_iter().chain(r.iter().copied())).map(|(a, b)| a.add(b)).collect();
            r[0] = r[0].add(*q);
        }
        while r.last().is_some_and(|q| q.is_zero()) {
            r.pop();
        }
        if r.iter().all(|q| q.known()) {
            return Some(if r.is_empty() { vec![Op::Con(ZERO, Q::ZERO)] } else { crate::calculus::horner(&r).ops.clone() });
        }
    }
    let (last, rest) = ops.split_last()?;
    match last {
        Op::X => Some(vec![Op::X, Op::Con(p.interval(), p), Op::Add]),
        Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Power | Op::Min | Op::Max => {
            let (a, b) = rest.split_at(t.operand()?);
            Some([moved(a, p)?, moved(b, p)?, vec![last.clone()]].concat())
        }
        Op::Call(f, d) if rest == [Op::X] => Some(vec![Op::X, Op::Call(Arc::new(Tape::new(moved(&f.ops, p)?)), *d)]),
        Op::If(..) | Op::Less | Op::LessEq | Op::Equal | Op::And | Op::Or | Op::Not => None,
        _ => Some([moved(rest, p)?, vec![last.clone()]].concat()),
    }
}

fn closer(t: &Tape, at: Place, size: f64, tol: f64, log: bool, tries: &mut usize, slow: &mut bool) -> Side {
    let nothing = Side { lim: Lim::Unknown, sure: false, rise: 0, flat: false, sign: 0, reach: 0.0, whole: false, all: ALL, slant: None, q: Q::NONE, tries: 0 };
    let guess = || guess(t, at).unwrap_or(nothing);
    let mut m = 1;
    let far = matches!(at, Place::Far(_));
    let mut k = 0;
    let last = if log { 3 * LAST } else { LAST };
    let start = work();
    while k <= last && m <= FINEST && work() - start < LONGEST && !is_over() {
        *tries += 1;
        // Distance, or 1/x far out
        let d = size * 0.0625f64.powi(k);
        // The largest 1 / |ln d|, if that is what s stands for
        let near = if log { -1.0 / d.min(0.5).ln() } else { d };
        let eps = near.powf(1.0 / f64::from(m));
        let (x, p) = match at {
            Place::Far(dir) | Place::Beside(_, dir) if log => {
                let u = f64::from(if far { 1 } else { -1 });
                let q = Exact { lo: -1, c: vec![Q::int(u as i128)], end: i32::MAX };
                let u = Near { q: Some(q), ..Near::series(-m, vec![I::at(u)], i32::MAX) };
                (Near { u: Some(Box::new(u)), q: Exact::num(Q::int(dir.into())), ..Near::num(I::at(f64::from(dir))) }, None)
            }
            Place::On(p) => (Near { q: Exact::num(p.q), ..Near::num(p.i) }, Some(p)),
            Place::Beside(p, dir) => {
                let mut c = vec![ZERO; m as usize + 1];
                (c[0], c[m as usize]) = (p.i, I::at(f64::from(dir)));
                let q = Exact { lo: 0, c: vec![p.q, Q::int(dir.into())], end: i32::MAX };
                (Near { q: q.tidy().filter(|_| p.q.known()), ..Near::series(0, c, i32::MAX) }.tidy(eps), Some(p))
            }
            Place::Far(dir) => {
                let q = Exact { lo: -1, c: vec![Q::int(dir.into())], end: i32::MAX };
                (Near { q: Some(q), ..Near::series(-m, vec![I::at(f64::from(dir))], i32::MAX) }, None)
            }
        };
        let mut w = Walk { eps, m, p, pin: None, inner: None, sure: true, rough: false, slow: false, last: k == last };
        let r = w.run(t, &x).and_then(|r| if r.lo < 0 && r.fixed() { w.lead(r) } else { Ok(r) });
        *slow |= w.slow;
        let sure = w.sure;
        // The bound that was used, rounded to the safe side
        let reach = match (log, far) {
            (false, true) => eps.powi(-m) * (1.0 + 1e-12),
            (false, false) => eps.powi(m) * (1.0 - 1e-12),
            (true, true) => (1.0 / eps.powi(m)).exp() * (1.0 + 1e-9),
            (true, false) => (-1.0 / eps.powi(m)).exp() * (1.0 - 1e-9),
        };
        let r = match r {
            Err(Fail::Closer) => {
                k += 1;
                continue;
            }
            Err(Fail::Finer(q)) => {
                m *= q.max(2);
                continue;
            }
            Err(Fail::Undefined) => return Side { lim: Lim::Undefined, sure, reach: if sure && !w.rough { reach } else { 0.0 }, ..nothing },
            Err(Fail::Unknown) => return guess(),
            Ok(r) => r,
        };
        let sign = if r.least > 0.0 && let Lim::Pole(s) = r.lim { s } else { r.range(eps).sign() };
        let all = if r.u.is_none() && !w.rough { r.values(eps) } else { ALL };
        let side = Side { sure, sign, reach, whole: !w.rough, all, ..nothing };
        if r.u.is_some() {
            let lim = w.limit(&r);
            if k == last && lim == Lim::At(ZERO) && r.range(eps).is_finite() {
                // e^(−x) sin x goes to 0, but its sign goes on changing.
                return Side { lim, slant: far.then_some((ZERO, ZERO)), ..side };
            }
            if lim == Lim::Unknown || r.c.first().is_some_and(|c| c.has(0.0)) {
                k += 1;
                continue;
            }
            let rise = if matches!(lim, Lim::At(_)) { sign } else { 0 };
            let slant = if let Lim::At(v) = lim { far.then_some((ZERO, v)) } else { None };
            return Side { lim, rise, slant, ..side };
        }
        let fine = |v: I| v.width() <= 1e-6 * (1.0 + v.mag());
        if r.lo < 0 && !r.is_zero() && r.fixed() {
            let slant = (|| {
                let Place::Far(dir) = at else { return None };
                if log {
                    return None;
                }
                let (a, b) = (r.at(-m).scale(f64::from(dir)), r.at(0));
                let gap = (1..m).any(|i| r.at(-i) != ZERO);
                (r.lo == -m && !gap && r.end > 0 && fine(a) && fine(b)).then_some((a, b))
            })();
            return Side { lim: Lim::Pole(r.c[0].sign()), slant, ..side };
        }
        if !r.is_zero() && !r.fixed() && r.lo <= 0 {
            // The coefficients show no number, but perhaps the limit is known in another way.
            let lim = w.limit(&r);
            return match lim {
                Lim::Unknown | Lim::Undefined => {
                    k += 1;
                    if k > last && w.slow && m <= 6 {
                        // √x ln x: with x = s⁴ in place of s², the logarithm loses against the root.
                        (k, m) = (0, m * 2);
                    }
                    continue;
                }
                Lim::At(v) if fine(v) => Side { lim, slant: far.then_some((ZERO, v)), ..side },
                Lim::At(_) => guess(),
                l => Side { lim: l, ..side },
            };
        }
        if all.width() > tol && k < last && !matches!(at, Place::On(_)) {
            k += 1;
            continue;
        }
        let v = r.at(0);
        if !fine(v) {
            return guess();
        }
        let d = r.rest(eps);
        let flat = d.is_zero();
        let rise = d.range(eps).sign();
        let q = r.q.as_ref().map_or(Q::NONE, |q| q.at(0));
        return Side { lim: Lim::At(v), rise, flat, slant: far.then_some((ZERO, v)), q, ..side };
    }
    guess()
}

/// The integral from a place to the right (1) or left (−1) of it, and how far that goes: `size`
/// at most, and shorter if the result would be less exact than `tol`. The function may grow beyond
/// all bounds there, like 1/√x. An error if there is no such integral, None if that is not known.
pub fn mass(t: &Tape, p: Point, dir: i32, size: f64, tol: f64) -> Option<Result<(I, f64), ()>> {
    let (mut k, mut m) = (0, 1);
    while k <= LAST && m <= FINEST {
        let eps = (size * 0.0625f64.powi(k)).powf(1.0 / f64::from(m));
        let mut c = vec![ZERO; m as usize + 1];
        (c[0], c[m as usize]) = (p.i, I::at(f64::from(dir)));
        let q = Exact { lo: 0, c: vec![p.q, Q::int(dir.into())], end: i32::MAX };
        let x = Near { q: q.tidy().filter(|_| p.q.known()), ..Near::series(0, c, i32::MAX) }.tidy(eps);
        let mut w = Walk { eps, m, p: Some(p), pin: None, inner: None, sure: true, rough: false, slow: false, last: k == LAST };
        let r = match w.run(t, &x).and_then(|r| if r.lo < 0 && r.fixed() { w.lead(r) } else { Ok(r) }) {
            Err(Fail::Closer) => {
                k += 1;
                continue;
            }
            Err(Fail::Finer(q)) => {
                m *= q.max(2);
                continue;
            }
            Err(Fail::Undefined) if w.sure => return Some(Err(())),
            Err(_) => return None,
            Ok(r) => r,
        };
        if !w.sure || w.rough || r.u.is_some() {
            return None;
        }
        // x = p ± sᵐ, so the integral of s^e over x is m / (e + m) · s^(e + m).
        if r.lo + m <= 0 && !r.is_zero() {
            return (r.fixed() && !r.c[0].has(0.0)).then_some(Err(()));
        }
        let d = eps.powi(m) * (1.0 - 1e-12);
        let mut s = ZERO;
        for (i, c) in r.c.iter().enumerate() {
            let e = r.lo + i as i32 + m;
            let part = if e % m == 0 { I::at(d).powi((e / m) as u32) } else { I::at(d).powf(I::at(f64::from(e)).div(I::at(f64::from(m)))) };
            s = s.add(c.mul(part).mul(I::at(f64::from(m)).div(I::at(f64::from(e)))));
        }
        if !s.is_finite() {
            return None;
        }
        if s.width() <= tol || k == LAST {
            return Some(Ok((s, d)));
        }
        k += 1;
    }
    None
}

/// What the values nearby suggest
fn guess(t: &Tape, at: Place) -> Option<Side> {
    let x: Vec<f64> = match at {
        Place::On(_) => return None,
        Place::Beside(p, dir) => (8..34).map(|k| (if dir > 0 { p.i.hi } else { p.i.lo }) + f64::from(dir) * 0.5f64.powi(k) * (1.0 + p.i.mag())).collect(),
        Place::Far(dir) => (8..68).map(|k| f64::from(dir) * 2f64.powf(0.5 * f64::from(k))).collect(),
    };
    let side = |lim| Side { lim, sure: false, rise: 0, flat: false, sign: 0, reach: 0.0, whole: false, all: ALL, slant: None, q: Q::NONE, tries: 0 };
    let y: Vec<f64> = x.iter().map(|&x| t.val(x)).collect();
    if y.iter().all(|y| y.is_nan()) {
        return Some(side(Lim::Undefined));
    }
    let y: Vec<f64> = y.into_iter().take_while(|y| y.is_finite()).collect();
    if y.len() < 8 {
        return None;
    }
    // Three steps that hardly change anything any more, and less than the ones before
    let step: Vec<f64> = y.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
    let most = |s: &[f64]| s.iter().copied().fold(0.0, f64::max);
    let noise = 8.0 * f64::EPSILON * most(&y.iter().map(|y| y.abs()).collect::<Vec<_>>());
    // sin(x) + cosh(25) has small steps as well, but they do not get smaller.
    let mut head = most(&step[..4]);
    if head <= noise && let Place::Far(dir) = at {
        // Perhaps they did before, as those of e^(−x²) + 1.
        let near = [1.0, 1.5, 2.0, 3.0, 5.0, 8.0].map(|x| (t.val(f64::from(dir) * x) - y[0]).abs());
        head = most(&near.iter().copied().filter(|d| d.is_finite()).collect::<Vec<_>>());
    }
    let settles = head > 8.0 * noise && most(&step[step.len() - 4..]) <= noise.max(1e-3 * head);
    if settles && let Some(i) = (3..step.len()).find(|&i| (i - 2..=i).all(|j| step[j] <= 1e-7 * (1.0 + y[i].abs()) && step[j] <= step[0])) {
        let v = y[i + 1];
        let w = I::at(v).widened(8.0 * step[i] + 1e-15 * v.abs());
        return Some(Side { slant: matches!(at, Place::Far(_)).then_some((ZERO, w)), ..side(Lim::At(w)) });
    }
    let grows = y.windows(2).skip(y.len() / 2).all(|w| w[1].abs() > w[0].abs() * 1.01 && w[1] * w[0] > 0.0);
    grows.then(|| side(Lim::Pole(if y[y.len() - 1] > 0.0 { 1 } else { -1 })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn n(v: f64) -> Op {
        Op::num(v)
    }
    fn tape(ops: &[&[Op]]) -> Tape {
        Tape::new(ops.concat())
    }
    const X: Op = Op::X;
    fn right(t: &Tape, p: f64) -> Side {
        look(t, Place::Beside(Point::at(p), 1))
    }
    fn left(t: &Tape, p: f64) -> Side {
        look(t, Place::Beside(Point::at(p), -1))
    }
    #[track_caller]
    fn is(s: Side, v: f64) {
        assert!(matches!(s.lim, Lim::At(i) if i.widened(1e-13 * (1.0 + v.abs())).has(v)) && s.sure, "{s:?}, not {v}");
    }
    #[track_caller]
    fn pole(s: Side, k: i32) {
        assert!(s.lim == Lim::Pole(k) && s.sure, "{s:?}, not {k}∞");
    }

    #[test]
    fn missing_points_and_poles() {
        // (x² − 4) / (x − 2)
        let t = tape(&[&[X, Op::Pow(2), n(4.0), Op::Sub, X, n(2.0), Op::Sub, Op::Div]]);
        is(right(&t, 2.0), 4.0);
        is(left(&t, 2.0), 4.0);
        assert!(left(&t, 2.0).rise == -1 && right(&t, 2.0).rise == 1);
        assert_eq!(look(&t, Place::On(Point::at(2.0))).lim, Lim::Undefined);
        is(look(&t, Place::On(Point::at(3.0))), 5.0);
        // sin x / x, (1 − cos x) / x², (√(x + 4) − 2) / x
        is(right(&tape(&[&[X, Op::Sin, X, Op::Div]]), 0.0), 1.0);
        is(left(&tape(&[&[n(1.0), X, Op::Cos, Op::Sub, X, Op::Pow(2), Op::Div]]), 0.0), 0.5);
        is(left(&tape(&[&[X, n(4.0), Op::Add, Op::Root(2), n(2.0), Op::Sub, X, Op::Div]]), 0.0), 0.25);
        // 1/x, 1/x², tan
        let inv = tape(&[&[n(1.0), X, Op::Div]]);
        pole(right(&inv, 0.0), 1);
        pole(left(&inv, 0.0), -1);
        pole(left(&tape(&[&[n(-1.0), X, Op::Pow(2), Op::Div]]), 0.0), -1);
        let half = Point { i: PI_I.scale(0.5), q: Q::NONE };
        pole(look(&tape(&[&[X, Op::Tan]]), Place::Beside(half, 1)), -1);
        pole(look(&tape(&[&[X, Op::Tan]]), Place::Beside(half, -1)), 1);
        // x ln x, ln x, x² ln x · 1/x, e^(1/x), e^(−1/x)/x³
        is(right(&tape(&[&[X, X, Op::Ln, Op::Mul]]), 0.0), 0.0);
        assert_eq!(left(&tape(&[&[X, X, Op::Ln, Op::Mul]]), 0.0).lim, Lim::Undefined);
        pole(right(&tape(&[&[X, Op::Ln]]), 0.0), -1);
        let e = tape(&[&[n(1.0), X, Op::Div, Op::Exp]]);
        pole(right(&e, 0.0), 1);
        is(left(&e, 0.0), 0.0);
        is(right(&tape(&[&[n(-1.0), X, Op::Div, Op::Exp, X, Op::Pow(3), Op::Div]]), 0.0), 0.0);
        // xˣ → 1
        is(right(&tape(&[&[X, X, Op::Power]]), 0.0), 1.0);
        // 1/ln x, ln|x| · x, (√x − 1) / (x − 1), x^2.3 / x², x^π / x³, tan(x)/x, (sin x − x)/x³
        is(right(&tape(&[&[n(1.0), X, Op::Ln, Op::Div]]), 0.0), 0.0);
        is(left(&tape(&[&[X, Op::Abs, Op::Ln, X, Op::Mul]]), 0.0), 0.0);
        is(right(&tape(&[&[X, Op::Root(2), n(1.0), Op::Sub, X, n(1.0), Op::Sub, Op::Div]]), 1.0), 0.5);
        is(right(&tape(&[&[X, Op::Real(I::decimal(2.3), Q::decimal(2.3)), X, Op::Pow(2), Op::Div]]), 0.0), 0.0);
        is(right(&tape(&[&[X, Op::Real(PI_I, Q::NONE)]]), 0.0), 0.0);
        pole(right(&tape(&[&[X, Op::Real(PI_I.neg(), Q::NONE)]]), 0.0), 1);
        is(right(&tape(&[&[X, Op::Tan, X, Op::Div]]), 0.0), 1.0);
        is(left(&tape(&[&[X, Op::Sin, X, Op::Sub, X, Op::Pow(3), Op::Div]]), 0.0), -1.0 / 6.0);
        // √x ln x, ∜x ln x, √x (ln x)²
        is(right(&tape(&[&[X, Op::Root(2), X, Op::Ln, Op::Mul]]), 0.0), 0.0);
        is(right(&tape(&[&[X, Op::Root(4), X, Op::Ln, Op::Mul]]), 0.0), 0.0);
        is(right(&tape(&[&[X, Op::Root(2), X, Op::Ln, Op::Pow(2), Op::Mul]]), 0.0), 0.0);
        // ∛(√x/∛x), ∛(∜x/∛x), √(√x)/∛(∛(sin x)): roots of quotients of roots
        is(right(&tape(&[&[X, Op::Root(2), X, Op::Root(3), Op::Div, Op::Root(3)]]), 0.0), 0.0);
        pole(right(&tape(&[&[X, Op::Root(4), X, Op::Root(3), Op::Div, Op::Root(3)]]), 0.0), 1);
        is(right(&tape(&[&[X, Op::Root(2), Op::Root(2), X, Op::Sin, Op::Root(3), Op::Root(3), Op::Div]]), 0.0), 0.0);
        // ∛(x ln x), √(−x ln x), |x ln x|
        is(right(&tape(&[&[X, X, Op::Ln, Op::Mul, Op::Root(3)]]), 0.0), 0.0);
        is(right(&tape(&[&[X, Op::Neg, X, Op::Ln, Op::Mul, Op::Root(2)]]), 0.0), 0.0);
        is(right(&tape(&[&[X, X, Op::Ln, Op::Mul, Op::Abs]]), 0.0), 0.0);
        // ∛(ln x), 1/∛(ln x), 1/√(−ln x)
        pole(right(&tape(&[&[X, Op::Ln, Op::Root(3)]]), 0.0), -1);
        is(right(&tape(&[&[n(1.0), X, Op::Ln, Op::Root(3), Op::Div]]), 0.0), 0.0);
        is(right(&tape(&[&[n(1.0), X, Op::Ln, Op::Neg, Op::Root(2), Op::Div]]), 0.0), 0.0);
        // x e^(−ln x) = 1, x cosh(ln x) = (x² + 1)/2, 1 + x e^(−2 ln x) = 1 + 1/x
        is(right(&tape(&[&[X, X, Op::Ln, Op::Neg, Op::Exp, Op::Mul]]), 0.0), 1.0);
        is(right(&tape(&[&[X, X, Op::Ln, Op::Cosh, Op::Mul]]), 0.0), 0.5);
        pole(right(&tape(&[&[n(1.0), X, X, Op::Ln, n(-2.0), Op::Mul, Op::Exp, Op::Mul, Op::Add]]), 0.0), 1);
        // The signs of (1 − ln x)/x² far out and of 2x ln x + x at 0, and up to where they are right
        let t = tape(&[&[n(1.0), X, Op::Ln, Op::Sub, X, Op::Pow(2), Op::Div]]);
        let s = look(&t, Place::Far(1));
        assert!(s.sure && s.lim == Lim::At(ZERO) && s.sign == -1 && s.reach > 2.8, "{s:?}");
        let t = tape(&[&[X, Op::Ln, X, Op::Mul, n(2.0), Op::Mul, X, Op::Add]]);
        let s = right(&t, 0.0);
        assert!(s.sure && s.lim == Lim::At(ZERO) && s.sign == -1 && s.reach < 0.6 && s.reach > 1e-3, "{s:?}");
        // The same beside 2, and left of it
        let t = tape(&[&[X, n(2.0), Op::Sub, Op::Ln, X, n(2.0), Op::Sub, Op::Mul]]);
        assert!(right(&t, 2.0).sure && right(&t, 2.0).sign == -1 && left(&t, 2.0).lim == Lim::Undefined);
        let t = tape(&[&[n(2.0), X, Op::Sub, Op::Ln, X, Op::Pow(2), n(4.0), Op::Sub, Op::Mul]]);
        assert!(left(&t, 2.0).sure && left(&t, 2.0).sign == 1 && left(&t, 2.0).lim == Lim::At(ZERO), "{:?}", left(&t, 2.0));
        assert_eq!(moved(&[X, Op::Pow(2), n(4.0), Op::Sub], Q::int(2)).map(|m| Tape::new(m).val(3.0)), Some(21.0));
        // sin(1/x) has no limit, x sin(1/x) has one.
        let s = tape(&[&[n(1.0), X, Op::Div, Op::Sin]]);
        assert!(!right(&s, 0.0).sure && !matches!(right(&s, 0.0).lim, Lim::At(_)));
        is(right(&tape(&[&[X, n(1.0), X, Op::Div, Op::Sin, Op::Mul]]), 0.0), 0.0);
        // Vertical tangents: √x, ∛x, asin
        assert!(right(&tape(&[&[X, Op::Root(2)]]), 0.0).rise == 1 && left(&tape(&[&[X, Op::Root(3)]]), 0.0).rise == -1);
        assert_eq!(left(&tape(&[&[X, Op::Root(2)]]), 0.0).lim, Lim::Undefined);
        is(left(&tape(&[&[X, Op::Asin]]), 1.0), std::f64::consts::FRAC_PI_2);
        is(right(&tape(&[&[X, Op::Acos]]), -1.0), std::f64::consts::PI);
        assert_eq!(right(&tape(&[&[X, Op::Acos]]), 1.0).lim, Lim::Undefined);
    }

    #[test]
    fn steps_corners_and_pieces() {
        let f = tape(&[&[X, Op::Floor]]);
        is(left(&f, 2.0), 1.0);
        is(right(&f, 2.0), 2.0);
        assert!(right(&f, 2.0).flat && right(&f, 2.0).rise == 0);
        is(left(&tape(&[&[X, n(3.0), Op::Mul, Op::Ceil]]), 1.0), 3.0);
        is(right(&tape(&[&[X, Op::Round]]), 0.5), 1.0);
        is(left(&tape(&[&[X, Op::Sign]]), 0.0), -1.0);
        // |x² − 2| at √2: smallest value 0
        let t = tape(&[&[X, Op::Pow(2), n(2.0), Op::Sub, Op::Abs]]);
        let p = Point { i: I::at(2.0).sqrt(), q: Q::NONE };
        for dir in [-1, 1] {
            let s = look(&t, Place::Beside(p, dir));
            is(s, 0.0);
            assert_eq!(s.rise, 1);
        }
        assert!(look(&t, Place::On(p)).sure);
        // x < 1: x², otherwise 3 − x
        let t = tape(&[&[X, n(1.0), Op::Less, X, Op::Pow(2), n(3.0), X, Op::Sub, Op::If(1, true)]]);
        is(left(&t, 1.0), 1.0);
        is(right(&t, 1.0), 2.0);
        is(look(&t, Place::On(Point::at(1.0))), 2.0);
        // Pieces that end at √2: x² ≤ 2
        let t = tape(&[&[X, Op::Pow(2), n(2.0), Op::LessEq, X, Op::If(1, false)]]);
        assert_eq!(look(&t, Place::Beside(p, 1)).lim, Lim::Undefined);
        is(look(&t, Place::On(p)), std::f64::consts::SQRT_2);
        is(look(&t, Place::Beside(p, -1)), std::f64::consts::SQRT_2);
        // The other one may be undefined there: x ≠ 0 and ln
        let t = tape(&[&[X, n(0.0), Op::LessEq, X, X, Op::Ln, Op::If(1, true)]]);
        is(left(&t, 0.0), 0.0);
        pole(right(&t, 0.0), -1);
        // |x| / x
        let t = tape(&[&[X, Op::Abs, X, Op::Div]]);
        is(left(&t, 0.0), -1.0);
        is(right(&t, 0.0), 1.0);
    }

    /// Small waves far above the axis have no limit.
    #[test]
    fn small_waves() {
        let far = |ops: Vec<Op>| look(&Tape::new(ops), Place::Far(1)).lim;
        let wave = |k: f64| [Op::X, Op::Sin, n(k), Op::Mul];
        for (k, h) in [(1.0, 25.0f64.cosh()), (1e-10, 0.0), (1e-9, 3.0), (1.0, 1e17)] {
            assert_eq!(far([&wave(k)[..], &[n(h), Op::Add]].concat()), Lim::Unknown, "{k} sin(x) + {h}");
        }
    }
    #[test]
    fn far_out() {
        let far = |t: &Tape, dir: i32| look(t, Place::Far(dir));
        // (2x² + 1) / (x² − 9), (x³ + 1) / x² = x + …, √(x² + 1), e^(−x)
        let t = tape(&[&[n(2.0), X, Op::Pow(2), Op::Mul, n(1.0), Op::Add, X, Op::Pow(2), n(9.0), Op::Sub, Op::Div]]);
        is(far(&t, 1), 2.0);
        assert!(far(&t, -1).sign == 1 && far(&t, 1).reach > 3.0 && far(&t, 1).reach < 100.0 && far(&t, 1).slant.is_some());
        let slant = |t: &Tape, dir: i32, m: f64, b: f64| {
            let s = far(t, dir);
            let Some((p, q)) = s.slant else { panic!("{s:?}") };
            assert!(p.widened(1e-14).has(m) && q.widened(1e-14).has(b) && s.sure, "{s:?}");
        };
        slant(&tape(&[&[X, Op::Pow(3), n(1.0), Op::Add, X, Op::Pow(2), Op::Div]]), 1, 1.0, 0.0);
        // (x² + 3x) / (2x − 1) = x/2 + 7/4 + …
        slant(&tape(&[&[X, Op::Pow(2), n(3.0), X, Op::Mul, Op::Add, n(2.0), X, Op::Mul, n(1.0), Op::Sub, Op::Div]]), -1, 0.5, 1.75);
        let root = tape(&[&[X, Op::Pow(2), n(1.0), Op::Add, Op::Root(2)]]);
        slant(&root, 1, 1.0, 0.0);
        slant(&root, -1, -1.0, 0.0);
        // (xˣ + x) / 4ˣ grows, even if nobody sees it: that is no proof for 0.
        let grows = tape(&[&[X, X, Op::Power, X, Op::Add, n(4.0), X, Op::Power, Op::Div]]);
        // √(xˣ + x) and ln(xˣ + x) − ln x as well
        let both = [X, X, Op::Power, X, Op::Add];
        for t in [grows, tape(&[&both, &[Op::Root(2)]]), tape(&[&both, &[Op::Root(3)]]), tape(&[&both, &[Op::Ln, X, Op::Ln, Op::Sub]]), tape(&[&both, &[X, Op::Div]])] {
            let r = far(&t, 1);
            assert!(r.lim != Lim::Pole(-1) && !(r.sure && matches!(r.lim, Lim::At(_))), "{:?}: {r:?}", t.ops);
        }
        let e = tape(&[&[X, Op::Neg, Op::Exp]]);
        is(far(&e, 1), 0.0);
        pole(far(&e, -1), 1);
        // x + e^(−x), x² e^(−x), eˣ/x, ln x / x, atan, tanh, sin x / x
        slant(&tape(&[&[X, X, Op::Neg, Op::Exp, Op::Add]]), 1, 1.0, 0.0);
        // Orders that are too large for the machine: nothing is known then, but nothing breaks.
        let huge = [X, Op::Pow(1_000_000_000), Op::Pow(1_000_000_000)];
        assert!(!far(&tape(&[&huge, &[X, Op::Add]]), 1).sure);
        assert!(!right(&tape(&[&huge, &[X, Op::Pow(3), Op::Sub]]), 0.0).sure);
        assert!(!right(&tape(&[&[X, Op::Pow(1_000_000), Op::Sin, X, Op::Add]]), 0.0).sure || right(&tape(&[&[X, Op::Pow(1_000_000), Op::Sin, X, Op::Add]]), 0.0).lim == Lim::At(ZERO));
        is(far(&tape(&[&[X, Op::Pow(2), X, Op::Neg, Op::Exp, Op::Mul]]), 1), 0.0);
        pole(far(&tape(&[&[X, Op::Exp, X, Op::Div]]), 1), 1);
        pole(far(&tape(&[&[X, X, Op::Neg, Op::Exp, Op::Div]]), 1), 1);
        is(far(&tape(&[&[X, Op::Ln, X, Op::Div]]), 1), 0.0);
        is(far(&tape(&[&[X, Op::Atan]]), -1), -std::f64::consts::FRAC_PI_2);
        is(far(&tape(&[&[X, Op::Tanh]]), -1), -1.0);
        is(far(&tape(&[&[X, Op::Sin, X, Op::Div]]), 1), 0.0);
        // No asymptotes: x², x + sin x, x + ln x, x + √x, sin x
        let sin = [X, Op::Sin];
        for t in [
            tape(&[&[X, Op::Pow(2)]]), tape(&[&[X], &sin, &[Op::Add]]), tape(&[&[X, X, Op::Ln, Op::Add]]),
            tape(&[&[X, X, Op::Root(2), Op::Add]]), tape(&[&sin]),
        ] {
            assert!(far(&t, 1).slant.is_none(), "{:?}: {:?}", t.ops, far(&t, 1));
        }
        assert_eq!(far(&tape(&[&[X, Op::Ln]]), -1).lim, Lim::Undefined);
        // eˣ / (1 + eˣ), (eˣ − e^(−x)) / (eˣ + e^(−x)), e^(2x) / (e^x + x)², ln(1 + eˣ) = x + …
        let logistic = tape(&[&[X, Op::Exp, n(1.0), X, Op::Exp, Op::Add, Op::Div]]);
        is(far(&logistic, 1), 1.0);
        is(far(&logistic, -1), 0.0);
        let e = [X, Op::Exp, X, Op::Neg, Op::Exp];
        is(far(&tape(&[&e, &[Op::Sub], &e, &[Op::Add, Op::Div]]), -1), -1.0);
        is(far(&tape(&[&[X, n(2.0), Op::Mul, Op::Exp, X, Op::Exp, X, Op::Add, Op::Pow(2), Op::Div]]), 1), 1.0);
        slant(&tape(&[&[n(1.0), X, Op::Exp, Op::Add, Op::Ln]]), 1, 1.0, 0.0);
        // (1 + 1/x)^x → e, x^(1/x) → 1, 1/ln x → 0, x² 2^(−x) → 0, 1/xˣ → 0
        is(far(&tape(&[&[n(1.0), n(1.0), X, Op::Div, Op::Add, X, Op::Power]]), 1), std::f64::consts::E);
        is(far(&tape(&[&[X, n(1.0), X, Op::Div, Op::Power]]), 1), 1.0);
        is(far(&tape(&[&[n(1.0), X, Op::Ln, Op::Div]]), 1), 0.0);
        is(far(&tape(&[&[X, Op::Pow(2), n(2.0), X, Op::Neg, Op::Power, Op::Mul]]), 1), 0.0);
        is(far(&tape(&[&[n(1.0), X, X, Op::Power, Op::Div]]), 1), 0.0);
        // 0.3x − 0.1x − 0.2x + 1/x is flat.
        slant(&tape(&[&[n(0.3), X, Op::Mul, n(0.1), X, Op::Mul, Op::Sub, n(0.2), X, Op::Mul, Op::Sub, n(1.0), X, Op::Div, Op::Add]]), 1, 0.0, 0.0);
        // x − √(x² − x) → 1/2, ∛(x³ + x²) − x → 1/3
        is(far(&tape(&[&[X, X, Op::Pow(2), X, Op::Sub, Op::Root(2), Op::Sub]]), 1), 0.5);
        is(far(&tape(&[&[X, Op::Pow(3), X, Op::Pow(2), Op::Add, Op::Root(3), X, Op::Sub]]), -1), 1.0 / 3.0);
    }

    /// A pole or a missing point at 1/3, which is not a number of the machine
    #[test]
    fn points_between_the_numbers() {
        let p = Point::frac(Q::frac(1, 3));
        let d = [n(3.0), X, Op::Mul, n(1.0), Op::Sub];
        let side = |t: &Tape, dir: i32| look(t, Place::Beside(p, dir));
        let t = tape(&[&[n(1.0)], &d, &[Op::Div]]);
        pole(side(&t, 1), 1);
        pole(side(&t, -1), -1);
        assert!(look(&t, Place::On(p)).lim == Lim::Undefined && look(&t, Place::On(p)).sure);
        // (3x − 1)² / (3x − 1)
        is(side(&tape(&[&d, &[Op::Pow(2)], &d, &[Op::Div]]), 1), 0.0);
        // (9x² − 1) / (3x − 1)
        let t = tape(&[&[n(9.0), X, Op::Pow(2), Op::Mul, n(1.0), Op::Sub], &d, &[Op::Div]]);
        is(side(&t, 1), 2.0);
        // Without the fraction the zeros agree only as far as the numbers tell.
        let s = look(&t, Place::Beside(Point { q: Q::NONE, ..p }, 1));
        assert!(!s.sure && matches!(s.lim, Lim::At(v) if v.widened(1e-13).has(2.0)), "{s:?}");
        // (x² − 0.01) / (x − 0.1), also as the difference of two lines
        let p = Point::frac(Q::decimal(0.1));
        let t = tape(&[&[X, Op::Pow(2), n(0.01), Op::Sub, X, n(0.1), Op::Sub, Op::Div]]);
        is(look(&t, Place::Beside(p, -1)), 0.2);
        // At √2: 1 / (x² − 2)², (x² − 2) / (x⁴ − 4) is not proven.
        let p = Point { i: I::at(2.0).sqrt(), q: Q::NONE };
        let d = [X, Op::Pow(2), n(2.0), Op::Sub];
        pole(look(&tape(&[&[n(1.0)], &d, &[Op::Pow(2), Op::Div]]), Place::Beside(p, -1)), 1);
        is(look(&tape(&[&d, &d, &[X, Op::Mul, Op::Div]]), Place::Beside(p, -1)), std::f64::consts::FRAC_1_SQRT_2);
        let s = look(&tape(&[&d, &[X, Op::Pow(4), n(4.0), Op::Sub, Op::Div]]), Place::Beside(p, 1));
        assert!(!s.sure && matches!(s.lim, Lim::At(v) if v.widened(1e-12).has(0.25)), "{s:?}");
    }

    #[test]
    fn functions_in_functions() {
        let inv = Arc::new(tape(&[&[n(1.0), X, Op::Div]]));
        let t = tape(&[&[X, n(1.0), Op::Sub, Op::Call(inv.clone(), 0)]]);
        pole(right(&t, 1.0), 1);
        // The derivative where it exists
        let t = tape(&[&[X, Op::Call(inv, 1)]]);
        is(right(&t, 2.0), -0.25);
        pole(right(&t, 0.0), -1);
        // The derivative of |x| · x is 2|x|, the one of |x| jumps.
        let abs = Arc::new(tape(&[&[X, Op::Abs]]));
        let d = tape(&[&[X, Op::Call(abs.clone(), 1)]]);
        is(left(&d, 0.0), -1.0);
        is(right(&d, 0.0), 1.0);
        assert!(look(&d, Place::On(Point::at(0.0))).lim == Lim::Undefined && right(&d, 0.0).flat);
        // ln' has no values left of 0. f(x² − 2) with f = 1/x at √2
        let ln = Arc::new(tape(&[&[X, Op::Ln]]));
        assert_eq!(left(&tape(&[&[X, Op::Call(ln, 1)]]), 0.0).lim, Lim::Undefined);
        let p = Point { i: I::at(2.0).sqrt(), q: Q::NONE };
        let inv = Arc::new(tape(&[&[n(1.0), X, Op::Div]]));
        pole(look(&tape(&[&[X, Op::Pow(2), n(2.0), Op::Sub, Op::Call(inv, 0)]]), Place::Beside(p, -1)), -1);
    }

    #[test]
    fn values_right_beside_have_the_sign() {
        // Zeros of any order: x³ − 3x² + 3x − 1 = (x − 1)³
        let t = tape(&[&[X, Op::Pow(3), n(3.0), X, Op::Pow(2), Op::Mul, Op::Sub, n(3.0), X, Op::Mul, Op::Add, n(1.0), Op::Sub]]);
        let (l, r) = (left(&t, 1.0), right(&t, 1.0));
        assert!(l.sign == -1 && r.sign == 1 && l.reach > 0.05 && r.reach > 0.05 && r.lim == Lim::At(ZERO));
        // x ln x goes to 0 from below, and so does everything that is like it.
        let log: &[Op] = &[X, X, Op::Ln, Op::Mul];
        for f in [&[][..], &[Op::Sin], &[Op::Asin], &[Op::Atan], &[Op::Sinh], &[Op::Tanh], &[Op::Tan], &[Op::Root(3)]] {
            for (step, v) in [(Op::Sign, -1.0), (Op::Floor, -1.0), (Op::Ceil, 0.0), (Op::Round, 0.0)] {
                is(right(&tape(&[log, f, &[step]]), 0.0), v);
            }
            is(right(&tape(&[log, f, &[Op::Neg, Op::Floor]]), 0.0), 0.0);
            is(right(&tape(&[log, f, &[Op::Neg, Op::Ceil]]), 0.0), 1.0);
        }
    }
}
