//! The commands that write a formula in another way. What they give has a value for the same numbers as before, or says
//! where it has none: `(x² − 1)/(x − 1)` is `x + 1, x ≠ 1`.

use super::deep::{deep, divides_waves, one_root, pythagoras, root_of_waves};
use super::form::*;
use super::int::{Int, Rat};
use super::read::*;
use super::write::{Writer, cost, decimals, has_decimals, int, rat, shortest, too_large};
use super::zeros::{Set, is_rough, region};
use super::{attempt, poly, spend};
use crate::expr::{Expr, Func};
use crate::ops::{Kind, Op};

/// What is wanted
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Way {
    Simple,
    Expand,
    Factor,
}

fn bx(e: Expr) -> Box<Expr> {
    Box::new(e)
}
pub fn bin(op: char, a: Expr, b: Expr) -> Expr {
    Expr::Bin(op, bx(a), bx(b))
}
pub fn all(op: char, v: Vec<Expr>) -> Option<Expr> {
    v.into_iter().reduce(|a, b| bin(op, a, b))
}
/// The formula where a condition holds
pub fn only(c: Option<Expr>, e: Expr) -> Expr {
    match c {
        Some(c) => Expr::Cmd(Op::If, Kind::Num, vec![c, e]),
        None => e,
    }
}

/// `a > b` for the condition a − b > 0
pub fn compared(p: &Sum, op: char) -> Expr {
    let w = Writer(&[]);
    // With a plus in front of the first letter, and numbers on the right
    let flip = |op: char| match op {
        '>' => '<',
        '<' => '>',
        '≥' => '≤',
        '≤' => '≥',
        o => o,
    };
    let first = super::write::first(&Sum(p.0.iter().filter(|t| t.0.iter().any(|k| !is_fixed(k.0))).cloned().collect()));
    let (p, op) = if first.is_some_and(|c| c.sign() < 0) { (p.neg(), flip(op)) } else { (p.clone(), op) };
    let (mut l, mut r): (Vec<_>, Vec<_>) = p.0.iter().cloned().partition(|t| t.1.sign() > 0 && t.0.iter().any(|k| !is_fixed(k.0)));
    if l.is_empty() {
        std::mem::swap(&mut l, &mut r);
    }
    bin(op, w.sum(&Sum(l)), w.sum(&Sum(r).neg()))
}
/// The numbers whose logarithms are added, as a product minus the one of those that are subtracted
fn without_logs(p: &Sum) -> Option<Frac> {
    let (mut a, mut b) = (Frac::int(1), Frac::int(1));
    for (m, c) in &p.0 {
        let [(k, Power::ONE)] = m[..] else { return None };
        let Kernel::Fn(Func::Ln, u) = &*kernel(k) else { return None };
        let n = c.small().filter(|n| n.abs() <= 4)?;
        let side = if n > 0 { &mut a } else { &mut b };
        *side = side.mul(&u[0].pow(n.abs() as i32)?)?;
    }
    a.sub(&b)
}
pub fn cond(c: &Cond) -> Expr {
    match c {
        // ln(a) ≠ 0
        Cond::NonZero(p) if let [(m, _)] = &p.0[..]
            && let [(k, _)] = m[..]
            && let Kernel::Fn(Func::Ln, u) = &*kernel(k)
            && let Some(d) = u[0].sub(&Frac::int(1)) =>
        {
            compared(&d.n, '≠')
        }
        // b ≠ a² for ln(b) − 2·ln(a) ≠ 0, and ab ≠ 1 for ln(a) + ln(b) ≠ 0
        Cond::NonZero(p) if p.0.len() > 1 && let Some(d) = without_logs(&p.primitive()) => compared(&d.n, '≠'),
        Cond::NonZero(p) => compared(p, '≠'),
        Cond::NonNeg(p) => compared(p, '≥'),
        Cond::Pos(p) => compared(p, '>'),
        Cond::Power(u, v) => {
            let w = Writer(&[]);
            let zero = |op, u: &Frac| bin(op, w.frac(u), Expr::Num(0.0));
            bin('∨', zero('>', u), bin('∧', zero('≡', u), zero('>', v)))
        }
    }
}

/// The only letter of some conditions
pub fn letter(conds: &[Cond]) -> Option<K> {
    let mut out = vec![];
    fn look(u: &[&Sum], out: &mut Vec<K>) {
        for k in u.iter().flat_map(|s| s.kernels()) {
            match &*kernel(k) {
                Kernel::Var(_) | Kernel::Letter(_) => out.push(k),
                Kernel::Exp(u) => look(&[&u.n, &u.d], out),
                Kernel::Root(_, s) | Kernel::Abs(s) => look(&[s], out),
                Kernel::Fn(_, v) => v.iter().for_each(|u| look(&[&u.n, &u.d], out)),
                _ => {}
            }
        }
    }
    for c in conds {
        match c {
            Cond::NonZero(s) | Cond::NonNeg(s) | Cond::Pos(s) => look(&[s], &mut out),
            Cond::Power(u, v) => look(&[&u.n, &u.d, &v.n, &v.d], &mut out),
        }
    }
    out.sort_unstable();
    out.dedup();
    if let [k] = out[..] { Some(k) } else { None }
}
/// A letter or variable as an expression
pub fn name(k: K) -> Expr {
    match &*kernel(k) {
        Kernel::Var(i) => Expr::Var(*i),
        Kernel::Letter(c) => Expr::Letter((**c).into()),
        _ => Expr::Num(0.0),
    }
}

/// Is it known exactly, or are there only the first digits?
pub fn equals(p: &Frac) -> char {
    if super::zeros::is_rough(p) || is_measured(p) { '≈' } else { '≡' }
}
/// Is there a length in it that was measured?
fn is_measured(u: &Frac) -> bool {
    let sum = |s: &Sum| is_measured(&Frac::sum(s.clone()));
    u.kernels().iter().any(|k| match &*kernel(*k) {
        Kernel::Real(_) => true,
        Kernel::Exp(u) => is_measured(u),
        Kernel::Root(_, s) | Kernel::Abs(s) => sum(s),
        Kernel::Fn(_, a) => a.iter().any(is_measured),
        _ => false,
    })
}
/// A number in its shortest form
pub fn neat(p: &Frac) -> Expr {
    // Digits of 3 − t², where t is known only by its digits
    if (super::zeros::is_rough(p) || is_measured(p))
        && let Some(i) = p.interval()
    {
        return Expr::Near(i.known());
    }
    forms(p, &[]).into_iter().min_by_key(cost).unwrap_or(Expr::Num(0.0))
}
/// Steps of a length: 2kπ, kπ/2
pub fn turns(t: &Frac, k: &Expr) -> Expr {
    let part = |r: &Rat, p: Option<Expr>| {
        let mut v = vec![];
        if !r.n.is_one() {
            v.push(int(&r.n));
        }
        v.push(k.clone());
        v.extend(p);
        let e = all('*', v).unwrap_or(Expr::Num(0.0));
        if r.is_whole() { e } else { bin('/', e, int(&r.d)) }
    };
    if let Some(r) = t.as_rat() {
        return part(&r, None);
    }
    match (pi().n.0.first(), &t.n.0[..], t.d.as_rat()) {
        (Some(p), [(m, c)], Some(d)) if *m == p.0 && d.is_one() => part(c, Some(Expr::Pi)),
        _ => bin('*', k.clone(), neat(t)),
    }
}

impl Set {
    /// As conditions: x < −1 ∨ x > 3. None if it is everything. With `n`, all of its parts are named; without it, there must
    /// not be any steps.
    pub fn write(&self, x: &Expr, n: Option<&Expr>) -> Option<Option<Expr>> {
        if self.is_all() {
            return Some(None);
        }
        if self.is_empty() {
            return Some(Some(Expr::Bool(false)));
        }
        let step = match (&self.step, n) {
            (None, _) => None,
            (Some(s), Some(n)) => Some(turns(s, n)),
            _ => return None,
        };
        let turn = |e: Expr| match &step {
            None => e,
            Some(s) if e == Expr::Num(0.0) => s.clone(),
            Some(s) => bin('+', e, s.clone()),
        };
        let number = |p: &Frac| turn(neat(p));
        let len = self.at.len();
        let mut parts: Vec<Expr> = vec![];
        if self.step.is_some() {
            // Only places are missing: x ≠ π/2 + πk
            if !self.open.contains(&false) {
                let v = self.at.iter().zip(&self.on).filter(|(_, on)| !**on).map(|(p, _)| bin('≠', x.clone(), number(p))).collect();
                return Some(all('∧', v));
            }
            for i in 0..len {
                let next = (i + 1) % len;
                let after = self.open[next];
                if self.on[i] && !self.open[i] && !after {
                    parts.push(bin(equals(&self.at[i]), x.clone(), number(&self.at[i])));
                }
                if !after || self.open[i] && self.on[i] {
                    continue;
                }
                // From here to the next edge; what is in the middle and does not belong to it, too
                let mut j = next;
                while self.on[j] && self.open[(j + 1) % len] && j != i {
                    j = (j + 1) % len;
                }
                let (a, mut b) = (&self.at[i], self.at[j].clone());
                if j <= i {
                    b = b.add(self.step.as_ref()?)?;
                }
                let (l, r) = (if self.on[i] { '≤' } else { '<' }, if self.on[j] { '≤' } else { '<' });
                parts.push(bin('∧', bin(l, number(a), x.clone()), bin(r, x.clone(), number(&b))));
            }
            return Some(all('∨', parts));
        }
        let mut i = 0;
        while i <= len {
            if !self.open[i] {
                if i < len && self.on[i] && !self.open[i + 1] {
                    parts.push(bin(equals(&self.at[i]), x.clone(), number(&self.at[i])));
                }
                i += 1;
                continue;
            }
            // The part begins before place i and goes on while only places are missing.
            let low = if i > 0 { Some(i - 1) } else { None };
            let mut holes = vec![];
            while i < len && self.open[i + 1] {
                if !self.on[i] {
                    holes.push(bin('≠', x.clone(), number(&self.at[i])));
                }
                i += 1;
            }
            let high = if i < len { Some(i) } else { None };
            let mut v: Vec<Expr> = match (low, high) {
                (None, None) => vec![],
                (None, Some(h)) => vec![bin(if self.on[h] { '≤' } else { '<' }, x.clone(), number(&self.at[h]))],
                (Some(l), None) => vec![bin(if self.on[l] { '≥' } else { '>' }, x.clone(), number(&self.at[l]))],
                (Some(l), Some(h)) => {
                    let (a, b) = (number(&self.at[l]), number(&self.at[h]));
                    vec![bin('∧', bin(if self.on[l] { '≤' } else { '<' }, a, x.clone()), bin(if self.on[h] { '≤' } else { '<' }, x.clone(), b))]
                }
            };
            v.extend(holes);
            parts.push(all('∧', v)?);
            i += 1;
        }
        Some(all('∨', parts))
    }
    pub fn is_exact(&self) -> bool {
        !self.at.iter().any(is_rough)
    }
}

/// Do all of the first conditions hold wherever the others do?
pub fn covers(have: &[Cond], wanted: &[Cond]) -> Option<()> {
    let mut both = wanted.to_vec();
    both.extend(have.iter().cloned());
    if let Some(v) = letter(&both)
        && let (Some(a), Some(b)) = (region(v, wanted, None), region(v, have, None))
    {
        return a.with(&b, |a, b| a && !b)?.is_empty().then_some(());
    }
    have.iter().all(|c| implied(c, wanted)).then_some(())
}
/// Does c hold wherever all of the others hold? a − b is not 0 if √a + √b and √a − √b are not.
fn implied(c: &Cond, wanted: &[Cond]) -> bool {
    wanted.iter().any(|d| follows(c, d)) || matches!(c, Cond::NonZero(p) if halves(p, wanted).is_some())
}
/// Two of the conditions whose product this is
fn halves(p: &Sum, wanted: &[Cond]) -> Option<(usize, usize)> {
    let p = p.primitive();
    let get = |i: usize| if let Cond::NonZero(q) | Cond::Pos(q) = &wanted[i] { Some(q) } else { None };
    (0..wanted.len()).flat_map(|i| (i..wanted.len()).map(move |j| (i, j))).find(|&(i, j)| {
        get(i).zip(get(j)).and_then(|(a, b)| a.mul(b)).is_some_and(|q| q.primitive() == p)
    })
}
/// Does c hold wherever d holds?
pub fn follows(c: &Cond, d: &Cond) -> bool {
    let product = |u: &Frac| u.n.mul(&u.d);
    match (c, d) {
        // x − √a is not 0 where x² − a is not.
        (Cond::NonZero(a), Cond::NonZero(b) | Cond::Pos(b)) => a.primitive() == b.primitive() || without_root(a).is_some_and(|a| a.primitive() == b.primitive()) || divides_waves(a, b) || b.mul(b).is_some_and(|b| divides_waves(a, &b)),
        (Cond::NonNeg(a), Cond::Pos(b)) => a == b,
        // |ax + b| > 0
        (Cond::Pos(a), Cond::NonZero(b)) => match &a.primitive().0[..] {
            [(m, c)] if m.len() == 1 && c.sign() > 0 => matches!(&*kernel(m[0].0), Kernel::Abs(s) if s.primitive() == b.primitive()),
            _ => false,
        },
        (Cond::Power(u, _), Cond::Pos(b)) => product(u).as_ref() == Some(b),
        // If n > 0, then 2n > 0 and n + 1 > 0.
        (Cond::Power(u, a), Cond::Power(v, b)) => {
            let more = |r: Option<Frac>| r.and_then(|r| r.as_rat()).is_some_and(|r| r.sign() > 0);
            u == v && (more(a.div(b)) || more(a.sub(b)))
        }
        (a, b) => a == b,
    }
}

/// What must be written behind a formula, if it has values where it should have none. `wanted` are the conditions of
/// the original; `inner` takes only what is inside of them, seen along this letter. None if the formula has no value
/// somewhere where the original has one.
pub fn missing(e: &Expr, wanted: &[Cond], inner: Option<K>) -> Option<Option<Expr>> {
    let mut r = Reader::default();
    r.read(e)?;
    let have = r.conds;
    let mut both = wanted.to_vec();
    both.extend(have.iter().cloned());
    if both.is_empty() {
        return Some(None);
    }
    if let Some(v) = letter(&both)
        && let (Some(a), Some(b)) = (region(v, wanted, None), region(v, &have, None))
        && let Some(a) = if inner.is_some() { a.interior().with(&b, |a, b| a && b) } else { Some(a) }
        // With sin(2x) ≠ 0 and cos(x) ≠ 0, both repeat after another length.
        && let (Some(same), Some(more)) = (a.same(&b), a.with(&b, |a, b| a && !b))
    {
        if same {
            return Some(None);
        }
        // The formula must have a value wherever there was one before.
        if inner.is_none() && !more.is_empty() {
            return None;
        }
        if a.is_exact() && a.step.is_none() {
            let gone = b.with(&a, |b, a| b && !a)?;
            if gone.is_thin() && gone.step.is_none() {
                return Some(all('∧', gone.at.iter().zip(&gone.on).filter(|g| *g.1).map(|(p, _)| bin('≠', name(v), neat(p))).collect()));
            }
            return a.write(&name(v), None);
        }
    }
    // All conditions that are not said by the formula itself
    let product = |u: &Frac| u.n.mul(&u.d);
    // Only what depends on the variable has edges.
    let wanted: Vec<Cond> = wanted.iter().map(|c| Some(match (c, inner) {
        (Cond::NonNeg(p), Some(v)) if super::zeros::depends(&Frac::sum(p.clone()), v) => Cond::Pos(p.clone()),
        (Cond::Power(u, _), Some(v)) if super::zeros::depends(u, v) => Cond::Pos(product(u)?),
        (c, _) => c.clone(),
    })).collect::<Option<_>>()?;
    if inner.is_none() && !have.iter().all(|c| implied(c, &wanted)) {
        // aᵐ · aⁿ = aᵐ⁺ⁿ is said for a > 0 only. What is with 0 depends on m and n.
        let above: Vec<Cond> = wanted.iter().map(|c| if let Cond::Power(u, _) = c { product(u).map(Cond::Pos) } else { Some(c.clone()) }).collect::<Option<_>>()?;
        let fine = have.iter().all(|c| implied(c, &above) || matches!(c, Cond::Power(u, _) if product(u).is_some_and(|p| above.contains(&Cond::Pos(p)))));
        if !fine {
            return None;
        }
        return Some(all('∧', plainly(above.iter().filter(|c| matches!(c, Cond::Pos(_)) || !have.iter().any(|d| follows(c, d))))?));
    }
    // Both factors are not 0 where their product is not.
    let whole: Vec<(usize, usize)> = have.iter().filter_map(|c| if let Cond::NonZero(p) = c { halves(p, &wanted) } else { None }).collect();
    let said = |i: usize| whole.iter().any(|w| w.0 == i || w.1 == i) && matches!(wanted[i], Cond::NonZero(_));
    let list = wanted.iter().enumerate().filter(|(i, c)| !said(*i) && !have.iter().any(|d| follows(c, d))).map(|p| p.1);
    Some(all('∧', plainly(list)?))
}
/// Conditions as they are written: a > 0 for aⁿ, and nothing twice
fn plainly<'a>(list: impl Iterator<Item = &'a Cond>) -> Option<Vec<Expr>> {
    let list: Vec<Cond> = list.map(|c| if let Cond::Power(u, _) = c { u.n.mul(&u.d).map(Cond::Pos) } else { Some(c.clone()) }).collect::<Option<_>>()?;
    let mut out: Vec<Expr> = vec![];
    for (i, c) in list.iter().enumerate() {
        let again = list.iter().enumerate().any(|(j, d)| (follows(c, d) && !(i < j && follows(d, c))) && i != j);
        // aᵐ > 0 for a > 0
        let others: Vec<Cond> = list.iter().filter(|d| *d != c).cloned().collect();
        let clear = matches!(c, Cond::Pos(p) if surely(p, &others) == Sign::Pos);
        let e = cond(c);
        if !again && !clear && !out.contains(&e) {
            out.push(e);
        }
    }
    Some(out)
}

/// Products of sines and cosines as sums of them: 2 sin(x) cos(x) = sin(2x)
pub fn multiples(u: &Frac) -> Option<Frac> {
    let half = Rat::frac(1, 2);
    let one = |s: &Sum| -> Option<Frac> {
        let mut out = Frac::int(0);
        for (m, c) in &s.0 {
            // Σ cᵢ cos(aᵢ) or cᵢ sin(aᵢ)
            let mut list: Vec<(Rat, bool, Frac)> = vec![(c.clone(), true, Frac::int(0))];
            let mut rest: Mono = vec![];
            for (k, e) in m {
                let x = kernel(*k);
                let (f, a) = match &*x {
                    Kernel::Fn(f @ (Func::Sin | Func::Cos), a) if e.n <= 12 => (*f, &a[0]),
                    _ => {
                        rest.push((*k, *e));
                        continue;
                    }
                };
                for _ in 0..e.n {
                    let mut next: Vec<(Rat, bool, Frac)> = vec![];
                    for (c, cos, b) in &list {
                        let c = c.mul(&half);
                        let (p, m) = (b.add(a)?, b.sub(a)?);
                        let (kind, x, y) = match (cos, f) {
                            (true, Func::Cos) => (true, c.clone(), c),
                            (true, _) => (false, c.clone(), c.neg()),
                            (false, Func::Cos) => (false, c.clone(), c),
                            (false, _) => (true, c.neg(), c),
                        };
                        for (c, a) in [(x, p), (y, m)] {
                            match next.iter_mut().find(|n| n.1 == kind && n.2 == a) {
                                Some(n) => n.0 = n.0.add(&c),
                                None => next.push((c, kind, a)),
                            }
                        }
                    }
                    spend(20 * next.len())?;
                    list = next;
                }
            }
            let rest = Frac::sum(Sum(vec![(rest, Rat::ONE)]));
            for (c, cos, a) in list {
                out = out.add(&rest.mul(&sine(&a, cos)?.scale(&c))?)?;
            }
        }
        Some(out)
    };
    one(&u.n)?.div(&one(&u.d)?)
}
/// ln(1 − cos(x)) − ln(1 + cos(x)) = 2 ln(|tan(x/2)|)
fn half_logs(u: &Frac) -> Option<Frac> {
    let one = Frac::int(1);
    // The angle and the sign of its cosine in ln(1 ± cos(x))
    let find = |k: K| {
        let Kernel::Fn(Func::Ln, a) = &*kernel(k) else { return None };
        let [q] = a[0].sub(&one)?.n.kernels()[..] else { return None };
        let Kernel::Fn(Func::Cos, v) = &*kernel(q) else { return None };
        let c = a[0].sub(&one)?.div(&Frac::power_of(q, Power::ONE)?)?.as_rat()?;
        (c == Rat::ONE || c.neg() == Rat::ONE).then(|| (v[0].clone(), c.sign()))
    };
    let ks = u.kernels();
    let up = ks.iter().find_map(|k| find(*k).filter(|f| f.1 > 0).map(|f| (*k, f.0)))?;
    ks.iter().any(|k| find(*k).is_some_and(|f| f.1 < 0 && f.0 == up.1)).then_some(())?;
    let tan = Reader::default().apply(Func::Tan, &[up.1.scale(&Rat::frac(1, 2))])?;
    let two = Frac::of(Kernel::Fn(Func::Ln, vec![abs(&tan, &[], false)?])).scale(&Rat::int(2));
    u.map(&mut |k, e| match find(k) {
        Some((v, -1)) if v == up.1 => Frac::power_of(up.0, Power::ONE)?.add(&two)?.pow(e.n.try_into().ok()?),
        _ => Frac::power_of(k, e),
    })
}
/// Logarithms of numbers as one: 2 ln(2) + ln(3) = ln(12)
fn one_log(u: &Frac) -> Option<Frac> {
    if !u.d.as_rat().is_some_and(|d| d.is_one()) {
        // ln(10)/ln(2) for (ln(2) + ln(5))/ln(2)
        let part = |s: &Sum| one_log(&Frac::sum(s.clone()));
        let (n, d) = (part(&u.n), part(&u.d));
        if n.is_none() && d.is_none() {
            return None;
        }
        // −ln(1/2) is ln(2).
        let upright = |u: Frac| -> Option<Frac> {
            if let [(m, c)] = &u.n.0[..]
                && let [(k, Power::ONE)] = m[..]
                && let Kernel::Fn(Func::Ln, a) = &*kernel(k)
                && let Some(r) = a[0].as_rat().filter(|r| r.sign() > 0 && *r < Rat::ONE)
            {
                return Frac::of(Kernel::Fn(Func::Ln, vec![Frac::rat(r.inv())])).scale(&c.neg()).div(&Frac::sum(u.d.clone()));
            }
            Some(u)
        };
        return upright(n.unwrap_or(Frac::sum(u.n.clone())))?.div(&upright(d.unwrap_or(Frac::sum(u.d.clone())))?);
    }
    let mut rest = Sum::zero();
    let mut list: Vec<(Rat, Frac)> = vec![];
    for (m, c) in &u.n.0 {
        match &m[..] {
            [(k, Power::ONE)] if let Kernel::Fn(Func::Ln, a) = &*kernel(*k) && a[0].is_fixed() => list.push((c.clone(), a[0].clone())),
            _ => rest = rest.add(&Sum(vec![(m.clone(), c.clone())])),
        }
    }
    if list.is_empty() {
        return None;
    }
    let d = list.iter().fold(Int::ONE, |l, t| l.mul(&t.0.d.div_rem(&l.gcd(&t.0.d)).0));
    let n = list.iter().fold(Int::ZERO, |g, t| g.gcd(&t.0.mul(&Rat::whole(d.clone())).n));
    let c = Rat::new(n, d);
    let mut r = Frac::int(1);
    for (a, b) in &list {
        let k = a.div(&c).small().filter(|k| k.abs() < 60)?;
        r = r.mul(&b.pow(k as i32)?)?;
    }
    // ln(1/2) = −ln(2), but ln(2/3) stays
    let below = r.as_rat().map_or(r.n.is_one(), |r| r.n.is_one() && !r.d.is_one());
    let (c, r) = if below { (c.neg(), Frac::int(1).div(&r)?) } else { (c, r) };
    if r.n.0.iter().any(|t| t.1.bits() > 60) {
        return None;
    }
    let l = if r.as_rat().is_some_and(|r| r.is_one()) { Frac::int(0) } else { Frac::of(Kernel::Fn(Func::Ln, vec![r])) };
    Frac::sum(rest).add(&l.scale(&c))
}

/// Steps for each way to write something
const MOST: usize = 150_000;

/// Different ways to write the same
pub fn forms(u: &Frac, conds: &[Cond]) -> Vec<Expr> {
    let w = Writer(conds);
    let mut us = vec![u.clone()];
    let plain = |k: &K| matches!(&*kernel(*k), Kernel::Var(_) | Kernel::Letter(_) | Kernel::Pi | Kernel::Base(_) | Kernel::Real(_) | Kernel::Zero(..));
    let mut push = |v: Option<Frac>| if let Some(v) = v && !us.contains(&v) { us.push(v) };
    push(attempt(MOST, || Some(no_sizes(u, conds))));
    if !u.kernels().iter().all(plain) {
        let d = attempt(MOST, || deep(u, conds));
        push(attempt(MOST, || multiples(u)));
        if let Some(d) = d {
            push(attempt(MOST, || pythagoras(&d, Func::Cos)));
            push(attempt(MOST, || pythagoras(&d, Func::Sin)));
            push(attempt(MOST, || multiples(&d)));
            push(attempt(MOST, || one_log(&d)));
            push(attempt(MOST, || one_root(&d, conds)));
            push(Some(d));
        }
        push(attempt(MOST, || one_log(u)));
        push(attempt(MOST, || half_logs(u)));
        if has_waves(u) {
            push(attempt(MOST, || inside(u, conds, 0, false)));
            push(attempt(MOST, || inside(u, conds, 0, true)));
            if let Some(h) = attempt(MOST, || halved(u)) {
                for (f, g) in [(Func::Cos, Func::Cos), (Func::Sin, Func::Sin), (Func::Cos, Func::Sin), (Func::Sin, Func::Cos)] {
                    push(attempt(MOST, || pythagoras(&Frac::sum(h.n.clone()), f)?.div(&pythagoras(&Frac::sum(h.d.clone()), g)?)));
                }
            }
        }
    }
    for u in us.clone() {
        if let Some(v) = attempt(MOST, || no_roots_below(&u).filter(|v| no_new_gap(v, &u, conds))) && !us.contains(&v) {
            us.push(v);
        }
    }
    let mut out = vec![];
    for u in &us {
        out.extend(attempt(MOST, || w.factored(u, false)));
        out.extend(w.expanded(u));
        out.extend(attempt(MOST, || w.factored(u, true)));
        out.extend(attempt(MOST, || w.grouped(u)));
    }
    out
}
/// Is there a sine or something like that in it, at any depth?
fn has_waves(u: &Frac) -> bool {
    let sum = |s: &Sum| has_waves(&Frac::sum(s.clone()));
    u.kernels().iter().any(|k| match &*kernel(*k) {
        Kernel::Fn(Func::Sin | Func::Cos | Func::Sinh | Func::Cosh, _) => true,
        Kernel::Fn(_, v) => v.iter().any(has_waves),
        Kernel::Exp(v) => has_waves(v),
        Kernel::Root(_, s) | Kernel::Abs(s) => sum(s),
        _ => false,
    })
}
/// e^(sin²(x) + cos²(x)) = e: what is inside of functions and roots has a simplest form, too. Without `new`, only roots change.
fn inside(u: &Frac, conds: &[Cond], depth: u32, new: bool) -> Option<Frac> {
    let w = Writer(conds);
    let long = |u: &Frac| w.expanded(u).iter().map(cost).min();
    let best = |u: &Frac| -> Option<Frac> {
        if !new || depth > 3 || !has_waves(u) {
            return Some(u.clone());
        }
        let first = inside(u, conds, depth + 1, new)?;
        let d = deep(&first, conds)?;
        let list = [pythagoras(&first, Func::Cos), pythagoras(&first, Func::Sin), multiples(&d), Some(first), Some(u.clone())];
        list.into_iter().flatten().min_by_key(long)
    };
    let one = |k: K, e: Power| {
        let x = kernel(k);
        if e.d != 1 {
            return Frac::power_of(k, e);
        }
        match &*x {
            Kernel::Abs(s) => abs(&best(&Frac::sum(s.clone()))?, conds, false)?,
            Kernel::Root(n, s) => root_of_waves(*n, &best(&Frac::sum(s.clone()))?, conds, true)?,
            Kernel::Fn(f, v) if v.iter().any(has_waves) => Reader { conds: conds.to_vec(), nowhere: false }.apply(*f, &v.iter().map(best).collect::<Option<Vec<_>>>()?)?,
            _ => return Frac::power_of(k, e),
        }.pow(e.n.try_into().ok()?)
    };
    // e^(sin²) · e^(cos²) is kept as a product.
    let sum = |s: &Sum| s.0.iter().try_fold(Frac::int(0), |a, (m, c)| {
        let (mut up, mut t) = (Frac::int(0), Frac::rat(c.clone()));
        for (k, e) in m {
            match &*kernel(*k) {
                Kernel::Exp(v) => up = up.add(&v.scale(&e.rat()))?,
                _ => t = t.mul(&one(*k, *e)?)?,
            }
        }
        a.add(&t.mul(&exp(&best(&up)?, conds)?)?)
    });
    // √a/a is what 1/√a is kept as.
    let (mut d, mut roots) = (u.d.clone(), Frac::int(1));
    for k in u.n.kernels() {
        if let Kernel::Root(n, s) = &*kernel(k)
            && let Some(rest) = d.div_exact(s)
        {
            let r = one(k, Power::ONE)?;
            if r != Frac::of(Kernel::Root(*n, s.clone())) {
                (d, roots) = (rest, roots.mul(&r.pow(*n as i32)?)?);
            }
        }
    }
    sum(&u.n)?.div(&sum(&d)?.mul(&roots)?)
}
/// With half of the angle: (1 − cos(x))/sin(x) = tan(x/2)
fn halved(u: &Frac) -> Option<Frac> {
    let mut angle: Option<Frac> = None;
    let r = u.map(&mut |k, e| {
        let x = kernel(k);
        let Kernel::Fn(f @ (Func::Sin | Func::Cos), v) = &*x else { return Frac::power_of(k, e) };
        if e.d != 1 || v[0].is_fixed() || angle.as_ref().is_some_and(|a| *a != v[0]) {
            return None;
        }
        angle = Some(v[0].clone());
        let y = v[0].scale(&Rat::frac(1, 2));
        let (s, c) = (sine(&y, false)?, sine(&y, true)?);
        if *f == Func::Sin { s.mul(&c)?.scale(&Rat::int(2)) } else { c.pow(2)?.sub(&s.pow(2)?)? }.pow(e.n.try_into().ok()?)
    })?;
    angle.map(|_| r)
}
/// |x + 1| = x + 1 where only numbers above −1 are allowed
pub fn no_sizes(u: &Frac, conds: &[Cond]) -> Frac {
    let mut u = u.clone();
    for k in u.kernels() {
        let Kernel::Abs(s) = &*kernel(k) else { continue };
        let by = if covers(&[Cond::NonNeg(s.clone())], conds).is_some() {
            s.clone()
        } else if covers(&[Cond::NonNeg(s.neg())], conds).is_some() {
            s.neg()
        } else {
            continue;
        };
        let by = Frac::sum(by);
        if let Some(v) = u.map(&mut |j, e| if j == k && e.d == 1 { by.pow(e.n as i32) } else { Frac::power_of(j, e) }) {
            u = v;
        }
    }
    u
}
/// 1/(√x + 2) = (√x − 2)/(x − 4), but not for x = 4.
fn no_new_gap(new: &Frac, old: &Frac, conds: &[Cond]) -> bool {
    let mut have = conds.to_vec();
    have.push(Cond::NonZero(old.d.clone()));
    // Below the roots nothing is negative, either.
    have.extend(old.kernels().iter().filter_map(|k| if let Kernel::Root(n, s) = &*kernel(*k) && n % 2 == 0 { Some(Cond::NonNeg(s.clone())) } else { None }));
    new.d.is_fixed() || covers(&[Cond::NonZero(new.d.clone())], &have).is_some()
}
/// Makes the denominator free of square roots: (x − 1)/(√x − 1) = √x + 1
pub fn no_roots_below(u: &Frac) -> Option<Frac> {
    let mut u = u.clone();
    let mut done = false;
    for _ in 0..4 {
        let root = |k: &K| match &*kernel(*k) {
            Kernel::Root(2, _) => u.d.along(*k).len() == 2,
            Kernel::Base(_) => u.d.0.iter().flat_map(|t| &t.0).all(|p| p.0 != *k || p.1.d == 2),
            _ => false,
        };
        let Some(k) = u.d.kernels().into_iter().find(root) else { break };
        let other = Sum(u.d.0.iter().map(|(m, c)| (m.clone(), if m.iter().any(|p| p.0 == k) { c.neg() } else { c.clone() })).collect());
        u = Frac::new(u.n.mul(&other)?, u.d.mul(&other)?)?;
        done = true;
    }
    done.then_some(u)
}

/// Is a condition without letters true, like 1/3 > 0?
fn decided(c: &Expr) -> Option<bool> {
    match c {
        Expr::Bool(b) => Some(*b),
        Expr::Bin('∧', a, b) => match (decided(a), decided(b)) {
            (Some(false), _) | (_, Some(false)) => Some(false),
            (a, b) => Some(a? && b?),
        },
        Expr::Bin('∨', a, b) => match (decided(a), decided(b)) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (a, b) => Some(a? || b?),
        },
        Expr::Bin(o, a, b) if super::check::letters(c).is_empty() => {
            let test = super::solve::test_of(*o)?;
            let mut r = Reader::default();
            let u = match (r.read(a), r.read(b)) {
                (Some(a), Some(b)) => a.sub(&b)?,
                // √(−1) > 0 is not true, and neither is √(−1) ≤ 0.
                _ => return None,
            };
            if u.is_fixed() { Some(test.of(sign_of(&u)?)) } else { None }
        }
        _ => None,
    }
}
/// What is left of a condition without the parts that are decided: x > 0 for 2 > 1 ∧ x > 0
fn open(c: &Expr) -> Expr {
    match c {
        Expr::Bin(o @ ('∧' | '∨'), a, b) => {
            let known = Some(*o == '∧');
            if decided(a) == known {
                open(b)
            } else if decided(b) == known {
                open(a)
            } else {
                bin(*o, open(a), open(b))
            }
        }
        c => c.clone(),
    }
}
/// Without the pieces that are never taken, and without everything behind one that always is. None if nothing is left.
pub fn settled(e: &Expr) -> Option<Expr> {
    let Expr::Cmd(Op::If, k, v) = e else { return Some(e.clone()) };
    let mut left: Vec<Expr> = vec![];
    for p in v.chunks(2) {
        match p {
            [c, a] => match decided(c) {
                Some(false) => {}
                Some(true) => {
                    left.push(a.clone());
                    break;
                }
                None => left.extend([open(c), a.clone()]),
            },
            _ => left.push(p[0].clone()),
        }
    }
    match &left[..] {
        [] => None,
        [a] => settled(a),
        _ => Some(Expr::Cmd(Op::If, *k, left)),
    }
}
/// {(x + 2, x > −2), x > 2} is {x + 2, x > 2}: what is true for a whole piece is not said again inside of it.
fn said_once(e: &Expr, x: K) -> Expr {
    let set = |c: &Expr| super::solve::truth(c, x, None).ok();
    /// The formula where `here` is true, None if that is not known
    fn go(e: &Expr, here: Option<&Set>, set: &dyn Fn(&Expr) -> Option<Set>) -> Expr {
        let Expr::Cmd(Op::If, k, v) = e else { return e.clone() };
        if let [c, a] = &v[..] {
            let (mut todo, mut left, mut there) = (vec![c.clone()], vec![], here.cloned());
            while let Some(c) = todo.pop() {
                if let Expr::Bin('∧', a, b) = c {
                    todo.extend([*b, *a]);
                    continue;
                }
                let s = set(&c);
                if !here.zip(s.as_ref()).and_then(|(h, s)| h.with(s, |h, s| h && !s)).is_some_and(|s| s.is_empty()) {
                    there = there.zip(s).and_then(|(h, s)| h.with(&s, |h, s| h && s));
                    left.push(c);
                }
            }
            return only(all('∧', left), go(a, there.as_ref(), set));
        }
        let mut rest = here.cloned();
        let mut out = vec![];
        for p in v.chunks(2) {
            let [c, a] = p else {
                out.push(go(&p[0], rest.as_ref(), set));
                break;
            };
            let s = set(c);
            let part = |f: fn(bool, bool) -> bool| rest.as_ref().zip(s.as_ref()).and_then(|(h, s)| h.with(s, f));
            let (there, other) = (part(|h, s| h && s), part(|h, s| h && !s));
            out.extend([c.clone(), go(a, there.as_ref(), set)]);
            rest = other;
        }
        Expr::Cmd(Op::If, *k, out)
    }
    go(e, set(&Expr::Bool(true)).as_ref(), &set)
}
/// The only letter in the conditions of a function with pieces
fn letter_of_pieces(e: &Expr) -> Option<Expr> {
    let mut names = vec![];
    super::check::change(e, &mut |e| {
        if let Expr::Cmd(Op::If, _, v) = e {
            v.chunks(2).filter(|p| p.len() == 2).for_each(|p| names.extend(super::check::letters(&p[0])));
        }
        None
    });
    names.dedup();
    if let [x] = &names[..] { Some(x.clone()) } else { None }
}
/// A function with pieces, each of them named once and with the numbers where it really stands: {(x, x ≥ 0), x > 2; x} is x.
/// Where the sign of u is known, |u| is u or −u, and that formula is looked at `again`. None if no piece is left.
pub fn flat(e: &Expr, again: &dyn Fn(&Expr) -> Option<Expr>) -> Option<Expr> {
    let Expr::Cmd(Op::If, kind, _) = e else { return Some(e.clone()) };
    let Some((name, x)) = letter_of_pieces(e).and_then(|x| Some((x.clone(), super::solve::unknown(&x)?))) else { return Some(e.clone()) };
    let everything = Set { at: vec![], on: vec![], open: vec![true], step: None };
    let go = || -> Option<Option<Expr>> {
        let mut old = vec![];
        super::derive::places(e, everything.clone(), x, &mut old)?;
        let set = |c: Expr| super::solve::truth(&c, x, None).ok();
        let within = |s: &Set, c: Expr| set(c).and_then(|c| s.with(&c, |s, c| s && !c)).is_some_and(|s| s.is_empty());
        // Without |u| where the sign of u is known
        let look = |(s, e): &(Set, &Expr)| {
            let mut any = false;
            let e = super::check::change(e, &mut |e| match e {
                Expr::Fn(Func::Abs, v) if !s.is_empty() && !matches!(v[0], Expr::Cmd(..)) => {
                    let is = |op| within(s, bin(op, v[0].clone(), Expr::Num(0.0)));
                    let u = if is('≥') { v[0].clone() } else if is('≤') { Expr::Neg(bx(v[0].clone())) } else { return None };
                    any = true;
                    Some(u)
                }
                _ => None,
            });
            if any { again(&e) } else { None }
        };
        let new: Vec<Option<Expr>> = old.iter().map(look).collect();
        let mut parts = vec![];
        for ((s, e), n) in old.iter().zip(&new) {
            super::derive::places(n.as_ref().unwrap_or(e), s.clone(), x, &mut parts)?;
        }
        parts.retain(|p| !p.0.is_empty());
        let mut list: Vec<(Set, &Expr)> = vec![];
        for (s, e) in parts {
            match list.iter_mut().find(|p| p.1 == e) {
                Some(p) => p.0 = p.0.with(&s, |a, b| a || b)?,
                None => list.push((s, e)),
            }
        }
        let Expr::Cmd(_, _, v) = e else { return None };
        let nested = v.iter().any(|a| matches!(a, Expr::Cmd(Op::If, ..))) || v.chunks(2).any(|p| p.len() == 2 && letter_of_pieces(&p[0]).is_some());
        if !nested && list.len() == v.len().div_ceil(2) && new.iter().all(Option::is_none) {
            return Some(Some(e.clone()));
        }
        if list.iter().any(|p| p.0.step.is_some() || !p.0.is_exact()) {
            return None;
        }
        let all = list.iter().try_fold(Set { open: vec![false], ..everything.clone() }, |s, p| s.with(&p.0, |a, b| a || b))?.is_all();
        let (n, mut out) = (list.len(), vec![]);
        for (i, (s, e)) in list.into_iter().enumerate() {
            if !(all && i + 1 == n) {
                out.push(s.write(&name, None)??);
            }
            out.push(e.clone());
        }
        Some(match &out[..] {
            [] => None,
            [e] => Some(e.clone()),
            _ => Some(Expr::Cmd(Op::If, *kind, out)),
        })
    };
    go().unwrap_or_else(|| Some(said_once(e, x)))
}
/// Applies something to every piece of a function with several.
pub fn pieces(e: &Expr, f: &mut dyn FnMut(&Expr) -> Option<Expr>) -> Option<Expr> {
    let Expr::Cmd(Op::If, k, v) = e else { return f(e) };
    let n = v.len();
    let v = v.iter().enumerate().map(|(i, a)| if i % 2 == 1 || i + 1 == n { pieces(a, f) } else { Some(a.clone()) }).collect::<Option<_>>()?;
    Some(Expr::Cmd(Op::If, *k, v))
}

pub fn rewrite(e: &Expr, way: Way) -> Option<Expr> {
    pieces(e, &mut |e| one(e, way))
}
/// The numbers in a formula are simplified, one by one.
fn numbers_in(e: &Expr, whole: bool) -> Expr {
    if !whole
        && matches!(e, Expr::Fn(..) | Expr::Bin('+' | '-' | '*' | '/' | '^', ..) | Expr::Neg(_))
        && super::check::letters(e).is_empty()
        && let Some(r) = one(e, Way::Simple).filter(|r| cost(r) < cost(e))
    {
        return r;
    }
    let of = |e: &Expr| numbers_in(e, false);
    let zero = |e: &Expr| *e == Expr::Num(0.0);
    let minus_1 = |e: &Expr| *e == Expr::Num(-1.0) || *e == Expr::Neg(bx(Expr::Num(1.0)));
    match e {
        Expr::Fn(f, v) => Expr::Fn(*f, v.iter().map(of).collect()),
        Expr::Neg(a) => Expr::Neg(bx(of(a))),
        Expr::Bin(o, a, b) => {
            let (p, q) = (of(a), of(b));
            let new = (p != **a, q != **b);
            match (o, p, q) {
                // Without + 0, · 1, + −2 and /(−1). But 0 · ln(x) has no value for x < 0.
                ('+', p, q) if new.0 && zero(&p) => q,
                ('+' | '-', p, q) if new.1 && zero(&q) => p,
                ('-', p, q) if new.0 && zero(&p) => Expr::Neg(bx(q)),
                ('+', p, Expr::Neg(q)) if new.1 => Expr::Bin('-', bx(p), q),
                ('-', p, Expr::Neg(q)) if new.1 => Expr::Bin('+', bx(p), q),
                ('*', Expr::Num(1.0), q) if new.0 => q,
                ('*' | '/', p, Expr::Num(1.0)) if new.1 => p,
                ('*' | '/', p, q) if new.1 && minus_1(&q) => Expr::Neg(bx(p)),
                ('*', p, q) if new.0 && minus_1(&p) => Expr::Neg(bx(q)),
                (o, p, q) => Expr::Bin(*o, bx(p), bx(q)),
            }
        }
        e => e.clone(),
    }
}
fn one(e: &Expr, way: Way) -> Option<Expr> {
    let mut r = Reader::default();
    let u = r.read(e)?;
    let w = Writer(&r.conds);
    let w2 = match way {
        Way::Factor if let Some(n) = u.as_rat() => prime_factors(&n)?,
        // (a + b)/c = a/c + b/c, but (1 + √5)/2
        Way::Expand if let [_] = u.d.0[..] && u.n.0.len() > 1 && !u.d.is_fixed() => w.expanded(&u).into_iter().next()?,
        Way::Expand => shortest(w.expanded(&u))?,
        Way::Factor if u.is_fixed() => w.frac(&u),
        Way::Factor => w.factored(&u, true)?,
        Way::Simple => {
            let mut v = forms(&u, &r.conds);
            if has_decimals(e) {
                v.iter_mut().for_each(|e| *e = decimals(e));
            }
            // Nothing is simpler than what is as short.
            v.sort_by_key(cost);
            v.into_iter().find(|e| !too_large(e)).unwrap_or_else(|| e.clone())
        }
    };
    if way != Way::Simple && too_large(&w2) {
        return None;
    }
    if way == Way::Simple && cost(&w2) > cost(e) {
        // cos(π/3) + (√2 − 3.1)⁵ is shorter than any sum of powers, but cos(π/3) is 1/2.
        return Some(numbers_in(e, true));
    }
    // Rather nothing new than something with other gaps
    Some(match missing(&w2, &r.conds, None) {
        Some(c) => only(c, w2),
        None => e.clone(),
    })
}
/// 360 = 2³ · 3² · 5
fn prime_factors(r: &Rat) -> Option<Expr> {
    if r.is_zero() || r.is_one() {
        return Some(rat(r));
    }
    let list = |n: &Int| -> Option<Vec<Expr>> {
        let mut v = vec![];
        for (p, k) in primes(n)? {
            // A large rest without small factors can be a product.
            if p.bits() > 31 && !is_prime(&p)? {
                return None;
            }
            v.push(if k == 1 { int(&p) } else { bin('^', int(&p), Expr::Num(k as f64)) });
        }
        Some(v)
    };
    let (n, d) = (list(&r.n)?, list(&r.d)?);
    let top = all('*', n).unwrap_or(Expr::Num(1.0));
    let e = match all('*', d) {
        None => top,
        Some(d) => bin('/', top, d),
    };
    Some(if r.sign() < 0 { Expr::Neg(bx(e)) } else { e })
}
/// Is a number without factors below 60 000 a prime number? This is certain up to 3 · 10²⁴.
fn is_prime(n: &Int) -> Option<bool> {
    if n.bits() > 81 {
        return None;
    }
    let one = Int::ONE;
    let m = n.sub(&one);
    let mut s = 0;
    let mut d = m.clone();
    while d.is_even() {
        d = d.div_rem(&Int::of(2)).0;
        s += 1;
    }
    'next: for a in [2i64, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41] {
        spend(5000)?;
        let mut x = one.clone();
        for i in (0..d.bits()).rev() {
            x = x.mul(&x).modulo(n);
            if d.div_rem(&Int::ONE.shl(i)).0.mod_small(2) == 1 {
                x = x.mul(&Int::of(a)).modulo(n);
            }
        }
        if x == one || x == m {
            continue;
        }
        for _ in 1..s {
            x = x.mul(&x).modulo(n);
            if x == m {
                continue 'next;
            }
        }
        return Some(false);
    }
    Some(true)
}
/// Is it a polynomial in this letter with numbers in front of its powers?
pub fn polynomial(u: &Frac, v: K) -> Option<poly::Poly> {
    if !u.d.as_rat()?.is_one() {
        return None;
    }
    if let Some(r) = u.n.as_rat() {
        return Some(vec![r.n]);
    }
    match u.n.in_one()? {
        (k, p, _, 1) if k == v => Some(p),
        _ => None,
    }
}
