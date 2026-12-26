//! Limits as formulas: `sin(a x)/x` goes to `a`, and `(1 + 1/x)ˣ` goes to e.
//!
//! The formula is written as a series in a small number `s > 0`, like in [`crate::limits`], where x = a ± sᵐ or
//! x = ± s⁻ᵐ. But here the coefficients are formulas: exact numbers, letters, and `ln s`, which grows more slowly than
//! every power of `s`. Powers of e that grow or vanish faster than every power of `s` are a factor in front.

use super::form::*;
use super::check::{Chance, Nobody, change, letters, with};
use super::int::Rat;
use super::read::{self, Cond, Reader, Sign, sign_of, surely};
use super::{alone, spend};
use crate::expr::{Expr, Func};
use crate::function::Fun;
use crate::interval::I;
use crate::limits::{Lim, Place, Point, Side, look};
use crate::ops::Op;
use crate::rational::Q;

/// Where x goes to
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// To a number, from the right (1) or from the left (−1)
    Beside(Expr, i32),
    /// Beyond all bounds
    Far(i32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum End {
    At(Expr),
    /// Beyond all bounds, to ∞ or −∞
    Far(i32),
    /// There are no values on this side.
    Nothing,
    /// There are values, and they come close to more than one number again and again, like those of sin(x) far out.
    Waves,
}

/// An order that is never reached: the series is exact.
const ALL: i64 = i64::MAX;
/// Something like e^(−1/s) vanishes at least like this power of `s`.
const FLAT: i64 = 1 << 20;
/// Beyond this order, nothing is calculated.
const FAR: i64 = 1 << 40;
/// The highest power m for x = sᵐ, for x^0.001
const FINEST: i64 = 1000;

/// Why there is no series
#[derive(Debug)]
enum Stop {
    /// More terms are needed.
    More,
    /// A power `m` is needed that is so many times as high.
    Finer(i64),
    /// There are no values.
    Undefined,
    Hard,
}
type Res<T> = Result<T, Stop>;
fn hard<T>(v: Option<T>) -> Res<T> {
    v.ok_or(Stop::Hard)
}

/// `e^u · (c₀ s^lo + c₁ s^(lo + 1) + …)`, right for all orders before `end`
#[derive(Clone, Debug)]
struct Ser {
    /// What grows beyond all bounds, if there is anything
    u: Option<Box<Ser>>,
    lo: i64,
    c: Vec<Frac>,
    end: i64,
}

fn later(end: i64, k: i64) -> i64 {
    if end == ALL { ALL } else { end + k }
}

impl Ser {
    fn new(lo: i64, c: Vec<Frac>, end: i64) -> Ser {
        let mut r = Ser { u: None, lo, c, end };
        if end != ALL {
            r.c.truncate((end - lo).max(0) as usize);
        }
        let zeros = r.c.iter().take_while(|c| c.is_zero()).count();
        r.c.drain(..zeros);
        r.lo += zeros as i64;
        while r.c.last().is_some_and(|c| c.is_zero()) {
            r.c.pop();
        }
        if r.c.is_empty() {
            r.lo = r.end;
        }
        r
    }
    fn num(c: Frac) -> Ser {
        Ser::new(0, vec![c], ALL)
    }
    fn int(v: i64) -> Ser {
        Ser::num(Frac::int(v))
    }
    /// Nothing is known but that it vanishes at least like this power.
    fn below(k: i64) -> Ser {
        Ser::new(k, vec![], k)
    }
    /// Surely 0 everywhere
    fn is_zero(&self) -> bool {
        self.c.is_empty() && self.end == ALL
    }
    fn at(&self, k: i64) -> Frac {
        usize::try_from(k.saturating_sub(self.lo)).ok().and_then(|i| self.c.get(i)).cloned().unwrap_or(Frac::int(0))
    }
    fn neg(&self) -> Ser {
        Ser { c: self.c.iter().map(Frac::neg).collect(), ..self.clone() }
    }
    fn shift(&self, k: i64) -> Ser {
        Ser { lo: later(self.lo, k), end: later(self.end, k), ..self.clone() }
    }
    fn scale(&self, k: &Frac) -> Res<Ser> {
        let c = self.c.iter().map(|c| c.mul(k)).collect::<Option<_>>();
        Ok(Ser { u: self.u.clone(), ..Ser::new(self.lo, hard(c)?, self.end) })
    }
}

struct Walk<'a> {
    /// The letter for `ln s`
    log: K,
    /// How many terms are kept
    n: usize,
    m: i64,
    x: &'a Expr,
    at: Ser,
    /// What must not be 0, although nobody has said so
    assumed: &'a mut Vec<Sum>,
    /// What is above 0 because the formula has no values otherwise: a in aˣ
    conds: Vec<Cond>,
}

impl Walk<'_> {
    // ------------------------------------------------------------------ coefficients

    fn has_log(&self, c: &Frac) -> bool {
        [&c.n, &c.d].iter().any(|s| s.degree(self.log).n > 0)
    }
    /// Is this number, or formula with letters, 0?
    fn is_nothing(&mut self, s: &Sum) -> Res<bool> {
        if s.is_zero() {
            return Ok(true);
        }
        let u = Frac::sum(s.clone());
        if s.is_fixed() {
            return hard(sign_of(&u)).map(|s| s == 0);
        }
        if super::deep::vanishes(&u) {
            return Ok(true);
        }
        if !matches!(surely(s, &self.conds), Sign::Pos | Sign::Neg) && !self.assumed.contains(s) {
            self.assumed.push(s.clone());
        }
        Ok(false)
    }
    /// The highest power of `ln s` with a coefficient that is not 0, and that coefficient
    fn top(&mut self, s: &Sum) -> Res<Option<(i64, Sum)>> {
        for (e, a) in s.along(self.log).into_iter().rev() {
            if !self.is_nothing(&a)? {
                return if e.d == 1 { Ok(Some((e.n, a))) } else { Err(Stop::Hard) };
            }
        }
        Ok(None)
    }
    /// The sign right beside the place, where `ln s` goes to −∞
    fn sign(&mut self, c: &Frac) -> Res<i32> {
        let mut r = 1;
        for s in [&c.n, &c.d] {
            let Some((k, a)) = self.top(s)? else { return Ok(0) };
            let one = if a.is_fixed() {
                hard(sign_of(&Frac::sum(a)))?
            } else {
                // It is not 0, or has been noted as such.
                match surely(&a, &self.conds) {
                    Sign::Pos | Sign::NonNeg => 1,
                    Sign::Neg | Sign::NonPos => -1,
                    _ => return Err(Stop::Hard),
                }
            };
            r *= if k % 2 == 1 { -one } else { one };
        }
        Ok(r)
    }
    /// How fast it grows with `ln s`: 2 for (ln s)², −1 for 1/ln s
    fn growth(&mut self, c: &Frac) -> Res<i64> {
        let (a, b) = (self.top(&c.n)?, self.top(&c.d)?);
        Ok(hard(a)?.0 - hard(b)?.0)
    }

    // ------------------------------------------------------------------ series

    /// Makes the first coefficient one that is not 0. If none is left, the series is 0.
    fn lead(&mut self, v: &Ser) -> Res<Ser> {
        let mut v = v.clone();
        loop {
            let Some(c) = v.c.first().cloned() else {
                return if v.end == ALL { Ok(v) } else { Err(Stop::More) };
            };
            if self.top(&c.n)?.is_some() {
                return Ok(v);
            }
            v.c[0] = Frac::int(0);
            v = Ser { u: v.u, ..Ser::new(v.lo, v.c, v.end) };
        }
    }
    /// The sign beside the place, 0 for something that is 0 everywhere
    fn side(&mut self, v: &Ser) -> Res<i32> {
        let v = self.lead(v)?;
        v.c.first().map_or(Ok(0), |c| self.sign(c))
    }
    /// The same for something that must be above 0, for otherwise there are no values. That tells the signs of letters.
    fn needs(&mut self, v: &Ser) -> Res<i32> {
        match self.side(v) {
            Err(Stop::Hard) => {}
            r => return r,
        }
        let v = self.lead(v)?;
        let c = &v.c[0];
        if c.is_fixed() || self.has_log(c) {
            return Err(Stop::Hard);
        }
        self.conds.push(Cond::Pos(hard(c.n.mul(&c.d))?));
        self.side(&v)
    }
    /// The number `a`, if the factor in front is e^(a ln s): that is only the power `a` of `s`, like x^√2.
    fn real(&mut self, u: &Ser) -> Res<Option<Frac>> {
        match u.c.first() {
            Some(c) if u.lo == 0 && self.growth(c)? < 2 => {
                let l = Frac::sum(Sum::kernel(self.log));
                let a = hard(c.div(&l))?;
                if self.has_log(&a) { Err(Stop::Hard) } else { Ok(Some(a)) }
            }
            _ => Ok(None),
        }
    }
    /// The sign of a power of `s` that is no whole number, and the next whole number towards 0
    fn whole(&mut self, e: &Frac) -> Res<(i32, i64)> {
        let s = self.sign(e)?;
        let v = hard(e.interval())?;
        let k = if s > 0 { v.lo.floor() } else { -v.hi.ceil() };
        if s == 0 || !(0.0..1e9).contains(&k) {
            return Err(Stop::Hard);
        }
        if k < 1.0 { Err(Stop::Finer(2)) } else { Ok((s, (k as i64).min(FLAT))) }
    }
    /// Powers that are fractions do not stay in front: x^√2 · x^(1 − √2).
    fn tidy(&mut self, v: Ser) -> Res<Ser> {
        let Some(u) = &v.u else { return Ok(v) };
        let Some(q) = self.real(u)?.and_then(|a| a.as_rat()) else { return Ok(v) };
        let q = hard(Power::of(&q))?;
        if q.d > 1 { Err(Stop::Finer(q.d)) } else { Ok(Ser { u: None, ..v }.shift(q.n)) }
    }
    /// 1 or −1 if it grows beyond all bounds
    fn far(&mut self, v: &Ser) -> Res<Option<i32>> {
        // eˣ − eˣ: also 0 times something large is 0.
        if v.is_zero() {
            return Ok(None);
        }
        if let Some(u) = &v.u {
            let grows = match self.real(u)? {
                None => self.side(u)? > 0,
                Some(a) => {
                    let v = self.lead(v)?;
                    let e = hard(a.add(&Frac::int(v.lo)))?;
                    match self.sign(&e)? {
                        0 => return Err(Stop::Hard),
                        s => s < 0,
                    }
                }
            };
            return if grows { self.side(v).map(Some) } else { Ok(None) };
        }
        let mut v = v.clone();
        loop {
            let Some(c) = v.c.first().cloned() else {
                return if v.end > 0 { Ok(None) } else { Err(Stop::More) };
            };
            if v.lo > 0 || v.lo == 0 && !self.has_log(&c) {
                return Ok(None);
            }
            if self.top(&c.n)?.is_some() {
                return Ok(if v.lo < 0 || self.growth(&c)? > 0 { Some(self.sign(&c)?) } else { None });
            }
            v.c[0] = Frac::int(0);
            v = Ser::new(v.lo, v.c, v.end);
        }
    }
    /// The same without a power of e in front, which vanishes
    fn plain(&mut self, v: &Ser) -> Res<Ser> {
        match &v.u {
            _ if v.is_zero() => Ok(Ser::int(0)),
            None => Ok(v.clone()),
            Some(u) => match self.real(u)? {
                Some(a) => match self.whole(&hard(a.add(&Frac::int(v.lo)))?)? {
                    (1, k) => Ok(Ser::below(k)),
                    _ => Err(Stop::Hard),
                },
                None if self.side(u)? < 0 => Ok(Ser::below(FLAT)),
                None => Err(Stop::Hard),
            },
        }
    }
    /// A series that stays finite, as a number and the rest, which vanishes
    fn split(&mut self, v: &Ser) -> Res<(Frac, Ser)> {
        let v = self.plain(v)?;
        if v.end <= 0 {
            return Err(Stop::More);
        }
        // What grows is 0, as somebody has found out before.
        let c = v.at(0);
        if self.has_log(&c) {
            return Err(Stop::Hard);
        }
        let from = 1.max(v.lo);
        Ok((c, Ser::new(from, (from..v.lo.max(0).saturating_add(v.c.len() as i64 + 1)).map(|k| v.at(k)).collect(), v.end)))
    }
    fn add(&mut self, a: &Ser, b: &Ser) -> Res<Ser> {
        if a.is_zero() || b.is_zero() {
            return Ok(if a.is_zero() { b.clone() } else { a.clone() });
        }
        let zero = Box::new(Ser::int(0));
        let (ua, ub) = (a.u.as_ref().unwrap_or(&zero), b.u.as_ref().unwrap_or(&zero));
        if a.u.is_some() || b.u.is_some() {
            let d = self.lead(&self.sum(ub, &ua.neg())?)?;
            if let Some(c) = d.c.first() {
                // x^√2 + x: the smaller one counts as something of the next power.
                if let Some(e) = self.real(&d)? {
                    let (s, k) = self.whole(&hard(e.add(&Frac::int(b.lo - a.lo)))?)?;
                    let large = if s > 0 { a } else { b };
                    let rest = Ser::below(large.lo + k);
                    return Ok(Ser { u: large.u.clone(), ..self.sum(large, &rest)? });
                }
                // The one that is smaller by more than every power counts as nothing.
                let (large, small) = if self.sign(c)? < 0 { (a, b) } else { (b, a) };
                let rest = Ser::below(FLAT + small.lo.min(0));
                return Ok(Ser { u: large.u.clone(), ..self.sum(large, &rest)? });
            }
        }
        Ok(Ser { u: a.u.clone(), ..self.sum(a, b)? })
    }
    /// A sum without looking at the factors in front
    fn sum(&self, a: &Ser, b: &Ser) -> Res<Ser> {
        let end = a.end.min(b.end);
        let lo = a.lo.min(b.lo).min(end);
        let top = |s: &Ser| if s.c.is_empty() { lo } else { s.lo + s.c.len() as i64 };
        let top = top(a).max(top(b)).min(end);
        if top - lo > 400 {
            return Err(Stop::Hard);
        }
        let c = (lo..top).map(|k| a.at(k).add(&b.at(k))).collect::<Option<_>>();
        Ok(self.cut(Ser::new(lo, hard(c)?, end)))
    }
    fn cut(&self, v: Ser) -> Ser {
        let last = v.lo.saturating_add(self.n as i64);
        if v.c.len() > self.n { Ser { u: v.u, ..Ser::new(v.lo, v.c, v.end.min(last)) } } else { v }
    }
    fn joined(&mut self, a: &Option<Box<Ser>>, b: &Option<Box<Ser>>) -> Res<Option<Box<Ser>>> {
        Ok(match (a, b) {
            (Some(x), Some(y)) => {
                let s = self.lead(&self.sum(x, y)?)?;
                (!s.is_zero()).then(|| Box::new(s))
            }
            (x, y) => x.clone().or(y.clone()),
        })
    }
    fn mul(&mut self, a: &Ser, b: &Ser) -> Res<Ser> {
        if a.is_zero() || b.is_zero() {
            return Ok(Ser::int(0));
        }
        // e^(-1/x²) to a power, to a power …
        if a.lo.abs().max(b.lo.abs()) > FAR {
            return Err(Stop::Hard);
        }
        let u = self.joined(&a.u, &b.u)?;
        let end = later(a.end, b.lo).min(later(b.end, a.lo));
        let all = (a.c.len() + b.c.len()).saturating_sub(1);
        let n = all.min(self.n);
        let mut c = vec![Frac::int(0); n];
        for (i, x) in a.c.iter().enumerate().take(n) {
            for (j, y) in b.c.iter().enumerate().take(n - i) {
                c[i + j] = hard(x.mul(y).and_then(|t| c[i + j].add(&t)))?;
            }
        }
        let lo = if a.c.is_empty() || b.c.is_empty() { end } else { a.lo + b.lo };
        let end = if all > n { end.min(lo + n as i64) } else { end };
        self.tidy(Ser { u, ..Ser::new(lo, c, end) })
    }
    fn div(&mut self, a: &Ser, b: &Ser) -> Res<Ser> {
        let b = self.lead(b)?;
        let Some(first) = b.c.first() else { return Err(Stop::Undefined) };
        if a.is_zero() {
            return Ok(a.clone());
        }
        if a.lo.abs().max(b.lo.abs()) > FAR {
            return Err(Stop::Hard);
        }
        let u = self.joined(&a.u, &b.u.as_ref().map(|u| Box::new(u.neg())))?;
        let lo = later(a.lo, -b.lo);
        let end = later(a.end, -b.lo).min(later(b.end, lo.min(FLAT) - b.lo));
        if a.c.is_empty() {
            return self.tidy(Ser { u, ..Ser::new(lo, vec![], end) });
        }
        // Division by one term has an end.
        let n = if b.c.len() == 1 { a.c.len() } else { self.n };
        let mut c: Vec<Frac> = vec![];
        for k in 0..n {
            let mut r = a.at(a.lo + k as i64);
            for (j, y) in b.c.iter().enumerate().skip(1).take(k) {
                r = hard(y.mul(&c[k - j]).and_then(|t| r.sub(&t)))?;
            }
            c.push(hard(r.div(first))?);
        }
        let end = if b.c.len() == 1 { end } else { end.min(lo + n as i64) };
        self.tidy(Ser { u, ..Ser::new(lo, c, end) })
    }
    /// `f₀ + f₁ w + f₂ w² + …`, where `w` vanishes at the place
    fn then(&mut self, w: &Ser, f: &dyn Fn(usize) -> Option<Frac>) -> Res<Ser> {
        if w.is_zero() {
            return Ok(Ser::num(hard(f(0))?));
        }
        let n = self.n.div_ceil(w.lo.min(1 << 10) as usize).max(1);
        let mut r = Ser::below(0);
        for k in (0..n).rev() {
            r = self.mul(&r, w)?;
            r = self.sum(&r, &Ser::num(hard(f(k))?))?;
        }
        Ok(r)
    }

    // ------------------------------------------------------------------ functions

    fn exp(&mut self, v: &Ser) -> Res<Ser> {
        let v = self.plain(v)?;
        if v.end <= 0 {
            return Err(Stop::More);
        }
        let c = v.at(0);
        if c.d.degree(self.log).n > 0 {
            return Err(Stop::Hard);
        }
        // c = p + q ln s + …: the power q of s, if that is a fraction
        let mut fixed = Frac::int(0);
        let mut rest = Frac::int(0);
        let mut k = 0;
        for (e, a) in c.n.along(self.log) {
            let a = hard(Frac::new(a, c.d.clone()))?;
            match (e.n, a.as_rat()) {
                (0, _) => fixed = a,
                (1, Some(q)) => {
                    let q = hard(Power::of(&q))?;
                    if q.d > 1 {
                        return Err(Stop::Finer(q.d));
                    }
                    k = q.n;
                }
                _ => rest = hard(Frac::power_of(self.log, e).and_then(|l| l.mul(&a)).and_then(|t| rest.add(&t)))?,
            }
        }
        let head: Vec<Frac> = (v.lo.min(0)..0).map(|k| v.at(k)).chain([rest]).collect();
        let u = self.lead(&Ser::new(v.lo.min(0), head, ALL))?;
        let from = 1.max(v.lo);
        let w = Ser::new(from, (from..from + v.c.len() as i64).map(|k| v.at(k)).collect(), v.end);
        let r = self.then(&w, &|k| Some(Frac::rat(Rat::frac(1, (1..=k as i64).try_fold(1i64, |p, j| p.checked_mul(j))?))))?;
        let r = r.scale(&hard(read::exp(&fixed, &self.conds))?)?.shift(k);
        Ok(Ser { u: (!u.is_zero()).then(|| Box::new(u)), ..r })
    }
    /// The first coefficient of something above 0, and the series divided by its first term
    fn first(&mut self, v: &Ser) -> Res<(Frac, Ser)> {
        let c = v.c[0].clone();
        if self.has_log(&c) {
            return Err(Stop::Hard);
        }
        let one = hard(Frac::int(1).div(&c))?;
        let w = Ser { u: None, ..v.clone() }.shift(-v.lo).scale(&one)?;
        Ok((c, Ser::new(1, (1..w.c.len() as i64).map(|k| w.at(k)).collect(), w.end)))
    }
    fn ln(&mut self, v: &Ser) -> Res<Ser> {
        let v = self.lead(v)?;
        if self.needs(&v)? <= 0 {
            return Err(Stop::Undefined);
        }
        let (c, w) = self.first(&v)?;
        let r = self.then(&w, &|k| Some(if k == 0 { Frac::int(0) } else { Frac::rat(Rat::frac(if k % 2 == 1 { 1 } else { -1 }, k as i64)) }))?;
        let log = Frac::sum(Sum::kernel(self.log)).scale(&Rat::int(v.lo));
        let r = self.sum(&r, &Ser::num(hard(read::ln(&c).and_then(|l| l.add(&log)))?))?;
        match &v.u {
            Some(u) => self.sum(&r, u),
            None => Ok(r),
        }
    }
    /// `v` to the power of a fraction. `odd` roots have values below 0 as well.
    fn power(&mut self, v: &Ser, e: Power, odd: bool) -> Res<Ser> {
        if e.d == 1 {
            let mut r = Ser::int(1);
            let (mut n, mut p) = (e.n.unsigned_abs(), v.clone());
            while n > 0 {
                if n & 1 == 1 {
                    r = self.mul(&r, &p)?;
                }
                n >>= 1;
                if n > 0 {
                    p = self.mul(&p, &p)?;
                }
            }
            return if e.n < 0 { self.div(&Ser::int(1), &r) } else { Ok(r) };
        }
        let v = self.lead(v)?;
        match if odd { self.side(&v)? } else { self.needs(&v)? } {
            0 if e.n > 0 => return Ok(v),
            1 => {}
            -1 if odd => {
                let r = self.power(&v.neg(), e, odd)?;
                return Ok(if e.n % 2 == 0 { r } else { r.neg() });
            }
            _ => return Err(Stop::Undefined),
        }
        let k = Power::int(v.lo).mul(e).filter(|k| k.n.abs() < FLAT);
        let k = hard(k)?;
        if k.d > 1 {
            return Err(Stop::Finer(k.d));
        }
        let (c, w) = self.first(&v)?;
        let r = self.then(&w, &|k| {
            Some(Frac::rat((0..k as i64).fold(Rat::ONE, |p, j| p.mul(&e.rat().sub(&Rat::int(j))).div(&Rat::int(j + 1)))))
        })?;
        let r = r.scale(&hard(read::power(&c, e, &self.conds))?)?.shift(k.n);
        let u = match &v.u {
            Some(u) => Some(Box::new(u.scale(&Frac::rat(e.rat()))?)),
            None => None,
        };
        Ok(Ser { u, ..r })
    }
    fn sine(&mut self, v: &Ser, cos: bool) -> Res<Ser> {
        if self.far(v)?.is_some() {
            // Somewhere between −1 and 1
            return Ok(Ser::below(0));
        }
        let (c, w) = self.split(v)?;
        let (a, b) = (hard(read::sine(&c, cos))?, hard(read::sine(&c, !cos))?);
        self.then(&w, &|k| {
            // sin, cos, −sin, −cos, or the same from cos on: cos, −sin, −cos, sin
            let f = if k % 2 == 0 { &a } else { &b };
            let minus = if cos { matches!(k % 4, 1 | 2) } else { k % 4 > 1 };
            let over = (1..=k as i64).try_fold(1i64, |p, j| p.checked_mul(j))?;
            Some(f.scale(&Rat::frac(if minus { -1 } else { 1 }, over)))
        })
    }
    /// arctan of something that vanishes
    fn small_arc(&mut self, z: &Ser) -> Res<Ser> {
        self.then(z, &|k| Some(if k % 2 == 0 { Frac::int(0) } else { Frac::rat(Rat::frac(if k % 4 == 1 { 1 } else { -1 }, k as i64)) }))
    }
    fn atan(&mut self, v: &Ser) -> Res<Ser> {
        if let Some(s) = self.far(v)? {
            // ±π/2 − arctan(1/v)
            let inv = self.div(&Ser::int(1), v)?;
            let inv = self.plain(&inv)?;
            if inv.lo < 1 {
                return Err(Stop::Hard);
            }
            let r = self.small_arc(&inv)?;
            return self.sum(&Ser::num(read::pi().scale(&Rat::frac(s.into(), 2))), &r.neg());
        }
        let (c, w) = self.split(v)?;
        // arctan(c + w) = arctan(c) + arctan(w / (1 + c (c + w)))
        let all = self.sum(&Ser::num(c.clone()), &w)?;
        let below = self.sum(&Ser::int(1), &all.scale(&c)?)?;
        let z = self.div(&w, &below)?;
        let r = self.small_arc(&z)?;
        let c = hard(self.reader().apply(Func::Atan, &[c]))?;
        self.sum(&Ser::num(c), &r)
    }
    fn asin(&mut self, v: &Ser) -> Res<Ser> {
        if self.far(v)?.is_some() {
            return Err(Stop::Undefined);
        }
        let (c, w) = self.split(v)?;
        let one = Ser::int(1);
        for end in [1, -1] {
            let d = hard(Frac::int(end).sub(&c))?;
            let s = self.sign(&d)?;
            if s == 0 {
                // arcsin(v) = π/2 − 2 arcsin(√((1 − v)/2))
                let half = w.scale(&Frac::rat(Rat::frac(-end, 2)))?;
                let r = self.power(&half, Power { n: 1, d: 2 }, false)?;
                let r = self.asin(&r)?;
                let turn = Ser::num(read::pi().scale(&Rat::frac(end, 2)));
                return self.sum(&turn, &r.scale(&Frac::int(-2 * end))?);
            }
            if s != end as i32 {
                return Err(Stop::Undefined);
            }
        }
        // arcsin(v) = arctan(v / √(1 − v²)), where the first number is known better as an arcsine
        let all = self.sum(&Ser::num(c.clone()), &w)?;
        let square = self.mul(&all, &all)?;
        let below = self.sum(&one, &square.neg())?;
        let r = self.power(&below, Power { n: 1, d: 2 }, false)?;
        let z = self.div(&all, &r)?;
        let r = self.atan(&z)?;
        let r = self.split(&r)?.1;
        let c = hard(self.reader().apply(Func::Asin, &[c]))?;
        self.sum(&Ser::num(c), &r)
    }
    fn step(&mut self, f: Func, v: &Ser) -> Res<Ser> {
        if self.far(v)?.is_some() {
            return self.add(v, &Ser::below(0));
        }
        let (c, w) = self.split(v)?;
        let half = if f == Func::Round { Rat::frac(1, 2) } else { Rat::ZERO };
        // Is it a place where the function jumps?
        let i = hard(c.interval())?.mid() - if f == Func::Round { 0.5 } else { 0.0 };
        if i.is_nan() || i.abs() > 1e15 {
            return Err(Stop::Hard);
        }
        let near = Rat::int(i.round() as i64).add(&half);
        let d = hard(c.sub(&Frac::rat(near.clone())))?;
        if self.sign(&d)? == 0 {
            // A little below or above, or on it
            let s = if w.is_zero() { 0 } else { self.side(&w)? };
            let by = near.add(&Rat::frac(s.into(), 4));
            return Ok(Ser::num(hard(self.reader().apply(f, &[Frac::rat(by)]))?));
        }
        Ok(Ser::num(hard(self.reader().apply(f, &[c]))?))
    }

    // ------------------------------------------------------------------ expressions

    fn reader(&self) -> Reader {
        Reader { conds: self.conds.clone(), nowhere: false }
    }
    fn has_x(&self, e: &Expr) -> bool {
        match e {
            e if e == self.x => true,
            Expr::Deg(a) | Expr::Neg(a) | Expr::Not(a) => self.has_x(a),
            Expr::Bin(_, a, b) => self.has_x(a) || self.has_x(b),
            Expr::Fn(_, v) | Expr::Cmd(_, _, v) => v.iter().any(|a| self.has_x(a)),
            _ => false,
        }
    }
    fn walk(&mut self, e: &Expr) -> Res<Ser> {
        hard(spend(10))?;
        if e == self.x {
            return Ok(self.at.clone());
        }
        if !self.has_x(e) {
            let mut r = self.reader();
            match r.read(e) {
                Some(c) => return Ok(Ser::num(c)),
                None if r.nowhere => return Err(Stop::Undefined),
                None => {}
            }
        }
        Ok(match e {
            Expr::Neg(a) => self.walk(a)?.neg(),
            Expr::Deg(a) => self.walk(a)?.scale(&read::pi().scale(&Rat::frac(1, 180)))?,
            Expr::Bin(o, a, b) => {
                let (u, v) = (self.walk(a)?, self.walk(b)?);
                match o {
                    '+' => self.add(&u, &v)?,
                    '-' => self.add(&u, &v.neg())?,
                    '*' => self.mul(&u, &v)?,
                    '/' => self.div(&u, &v)?,
                    '^' => {
                        // The exponent as a fraction
                        let fixed = if self.has_x(b) || v.u.is_some() || v.end != ALL || v.c.len() > 1 || v.lo < 0 { None } else { v.at(0).as_rat() };
                        if let Some(q) = fixed {
                            // 0⁰ is 1 here, as everywhere in the machine.
                            self.power(&u, hard(Power::of(&q))?, false)?
                        } else {
                            let u = self.lead(&u)?;
                            match self.needs(&u)? {
                                1 => {}
                                0 if self.side(&v)? > 0 => return Ok(u),
                                // (−1)^a has a value for some numbers a.
                                -1 if letters(b).iter().any(|l| l != self.x) => return Err(Stop::Hard),
                                _ => return Err(Stop::Undefined),
                            }
                            let l = self.ln(&u)?;
                            let p = self.mul(&v, &l)?;
                            self.exp(&p)?
                        }
                    }
                    _ => return Err(Stop::Hard),
                }
            }
            Expr::Fn(f, v) => {
                let v = v.iter().map(|a| self.walk(a)).collect::<Res<Vec<_>>>()?;
                self.apply(*f, &v)?
            }
            Expr::Cmd(Op::If, _, v) => {
                for p in v.chunks(2) {
                    match p {
                        [c, a] if self.holds(c)? => return self.walk(a),
                        [_, _] => {}
                        _ => return self.walk(&p[0]),
                    }
                }
                return Err(Stop::Undefined);
            }
            _ => return Err(Stop::Hard),
        })
    }
    fn apply(&mut self, f: Func, v: &[Ser]) -> Res<Ser> {
        let u = &v[0];
        let one = Ser::int(1);
        Ok(match f {
            Func::Sqrt => self.power(u, Power { n: 1, d: 2 }, false)?,
            Func::Cbrt => self.power(u, Power { n: 1, d: 3 }, true)?,
            Func::Root => {
                let n = hard(u.at(0).as_rat().and_then(|n| n.small()).filter(|n| (1..=100).contains(n)))?;
                self.power(&v[1], Power { n: 1, d: n }, n % 2 == 1)?
            }
            Func::Sin => self.sine(u, false)?,
            Func::Cos => self.sine(u, true)?,
            Func::Tan => {
                let (s, c) = (self.sine(u, false)?, self.sine(u, true)?);
                self.div(&s, &c)?
            }
            Func::Cot => {
                let (s, c) = (self.sine(u, false)?, self.sine(u, true)?);
                self.div(&c, &s)?
            }
            Func::Sec | Func::Csc => {
                let s = self.sine(u, f == Func::Sec)?;
                self.div(&one, &s)?
            }
            Func::Atan => self.atan(u)?,
            Func::Asin => self.asin(u)?,
            Func::Acos => {
                let r = self.asin(u)?;
                self.sum(&Ser::num(read::pi().scale(&Rat::frac(1, 2))), &r.neg())?
            }
            Func::Sinh | Func::Cosh | Func::Tanh => {
                let (a, b) = (self.exp(u)?, self.exp(&u.neg())?);
                let (s, c) = (self.add(&a, &b.neg())?, self.add(&a, &b)?);
                let half = Frac::rat(Rat::frac(1, 2));
                match f {
                    Func::Sinh => s.scale(&half)?,
                    Func::Cosh => c.scale(&half)?,
                    _ => self.div(&s, &c)?,
                }
            }
            Func::Exp => self.exp(u)?,
            Func::Ln => self.ln(u)?,
            Func::Log | Func::LogB => {
                let (a, b) = if f == Func::Log { (Ser::int(10), u) } else { (u.clone(), &v[1]) };
                let (a, b) = (self.ln(&a)?, self.ln(b)?);
                self.div(&b, &a)?
            }
            Func::Abs => if self.side(u)? < 0 { u.neg() } else { u.clone() },
            Func::Sign => Ser::int(self.side(u)?.into()),
            Func::Min | Func::Max => {
                let d = self.add(u, &v[1].neg())?;
                let below = self.side(&d)? < 0;
                v[usize::from(below != (f == Func::Min))].clone()
            }
            Func::Floor | Func::Ceil | Func::Round => self.step(f, u)?,
            Func::X | Func::Y | Func::Z => return Err(Stop::Hard),
        })
    }
    fn holds(&mut self, c: &Expr) -> Res<bool> {
        Ok(match c {
            Expr::Bool(b) => *b,
            Expr::Not(a) => !self.holds(a)?,
            Expr::Bin('∧', a, b) => self.holds(a)? && self.holds(b)?,
            Expr::Bin('∨', a, b) => self.holds(a)? || self.holds(b)?,
            Expr::Bin(o, a, b) => {
                let (a, b) = (self.walk(a)?, self.walk(b)?);
                let d = self.add(&a, &b.neg())?;
                let s = self.side(&d)?;
                match o {
                    '<' => s < 0,
                    '>' => s > 0,
                    '≤' => s <= 0,
                    '≥' => s >= 0,
                    '≡' => s == 0,
                    '≠' => s != 0,
                    _ => return Err(Stop::Hard),
                }
            }
            _ => return Err(Stop::Hard),
        })
    }
    /// The limit that the series shows
    fn limit(&mut self, v: &Ser) -> Res<Result<Frac, i32>> {
        if let Some(s) = self.far(v)? {
            return Ok(Err(s));
        }
        if v.u.is_some() {
            return Ok(Ok(Frac::int(0)));
        }
        let v = self.plain(v)?;
        if v.end <= 0 {
            return Err(Stop::More);
        }
        let c = v.at(0);
        if !self.has_log(&c) {
            return Ok(Ok(c));
        }
        let (Some((i, a)), Some((j, b))) = (self.top(&c.n)?, self.top(&c.d)?) else { return Ok(Ok(Frac::int(0))) };
        Ok(Ok(if i < j { Frac::int(0) } else { hard(Frac::new(a, b))? }))
    }
}

/// The limit of `f`, and what was taken as not 0 on the way
fn find(f: &Expr, x: &Expr, to: &To) -> Res<(Result<Frac, i32>, Vec<Sum>)> {
    from_side(x, to, |w| {
        let v = w.walk(f)?;
        w.limit(&v)
    })
}
/// Something that series tell, with as many terms as that needs, and what was taken as not 0
fn from_side<T>(x: &Expr, to: &To, mut ask: impl FnMut(&mut Walk) -> Res<T>) -> Res<(T, Vec<Sum>)> {
    let log = number_of(Kernel::Letter("\u{1}".into()));
    let (mut n, mut m) = (1, 1);
    let place = match to {
        To::Beside(a, _) => Some(hard(Reader::default().read(a))?),
        To::Far(_) => None,
    };
    loop {
        let mut assumed = vec![];
        let at = match (to, &place) {
            (To::Beside(_, dir), Some(a)) => {
                let mut c = vec![Frac::int(0); m as usize + 1];
                (c[0], c[m as usize]) = (a.clone(), Frac::int((*dir).into()));
                Ser::new(0, c, ALL)
            }
            (To::Far(dir), _) | (To::Beside(_, dir), _) => Ser::new(-m, vec![Frac::int((*dir).into())], ALL),
        };
        let mut w = Walk { log, n: n.max(m as usize + 1), m, x, at, assumed: &mut assumed, conds: vec![] };
        let r = ask(&mut w);
        let m0 = w.m;
        match r {
            Err(Stop::More) if n < 32 => n *= 2,
            Err(Stop::Finer(q)) if m0 * q <= FINEST => m *= q,
            Err(Stop::More | Stop::Finer(_)) => return Err(Stop::Hard),
            r => return Ok((r?, assumed)),
        }
    }
}

/// The limit of `f` where `x` goes to a place. None if no way to find it is known.
pub fn limit(f: &Expr, x: &Expr, to: &To) -> Option<End> {
    within_cases(f, x, to, 0).or_else(|| waves(f, x, to).then_some(End::Waves))
}
/// Is there surely no limit, because of a sine of something that grows beyond all bounds? If u does that without a jump, it
/// is θ, θ + 2π, θ + 4π … at places that come closer and closer. There, sin(u) is always sin(θ), and what the function does
/// on these places can be found out for every θ. If it is not the same for two of them, there is no limit.
fn waves(f: &Expr, x: &Expr, to: &To) -> bool {
    // The piece that counts here
    if let Expr::Cmd(Op::If, _, v) = f {
        let piece = alone(|| from_side(x, to, |w| {
            for (i, p) in v.chunks(2).enumerate() {
                if p.len() < 2 || w.holds(&p[0])? {
                    return Ok(Some(2 * i + p.len() - 1));
                }
            }
            Ok(None)
        }));
        return matches!(piece, Ok((Some(i), a)) if a.is_empty() && waves(&v[i], x, to));
    }
    let is_wave = |g: &Func| matches!(g, Func::Sin | Func::Cos | Func::Tan | Func::Cot | Func::Sec | Func::Csc);
    let mut inner: Vec<Expr> = vec![];
    let mut steps = false;
    change(f, &mut |e| {
        match e {
            Expr::Fn(g, v) if is_wave(g) && letters(&v[0]).contains(x) && !inner.contains(&v[0]) => {
                if alone(|| from_side(x, to, |w| {
                    let v = w.walk(&v[0])?;
                    w.far(&v)
                })).is_ok_and(|r| r.0.is_some() && r.1.is_empty())
                {
                    inner.push(v[0].clone());
                }
            }
            // These can jump over places.
            Expr::Fn(Func::Floor | Func::Ceil | Func::Round | Func::Sign, _) | Expr::Cmd(..) => steps = true,
            _ => {}
        }
        None
    });
    let Some(first) = inner.first().filter(|_| !steps && inner.len() < 6) else { return false };
    // Each of them as q u + c with the first one, u, and a fraction q
    let parts = alone(|| {
        let mut r = Reader::default();
        let u = r.read(first)?;
        inner.iter().map(|e| {
            let v = r.read(e)?;
            // The part of v / u that is no fraction is c / u.
            let q = number(&with(e, x, &Expr::Num(1e6)))?.mid() / number(&with(first, x, &Expr::Num(1e6)))?.mid();
            let near = (1..=12).map(|d| (((q * f64::from(d)).round()) as i64, i64::from(d))).find(|(n, d)| (*n as f64 / *d as f64 - q).abs() < 1e-4);
            let mut list: Vec<Rat> = near.map(|(n, d)| Rat::frac(n, d)).into_iter().collect();
            list.push(Rat::ONE);
            list.into_iter().find_map(|q| {
                let c = v.sub(&u.scale(&q))?;
                c.is_fixed().then(|| (q, super::write::Writer(&[]).frac(&c)))
            })
        }).collect::<Option<Vec<_>>>()
    });
    let Some(parts) = parts else { return false };
    let whole = parts.iter().fold(1i64, |m, (q, _)| m * q.d.small().unwrap_or(1).max(1) / super::int::Int::of(m).gcd(&q.d).small().unwrap_or(1).max(1));
    let mut ends: Vec<End> = vec![];
    for t in [(0, 1), (1, 1), (1, 2), (3, 2), (1, 3), (1, 4)] {
        // u / whole is t π, t π + 2π …
        let put = change(f, &mut |e| match e {
            Expr::Fn(g, v) if is_wave(g) => inner.iter().position(|i| *i == v[0]).map(|i| {
                let turn = Rat::frac(t.0 * whole, t.1).mul(&parts[i].0);
                let angle = Expr::Bin('+', Box::new(Expr::Bin('*', Box::new(super::write::rat(&turn)), Box::new(Expr::Pi))), Box::new(parts[i].1.clone()));
                Expr::Fn(*g, vec![angle])
            }),
            _ => None,
        });
        match within_cases(&put, x, to, 0) {
            Some(End::Nothing) | None => {}
            Some(e) => {
                if ends.iter().any(|o| differ(o, &e)) {
                    return true;
                }
                ends.push(e);
            }
        }
    }
    false
}
/// The formula for all even n, or for all odd ones, if n is a whole number: (−2)ⁿ is 2ⁿ or −2ⁿ, and cos(n π) is 1 or −1.
/// None if there is nothing of that kind in it.
pub fn of_parity(f: &Expr, n: &Expr, odd: bool) -> Option<Expr> {
    let mut any = false;
    // u = k n + c with a whole number k, where the unit is 1 or π
    let line = |u: &Expr, turns: bool| alone(|| {
        let unit = if turns { read::pi() } else { Frac::int(1) };
        let u = Reader::default().read(u)?;
        let k = number_of(match n {
            Expr::Var(i) => Kernel::Var(*i),
            Expr::Letter(c) => Kernel::Letter((**c).into()),
            _ => return None,
        });
        let v = u.div(&unit)?;
        let v = if v.d.is_fixed() { v.n.along(k).into_iter().map(|(e, a)| Some((e, Frac::new(a, v.d.clone())?))).collect::<Option<Vec<_>>>()? } else { return None };
        let (a, c) = match &v[..] {
            [(z, c), (Power::ONE, a)] if z.n == 0 => (a.clone(), c.clone()),
            [(Power::ONE, a)] => (a.clone(), Frac::int(0)),
            _ => return None,
        };
        (!super::zeros::depends(&c, k)).then_some(())?;
        let a = a.as_rat().filter(|a| a.is_whole())?;
        let minus = odd && !a.n.is_even();
        Some((minus, super::write::Writer(&[]).frac(&c.mul(&unit)?), c.as_rat()))
    });
    let e = change(f, &mut |e| match e {
        Expr::Bin('^', b, u) if !letters(b).contains(n) && letters(u).contains(n) => {
            let below = alone(|| {
                let b = Reader::default().read(b)?;
                Some(b.is_fixed() && sign_of(&b)? < 0)
            }) == Some(true);
            let (minus, _, c) = line(u, false).filter(|_| below)?;
            let c = c.filter(|c| c.is_whole())?;
            any = true;
            let size = Expr::Bin('^', Box::new(Expr::Neg(b.clone())), u.clone());
            Some(if minus == c.n.is_even() { Expr::Neg(Box::new(size)) } else { size })
        }
        Expr::Fn(g @ (Func::Sin | Func::Cos | Func::Tan | Func::Cot), v) if letters(&v[0]).contains(n) => {
            let (minus, c, _) = line(&v[0], true)?;
            any = true;
            let r = Expr::Fn(*g, vec![c]);
            Some(if minus && matches!(g, Func::Sin | Func::Cos) { Expr::Neg(Box::new(r)) } else { r })
        }
        _ => None,
    });
    any.then_some(e)
}
/// Are two limits surely not the same?
pub fn differ(a: &End, b: &End) -> bool {
    match (a, b) {
        (End::At(a), End::At(b)) => alone(|| {
            let mut r = Reader::default();
            let d = r.read(a)?.sub(&r.read(b)?)?;
            Some(d.is_fixed() && sign_of(&d)? != 0)
        }) == Some(true),
        (End::At(_) | End::Far(_), End::At(_) | End::Far(_)) => a != b,
        _ => false,
    }
}
fn within_cases(f: &Expr, x: &Expr, to: &To, depth: usize) -> Option<End> {
    let write = |s: &Sum| super::write::Writer(&[]).sum(s);
    let run = |f: &Expr| alone(|| match find(f, x, to) {
        Ok((v, assumed)) => {
            let end = match v {
                Ok(v) => End::At(super::write::Writer(&[]).frac(&v)),
                Err(s) => End::Far(s),
            };
            Some((end, assumed.iter().map(write).collect::<Vec<_>>()))
        }
        Err(Stop::Undefined) => Some((End::Nothing, vec![])),
        Err(_) => None,
    });
    let (end, assumed) = run(f).or_else(|| {
        // In its normal form, parts that are the same have gone: (eˣ + 1)² − e²ˣ
        let (g, above) = alone(|| {
            let mut r = Reader::default();
            let v = r.read(f)?;
            let above = r.conds.iter().filter_map(|c| match c {
                Cond::NonZero(_) => None,
                Cond::NonNeg(s) => Some((write(s), 0)),
                Cond::Pos(s) => Some((write(s), 1)),
                Cond::Power(b, _) => Some((super::write::Writer(&[]).frac(b), 1)),
            }).collect::<Vec<_>>();
            Some((super::write::Writer(&[]).frac(&v), above))
        })?;
        // It can have more values: 0 · √(sin(x)) has none again and again.
        let fits = || alone(|| from_side(x, to, |w| {
            for (e, least) in &above {
                if !w.has_x(e) {
                    continue;
                }
                let v = w.walk(e)?;
                if w.needs(&v)? < *least {
                    return Ok(false);
                }
            }
            Ok(true)
        })).is_ok_and(|r| r.0);
        // Or less: x^a is e^(a ln x) there.
        if g == *f || !fits() { None } else { run(&g).filter(|r| r.0 != End::Nothing) }
    })?;
    let mut list = vec![];
    for s in &assumed {
        for r in alone(|| roots(s))? {
            if !list.contains(&r) {
                list.push(r);
            }
        }
    }
    // sin(a x)/(a x) goes to 1 for a ≠ 0, and has no value at all for a = 0. But (a x² + x)/(b x) goes to 1/b,
    // and (a x² + x)/(b x² + x) to a/b only if b is not 0.
    let mut conds: Vec<Expr> = vec![];
    let fits = list.iter().all(|(l, r)| {
        let put = |e: &Expr| with(e, l, r);
        let none = |e: &Expr| alone(|| {
            let mut r = Reader::default();
            r.read(e).is_none() && r.nowhere
        });
        let there = match to {
            To::Beside(a, dir) => To::Beside(put(a), *dir),
            t => t.clone(),
        };
        if depth > 1 {
            return false;
        }
        let g = put(f);
        let old = if let End::At(v) = &end { End::At(put(v)) } else { end.clone() };
        // 1/a says by itself that a is not 0.
        if matches!(&old, End::At(v) if none(v)) {
            return true;
        }
        match if none(&g) { Some(End::Nothing) } else { within_cases(&g, x, &there, depth + 1) } {
            Some(End::Nothing) => conds.push(Expr::Bin('≠', Box::new(l.clone()), Box::new(r.clone()))),
            Some(e) => return is_same(&e, &old),
            None => return false,
        }
        true
    });
    if !fits {
        return None;
    }
    Some(match (end, conds.into_iter().reduce(|a, b| Expr::Bin('∧', Box::new(a), Box::new(b)))) {
        (End::At(e), Some(c)) => End::At(Expr::Cmd(Op::If, crate::ops::Kind::Formula, vec![c, e])),
        (end, _) => end,
    })
}
/// The values of single letters for which a formula is 0: a and b for a b, and a = 2b for a − 2b. None if they are not that simple.
fn roots(e: &Expr) -> Option<Vec<(Expr, Expr)>> {
    let mut out = vec![];
    for (g, _) in factors(&Reader::default().read(e)?.n)?.1 {
        if g.is_fixed() || matches!(surely(&g, &[]), Sign::Pos | Sign::Neg) {
            continue;
        }
        let one = |k: &K| {
            let name = super::simplify::name(*k);
            let v = g.along(*k);
            let [(z, b), (Power::ONE, a)] = &v[..] else {
                return if let [(Power::ONE, a)] = &v[..] && a.is_fixed() { Some((name, Expr::Num(0.0))) } else { None };
            };
            let plain = z.n == 0 && a.is_fixed() && !b.kernels().iter().any(|j| super::zeros::has(*j, *k));
            plain.then(|| Some((name, super::write::Writer(&[]).frac(&Frac::new(b.neg(), a.clone())?))))?
        };
        out.push(g.kernels().iter().filter(|k| matches!(&*kernel(**k), Kernel::Var(_) | Kernel::Letter(_))).find_map(one)?);
    }
    Some(out)
}
/// Are two limits the same?
pub fn is_same(a: &End, b: &End) -> bool {
    match (a, b) {
        (End::At(a), End::At(b)) => {
            a == b || alone(|| {
                let mut r = Reader::default();
                Some(super::deep::same(&r.read(a)?, &r.read(b)?))
            }) == Some(true)
        }
        (a, b) => a == b,
    }
}

/// What the engine for graphs finds, without any letters but x
pub fn seen(f: &Expr, to: &To) -> Option<Side> {
    let f = Fun::new(f, &Nobody);
    Some(look(&f.tape, place(to)?))
}
fn place(to: &To) -> Option<Place> {
    Some(match to {
        To::Far(dir) => Place::Far(*dir),
        To::Beside(a, dir) => {
            let q = alone(|| Some(Reader::default().read(a)?.as_rat()?.q())).unwrap_or(Q::NONE);
            let i = if q.known() { q.interval() } else { number(a)? };
            Place::Beside(Point { i, q }, *dir)
        }
    })
}
/// All values that a formula without letters can have, as far as they are known
pub fn number(e: &Expr) -> Option<I> {
    Fun::new(e, &Nobody).on(Point::frac(Q::ZERO), 0).map(|v| v.0).filter(|i| i.is_finite())
}

/// Does the engine say the same? None if it does not know.
pub fn confirmed(f: &Expr, x: &Expr, to: &To, end: &End) -> Option<bool> {
    let mut names = letters(f);
    if let To::Beside(a, _) = to {
        names.extend(letters(a));
    }
    names.retain(|n| n != x);
    names.dedup();
    let mut c = Chance(0x9e37_79b9_7f4a_7c15);
    let mut good = 0;
    for _ in 0..if names.is_empty() { 1 } else { 24 } {
        if good > 5 {
            break;
        }
        let v: Vec<Expr> = names.iter().map(|_| Expr::Big(std::sync::Arc::new(Rat::frac((c.next(40) as i64 + 1) * if c.next(3) == 0 { -1 } else { 1 }, [7, 8, 11][c.next(3) as usize])))).collect();
        let put = |e: &Expr| change(e, &mut |e| if e == x { Some(Expr::Var(0)) } else { names.iter().position(|n| n == e).map(|i| v[i].clone()) });
        let there = match to {
            To::Beside(a, dir) => To::Beside(put(a), *dir),
            t => t.clone(),
        };
        let r = match end {
            End::At(e) => agrees(&put(f), &there, &End::At(put(e))),
            e => agrees(&put(f), &there, e),
        };
        // The answer is only about letters for which there are values: a > 0 in aˣ.
        let r = r.filter(|_| names.is_empty() || matches!(end, End::Nothing) || seen(&put(f), &there).is_some_and(|s| s.lim != Lim::Undefined));
        match r {
            Some(false) => return Some(false),
            Some(true) => good += 1,
            None => {}
        }
    }
    (good > if names.is_empty() { 0 } else { 1 }).then_some(true)
}
fn agrees(f: &Expr, to: &To, end: &End) -> Option<bool> {
    let s = seen(f, to)?;
    let v = match end {
        // There is no such number for these letters, like √a for a < 0.
        End::At(e) => Some(number(e)?),
        _ => None,
    };
    let r = match (end, s.lim) {
        // The engine only sees that it finds none.
        (End::Waves, l) => return Some(!(s.sure && matches!(l, Lim::At(_) | Lim::Pole(_)))),
        (_, Lim::Unknown) => None,
        (End::At(_), Lim::At(i)) => Some(!v?.and(i).is_empty()),
        (End::Far(a), Lim::Pole(b)) => Some(*a == b),
        (End::Nothing, Lim::Undefined) => Some(true),
        _ => Some(false),
    };
    match r {
        Some(true) => r,
        Some(false) if s.sure => r,
        _ => nearer(f, to, end, v),
    }
}
/// Do the values at many places go to a limit that nobody has proven? For √(⌈cos(x)⌉/2), some places in a row say it is √½.
pub fn likely(f: &Expr, to: &To, lim: Lim) -> bool {
    let (f, mut c) = (Fun::new(f, &Nobody), Chance(0x2545_f491_4f6c_dd1d));
    let mut lost = false;
    let mut at = |k: f64| {
        let d = 10f64.powf(k + c.next(1 << 20) as f64 / f64::from(1 << 20));
        let x = match place(to)? {
            Place::Beside(p, dir) => p.i.mid() + f64::from(dir) / d,
            _ => if *to == To::Far(-1) { -d } else { d },
        };
        let v = f.on(Point::at(x), 0).map(|v| v.0);
        // There is a value, but none of its digits are known.
        lost |= v.is_none() && f.plain(I::at(x)).is_some();
        v
    };
    // How far away it surely is, or how large: the best and the worst of 24 places
    let mut row = |k: f64| {
        let mut r = (f64::INFINITY, 0.0f64);
        for _ in 0..24 {
            let v = at(k)?;
            let v = match lim {
                Lim::At(l) => v.sub(l),
                Lim::Pole(s) if v.sign() == s => v,
                _ => return None,
            };
            r = (r.0.min(v.mag()), r.1.max(v.mig()));
        }
        Some(r)
    };
    let (Some(a), Some(b), Some(c)) = (row(2.0), row(5.0), row(8.0)) else { return false };
    // x^0.1 − 100 is negative up to 10^20.
    let distant = [30.0, 100.0, 200.0].into_iter().filter(|_| is_wide(to)).filter_map(&mut row).all(|r| match lim {
        Lim::At(l) => r.1 <= c.1 + 1e-9 * (1.0 + l.mag()),
        _ => r.0 >= c.1,
    });
    // x (cos(10⁻⁹) − 1) is close to 0 up to 10^15, but from there on nothing is known.
    distant && !lost && match lim {
        // 1/ln(x) is among the slowest: 1/6, 1/13, 1/20.
        Lim::At(l) => c.1 <= 1e-9 * (1.0 + l.mag()) || c.1 <= 0.2 * (1.0 + l.mag()) && c.1 < 0.75 * b.1 && b.1 < 0.6 * a.1,
        _ => c.0 > b.1 && b.0 > a.1,
    }
}
/// Can numbers of the machine be 10^±200 away from it, or as close to it?
fn is_wide(to: &To) -> bool {
    match to {
        To::Far(_) => true,
        To::Beside(a, _) => *a == Expr::Num(0.0),
    }
}
/// Do the values come closer and closer to the limit? This is no proof, but algebra has one, and only a mistake is looked for.
fn nearer(f: &Expr, to: &To, end: &End, limit: Option<I>) -> Option<bool> {
    let f = Fun::new(f, &Nobody);
    let at = |k: f64| {
        let d = 10f64.powf(k);
        let x = match (to, place(to)?) {
            (_, Place::Beside(p, dir)) => p.i.mid() + f64::from(dir) / d,
            (To::Far(dir), _) => f64::from(*dir) * d,
            _ => return None,
        };
        let v = f.on(Point::at(x), 0)?.0;
        match (end, limit) {
            (End::Far(s), _) => (v.sign() == *s).then(|| 1.0 / v.mig()),
            (_, Some(l)) => Some(v.sub(l).mag()),
            _ => None,
        }
    };
    let gaps: Vec<f64> = (1..=8).map(f64::from).filter_map(at).collect();
    let (first, last) = (gaps.first()?, gaps.iter().copied().fold(f64::INFINITY, f64::min));
    let falls = gaps.windows(2).filter(|w| w[1] < w[0]).count();
    if gaps.len() > 3 && (last < 1e-4 || falls + 1 >= gaps.len() && last < 0.6 * first) {
        return Some(true);
    }
    // (∛x − 1/1000)/x is positive up to 10^-9.
    let falls = |v: &[f64]| v.len() > 2 && v.windows(2).all(|w| w[1] <= w[0]) && v.last() < Some(&1e-4);
    let far: Vec<Option<f64>> = [16.0, 32.0, 64.0, 128.0, 256.0].into_iter().filter(|_| is_wide(to)).map(at).skip_while(|v| v.is_none()).collect();
    if far.into_iter().collect::<Option<Vec<f64>>>().is_some_and(|v| falls(&v)) {
        return Some(true);
    }
    // xˣ/x is too large for a number of the machine from 150 on.
    let near: Vec<f64> = (1..=40).map(|k| f64::from(k) / 8.0).map_while(at).collect();
    (near.len() > 7 && falls(&near[near.len() / 2..])).then_some(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Doc;
    use crate::expr::{Stmt, parse};

    fn show(src: &str, to: &str) -> String {
        let d = Doc::new();
        let read = |s: &str| match parse(&format!("Simplify({s})"), &d) {
            Ok((_, Stmt::Expr(Expr::Cmd(_, _, v)) | Stmt::Function(_, Expr::Cmd(_, _, v)))) => v[0].clone(),
            e => panic!("{s}: {e:?}"),
        };
        let to = match to {
            "oo" => To::Far(1),
            "-oo" => To::Far(-1),
            t if t.ends_with('-') => To::Beside(read(&t[..t.len() - 1]), -1),
            t => To::Beside(read(t.trim_end_matches('+')), 1),
        };
        match limit(&read(src), &Expr::Var(0), &to) {
            Some(End::At(e)) => super::super::command::simple(&e, &d),
            Some(End::Far(1)) => "∞".into(),
            Some(End::Far(_)) => "−∞".into(),
            Some(End::Nothing) => "?".into(),
            Some(End::Waves) => "waves".into(),
            None => "hard".into(),
        }
    }
    #[test]
    fn exact_limits() {
        let mut bad = vec![];
        for (f, a, want) in [
            ("sin(x)/x", "0", "1"), ("(x^2-1)/(x-1)", "1", "2"), ("(1+1/x)^x", "oo", "e"), ("(1-cos(x))/x^2", "0", "1/2"),
            ("sqrt(x^2+x)-x", "oo", "1/2"), ("sqrt(x^2+x)+x", "-oo", "−1/2"), ("(sqrt(x+3)-2)/(x-1)", "1", "1/4"), ("(2x+1)/(x-3)", "3+", "∞"),
            ("(2x+1)/(x-3)", "3-", "−∞"), ("x ln(x)", "0", "0"), ("ln(x)/x", "oo", "0"), ("x^x", "0", "1"), ("(2^x-3^x)/(2^x+3^x)", "oo", "−1"),
            ("(2^x-3^x)/x", "0", "ln(2/3)"), ("(e^x-1)/x", "0", "1"), ("(x^2-2)/(x-sqrt(2))", "sqrt(2)", "2√2"), ("sin(pi x)/(x-1)", "1", "−π"),
            ("tan(x)", "pi/2-", "∞"), ("tan(x)", "pi/2+", "−∞"), ("(cbrt(x)-2)/(x-8)", "8", "1/12"), ("atan(x)", "-oo", "−π/2"), ("x sin(1/x)", "oo", "1"),
            ("(2x+sin(x))/(3x+cos(x))", "oo", "2/3"), ("(tan(x)-sin(x))/x^3", "0", "1/2"), ("(1+2x)^(1/x)", "0", "e²"), ("(cos(x))^(1/x^2)", "0", "e^(−1/2)"),
            ("ln(1+x)/x", "0", "1"), ("sqrt(x)", "0-", "?"), ("sqrt(x)", "0", "0"), ("acos(x)/sqrt(1-x)", "1-", "√2"), ("asin(x)", "1-", "π/2"),
            ("floor(x)", "2-", "1"), ("floor(x)", "2", "2"), ("abs(x)/x", "0-", "−1"), ("x^2 e^(-x)", "oo", "0"), ("e^x/x^5", "oo", "∞"), ("e^(1/x)", "0-", "0"),
            ("e^(1/x)", "0+", "∞"), ("(e^x+1)^2-e^(2x)", "oo", "∞"), ("ln(e^x+x)-x", "oo", "0"), ("(3^(x+1)+4^x)/(2*4^x-5)", "oo", "1/2"),
            ("sin(a x)/x", "0", "a"), ("(x^2-a^2)/(x-a)", "a", "2a"), ("(e^(a x)-1)/x", "0", "a"), ("sqrt(4x^2-x+1)/(x+3)", "-oo", "−2"),
            ("cbrt(x^3+3x^2)-sqrt(x^2-2x)", "oo", "2"), ("sin(x)", "oo", "waves"), ("sin(1/x)", "0", "waves"), ("x sin(x)", "oo", "waves"), ("cos(x)^2+sin(x)^2", "oo", "hard"), ("sin(x)^2+cos(x)", "oo", "waves"), ("sin(2x)/sin(x)", "oo", "waves"), ("sin(x)+sin(x sqrt(2))", "oo", "hard"), ("sin(sqrt(x^2+1))", "-oo", "waves"), ("sin(x+1)-sin(x)", "oo", "waves"), ("tan(x)", "oo", "waves"), ("(x+sin(x))/x", "oo", "1"), ("sin(x/2)+cos(3x)", "-oo", "waves"), ("tanh(x)", "oo", "1"), ("1/ln(x)", "0", "0"), ("ln(x)^3/sqrt(x)", "oo", "0"),
            ("(x-sin(x))/x^3", "0", "1/6"), ("(log(2, x)-1)/(x-2)", "2", "1/(2ln(2))"), ("If(x<1, x^2, 3x)", "1-", "1"), ("If(x<1, x^2, 3x)", "1+", "3"),
            ("(1-cos(x)cos(2x))/x^2", "0", "5/2"), ("(sqrt(2)-2cos(x))/sin(x-pi/4)", "pi/4", "√2"), ("x(sqrt(x^2+1)-x)", "oo", "1/2"), ("x^sqrt(2)/x", "oo", "∞"),
            ("sin(a x)/(a x)", "0", "1, a ≠ 0"), ("e^x-exp(x)", "oo", "0"), ("x(e^x-exp(x))+2", "oo", "2"), ("x^a", "-1", "hard"),
            ("x^sqrt(2)/x", "oo", "∞"), ("x^sqrt(2)/x^2", "oo", "0"), ("(x^sqrt(2)+x)/x^sqrt(2)", "oo", "1"), ("(x^sqrt(2)+x)/x^sqrt(3)", "oo", "0"),
            ("x^sqrt(2) x^(1-sqrt(2))/(x+1)", "oo", "1"), ("(x^2+x/2)/2^ln(x)", "oo", "∞"), ("e^(2log(x))/x", "0+", "∞"), ("e^(2log(x))", "0+", "0"),
            ("(x+x^sqrt(2))^sqrt(2)/x^2", "oo", "1"), ("sin(x^sqrt(2))/x^sqrt(2)", "0+", "hard"), ("x^pi ln(x)", "0+", "0"), ("x^pi e^(-x)", "oo", "0"), ("(x^pi-x^3)/x^e", "oo", "∞"),
            ("(x^x+x)/4^x", "oo", "∞"), ("0 sqrt(sin(x))", "oo", "hard"), ("sqrt(sin(x))^2/x", "oo", "hard"), ("0 sqrt(sin(x))", "0+", "0"), ("0 ln(x)", "0+", "0"),
            ("(sqrt(x)+1)^2-2sqrt(x)-x", "oo", "1"), ("a^2 x", "oo", "hard"), ("(x-2/3)(-a^2)^x", "oo", "?"), ("x/(a^2+x^2)", "0", "hard"), ("a^2/(a^2+x^2)", "0", "hard"), ("5x/x^a", "-1-", "hard"), ("x^log(6/a)", "-oo", "hard"), ("sin(a x)/sin(b x)", "0", "a/b"), ("(a x^2+x)/(b x^2+x)", "0", "1"), ("(a x^2+x)/(b x+x^2)", "0", "1/b"), ("(a x^2+b x)/(b x+x^2)", "0", "hard"), ("a x", "oo", "hard"),
            ("(a x+1)/(b x+2)", "oo", "a/b"), ("(1+a/x)^x", "oo", "e^a"), ("(a^x-1)/x", "0", "ln(a)"), ("sqrt(x^2+a x)-x", "oo", "a/2"),
            ("(x^0.01-0.001)/x", "0+", "−∞"), ("x-1000x^0.99", "oo", "∞"), ("(x^0.999-1)/(x^0.001-1)", "1", "999"), ("(x+1)^0.99-x^0.99", "oo", "0"),
        ] {
            let r = show(f, a);
            if r != want {
                bad.push(format!("{f} at {a}: {r}, not {want}"));
            }
        }
        assert!(bad.is_empty(), "\n{}", bad.join("\n"));
    }
}
