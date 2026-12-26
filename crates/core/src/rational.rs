//! Exact fractions. They settle what intervals leave open, like whether a denominator is really 0
//! at x = 1/3. A fraction that becomes too long is given up, and then the answer stays open.

use crate::interval::I;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Q {
    pub n: i128,
    /// Above 0, or 0 if the number is not known as a fraction
    pub d: i128,
}

fn gcd(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    if a == 1 || b == 1 {
        return 1;
    }
    loop {
        if b == 0 {
            return a.max(1) as i128;
        }
        // Processors divide short numbers much faster.
        if let (Ok(mut a), Ok(mut b)) = (u64::try_from(a), u64::try_from(b)) {
            while b != 0 {
                (a, b) = (b, a % b);
            }
            return i128::from(a.max(1));
        }
        (a, b) = (b, a % b);
    }
}
/// `a / g`, where g > 0 divides a
fn part(a: i128, g: i128) -> i128 {
    match (i64::try_from(a), i64::try_from(g)) {
        (_, Ok(1)) => a,
        (Ok(a), Ok(g)) => i128::from(a / g),
        _ => a / g,
    }
}

#[allow(clippy::should_implement_trait)]
impl Q {
    pub const NONE: Q = Q { n: 0, d: 0 };
    pub const ZERO: Q = Q { n: 0, d: 1 };
    pub const ONE: Q = Q { n: 1, d: 1 };

    fn new(n: Option<i128>, d: Option<i128>) -> Q {
        let (Some(n), Some(d)) = (n, d) else { return Q::NONE };
        if d == 0 || n == i128::MIN || d == i128::MIN {
            return Q::NONE;
        }
        let g = gcd(n, d);
        Q { n: part(n, g) * d.signum(), d: part(d.abs(), g) }
    }
    /// The same for two numbers without a common divisor, where d > 0
    fn short(n: Option<i128>, d: Option<i128>) -> Q {
        match (n, d) {
            (Some(n), Some(d)) if n != i128::MIN => Q { n, d },
            _ => Q::NONE,
        }
    }
    pub fn int(n: i128) -> Q {
        Q { n, d: 1 }
    }
    pub fn frac(n: i128, d: i128) -> Q {
        Q::new(Some(n), Some(d))
    }
    /// The number that `v` stands for: 1/10 for 0.1. Longer ones are taken as the machine has them.
    pub fn decimal(v: f64) -> Q {
        Q::typed(v, 15).unwrap_or_else(|| Q::exact(v))
    }
    /// The same, but only if `v` has at most so many digits: then somebody can have typed it.
    pub fn typed(v: f64, most: usize) -> Option<Q> {
        let s = format!("{v:e}");
        let (m, e) = s.split_once('e')?;
        let digits: String = m.chars().filter(char::is_ascii_digit).collect();
        let (e, n) = (e.parse::<i32>().ok()?, digits.parse::<i128>().ok()?);
        if digits.len() > most {
            return None;
        }
        let n = if v < 0.0 { -n } else { n };
        let e = e + 1 - digits.len() as i32;
        let p = 10i128.checked_pow(e.unsigned_abs());
        Some(if e >= 0 { Q::new(p.and_then(|p| p.checked_mul(n)), Some(1)) } else { Q::new(Some(n), p) })
    }
    /// The number of the machine itself, which is a fraction too
    pub fn exact(v: f64) -> Q {
        if v == 0.0 || !v.is_finite() {
            return if v == 0.0 { Q::ZERO } else { Q::NONE };
        }
        let (mut m, mut e) = ((v.to_bits() & ((1 << 52) - 1)) as i128, (v.to_bits() >> 52 & 0x7ff) as i32);
        if e == 0 { e = 1 } else { m |= 1 << 52 }
        e -= 1075;
        let z = m.trailing_zeros() as i32;
        (m, e) = (m >> z, e + z);
        let m = if v < 0.0 { -m } else { m };
        match e {
            0..=70 => Q::int(m << e),
            -120..0 => Q { n: m, d: 1 << -e },
            _ => Q::NONE,
        }
    }
    pub fn known(self) -> bool {
        self.d != 0
    }
    pub fn is_zero(self) -> bool {
        self == Q::ZERO
    }
    pub fn sign(self) -> i32 {
        self.n.signum() as i32
    }
    pub fn neg(self) -> Q {
        Q { n: -self.n, d: self.d }
    }
    pub fn add(self, o: Q) -> Q {
        if !self.known() || !o.known() {
            return Q::NONE;
        }
        if self.n == 0 || o.n == 0 {
            return if self.n == 0 { o } else { self };
        }
        let g = gcd(self.d, o.d);
        let (c, d) = (part(self.d, g), part(o.d, g));
        let (a, b) = (self.n.checked_mul(d), o.n.checked_mul(c));
        let Some(n) = a.zip(b).and_then(|(a, b)| a.checked_add(b)).filter(|n| *n != i128::MIN) else { return Q::NONE };
        // Only divisors of g can be left: c and d have none in common with their own numerator and each other.
        let h = if n == 0 { return Q::ZERO } else { gcd(n, g) };
        Q::short(Some(part(n, h)), c.checked_mul(part(o.d, h)))
    }
    pub fn sub(self, o: Q) -> Q {
        self.add(o.neg())
    }
    pub fn mul(self, o: Q) -> Q {
        if !self.known() || !o.known() {
            return Q::NONE;
        }
        if self.n == 0 || o.n == 0 {
            return Q::ZERO;
        }
        let (g, h) = (gcd(self.n, o.d), gcd(o.n, self.d));
        Q::short(part(self.n, g).checked_mul(part(o.n, h)), part(self.d, h).checked_mul(part(o.d, g)))
    }
    pub fn div(self, o: Q) -> Q {
        if o.n == 0 { Q::NONE } else { self.mul(Q { n: o.d * i128::from(o.sign()), d: o.n.abs() }) }
    }
    pub fn pow(self, n: u32) -> Q {
        if self.known() { Q::new(self.n.checked_pow(n), self.d.checked_pow(n)) } else { Q::NONE }
    }
    /// The `n`-th root, if it is a fraction
    pub fn root(self, n: u32) -> Q {
        if !self.known() || n == 0 || self.n < 0 && n % 2 == 0 {
            return Q::NONE;
        }
        let whole = |v: i128| {
            let r = (v.unsigned_abs() as f64).powf(1.0 / f64::from(n)).round() as i128;
            (r.checked_pow(n) == Some(v.abs())).then_some(r * v.signum())
        };
        Q::new(whole(self.n), whole(self.d))
    }
    /// The exponent `k` with `base^k` = this, if it is a short fraction
    pub fn log(self, base: Q) -> Q {
        if !self.known() || !base.known() || self.sign() <= 0 || base.sign() <= 0 || base == Q::ONE {
            return Q::NONE;
        }
        for d in 1..=6 {
            let (v, mut p) = (self.pow(d), Q::ONE);
            for n in 0..=126 {
                if !p.known() || !v.known() {
                    break;
                }
                if p == v || p.mul(v) == Q::ONE {
                    return Q::frac(if p == v { n } else { -n }, i128::from(d));
                }
                p = p.mul(base);
            }
        }
        Q::NONE
    }
    pub fn cmp(self, o: Q) -> Option<std::cmp::Ordering> {
        let d = self.sub(o);
        d.known().then(|| d.n.cmp(&0))
    }
    pub fn floor(self) -> Q {
        if self.known() { Q::int(self.n.div_euclid(self.d)) } else { self }
    }
    pub fn is_whole(self) -> bool {
        self.d == 1
    }
    /// Contains the number. All if it is not known
    pub fn interval(self) -> I {
        let num = |v: i128| {
            let f = v as f64;
            if f.abs() < 1.7e38 && f as i128 == v { I::at(f) } else { I::new(f.next_down(), f.next_up()) }
        };
        if self.d == 1 { num(self.n) } else if self.known() { num(self.n).div(num(self.d)) } else { crate::interval::ALL }
    }
    /// The simplest fraction in an interval, if there is a short one
    pub fn within(i: I) -> Q {
        let v = i.mid();
        if i.is_empty() || !i.is_finite() || v.abs() > 1e12 {
            return Q::NONE;
        }
        // Continued fraction
        let (mut x, mut a, mut b) = (v, (0i128, 1i128), (1i128, 0i128));
        for _ in 0..24 {
            let k = x.floor();
            let k = if x - k > 1.0 - 1e-9 { k + 1.0 } else { k };
            let next = |a: i128, b: i128| b.checked_mul(k as i128).and_then(|v| v.checked_add(a)).unwrap_or(i128::MAX);
            (a, b) = (b, (next(a.0, b.0), next(a.1, b.1)));
            // Every number has a fraction nearby if the denominator is long enough. Such ones mean nothing.
            if (b.1 as f64).powi(2) * i.width().max(1e-16 * v.abs()) > 0.01 {
                break;
            }
            let q = Q::frac(b.0, b.1);
            if !q.interval().and(i).is_empty() {
                return q;
            }
            x = 1.0 / (x - k);
            if !x.is_finite() || x.abs() > 1e12 {
                break;
            }
        }
        // Or a decimal that somebody can have typed
        let q = Q::decimal(if i.width() > 0.0 { i.simplest() } else { v });
        let short = |v: i128| v.abs() < 1_000_000_000_000;
        if i.width() == 0.0 || short(q.d) && short(q.n) { q } else { Q::NONE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_become_fractions() {
        for (v, n, d) in [(0.1, 1, 10), (-2.5, -5, 2), (1e20, 10i128.pow(20), 1), (0.0, 0, 1), (0.7, 7, 10), (1e-7, 1, 10_000_000), (123.456, 15432, 125)] {
            assert_eq!(Q::decimal(v), Q { n, d });
            assert!(Q::decimal(v).interval().has(v));
        }
        assert_eq!(Q::exact(0.1), Q { n: 3602879701896397, d: 1 << 55 });
        // Too long to be typed
        assert_eq!(Q::decimal(0.1 + 0.2), Q::exact(0.1 + 0.2));
        assert!(!Q::decimal(1e300).known() && !Q::decimal(f64::NAN).known() && !Q::exact(1e-300).known());
        assert_eq!(Q::exact(-12.0), Q::int(-12));
    }

    #[test]
    fn arithmetic() {
        let q = Q::frac;
        assert_eq!(q(1, 3).add(q(1, 6)), q(1, 2));
        assert_eq!(q(1, 3).sub(q(1, 3)), Q::ZERO);
        assert_eq!(q(-2, 3).mul(q(9, 4)), q(-3, 2));
        assert_eq!(q(-2, 3).div(q(-4, 3)), q(1, 2));
        assert_eq!(q(3, 7).div(q(-3, 7)), q(-1, 1));
        assert_eq!(q(-2, 3).pow(3), q(-8, 27));
        assert_eq!((q(4, 9).root(2), q(-8, 27).root(3), q(2, 1).root(2), q(-4, 1).root(2)), (q(2, 3), q(-2, 3), Q::NONE, Q::NONE));
        assert_eq!((q(-1, 2).floor(), q(7, 2).floor()), (Q::int(-1), Q::int(3)));
        assert!(!Q::ONE.div(Q::ZERO).known() && !Q::NONE.add(Q::ONE).known() && !Q::NONE.div(Q::ONE).known());
        // Too long
        let big = Q::int(i128::MAX / 2);
        assert!(!big.mul(big).known() && !big.add(big).add(big).known() && !Q::frac(1, i128::MAX).add(Q::frac(1, i128::MAX - 1)).known());
        assert_eq!(q(1, 3).cmp(q(2, 6)), Some(std::cmp::Ordering::Equal));
        assert!(Q::frac(1, 3).interval().width() < 2e-16 && Q::int(1 << 90).interval().width() == 0.0);
    }

    /// Sums and products are always in lowest terms, and right.
    #[test]
    fn random_fractions() {
        let mut s = 0x2545_f491_4f6c_dd1du64;
        let mut dice = || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s
        };
        let slow = |mut a: i128, mut b: i128| {
            while b != 0 {
                (a, b) = (b, a % b);
            }
            a.abs()
        };
        for _ in 0..20_000 {
            let mut one = || {
                let (bits, v) = (dice() % 36 + 2, dice());
                Q::frac(i128::from(v % (1 << bits)) - (1 << (bits - 1)), i128::from((v >> 7) % (1 << bits) + 1) * if v & 1 == 0 { 1 } else { 1 << 24 })
            };
            let (a, b) = (one(), one());
            for (r, n, d) in [(a.add(b), a.n * b.d + b.n * a.d, a.d * b.d), (a.mul(b), a.n * b.n, a.d * b.d)] {
                assert!(r.known() && r.d > 0 && slow(r.n, r.d) == 1, "{a:?} {b:?} {r:?}");
                let g = slow(n, d);
                assert_eq!((r.n, r.d), (n / g, d / g), "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn short_fractions_are_found() {
        for (n, d) in [(1, 3), (-2, 7), (355, 113), (22, 1), (0, 1), (7, 10), (-1, 1000), (99_991, 99_989), (123_457, 1000), (12_345_678, 100_000_000)] {
            let i = Q::frac(n, d).interval();
            assert_eq!(Q::within(i), Q::frac(n, d), "{n}/{d}");
            assert_eq!(Q::within(i.widened(i.mag() * 1e-16)), Q::frac(n, d), "{n}/{d}");
        }
        assert!(!Q::within(I::at(2.0).sqrt()).known());
        assert!(!Q::within(crate::interval::PI_I).known());
        assert!(!Q::within(crate::interval::ALL).known() && !Q::within(crate::interval::NONE).known());
    }
}
