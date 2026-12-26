//! Formulas as quotients of polynomials. Their letters are x, π, √2, sin(x) and everything else that is not a sum or a
//! product: the "kernels". Two formulas are the same if their difference has the numerator 0.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::rc::Rc;

use super::int::{Int, Rat};
use super::poly::{self, Poly};
use super::spend;
use super::solve::{Parts, PartsOf};
use super::zeros::One;
use crate::calculus::Spot;
use crate::expr::{Expr, Func};
use crate::interval::{I, ONE, PI_I};

/// The number of a kernel in the list of all kernels of a calculation
pub type K = u32;

#[derive(Clone, Debug, PartialEq)]
pub enum Kernel {
    /// x, y or z
    Var(u8),
    /// Any other letter
    Letter(Rc<str>),
    Pi,
    /// A number that is known only as one of the machine: its bits
    Real(u64),
    /// A zero of a polynomial that has no short formula: the polynomial, which zero it is from the left, and the bits of
    /// its limits
    Zero(Poly, u32, [u64; 2]),
    /// A whole number that stands under a root: √2 is its power 1/2. In a product, the power is always between 0 and 1.
    Base(Int),
    /// e to the power of this. All of its powers are used.
    Exp(Frac),
    /// The root of a formula that is not a number. In a product, its power is below the first number.
    Root(u32, Sum),
    Abs(Sum),
    /// Everything else: ln, sin, cos, arctan …
    Fn(Func, Vec<Frac>),
}

struct Entry {
    kernel: Rc<Kernel>,
    /// Is it a number?
    fixed: bool,
}

thread_local! {
    static TABLE: RefCell<Vec<Entry>> = const { RefCell::new(vec![]) };
    static SEEN: RefCell<Seen> = const { RefCell::new(Seen { signs: vec![], places: vec![], spots: vec![], zeros: vec![], parts: vec![] }) };
}
/// The sign of a formula at some places, from left to right, and before, between and after them. None where it has no value
#[derive(Clone)]
pub struct Signs {
    pub at: Vec<Frac>,
    pub on: Vec<Option<i32>>,
    pub open: Vec<Option<i32>>,
}
/// What was found out: the signs of a formula between two numbers, and the places that are known only by their digits, each
/// with a formula that is 0 there. f′ > 0, f′ < 0 and f′ = 0 ask the same questions.
#[derive(Default)]
pub struct Seen {
    pub signs: Vec<(Expr, [u64; 2], Option<Signs>)>,
    pub places: Vec<(Sum, I, Frac)>,
    /// Where the engine sees 0 between two numbers
    pub spots: Vec<(Expr, [u64; 2], Rc<Vec<Spot>>)>,
    /// All zeros of a formula. If they were not found: how many steps there were for that
    pub zeros: Vec<(Sum, K, Result<Vec<One>, usize>)>,
    pub(super) parts: Vec<(PartsOf, Result<Rc<Parts>, usize>)>,
}
pub fn seen_so_far<T>(f: impl FnOnce(&mut Seen) -> T) -> T {
    SEEN.with_borrow_mut(f)
}

/// Runs a calculation with its own list of kernels.
pub fn with_table<T>(f: impl FnOnce() -> T) -> T {
    let before = (TABLE.take(), SEEN.take());
    let r = f();
    TABLE.replace(before.0);
    SEEN.replace(before.1);
    r
}

pub fn number_of(kernel: Kernel) -> K {
    if let Some(k) = TABLE.with_borrow(|t| t.iter().position(|e| *e.kernel == kernel)) {
        return k as K;
    }
    let fixed = match &kernel {
        Kernel::Var(_) | Kernel::Letter(_) => false,
        Kernel::Pi | Kernel::Real(_) | Kernel::Zero(..) | Kernel::Base(_) => true,
        Kernel::Exp(u) => u.is_fixed(),
        Kernel::Root(_, u) | Kernel::Abs(u) => u.is_fixed(),
        Kernel::Fn(_, v) => v.iter().all(Frac::is_fixed),
    };
    TABLE.with_borrow_mut(|t| {
        t.push(Entry { kernel: Rc::new(kernel), fixed });
        t.len() as K - 1
    })
}
pub fn kernel(k: K) -> Rc<Kernel> {
    // Whatever is done with formulas comes along here, so this is where the work is counted.
    super::burn(3);
    TABLE.with_borrow(|t| t[k as usize].kernel.clone())
}
pub fn is_fixed(k: K) -> bool {
    TABLE.with_borrow(|t| t[k as usize].fixed)
}

/// An exponent, a small fraction in lowest terms
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Power {
    pub n: i64,
    pub d: i64,
}

#[allow(clippy::should_implement_trait)]
impl Power {
    pub const ONE: Power = Power { n: 1, d: 1 };

    pub fn int(n: i64) -> Power {
        Power { n, d: 1 }
    }
    /// None if the numbers are too large to be of any use
    pub fn new(n: i64, d: i64) -> Option<Power> {
        let g = Int::of(n).gcd(&Int::of(d)).small()?.max(1);
        let (n, d) = (n / g, d / g);
        (n.abs() < 1 << 20 && d < 1 << 20).then_some(Power { n, d })
    }
    pub fn of(r: &Rat) -> Option<Power> {
        Power::new(r.n.small()?, r.d.small()?)
    }
    pub fn rat(self) -> Rat {
        Rat::frac(self.n, self.d)
    }
    pub fn add(self, o: Power) -> Option<Power> {
        Power::new(self.n * o.d + o.n * self.d, self.d * o.d)
    }
    pub fn mul(self, o: Power) -> Option<Power> {
        Power::new(self.n * o.n, self.d * o.d)
    }
    pub fn floor(self) -> i64 {
        self.n.div_euclid(self.d)
    }
}
impl PartialOrd for Power {
    fn partial_cmp(&self, o: &Power) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Power {
    fn cmp(&self, o: &Power) -> Ordering {
        (self.n * o.d).cmp(&(o.n * self.d))
    }
}

/// A product of powers of kernels, sorted by their numbers. Every power is above 0.
pub type Mono = Vec<(K, Power)>;

/// The kernel with the highest number counts first. This order stays the same if both are multiplied by the same.
pub fn compare(a: &Mono, b: &Mono) -> Ordering {
    let (mut i, mut j) = (a.iter().rev(), b.iter().rev());
    loop {
        match (i.next(), j.next()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(p), Some(q)) => match p.0.cmp(&q.0).then(p.1.cmp(&q.1)) {
                Ordering::Equal => {}
                o => return o,
            },
        }
    }
}

fn join(a: &Mono, b: &Mono) -> Option<Mono> {
    let mut out = Vec::with_capacity(a.len() + b.len());
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        match (a.get(i), b.get(j)) {
            (Some(p), Some(q)) if p.0 == q.0 => {
                out.push((p.0, p.1.add(q.1)?));
                i += 1;
                j += 1;
            }
            (Some(p), q) if q.is_none_or(|q| p.0 < q.0) => {
                out.push(*p);
                i += 1;
            }
            (_, Some(q)) => {
                out.push(*q);
                j += 1;
            }
            _ => return None,
        }
    }
    Some(out)
}
/// `a / b` if it is a product again
fn part(a: &Mono, b: &Mono) -> Option<Mono> {
    let mut out = a.clone();
    for (k, e) in b {
        let p = out.iter_mut().find(|p| p.0 == *k)?;
        p.1 = p.1.add(Power { n: -e.n, d: e.d })?;
        if p.1.n < 0 {
            return None;
        }
    }
    out.retain(|p| p.1.n > 0);
    Some(out)
}

/// A polynomial: products with their factors, sorted, none of them 0
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Sum(pub Vec<(Mono, Rat)>);

#[allow(clippy::should_implement_trait)]
impl Sum {
    pub fn zero() -> Sum {
        Sum(vec![])
    }
    pub fn rat(r: Rat) -> Sum {
        Sum(if r.is_zero() { vec![] } else { vec![(vec![], r)] })
    }
    pub fn one() -> Sum {
        Sum::rat(Rat::ONE)
    }
    pub fn kernel(k: K) -> Sum {
        Sum(vec![(vec![(k, Power::ONE)], Rat::ONE)])
    }
    fn collect(mut v: Vec<(Mono, Rat)>) -> Sum {
        v.sort_by(|a, b| compare(&a.0, &b.0));
        let mut out: Vec<(Mono, Rat)> = Vec::with_capacity(v.len());
        for (m, c) in v {
            match out.last_mut() {
                Some(l) if l.0 == m => l.1 = l.1.add(&c),
                _ => out.push((m, c)),
            }
            if out.last().is_some_and(|l| l.1.is_zero()) {
                out.pop();
            }
        }
        Sum(out)
    }
    pub fn is_zero(&self) -> bool {
        self.0.is_empty()
    }
    /// The number, if it is one without roots
    pub fn as_rat(&self) -> Option<Rat> {
        match &self.0[..] {
            [] => Some(Rat::ZERO),
            [(m, c)] if m.is_empty() => Some(c.clone()),
            _ => None,
        }
    }
    pub fn is_one(&self) -> bool {
        self.as_rat().is_some_and(|r| r.is_one())
    }
    pub fn is_fixed(&self) -> bool {
        self.0.iter().all(|t| t.0.iter().all(|p| is_fixed(p.0)))
    }
    pub fn kernels(&self) -> Vec<K> {
        let mut v: Vec<K> = self.0.iter().flat_map(|t| t.0.iter().map(|p| p.0)).collect();
        v.sort_unstable();
        v.dedup();
        v
    }
    pub fn neg(&self) -> Sum {
        self.scale(&Rat::int(-1))
    }
    pub fn scale(&self, k: &Rat) -> Sum {
        if k.is_zero() { Sum::zero() } else { Sum(self.0.iter().map(|(m, c)| (m.clone(), c.mul(k))).collect()) }
    }
    pub fn add(&self, o: &Sum) -> Sum {
        let mut out = Vec::with_capacity(self.0.len() + o.0.len());
        let (mut i, mut j) = (self.0.iter().peekable(), o.0.iter().peekable());
        loop {
            let c = match (i.peek(), j.peek()) {
                (None, None) => return Sum(out),
                (Some(a), Some(b)) => compare(&a.0, &b.0),
                (Some(_), None) => Ordering::Less,
                _ => Ordering::Greater,
            };
            match c {
                Ordering::Less => out.extend(i.next().cloned()),
                Ordering::Greater => out.extend(j.next().cloned()),
                Ordering::Equal => {
                    if let (Some(a), Some(b)) = (i.next(), j.next()) {
                        let s = a.1.add(&b.1);
                        if !s.is_zero() {
                            out.push((a.0.clone(), s));
                        }
                    }
                }
            }
        }
    }
    pub fn sub(&self, o: &Sum) -> Sum {
        self.add(&o.neg())
    }
    /// The same without a copy of every term
    fn minus(self, o: Sum) -> Sum {
        let mut out = Vec::with_capacity(self.0.len() + o.0.len());
        let (mut i, mut j) = (self.0.into_iter().peekable(), o.0.into_iter().peekable());
        loop {
            let c = match (i.peek(), j.peek()) {
                (None, None) => return Sum(out),
                (Some(a), Some(b)) => compare(&a.0, &b.0),
                (Some(_), None) => Ordering::Less,
                _ => Ordering::Greater,
            };
            let a = if c == Ordering::Greater { None } else { i.next() };
            let b = if c == Ordering::Less { None } else { j.next() };
            match (a, b) {
                (Some((m, a)), Some((_, b))) => {
                    let s = a.sub(&b);
                    if !s.is_zero() {
                        out.push((m, s));
                    }
                }
                (a, b) => {
                    out.extend(a);
                    out.extend(b.map(|(m, b)| (m, b.neg())));
                }
            }
        }
    }
    /// The product of polynomials whose letters mean nothing. This is what common factors and divisions need.
    pub fn times(&self, o: &Sum) -> Option<Sum> {
        self.each(o, |m, c, out| {
            out.push((m, c));
            Some(())
        })
    }
    /// The same with whole numbers and the number by which all others are multiplied for that
    fn whole(&self) -> (std::borrow::Cow<'_, Sum>, Int) {
        if self.0.iter().all(|t| t.1.is_whole()) {
            return (std::borrow::Cow::Borrowed(self), Int::ONE);
        }
        let d = self.0.iter().fold(Int::ONE, |l, t| if t.1.d == l { l } else { l.mul(&t.1.d.div_rem(&l.gcd(&t.1.d)).0) });
        let up = |c: &Rat| Rat::whole(if c.d == d { c.n.clone() } else { c.n.mul(&d.div_rem(&c.d).0) });
        (std::borrow::Cow::Owned(Sum(self.0.iter().map(|(m, c)| (m.clone(), up(c))).collect())), d)
    }
    /// Every term times every other one. Sums of fractions need a common divisor at every step, those of whole numbers do not.
    fn each(&self, o: &Sum, f: impl Fn(Mono, Rat, &mut Vec<(Mono, Rat)>) -> Option<()>) -> Option<Sum> {
        spend(self.0.len() * o.0.len())?;
        let mut out = Vec::with_capacity(self.0.len() * o.0.len());
        let single = self.0.len() == 1 || o.0.len() == 1;
        let ((a, d), (b, e)) = if single { ((std::borrow::Cow::Borrowed(self), Int::ONE), (std::borrow::Cow::Borrowed(o), Int::ONE)) } else { (self.whole(), o.whole()) };
        for (m, a) in &a.0 {
            // Long numbers take longer.
            spend(1)?;
            for (n, b) in &b.0 {
                f(join(m, n)?, a.mul(b), &mut out)?;
            }
        }
        let mut s = Sum::collect(out);
        let d = d.mul(&e);
        if !d.is_one() {
            for t in &mut s.0 {
                spend(1)?;
                t.1 = Rat::new(t.1.n.clone(), t.1.d.mul(&d));
            }
        }
        Some(s)
    }
    /// The product, where √2 · √2 = 2 and |u| · |u| = u²
    pub fn mul(&self, o: &Sum) -> Option<Sum> {
        if o.is_one() {
            return Some(self.clone());
        }
        self.each(o, reduced)
    }
    /// Puts what [`Sum::times`] has made into the usual form.
    pub fn reduce(&self) -> Option<Sum> {
        let mut out = vec![];
        for (m, c) in &self.0 {
            reduced(m.clone(), c.clone(), &mut out)?;
        }
        Some(Sum::collect(out))
    }
    pub fn pow(&self, mut n: u32) -> Option<Sum> {
        if let [(m, c)] = &self.0[..] {
            let m = m.iter().map(|p| Some((p.0, p.1.mul(Power::int(n.into()))?))).collect::<Option<_>>()?;
            // The last step squares a number half as long.
            let words = c.bits().saturating_mul(n as usize) / 32;
            spend(words * 2 + words.saturating_mul(words) / 100)?;
            return Sum(vec![(m, c.pow(n.try_into().ok()?))]).reduce();
        }
        let (mut out, mut sq) = (Sum::one(), self.clone());
        loop {
            if n & 1 == 1 {
                out = out.mul(&sq)?;
            }
            n >>= 1;
            if n == 0 {
                return Some(out);
            }
            sq = sq.mul(&sq)?;
        }
    }
    /// The factor that makes all numbers whole ones without a common factor and the last one positive, inverted
    pub fn content(&self) -> Rat {
        let n = self.0.iter().fold(Int::ZERO, |g, t| if g.is_one() { g } else { g.gcd(&t.1.n) });
        let d = self.0.iter().fold(Int::ONE, |l, t| l.mul(&t.1.d.div_rem(&l.gcd(&t.1.d)).0));
        let c = if n.is_zero() { Rat::ZERO } else { Rat::new(n, d) };
        if self.0.last().is_some_and(|t| t.1.sign() < 0) { c.neg() } else { c }
    }
    pub fn primitive(&self) -> Sum {
        let c = self.content();
        if c.is_zero() || c.is_one() { self.clone() } else { self.scale(&c.inv()) }
    }
    /// The common denominator of all powers of a kernel
    fn step(&self, k: K) -> i64 {
        self.0.iter().flat_map(|t| &t.0).filter(|p| p.0 == k).fold(1, |l, p| l / Int::of(l).gcd(&Int::of(p.1.d)).small().unwrap_or(1) * p.1.d)
    }
    /// The largest product that divides every term
    pub fn common(&self) -> Mono {
        let mut it = self.0.iter();
        let Some(first) = it.next() else { return vec![] };
        it.fold(first.0.clone(), |g, t| {
            g.iter().filter_map(|p| t.0.iter().find(|q| q.0 == p.0).map(|q| (p.0, p.1.min(q.1)))).collect()
        })
    }
    /// Divides by a product that every term contains.
    fn without(&self, m: &Mono) -> Option<Sum> {
        if m.is_empty() {
            return Some(self.clone());
        }
        self.0.iter().map(|(n, c)| Some((part(n, m)?, c.clone()))).collect::<Option<_>>().map(Sum)
    }
    /// The quotient if there is no remainder, for letters that mean nothing
    pub fn div_exact(&self, o: &Sum) -> Option<Sum> {
        let (top, c) = o.0.last()?;
        let mut r = self.clone();
        let mut out = vec![];
        while let Some((m, a)) = r.0.last() {
            spend(o.0.len() + r.0.len() / 8)?;
            let t = Sum(vec![(part(m, top)?, a.div(c))]);
            r = r.minus(o.times(&t)?);
            out.extend(t.0);
        }
        Some(Sum::collect(out))
    }
    /// Coefficients of the powers of one kernel, from the lowest to the highest
    pub fn along(&self, k: K) -> Vec<(Power, Sum)> {
        let mut out: Vec<(Power, Vec<(Mono, Rat)>)> = vec![];
        for (m, c) in &self.0 {
            let e = m.iter().find(|p| p.0 == k).map_or(Power::int(0), |p| p.1);
            let t = (m.iter().filter(|p| p.0 != k).copied().collect(), c.clone());
            match out.iter_mut().find(|o| o.0 == e) {
                Some(o) => o.1.push(t),
                None => out.push((e, vec![t])),
            }
        }
        out.sort_by_key(|o| o.0);
        out.into_iter().map(|(e, v)| (e, Sum::collect(v))).collect()
    }
    pub fn from_along(k: K, v: &[(Power, Sum)]) -> Option<Sum> {
        let mut out = vec![];
        for (e, s) in v {
            for (m, c) in &s.0 {
                out.push((if e.n == 0 { m.clone() } else { join(m, &vec![(k, *e)])? }, c.clone()));
            }
        }
        Some(Sum::collect(out))
    }
    /// The highest power of a kernel
    pub fn degree(&self, k: K) -> Power {
        self.0.iter().filter_map(|t| t.0.iter().find(|p| p.0 == k).map(|p| p.1)).max().unwrap_or(Power::int(0))
    }
    /// As a polynomial in one kernel with whole numbers, and the number in front. The powers are multiplied by the last
    /// number: x + √x has the polynomial t² + t and the step 2.
    pub fn in_one(&self) -> Option<(K, Poly, Rat, i64)> {
        let ks = self.kernels();
        let [k] = ks[..] else { return None };
        let step = self.0.iter().flat_map(|t| &t.0).try_fold(1i64, |l, p| {
            let g = Int::of(l).gcd(&Int::of(p.1.d)).small()?;
            Some(l / g * p.1.d).filter(|l| *l < 100)
        })?;
        let c = self.content();
        let top = self.degree(k).n * step / self.degree(k).d;
        if top > 1000 {
            return None;
        }
        let mut p = vec![Int::ZERO; top as usize + 1];
        for (m, a) in &self.0 {
            let e = m.first().map_or(0, |p| p.1.n * step / p.1.d);
            p[e as usize] = a.div(&c).n;
        }
        Some((k, p, c, step))
    }
    pub fn from_one(k: K, p: &Poly, step: i64) -> Option<Sum> {
        let mut out = vec![];
        for (i, c) in p.iter().enumerate().filter(|(_, c)| !c.is_zero()) {
            out.push((if i == 0 { vec![] } else { vec![(k, Power::new(i as i64, step)?)] }, Rat::whole(c.clone())));
        }
        Some(Sum::collect(out))
    }
    /// The limits of a sum of numbers
    pub fn interval(&self) -> Option<I> {
        let mut s = I::at(0.0);
        for (m, c) in &self.0 {
            let mut t = c.interval();
            for (k, e) in m {
                t = t.mul(value(*k, *e)?);
            }
            s = s.add(t);
        }
        Some(s)
    }
}

/// Writes a product with powers like √2³ or |u|² in the usual form.
fn reduced(mut m: Mono, mut c: Rat, out: &mut Vec<(Mono, Rat)>) -> Option<()> {
    let mut more: Option<Sum> = None;
    for p in &mut m {
        // Most kernels have no such rule.
        if p.1 < Power::ONE {
            continue;
        }
        let k = kernel(p.0);
        let (u, step) = match &*k {
            Kernel::Base(b) => {
                let n = p.1.floor();
                spend(b.bits() * n as usize / 16)?;
                c = c.mul(&Rat::whole(b.pow(n as u32)));
                p.1 = p.1.add(Power::int(-n))?;
                continue;
            }
            Kernel::Root(n, u) if p.1 >= Power::int(i64::from(*n)) => (u.clone(), i64::from(*n)),
            Kernel::Abs(u) if p.1 >= Power::int(2) => (u.mul(u)?, 2),
            _ => continue,
        };
        let times = p.1.floor() / step;
        p.1 = p.1.add(Power::int(-times * step))?;
        let f = u.pow(times as u32)?;
        more = Some(match more {
            Some(s) => s.mul(&f)?,
            None => f,
        });
    }
    m.retain(|p| p.1.n > 0);
    match more {
        None => out.push((m, c)),
        Some(s) => out.extend(Sum(vec![(m, c)]).mul(&s)?.0),
    }
    Some(())
}

/// The limits of a power of a kernel that is a number
pub fn value(k: K, e: Power) -> Option<I> {
    let e = Rat::frac(e.n, e.d);
    let whole = |v: I| match e.small() {
        Some(n) if (0..=1000).contains(&n) => Some(v.powi(n as u32)),
        _ if v.lo > 0.0 => Some(v.powf(e.interval())),
        _ => None,
    };
    let v = match &*kernel(k) {
        Kernel::Pi => whole(PI_I),
        Kernel::Real(b) => whole(I::at(f64::from_bits(*b))),
        Kernel::Zero(_, _, [a, b]) => whole(I::new(f64::from_bits(*a), f64::from_bits(*b))),
        Kernel::Base(b) => {
            let i = b.interval();
            if e == Rat::frac(1, 2) { Some(i.sqrt()) } else { Some(i.powf(e.interval())) }
        }
        Kernel::Exp(u) => Some(u.interval()?.mul(e.interval()).exp()),
        Kernel::Root(n, u) => {
            let v = u.interval()?;
            let r = if *n == 2 {
                v.sqrt()
            } else {
                let p = ONE.div(I::at(f64::from(*n)));
                if v.lo >= 0.0 { v.powf(p) } else if n % 2 == 1 && v.hi <= 0.0 { v.neg().powf(p).neg() } else { return None }
            };
            whole(r)
        }
        Kernel::Abs(u) => {
            let v = u.interval()?;
            whole(I::new(v.mig(), v.mag()))
        }
        Kernel::Fn(f, v) => {
            let u = v.first()?.interval()?;
            let w = v.get(1).map(|w| w.interval());
            whole(match f {
                Func::Ln => u.ln(),
                Func::Sin => u.sin(),
                Func::Cos => u.cos(),
                Func::Asin => u.asin(),
                Func::Acos => u.acos(),
                Func::Atan => u.atan(),
                Func::Sinh => u.sinh(),
                Func::Cosh => u.cosh(),
                Func::Min => {
                    let w = w??;
                    I::new(u.lo.min(w.lo), u.hi.min(w.hi))
                }
                Func::Max => {
                    let w = w??;
                    I::new(u.lo.max(w.lo), u.hi.max(w.hi))
                }
                _ => return None,
            })
        }
        Kernel::Var(_) | Kernel::Letter(_) => None,
    }?;
    (!v.is_empty()).then_some(v)
}

/// The greatest common factor of two polynomials whose letters mean nothing. Its first number is 1 or whole.
pub fn gcd(a: &Sum, b: &Sum) -> Option<Sum> {
    if a.is_zero() || b.is_zero() {
        return Some(if a.is_zero() { b.primitive() } else { a.primitive() });
    }
    let (ca, cb) = (a.common(), b.common());
    let m: Mono = ca.iter().filter_map(|p| cb.iter().find(|q| q.0 == p.0).map(|q| (p.0, p.1.min(q.1)))).collect();
    let g = inner(&a.without(&ca)?.primitive(), &b.without(&cb)?.primitive())?;
    g.times(&Sum(vec![(m, Rat::ONE)]))
}
/// The same without a common product or number in either of them
fn inner(a: &Sum, b: &Sum) -> Option<Sum> {
    spend(a.0.len() + b.0.len())?;
    if a.as_rat().is_some() || b.as_rat().is_some() {
        return Some(Sum::one());
    }
    if a == b {
        return Some(a.clone());
    }
    let (ka, kb) = (a.kernels(), b.kernels());
    // A letter that only one of them has is not part of a common factor.
    for (ks, other, p, q) in [(&ka, &kb, a, b), (&kb, &ka, b, a)] {
        if let Some(k) = ks.iter().find(|k| !other.contains(k)) {
            let c = p.along(*k).into_iter().try_fold(Sum::zero(), |g, c| if g.is_one() { Some(g) } else { gcd(&g, &c.1) })?;
            return gcd(&c, q);
        }
    }
    if let (Some((k, p, _, s)), Some((_, q, _, t))) = (a.in_one(), b.in_one()) {
        // The same steps for both
        let l = s / Int::of(s).gcd(&Int::of(t)).small()? * t;
        let fit = |p: &Poly, s: i64| {
            let mut v = vec![Int::ZERO; (p.len() - 1) * (l / s) as usize + 1];
            p.iter().enumerate().for_each(|(i, c)| v[i * (l / s) as usize] = c.clone());
            v
        };
        let g = poly::gcd(&fit(&p, s), &fit(&q, t))?;
        return Sum::from_one(k, &poly::primitive(&g), l);
    }
    // Euclid's algorithm in the letter with the lowest powers, with the others as numbers
    let k = *ka.iter().min_by_key(|k| a.degree(**k).max(b.degree(**k)))?;
    let split = |p: &Sum| -> Option<(Sum, Sum)> {
        let c = p.along(k).into_iter().try_fold(Sum::zero(), |g, c| if g.is_one() { Some(g) } else { gcd(&g, &c.1) })?;
        Some((p.div_exact(&c)?, c))
    };
    let ((mut p, cp), (mut q, cq)) = (split(a)?, split(b)?);
    let c = gcd(&cp, &cq)?;
    if p.degree(k) < q.degree(k) {
        (p, q) = (q, p);
    }
    while !q.is_zero() {
        if q.degree(k).n == 0 {
            return Some(c);
        }
        let r = rest(&p, &q, k)?;
        (p, q) = (q, if r.is_zero() { r } else { split(&r)?.0.primitive() });
    }
    p.primitive().times(&c)
}
/// A multiple of the remainder of `p : q` in the powers of `k`
fn rest(p: &Sum, q: &Sum, k: K) -> Option<Sum> {
    let (e, top) = q.along(k).pop()?;
    let mut r = p.clone();
    while !r.is_zero() && r.degree(k) >= e {
        let (f, a) = r.along(k).pop()?;
        let g = gcd(&a, &top)?;
        let up = f.add(Power { n: -e.n, d: e.d })?;
        let shift = if up.n == 0 { Sum::one() } else { Sum(vec![(vec![(k, up)], Rat::ONE)]) };
        r = r.times(&top.div_exact(&g)?)?.sub(&q.times(&a.div_exact(&g)?)?.times(&shift)?);
        spend(r.0.len() * 4)?;
    }
    Some(r)
}

/// All factors of a polynomial whose letters mean nothing, with the number of times they are contained, and the number
/// in front. The factors cannot be divided any further. None if this takes too long.
pub fn factors(p: &Sum) -> Option<(Rat, Vec<(Sum, Power)>)> {
    let c = p.content();
    if c.is_zero() {
        return None;
    }
    let m = p.common();
    let q = p.without(&m)?.primitive();
    let sign = if q.0.last()?.1.sign() != p.0.last()?.1.scale_sign(&c) { c.neg() } else { c };
    let mut out: Vec<(Sum, Power)> = m.iter().map(|(k, e)| (Sum::kernel(*k), *e)).collect();
    out.extend(apart(&q)?);
    Some((sign, out))
}
impl Rat {
    fn scale_sign(&self, c: &Rat) -> i32 {
        self.sign() * c.sign()
    }
}
/// Is it a x² + b x + c with a discriminant that is no square? A square has a square as its value everywhere, so one place
/// where it has none is enough. False if there is none to be seen.
fn no_root(list: &[(Power, Sum)]) -> bool {
    let d = list.iter().fold(1, |d, (e, _)| d.max(e.d));
    let mut c = [Sum::zero(), Sum::zero(), Sum::zero()];
    for (e, s) in list {
        let i = e.n * d / e.d;
        if d % e.d != 0 || !(0..=2).contains(&i) {
            return false;
        }
        c[i as usize] = s.clone();
    }
    if c[2].is_zero() {
        return false;
    }
    let mut ks: Vec<K> = c.iter().flat_map(Sum::kernels).collect();
    ks.sort_unstable();
    ks.dedup();
    let whole = Sum(c.iter().flat_map(|s| s.0.clone()).collect());
    let steps: Vec<i64> = ks.iter().map(|k| whole.step(*k)).collect();
    (0..4).any(|i| {
        let at = |s: &Sum| -> Option<Rat> {
            let mut out = Rat::ZERO;
            for (m, c) in &s.0 {
                let mut v = c.clone();
                for (k, e) in m {
                    let j = ks.iter().position(|j| j == k)?;
                    let up = e.n * steps[j] / e.d;
                    if !(0..2000).contains(&up) {
                        return None;
                    }
                    spend(up as usize)?;
                    v = v.mul(&Rat::int(2 + ((i * 7 + j * 3) % 11) as i64).pow(up as i32));
                }
                out = out.add(&v);
            }
            Some(out)
        };
        let (Some(a), Some(b), Some(c)) = (at(&c[2]), at(&c[1]), at(&c[0])) else { return false };
        let d = b.mul(&b).sub(&a.mul(&c).mul(&Rat::int(4)));
        !d.is_zero() && (d.n.root(2).is_none() || d.d.root(2).is_none())
    })
}
/// The factors of a formula in which only one quotient changes from term to term, like a⁴ − 2a²b² + b⁴ with t = a²/b²: they are
/// those of a polynomial in t, if t is no power of something else. There are no others, because t can take the place of one of
/// the letters. The outer None is for all other formulas, and for those with a common letter.
fn in_a_quotient(q: &Sum) -> Option<Option<Vec<(Sum, Power)>>> {
    let ks = q.kernels();
    let steps: Vec<i64> = ks.iter().map(|k| q.step(*k)).collect();
    let up = |m: &Mono| -> Vec<i64> { ks.iter().zip(&steps).map(|(k, s)| m.iter().find(|p| p.0 == *k).map_or(0, |p| p.1.n * s / p.1.d)).collect() };
    let ups: Vec<Vec<i64>> = q.0.iter().map(|t| up(&t.0)).collect();
    let way: Vec<i64> = ups.get(1)?.iter().zip(&ups[0]).map(|(a, b)| a - b).collect();
    let g = way.iter().fold(Int::ZERO, |g, v| g.gcd(&Int::of(*v))).small().filter(|g| *g > 0)?;
    let way: Vec<i64> = way.iter().map(|v| v / g).collect();
    let i = way.iter().position(|v| *v != 0)?;
    let at: Vec<i64> = ups.iter().map(|u| (u[i] - ups[0][i]) / way[i]).collect();
    if ups.iter().zip(&at).any(|(u, n)| u.iter().zip(&ups[0]).zip(&way).any(|((a, b), w)| a - b != n * w)) || ks.iter().enumerate().any(|(i, _)| ups.iter().all(|u| u[i] > 0)) {
        return None;
    }
    let (low, high) = (*at.iter().min()?, *at.iter().max()?);
    let mut p: Poly = vec![Int::ZERO; usize::try_from(high - low).ok().filter(|n| *n < 1000)? + 1];
    for (n, t) in at.iter().zip(&q.0) {
        p[(n - low) as usize] = t.1.n.clone();
    }
    let back = |i: i64, d: i64| -> Option<Mono> {
        ks.iter().zip(&steps).zip(&way).map(|((k, s), w)| (k, if *w > 0 { w * i } else { -w * (d - i) }, s)).filter(|p| p.1 != 0).map(|(k, n, s)| Some((*k, Power::new(n, *s)?))).collect()
    };
    let all = || {
        let mut out: Vec<(Sum, Power)> = poly::factor(&p)?.1.iter().rev().map(|(p, k)| {
            let d = p.len() as i64 - 1;
            let terms = p.iter().enumerate().filter(|c| !c.1.is_zero()).map(|(i, c)| Some((back(i as i64, d)?, Rat::whole(c.clone())))).collect::<Option<_>>()?;
            Some((Sum::collect(terms).primitive(), Power::int(i64::from(*k))))
        }).collect::<Option<_>>()?;
        // x² − a² is (x + a)(x − a), so that x = −a comes before x = a.
        out.sort_by_key(|f| f.0.0.len());
        Some(out)
    };
    Some(all())
}
fn apart(q: &Sum) -> Option<Vec<(Sum, Power)>> {
    if q.as_rat().is_some() {
        return Some(vec![]);
    }
    if let Some((k, p, _, step)) = q.in_one() {
        let (_, f) = poly::factor(&p)?;
        return f.iter().map(|(p, n)| Some((Sum::from_one(k, p, step)?, Power::int(i64::from(*n))))).collect();
    }
    if let Some(f) = in_a_quotient(q) {
        return f;
    }
    let ks = q.kernels();
    // What does not contain one of the letters comes out first.
    for &k in &ks {
        let list = q.along(k);
        // a x + b, where a and b have no common factor: one of two factors would be without x, and so divide a and b.
        let single = matches!(&list[..], [(e, _), (Power { n: 1, .. }, _)] if e.n == 0) || no_root(&list);
        let c = list.into_iter().try_fold(Sum::zero(), |g, c| if g.is_one() { Some(g) } else { gcd(&g, &c.1) })?;
        if c.is_one() && single {
            return Some(vec![(q.primitive(), Power::ONE)]);
        }
        if !c.is_one() {
            let mut out = apart(&c)?;
            for (f, n) in apart(&q.div_exact(&c)?.primitive())? {
                match out.iter_mut().find(|o| o.0 == f) {
                    Some(o) => o.1 = o.1.add(n)?,
                    None => out.push((f, n)),
                }
            }
            return Some(out);
        }
    }
    // Kronecker's method: with x, y = xᵃ, z = xᵇ … and exponents that are far enough apart, every product gets its own power
    // of x, and every factor becomes a product of factors in x.
    let steps: Vec<i64> = ks.iter().map(|k| q.step(*k)).collect();
    let mut at = vec![];
    let mut size = 1i64;
    for (k, s) in ks.iter().zip(&steps) {
        at.push(size);
        let d = q.degree(*k);
        size = size.checked_mul(d.n * s / d.d + 1).filter(|s| *s < 400)?;
    }
    let to = |p: &Sum| -> Poly {
        let mut v = vec![Int::ZERO; size as usize];
        for (m, c) in &p.0 {
            let e: i64 = m.iter().map(|(k, e)| ks.iter().position(|j| j == k).map_or(0, |i| e.n * steps[i] / e.d * at[i])).sum();
            v[e as usize] = c.n.clone();
        }
        while v.last().is_some_and(Int::is_zero) {
            v.pop();
        }
        v
    };
    let back = |p: &Poly| -> Option<Sum> {
        let mut out = vec![];
        for (i, c) in p.iter().enumerate().filter(|(_, c)| !c.is_zero()) {
            let mut r = i as i64;
            let mut m = vec![];
            for j in (0..ks.len()).rev() {
                if r / at[j] > 0 {
                    m.insert(0, (ks[j], Power::new(r / at[j], steps[j])?));
                }
                r %= at[j];
            }
            out.push((m, Rat::whole(c.clone())));
        }
        Some(Sum::collect(out))
    };
    let mut parts: Vec<Poly> = vec![];
    for (f, n) in poly::factor(&to(q))?.1 {
        parts.extend((0..n).map(|_| f.clone()));
    }
    let mut rest = q.clone();
    let mut out: Vec<(Sum, Power)> = vec![];
    let mut size = 1;
    'next: while 2 * size <= parts.len() {
        let mut pick: Vec<usize> = (0..size).collect();
        loop {
            spend(200)?;
            let g = pick.iter().try_fold(vec![Int::ONE], |g, &i| poly::mul(&g, &parts[i]))?;
            let g = back(&g)?.primitive();
            if let Some(r) = rest.div_exact(&g) {
                rest = r;
                match out.iter_mut().find(|o| o.0 == g) {
                    Some(o) => o.1 = o.1.add(Power::ONE)?,
                    None => out.push((g, Power::ONE)),
                }
                for &i in pick.iter().rev() {
                    parts.remove(i);
                }
                continue 'next;
            }
            let Some(i) = (0..size).rev().find(|&i| pick[i] < parts.len() - size + i) else { break };
            pick[i] += 1;
            (i + 1..size).for_each(|j| pick[j] = pick[j - 1] + 1);
        }
        size += 1;
    }
    let rest = rest.primitive();
    if rest.as_rat().is_none() {
        match out.iter_mut().find(|o| o.0 == rest) {
            Some(o) => o.1 = o.1.add(Power::ONE)?,
            None => out.push((rest, Power::ONE)),
        }
    }
    Some(out)
}

/// A quotient of two polynomials without a common factor. The denominator has whole numbers without a common factor.
#[derive(Clone, Debug, PartialEq)]
pub struct Frac {
    pub n: Sum,
    pub d: Sum,
}

#[allow(clippy::should_implement_trait)]
impl Frac {
    pub fn sum(n: Sum) -> Frac {
        Frac { n, d: Sum::one() }
    }
    pub fn rat(r: Rat) -> Frac {
        Frac::sum(Sum::rat(r))
    }
    pub fn int(v: i64) -> Frac {
        Frac::rat(Rat::int(v))
    }
    pub fn of(k: Kernel) -> Frac {
        Frac::sum(Sum::kernel(number_of(k)))
    }
    /// A power of a kernel, also a negative one
    pub fn power_of(k: K, e: Power) -> Option<Frac> {
        if e.n == 0 {
            return Some(Frac::int(1));
        }
        let up = Sum(vec![(vec![(k, Power { n: e.n.abs(), d: e.d })], Rat::ONE)]).reduce()?;
        if e.n > 0 { Some(Frac::sum(up)) } else { Frac::new(Sum::one(), up) }
    }
    pub fn is_zero(&self) -> bool {
        self.n.is_zero()
    }
    pub fn as_rat(&self) -> Option<Rat> {
        if self.d.is_one() { self.n.as_rat() } else { None }
    }
    pub fn is_fixed(&self) -> bool {
        self.n.is_fixed() && self.d.is_fixed()
    }
    pub fn kernels(&self) -> Vec<K> {
        let mut v = self.n.kernels();
        v.extend(self.d.kernels());
        v.sort_unstable();
        v.dedup();
        v
    }
    pub fn interval(&self) -> Option<I> {
        let v = self.n.interval()?;
        if self.d.is_one() { Some(v) } else { Some(v.div(self.d.interval()?)) }
    }
    /// The quotient in lowest terms. None if the denominator is 0.
    pub fn new(mut n: Sum, mut d: Sum) -> Option<Frac> {
        if d.is_zero() {
            return None;
        }
        if n.is_zero() {
            return Some(Frac::int(0));
        }
        // No roots and no |u| as factors of the denominator, and no roots of numbers at all: 1/√2 = √2/2
        loop {
            let m: Mono = d.common().into_iter().filter_map(|(k, e)| Some((k, match &*kernel(k) {
                Kernel::Base(_) => Power { n: e.d - e.n, d: e.d },
                Kernel::Root(m, _) => Power::int(i64::from(*m) - e.n),
                Kernel::Abs(_) => Power::ONE,
                _ => return None,
            }))).collect();
            if !m.is_empty() {
                let m = Sum(vec![(m, Rat::ONE)]);
                (n, d) = (n.mul(&m)?, d.mul(&m)?);
                continue;
            }
            // (1 + √2)(1 − √2) = −1
            let c = d.common();
            let left = d.without(&c)?;
            let half = |k: &K| left.is_fixed() && matches!(&*kernel(*k), Kernel::Base(_)) && left.0.iter().flat_map(|t| &t.0).all(|p| p.0 != *k || p.1.d == 2);
            let Some(k) = left.kernels().into_iter().find(half) else { break };
            let other = Sum(left.0.iter().map(|(m, c)| (m.clone(), if m.iter().any(|p| p.0 == k) { c.neg() } else { c.clone() })).collect());
            (n, d) = (n.mul(&other)?, d.mul(&other)?);
            if d.is_zero() {
                return None;
            }
        }
        if !d.0.iter().all(|t| t.0.is_empty()) {
            let g = gcd(&n, &d)?;
            if !g.is_one() {
                (n, d) = (n.div_exact(&g)?, d.div_exact(&g)?);
            }
        }
        let c = d.content();
        Some(Frac { n: n.scale(&c.inv()), d: d.scale(&c.inv()) })
    }
    pub fn neg(&self) -> Frac {
        Frac { n: self.n.neg(), d: self.d.clone() }
    }
    pub fn scale(&self, k: &Rat) -> Frac {
        if k.is_zero() { Frac::int(0) } else { Frac { n: self.n.scale(k), d: self.d.clone() } }
    }
    pub fn add(&self, o: &Frac) -> Option<Frac> {
        if self.d == o.d {
            let n = self.n.add(&o.n);
            return if self.d.is_one() { Some(Frac::sum(n)) } else { Frac::new(n, self.d.clone()) };
        }
        Frac::new(self.n.mul(&o.d)?.add(&o.n.mul(&self.d)?), self.d.mul(&o.d)?)
    }
    pub fn sub(&self, o: &Frac) -> Option<Frac> {
        self.add(&o.neg())
    }
    pub fn mul(&self, o: &Frac) -> Option<Frac> {
        let n = self.n.mul(&o.n)?;
        if self.d.is_one() && o.d.is_one() { Some(Frac::sum(n)) } else { Frac::new(n, self.d.mul(&o.d)?) }
    }
    /// None also if the other one is 0
    pub fn div(&self, o: &Frac) -> Option<Frac> {
        Frac::new(self.n.mul(&o.d)?, self.d.mul(&o.n)?)
    }
    pub fn pow(&self, n: i32) -> Option<Frac> {
        let k = n.unsigned_abs();
        let (a, b) = (self.n.pow(k)?, self.d.pow(k)?);
        let (a, b) = if n < 0 { (b, a) } else { (a, b) };
        if b.is_one() { Some(Frac::sum(a)) } else { Frac::new(a, b) }
    }
    /// The same formula with something else for every power of a kernel
    pub fn map(&self, f: &mut dyn FnMut(K, Power) -> Option<Frac>) -> Option<Frac> {
        let mut one = |s: &Sum| -> Option<Frac> {
            let mut out = Frac::int(0);
            for (m, c) in &s.0 {
                let mut t = Frac::rat(c.clone());
                for (k, e) in m {
                    t = t.mul(&f(*k, *e)?)?;
                }
                out = out.add(&t)?;
            }
            Some(out)
        };
        let n = one(&self.n)?;
        if self.d.is_one() { Some(n) } else { n.div(&one(&self.d)?) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::algebra::alone;

    /// A quadratic formula that is said to have no factors is never a product of two.
    #[test]
    fn no_factors() {
        alone(|| {
            let (x, a, b) = (letter("x"), letter("a"), letter("b"));
            let mut r = crate::algebra::check::Chance(7);
            let (mut seen, mut products) = (0, 0);
            for _ in 0..3000 {
                super::super::LEFT.set(3_000_000);
                let mut some = || {
                    let mut n = || int(r.next(7) as i64 - 3);
                    let (i, j, k, l) = (n(), n(), n(), n());
                    i.add(&j.times(&a).unwrap()).add(&k.times(&b).unwrap()).add(&l.times(&a).unwrap().times(&b).unwrap())
                };
                let two = r_is(&mut some, &x);
                let q = two.0.primitive();
                if q.is_zero() || q.degree(number_of(Kernel::Letter("x".into()))).n != 2 {
                    continue;
                }
                let list = q.along(number_of(Kernel::Letter("x".into())));
                if two.1 {
                    products += 1;
                    assert!(!no_root(&list), "{q:?}");
                } else {
                    seen += usize::from(no_root(&list));
                }
            }
            assert!(seen > 500 && products > 500, "{seen} {products}");
        });
    }
    /// (p x + q)(r x + s), or p x² + q x + r
    fn r_is(some: &mut impl FnMut() -> Sum, x: &Sum) -> (Sum, bool) {
        let (p, q, r, s) = (some(), some(), some(), some());
        if s.0.len() % 2 == 0 {
            (p.times(x).unwrap().add(&q).times(&r.times(x).unwrap().add(&s)).unwrap(), true)
        } else {
            (p.times(x).unwrap().add(&q).times(x).unwrap().add(&r), false)
        }
    }
    fn letter(c: &str) -> Sum {
        Sum::kernel(number_of(Kernel::Letter(c.into())))
    }
    fn int(v: i64) -> Sum {
        Sum::rat(Rat::int(v))
    }
    fn root(v: i64) -> Sum {
        Sum(vec![(vec![(number_of(Kernel::Base(Int::of(v))), Power { n: 1, d: 2 })], Rat::ONE)])
    }

    #[test]
    fn roots_of_numbers() {
        alone(|| {
            let (a, b) = (root(2), root(3));
            assert_eq!(a.mul(&a).unwrap(), int(2));
            let s = a.add(&b);
            assert_eq!(s.mul(&s).unwrap(), int(5).add(&a.mul(&b).unwrap().scale(&Rat::int(2))));
            // 1/(√2 + √3) = √3 − √2
            assert_eq!(Frac::new(int(1), s.clone()).unwrap(), Frac::sum(b.sub(&a)));
            assert_eq!(Frac::new(int(1), a.clone()).unwrap(), Frac::sum(a.scale(&Rat::frac(1, 2))));
            // 1/(1 + √2 + √3), multiplied back
            let t = int(1).add(&s);
            let r = Frac::new(int(1), t.clone()).unwrap();
            assert!(r.d.is_one());
            assert_eq!(r.mul(&Frac::sum(t)).unwrap(), Frac::int(1));
            assert!(s.interval().unwrap().has(2f64.sqrt() + 3f64.sqrt()));
        });
    }

    #[test]
    fn common_factors() {
        let mut x = 0x1234567u64;
        let mut rnd = |n: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 11) % n
        };
        for i in 0..400 {
            alone(|| {
                let ls = [letter("a"), letter("b"), letter("c")];
                let mut one = |most: u64| (0..1 + rnd(4)).fold(int(rnd(7) as i64 + 1), |s, _| {
                    let t = ls.iter().fold(int(rnd(9) as i64 - 4), |t, l| t.times(&l.pow(rnd(most) as u32).unwrap()).unwrap());
                    s.add(&t)
                });
                let (p, q, g) = (one(3), one(3), one(2));
                if p.is_zero() || q.is_zero() || g.is_zero() {
                    return;
                }
                let (a, b) = (p.times(&g).unwrap(), q.times(&g).unwrap());
                let h = gcd(&a, &b).unwrap();
                assert!(h.div_exact(&g.primitive()).is_some(), "{i}: {g:?} {h:?}");
                assert!(gcd(&a.div_exact(&h).unwrap(), &b.div_exact(&h).unwrap()).unwrap().is_one());
                let (c, f) = factors(&a).unwrap();
                let back = f.iter().fold(Sum::rat(c), |s, (f, n)| s.times(&f.pow(n.n as u32).unwrap()).unwrap());
                assert_eq!(back, a, "{i}");
                assert!(f.iter().map(|f| f.1.n).sum::<i64>() >= [&p, &g].iter().filter(|p| p.as_rat().is_none()).count() as i64);
            });
        }
    }

    #[test]
    fn known_products() {
        alone(|| {
            let (a, b) = (letter("a"), letter("b"));
            let count = |p: &Sum| factors(p).unwrap().1.iter().map(|f| f.1.n).sum::<i64>();
            let two = |n| a.pow(n).unwrap().sub(&b.pow(n).unwrap());
            assert_eq!((count(&two(2)), count(&two(3)), count(&two(4)), count(&two(6))), (2, 2, 3, 4));
            // (a + b)² − 4ab = (a − b)²
            let s = a.add(&b).pow(2).unwrap().sub(&a.times(&b).unwrap().scale(&Rat::int(4)));
            let f = factors(&s).unwrap();
            assert_eq!((f.1.len(), f.1[0].1), (1, Power::int(2)));
        });
    }
}
