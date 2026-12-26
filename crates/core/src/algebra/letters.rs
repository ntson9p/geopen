//! Exercises with other letters in them: inequalities like a x > 6, whose answer depends on the sign of a, and formulas
//! from physics that are solved for one of their letters.

use super::check::{Chance, Nobody, change, letters};
use super::form::*;
use super::int::Rat;
use super::read::*;
use super::simplify::{all, bin, name, only};
use super::solve::{Solved, Way, Why, said, short_form, test_of};
use super::spend;
use super::zeros::{Test, depends, has};
use crate::expr::{Expr, Func};
use crate::ops::{Kind, Op};
use crate::value::Value;

/// What holds for the unknown if these conditions hold for the other letters
#[derive(Clone)]
struct Case {
    conds: Vec<Cond>,
    e: Expr,
}

/// −k < … instead of k > …
fn turned(op: char) -> char {
    match op {
        '<' => '>',
        '>' => '<',
        '≤' => '≥',
        '≥' => '≤',
        o => o,
    }
}

/// An inequality with one unknown and other letters
pub fn inequality(e: &Expr, x: &Expr, v: K) -> Result<Solved, Why> {
    let Expr::Bin(op @ ('<' | '>' | '≤' | '≥'), l, r) = e else { return Err(Why::Hard) };
    let mut leads = vec![];
    let mut go = || -> Option<Expr> {
        let mut rd = Reader::default();
        let (a, b) = (rd.read(l)?, rd.read(r)?);
        let u = a.sub(&b)?;
        let on = |c: &Cond| match c {
            Cond::NonZero(s) | Cond::NonNeg(s) | Cond::Pos(s) => depends(&Frac::sum(s.clone()), v),
            Cond::Power(a, b) => depends(a, v) || depends(b, v),
        };
        // What must hold for the unknown is seen again when the root or the logarithm is taken away.
        let ks = u.n.kernels();
        let inside = |c: &Cond| ks.iter().any(|k| match (&*kernel(*k), c) {
            (Kernel::Root(_, s), Cond::NonNeg(p)) => s.primitive() == p.primitive(),
            (Kernel::Fn(Func::Ln, u), Cond::Pos(p)) => u[0].n.mul(&u[0].d).is_some_and(|s| s.primitive() == p.primitive()),
            _ => false,
        });
        if depends(&Frac::sum(u.d.clone()), v) || rd.conds.iter().any(|c| on(c) && !inside(c)) {
            return None;
        }
        let shared: Vec<Cond> = rd.conds.into_iter().filter(|c| !on(c)).collect();
        let cases = match surely(&u.d, &shared) {
            Sign::Pos => compare(&u.n, *op, v, &shared, &mut leads, 0)?,
            Sign::Neg => compare(&u.n, turned(*op), v, &shared, &mut leads, 0)?,
            // x/a < 1 is x·a < a·a.
            _ => compare(&u.n.mul(&u.d)?, *op, v, &shared, &mut leads, 0)?,
        };
        let mut parts: Vec<(Vec<Expr>, Expr)> = vec![];
        for c in cases.into_iter().filter(|c| c.e != Expr::Bool(false)) {
            let conds = said(c.conds, &[]);
            if !conds.contains(&Expr::Bool(false)) {
                parts.push((conds, c.e));
            }
        }
        let own = |c: &[Expr]| all('∧', c.to_vec());
        match &parts[..] {
            [] => Some(only(own(&said(shared, &[])), Expr::Bool(false))),
            [(c, e)] => Some(only(own(c), e.clone())),
            _ => {
                let mut v = vec![];
                for (c, e) in parts {
                    v.extend([all('∧', c)?, e]);
                }
                Some(Expr::Cmd(Op::If, Kind::Num, v))
            }
        }
    };
    let s = go().ok_or(Why::Hard)?;
    if is_right(e, &s, x, &leads) { Ok(Solved { e: s, k: None }) } else { Err(Why::Mistake) }
}

/// s < 0, where s is a sum. `leads` are formulas that must not be 0 for the answer to say anything.
fn compare(s: &Sum, op: char, v: K, known: &[Cond], leads: &mut Vec<Sum>, depth: u32) -> Option<Vec<Case>> {
    spend(200)?;
    if depth > 6 {
        return None;
    }
    let ks: Vec<K> = s.kernels().into_iter().filter(|k| has(*k, v)).collect();
    let [k] = ks[..] else { return None };
    let c: Vec<(Power, Frac)> = s.along(k).into_iter().map(|(e, c)| (e, Frac::sum(c))).collect();
    if c.iter().any(|c| c.0.d != 1) {
        return None;
    }
    let lead = c.last()?.1.clone();
    // The sign of what stands in front of the highest power
    let mut out = vec![];
    let sides: Vec<i32> = match surely(&lead.n, known) {
        Sign::Pos => vec![1],
        Sign::Neg => vec![-1],
        _ => {
            leads.push(lead.n.clone());
            vec![1, -1]
        }
    };
    for side in sides {
        let mut rd = Reader { conds: known.to_vec(), nowhere: false };
        let (lead, op) = if side > 0 { (lead.clone(), op) } else { (lead.neg(), turned(op)) };
        if rd.positive(&lead).is_none() {
            if rd.nowhere {
                continue;
            }
            return None;
        }
        let coef = |n: i64| -> Option<Frac> {
            let a = c.iter().find(|c| c.0 == Power::int(n)).map_or(Frac::int(0), |c| c.1.clone());
            Some(if side > 0 { a } else { a.neg() })
        };
        let powers: Vec<i64> = c.iter().map(|c| c.0.n).filter(|n| *n != 0).collect();
        match powers[..] {
            [n] => {
                let by = coef(0)?.neg().div(&lead)?;
                out.extend(isolated(k, n, op, &by, v, &rd.conds, leads, depth)?);
            }
            [1, 2] if k == v => {
                let (b, a0) = (coef(1)?, coef(0)?);
                let d = b.pow(2)?.sub(&lead.mul(&a0)?.scale(&Rat::int(4)))?;
                let two = lead.scale(&Rat::int(2));
                let mut inside = Reader { conds: rd.conds.clone(), nowhere: false };
                let strict = op == '<';
                let ok = if strict { inside.positive(&d) } else { inside.not_negative(&d) };
                let some = match ok {
                    Some(()) => true,
                    None if inside.nowhere => false,
                    None => return None,
                };
                let less = matches!(op, '<' | '≤');
                if some {
                    let r = root(2, &d, &inside.conds)?;
                    let (p, q) = (b.neg().sub(&r)?.div(&two)?, b.neg().add(&r)?.div(&two)?);
                    let (p, q) = (short_form(&p, &inside.conds), short_form(&q, &inside.conds));
                    out.push(Case { e: ends(name(v), p, q, op), conds: inside.conds });
                }
                // Below 0, there are no zeros, and the parabola is above the axis everywhere.
                if !less {
                    let mut none = Reader { conds: rd.conds.clone(), nowhere: false };
                    if none.positive(&d.neg()).is_some() {
                        out.push(Case { conds: none.conds, e: Expr::Bool(true) });
                    } else if !none.nowhere {
                        return None;
                    }
                }
            }
            _ => return None,
        }
    }
    Some(out)
}
/// p < x < q or x < p ∨ x > q
fn ends(x: Expr, p: Expr, q: Expr, op: char) -> Expr {
    match op {
        '<' | '≤' => bin('∧', bin(op, p, x.clone()), bin(op, x, q)),
        _ => bin('∨', bin(turned(op), x.clone(), p), bin(op, x, q)),
    }
}

/// kⁿ < c, where k contains the unknown
#[allow(clippy::too_many_arguments)]
fn isolated(k: K, n: i64, op: char, c: &Frac, v: K, known: &[Cond], leads: &mut Vec<Sum>, depth: u32) -> Option<Vec<Case>> {
    let less = matches!(op, '<' | '≤');
    let with = |f: &dyn Fn(&mut Reader) -> Option<()>| -> Option<Option<Vec<Cond>>> {
        let mut rd = Reader { conds: known.to_vec(), nowhere: false };
        match f(&mut rd) {
            Some(()) => Some(Some(rd.conds)),
            None if rd.nowhere => Some(None),
            None => None,
        }
    };
    let mut out = vec![];
    if n % 2 == 0 {
        // x² < c is |x| < √c.
        if k != v {
            return None;
        }
        if let Some(conds) = with(&|r| if op == '<' { r.positive(c) } else { r.not_negative(c) })? {
            let r = root(n as u32, c, &conds)?;
            let e = |r: &Frac| short_form(r, &conds);
            out.push(Case { e: ends(name(v), e(&r.neg()), e(&r), op), conds });
        }
        if !less && let Some(conds) = with(&|r| r.positive(&c.neg()))? {
            out.push(Case { conds, e: Expr::Bool(true) });
        }
        return Some(out);
    }
    let c = root(n as u32, c, known)?;
    if k == v {
        return Some(vec![Case { e: bin(op, name(v), short_form(&c, known)), conds: known.to_vec() }]);
    }
    // s < c for a sum s inside of the kernel
    let mut inner = |s: &Frac, op: char, c: &Frac, conds: &[Cond]| -> Option<Vec<Case>> {
        let d = s.sub(c)?;
        let sum = match surely(&d.d, conds) {
            Sign::Pos => d.n.clone(),
            Sign::Neg => d.n.neg(),
            _ => d.n.mul(&d.d)?,
        };
        compare(&sum, op, v, conds, leads, depth + 1)
    };
    // Both must hold, or one of them. The cases are the same because the same stands in front of the unknown.
    let joined = |a: Vec<Case>, b: Vec<Case>, o: char| -> Option<Vec<Case>> {
        if a.len() != b.len() || a.iter().zip(&b).any(|(a, b)| a.conds != b.conds) {
            return None;
        }
        Some(a.into_iter().zip(b).map(|(a, b)| {
            let first = |e: &Expr| matches!(e, Expr::Bin('>' | '≥', ..)) == (o == '∧');
            let (p, q) = if first(&a.e) { (a.e, b.e) } else { (b.e, a.e) };
            // −3 < x and x < 3
            let p = match p {
                Expr::Bin(s @ ('>' | '≥'), x, y) if o == '∧' => bin(turned(s), *y, *x),
                p => p,
            };
            Case { conds: a.conds, e: bin(o, p, q) }
        }).collect())
    };
    let zero = Frac::int(0);
    match &*kernel(k) {
        Kernel::Abs(s) => {
            let s = Frac::sum(s.clone());
            if less {
                if let Some(conds) = with(&|r| if op == '<' { r.positive(&c) } else { r.not_negative(&c) })? {
                    out.extend(joined(inner(&s, turned(op), &c.neg(), &conds)?, inner(&s, op, &c, &conds)?, '∧')?);
                }
            } else {
                out.extend(joined(inner(&s, turned(op), &c.neg(), known)?, inner(&s, op, &c, known)?, '∨')?);
            }
        }
        Kernel::Exp(u) if bases_of(&Sum::kernel(k)).is_empty() => {
            if let Some(conds) = with(&|r| r.positive(&c))? {
                out.extend(inner(u, op, &ln(&c)?, &conds)?);
            }
            if !less && let Some(conds) = with(&|r| r.not_negative(&c.neg()))? {
                out.push(Case { conds, e: Expr::Bool(true) });
            }
        }
        Kernel::Fn(Func::Ln, u) => {
            let e = inner(&u[0], op, &exp(&c, known)?, known)?;
            out.extend(if less { joined(inner(&u[0], '>', &zero, known)?, e, '∧')? } else { e });
        }
        Kernel::Root(m, s) => {
            let (s, up) = (Frac::sum(s.clone()), c.pow(*m as i32)?);
            if m % 2 == 1 {
                out.extend(inner(&s, op, &up, known)?);
            } else if less {
                if let Some(conds) = with(&|r| if op == '<' { r.positive(&c) } else { r.not_negative(&c) })? {
                    out.extend(joined(inner(&s, '≥', &zero, &conds)?, inner(&s, op, &up, &conds)?, '∧')?);
                }
            } else {
                if let Some(conds) = with(&|r| r.not_negative(&c))? {
                    out.extend(inner(&s, op, &up, &conds)?);
                }
                if let Some(conds) = with(&|r| r.positive(&c.neg()))? {
                    out.extend(inner(&s, '≥', &zero, &conds)?);
                }
            }
        }
        _ => return None,
    }
    Some(out)
}

/// Puts numbers in the place of all letters: is the answer true where the inequality is, and nowhere else?
fn is_right(e: &Expr, s: &Expr, x: &Expr, leads: &[Sum]) -> bool {
    let mut names = letters(e);
    if !names.contains(x) {
        names.push(x.clone());
    }
    let mut c = Chance(0x1357_9bdf_0246_8ace);
    let Expr::Bin(_, l, r) = e else { return false };
    let leads: Vec<Expr> = leads.iter().map(|p| super::write::Writer(&[]).sum(p)).collect();
    let mut seen = 0;
    for i in 0..400 {
        let v: Vec<(Expr, f64)> = names.iter().map(|n| (n.clone(), if i % 4 == 0 { c.next(7) as f64 - 3.0 } else { (c.next(1280) as f64 - 640.0) / 128.0 + 0.001 })).collect();
        let put = |e: &Expr| change(e, &mut |e| v.iter().find(|p| p.0 == *e).map(|p| Expr::Num(p.1)));
        let number = |e: &Expr| put(e).eval(&Nobody).number();
        let is = match (number(l), number(r)) {
            // Too close to say it
            (Some(a), Some(b)) if (a - b).abs() <= 1e-9 * (1.0 + a.abs() + b.abs()) => continue,
            (Some(_), Some(_)) => put(e).eval(&Nobody) == Value::Bool(true),
            _ => false,
        };
        match put(s).eval(&Nobody) {
            Value::Bool(b) if b == is => seen += 1,
            Value::Bool(_) => return false,
            // Nothing is said for these letters. This means that there is no solution, or that something is 0.
            _ if is && !leads.iter().any(|l| number(l).is_none_or(|l| l.abs() < 1e-9)) => return false,
            _ => {}
        }
    }
    seen > 5
}

/// How often does the unknown stand in it?
fn count(e: &Expr, x: &Expr) -> usize {
    let mut n = 0;
    change(e, &mut |e| {
        n += usize::from(e == x);
        None
    });
    n
}
/// A formula in which the unknown stands only once: what is around it goes to the other side, one step after the other.
pub fn rearranged(l: &Expr, r: &Expr, x: &Expr) -> Option<Vec<Way>> {
    let (e, other) = match (count(l, x), count(r, x)) {
        (1, 0) => (l, r),
        (0, 1) => (r, l),
        _ => return None,
    };
    let mut out = vec![];
    peel(e, Reader::default().read(other)?, x, vec![], &mut out)?;
    Some(out)
}
fn peel(e: &Expr, c: Frac, x: &Expr, conds: Vec<Cond>, out: &mut Vec<Way>) -> Option<()> {
    spend(100)?;
    if e == x {
        out.push(Way { at: c, conds, e: None });
        return Some(());
    }
    let mut rd = Reader { conds, nowhere: false };
    let read = |e: &Expr| Reader::default().read(e);
    // If a step is surely not possible, there is no solution on this way.
    let mut step = || -> Option<Vec<(Expr, Frac)>> {
        Some(match e {
            Expr::Neg(a) => vec![((**a).clone(), c.neg())],
            Expr::Bin(o, a, b) => {
                let left = count(a, x) > 0;
                let (inner, other) = if left { (a, b) } else { (b, a) };
                let w = read(other)?;
                let by = match o {
                    '+' => c.sub(&w)?,
                    '-' => if left { c.add(&w)? } else { w.sub(&c)? },
                    '*' => {
                        // 0 · x = 0 is true for every x.
                        if super::deep::vanishes(&w) {
                            return None;
                        }
                        rd.nonzero(&w)?;
                        c.div(&w)?
                    }
                    '/' if left => c.mul(&w)?,
                    '/' => {
                        // b/x = 0 is right for every x if b = 0.
                        if super::deep::vanishes(&c) {
                            rd.nonzero(&w)?;
                        }
                        rd.nonzero(&c)?;
                        w.div(&c)?
                    }
                    '^' if left => {
                        let n = w.as_rat()?;
                        let n = if n.sign() < 0 {
                            rd.nonzero(&c)?;
                            return Some(vec![(Expr::Bin('^', a.clone(), Box::new(super::write::rat(&n.neg()))), Frac::int(1).div(&c)?)]);
                        } else {
                            n
                        };
                        if n.is_zero() {
                            return None;
                        }
                        if !n.is_whole() {
                            rd.not_negative(&c)?;
                            return Some(vec![((**a).clone(), power(&c, Power::of(&n.inv())?, &rd.conds)?)]);
                        }
                        let n = n.small().filter(|n| *n <= 100)?;
                        if n % 2 == 1 {
                            root(n as u32, &c, &rd.conds)?
                        } else {
                            // x² = −a² has a solution only for a = 0.
                            let only_zero = surely(&c.n.mul(&c.d)?, &rd.conds) == Sign::NonPos;
                            rd.not_negative(&c)?;
                            if only_zero || c.is_zero() {
                                return Some(vec![((**a).clone(), Frac::int(0))]);
                            }
                            let r = root(n as u32, &c, &rd.conds)?;
                            return Some(vec![((**a).clone(), r.neg()), ((**a).clone(), r)]);
                        }
                    }
                    _ => return None,
                };
                vec![((**inner).clone(), by)]
            }
            Expr::Fn(f, v) => {
                let a = v.last()?.clone();
                if v[..v.len() - 1].iter().any(|b| count(b, x) > 0) {
                    return None;
                }
                let by = match f {
                    Func::Sqrt => {
                        rd.not_negative(&c)?;
                        c.pow(2)?
                    }
                    Func::Cbrt => c.pow(3)?,
                    Func::Root => {
                        let n = read(&v[0])?.as_rat()?.small().filter(|n| (1..=100).contains(n))?;
                        if n % 2 == 0 {
                            rd.not_negative(&c)?;
                        }
                        c.pow(n as i32)?
                    }
                    Func::Abs => {
                        rd.not_negative(&c)?;
                        return Some(if c.is_zero() { vec![(a, c.clone())] } else { vec![(a.clone(), c.neg()), (a, c.clone())] });
                    }
                    Func::Ln => exp(&c, &rd.conds)?,
                    Func::Log => exp(&c.mul(&ln(&Frac::int(10))?)?, &rd.conds)?,
                    Func::LogB => {
                        let b = read(&v[0])?;
                        rd.positive(&b)?;
                        let b = ln(&b)?;
                        rd.nonzero(&b)?;
                        exp(&c.mul(&b)?, &rd.conds)?
                    }
                    Func::Exp => {
                        rd.positive(&c)?;
                        ln(&c)?
                    }
                    Func::Asin | Func::Atan => {
                        let half = pi().scale(&Rat::frac(1, 2));
                        for u in [half.sub(&c)?, half.add(&c)?] {
                            if *f == Func::Asin { rd.not_negative(&u)? } else { rd.positive(&u)? }
                        }
                        let s = sine(&c, false)?;
                        if *f == Func::Asin { s } else { s.div(&sine(&c, true)?)? }
                    }
                    Func::Acos => {
                        rd.not_negative(&c)?;
                        rd.not_negative(&pi().sub(&c)?)?;
                        sine(&c, true)?
                    }
                    Func::Sinh => ln(&c.add(&root(2, &c.pow(2)?.add(&Frac::int(1))?, &rd.conds)?)?)?,
                    Func::Cosh => {
                        rd.not_negative(&c.sub(&Frac::int(1))?)?;
                        let r = root(2, &c.pow(2)?.sub(&Frac::int(1))?, &rd.conds)?;
                        return Some(vec![(a.clone(), ln(&c.sub(&r)?)?), (a, ln(&c.add(&r)?)?)]);
                    }
                    Func::Tanh => {
                        let (more, less) = (Frac::int(1).add(&c)?, Frac::int(1).sub(&c)?);
                        rd.positive(&more)?;
                        rd.positive(&less)?;
                        ln(&more.div(&less)?)?.scale(&Rat::frac(1, 2))
                    }
                    _ => return None,
                };
                vec![(a, by)]
            }
            _ => return None,
        })
    };
    match step() {
        Some(next) => next.into_iter().try_for_each(|(e, c)| peel(&e, c, x, rd.conds.clone(), out)),
        None if rd.nowhere => {
            out.extend(super::solve::no_way(&rd.conds));
            Some(())
        }
        None => None,
    }
}
/// Is it a comparison that is not an equation?
pub fn is_inequality(e: &Expr) -> bool {
    matches!(e, Expr::Bin(o, ..) if test_of(*o).is_some_and(|t| t != Test::Equal && t != Test::Not))
}
