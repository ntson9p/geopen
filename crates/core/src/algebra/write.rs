//! From a quotient of polynomials back to an expression that reads like one in a school book. There are several ways to
//! write the same, and the shortest is taken.

use std::cmp::Ordering;
use std::sync::Arc;

use super::check::change;
use super::form::*;
use super::int::{Int, Rat};
use super::read::{Cond, surely};
use crate::expr::{Expr, Func};

fn bx(e: Expr) -> Box<Expr> {
    Box::new(e)
}
pub fn int(n: &Int) -> Expr {
    match n.small() {
        Some(v) if v.abs() < 1 << 53 => Expr::Num(v as f64),
        _ => Expr::Big(Arc::new(Rat::whole(n.clone()))),
    }
}
pub fn rat(r: &Rat) -> Expr {
    if r.is_whole() { int(&r.n) } else { Expr::Bin('/', bx(int(&r.n)), bx(int(&r.d))) }
}
pub fn neg(e: Expr) -> Expr {
    match e {
        Expr::Num(v) => Expr::Num(-v),
        Expr::Neg(a) => *a,
        // −(2x) is written like (−2)x, and −(a/b) like (−a)/b.
        Expr::Bin('/', a, b) => Expr::Bin('/', bx(neg(*a)), b),
        e => Expr::Neg(bx(e)),
    }
}
pub fn sum_of(a: Expr, b: Expr) -> Expr {
    match b {
        Expr::Num(v) if v < 0.0 => Expr::Bin('-', bx(a), bx(Expr::Num(-v))),
        Expr::Neg(b) => Expr::Bin('-', bx(a), b),
        Expr::Bin('/', n, d) if starts_minus(&n) => Expr::Bin('-', bx(a), bx(Expr::Bin('/', bx(neg(*n)), d))),
        b => Expr::Bin('+', bx(a), bx(b)),
    }
}
fn starts_minus(e: &Expr) -> bool {
    match e {
        Expr::Num(v) => *v < 0.0,
        Expr::Neg(_) => true,
        Expr::Bin('/', a, _) => starts_minus(a),
        _ => false,
    }
}
/// Does a sum begin with a minus?
fn leads_minus(e: &Expr) -> bool {
    match e {
        Expr::Bin('+' | '-', a, _) => leads_minus(a),
        e => starts_minus(e),
    }
}
fn times(v: Vec<Expr>) -> Expr {
    v.into_iter().reduce(|a, b| Expr::Bin('*', bx(a), bx(b))).unwrap_or(Expr::Num(1.0))
}

/// Is there a number in it that nobody can draw or calculate with? They end at 2¹⁰²⁴, which has 309 digits.
pub fn too_large(e: &Expr) -> bool {
    let mut found = false;
    change(e, &mut |e| {
        found |= matches!(e, Expr::Big(r) if r.n.bits().max(r.d.bits()) > 1023);
        None
    });
    found
}
/// Was a number typed with decimals, or measured?
pub fn has_decimals(e: &Expr) -> bool {
    let mut found = false;
    change(e, &mut |e| {
        found |= matches!(e, Expr::Near(_)) || matches!(e, Expr::Num(v) if v.fract() != 0.0 && v.is_finite());
        None
    });
    found
}
/// 0.37035 instead of 7407/20000, for somebody who writes decimals. The value is the same.
pub fn decimals(e: &Expr) -> Expr {
    change(e, &mut |e| {
        let Expr::Bin('/', a, d) = e else { return None };
        let Expr::Num(d) = **d else { return None };
        if !(1000.0..1e15).contains(&d) || d.fract() != 0.0 {
            return None;
        }
        // The number in front, and what follows it
        fn split(e: &Expr) -> Option<(f64, Option<Expr>)> {
            Some(match e {
                Expr::Num(v) => (*v, None),
                Expr::Neg(a) => split(a).map(|(v, r)| (-v, r))?,
                Expr::Bin('*', a, b) => {
                    let (v, r) = split(a)?;
                    (v, Some(match r {
                        Some(r) => Expr::Bin('*', bx(r), b.clone()),
                        None => (**b).clone(),
                    }))
                }
                Expr::Bin('+' | '-' | '/', ..) => return None,
                e => (1.0, Some(e.clone())),
            })
        }
        let (n, rest) = split(a)?;
        let v = n / d;
        let q = super::read::decimal(n)?.div(&super::read::decimal(d)?);
        if super::read::decimal(v)? != q || format!("{}", v.abs()).len() > 14 {
            return None;
        }
        Some(match rest {
            None => Expr::Num(v),
            Some(r) => Expr::Bin('*', bx(Expr::Num(v)), bx(r)),
        })
    })
}

/// How long is it? Used to find the simplest of several forms.
pub fn cost(e: &Expr) -> usize {
    let sum = |e: &Expr| matches!(e, Expr::Bin('+' | '-', ..));
    let inner = |e: &Expr| cost(e) + usize::from(sum(e));
    match e {
        Expr::Num(v) => format!("{}", v.abs()).len() + usize::from(*v < 0.0),
        Expr::Big(r) => r.to_string().len(),
        Expr::Pi | Expr::E | Expr::Var(_) | Expr::Letter(_) | Expr::Ref(_) => 1,
        Expr::Near(_) => 3,
        Expr::Deg(a) => 1 + cost(a),
        Expr::Neg(a) => 1 + inner(a),
        Expr::Bin('+' | '-', a, b) => 1 + cost(a) + cost(b),
        Expr::Bin('*', a, b) => inner(a) + inner(b),
        // −(x² + 1)/x rather than (−x² − 1)/x
        // and 1/(2√x) rather than √x/(2x)
        Expr::Bin('/', a, b) => 1 + inner(a) + inner(b) + usize::from(sum(a) && leads_minus(a) || root_of_below(a, b)),
        Expr::Bin('^', a, b) => inner(a) + cost(b) + usize::from(!matches!(**b, Expr::Num(_) | Expr::Var(_))),
        Expr::Bin(_, a, b) => 1 + cost(a) + cost(b),
        // √8 is not finished yet.
        Expr::Fn(Func::Sqrt | Func::Cbrt, v) if let Expr::Num(n) = v[0]
            && n.fract() == 0.0
            && n.abs() < 1e6
            && (2..=100i64).any(|k| n as i64 != 0 && n as i64 % (if matches!(e, Expr::Fn(Func::Sqrt, _)) { k * k } else { k * k * k }) == 0) => 6,
        // √(8x³) = 2x·√(2x)
        Expr::Fn(Func::Sqrt | Func::Cbrt, v) if factor_comes_out(&v[0], if matches!(e, Expr::Fn(Func::Sqrt, _)) { 2 } else { 3 }) => 8 + inner(&v[0]),
        Expr::Fn(Func::Sqrt | Func::Cbrt | Func::Abs, v) => 1 + v.iter().map(inner).sum::<usize>(),
        // cos(π/12) has a value with roots.
        Expr::Fn(Func::Sin | Func::Cos | Func::Tan, v) if !v[0].has_vars() && !has_letters(&v[0]) && has_pi(&v[0]) => 12 + cost(&v[0]),
        // cos(arctan(x)) = 1/√(x² + 1)
        Expr::Fn(Func::Sin | Func::Cos | Func::Tan, v) if matches!(&v[0], Expr::Fn(Func::Asin | Func::Acos | Func::Atan, _)) => 12 + cost(&v[0]),
        Expr::Fn(_, v) | Expr::Tuple(v) | Expr::Cmd(_, _, v) => 2 + v.iter().map(cost).sum::<usize>(),
        Expr::Bool(_) => 1,
        Expr::Not(a) | Expr::Lambda(a) | Expr::Call(_, _, a) => 1 + cost(a),
    }
}

/// Is there a √x above and an x below?
fn root_of_below(a: &Expr, b: &Expr) -> bool {
    fn any(e: &Expr, is: &dyn Fn(&Expr) -> bool) -> bool {
        is(e) || matches!(e, Expr::Bin('*', a, b) if any(a, is) || any(b, is))
    }
    any(a, &|e| matches!(e, Expr::Fn(Func::Sqrt, v) if v[0].has_vars() && any(b, &|e| *e == v[0])))
}
fn has_pi(e: &Expr) -> bool {
    let mut found = false;
    super::check::change(e, &mut |e| {
        found |= matches!(e, Expr::Pi | Expr::Deg(_));
        None
    });
    found
}
/// Is there an n-th power in this product?
fn factor_comes_out(e: &Expr, n: i64) -> bool {
    match e {
        Expr::Bin('*', a, b) => factor_comes_out(a, n) || factor_comes_out(b, n),
        Expr::Bin('^', a, b) => matches!((&**a, &**b), (Expr::Var(_) | Expr::Letter(_), Expr::Num(k)) if *k >= n as f64),
        Expr::Num(v) => v.fract() == 0.0 && v.abs() < 1e6 && *v != 0.0 && (2..=100i64).any(|k| *v as i64 % k.pow(n as u32) == 0),
        _ => false,
    }
}
pub fn has_letters(e: &Expr) -> bool {
    match e {
        Expr::Letter(_) => true,
        Expr::Deg(a) | Expr::Neg(a) | Expr::Not(a) | Expr::Lambda(a) | Expr::Call(_, _, a) => has_letters(a),
        Expr::Bin(_, a, b) => has_letters(a) || has_letters(b),
        Expr::Fn(_, v) | Expr::Tuple(v) | Expr::Cmd(_, _, v) => v.iter().any(has_letters),
        _ => false,
    }
}

fn is_letter(k: K) -> bool {
    matches!(&*kernel(k), Kernel::Var(_) | Kernel::Letter(_))
}
/// The place of a letter in the alphabet: x, y and z first
fn rank(k: K) -> (u8, String) {
    match &*kernel(k) {
        Kernel::Var(i) => (*i, String::new()),
        Kernel::Letter(c) => (3, c.to_string()),
        _ => (9, String::new()),
    }
}
/// The place of a factor in a product
fn place(k: K) -> (u8, (u8, String), K) {
    let p = match &*kernel(k) {
        Kernel::Base(_) => 0,
        Kernel::Real(_) | Kernel::Zero(..) => 1,
        Kernel::Pi => 2,
        Kernel::Exp(u) if u.is_fixed() => 3,
        Kernel::Fn(..) if is_fixed(k) => 12,
        _ if is_fixed(k) => 4,
        Kernel::Var(_) | Kernel::Letter(_) => 5,
        Kernel::Abs(_) => 6,
        Kernel::Root(..) => 7,
        Kernel::Exp(_) => 8,
        Kernel::Fn(Func::Ln, _) => 9,
        _ => 10,
    };
    // a before x: 2ax
    let letter = |(i, c): (u8, String)| (if i == 3 { 0 } else { i + 1 }, c);
    (p, if p == 5 { letter(rank(k)) } else { (0, String::new()) }, k)
}

/// The order of the terms in a sum: x³ + 2x² + x·ln(x) + ln(x) + 1
fn order(a: &Mono, b: &Mono) -> Ordering {
    let degree = |m: &Mono, f: &dyn Fn(K) -> bool| m.iter().filter(|p| f(p.0)).fold(0.0, |s, p| s + p.1.n as f64 / p.1.d as f64);
    let by = |f: &dyn Fn(K) -> bool| degree(b, f).total_cmp(&degree(a, f));
    let c = by(&is_letter);
    if c != Ordering::Equal {
        return c;
    }
    // a² + 2ab + b²
    let mut letters: Vec<K> = a.iter().chain(b).map(|p| p.0).filter(|k| is_letter(*k)).collect();
    letters.sort_by_key(|k| rank(*k));
    let power = |m: &Mono, k: K| m.iter().find(|p| p.0 == k).map_or(Power::int(0), |p| p.1);
    for k in letters {
        match power(b, k).cmp(&power(a, k)) {
            Ordering::Equal => {}
            c => return c,
        }
    }
    let c = by(&|k| !is_letter(k) && !is_fixed(k));
    if c != Ordering::Equal {
        return c;
    }
    let moving = |m: &Mono| m.iter().filter(|p| !is_fixed(p.0)).copied().collect::<Mono>();
    let c = compare(&moving(b), &moving(a));
    if c != Ordering::Equal {
        return c;
    }
    // Numbers: π + 1 + √2
    let kind = |m: &Mono| if m.is_empty() { 1 } else if m.iter().all(|p| matches!(&*kernel(p.0), Kernel::Base(_))) { 2 } else { 0 };
    kind(a).cmp(&kind(b)).then_with(|| compare(a, b))
}
/// The number in front of the first term, as it is written
pub fn first(s: &Sum) -> Option<Rat> {
    s.0.iter().min_by(|a, b| order(&a.0, &b.0)).map(|t| t.1.clone())
}

/// Writes formulas under conditions: where x is not negative, x^(1/3) is better than a cube root.
pub struct Writer<'a>(pub &'a [Cond]);

/// A product of powers, also negative ones
type Signed = Vec<(K, Power)>;
/// A number, a product of powers, and powers of sums
type Parts = (Rat, Signed, Vec<(Sum, i64)>);

impl Writer<'_> {
    /// The root of a number or formula with a power: √u, ∛u², u^(3/4)
    fn root(&self, n: i64, u: &Sum, p: i64) -> Expr {
        // The second power of ⁴√x is √x.
        let (n, p) = if n % 2 == 0 && p % (n / 2) == 0 { (2, p / (n / 2)) } else { (n, p) };
        let e = self.sum(u);
        let up = |r: Expr| if p == 1 { r } else { Expr::Bin('^', bx(r), bx(Expr::Num(p as f64))) };
        let odd = n % 2 == 1;
        // Only where it is known because of a condition; x² + 1 is never negative anyway.
        let half = odd && !u.is_fixed() && surely(u, self.0).at_least_0() && !surely(u, &[]).at_least_0();
        match n {
            2 => up(Expr::Fn(Func::Sqrt, vec![e])),
            // ⁴√5
            _ if !odd && u.as_rat().is_some() => up(Expr::Fn(Func::Root, vec![Expr::Num(n as f64), e])),
            _ if half || !odd => Expr::Bin('^', bx(e), bx(rat(&Rat::frac(p, n)))),
            3 => up(Expr::Fn(Func::Cbrt, vec![e])),
            _ => up(Expr::Fn(Func::Root, vec![Expr::Num(n as f64), e])),
        }
    }
    fn kernel(&self, k: K, e: Power) -> Expr {
        let x = kernel(k);
        let up = |r: Expr| if e == Power::ONE { r } else { Expr::Bin('^', bx(r), bx(rat(&e.rat()))) };
        match &*x {
            Kernel::Var(i) => up(Expr::Var(*i)),
            Kernel::Letter(c) => up(Expr::Letter((**c).into())),
            Kernel::Pi => up(Expr::Pi),
            Kernel::Real(b) => up(Expr::Near(f64::from_bits(*b))),
            Kernel::Zero(..) => up(Expr::Near(value(k, Power::ONE).map_or(0.0, |v| v.known()))),
            Kernel::Base(b) => self.root(e.d, &Sum::rat(Rat::whole(b.pow(e.n as u32))), 1),
            Kernel::Exp(u) => self.power(&u.scale(&e.rat())),
            Kernel::Root(n, u) if e.d == 1 => self.root(i64::from(*n), u, e.n),
            Kernel::Root(n, u) => up(self.root(i64::from(*n), u, 1)),
            Kernel::Abs(u) => up(Expr::Fn(Func::Abs, vec![self.sum(u)])),
            Kernel::Fn(Func::LogB, v) if v[0].as_rat() == Some(Rat::int(10)) => up(Expr::Fn(Func::Log, vec![self.frac(&v[1])])),
            Kernel::Fn(f, v) => up(Expr::Fn(*f, v.iter().map(|u| self.frac(u)).collect())),
        }
    }
    /// e to the power of `u`, or 2ˣ and xˣ
    fn power(&self, u: &Frac) -> Expr {
        // Everything under one logarithm that stands in every term
        let mut bases = u.n.common().into_iter().filter_map(|(k, e)| match &*kernel(k) {
            Kernel::Fn(Func::Ln, v) if e == Power::ONE => Some((k, v[0].clone())),
            _ => None,
        }).collect::<Vec<_>>();
        // (−x)^ln(3) is 3^ln(−x), but only the first one has a value at 0. The other one is as good where 0 is left out.
        let known = |v: &Frac| v.is_fixed() || self.0.iter().any(|c| matches!(c, Cond::Pos(p) if v.d.is_fixed() && p.primitive() == v.n.primitive()));
        bases.sort_by_key(|b| known(&b.1));
        if let Some((k, v)) = bases.into_iter().next()
            && let Some(n) = u.n.div_exact(&Sum::kernel(k))
        {
            // 2³ˣ = 8ˣ
            let c = n.content();
            if let (Some(b), Some(k)) = (v.as_rat(), c.abs().small().filter(|k| (2..=20).contains(k)))
                && let b = b.pow(k as i32)
                && b.bits() <= 14
            {
                return Expr::Bin('^', bx(rat(&b)), bx(self.frac(&Frac { n: n.scale(&Rat::int(k).inv()), d: u.d.clone() })));
            }
            let up = self.frac(&Frac { n, d: u.d.clone() });
            return Expr::Bin('^', bx(self.frac(&v)), bx(up));
        }
        if u.as_rat().is_some_and(|r| r.is_one()) { Expr::E } else { Expr::Bin('^', bx(Expr::E), bx(self.frac(u))) }
    }

    /// A number, kernels and sums, multiplied: `c · m · (…)² / (…)`
    fn product(&self, c: &Rat, m: &Signed, sums: &[(Sum, i64)]) -> Expr {
        let mut m: Signed = m.iter().filter(|p| p.1.n != 0).copied().collect();
        m.sort_by_key(|p| place(p.0));
        let (mut top, mut below): (Vec<Expr>, Vec<Expr>) = (vec![], vec![]);
        // Roots of numbers under one sign: √2 · √3 = √6
        let mut roots: Vec<(i64, Int)> = vec![];
        for (k, e) in &m {
            if let Kernel::Base(b) = &*kernel(*k) {
                let v = b.pow(e.n as u32);
                match roots.iter_mut().find(|r| r.0 == e.d) {
                    Some(r) => r.1 = r.1.mul(&v),
                    None => roots.push((e.d, v)),
                }
            }
        }
        m.retain(|p| !matches!(&*kernel(p.0), Kernel::Base(_)));
        let mut c = c.clone();
        for (n, v) in &roots {
            // 10^(7/20) rather than ²⁰√10000000, and 10^(27/20) rather than 10·²⁰√10000000
            let (b, j) = v.power();
            if *n <= 12 && (*n < 5 || j == 1 || v.bits() <= 10) {
                top.push(self.root(*n, &Sum::rat(Rat::whole(v.clone())), 1));
                continue;
            }
            let mut e = Rat::frac(i64::from(j), *n);
            let (whole, up) = if c.d.is_one() { (c.n.abs(), 1) } else { (c.d.clone(), -1) };
            if (c.d.is_one() || c.n.abs().is_one())
                && let (base, m) = whole.power()
                && base == b
            {
                e = e.add(&Rat::int(i64::from(m) * up));
                c = Rat::int(i64::from(c.sign()));
            }
            top.push(Expr::Bin('^', bx(rat(&Rat::whole(b))), bx(rat(&e))));
        }
        // ln(x)/ln(10) = log(x)
        while let Some(j) = m.iter().position(|p| p.1.n < 0 && log_base(p.0).is_some())
            && let Some(i) = m.iter().position(|p| p.1 == Power { n: -m[j].1.n, d: 1 } && matches!(&*kernel(p.0), Kernel::Fn(Func::Ln, _)))
            && let (Some(b), Kernel::Fn(_, u)) = (log_base(m[j].0), &*kernel(m[i].0))
        {
            m[i].0 = number_of(Kernel::Fn(Func::LogB, vec![Frac::rat(b), u[0].clone()]));
            m.remove(j);
        }
        // x · xⁿ = xⁿ⁺¹
        while let Some((i, j, up)) = m.iter().enumerate().find_map(|(i, p)| {
            let Kernel::Exp(u) = &*kernel(p.0) else { return None };
            let (_, v, rest) = under_log(u)?;
            let [(vm, vc)] = &v.n.0[..] else { return None };
            let ([(k, Power::ONE)], true, true) = (&vm[..], vc.is_one(), v.d.is_one()) else { return None };
            let j = m.iter().position(|q| q.0 == *k)?;
            let up = rest.scale(&p.1.rat()).add(&Frac::rat(m[j].1.rat()))?;
            Some((i, j, Frac::of(Kernel::Exp(up.mul(&Frac::of(Kernel::Fn(Func::Ln, vec![v])))?))))
        }) {
            m[i] = up.n.0.first().and_then(|t| t.0.first().copied()).unwrap_or(m[i]);
            m.remove(j);
        }
        // sin / cos = tan
        let mut i = 0;
        while i < m.len() {
            let (k, e) = m[i];
            let x = kernel(k);
            let pair = |a: Func, b: Func| match &*x {
                Kernel::Fn(f, v) if *f == a => m.iter().position(|p| p.1.n == -e.n && matches!(&*kernel(p.0), Kernel::Fn(g, w) if *g == b && w == v)).map(|j| (j, v.clone())),
                _ => None,
            };
            let found = [(Func::Sin, Func::Cos, Func::Tan, Func::Cot), (Func::Sinh, Func::Cosh, Func::Tanh, Func::Tanh)].iter().find_map(|(a, b, t, c)| pair(*a, *b).map(|p| (p, *t, *c)));
            if let Some(((j, v), t, c)) = found
                && (e.n > 0 || t == Func::Tan)
            {
                let f = number_of(Kernel::Fn(if e.n > 0 { t } else { c }, v));
                m[i] = (f, Power::int(e.n.abs()));
                m.remove(j);
                if j < i {
                    i -= 1;
                }
            }
            i += 1;
        }
        // |sin| / |cos| = |tan|
        while let Some((i, j, v)) = m.iter().enumerate().find_map(|(i, p)| {
            let single = |k: K, f: Func| match &*kernel(k) {
                Kernel::Abs(s) => match &s.0[..] {
                    [(m, c)] if m.len() == 1 && c.is_one() => match &*kernel(m[0].0) {
                        Kernel::Fn(g, v) if *g == f && m[0].1 == Power::ONE => Some(v[0].clone()),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            };
            let v = single(p.0, Func::Sin)?;
            let j = m.iter().position(|q| q.1.n == -p.1.n && single(q.0, Func::Cos).is_some_and(|w| w == v))?;
            Some((i, j, v))
        }) {
            let e = m[i].1;
            let tan = number_of(Kernel::Fn(if e.n > 0 { Func::Tan } else { Func::Cot }, vec![v]));
            m[i] = (number_of(Kernel::Abs(Sum::kernel(tan))), Power { n: e.n.abs(), d: e.d });
            m.remove(j);
        }
        // √x · x^(1/3) = x^(5/6)
        let is_root = |k: K| matches!(&*kernel(k), Kernel::Root(..));
        while let Some((i, j, k, e)) = m.iter().enumerate().find_map(|(i, p)| {
            let Kernel::Root(n, s) = &*kernel(p.0) else { return None };
            let [(q, c)] = &s.0[..] else { return None };
            if q.len() != 1 || q[0].1 != Power::ONE || is_root(q[0].0) || !c.is_one() || !surely(s, self.0).at_least_0() {
                return None;
            }
            let (j, l) = m.iter().enumerate().skip(i + 1).find_map(|(j, r)| if let Kernel::Root(l, t) = &*kernel(r.0) && t == s { Some((j, *l)) } else { None })?;
            Some((i, j, q[0].0, Power::new(p.1.n * i64::from(l) + m[j].1.n * i64::from(*n), i64::from(*n) * i64::from(l))?))
        }) {
            m.remove(j);
            m.remove(i);
            match m.iter_mut().find(|p| p.0 == k) {
                Some(p) => p.1 = p.1.add(e).unwrap_or(p.1),
                None if e.d == 2 => m.push((number_of(Kernel::Root(2, Sum::kernel(k))), Power::int(e.n))),
                None => m.push((k, e)),
            }
            m.retain(|p| p.1.n != 0);
        }
        // x · x^(1/3) = x^(4/3), but x√x stays.
        while let Some((i, j)) = m.iter().enumerate().find_map(|(i, p)| {
            let Kernel::Root(n, s) = &*kernel(p.0) else { return None };
            let [(q, c)] = &s.0[..] else { return None };
            if *n == 2 || q.len() != 1 || q[0].1 != Power::ONE || is_root(q[0].0) || !c.is_one() || !surely(s, self.0).at_least_0() || surely(s, &[]).at_least_0() {
                return None;
            }
            Some((i, m.iter().position(|r| r.0 == q[0].0)?))
        }) {
            let Kernel::Root(n, _) = &*kernel(m[i].0) else { break };
            // x can have a power with a fraction from the step before.
            let Some(e) = Power::new(m[i].1.n, i64::from(*n)).and_then(|e| e.add(m[j].1)) else { break };
            m[j].1 = e;
            m.remove(i);
            m.retain(|p| p.1.n != 0);
        }
        // All powers of e together, and those of the same other base
        let mut ups: Vec<(Option<Frac>, Frac)> = vec![];
        for (k, e) in &m {
            let Kernel::Exp(u) = &*kernel(*k) else { continue };
            let u = u.scale(&e.rat());
            let base = u.n.common().into_iter().find_map(|(k, e)| match &*kernel(k) {
                Kernel::Fn(Func::Ln, v) if e == Power::ONE => Some(v[0].clone()),
                _ => None,
            });
            let same = ups.iter_mut().find(|p| p.0 == base);
            match same {
                Some(p) if p.1.add(&u).is_some() => {
                    if let Some(s) = p.1.add(&u) {
                        p.1 = s;
                    }
                }
                _ => ups.push((base, u)),
            }
        }
        let (mut front, mut under) = (None, None);
        for (k, e) in &m {
            if place(*k).0 > 6 && (e.n > 0 || matches!(&*kernel(*k), Kernel::Exp(_))) {
                front = front.or(Some(top.len()));
            }
            if let Kernel::Exp(u) = &*kernel(*k) {
                // Where the first of them stood
                if let Some(i) = ups.iter().position(|p| p.0.is_none() == !has_log(u)) {
                    top.push(self.power(&ups.remove(i).1));
                }
                continue;
            }
            let v = self.kernel(*k, Power { n: e.n.abs(), d: e.d });
            if e.n > 0 {
                top.push(v);
            } else {
                if place(*k).0 > 6 {
                    under = under.or(Some(below.len()));
                }
                below.push(v);
            }
        }
        ups.iter().for_each(|p| top.push(self.power(&p.1)));
        // (x + 1)·ln(x + 1)
        let (mut front, mut under) = (front.unwrap_or(top.len()), under.unwrap_or(below.len()));
        for (s, n) in sums {
            let plain = s.kernels().iter().all(|k| is_fixed(*k) || is_letter(*k));
            let v = self.sum(s);
            let v = if n.abs() == 1 { v } else { Expr::Bin('^', bx(v), bx(Expr::Num(n.abs() as f64))) };
            if *n > 0 && plain {
                top.insert(front, v);
                front += 1;
            } else if *n > 0 {
                top.push(v);
            } else if plain {
                below.insert(under, v);
                under += 1;
            } else {
                below.push(v);
            }
        }
        let a = Rat::whole(c.n.abs());
        if !a.is_one() || top.is_empty() {
            top.insert(0, int(&a.n));
        }
        if !c.d.is_one() {
            below.insert(0, int(&c.d));
        }
        let (mut top, below) = (times(top), below);
        if c.sign() < 0 {
            top = match top {
                Expr::Num(v) => Expr::Num(-v),
                Expr::Big(r) => Expr::Big(Arc::new(r.neg())),
                t => Expr::Neg(bx(t)),
            };
        }
        if below.is_empty() { top } else { Expr::Bin('/', bx(top), bx(times(below))) }
    }

    /// Terms with the same letters belong together: (1 + √2)x
    fn groups(&self, s: &Sum) -> Vec<(Mono, Sum)> {
        let mut terms: Vec<&(Mono, Rat)> = s.0.iter().collect();
        terms.sort_by(|a, b| order(&a.0, &b.0));
        let mut out: Vec<(Mono, Sum)> = vec![];
        for (m, c) in terms {
            let (f, v): (Mono, Mono) = m.iter().partition(|p| is_fixed(p.0));
            let t = Sum(vec![(f, c.clone())]);
            match out.iter_mut().find(|g| g.0 == v) {
                Some(g) if !v.is_empty() => g.1 = g.1.add(&t),
                _ => out.push((v, t)),
            }
        }
        out
    }
    /// A sum over a common number, divided by a product
    fn over(&self, s: &Sum, d: &Rat, below: &Signed) -> Expr {
        let mut terms: Vec<Expr> = self.groups(s).into_iter().map(|(m, c)| {
            let mut all: Signed = m;
            for (k, e) in below {
                match all.iter_mut().find(|p| p.0 == *k) {
                    Some(p) => p.1 = p.1.add(Power { n: -e.n, d: e.d }).unwrap_or(p.1),
                    None => all.push((*k, Power { n: -e.n, d: e.d })),
                }
            }
            match &c.0[..] {
                [(f, c)] => {
                    // π·r²/(2π·r) = r/2
                    for (k, e) in f {
                        match all.iter_mut().find(|p| p.0 == *k) {
                            Some(p) => p.1 = p.1.add(*e).unwrap_or(p.1),
                            None => all.push((*k, *e)),
                        }
                    }
                    self.product(&c.div(d), &all, &[])
                }
                _ => {
                    let c = c.scale(&d.inv());
                    let k = c.content();
                    let k = if first(&c).is_some_and(|f| f.sign() < 0) != (k.sign() < 0) { k.neg() } else { k };
                    let inner = self.sum(&c.scale(&k.inv()));
                    // 2(1 + √2)x
                    let rest = self.product(&Rat::whole(k.d.clone()).inv(), &all, &[]);
                    let e = match rest {
                        Expr::Bin('/', t, b) => Expr::Bin('/', bx(put_in(&k.n.abs(), inner, *t)), b),
                        r => put_in(&k.n.abs(), inner, r),
                    };
                    if k.sign() < 0 { neg(e) } else { e }
                }
            }
        }).collect();
        // tan²(x) + 1 rather than 1 + tan²(x)
        if terms.len() > 1 && !s.is_fixed() && matches!(terms[0], Expr::Num(v) if v > 0.0) && !starts_minus(&terms[1]) {
            let one = terms.remove(0);
            terms.push(one);
        }
        // sin(x) − cos(x) rather than −cos(x) + sin(x)
        if terms.first().is_some_and(starts_minus)
            && (s.is_fixed() || s.kernels().iter().any(|k| !is_fixed(*k) && !is_letter(*k)))
            && let Some(i) = terms.iter().position(|t| !starts_minus(t))
        {
            let t = terms.remove(i);
            terms.insert(0, t);
        }
        // 1 − x rather than −x + 1
        if let [a, b] = &terms[..]
            && starts_minus(a)
            && !starts_minus(b)
        {
            terms.swap(0, 1);
        }
        terms.into_iter().reduce(sum_of).unwrap_or(Expr::Num(0.0))
    }
    /// A polynomial without factoring it
    pub fn sum(&self, s: &Sum) -> Expr {
        let d = Rat::whole(s.content().d);
        let each = self.over(s, &Rat::ONE, &vec![]);
        if d.is_one() || s.0.len() < 2 {
            return each;
        }
        // x²/2 + x/3, but (1 + √5)/2
        let all = Expr::Bin('/', bx(self.over(&s.scale(&d), &Rat::ONE, &vec![])), bx(int(&d.n)));
        if cost(&all) < cost(&each) || s.is_fixed() && cost(&all) == cost(&each) { all } else { each }
    }
    /// The shortest form without factoring
    pub fn frac(&self, u: &Frac) -> Expr {
        let mut all = self.expanded(u);
        all.extend(self.factored(u, false));
        shortest(all).unwrap_or(Expr::Num(0.0))
    }
    /// Everything multiplied out
    pub fn expanded(&self, u: &Frac) -> Vec<Expr> {
        if u.d.is_one() {
            return vec![self.sum(&u.n)];
        }
        if let [(m, c)] = &u.d.0[..] {
            // Every term over the denominator, or all of them together
            let one = self.over(&u.n, c, m);
            let d = u.n.content().d;
            let top = self.sum(&u.n.scale(&Rat::whole(d.clone())));
            let below = self.product(&c.mul(&Rat::whole(d)), m, &[]);
            if u.n.0.len() == 1 {
                return vec![one];
            }
            let mut v = vec![one, Expr::Bin('/', bx(top), bx(below))];
            // (eˣ + e⁻ˣ)/2
            let all = c.mul(&Rat::whole(u.n.content().d));
            // 2x + 1/(2√x)
            if u.n.kernels().iter().any(|k| matches!(&*kernel(*k), Kernel::Root(_, s) if u.d.div_exact(s).is_some())) {
                let mut t = u.n.0.clone();
                t.sort_by(|a, b| order(&a.0, &b.0));
                let one = |t: &(Mono, Rat)| self.factored(&Frac::new(Sum(vec![t.clone()]), u.d.clone())?, false);
                v.extend(t.iter().map(one).collect::<Option<Vec<_>>>().and_then(|t| t.into_iter().reduce(|a, b| match b {
                    Expr::Neg(b) => Expr::Bin('-', bx(a), b),
                    b => Expr::Bin('+', bx(a), bx(b)),
                })));
            }
            if !all.is_one() && all.is_whole() {
                v.push(Expr::Bin('/', bx(self.over(&u.n.scale(&all.div(c)), &Rat::ONE, m)), bx(int(&all.n))));
            }
            return v;
        }
        let d = Rat::whole(u.n.content().d);
        // sin x/(x cos x + 2 cos x) = tan x/(x + 2)
        let fits = |(k, e): &(K, Power)| {
            let Kernel::Fn(f, v) = &*kernel(*k) else { return false };
            let other = match f {
                Func::Cos => Func::Sin,
                Func::Sin => Func::Cos,
                Func::Cosh => Func::Sinh,
                Func::Sinh => Func::Cosh,
                _ => return false,
            };
            // Every term has enough of them, so that no fraction is left above the other one.
            let is_other = |k: K| matches!(&*kernel(k), Kernel::Fn(g, w) if *g == other && w == v);
            u.n.0.iter().all(|t| t.0.iter().filter(|p| p.0 == *k || is_other(p.0)).map(|p| p.1.n).sum::<i64>() >= e.n)
        };
        let below: Mono = u.d.common().into_iter().filter(fits).collect();
        if !below.is_empty()
            && let Some(rest) = u.d.div_exact(&Sum(vec![(below.clone(), Rat::ONE)]))
        {
            let top = self.over(&u.n.scale(&d), &Rat::ONE, &below);
            return vec![Expr::Bin('/', bx(top), bx(self.sum(&rest.scale(&d))))];
        }
        let top = self.sum(&u.n.scale(&d));
        let e = Expr::Bin('/', bx(top), bx(self.sum(&u.d.scale(&d))));
        vec![e]
    }
    /// As a sum: what belongs to the same functions of `v` together, x²·ln(x)/2 − x²/4
    pub fn terms(&self, u: &Frac, v: K) -> Option<Expr> {
        // (cos²(x) − 1)·ln(x)/(cos²(x) − 1): what is below as well does not split them.
        let below: Vec<K> = u.d.kernels().into_iter().filter(|&k| k != v && super::zeros::has(k, v)).collect();
        let all = [Some(self.terms_by(u, v, &[])), (!below.is_empty()).then(|| self.terms_by(u, v, &below))];
        shortest(all.into_iter().flatten().flatten().collect())
    }
    fn terms_by(&self, u: &Frac, v: K, below: &[K]) -> Option<Expr> {
        let mut parts: Vec<(Mono, Sum)> = vec![];
        for (m, c) in &u.n.0 {
            let key: Mono = m.iter().filter(|p| p.0 != v && !below.contains(&p.0) && super::zeros::has(p.0, v)).copied().collect();
            let t = Sum(vec![(m.clone(), c.clone())]);
            match parts.iter_mut().find(|p| p.0 == key) {
                Some(p) => p.1 = p.1.add(&t),
                None => parts.push((key, t)),
            }
        }
        let mut list: Vec<Frac> = vec![];
        for (key, s) in parts {
            let f = Frac::new(s, u.d.clone())?;
            // x²/2 + x + 1/(x + 1)
            if key.is_empty() && let Some((q, r)) = super::integrate::whole_part(&f, v) {
                list.extend(q.n.0.iter().map(|t| Frac::new(Sum(vec![t.clone()]), q.d.clone())).collect::<Option<Vec<_>>>()?);
                list.extend(Some(r).filter(|r| !r.is_zero()));
            } else {
                list.push(f);
            }
        }
        let lead = |f: &Frac| f.n.0.iter().map(|t| &t.0).min_by(|a, b| order(a, b)).cloned().unwrap_or_default();
        list.sort_by(|a, b| a.d.kernels().len().cmp(&b.d.kernels().len()).then_with(|| order(&lead(a), &lead(b))));
        let mut terms: Vec<Expr> = list.iter().map(|f| {
            let mut all = vec![];
            all.extend(self.factored(f, true));
            all.extend(self.expanded(f));
            all.extend(self.factored(f, false));
            shortest(all)
        }).collect::<Option<_>>()?;
        if terms.first().is_some_and(starts_minus) && let Some(i) = terms.iter().position(|t| !starts_minus(t)) {
            let t = terms.remove(i);
            terms.insert(0, t);
        }
        terms.into_iter().reduce(sum_of)
    }
    /// The numerator and the denominator as products, if `deep` with factors that cannot be divided any further.
    /// Otherwise only what stands in every term comes out.
    pub fn factored(&self, u: &Frac, deep: bool) -> Option<Expr> {
        self.parts(u, deep, false)
    }
    /// The same, but factors with the same power are multiplied: 4x/(x² − 1)²
    pub fn grouped(&self, u: &Frac) -> Option<Expr> {
        self.parts(u, true, true)
    }
    fn parts(&self, u: &Frac, deep: bool, group: bool) -> Option<Expr> {
        if u.is_zero() {
            return Some(Expr::Num(0.0));
        }
        let split = |s: &Sum| -> Option<Parts> {
            let (mut c, f) = if deep && !s.is_fixed() {
                factors(s)?
            } else {
                let m = s.common();
                let c = s.content();
                let rest = s.div_exact(&Sum(vec![(m.clone(), c.clone())]))?;
                let mut f: Vec<(Sum, Power)> = m.iter().map(|(k, e)| (Sum::kernel(*k), *e)).collect();
                if !rest.is_one() {
                    f.push((rest, Power::ONE));
                }
                (c, f)
            };
            let (mut m, mut sums) = (vec![], vec![]);
            for (f, e) in f {
                match &f.0[..] {
                    [(n, a)] if n.len() == 1 && a.is_one() && n[0].1 == Power::ONE => m.push((n[0].0, e)),
                    _ => {
                        // Every bracket begins with a plus.
                        let f = if first(&f).is_some_and(|c| c.sign() < 0) {
                            if e.n % 2 == 1 {
                                c = c.neg();
                            }
                            f.neg()
                        } else {
                            f
                        };
                        sums.push((f, e.n));
                    }
                }
            }
            Some((c, m, sums))
        };
        let (c, mut m, mut sums) = split(&u.n)?;
        let (d, below, others) = split(&u.d)?;
        for (k, e) in below {
            match m.iter_mut().find(|p| p.0 == k) {
                Some(p) => p.1 = p.1.add(Power { n: -e.n, d: e.d })?,
                None => m.push((k, Power { n: -e.n, d: e.d })),
            }
        }
        // √u / u = 1/√u
        let mut c = c.div(&d);
        let mut others: Vec<(Sum, i64)> = others.into_iter().map(|(s, n)| (s, -n)).collect();
        for i in 0..m.len() {
            let (k, e) = m[i];
            let (r, u) = match &*kernel(k) {
                Kernel::Root(r, u) if !u.is_fixed() => (i64::from(*r), u.clone()),
                Kernel::Abs(u) => (2, u.mul(u)?),
                _ => continue,
            };
            if e.n <= 0 {
                continue;
            }
            // u as a number and factors that all stand in the denominator
            let (cu, f) = if deep { factors(&u)? } else { (u.content(), { let p = u.primitive(); if p.common().is_empty() { vec![(p, Power::ONE)] } else { factors(&u)?.1 } }) };
            let cu = if deep { cu } else { u.content() };
            let mut trial = (m.clone(), others.clone());
            let mut sign = Rat::ONE;
            let ok = f.iter().all(|(f, p)| {
                if let [(n, a)] = &f.0[..]
                    && n.len() == 1
                    && a.is_one()
                {
                    let Some(q) = trial.0.iter_mut().find(|q| q.0 == n[0].0) else { return false };
                    let Some(s) = q.1.add(*p) else { return false };
                    q.1 = s;
                    return s.n <= 0;
                }
                let minus = first(f).is_some_and(|c| c.sign() < 0);
                if minus && p.n % 2 == 1 {
                    sign = sign.neg();
                }
                let f = if minus { f.neg() } else { f.clone() };
                let Some(q) = trial.1.iter_mut().find(|q| q.0 == f) else { return false };
                q.1 += p.n;
                q.1 <= 0
            });
            if ok {
                (m, others) = trial;
                m[i].1 = Power::int(e.n - r);
                c = c.mul(&cu).mul(&sign);
            }
        }
        sums.extend(others.into_iter().filter(|o| o.1 != 0));
        if group {
            // (x − 1)²(x + 1)² = (x² − 1)²
            let mut all: Vec<(Sum, i64)> = vec![];
            for (s, n) in std::mem::take(&mut sums) {
                match all.iter_mut().find(|a| a.1 == n) {
                    Some(a) => a.0 = a.0.mul(&s)?,
                    None => all.push((s, n)),
                }
            }
            for a in &mut all {
                if first(&a.0).is_some_and(|c| c.sign() < 0) {
                    a.0 = a.0.neg();
                    if a.1 % 2 != 0 {
                        c = c.neg();
                    }
                }
            }
            sums = all;
        }
        // −(x − 1)/(x + 1) = (1 − x)/(x + 1)
        if c.n == Int::of(-1) && m.iter().all(|p| p.1.n <= 0) && sums.iter().filter(|s| s.1 > 0).count() == 1
            && let Some(s) = sums.iter_mut().find(|s| s.1 == 1)
            && s.0.0.iter().any(|t| t.1.sign() < 0)
        {
            c = c.neg();
            s.0 = s.0.neg();
        }
        // eˣ·(sin(x) − cos(x)) rather than −eˣ·(cos(x) − sin(x))
        if c.sign() < 0
            && let Some(s) = sums.iter_mut().find(|s| s.1 % 2 == 1 && s.0.0.iter().any(|t| t.1.sign() < 0) && s.0.kernels().iter().any(|k| !is_fixed(*k) && !is_letter(*k)))
        {
            c = c.neg();
            s.0 = s.0.neg();
        }
        sums.sort_by(|a, b| b.1.signum().cmp(&a.1.signum()).then_with(|| cost(&self.sum(&a.0)).cmp(&cost(&self.sum(&b.0)))).then_with(|| {
            // (x + a)(x + b)
            let t = |s: &Sum| crate::show::formula(&self.sum(s), &super::check::Nobody).replace(['−', '-'], "");
            t(&a.0).cmp(&t(&b.0))
        }));
        Some(self.product(&c, &m, &sums))
    }
}
fn has_log(u: &Frac) -> bool {
    u.n.common().iter().any(|(k, e)| *e == Power::ONE && matches!(&*kernel(*k), Kernel::Fn(Func::Ln, _)))
}
/// A number, a sum and a product
fn put_in(n: &Int, sum: Expr, product: Expr) -> Expr {
    let mut v = vec![sum];
    if !n.is_one() {
        v.insert(0, int(n));
    }
    if product != Expr::Num(1.0) {
        v.push(product);
    }
    times(v)
}
/// The logarithm that stands in every term of an exponent, what is under it, and the rest
pub fn under_log(u: &Frac) -> Option<(K, Frac, Frac)> {
    let common = u.n.common();
    let find = |fixed: bool| common.iter().find_map(|(k, e)| match &*kernel(*k) {
        Kernel::Fn(Func::Ln, v) if *e == Power::ONE && v[0].is_fixed() == fixed => Some((*k, v[0].clone())),
        _ => None,
    });
    // ln(5)·ln(x) belongs to x to the power of ln(5).
    let (k, v) = find(false).or_else(|| find(true))?;
    Some((k, v, Frac { n: u.n.div_exact(&Sum::kernel(k))?, d: u.d.clone() }))
}
/// Everything that stands under a logarithm in an exponent, with what this logarithm is multiplied by: where it is 0, the power
/// is 0. As formulas, (x − 2)^ln(x) and x^ln(x − 2) are the same, so this gives both x − 2 and x.
pub fn bases(u: &Frac) -> Vec<(Frac, Frac)> {
    u.n.kernels().into_iter().filter(|k| !u.d.kernels().contains(k)).filter_map(|k| match &*kernel(k) {
        Kernel::Fn(Func::Ln, v) if !v[0].is_fixed() => {
            let parts = u.n.along(k);
            // x^ln(x) has ln²(x) and no value at 0.
            let [.., (Power::ONE, w)] = &parts[..] else { return None };
            Some((v[0].clone(), Frac { n: w.clone(), d: u.d.clone() }))
        }
        _ => None,
    }).collect()
}
/// The number under a logarithm that can be a base
fn log_base(k: K) -> Option<Rat> {
    match &*kernel(k) {
        Kernel::Fn(Func::Ln, v) => v[0].as_rat().filter(|r| r.is_whole() && r.bits() < 20),
        _ => None,
    }
}
pub fn shortest(v: Vec<Expr>) -> Option<Expr> {
    // The first one of equally long ones
    v.into_iter().reduce(|a, b| if cost(&b) < cost(&a) { b } else { a })
}
