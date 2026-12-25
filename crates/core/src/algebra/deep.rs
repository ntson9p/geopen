//! One form for everything that means the same: sin(2x) as 2 sin(x) cos(x), ln(8) as 3 ln(2), cosh(x) with powers of e.
//! It is longer than what anybody wants to read, but in it, equal formulas become equal.

use super::form::*;
use super::int::{Int, Rat};
use super::read::*;
use super::spend;
use crate::expr::Func;

/// Is the formula 0 wherever it has a value? `false` only means that this was not found.
pub fn vanishes(u: &Frac) -> bool {
    if u.is_zero() {
        return true;
    }
    // Nothing in it that could be written in another way
    let plain = |k: &K| match &*kernel(*k) {
        Kernel::Var(_) | Kernel::Letter(_) | Kernel::Pi | Kernel::Real(_) | Kernel::Zero(..) | Kernel::Base(_) => true,
        Kernel::Exp(u) => u.as_rat().is_some(),
        _ => false,
    };
    if u.n.kernels().iter().all(plain) {
        return is_zero_of(&u.n).unwrap_or(false);
    }
    // Numbers that are surely not 0 need no other form.
    if u.is_fixed() && u.interval().is_some_and(|i| i.sign() != 0) {
        return false;
    }
    let same = || {
        let d = deep(&Frac::sum(u.n.clone()), &[])?;
        Some(d.is_zero() || pythagoras(&d, Func::Cos)?.is_zero())
    };
    same().unwrap_or(false)
}
/// Is it a polynomial in a zero of another one, which divides it?
fn is_zero_of(s: &Sum) -> Option<bool> {
    let (k, p, _, 1) = s.in_one()? else { return None };
    let Kernel::Zero(f, ..) = &*kernel(k) else { return None };
    use super::poly::{div_exact, primitive};
    Some(f.len() > 1 && div_exact(&primitive(&p), &primitive(f)).is_some())
}
/// Are both the same wherever they have a value?
pub fn same(a: &Frac, b: &Frac) -> bool {
    a == b || a.sub(b).is_some_and(|d| vanishes(&d))
}

/// Replaces cos² by 1 − sin² (or sin² by 1 − cos²), and cosh² by 1 + sinh² and the other way round.
pub fn pythagoras(u: &Frac, away: Func) -> Option<Frac> {
    let (from, to, hf, ht) = if away == Func::Cos { (Func::Cos, Func::Sin, Func::Cosh, Func::Sinh) } else { (Func::Sin, Func::Cos, Func::Sinh, Func::Cosh) };
    u.map(&mut |k, e| {
        let x = kernel(k);
        let Kernel::Fn(f, v) = &*x else { return Frac::power_of(k, e) };
        if (*f != from && *f != hf) || e.n < 2 {
            return Frac::power_of(k, e);
        }
        let other = Frac::of(Kernel::Fn(if *f == from { to } else { ht }, v.clone())).pow(2)?;
        let square = if *f == from {
            Frac::int(1).sub(&other)?
        } else {
            // cosh² = 1 + sinh², sinh² = cosh² − 1
            other.add(&Frac::int(if hf == Func::Cosh { 1 } else { -1 }))?
        };
        let p = square.pow((e.n / 2).try_into().ok()?)?;
        if e.n % 2 == 1 { p.mul(&Frac::power_of(k, Power::ONE)?) } else { Some(p) }
    })
}

/// The smallest angles that all others are multiples of, one for each kind: x/2 for x and 3x/2
#[derive(Default)]
struct Angles(Vec<(Sum, Rat)>);

fn largest_part(a: &Rat, b: &Rat) -> Rat {
    // The greatest fraction of which both are multiples
    Rat::new(a.n.mul(&b.d).gcd(&b.n.mul(&a.d)), a.d.mul(&b.d))
}

impl Angles {
    fn collect(&mut self, u: &Frac, depth: u32) {
        for k in u.kernels() {
            match &*kernel(k) {
                Kernel::Fn(f, v) => {
                    if matches!(f, Func::Sin | Func::Cos) {
                        self.angle(&v[0]);
                    }
                    if depth < 5 {
                        v.iter().for_each(|v| self.collect(v, depth + 1));
                    }
                }
                Kernel::Exp(v) if depth < 5 => self.collect(v, depth + 1),
                Kernel::Root(_, s) | Kernel::Abs(s) if depth < 5 => self.collect(&Frac::sum(s.clone()), depth + 1),
                _ => {}
            }
        }
    }
    fn angle(&mut self, u: &Frac) {
        if !u.d.is_one() {
            return;
        }
        for (m, c) in &u.n.0 {
            let s = Sum(vec![(m.clone(), Rat::ONE)]);
            match self.0.iter_mut().find(|a| a.0 == s) {
                Some(a) => a.1 = largest_part(&a.1, c),
                None => self.0.push((s, c.abs())),
            }
        }
    }
    /// Sine and cosine, written with those of the smallest angles
    fn turn(&self, u: &Frac) -> Option<(Frac, Frac)> {
        if !u.d.is_one() {
            return Some((sine(u, false)?, sine(u, true)?));
        }
        let mut out = (Frac::int(0), Frac::int(1));
        for (m, c) in &u.n.0 {
            let s = Sum(vec![(m.clone(), Rat::ONE)]);
            let whole = Frac::sum(s.scale(c));
            let step = self.0.iter().find(|a| a.0 == s).map_or_else(|| c.abs(), |a| a.1.clone());
            // Multiples of π with a short sine need no other form.
            let one = (sine(&whole, false)?, sine(&whole, true)?);
            let short = |v: &Frac| !v.kernels().iter().any(|k| matches!(&*kernel(*k), Kernel::Fn(..)));
            let (sin, cos) = if short(&one.0) && short(&one.1) {
                one
            } else {
                let n = c.div(&step).small()?;
                let base = Frac::sum(s.scale(&step));
                let (a, b) = (sine(&base, false)?, sine(&base, true)?);
                if n.abs() > 16 {
                    return None;
                }
                let (mut s, mut c) = (Frac::int(0), Frac::int(1));
                for _ in 0..n.abs() {
                    (s, c) = (s.mul(&b)?.add(&c.mul(&a)?)?, c.mul(&b)?.sub(&s.mul(&a)?)?);
                }
                (if n < 0 { s.neg() } else { s }, c)
            };
            out = (out.0.mul(&cos)?.add(&out.1.mul(&sin)?)?, out.1.mul(&cos)?.sub(&out.0.mul(&sin)?)?);
        }
        Some(out)
    }
}

/// The form in which equal formulas are equal. The conditions hold wherever the formula has a value.
pub fn deep(u: &Frac, conds: &[Cond]) -> Option<Frac> {
    let mut angles = Angles::default();
    angles.collect(u, 0);
    let r = change(u, conds, &angles, 0)?;
    // A logarithm can bring new angles out, but one more time is enough.
    Some(r)
}
/// Is a formula with waves a multiple of another one? 1 + cos(2x) = 2 cos²(x) is one of cos(x).
pub fn divides_waves(a: &Sum, b: &Sum) -> bool {
    let has = |s: &Sum| s.kernels().iter().any(|k| matches!(&*kernel(*k), Kernel::Fn(Func::Sin | Func::Cos, _)));
    let is = || {
        let (a, b) = (Frac::sum(a.clone()), Frac::sum(b.clone()));
        let mut angles = Angles::default();
        angles.collect(&a, 0);
        angles.collect(&b, 0);
        let (a, b) = (change(&a, &[], &angles, 0)?, change(&b, &[], &angles, 0)?);
        let one = |f: Func| Some(pythagoras(&b, f)?.n.div_exact(&pythagoras(&a, f)?.n)?.0.len());
        one(Func::Cos).or_else(|| one(Func::Sin)).or_else(|| Some(squares(&b, false)?.n.div_exact(&squares(&a, false).unwrap_or(a).n)?.0.len()))
    };
    has(a) && has(b) && super::attempt(20_000, is).is_some()
}
fn change(u: &Frac, conds: &[Cond], angles: &Angles, depth: u32) -> Option<Frac> {
    spend(20)?;
    if depth > 6 {
        return None;
    }
    let inner = |v: &Frac| change(v, conds, angles, depth + 1);
    u.map(&mut |k, e| {
        let whole = |v: Frac| if e.d == 1 { v.pow(e.n.try_into().ok()?) } else { None };
        match &*kernel(k) {
            Kernel::Exp(v) => exp(&inner(v)?.scale(&e.rat()), conds),
            Kernel::Abs(s) => whole(abs(&inner(&Frac::sum(s.clone()))?, conds, true)?),
            Kernel::Root(n, s) => {
                let v = inner(&Frac::sum(s.clone()))?;
                whole(root_of_waves(*n, &v, conds, false)?)
            }
            Kernel::Fn(f, v) => {
                let v: Vec<Frac> = v.iter().map(inner).collect::<Option<_>>()?;
                let u = &v[0];
                whole(match f {
                    Func::Ln => logs(u, conds)?,
                    Func::Sin => angles.turn(u)?.0,
                    Func::Cos => angles.turn(u)?.1,
                    Func::Sinh | Func::Cosh => {
                        let (a, b) = (exp(u, conds)?, exp(&u.neg(), conds)?);
                        (if *f == Func::Sinh { a.sub(&b)? } else { a.add(&b)? }).scale(&Rat::frac(1, 2))
                    }
                    // arccos(u) = π/2 − arcsin(u)
                    Func::Acos => pi().scale(&Rat::frac(1, 2)).sub(&Reader::default().apply(Func::Asin, &v)?)?,
                    // log and others were changed when they were read.
                    _ => Reader { conds: conds.to_vec(), nowhere: false }.apply(*f, &v)?,
                })
            }
            _ => Frac::power_of(k, e),
        }
    })
}
fn roots(u: &Frac) -> usize {
    u.kernels().iter().filter(|k| matches!(&*kernel(**k), Kernel::Root(..))).count()
}
/// 1 − sin²(x) = cos²(x) is never negative.
pub fn is_square_of_waves(u: &Frac) -> bool {
    let has = u.kernels().iter().any(|k| matches!(&*kernel(*k), Kernel::Fn(Func::Sin | Func::Cos, _)));
    let is = || {
        let square = |w: Frac| {
            let (c, f) = factors(&w.n.mul(&w.d)?)?;
            (c.sign() > 0 && f.iter().all(|(f, e)| e.d == 1 && e.n % 2 == 0 || surely(f, &[]).at_least_0())).then_some(())
        };
        [pythagoras(u, Func::Cos), pythagoras(u, Func::Sin), squares(u, false), squares(u, true)].into_iter().flatten().find_map(square)
    };
    has && super::attempt(20_000, is).is_some()
}
/// √(1 − sin²(x)) = |cos(x)|, and √(1 + 2 sin(x) cos(x)) = |sin(x) + cos(x)|: with sin² + cos² = 1, there is a square below.
/// With `half`, also √(1 + cos(x)) = √2·|cos(x/2)|.
pub fn root_of_waves(n: u32, u: &Frac, conds: &[Cond], half: bool) -> Option<Frac> {
    let plain = split_root(n, u, conds)?;
    let is_wave = |k: &K| matches!(&*kernel(*k), Kernel::Fn(Func::Sin | Func::Cos | Func::Sinh | Func::Cosh, _));
    if roots(&plain) == 0 || !u.kernels().iter().any(is_wave) {
        return Some(plain);
    }
    let mut best = plain;
    for w in [pythagoras(u, Func::Cos), pythagoras(u, Func::Sin), squares(u, false), if half { squares(u, true) } else { None }].into_iter().flatten() {
        if let Some(r) = split_root(n, &w, conds).filter(|r| roots(r) < roots(&best)) {
            best = r;
        }
    }
    Some(best)
}
/// All terms with two waves: 1 as sin² + cos², and with `half`, sin(x) as 2 sin(x/2) cos(x/2)
fn squares(u: &Frac, half: bool) -> Option<Frac> {
    let is_wave = |k: K| matches!(&*kernel(k), Kernel::Fn(Func::Sin | Func::Cos, _));
    let mut angles = u.kernels().into_iter().filter_map(|k| if let Kernel::Fn(Func::Sin | Func::Cos, v) = &*kernel(k) { Some(v[0].clone()) } else { None });
    let x = angles.next()?;
    if angles.any(|a| a != x) {
        return None;
    }
    let y = if half { x.scale(&Rat::frac(1, 2)) } else { x };
    let wave = |f: Func| Frac::of(Kernel::Fn(f, vec![y.clone()]));
    let (sin, cos) = (wave(Func::Sin), wave(Func::Cos));
    let (s2, c2) = (sin.pow(2)?, cos.pow(2)?);
    let s = u.n.0.iter().try_fold(Frac::int(0), |a, (m, c)| {
        let (w, rest): (Mono, Mono) = m.iter().partition(|p| is_wave(p.0));
        let n: i64 = w.iter().map(|p| if p.1.d == 1 { p.1.n } else { 9 }).sum();
        let by = match (n, &w[..]) {
            (0, _) => s2.add(&c2)?,
            (1, [(k, _)]) if half => if matches!(&*kernel(*k), Kernel::Fn(Func::Sin, _)) { sin.mul(&cos)?.scale(&Rat::int(2)) } else { c2.sub(&s2)? },
            (2, _) if !half => Frac::sum(Sum(vec![(w, Rat::ONE)])),
            _ => return None,
        };
        a.add(&Frac::sum(Sum(vec![(rest, c.clone())])).mul(&by)?)
    })?;
    s.div(&Frac::sum(u.d.clone()))
}
/// A root as the product of the roots of all factors that cannot be negative
fn split_root(n: u32, u: &Frac, conds: &[Cond]) -> Option<Frac> {
    if u.is_fixed() {
        return root(n, u, conds);
    }
    let below = root(n, &Frac::sum(u.d.clone()), conds);
    // Only with a positive denominator, √(a/b) = √a / √b.
    let (top, below) = match below {
        Some(b) if surely(&u.d, conds) == Sign::Pos || n % 2 == 1 => (u.n.clone(), b),
        _ => (u.n.mul(&u.d.pow(n - 1)?)?, if n % 2 == 1 { Frac::sum(u.d.clone()) } else { abs(&Frac::sum(u.d.clone()), conds, true)? }),
    };
    let (c, f) = factors(&top)?;
    let mut rest = Frac::rat(Rat::int(c.sign().into()));
    let mut out = root(n, &Frac::rat(c.abs()), conds)?;
    let up = |(f, e): &(Sum, Power)| if e.d == 1 { Frac::sum(f.clone()).pow(e.n.try_into().ok()?) } else { let [(m, _)] = &f.0[..] else { return None }; Frac::power_of(m[0].0, *e) };
    let (mut alone, others): (Vec<_>, Vec<_>) = f.into_iter().partition(|(f, e)| e.d == 1 && (n % 2 == 1 || surely(f, conds).at_least_0()));
    for t in &others {
        rest = rest.mul(&up(t)?)?;
    }
    // √(a²b) has a value for a = 0 and b < 0, but a·√b has none.
    if n % 2 == 0 && !surely(&rest.n, conds).at_least_0() {
        let left = rest.n.clone();
        let is_safe = |f: &Sum| surely(f, conds) == Sign::Pos || !u.d.is_fixed() && u.d.div_exact(f).is_some() || fits_at(f, &left)
            || conds.iter().any(|c| matches!(c, Cond::NonZero(q) if q.primitive() == f.primitive()));
        for t in alone.extract_if(.., |t| !is_safe(&t.0)) {
            rest = rest.mul(&up(&t)?)?;
        }
    }
    for (f, e) in &alone {
        out = out.mul(&root(n, &Frac::sum(f.clone()), conds)?.pow(e.n.try_into().ok()?)?)?;
    }
    out.mul(&root(n, &rest, conds)?)?.div(&below)
}
/// √x·∛x/x = 1/x^(1/6): if all roots of the same letter are powers of one, everything is a quotient of polynomials in it.
pub fn one_root(u: &Frac, conds: &[Cond]) -> Option<Frac> {
    struct One {
        n: u32,
        under: Sum,
        t: K,
        /// x = (tⁿ − b)/a if a x + b is under the root
        x: K,
        is: Frac,
    }
    let root = |k: K| if let Kernel::Root(n, s) = &*kernel(k) { Some((*n, s.clone())) } else { None };
    let mut all: Vec<One> = vec![];
    for (n, s) in u.kernels().into_iter().filter_map(root).filter(|r| !r.1.is_fixed()) {
        if let Some(o) = all.iter_mut().find(|o| o.under == s) {
            o.n = o.n / Int::of(n.into()).gcd(&Int::of(o.n.into())).small()? as u32 * n;
        } else if let Some((x, p, c, 1)) = s.in_one()
            && let [b, a] = &p[..]
            && !all.iter().any(|o| o.x == x)
        {
            // Not finished: tⁿ comes when n is known.
            let is = Frac::rat(Rat::whole(b.clone()).mul(&c).neg());
            all.push(One { n, under: s.clone(), t: number_of(Kernel::Letter(format!("\u{3}{x}").into())), x, is: is.scale(&Rat::whole(a.clone()).mul(&c).inv()) });
        }
    }
    all.retain(|o| o.n % 2 == 1 || surely(&o.under, conds).at_least_0());
    if all.is_empty() || all.iter().any(|o| o.n > 60) {
        return None;
    }
    for o in &mut all {
        let (_, p, c, _) = o.under.in_one()?;
        o.is = Frac::power_of(o.t, Power::int(o.n.into()))?.scale(&Rat::whole(p[1].clone()).mul(&c).inv()).add(&o.is)?;
    }
    let r = u.map(&mut |k, e| {
        let whole = |v: Frac| if e.d == 1 { v.pow(e.n.try_into().ok()?) } else { None };
        if let Some(o) = all.iter().find(|o| o.x == k) {
            return whole(o.is.clone());
        }
        match root(k).and_then(|(m, w)| Some((m, all.iter().find(|o| o.under == w)?))) {
            Some((m, o)) => whole(Frac::power_of(o.t, Power::int(i64::from(o.n / m)))?),
            None => Frac::power_of(k, e),
        }
    })?;
    r.map(&mut |k, e| match all.iter().find(|o| o.t == k) {
        Some(o) => Frac::sum(Sum::kernel(number_of(Kernel::Root(o.n, o.under.clone())))).pow(e.n.try_into().ok()?),
        None => Frac::power_of(k, e),
    })
}
/// A logarithm as the sum of those of all factors
fn logs(u: &Frac, conds: &[Cond]) -> Option<Frac> {
    let mut out = Frac::int(0);
    for (s, minus) in [(&u.n, false), (&u.d, true)] {
        let (c, f) = factors(s)?;
        let mut sum = Frac::int(0);
        for (v, k) in [(&c.n, 1), (&c.d, -1)] {
            for (p, n) in primes(v)? {
                sum = sum.add(&ln(&Frac::rat(Rat::whole(p)))?.scale(&Rat::int(n * k)))?;
            }
        }
        for (f, e) in f {
            let v = if surely(&f, conds) == Sign::Pos {
                ln(&Frac::sum(f.clone()))?
            } else if f.is_fixed() {
                ln(&abs(&Frac::sum(f.clone()), conds, false)?)?
            } else {
                // Not 0, because the logarithm has a value
                ln(&abs(&Frac::sum(f.clone()), conds, true)?)?
            };
            sum = sum.add(&v.scale(&e.rat()))?;
        }
        out = if minus { out.sub(&sum)? } else { out.add(&sum)? };
    }
    Some(out)
}

/// The numbers under logarithms in a formula, like 2 and 10
pub fn log_numbers(u: &Frac) -> Vec<Int> {
    u.kernels().iter().filter_map(|k| if let Kernel::Fn(Func::Ln, v) = &*kernel(*k) { v[0].as_rat().filter(Rat::is_whole).map(|r| r.n) } else { None }).collect()
}
