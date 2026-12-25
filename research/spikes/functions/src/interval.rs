//! Intervals that surely contain the exact result: every bound is rounded outwards.

use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct I {
    pub lo: f64,
    pub hi: f64,
}

pub const ALL: I = I { lo: f64::NEG_INFINITY, hi: f64::INFINITY };
pub const NONE: I = I { lo: f64::INFINITY, hi: f64::NEG_INFINITY };
pub const ZERO: I = I { lo: 0.0, hi: 0.0 };

/// Rounding error of a sum. It is exact itself.
fn sum_err(a: f64, b: f64, s: f64) -> f64 {
    let t = s - a;
    (a - (s - t)) + (b - t)
}
/// Rounding error of a product, by splitting both numbers in halves (Dekker).
fn mul_err(a: f64, b: f64, p: f64) -> f64 {
    let split = |x: f64| {
        let t = 134_217_729.0 * x;
        let h = t - (t - x);
        (h, x - h)
    };
    let ((ah, al), (bh, bl)) = (split(a), split(b));
    al * bl - (((p - ah * bh) - al * bh) - ah * bl)
}
/// `v` is the rounded result and `e` its error. No rounding if there was none.
fn dn(v: f64, e: f64) -> f64 {
    if e >= 0.0 { v } else { v.next_down() }
}
fn up(v: f64, e: f64) -> f64 {
    if e <= 0.0 { v } else { v.next_up() }
}
fn sum(a: f64, b: f64, low: bool) -> f64 {
    let s = a + b;
    if s.is_nan() {
        return if low { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    if s.is_infinite() {
        // A sum of finite numbers that is too large
        return if a.is_finite() && b.is_finite() && (s > 0.0) == low { f64::MAX.copysign(s) } else { s };
    }
    let e = sum_err(a, b, s);
    if low { dn(s, e) } else { up(s, e) }
}
fn mul(a: f64, b: f64, low: bool) -> f64 {
    if a == 0.0 || b == 0.0 {
        return 0.0;
    }
    let p = a * b;
    if p.is_infinite() {
        return if a.is_finite() && b.is_finite() && (p > 0.0) == low { f64::MAX.copysign(p) } else { p };
    }
    let safe = p.abs() > 1e-280 && a.abs() < 1e290 && b.abs() < 1e290;
    let e = if safe { mul_err(a, b, p) } else { f64::NAN };
    if low { dn(p, e) } else { up(p, e) }
}
/// Widens by the error of the elementary functions, which is below 1 unit in the last place.
fn wide(lo: f64, hi: f64) -> I {
    I { lo: lo.next_down().next_down(), hi: hi.next_up().next_up() }
}

impl I {
    pub fn new(lo: f64, hi: f64) -> I {
        I { lo, hi }
    }
    pub fn at(x: f64) -> I {
        I { lo: x, hi: x }
    }
    pub fn is_empty(self) -> bool {
        !(self.lo <= self.hi)
    }
    pub fn has(self, x: f64) -> bool {
        self.lo <= x && x <= self.hi
    }
    pub fn width(self) -> f64 {
        self.hi - self.lo
    }
    pub fn mid(self) -> f64 {
        if self.lo == f64::NEG_INFINITY || self.hi == f64::INFINITY { return 0f64.clamp(self.lo, self.hi) }
        self.lo + (self.hi - self.lo) * 0.5
    }
    pub fn mag(self) -> f64 {
        self.lo.abs().max(self.hi.abs())
    }
    pub fn mig(self) -> f64 {
        if self.has(0.0) { 0.0 } else { self.lo.abs().min(self.hi.abs()) }
    }
    pub fn widened(self, e: f64) -> I {
        I { lo: self.lo - e, hi: self.hi + e }
    }
    pub fn and(self, o: I) -> I {
        I { lo: self.lo.max(o.lo), hi: self.hi.min(o.hi) }
    }
    pub fn or(self, o: I) -> I {
        I { lo: self.lo.min(o.lo), hi: self.hi.max(o.hi) }
    }
    pub fn neg(self) -> I {
        I { lo: -self.hi, hi: -self.lo }
    }
    pub fn add(self, o: I) -> I {
        if self.is_empty() || o.is_empty() { return NONE }
        I { lo: sum(self.lo, o.lo, true), hi: sum(self.hi, o.hi, false) }
    }
    pub fn sub(self, o: I) -> I {
        self.add(o.neg())
    }
    pub fn mul(self, o: I) -> I {
        if self.is_empty() || o.is_empty() { return NONE }
        // The signs tell which ends give the lowest and the highest product. Comparing rounded
        // products would not be enough: two can be equal and only one of them rounded up.
        let (a, b, c, d) = (self.lo, self.hi, o.lo, o.hi);
        let (l, h) = if a >= 0.0 {
            if c >= 0.0 { ((a, c), (b, d)) } else if d <= 0.0 { ((b, c), (a, d)) } else { ((b, c), (b, d)) }
        } else if b <= 0.0 {
            if c >= 0.0 { ((a, d), (b, c)) } else if d <= 0.0 { ((b, d), (a, c)) } else { ((a, d), (a, c)) }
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
    /// All quotients; the whole line if the divisor contains 0 inside.
    pub fn div(self, o: I) -> I {
        if self.is_empty() || o.is_empty() || o == ZERO { return NONE }
        if o.lo < 0.0 && o.hi > 0.0 { return if self == ZERO { ZERO } else { ALL } }
        let q = |a: f64, b: f64, low: bool| {
            if a == 0.0 { return 0.0 }
            if b == 0.0 { return if (a > 0.0) == (o.hi > 0.0) { f64::INFINITY } else { f64::NEG_INFINITY } }
            if b.is_infinite() { return if a.is_infinite() { if low { f64::NEG_INFINITY } else { f64::INFINITY } } else { 0.0 } }
            let v = a / b;
            if v.is_infinite() && a.is_finite() { return if (v > 0.0) == low { f64::MAX.copysign(v) } else { v } }
            // Exact if multiplying gives the dividend back.
            let exact = v.abs() > 1e-280 && v * b == a && b.abs() < 1e290 && v.abs() < 1e290 && mul_err(v, b, a) == 0.0;
            if exact || v.is_infinite() { v } else if low { v.next_down() } else { v.next_up() }
        };
        let c = [(self.lo, o.lo), (self.lo, o.hi), (self.hi, o.lo), (self.hi, o.hi)];
        I {
            lo: c.iter().map(|c| q(c.0, c.1, true)).fold(f64::INFINITY, f64::min),
            hi: c.iter().map(|c| q(c.0, c.1, false)).fold(f64::NEG_INFINITY, f64::max),
        }
    }
    pub fn powi(self, n: u32) -> I {
        if self.is_empty() { return NONE }
        let p = |x: f64| (1..n).fold(I::at(x), |p, _| p.mul(I::at(x)));
        if n == 0 { return I::at(1.0) }
        let (a, b) = (p(self.lo), p(self.hi));
        if n % 2 == 1 { return I { lo: a.lo, hi: b.hi } }
        if self.has(0.0) { I { lo: 0.0, hi: a.hi.max(b.hi) } } else { a.or(b) }
    }
    pub fn sqrt(self) -> I {
        let s = self.and(I { lo: 0.0, hi: f64::INFINITY });
        if s.is_empty() { return NONE }
        let r = |x: f64, low: bool| {
            let v = x.sqrt();
            if v * v == x && mul_err(v, v, x) == 0.0 || v.is_infinite() { v } else if low { v.next_down() } else { v.next_up() }
        };
        I { lo: r(s.lo, true), hi: r(s.hi, false) }
    }
    pub fn exp(self) -> I {
        if self.is_empty() { return NONE }
        if self == ZERO { return I::at(1.0) }
        let w = wide(self.lo.exp(), self.hi.exp());
        I { lo: w.lo.max(0.0).min(f64::MAX), hi: w.hi }
    }
    pub fn ln(self) -> I {
        if !(self.hi > 0.0) { return NONE }
        let lo = if self.lo <= 0.0 { f64::NEG_INFINITY } else if self.lo == 1.0 { 0.0 } else { self.lo.ln().next_down().next_down() };
        I { lo, hi: if self.hi == 1.0 { 0.0 } else { self.hi.ln().next_up().next_up() } }
    }
    pub fn sin(self) -> I {
        self.wave(PI / 2.0, f64::sin)
    }
    pub fn cos(self) -> I {
        self.wave(0.0, f64::cos)
    }
    /// Sine or cosine, which has its highest value at `top`.
    fn wave(self, top: f64, f: fn(f64) -> f64) -> I {
        if self.is_empty() { return NONE }
        if !(self.width() < TAU) || self.mag() > 1e9 { return I { lo: -1.0, hi: 1.0 } }
        let eps = 1e-14 * (1.0 + self.mag());
        // In doubt, the extreme value counts as reached.
        let reached = |t: f64| ((self.lo - t - eps) / TAU).ceil() <= ((self.hi - t + eps) / TAU).floor();
        let (a, b) = (f(self.lo), f(self.hi));
        let w = if self == ZERO { I::at(a) } else { wide(a.min(b), a.max(b)) };
        I { lo: if reached(top + PI) { -1.0 } else { w.lo.max(-1.0) }, hi: if reached(top) { 1.0 } else { w.hi.min(1.0) } }
    }
}
