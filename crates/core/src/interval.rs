//! Intervals that surely contain the exact result of a calculation: every lower end is rounded
//! down and every upper end is rounded up. Proofs about graphs, zeros and areas build on this.

use crate::rational::Q;
use crate::math::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct I {
    pub lo: f64,
    pub hi: f64,
}

/// Every number
pub const ALL: I = I { lo: f64::NEG_INFINITY, hi: f64::INFINITY };
/// No number at all
pub const NONE: I = I { lo: f64::INFINITY, hi: f64::NEG_INFINITY };
pub const ZERO: I = I { lo: 0.0, hi: 0.0 };
pub const ONE: I = I { lo: 1.0, hi: 1.0 };
/// The machine's π is a little too small.
pub const PI_I: I = I { lo: PI, hi: 3.141_592_653_589_793_6 };
/// So is its e.
pub const E_I: I = I { lo: std::f64::consts::E, hi: 2.718_281_828_459_045_5 };

/// Rounding error of a sum. It is a number of the machine itself.
fn sum_err(a: f64, b: f64, s: f64) -> f64 {
    let t = s - a;
    (a - (s - t)) + (b - t)
}
/// Rounding error of a product, by splitting both numbers in halves (Dekker)
fn mul_err(a: f64, b: f64, p: f64) -> f64 {
    let split = |x: f64| {
        let t = 134_217_729.0 * x;
        let h = t - (t - x);
        (h, x - h)
    };
    let ((ah, al), (bh, bl)) = (split(a), split(b));
    al * bl - (((p - ah * bh) - al * bh) - ah * bl)
}
/// `v` is the rounded result and `e` its error. Without an error nothing is widened.
fn dn(v: f64, e: f64) -> f64 {
    if e >= 0.0 { v } else { v.next_down() }
}
fn up(v: f64, e: f64) -> f64 {
    if e <= 0.0 { v } else { v.next_up() }
}
/// The next number of the machine below, or above, for numbers other than 0 that are not among the largest or smallest ones
#[inline(always)]
fn step(v: f64, low: bool) -> f64 {
    let b = v.to_bits();
    f64::from_bits(if (v > 0.0) == low { b - 1 } else { b + 1 })
}
/// The end of the machine's numbers, for a result that is too large only because of its size
fn large(v: f64, low: bool) -> f64 {
    if (v > 0.0) == low { f64::MAX.copysign(v) } else { v }
}
#[inline(always)]
fn sum(a: f64, b: f64, low: bool) -> f64 {
    let s = a + b;
    if s.abs() < 1e300 && a.abs() < 1e300 {
        // A sum that is 0 has no error.
        let e = sum_err(a, b, s);
        return if e == 0.0 || (e > 0.0) == low { s } else { step(s, low) };
    }
    sum_slow(a, b, low)
}
#[cold]
fn sum_slow(a: f64, b: f64, low: bool) -> f64 {
    let s = a + b;
    if s.is_nan() {
        return if low { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    if s.is_infinite() {
        return if a.is_finite() && b.is_finite() { large(s, low) } else { s };
    }
    let e = sum_err(a, b, s);
    if low { dn(s, e) } else { up(s, e) }
}
/// Are the numbers in the range in which [`mul_err`] is exact?
fn safe(a: f64, b: f64, p: f64) -> bool {
    p.abs() > 1e-240 && p.abs() < 1e300 && a.abs() < 1e290 && b.abs() < 1e290
}
#[inline(always)]
fn mul(a: f64, b: f64, low: bool) -> f64 {
    let p = a * b;
    if safe(a, b, p) {
        let e = mul_err(a, b, p);
        return if e == 0.0 || (e > 0.0) == low { p } else { step(p, low) };
    }
    mul_slow(a, b, low)
}
fn mul_slow(a: f64, b: f64, low: bool) -> f64 {
    // Also 0 · ∞: the end is not reached, products with it are 0.
    if a == 0.0 || b == 0.0 {
        return 0.0;
    }
    let p = a * b;
    if p.is_infinite() {
        return if a.is_finite() && b.is_finite() { large(p, low) } else { p };
    }
    signed(a, b, if low { p.next_down() } else { p.next_up() })
}
/// A quotient of numbers other than 0
#[inline(always)]
fn quotient(a: f64, b: f64, low: bool) -> f64 {
    let v = a / b;
    // Exact if multiplying gives the dividend back. A quotient can be 0 only because it is too small for the machine.
    if safe(v, b, a) && v.abs() > 1e-290 {
        return if v * b == a && mul_err(v, b, a) == 0.0 { v } else { step(v, low) };
    }
    if v.is_infinite() {
        return if a.is_finite() { large(v, low) } else { v };
    }
    signed(a, b, if low { v.next_down() } else { v.next_up() })
}
/// Rounding never takes a product or quotient to the other side of 0.
fn signed(a: f64, b: f64, v: f64) -> f64 {
    if (a > 0.0) == (b > 0.0) { v.max(0.0) } else { v.min(0.0) }
}
/// Widens by `n` units in the last place.
fn wide(lo: f64, hi: f64, n: u32) -> I {
    I { lo: (0..n).fold(lo, |v, _| v.next_down()), hi: (0..n).fold(hi, |v, _| v.next_up()) }
}
/// Units in the last place that `sin`, `exp`, `ln`, `pow` … may be wrong. Measured in WebAssembly: 0.87
const ULP: u32 = 2;
/// The same for `sinh`, `cosh` and `tanh`. Measured: 1.95
const ULP_H: u32 = 4;

#[allow(clippy::should_implement_trait)] // `a.add(b)` reads like the other steps
impl I {
    pub const fn new(lo: f64, hi: f64) -> I {
        I { lo, hi }
    }
    pub const fn at(x: f64) -> I {
        I { lo: x, hi: x }
    }
    /// The number that a decimal means. The machine holds 0.5 exactly, but not 0.1: then it is
    /// one of the numbers around it.
    pub fn decimal(v: f64) -> I {
        if exact(v) { I::at(v) } else { I { lo: v.next_down(), hi: v.next_up() } }
    }
    pub fn is_empty(self) -> bool {
        // Also for ends that are not numbers
        self.lo.is_nan() || self.hi.is_nan() || self.lo > self.hi
    }
    pub fn has(self, x: f64) -> bool {
        self.lo <= x && x <= self.hi
    }
    pub fn is_finite(self) -> bool {
        self.lo.is_finite() && self.hi.is_finite() && self.lo <= self.hi
    }
    pub fn width(self) -> f64 {
        self.hi - self.lo
    }
    pub fn mid(self) -> f64 {
        if self.lo == f64::NEG_INFINITY || self.hi == f64::INFINITY {
            let near = |v: f64| v.clamp(f64::MIN, f64::MAX);
            return if self.is_empty() { f64::NAN } else { 0f64.clamp(near(self.lo), near(self.hi)) };
        }
        let m = self.lo + (self.hi - self.lo) * 0.5;
        if m.is_finite() { m } else { self.lo * 0.5 + self.hi * 0.5 }
    }
    /// Largest distance from 0
    pub fn mag(self) -> f64 {
        self.lo.abs().max(self.hi.abs())
    }
    /// Smallest distance from 0
    pub fn mig(self) -> f64 {
        if self.has(0.0) { 0.0 } else { self.lo.abs().min(self.hi.abs()) }
    }
    /// 1 or −1 if all numbers have this sign, otherwise 0
    pub fn sign(self) -> i32 {
        if self.is_empty() { 0 } else { i32::from(self.lo > 0.0) - i32::from(self.hi < 0.0) }
    }
    pub fn widened(self, e: f64) -> I {
        I { lo: (self.lo - e).next_down(), hi: (self.hi + e).next_up() }
    }
    pub fn and(self, o: I) -> I {
        if self.is_empty() || o.is_empty() { NONE } else { I { lo: self.lo.max(o.lo), hi: self.hi.min(o.hi) } }
    }
    /// The smallest interval that contains both
    pub fn or(self, o: I) -> I {
        if self.is_empty() {
            return if o.is_empty() { NONE } else { o };
        }
        if o.is_empty() { self } else { I { lo: self.lo.min(o.lo), hi: self.hi.max(o.hi) } }
    }
    pub fn neg(self) -> I {
        I { lo: -self.hi, hi: -self.lo }
    }
    pub fn add(self, o: I) -> I {
        if self.is_empty() || o.is_empty() {
            return NONE;
        }
        I { lo: sum(self.lo, o.lo, true), hi: sum(self.hi, o.hi, false) }
    }
    pub fn sub(self, o: I) -> I {
        self.add(o.neg())
    }
    pub fn mul(self, o: I) -> I {
        if self.is_empty() || o.is_empty() {
            return NONE;
        }
        if self == ZERO || o == ZERO {
            return ZERO;
        }
        // The signs tell which ends give the lowest and the highest product. Comparing rounded
        // products would not be enough: two can be equal and only one of them rounded up.
        let (a, b, c, d) = (self.lo, self.hi, o.lo, o.hi);
        let (l, h) = if a >= 0.0 {
            if c >= 0.0 {
                ((a, c), (b, d))
            } else if d <= 0.0 {
                ((b, c), (a, d))
            } else {
                ((b, c), (b, d))
            }
        } else if b <= 0.0 {
            if c >= 0.0 {
                ((a, d), (b, c))
            } else if d <= 0.0 {
                ((b, d), (a, c))
            } else {
                ((a, d), (a, c))
            }
        } else if c >= 0.0 {
            ((a, d), (b, d))
        } else if d <= 0.0 {
            ((b, c), (a, c))
        } else {
            return I { lo: mul(a, d, true).min(mul(b, c, true)), hi: mul(a, c, false).max(mul(b, d, false)) };
        };
        I { lo: mul(l.0, l.1, true), hi: mul(h.0, h.1, false) }
    }
    pub fn scale(self, k: f64) -> I {
        self.mul(I::at(k))
    }
    /// All quotients; every number if the divisor has 0 inside, none if it is 0.
    pub fn div(self, o: I) -> I {
        if self.is_empty() || o.is_empty() || o == ZERO {
            return NONE;
        }
        if o.lo < 0.0 && o.hi > 0.0 {
            return if self == ZERO { ZERO } else { ALL };
        }
        if self == ZERO {
            return ZERO;
        }
        if (o.lo > 0.0 || o.hi < 0.0) && o.mag() < f64::INFINITY {
            // As for products, the signs tell which ends give the lowest and the highest quotient.
            let (far, near) = if o.lo > 0.0 { (o.hi, o.lo) } else { (o.lo, o.hi) };
            let (a, b) = if o.lo > 0.0 { (self.lo, self.hi) } else { (self.hi, self.lo) };
            let q = |a: f64, small: bool, low: bool| if a == 0.0 { 0.0 } else { quotient(a, if small { far } else { near }, low) };
            return I { lo: q(a, (a > 0.0) == (o.lo > 0.0), true), hi: q(b, (b > 0.0) != (o.lo > 0.0), false) };
        }
        self.div_slow(o)
    }
    /// Beside 0 and infinity
    fn div_slow(self, o: I) -> I {
        let q = |a: f64, b: f64, low: bool| {
            if a == 0.0 {
                return 0.0;
            }
            if b == 0.0 {
                return if (a > 0.0) == (o.hi > 0.0) { f64::INFINITY } else { f64::NEG_INFINITY };
            }
            if b.is_infinite() {
                return match a.is_infinite() {
                    true if low => f64::NEG_INFINITY,
                    true => f64::INFINITY,
                    false => 0.0,
                };
            }
            quotient(a, b, low)
        };
        let c = [(self.lo, o.lo), (self.lo, o.hi), (self.hi, o.lo), (self.hi, o.hi)];
        I {
            lo: c.iter().map(|c| q(c.0, c.1, true)).fold(f64::INFINITY, f64::min),
            hi: c.iter().map(|c| q(c.0, c.1, false)).fold(f64::NEG_INFINITY, f64::max),
        }
    }
    pub fn powi(self, n: u32) -> I {
        if self.is_empty() {
            return NONE;
        }
        if n == 0 {
            return ONE;
        }
        // By squaring, on numbers of one sign: every step keeps the order.
        let p = |x: f64| {
            let (mut out, mut sq, mut n) = (ONE, I::at(x.abs()), n);
            loop {
                if n & 1 == 1 {
                    out = if out == ONE { sq } else { out.mul(sq) };
                }
                n >>= 1;
                if n == 0 {
                    return out;
                }
                sq = sq.mul(sq);
            }
        };
        let (a, b) = (p(self.lo), p(self.hi));
        if n % 2 == 1 {
            let s = |x: f64, r: I| if x < 0.0 { r.neg() } else { r };
            return I { lo: s(self.lo, a).lo, hi: s(self.hi, b).hi };
        }
        if self.has(0.0) { I { lo: 0.0, hi: a.hi.max(b.hi) } } else { a.or(b) }
    }
    /// Square root of the part that is not negative
    pub fn sqrt(self) -> I {
        let s = self.and(I { lo: 0.0, hi: f64::INFINITY });
        if s.is_empty() {
            return NONE;
        }
        let r = |x: f64, low: bool| {
            let v = x.sqrt();
            if v == 0.0 || v.is_infinite() || safe(v, v, x) && v * v == x && mul_err(v, v, x) == 0.0 {
                v
            } else if low {
                v.next_down()
            } else {
                v.next_up()
            }
        };
        I { lo: r(s.lo, true), hi: r(s.hi, false) }
    }
    /// A power with a fixed exponent, of the part that is not negative
    pub fn powf(self, e: I) -> I {
        let s = self.and(I { lo: 0.0, hi: f64::INFINITY });
        if s.is_empty() || e.is_empty() {
            return NONE;
        }
        let p = |x: f64, e: f64| {
            if x == 1.0 || e == 0.0 {
                return ONE;
            }
            let v = x.powf(e);
            if v == 0.0 && x == 0.0 || v.is_infinite() && (x == 0.0 || x.is_infinite()) {
                return I::at(v);
            }
            // For exponents in the billions, the `pow` of WebAssembly is less exact. Measured: 655 units
            let w = wide(v, v, ULP);
            let w = if e.abs() < 1e9 { w } else { w.or(I { lo: v * (1.0 - 1e-12), hi: v * (1.0 + 1e-12) }) };
            I { lo: w.lo.clamp(0.0, f64::MAX), hi: w.hi }
        };
        // It rises or falls in both numbers, so the corners are enough.
        [(s.lo, e.lo), (s.lo, e.hi), (s.hi, e.lo), (s.hi, e.hi)].iter().fold(NONE, |r, c| r.or(p(c.0, c.1)))
    }
    pub fn exp(self) -> I {
        if self.is_empty() {
            return NONE;
        }
        let e = |x: f64| {
            if x == 0.0 {
                return ONE;
            }
            let v = x.exp();
            let w = wide(v, v, ULP);
            I { lo: if x == f64::INFINITY { v } else { w.lo.clamp(0.0, f64::MAX) }, hi: if x == f64::NEG_INFINITY { 0.0 } else { w.hi } }
        };
        I { lo: e(self.lo).lo, hi: e(self.hi).hi }
    }
    /// Logarithm of the positive part
    pub fn ln(self) -> I {
        self.rising(f64::ln, |x| x == 1.0)
    }
    pub fn log10(self) -> I {
        // The powers of ten that the machine holds exactly
        self.rising(f64::log10, |x| (0..=22).any(|k| x == 10f64.powi(k)))
    }
    /// A logarithm, which is exact for some numbers
    fn rising(self, f: fn(f64) -> f64, exact: fn(f64) -> bool) -> I {
        if self.is_empty() || self.hi <= 0.0 {
            return NONE;
        }
        let v = |x: f64, n: u32| if exact(x) { I::at(f(x).round()) } else { wide(f(x), f(x), n) };
        I {
            lo: if self.lo <= 0.0 { f64::NEG_INFINITY } else { v(self.lo, ULP).lo.min(f64::MAX) },
            hi: if self.hi == f64::INFINITY { f64::INFINITY } else { v(self.hi, ULP).hi },
        }
    }
    pub fn sin(self) -> I {
        self.wave(PI / 2.0, f64::sin)
    }
    pub fn cos(self) -> I {
        self.wave(0.0, f64::cos)
    }
    /// Sine or cosine, which has its highest value at `top`
    fn wave(self, top: f64, f: fn(f64) -> f64) -> I {
        if self.is_empty() {
            return NONE;
        }
        if self.mag() > 1e9 || self.width() >= TAU {
            return I { lo: -1.0, hi: 1.0 };
        }
        let eps = 1e-14 * (1.0 + self.mag());
        // In doubt, the extreme value counts as reached.
        let reached = |t: f64| ((self.lo - t - eps) / TAU).ceil() <= ((self.hi - t + eps) / TAU).floor();
        let (a, b) = (f(self.lo), f(self.hi));
        let w = if self == ZERO { I::at(a) } else { wide(a.min(b), a.max(b), ULP) };
        I { lo: if reached(top + PI) { -1.0 } else { w.lo.max(-1.0) }, hi: if reached(top) { 1.0 } else { w.hi.min(1.0) } }
    }
    pub fn atan(self) -> I {
        self.odd(f64::atan, ULP).and(I { lo: -PI_I.hi / 2.0, hi: PI_I.hi / 2.0 })
    }
    /// Of the part between −1 and 1
    pub fn asin(self) -> I {
        self.and(I { lo: -1.0, hi: 1.0 }).odd(f64::asin, ULP)
    }
    pub fn acos(self) -> I {
        let s = self.and(I { lo: -1.0, hi: 1.0 });
        if s.is_empty() {
            return NONE;
        }
        let v = |x: f64| if x == 1.0 { ZERO } else { wide(x.acos(), x.acos(), ULP) };
        I { lo: v(s.hi).lo.max(0.0), hi: v(s.lo).hi }
    }
    pub fn sinh(self) -> I {
        let r = self.odd(f64::sinh, ULP_H);
        I { lo: r.lo.min(f64::MAX), hi: r.hi.max(f64::MIN) }
    }
    pub fn tanh(self) -> I {
        self.odd(f64::tanh, ULP_H).and(I { lo: -1.0, hi: 1.0 })
    }
    pub fn cosh(self) -> I {
        if self.is_empty() {
            return NONE;
        }
        let v = |x: f64| if x == 0.0 { ONE } else { wide(x.cosh(), x.cosh(), ULP_H) };
        let (a, b) = (v(self.lo), v(self.hi));
        let r = if self.has(0.0) { ONE.or(a).or(b) } else { a.or(b) };
        I { lo: r.lo.clamp(1.0, f64::MAX), hi: r.hi }
    }
    /// A rising function that is 0 at 0
    fn odd(self, f: fn(f64) -> f64, n: u32) -> I {
        if self.is_empty() {
            return NONE;
        }
        let v = |x: f64| if x == 0.0 { ZERO } else { wide(f(x), f(x), n) };
        I { lo: v(self.lo).lo, hi: v(self.hi).hi }
    }
    /// The number that is meant by a narrow interval: a short decimal, a simple fraction, or the middle
    pub fn best(self) -> f64 {
        let s = self.simplest();
        let q = Q::decimal(s);
        if q.known() && q.d <= 1_000_000_000 && q.n.abs() <= 1_000_000_000_000 {
            return s;
        }
        let q = Q::within(self);
        if q.known() && self.has(q.interval().mid()) { q.interval().mid() } else { self.mid() }
    }
    /// The number with those digits that are known: everything in the interval is rounded to it. sin(e⁷) has only 13 digits,
    /// because e⁷ has no more behind the point.
    pub fn known(self) -> f64 {
        let (v, w) = (self.best(), self.width());
        if !w.is_finite() || v == 0.0 || w <= 1e-14 * v.abs() {
            return v;
        }
        let most = -w.log10().floor() as i32;
        for d in (0..=most.min(330)).rev().take(4) {
            // 10³⁰⁹ is no number of the machine, but 10⁻³⁰⁹ is one.
            let half = if d < 300 { 0.5 * 10f64.powi(-d) } else { format!("5e-{}", d + 1).parse().unwrap_or(0.0) };
            if let Ok(r) = format!("{:.*}", d as usize, self.mid()).parse::<f64>()
                && r != 0.0
                && self.hi - r <= half
                && r - self.lo <= half
            {
                return r;
            }
        }
        v
    }
    /// The number with the fewest decimals in the interval
    pub fn simplest(self) -> f64 {
        if self.has(0.0) {
            return 0.0;
        }
        if !self.is_finite() || self.lo == self.hi {
            return self.mid();
        }
        let top = self.mag().log10().floor() as i32;
        for k in -top..=17 - top {
            // Through text, so that the result is the nearest number of the machine
            let p = 10f64.powi(k.abs());
            let q = if k < 0 { self.mid() / p } else { self.mid() * p };
            for n in [q.round(), q.floor(), q.ceil()] {
                if let Ok(v) = format!("{n}e{}", -k).parse::<f64>()
                    && self.has(v)
                {
                    return v;
                }
            }
        }
        self.mid()
    }
}

/// Is the decimal with which this number is written exactly the number that the machine holds?
fn exact(v: f64) -> bool {
    let a = v.abs();
    if a == 0.0 {
        return true;
    }
    // At most 15 digits: m / 2^k has k decimals.
    let k = (0..=20).find(|k| (a * f64::from(1u32 << k)).fract() == 0.0);
    k.is_some_and(|k| a * 10f64.powi(k) < 1e15)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::algebra::int::Int;

    /// No digit is written that is not known.
    #[test]
    fn known_digits() {
        let i = |lo, hi| I { lo, hi }.known();
        assert_eq!(i(0.4428065662618364, 0.4428065662643192), 0.44280656626);
        assert_eq!(i(1.8984850322105467, 1.8984850322171478), 1.8984850322);
        assert_eq!(i(-1234.56784, -1234.56782), -1234.5678);
        assert_eq!(i(0.5 - 1e-16, 0.5 + 1e-16), 0.5);
        assert_eq!(i(1.5, 1.5), 1.5);
        assert_eq!(i(2.9e-20, 3.1e-20), 3e-20);
        // 0.12345 and 0.12346 are as good as each other here.
        assert!((i(0.12345499999, 0.12345500001) - 0.123455).abs() < 1e-9);
    }

    /// A number as `m · 2^e`
    fn parts(v: f64) -> (i128, i32) {
        let b = v.to_bits();
        let e = (b >> 52 & 0x7ff) as i32;
        let m = (b & ((1 << 52) - 1)) as i128 | if e > 0 { 1 << 52 } else { 0 };
        (if v < 0.0 { -m } else { m }, e.max(1) - 1075)
    }
    /// Compares `a·b` with `c` exactly, as the sign of the difference.
    fn cmp(a: f64, b: f64, c: f64) -> i32 {
        let ((m, e), (n, f), (r, g)) = (parts(a), parts(b), parts(c));
        let (p, h) = (m * n, e + f);
        if p == 0 || r == 0 || (p > 0) != (r > 0) {
            return (p.signum() - r.signum()).signum() as i32;
        }
        // Both have the same sign now. Shift the one with the larger exponent.
        let k = (h - g).unsigned_abs();
        let bits = |v: i128| 128 - v.unsigned_abs().leading_zeros();
        let (x, y) = if h > g { (p, r) } else { (r, p) };
        let d = if bits(x) + k > 126 { x.signum() } else { ((x << k) - y).signum() };
        (if h > g { d } else { -d }) as i32
    }
    /// A number times 2¹⁰⁷⁴, which is always a whole number
    fn whole(v: f64) -> Int {
        let (m, e) = parts(v);
        Int::wide(m).shl((e + 1074) as usize)
    }
    struct Dice(u64);
    impl Dice {
        fn bits(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        /// Every size that the machine has, from the smallest number to the largest
        fn wild(&mut self) -> f64 {
            let v = self.bits();
            let e = match v % 4 {
                0 => (v >> 8) % 60,
                1 => 2046 - (v >> 8) % 60,
                _ => (v >> 8) % 2047,
            };
            f64::from_bits(self.bits() >> 12 | e << 52) * if v & 64 > 0 { -1.0 } else { 1.0 }
        }
        /// Whole numbers, short fractions and any numbers
        fn num(&mut self) -> f64 {
            let v = self.bits();
            match v % 5 {
                0 => ((v >> 8) % 21) as f64 - 10.0,
                1 => (((v >> 8) % 2001) as f64 - 1000.0) / 64.0,
                2 => (((v >> 8) % 2001) as f64 - 1000.0) / 100.0,
                _ => f64::from_bits(v >> 12 | (1003 + (v & 31)) << 52) * if v & 64 > 0 { -1.0 } else { 1.0 },
            }
        }
        fn pair(&mut self, wild: bool) -> I {
            let (a, b) = if wild { (self.wild(), self.wild()) } else { (self.num(), self.num()) };
            if self.bits().is_multiple_of(4) { I::at(a) } else { I::new(a.min(b), a.max(b)) }
        }
    }

    #[test]
    fn exact_comparison_works() {
        assert_eq!([cmp(3.0, 7.0, 21.0), cmp(3.0, 7.0, 22.0), cmp(-3.0, 7.0, -21.5), cmp(0.1, 10.0, 1.0)], [0, -1, 1, 1]);
        assert_eq!([cmp(1e100, 1e100, 1.0), cmp(1e-100, -1e-100, -1.0), cmp(0.0, 5.0, -1.0)], [1, 1, 1]);
    }

    /// Every bound is checked with whole numbers of 128 bits, for corners of the operands too.
    #[test]
    fn results_contain_the_exact_ones() {
        let mut d = Dice(0x9e3779b97f4a7c15);
        for i in 0..400_000 {
            let wild = i % 2 == 1;
            let (a, b) = (d.pair(wild), d.pair(wild));
            let (p, q, s) = (a.mul(b), a.div(b), a.sqrt());
            assert!(!p.is_empty() && q.is_empty() == (b == ZERO) && s.is_empty() == (a.hi < 0.0), "{a:?} {b:?}: {p:?} {q:?} {s:?}");
            for x in [a.lo, a.hi] {
                for y in [b.lo, b.hi] {
                    assert!(!p.lo.is_finite() || cmp(x, y, p.lo) >= 0, "{a:?} * {b:?} = {p:?}");
                    assert!(!p.hi.is_finite() || cmp(x, y, p.hi) <= 0, "{a:?} * {b:?} = {p:?}");
                    if y != 0.0 && q.lo.is_finite() {
                        // q.lo <= x / y
                        let side = if y > 0.0 { 1 } else { -1 };
                        assert!(cmp(q.lo, y, x) * side <= 0, "{a:?} / {b:?} = {q:?}");
                    }
                    if y != 0.0 && q.hi.is_finite() {
                        assert!(cmp(q.hi, y, x) * if y > 0.0 { 1 } else { -1 } >= 0, "{a:?} / {b:?} = {q:?}");
                    }
                }
                if x >= 0.0 {
                    assert!(cmp(s.lo, s.lo, x) <= 0 && cmp(s.hi, s.hi, x) >= 0, "√{a:?} = {s:?}");
                }
            }
            let t = a.add(b);
            assert!(!t.is_empty(), "{a:?} + {b:?} = {t:?}");
            if i % 16 < 2 {
                let sum = |x: f64, y: f64| whole(x).add(&whole(y));
                assert!(!t.lo.is_finite() || sum(a.lo, b.lo).sub(&whole(t.lo)).sign() >= 0, "{a:?} + {b:?} = {t:?}");
                assert!(!t.hi.is_finite() || sum(a.hi, b.hi).sub(&whole(t.hi)).sign() <= 0, "{a:?} + {b:?} = {t:?}");
            }
        }
    }

    /// No widening where the machine is exact: zeros at whole numbers depend on it.
    #[test]
    fn whole_numbers_stay_exact() {
        let (two, three) = (I::at(2.0), I::at(3.0));
        assert_eq!([two.add(three), two.sub(three), two.mul(three)].map(I::width), [0.0; 3]);
        assert_eq!(I::at(6.0).div(two), three);
        assert_eq!(I::at(9.0).sqrt(), three);
        assert_eq!(three.powi(5), I::at(243.0));
        assert_eq!(I::at(-3.0).powi(3), I::at(-27.0));
        assert_eq!(I::at(1000.0).log10(), three);
        assert_eq!([ZERO.exp(), ZERO.cos(), ZERO.sin(), ONE.ln(), ONE.acos(), ZERO.atan(), ZERO.sinh(), ZERO.cosh()], [ONE, ONE, ZERO, ZERO, ZERO, ZERO, ZERO, ONE]);
        assert!(ONE.div(three).width() > 0.0 && two.sqrt().width() > 0.0);
        assert!([0.5, 3.0, -0.375, 1e6, 0.0].iter().all(|&v| I::decimal(v).width() == 0.0));
        assert!([0.1, 1.000001, 2.3, 1e-7, 1e300].iter().all(|&v| I::decimal(v).width() > 0.0));
    }

    #[test]
    fn constants_are_enclosed() {
        assert!(PI_I.hi == PI.next_up() && E_I.hi == std::f64::consts::E.next_up());
        // Machin's formula for π and the series of e, summed as intervals
        let term = |x: f64| (0..30).fold(ZERO, |s, k| {
            let t = ONE.div(I::at(x)).powi(2 * k + 1).div(I::at(f64::from(2 * k + 1)));
            if k % 2 == 0 { s.add(t) } else { s.sub(t) }
        });
        let pi = term(5.0).scale(16.0).sub(term(239.0).scale(4.0));
        assert!(pi.lo <= PI_I.hi && pi.hi >= PI_I.lo && pi.width() < 1e-13);
        let e = (1..30).rev().fold(ONE, |s, k| ONE.add(s.div(I::at(f64::from(k)))));
        assert!(e.lo <= E_I.hi && e.hi >= E_I.lo && e.width() < 1e-14);
    }

    #[test]
    fn powers_and_waves() {
        assert_eq!(I::new(-2.0, 3.0).powi(2), I::new(0.0, 9.0));
        assert_eq!(I::new(-2.0, 3.0).powi(3), I::new(-8.0, 27.0));
        assert_eq!(I::new(-4.0, -3.0).powi(2), I::new(9.0, 16.0));
        assert_eq!(I::new(0.0, 4.0).cos().hi, 1.0);
        assert_eq!(I::new(1.0, 2.0).sin().hi, 1.0);
        assert!(I::new(1.0, 1.5).sin().hi < 1.0);
        assert_eq!(I::new(0.0, 10.0).sin(), I::new(-1.0, 1.0));
        assert!(I::at(PI).sin().has(PI.sin()) && I::at(PI).cos().lo == -1.0);
        assert!(I::new(4.0, 9.0).powf(I::at(0.5)).has(2.0) && I::new(4.0, 9.0).powf(I::at(-0.5)).has(1.0 / 3.0));
        assert!(I::new(0.25, 4.0).powf(I::new(-1.0, 1.0)).has(4.0));
        // Too small for the machine, but not 0
        assert!([-2000.0, -1e10, -1e300].iter().all(|e| I::at(2.0).powf(I::at(*e)).hi > 0.0 && I::at(0.5).powf(I::at(-e)).hi > 0.0));
        assert!([2000.0, 1e10, 1e300].iter().map(|e| I::at(2.0).powf(I::at(*e))).all(|v| v.lo > 1e308 && v.hi == f64::INFINITY));
        assert_eq!(I::new(0.0, 4.0).powf(I::at(-1.0)).hi, f64::INFINITY);
    }

    /// Ends without a limit, and calculations with nothing
    #[test]
    fn infinite_and_empty() {
        let (big, tiny) = (I::new(5.0, f64::INFINITY), I::new(0.0, 1.0));
        assert_eq!(big.add(ONE), I::new(6.0, f64::INFINITY));
        assert_eq!(big.sub(big), ALL);
        assert_eq!(ONE.div(big), I::new(0.0, 0.2f64.next_up()));
        assert_eq!(ONE.div(tiny), I::new(1.0, f64::INFINITY));
        assert_eq!(ONE.div(I::new(-1.0, 1.0)), ALL);
        assert!(ONE.div(ZERO).is_empty() && I::new(-2.0, -1.0).sqrt().is_empty() && I::new(-1.0, 0.0).ln().is_empty());
        assert_eq!(I::at(f64::MAX).add(I::at(f64::MAX)), I::new(f64::MAX, f64::INFINITY));
        assert_eq!(I::at(1e200).mul(I::at(-1e200)), I::new(f64::NEG_INFINITY, f64::MIN));
        assert!(I::at(1000.0).exp().lo > 1e308 && I::at(1000.0).exp().hi == f64::INFINITY);
        assert_eq!(big.neg().exp().lo, 0.0);
        assert_eq!(ALL.exp(), I::new(0.0, f64::INFINITY));
        let all: [fn(I) -> I; 14] =
            [I::sqrt, I::exp, I::ln, I::log10, I::sin, I::cos, I::atan, I::asin, I::acos, I::sinh, I::cosh, I::tanh, I::neg, |x| x.powi(3)];
        for f in all {
            assert!(f(NONE).is_empty());
            for x in [ALL, big, big.neg(), I::at(f64::MAX), I::new(0.0, 5e-324)] {
                let y = f(x);
                assert!(!y.lo.is_nan() && !y.hi.is_nan(), "{x:?}: {y:?}");
            }
        }
        assert!([NONE.add(ONE), ONE.mul(NONE), NONE.div(ONE), ONE.powf(NONE), NONE.powi(0)].iter().all(|v| v.is_empty()));
    }

    #[test]
    fn short_numbers_are_found() {
        for v in [2.0, -3.0, 0.3, 0.1, 1234.5, 1e-7, 6.25e9, -0.007] {
            assert_eq!(I::at(v).widened(1e-13 * f64::abs(v)).simplest(), v);
        }
        assert_eq!(I::new(1.99, 2.01).simplest(), 2.0);
        assert_eq!(I::new(-0.1, 0.2).simplest(), 0.0);
        let x = I::new(PI.next_down(), PI.next_up());
        assert!(x.has(x.simplest()));
    }
}
