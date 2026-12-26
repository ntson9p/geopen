//! Whole numbers and fractions of any size, without rounding.

use std::cmp::Ordering;

use crate::interval::I;
use crate::rational::Q;

/// A whole number. Small ones are kept as they are, large ones as digits to the base 2³², the lowest first.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Int(Repr);

/// Every number has only one form: `Large` is never used for one that fits into an `i64`.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Repr {
    Small(i64),
    Large(bool, Vec<u32>),
}
use Repr::{Large, Small};

fn trim(v: &mut Vec<u32>) {
    while v.last() == Some(&0) {
        v.pop();
    }
}
fn cmp_mag(a: &[u32], b: &[u32]) -> Ordering {
    a.len().cmp(&b.len()).then_with(|| a.iter().rev().cmp(b.iter().rev()))
}
fn add_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    let (a, b) = if a.len() < b.len() { (b, a) } else { (a, b) };
    let mut out = Vec::with_capacity(a.len() + 1);
    let mut c = 0u64;
    for (i, &d) in a.iter().enumerate() {
        c += u64::from(d) + u64::from(b.get(i).copied().unwrap_or(0));
        out.push(c as u32);
        c >>= 32;
    }
    out.push(c as u32);
    trim(&mut out);
    out
}
/// `a − b` for `a ≥ b`
fn sub_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len());
    let mut c = 0i64;
    for (i, &d) in a.iter().enumerate() {
        c += i64::from(d) - i64::from(b.get(i).copied().unwrap_or(0));
        out.push(c as u32);
        c >>= 32;
    }
    trim(&mut out);
    out
}
fn mul_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = vec![0u32; a.len() + b.len()];
    for (i, &x) in a.iter().enumerate() {
        let mut c = 0u64;
        for (j, &y) in b.iter().enumerate() {
            c += u64::from(x) * u64::from(y) + u64::from(out[i + j]);
            out[i + j] = c as u32;
            c >>= 32;
        }
        out[i + b.len()] = c as u32;
    }
    trim(&mut out);
    out
}
/// Quotient and remainder of a division by one digit
fn div_digit(a: &[u32], d: u32) -> (Vec<u32>, u32) {
    let mut q = vec![0; a.len()];
    let mut r = 0u64;
    for i in (0..a.len()).rev() {
        r = r << 32 | u64::from(a[i]);
        q[i] = (r / u64::from(d)) as u32;
        r %= u64::from(d);
    }
    trim(&mut q);
    (q, r as u32)
}
/// Long division (Knuth's algorithm D)
fn div_mag(a: &[u32], b: &[u32]) -> (Vec<u32>, Vec<u32>) {
    if cmp_mag(a, b) == Ordering::Less {
        return (vec![], a.to_vec());
    }
    if let [d] = b {
        let (q, r) = div_digit(a, *d);
        return (q, if r == 0 { vec![] } else { vec![r] });
    }
    // With a first digit of at least 2³¹, a guess of a digit is at most 2 too large.
    let s = b[b.len() - 1].leading_zeros();
    let shift = |v: &[u32]| {
        let mut out: Vec<u32> = Vec::with_capacity(v.len() + 1);
        let mut c = 0u64;
        for &d in v {
            c |= u64::from(d) << s;
            out.push(c as u32);
            c >>= 32;
        }
        out.push(c as u32);
        out
    };
    let (mut u, mut v) = (shift(a), shift(b));
    trim(&mut v);
    let n = v.len();
    let m = u.len() - n;
    let mut q = vec![0u32; m];
    let (v1, v2) = (u64::from(v[n - 1]), u64::from(v[n - 2]));
    for j in (0..m).rev() {
        let top = u64::from(u[j + n]) << 32 | u64::from(u[j + n - 1]);
        let (mut g, mut r) = (top / v1, top % v1);
        while g >> 32 != 0 || g * v2 > (r << 32 | u64::from(u[j + n - 2])) {
            g -= 1;
            r += v1;
            if r >> 32 != 0 {
                break;
            }
        }
        let (mut c, mut b) = (0u64, 0i64);
        for i in 0..n {
            c += g * u64::from(v[i]);
            b += i64::from(u[i + j]) - i64::from(c as u32);
            u[i + j] = b as u32;
            c >>= 32;
            b >>= 32;
        }
        b += i64::from(u[j + n]) - i64::from(c as u32);
        u[j + n] = b as u32;
        if b < 0 {
            // One too large: the divisor is added again.
            g -= 1;
            let mut c = 0u64;
            for i in 0..n {
                c += u64::from(u[i + j]) + u64::from(v[i]);
                u[i + j] = c as u32;
                c >>= 32;
            }
            u[j + n] = u[j + n].wrapping_add(c as u32);
        }
        q[j] = g as u32;
    }
    // The remainder, shifted back
    let mut r: Vec<u32> = (0..n).map(|i| (u64::from(u[i]) >> s | u64::from(u[i + 1]) << 32 >> s) as u32).collect();
    trim(&mut q);
    trim(&mut r);
    (q, r)
}
/// Many steps of Euclid's algorithm at once (Lehmer's method, Knuth's algorithm L): the first 62 binary digits of both numbers
/// tell most quotients. The result is `(p, q, r, s)` for the pair `p a + q b`, `r a + s b`, or None if they tell nothing. `a` must
/// be the larger number.
fn steps_at_once(a: &[u32], b: &[u32]) -> Option<[i64; 4]> {
    if cmp_mag(a, b) == Ordering::Less {
        return None;
    }
    let n = a.len();
    let digit = |v: &[u32], i: usize| n.checked_sub(i).and_then(|i| v.get(i)).map_or(0, |d| u128::from(*d));
    let top = |v: &[u32]| ((digit(v, 1) << 64 | digit(v, 2) << 32 | digit(v, 3)) << a[n - 1].leading_zeros() >> 34) as i64;
    let (mut x, mut y) = (top(a), top(b));
    let (mut p, mut q, mut r, mut s) = (1i64, 0i64, 0i64, 1i64);
    // The quotient is known if it is the same for the lowest and the highest numbers with these digits.
    while y + r != 0 && y + s != 0 {
        let k = (x + p) / (y + r);
        if k != (x + q) / (y + s) || k >= 1 << 31 {
            break;
        }
        let (t, u) = (p - k * r, q - k * s);
        if t.abs().max(u.abs()) >= 1 << 30 {
            break;
        }
        (p, q, r, s) = (r, s, t, u);
        (x, y) = (y, x - k * y);
    }
    (q != 0).then_some([p, q, r, s])
}
/// `p a + q b`, which is not negative, for `p` and `q` with different signs below 2³⁰
fn mix_mag(a: &[u32], b: &[u32], p: i64, q: i64) -> Vec<u32> {
    let mut c = 0i64;
    let mut out: Vec<u32> = Vec::with_capacity(a.len());
    for (i, d) in a.iter().enumerate() {
        c += p * i64::from(*d) + q * i64::from(b.get(i).copied().unwrap_or(0));
        out.push(c as u32);
        c >>= 32;
    }
    trim(&mut out);
    out
}

#[allow(clippy::should_implement_trait)] // `a.add(&b)` reads like the other steps
impl Int {
    pub const ZERO: Int = Int(Small(0));
    pub const ONE: Int = Int(Small(1));

    pub fn of(v: i64) -> Int {
        Int(Small(v))
    }
    pub fn wide(v: i128) -> Int {
        match i64::try_from(v) {
            Ok(v) => Int(Small(v)),
            _ => Int::make(v < 0, (0..4).map(|i| (v.unsigned_abs() >> (32 * i)) as u32).collect()),
        }
    }
    fn make(neg: bool, mut v: Vec<u32>) -> Int {
        trim(&mut v);
        if v.len() <= 2 {
            let m = v.iter().rev().fold(0i128, |s, &d| s << 32 | i128::from(d));
            if let Ok(v) = i64::try_from(if neg { -m } else { m }) {
                return Int(Small(v));
            }
        }
        Int(Large(neg, v))
    }
    /// Sign and digits
    fn parts(&self) -> (bool, std::borrow::Cow<'_, [u32]>) {
        match &self.0 {
            Small(v) => {
                let m = v.unsigned_abs();
                let mut d = vec![m as u32, (m >> 32) as u32];
                trim(&mut d);
                (*v < 0, d.into())
            }
            Large(n, d) => (*n, d.into()),
        }
    }
    pub fn small(&self) -> Option<i64> {
        if let Small(v) = self.0 { Some(v) } else { None }
    }
    pub fn wide_value(&self) -> Option<i128> {
        match &self.0 {
            Small(v) => Some(i128::from(*v)),
            Large(n, d) if d.len() < 4 || d.len() == 4 && d[3] < 1 << 31 => {
                let m = d.iter().rev().fold(0i128, |s, &d| s << 32 | i128::from(d));
                Some(if *n { -m } else { m })
            }
            _ => None,
        }
    }
    pub fn is_zero(&self) -> bool {
        self.0 == Small(0)
    }
    pub fn is_one(&self) -> bool {
        self.0 == Small(1)
    }
    pub fn is_even(&self) -> bool {
        match &self.0 {
            Small(v) => v % 2 == 0,
            Large(_, d) => d[0] % 2 == 0,
        }
    }
    pub fn sign(&self) -> i32 {
        match &self.0 {
            Small(v) => v.signum() as i32,
            Large(n, _) => if *n { -1 } else { 1 },
        }
    }
    pub fn neg(&self) -> Int {
        match &self.0 {
            Small(v) if *v != i64::MIN => Int(Small(-v)),
            _ => {
                let (n, d) = self.parts();
                Int::make(!n, d.into_owned())
            }
        }
    }
    pub fn abs(&self) -> Int {
        if self.sign() < 0 { self.neg() } else { self.clone() }
    }
    pub fn add(&self, o: &Int) -> Int {
        if let (Small(a), Small(b)) = (&self.0, &o.0) {
            return Int::wide(i128::from(*a) + i128::from(*b));
        }
        let ((n, a), (m, b)) = (self.parts(), o.parts());
        if n == m {
            return Int::make(n, add_mag(&a, &b));
        }
        if cmp_mag(&a, &b) == Ordering::Less { Int::make(m, sub_mag(&b, &a)) } else { Int::make(n, sub_mag(&a, &b)) }
    }
    pub fn sub(&self, o: &Int) -> Int {
        self.add(&o.neg())
    }
    pub fn mul(&self, o: &Int) -> Int {
        if let (Small(a), Small(b)) = (&self.0, &o.0) {
            return Int::wide(i128::from(*a) * i128::from(*b));
        }
        let ((n, a), (m, b)) = (self.parts(), o.parts());
        super::burn(1 + a.len() * b.len() / 25);
        Int::make(n != m, mul_mag(&a, &b))
    }
    /// Quotient, rounded towards 0, and remainder with the sign of this number. `o` is not 0.
    pub fn div_rem(&self, o: &Int) -> (Int, Int) {
        if let (Small(a), Small(b)) = (&self.0, &o.0) {
            let (a, b) = (i128::from(*a), i128::from(*b));
            return (Int::wide(a / b), Int::wide(a % b));
        }
        let ((n, a), (m, b)) = (self.parts(), o.parts());
        super::burn(1 + (a.len().saturating_sub(b.len()) + 1) * b.len() / 25);
        let (q, r) = div_mag(&a, &b);
        (Int::make(n != m, q), Int::make(n, r))
    }
    /// The quotient if there is no remainder
    pub fn div_exact(&self, o: &Int) -> Option<Int> {
        if o.is_zero() {
            return None;
        }
        let (q, r) = self.div_rem(o);
        r.is_zero().then_some(q)
    }
    /// The remainder between 0 and `m`
    pub fn modulo(&self, m: &Int) -> Int {
        let r = self.div_rem(m).1;
        if r.sign() < 0 { r.add(m) } else { r }
    }
    pub fn mod_small(&self, m: u32) -> u32 {
        let (n, d) = self.parts();
        super::burn(d.len() / 4);
        let r = d.iter().rev().fold(0, |r, &d| (r << 32 | u64::from(d)) % u64::from(m)) as u32;
        if n && r > 0 { m - r } else { r }
    }
    pub fn gcd(&self, o: &Int) -> Int {
        let (mut a, mut b) = (self.abs(), o.abs());
        loop {
            if let (Small(x), Small(y)) = (&a.0, &b.0) {
                let (mut x, mut y) = (*x, *y);
                while y != 0 {
                    (x, y) = (y, x % y);
                }
                return Int::of(x);
            }
            if b.is_zero() {
                return a;
            }
            if let (Large(_, x), Large(_, y)) = (&a.0, &b.0)
                && let Some([p, q, r, s]) = steps_at_once(x, y)
            {
                super::burn(3 + x.len() / 12);
                (a, b) = (Int::make(false, mix_mag(x, y, p, q)), Int::make(false, mix_mag(x, y, r, s)));
                continue;
            }
            let r = a.div_rem(&b).1;
            (a, b) = (b, r);
        }
    }
    pub fn pow(&self, mut n: u32) -> Int {
        let (mut out, mut sq) = (Int::ONE, self.clone());
        loop {
            if n & 1 == 1 {
                out = out.mul(&sq);
            }
            n >>= 1;
            if n == 0 {
                return out;
            }
            sq = sq.mul(&sq);
        }
    }
    /// Number of binary digits
    pub fn bits(&self) -> usize {
        match &self.0 {
            Small(v) => 64 - v.unsigned_abs().leading_zeros() as usize,
            Large(_, d) => d.len() * 32 - d[d.len() - 1].leading_zeros() as usize,
        }
    }
    /// The largest whole number whose n-th power is not larger, for a number that is not negative
    pub fn root_floor(&self, n: u32) -> Int {
        if self.sign() <= 0 || n == 1 {
            return self.clone();
        }
        // Newton's method from above
        let mut x = Int::ONE.shl(self.bits().div_ceil(n as usize));
        let k = Int::of(i64::from(n));
        loop {
            let y = x.mul(&Int::of(i64::from(n) - 1)).add(&self.div_rem(&x.pow(n - 1)).0).div_rem(&k).0;
            if y >= x {
                return x;
            }
            x = y;
        }
    }
    /// The n-th root if it is a whole number
    pub fn root(&self, n: u32) -> Option<Int> {
        if self.sign() < 0 {
            return if n % 2 == 1 { Some(self.neg().root(n)?.neg()) } else { None };
        }
        let r = self.root_floor(n);
        (r.pow(n) == *self).then_some(r)
    }
    /// The smallest whole number that this one is a power of, and which power: 64 = 2⁶. For positive numbers
    pub fn power(&self) -> (Int, u32) {
        let prime = |n: u32| n > 1 && (2..).take_while(|k| k * k <= n).all(|k| !n.is_multiple_of(k));
        // Fermat: for a prime number q = k p + 1, the (q − 1)/p-th power of a p-th power leaves the remainder 0 or 1.
        let could = |v: &Int, p: u32| {
            (1..).map(|k| k * p + 1).filter(|&q| prime(q)).take(3).all(|q| {
                let (mut r, mut n, mut out) = (u64::from(v.mod_small(q)), (q - 1) / p, 1);
                while n > 0 {
                    if n & 1 == 1 {
                        out = out * r % u64::from(q);
                    }
                    (r, n) = (r * r % u64::from(q), n >> 1);
                }
                out <= 1
            })
        };
        let (mut v, mut n, mut p) = (self.clone(), 1, 2);
        while (p as usize) < v.bits() {
            match if could(&v, p) { v.root(p) } else { None } {
                Some(r) => (v, n) = (r, n * p),
                None => p = (p + 1..).find(|&p| prime(p)).unwrap_or(u32::MAX),
            }
        }
        (v, n)
    }
    pub fn shl(&self, n: usize) -> Int {
        let (neg, d) = self.parts();
        let mut v = vec![0; n / 32];
        let s = n % 32;
        let mut c = 0u64;
        for &d in d.iter() {
            c |= u64::from(d) << s;
            v.push(c as u32);
            c >>= 32;
        }
        v.push(c as u32);
        Int::make(neg, v)
    }
    /// The number between two numbers of the machine
    pub fn interval(&self) -> I {
        if let Small(v) = self.0 {
            let f = v as f64;
            if f as i128 == i128::from(v) {
                return I::at(f);
            }
        }
        let (neg, d) = self.parts();
        // The first 53 binary digits; the others make it larger, but not by a whole unit of the last one.
        let cut = self.bits().saturating_sub(53);
        let top = (0..3).rev().fold(0u128, |s, i| s << 32 | u128::from(d.get(cut / 32 + i).copied().unwrap_or(0))) >> (cut % 32);
        let top = (top & ((1 << 53) - 1)) as f64;
        let rest = (0..cut).any(|i| d[i / 32] >> (i % 32) & 1 == 1);
        let unit = if cut > 1023 { f64::INFINITY } else { 2f64.powi(cut as i32) };
        let lo = (top * unit).min(f64::MAX);
        let hi = if rest { (top + 1.0) * unit } else { top * unit };
        if neg { I::new(-hi, -lo) } else { I::new(lo, hi) }
    }
    pub fn parse(s: &str) -> Option<Int> {
        let (neg, s) = s.strip_prefix('-').map_or((false, s), |s| (true, s));
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let mut d: Vec<u32> = vec![];
        for part in s.as_bytes().chunks(9) {
            let mut c = part.iter().fold(0u64, |v, b| v * 10 + u64::from(b - b'0'));
            let k = 10u64.pow(part.len() as u32);
            for x in &mut d {
                c += u64::from(*x) * k;
                *x = c as u32;
                c >>= 32;
            }
            d.push(c as u32);
        }
        Some(Int::make(neg, d))
    }
}

impl PartialOrd for Int {
    fn partial_cmp(&self, o: &Int) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Int {
    fn cmp(&self, o: &Int) -> Ordering {
        if let (Small(a), Small(b)) = (&self.0, &o.0) {
            return a.cmp(b);
        }
        let ((n, a), (m, b)) = (self.parts(), o.parts());
        match (n, m) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => cmp_mag(&a, &b),
            (true, true) => cmp_mag(&b, &a),
        }
    }
}
impl std::fmt::Display for Int {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Large(neg, d) = &self.0 else {
            let Small(v) = self.0 else { return Ok(()) };
            return write!(f, "{v}");
        };
        let (mut d, mut parts) = (d.clone(), vec![]);
        while !d.is_empty() {
            let (q, r) = div_digit(&d, 1_000_000_000);
            parts.push(r);
            d = q;
        }
        let mut s = if *neg { String::from("-") } else { String::new() };
        s.push_str(&parts.last().copied().unwrap_or(0).to_string());
        parts.iter().rev().skip(1).for_each(|p| s.push_str(&format!("{p:09}")));
        f.write_str(&s)
    }
}
impl std::fmt::Debug for Int {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self}")
    }
}

/// A fraction in lowest terms with a positive denominator
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Rat {
    pub n: Int,
    pub d: Int,
}

#[allow(clippy::should_implement_trait)]
impl Rat {
    pub const ZERO: Rat = Rat { n: Int::ZERO, d: Int::ONE };
    pub const ONE: Rat = Rat { n: Int::ONE, d: Int::ONE };

    pub fn int(v: i64) -> Rat {
        Rat { n: Int::of(v), d: Int::ONE }
    }
    pub fn whole(n: Int) -> Rat {
        Rat { n, d: Int::ONE }
    }
    /// `d` is not 0.
    pub fn new(n: Int, d: Int) -> Rat {
        if d.is_one() {
            return Rat { n, d };
        }
        let g = n.gcd(&d);
        let g = if d.sign() < 0 { g.neg() } else { g };
        if g.is_one() { Rat { n, d } } else { Rat { n: n.div_rem(&g).0, d: d.div_rem(&g).0 } }
    }
    pub fn frac(n: i64, d: i64) -> Rat {
        Rat::new(Int::of(n), Int::of(d))
    }
    pub fn of(q: Q) -> Option<Rat> {
        q.known().then(|| Rat::new(Int::wide(q.n), Int::wide(q.d)))
    }
    pub fn q(&self) -> Q {
        match (self.n.wide_value(), self.d.wide_value()) {
            // Numbers of this size are not used any further without checks, so it stays small enough.
            (Some(n), Some(d)) if self.n.bits() < 120 && self.d.bits() < 120 => Q { n, d },
            _ => Q::NONE,
        }
    }
    pub fn is_zero(&self) -> bool {
        self.n.is_zero()
    }
    pub fn is_one(&self) -> bool {
        self.n.is_one() && self.d.is_one()
    }
    pub fn is_whole(&self) -> bool {
        self.d.is_one()
    }
    pub fn small(&self) -> Option<i64> {
        self.n.small().filter(|_| self.is_whole())
    }
    pub fn sign(&self) -> i32 {
        self.n.sign()
    }
    pub fn neg(&self) -> Rat {
        Rat { n: self.n.neg(), d: self.d.clone() }
    }
    pub fn abs(&self) -> Rat {
        Rat { n: self.n.abs(), d: self.d.clone() }
    }
    pub fn add(&self, o: &Rat) -> Rat {
        if self.d == o.d {
            return Rat::new(self.n.add(&o.n), self.d.clone());
        }
        Rat::new(self.n.mul(&o.d).add(&o.n.mul(&self.d)), self.d.mul(&o.d))
    }
    pub fn sub(&self, o: &Rat) -> Rat {
        self.add(&o.neg())
    }
    pub fn mul(&self, o: &Rat) -> Rat {
        Rat::new(self.n.mul(&o.n), self.d.mul(&o.d))
    }
    /// `o` is not 0.
    pub fn div(&self, o: &Rat) -> Rat {
        Rat::new(self.n.mul(&o.d), self.d.mul(&o.n))
    }
    pub fn inv(&self) -> Rat {
        Rat::ONE.div(self)
    }
    /// A whole power; for a negative one the number is not 0.
    pub fn pow(&self, n: i32) -> Rat {
        let k = n.unsigned_abs();
        let r = Rat { n: self.n.pow(k), d: self.d.pow(k) };
        if n < 0 { r.inv() } else { r }
    }
    pub fn floor(&self) -> Int {
        let (q, r) = self.n.div_rem(&self.d);
        if r.sign() < 0 { q.sub(&Int::ONE) } else { q }
    }
    pub fn interval(&self) -> I {
        let (n, d) = (self.n.interval(), self.d.interval());
        if n.is_finite() && d.is_finite() {
            return n.div(d);
        }
        // Both are cut to a size that the machine has.
        let cut = Int::ONE.shl(self.n.bits().max(self.d.bits()).saturating_sub(1000));
        let near = |v: &Int| {
            let q = v.div_rem(&cut).0;
            q.sub(&Int::ONE).interval().or(q.add(&Int::ONE).interval())
        };
        near(&self.n).div(near(&self.d))
    }
    /// Written with a decimal point, if it ends: 1/8 is 0.125.
    pub fn decimal(&self) -> Option<String> {
        if self.is_whole() {
            return Some(self.n.to_string());
        }
        let (mut d, mut places) = (self.d.clone(), 0);
        for p in [2, 5] {
            let mut k = 0;
            while let Some(q) = d.div_exact(&Int::of(p)) {
                (d, k) = (q, k + 1);
            }
            places = places.max(k);
        }
        if !d.is_one() {
            return None;
        }
        let n = self.n.abs().mul(&Int::of(10).pow(places as u32)).div_exact(&self.d)?.to_string();
        let n = format!("{n:0>w$}", w = places + 1);
        let (a, b) = n.split_at(n.len() - places);
        Some(format!("{}{a}.{b}", if self.sign() < 0 { "-" } else { "" }))
    }
    pub fn bits(&self) -> usize {
        self.n.bits() + self.d.bits()
    }
}
impl PartialOrd for Rat {
    fn partial_cmp(&self, o: &Rat) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Rat {
    fn cmp(&self, o: &Rat) -> Ordering {
        self.n.mul(&o.d).cmp(&o.n.mul(&self.d))
    }
}
impl std::fmt::Display for Rat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.d.is_one() { write!(f, "{}", self.n) } else { write!(f, "{}/{}", self.n, self.d) }
    }
}
impl std::fmt::Debug for Rat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rng(seed: u64) -> impl FnMut() -> u64 {
        let mut x = seed;
        move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        }
    }
    /// A number of up to `n` digits to the base 2³², often with digits at the edge
    fn any(r: &mut impl FnMut() -> u64, n: u64) -> Int {
        let (k, neg) = (r() % (n + 1), r() % 2 == 0);
        let v = (0..k).map(|_| match r() % 5 {
            0 => 0,
            1 => u32::MAX,
            2 => 1 << 31,
            _ => (r() >> 20) as u32,
        });
        Int::make(neg, v.collect())
    }

    #[test]
    fn small_ones_like_the_machine() {
        let mut r = rng(7);
        let edge = [0, 1, -1, 2, i64::MAX, i64::MIN, i64::MAX - 1, i64::MIN + 1, 1 << 32, -(1 << 32), u32::MAX as i64];
        for i in 0..200_000 {
            let mut one = || if r() % 3 == 0 { edge[(r() % 11) as usize] } else { (r() as i64) >> (r() % 64) };
            let (a, b) = (one(), one());
            let (x, y) = (Int::of(a), Int::of(b));
            let (a, b) = (i128::from(a), i128::from(b));
            assert_eq!(x.add(&y), Int::wide(a + b), "{i}: {a} {b}");
            assert_eq!(x.sub(&y), Int::wide(a - b));
            assert_eq!(x.mul(&y), Int::wide(a * b));
            assert_eq!(x.mul(&y).wide_value(), Some(a * b));
            assert_eq!(x.cmp(&y), a.cmp(&b));
            assert_eq!(x.neg(), Int::wide(-a));
            assert_eq!(Int::parse(&(a * b).to_string()), Some(Int::wide(a * b)));
            assert_eq!(Int::wide(a * b).to_string(), (a * b).to_string());
            if b != 0 {
                assert_eq!(x.div_rem(&y), (Int::wide(a / b), Int::wide(a % b)));
                let p = Int::wide(a * b + b.signum());
                assert_eq!(p.div_rem(&y), (Int::wide((a * b + b.signum()) / b), Int::wide((a * b + b.signum()) % b)));
            }
        }
    }

    #[test]
    fn large_ones_keep_the_laws() {
        let mut r = rng(99);
        for _ in 0..60_000 {
            let (a, b, c) = (any(&mut r, 9), any(&mut r, 6), any(&mut r, 5));
            assert_eq!(a.add(&b).sub(&b), a);
            assert_eq!(a.mul(&b), b.mul(&a));
            assert_eq!(a.add(&b).mul(&c), a.mul(&c).add(&b.mul(&c)));
            assert_eq!(a.cmp(&b), a.sub(&b).sign().cmp(&0));
            assert_eq!(Int::parse(&a.to_string()).unwrap(), a);
            if !b.is_zero() {
                let (q, s) = a.div_rem(&b);
                assert_eq!(q.mul(&b).add(&s), a);
                assert!(s.abs() < b.abs() && (s.is_zero() || s.sign() == a.sign()), "{a} {b}");
                assert_eq!(a.mul(&b).div_exact(&b).unwrap(), a);
                let g = a.gcd(&b);
                assert!(a.div_exact(&g).unwrap().gcd(&b.div_exact(&g).unwrap()).is_one());
                assert_eq!(a.modulo(&b.abs()).sub(&a).modulo(&b.abs()), Int::ZERO);
            }
            assert_eq!(u64::from(a.mod_small(1_000_003)), a.modulo(&Int::of(1_000_003)).small().unwrap() as u64);
            let i = a.interval();
            assert!(i.lo <= i.hi && (!i.is_finite() || i.width() <= 2.3e-16 * i.mag()), "{a}: {i:?}");
        }
    }

    #[test]
    fn common_divisors_like_step_by_step() {
        let slow = |a: &Int, b: &Int| {
            let (mut a, mut b) = (a.abs(), b.abs());
            while !b.is_zero() {
                (a, b) = (b.clone(), a.div_rem(&b).1);
            }
            a
        };
        let mut r = rng(31);
        for i in 0..5000 {
            let (a, b, c) = (any(&mut r, 8), any(&mut r, 8), any(&mut r, 4));
            let (a, b) = (a.mul(&c), if i % 3 == 0 { a.mul(&b).add(&c) } else { b.mul(&c) });
            assert_eq!(a.gcd(&b), slow(&a, &b), "{a} {b}");
        }
        // Fibonacci's numbers need the most steps, and numbers beside each other the largest quotients.
        let (mut a, mut b) = (Int::ZERO, Int::ONE);
        for i in 0..1000 {
            (a, b) = (b.clone(), a.add(&b));
            if i % 20 > 0 {
                continue;
            }
            let c = b.mul(&b).add(&a);
            for (x, y) in [(&a, &b), (&b, &a), (&c, &b), (&b, &c), (&b.add(&Int::ONE), &b), (&b, &b)] {
                assert_eq!(x.gcd(y), slow(x, y), "{x} {y}");
            }
        }
    }

    #[test]
    fn between_two_numbers_of_the_machine() {
        // 2⁵³ + 1 is the first whole number that the machine does not have.
        let i = Int::of((1 << 53) + 1).interval();
        assert_eq!((i.lo, i.hi), (9007199254740992.0, 9007199254740994.0));
        assert_eq!(Int::of(1 << 60).interval(), I::at(2f64.powi(60)));
        let big = Int::of(10).pow(400);
        assert_eq!((big.interval().lo, big.interval().hi), (f64::MAX, f64::INFINITY));
        let r = Rat::new(big.add(&Int::ONE), big.mul(&Int::of(3))).interval();
        assert!(r.has(1.0 / 3.0) && r.width() < 1e-13, "{r:?}");
        assert_eq!(Rat::new(big.clone(), big.mul(&Int::of(4))).interval(), I::at(0.25));
        for (n, d) in [(1, 3), (-2, 7), (10, 5), (0, 9)] {
            assert_eq!(Rat::frac(n, d).interval(), Q::frac(n.into(), d.into()).interval());
        }
    }

    #[test]
    fn roots() {
        let mut r = rng(5);
        for _ in 0..3000 {
            let a = any(&mut r, 5).abs();
            for n in [2, 3, 5] {
                let q = a.root_floor(n);
                assert!(q.pow(n) <= a && q.add(&Int::ONE).pow(n) > a, "{a} {n}");
                assert_eq!(a.pow(n).root(n), Some(a.clone()));
            }
        }
        for (b, n) in [(2, 1), (2, 6), (10, 2000), (6, 35), (7, 12), (15, 1), (99, 77), (3, 1009)] {
            assert_eq!(Int::of(b).pow(n).power(), (Int::of(b), n));
        }
        assert_eq!((Int::of(1).power(), Int::of(10).pow(500).add(&Int::ONE).power().1), ((Int::of(1), 1), 1));
        assert_eq!((Int::of(-27).root(3), Int::of(-4).root(2), Int::of(8).root(2)), (Some(Int::of(-3)), None, None));
    }

    #[test]
    fn fractions() {
        let mut r = rng(11);
        for _ in 0..20_000 {
            let mut one = || Rat::new(any(&mut r, 3), any(&mut r, 3).abs().add(&Int::ONE));
            let (a, b, c) = (one(), one(), one());
            assert_eq!(a.add(&b).mul(&c), a.mul(&c).add(&b.mul(&c)));
            assert_eq!(a.sub(&a), Rat::ZERO);
            if !b.is_zero() {
                assert_eq!(a.div(&b).mul(&b), a);
            }
            let f = Rat::whole(a.floor());
            assert!(f <= a && a < f.add(&Rat::ONE));
        }
        assert_eq!(Rat::frac(6, -8).to_string(), "-3/4");
        assert_eq!((Rat::frac(2, 3).pow(-3), Rat::frac(-7, 2).floor()), (Rat::frac(27, 8), Int::of(-4)));
    }
}
