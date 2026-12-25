//! The commands `Simplify`, `Expand`, `Factor`, `Derivative`, `Integral` and `Solve` as the language has them: values
//! are put in the place of objects, the answer is found, and the engine for graphs looks at it before anybody else does.

use std::cell::RefCell;

use super::alone;
use super::check::{Verdict, change, compare, equal, letters, primitive, with};
use super::simplify::{Way, all, bin, rewrite};
use super::solve::{Why, solve};
use super::system::system;
use crate::expr::{Expr, Func, Scope};
use crate::formula;
use crate::ops::{Kind, Op};
use crate::value::Value;

/// Why there is no formula
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fail {
    /// There is no value at all, like that of 1/0.
    Undefined,
    /// No way to find it is known.
    Hard,
    /// There can be solutions without end, and no rule for them is known.
    Range,
    /// Which letter is the unknown?
    Unknown,
    /// Algebra and the engine do not agree. This must not happen.
    Mistake,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// A formula without objects, or for `Solve` conditions like x = 1 ∨ x = 2
    pub e: Expr,
    /// The letter in it that stands for all whole numbers
    pub k: Option<Expr>,
    /// Is it exact? Lengths that were measured are not.
    pub sure: bool,
}

/// Longest formula that is put together from other objects
pub const LONGEST: usize = 3000;
/// The highest derivative
const MOST: f64 = 50.0;

type Known = ((Op, Vec<Expr>), Result<Answer, Fail>);
thread_local! {
    /// The last answers. The same question comes again whenever something else in the figure changes.
    static MEMORY: RefCell<Vec<Known>> = const { RefCell::new(vec![]) };
}

/// The answer to a command with these arguments
pub fn answer(op: Op, args: &[Expr], s: &dyn Scope) -> Result<Answer, Fail> {
    let mut left = LONGEST;
    let v = args.iter().map(|a| closed(a, s, &mut left)).collect::<Result<Vec<_>, _>>()?;
    recall(op, v)
}
fn recall(op: Op, v: Vec<Expr>) -> Result<Answer, Fail> {
    let key = (op, v);
    let known = MEMORY.with_borrow_mut(|m| {
        let i = m.iter().position(|k| k.0 == key)?;
        let k = m.remove(i);
        let r = k.1.clone();
        m.push(k);
        Some(r)
    });
    if let Some(r) = known {
        return r;
    }
    let r = run(op, &key.1).map(|a| Answer { sure: a.sure && !key.1.iter().any(is_measured), ..a });
    MEMORY.with_borrow_mut(|m| {
        if m.len() >= 100 {
            drop(m.remove(0));
        }
        m.push((key, r.clone()));
    });
    r
}

/// Is there a number in it that was measured, and is no short decimal?
fn is_measured(e: &Expr) -> bool {
    let mut found = false;
    change(e, &mut |e| {
        if let Expr::Near(v) = e {
            found |= !matches!(formula::Op::meant(*v, 0.0), formula::Op::Con(_, q) if q.known());
        }
        None
    });
    found
}

/// The number of parts of an expression
fn size(e: &Expr) -> usize {
    let mut n = 0;
    change(e, &mut |_| {
        n += 1;
        None
    });
    n
}
/// The formula `f` of an object with `a` in the place of its variable
fn put(f: &Expr, a: &Expr, left: &mut usize) -> Result<Expr, Fail> {
    let mut n = 0;
    change(f, &mut |e| {
        n += usize::from(*e == Expr::Var(0));
        None
    });
    *left = left.checked_sub(size(f) + n * size(a)).ok_or(Fail::Hard)?;
    Ok(with(f, &Expr::Var(0), a))
}

/// The expression without objects in it: numbers, x and letters only
pub fn closed(e: &Expr, s: &dyn Scope, left: &mut usize) -> Result<Expr, Fail> {
    *left = left.checked_sub(1).ok_or(Fail::Hard)?;
    let mut one = |a: &Expr| closed(a, s, left).map(Box::new);
    Ok(match e {
        Expr::Ref(i) => s.exact(*i, left)?,
        Expr::Call(i, d, a) => {
            let a = one(a)?;
            let mut f = s.exact(*i, left)?;
            if *d > 0 {
                f = recall(Op::Derivative, vec![f, Expr::Num(f64::from(*d))])?.e;
            }
            put(&f, &a, left)?
        }
        Expr::Deg(a) => Expr::Deg(one(a)?),
        Expr::Neg(a) => Expr::Neg(one(a)?),
        Expr::Not(a) => Expr::Not(one(a)?),
        Expr::Bin(o, a, b) => {
            let a = one(a)?;
            Expr::Bin(*o, a, one(b)?)
        }
        Expr::Fn(Func::X | Func::Y | Func::Z, _) => measured(e, s)?,
        Expr::Fn(f, v) => Expr::Fn(*f, v.iter().map(|a| closed(a, s, left)).collect::<Result<_, _>>()?),
        Expr::Cmd(op, _, v) if op.is_algebra() => {
            let a = answer(*op, v, s)?;
            *left = left.checked_sub(size(&a.e)).ok_or(Fail::Hard)?;
            a.e
        }
        Expr::Cmd(Op::If, k, v) => Expr::Cmd(Op::If, *k, v.iter().map(|a| closed(a, s, left)).collect::<Result<_, _>>()?),
        Expr::Cmd(..) => measured(e, s)?,
        Expr::Tuple(_) | Expr::Lambda(_) => return Err(Fail::Hard),
        e => e.clone(),
    })
}
/// The value of something that is known only as a number of the machine
fn measured(e: &Expr, s: &dyn Scope) -> Result<Expr, Fail> {
    number(&e.eval(s))
}
pub fn number(v: &Value) -> Result<Expr, Fail> {
    match v {
        Value::Bool(b) => Ok(Expr::Bool(*b)),
        v => v.number().map(Expr::Near).ok_or(Fail::Undefined),
    }
}

/// A function by its equation, like that of `y = 2x + 1` or `2y = x²`, which is stored as `left − right`
pub fn by_equation(e: &Expr) -> Option<Expr> {
    use super::form::{Frac, Kernel, Power, number_of};
    use super::read::Reader;
    alone(|| {
        let u = Reader::default().read(e)?;
        let y = number_of(Kernel::Var(1));
        let a = u.n.along(y);
        let (b, a) = match &a[..] {
            [(z, b), (o, a)] if z.n == 0 && *o == Power::ONE => (Frac::sum(b.clone()), Frac::sum(a.clone())),
            [(o, a)] if *o == Power::ONE => (Frac::int(0), Frac::sum(a.clone())),
            _ => return None,
        };
        if !a.is_fixed() || b.kernels().iter().any(|k| super::zeros::has(*k, y)) {
            return None;
        }
        Some(super::write::Writer(&[]).frac(&b.neg().div(&a)?))
    })
}

/// Pieces inside of a formula become pieces with formulas: 1 + If(c, a, b) is If(c, 1 + a, 1 + b).
fn lift(e: &Expr, left: &mut usize) -> Result<Expr, Fail> {
    let is_if = |e: &Expr| matches!(e, Expr::Cmd(Op::If, ..));
    if let Expr::Cmd(Op::If, k, v) = e {
        let n = v.len();
        let v = v.iter().enumerate().map(|(i, a)| if i % 2 == 1 || i + 1 == n { lift(a, left) } else { Ok(a.clone()) }).collect::<Result<_, _>>()?;
        return Ok(Expr::Cmd(Op::If, *k, v));
    }
    let mut inner = None;
    change(e, &mut |e| {
        if is_if(e) && inner.is_none() {
            inner = Some(e.clone());
        }
        // No look into it
        is_if(e).then_some(Expr::Pi)
    });
    let Some(Expr::Cmd(_, k, v)) = &inner else { return Ok(e.clone()) };
    let (n, old) = (v.len(), Expr::Cmd(Op::If, *k, v.clone()));
    let mut out = vec![];
    for (i, a) in v.iter().enumerate() {
        out.push(if i % 2 == 1 || i + 1 == n {
            let p = change(e, &mut |e| (*e == old).then(|| a.clone()));
            *left = left.checked_sub(size(&p)).ok_or(Fail::Hard)?;
            lift(&p, left)?
        } else {
            a.clone()
        });
    }
    Ok(Expr::Cmd(Op::If, *k, out))
}
/// The opposite of a condition, where it has an answer
fn opposite(e: &Expr) -> Result<Expr, Fail> {
    Ok(match e {
        Expr::Bin(o, a, b) => {
            let p = match o {
                '<' => '≥',
                '≥' => '<',
                '>' => '≤',
                '≤' => '>',
                '≡' => '≠',
                '≠' => '≡',
                '∧' => return Ok(bin('∨', opposite(a)?, opposite(b)?)),
                '∨' => return Ok(bin('∧', opposite(a)?, opposite(b)?)),
                _ => return Err(Fail::Hard),
            };
            bin(p, (**a).clone(), (**b).clone())
        }
        Expr::Not(a) => plain(a)?,
        Expr::Bool(b) => Expr::Bool(!b),
        _ => return Err(Fail::Hard),
    })
}
/// A condition without `!` and without pieces in it. A formula alone must be 0.
fn plain(e: &Expr) -> Result<Expr, Fail> {
    match e {
        Expr::Not(a) => opposite(&plain(a)?),
        Expr::Bool(_) => Ok(e.clone()),
        Expr::Bin(o @ ('∧' | '∨'), a, b) => Ok(bin(*o, plain(a)?, plain(b)?)),
        Expr::Bin('<' | '>' | '≤' | '≥' | '≡' | '≠', ..) => spread(&lift(e, &mut LONGEST.clone())?),
        e => plain(&bin('≡', e.clone(), Expr::Num(0.0))),
    }
}
/// If(c, a = r, b = r) is c ∧ a = r ∨ ¬c ∧ b = r.
fn spread(e: &Expr) -> Result<Expr, Fail> {
    let Expr::Cmd(Op::If, _, v) = e else { return Ok(e.clone()) };
    let (mut out, mut before) = (vec![], vec![]);
    for p in v.chunks(2) {
        let mut one: Vec<Expr> = before.clone();
        if let [c, a] = p {
            let c = plain(c)?;
            before.push(opposite(&c)?);
            one.extend([c, spread(a)?]);
        } else {
            one.push(spread(&p[0])?);
        }
        out.extend(all('∧', one));
    }
    all('∨', out).ok_or(Fail::Hard)
}

/// The letter that a derivative or an integral is about: the one that is asked for, x, or the only one
fn variable(f: &Expr, asked: Option<&Expr>) -> Result<Expr, Fail> {
    if let Some(x) = asked {
        return Ok(x.clone());
    }
    let l = letters(f);
    match &l[..] {
        _ if l.is_empty() || l.contains(&Expr::Var(0)) => Ok(Expr::Var(0)),
        [x] => Ok(x.clone()),
        _ => Err(Fail::Unknown),
    }
}

fn judged(v: Verdict, e: Expr) -> Result<Answer, Fail> {
    match v {
        Verdict::Same => Ok(Answer { e, k: None, sure: true }),
        Verdict::Unknown => Ok(Answer { e, k: None, sure: false }),
        Verdict::Gap => Err(Fail::Hard),
        Verdict::Other => Err(Fail::Mistake),
    }
}
/// Is there surely no value anywhere?
fn is_nothing(e: &Expr) -> bool {
    letters(e).is_empty() && equal(e, &bin('/', Expr::Num(1.0), Expr::Num(0.0))) == Verdict::Same
}

fn run(op: Op, v: &[Expr]) -> Result<Answer, Fail> {
    if op == Op::Solve {
        return solutions(v);
    }
    let f = lift(v.first().ok_or(Fail::Hard)?, &mut LONGEST.clone())?;
    let nowhere = alone(|| {
        let mut r = super::read::Reader::default();
        r.read(&f).is_none() && r.nowhere
    });
    if nowhere || is_nothing(&f) {
        return Err(Fail::Undefined);
    }
    let asked = v.get(1).filter(|x| matches!(x, Expr::Var(_) | Expr::Letter(_)));
    match op {
        Op::Derivative => {
            let x = variable(&f, asked)?;
            let n = match v.get(if asked.is_some() { 2 } else { 1 }) {
                None => 1.0,
                Some(n) => n.eval(&super::check::Nobody).number().ok_or(Fail::Undefined)?,
            };
            if n.fract() != 0.0 || !(0.0..=MOST).contains(&n) {
                return Err(Fail::Undefined);
            }
            // The engine knows only the first few derivatives, so it looks at a part of them after the other.
            let (mut e, mut left, mut sure) = (f, n as u32, true);
            loop {
                let step = left.min(6);
                let r = alone(|| super::derive::derivative(&e, &x, step)).ok_or(Fail::Hard)?;
                let a = judged(compare(&e, step as u8, &r, &x, &[]), r)?;
                (e, sure, left) = (a.e, sure && a.sure, left - step);
                if left == 0 {
                    return Ok(Answer { e, k: None, sure });
                }
            }
        }
        Op::Antiderivative => {
            let x = variable(&f, asked)?;
            let r = alone(|| super::integrate::antiderivative(&f, &x)).ok_or(Fail::Hard)?;
            judged(primitive(&r, &f, &x), r)
        }
        _ => {
            let way = match op {
                Op::Simplify => Way::Simple,
                Op::Expand => Way::Expand,
                _ => Way::Factor,
            };
            let r = alone(|| rewrite(&f, way)).ok_or(Fail::Hard)?;
            let l = letters(&f);
            let v = match if l.contains(&Expr::Var(0)) { Some(&Expr::Var(0)) } else { l.first() } {
                Some(x) => compare(&f, 0, &r, x, &[]),
                None => equal(&f, &r),
            };
            judged(v, r)
        }
    }
}

fn solutions(v: &[Expr]) -> Result<Answer, Fail> {
    let is_name = |e: &Expr| matches!(e, Expr::Var(_) | Expr::Letter(_));
    let (mut conds, mut asked) = (vec![], vec![]);
    for (i, e) in v.iter().enumerate() {
        if i > 0 && is_name(e) {
            asked.push(e.clone());
        } else {
            conds.push(plain(e)?);
        }
    }
    // a ∧ b as if they were written one after the other
    let mut list = vec![];
    while let Some(e) = conds.pop() {
        match e {
            Expr::Bin('∧', a, b) => conds.extend([*a, *b]),
            e => list.push(e),
        }
    }
    list.reverse();
    let names = list.iter().fold(vec![], |mut n, e| {
        letters(e).into_iter().for_each(|l| if !n.contains(&l) { n.push(l) });
        n
    });
    if asked.is_empty() {
        asked = (0..3).map(Expr::Var).filter(|x| names.contains(x)).collect();
        if asked.is_empty() {
            let equations = list.iter().filter(|e| matches!(e, Expr::Bin('≡', ..))).count();
            asked = names.clone();
            asked.sort_by_key(|a| if let Expr::Letter(c) = a { c.to_string() } else { String::new() });
            if asked.len() > 1 && asked.len() != equations {
                return Err(Fail::Unknown);
            }
        }
    }
    asked.dedup();
    let whole = all('∧', list.clone()).ok_or(Fail::Hard)?;
    let why = |w: Why| match w {
        Why::Hard => Fail::Hard,
        Why::Range => Fail::Range,
        Why::Mistake => Fail::Mistake,
    };
    let others = names.iter().any(|n| !asked.contains(n));
    let s = match &asked[..] {
        // 1 < 2
        [] => return alone(|| solve(&whole, &Expr::Var(0))).map(|s| Answer { e: s.e, k: None, sure: true }).map_err(why),
        [x] if !others || list.len() == 1 => alone(|| solve(&whole, x)),
        _ => alone(|| system(&list, &asked)),
    }.map_err(why)?;
    if others && !all_fit(&s.e, None, &whole, &names, s.k.as_ref()) {
        return Err(Fail::Mistake);
    }
    Ok(Answer { e: s.e, k: s.k, sure: true })
}
/// Puts numbers in the place of the letters and looks whether all solutions are some.
fn all_fit(e: &Expr, shared: Option<&Expr>, whole: &Expr, names: &[Expr], k: Option<&Expr>) -> bool {
    match e {
        Expr::Bin('∨', a, b) => return all_fit(a, shared, whole, names, k) && all_fit(b, shared, whole, names, k),
        Expr::Cmd(Op::If, _, v) if v.len() == 2 => return all_fit(&v[1], Some(&v[0]), whole, names, k),
        _ => {}
    }
    let mut parts: Vec<Expr> = shared.cloned().into_iter().collect();
    let mut todo = vec![e.clone()];
    while let Some(e) = todo.pop() {
        match e {
            Expr::Bin('∧', a, b) => todo.extend([*a, *b]),
            e => parts.push(e),
        }
    }
    let mut test = whole.clone();
    let mut rest = vec![];
    for p in &parts {
        match p {
            Expr::Bin('≡', x, r) if names.contains(x) => test = with(&test, x, r),
            p => rest.push(p.clone()),
        }
    }
    let mut c = super::check::Chance(0x2545_f491_4f6c_dd1d);
    let mut conds = vec![test];
    conds.extend(rest);
    (0..12).all(|_| {
        let put = |e: &Expr, v: &[(Expr, f64)]| change(e, &mut |e| v.iter().find(|p| p.0 == *e).map(|p| Expr::Num(p.1)));
        let mut v: Vec<(Expr, f64)> = names.iter().map(|n| (n.clone(), (c.next(400) as f64 - 150.0) / 64.0)).collect();
        v.extend(k.map(|k| (k.clone(), c.next(9) as f64 - 4.0)));
        let t = put(&conds[0], &v);
        if conds[1..].iter().any(|r| put(r, &v).eval(&super::check::Nobody) != Value::Bool(true)) {
            return true;
        }
        holds(&t)
    })
}
fn holds(e: &Expr) -> bool {
    match e {
        Expr::Bin('∧', a, b) => holds(a) && holds(b),
        Expr::Bin('≡', a, b) => equal(a, b) != Verdict::Other,
        // Without a value, like √a for a < 0, there is nothing to compare.
        e => e.eval(&super::check::Nobody) != Value::Bool(false),
    }
}

impl Answer {
    /// As it is written by hand
    pub fn text(&self, s: &dyn Scope) -> String {
        let t = match &self.e {
            Expr::Bool(false) => "∅".into(),
            Expr::Bool(true) => "ℝ".into(),
            e => crate::show::formula(e, s),
        };
        match &self.k {
            Some(k) => format!("{t}, {} ∈ ℤ", crate::show::formula(k, s)),
            None => t,
        }
    }
    pub fn value(self, kind: Kind, s: &dyn Scope) -> Option<Value> {
        if kind != Kind::Formula {
            return Some(self.e.eval(s));
        }
        Some(Value::Formula(std::sync::Arc::new(crate::value::Formula { text: self.text(s), e: self.e })))
    }
}
