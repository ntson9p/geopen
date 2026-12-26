//! The commands `Simplify`, `Expand`, `Factor`, `Derivative`, `Integral` and `Solve` as the language has them: values
//! are put in the place of objects, the answer is found, and the engine for graphs looks at it before anybody else does.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write;
use std::hash::{DefaultHasher, Hasher};

use super::{alone, within};
use super::int::{Int, Rat};
use super::check::{Verdict, change, compare, equal, letters, primitive, with};
use super::simplify::{Way, all, bin, flat, rewrite};
use super::solve::{Why, solve};
use super::system::system;
use super::write::{decimals, has_decimals, too_large};
use crate::expr::{Expr, Func, Id, Scope, limit_letter};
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

impl Fail {
    /// What is said to somebody who has typed it. Something without a value is no mistake.
    pub fn key(self, op: Op) -> Option<&'static str> {
        Some(match (self, op) {
            (Fail::Undefined, _) => return None,
            (Fail::Range, _) => "range",
            (Fail::Unknown, _) => "which",
            (_, Op::Antiderivative) => "nointegral",
            (_, Op::Solve) => "unsolved",
            (_, op) if op.is_limit() => "nolimit",
            _ => "noformula",
        })
    }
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
/// A solution with letters that has more parts than this fills a page and helps nobody.
const READABLE: usize = 800;
/// The highest derivative
const MOST: f64 = 50.0;

/// Command, arguments, and whether there was little time
type Question = (Op, Vec<Expr>, bool);
struct Known {
    q: Question,
    r: Result<Answer, Fail>,
    /// How much work it was to find it
    worth: u64,
    /// When it was used last
    last: u64,
}
/// The last answers. The same question comes again whenever something else in the figure changes.
#[derive(Default)]
struct Memory {
    /// By a short number for the question
    known: HashMap<u64, Known>,
    now: u64,
}
/// More answers than this are not kept.
const KEPT: usize = 2000;
thread_local! {
    static MEMORY: RefCell<Memory> = RefCell::default();
}
/// A number that is nearly always another one for another question
fn short(q: &Question) -> u64 {
    struct Into(DefaultHasher);
    impl std::fmt::Write for Into {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            self.0.write(s.as_bytes());
            Ok(())
        }
    }
    let mut h = Into(DefaultHasher::new());
    let _ = write!(h, "{q:?}");
    h.0.finish()
}
impl Memory {
    fn get(&mut self, i: u64, q: &Question) -> Option<(Result<Answer, Fail>, u64)> {
        self.now += 1;
        let k = self.known.get_mut(&i).filter(|k| k.q == *q)?;
        k.last = self.now;
        Some((k.r.clone(), k.worth))
    }
    fn put(&mut self, i: u64, q: Question, r: Result<Answer, Fail>, worth: u64) {
        if self.known.len() >= KEPT {
            // The half that was not used for the longest time goes.
            let mut t: Vec<u64> = self.known.values().map(|k| k.last).collect();
            let middle = t.len() / 2;
            let middle = *t.select_nth_unstable(middle).1;
            self.known.retain(|_, k| k.last >= middle);
        }
        self.known.insert(i, Known { q, r, worth, last: self.now });
    }
}

/// The answer to a command with these arguments
pub fn answer(op: Op, args: &[Expr], s: &dyn Scope) -> Result<Answer, Fail> {
    let mut left = LONGEST;
    // With f(x) = a x² and a number a, that is the unknown in `Solve(f(3) = 18, a)`.
    let names = args.iter().skip(1).filter_map(|e| if let Expr::Letter(c) = e { Some((s.lookup(c)?, e.clone())) } else { None });
    let open = Open(s, names.filter(|n| matches!(s.kind(n.0), Kind::Num | Kind::Angle)).collect());
    let s: &dyn Scope = if open.1.is_empty() { s } else { &open };
    let formula = |a: &Expr| match a {
        Expr::Ref(i) if op == Op::Solve && matches!(s.kind(*i), Kind::Line | Kind::Circle | Kind::Conic) => s.equation(*i, s, &mut left),
        a => closed(a, s, &mut left),
    };
    let mut v = args.iter().map(formula).collect::<Result<Vec<_>, _>>()?;
    if op == Op::Solve
        && let Some(i) = range(args, s)
    {
        let ends = v.split_off(i);
        v.push(Expr::Tuple(ends));
    }
    recall(op, v)
}

/// The same objects, but some of the numbers are letters without a value.
struct Open<'a>(&'a dyn Scope, Vec<(Id, Expr)>);

impl Scope for Open<'_> {
    fn lookup(&self, name: &str) -> Option<Id> {
        self.0.lookup(name)
    }
    fn kind(&self, id: Id) -> Kind {
        self.0.kind(id)
    }
    fn value(&self, id: Id) -> &Value {
        self.0.value(id)
    }
    fn name(&self, id: Id) -> &str {
        self.0.name(id)
    }
    fn var(&self) -> &str {
        self.0.var()
    }
    fn var_of(&self, id: Id) -> &str {
        self.0.var_of(id)
    }
    fn digits(&self) -> usize {
        self.0.digits()
    }
    fn exact(&self, id: Id, top: &dyn Scope, left: &mut usize) -> Result<Expr, Fail> {
        self.1.iter().find(|n| n.0 == id).map_or_else(|| self.0.exact(id, top, left), |n| Ok(n.1.clone()))
    }
    fn equation(&self, id: Id, top: &dyn Scope, left: &mut usize) -> Result<Expr, Fail> {
        self.0.equation(id, top, left)
    }
    fn is_typed(&self, id: Id) -> bool {
        self.0.is_typed(id)
    }
    fn uses(&self, id: Id, other: Id) -> bool {
        self.0.uses(id, other)
    }
    fn is_open(&self, id: Id) -> bool {
        self.1.iter().any(|n| self.0.uses(id, n.0)) || self.0.is_open(id)
    }
}

/// Where the two numbers behind an equation start that say in which range to look
pub fn range(args: &[Expr], s: &dyn Scope) -> Option<usize> {
    let i = args.len().checked_sub(2).filter(|i| *i > 0)?;
    let number = |e: &Expr| matches!(e.kind(s), Ok(Kind::Num | Kind::Angle)) && letters(e).is_empty();
    args[i..].iter().all(number).then_some(i)
}
pub(super) fn recall(op: Op, v: Vec<Expr>) -> Result<Answer, Fail> {
    let key = (op, v, super::is_brief() || crate::calculus::is_brief());
    let i = short(&key);
    if let Some((r, worth)) = MEMORY.with_borrow_mut(|m| m.get(i, &key)) {
        crate::formula::owe(worth);
        return if crate::formula::is_over() { Err(Fail::Hard) } else { r };
    }
    // In `x ≈ 1.50` it is said already.
    let alone = op == Op::Solve && key.1.iter().flat_map(letters).all(|l| Some(&l) == letters(&key.1[0]).first());
    // The limit of something measured is a decimal number like others.
    let alone = alone || op.is_limit() && {
        let x = limit_letter(&key.1);
        !key.1.iter().flat_map(letters).any(|l| l != x)
    };
    let said = |e: &Expr| alone || op == Op::Solve && any(e, |e| matches!(e, Expr::Bin('≈', ..)));
    let (r, worth) = crate::formula::up_to(super::ALL, || crate::formula::worth(|| run(op, &key.1)));
    let mut r = r.map(|a| Answer { sure: a.sure && (!key.1.iter().any(is_measured) || said(&a.e)), ..a });
    if r.as_ref().is_ok_and(|a| too_large(&a.e)) {
        r = Err(Fail::Hard);
    }
    if let Ok(a) = &mut r
        && key.1.iter().any(has_decimals)
    {
        a.e = decimals(&a.e);
    }
    // As a part of something larger, it may have had less than it needs.
    if crate::formula::is_over() {
        return Err(Fail::Hard);
    }
    MEMORY.with_borrow_mut(|m| m.put(i, key, r.clone(), worth));
    r
}

/// Is there a number in it that was measured, and is no short decimal?
fn is_measured(e: &Expr) -> bool {
    let mut found = false;
    change(e, &mut |e| {
        if let Expr::Near(v) = e {
            found |= !matches!(formula::Op::measured(*v, 0.0), formula::Op::Con(_, q) if q.known());
        }
        None
    });
    found
}

/// Has it a part like this?
fn any(e: &Expr, f: impl Fn(&Expr) -> bool) -> bool {
    let mut found = false;
    change(e, &mut |e| {
        found |= f(e);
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
        Expr::Ref(i) => s.exact(*i, s, left)?,
        Expr::Call(i, d, a) => {
            let a = one(a)?;
            let mut f = s.exact(*i, s, left)?;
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
            let a = answer(*op, v, s)?.finite()?;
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
    let mut d = vec![];
    e.deps(&mut d);
    // How it depends on an unknown is not known.
    if d.iter().any(|&i| s.is_open(i)) { Err(Fail::Hard) } else { number(&e.eval(s)) }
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
/// A condition without `!` and without pieces in it. A formula alone must be 0.
fn plain(e: &Expr) -> Result<Expr, Fail> {
    Ok(both(e)?.0)
}
/// Where a condition is true and where it is false, without `!` and without pieces. Where something in it has no value, like
/// ln(x) > 1 for x < 0, it is neither.
pub(super) fn both(e: &Expr) -> Result<(Expr, Expr), Fail> {
    Ok(match e {
        Expr::Not(a) => {
            let (yes, no) = both(a)?;
            (no, yes)
        }
        Expr::Bool(b) => (e.clone(), Expr::Bool(!b)),
        Expr::Bin(o @ ('∧' | '∨'), a, b) => {
            let (a, b) = (both(a)?, both(b)?);
            (bin(*o, a.0, b.0), bin(if *o == '∧' { '∨' } else { '∧' }, a.1, b.1))
        }
        Expr::Bin('<' | '>' | '≤' | '≥' | '≡' | '≠', ..) => spread(&lift(e, &mut LONGEST.clone())?)?,
        e => both(&bin('≡', e.clone(), Expr::Num(0.0)))?,
    })
}
/// If(c, a = r, b = r) is c ∧ a = r ∨ ¬c ∧ b = r, and it is false for c ∧ a ≠ r ∨ ¬c ∧ b ≠ r.
fn spread(e: &Expr) -> Result<(Expr, Expr), Fail> {
    let v = match e {
        Expr::Cmd(Op::If, _, v) => v,
        Expr::Bin(o, a, b) => {
            let p = match o {
                '<' => '≥',
                '≥' => '<',
                '>' => '≤',
                '≤' => '>',
                '≡' => '≠',
                '≠' => '≡',
                _ => return Err(Fail::Hard),
            };
            return Ok((e.clone(), bin(p, (**a).clone(), (**b).clone())));
        }
        _ => return Err(Fail::Hard),
    };
    let (mut yes, mut no, mut before) = (vec![], vec![], vec![]);
    for p in v.chunks(2) {
        let mut here: Vec<Expr> = before.clone();
        let a = if let [c, a] = p {
            let c = both(c)?;
            before.push(c.1);
            here.push(c.0);
            spread(a)?
        } else {
            spread(&p[0])?
        };
        yes.extend(all('∧', here.iter().cloned().chain([a.0]).collect()));
        no.extend(all('∧', here.into_iter().chain([a.1]).collect()));
    }
    Ok((all('∨', yes).ok_or(Fail::Hard)?, all('∨', no).ok_or(Fail::Hard)?))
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
    if op.is_limit() {
        return limit(op, v);
    }
    match rewritten(op, v)? {
        // A condition that never holds
        Answer { e: Expr::Cmd(Op::If, _, p), .. } if p.len() == 2 && p[0] == Expr::Bool(false) => Err(Fail::Undefined),
        a => Ok(a),
    }
}
/// Pieces outside of everything else. An error if there is no value anywhere.
fn ready(f: &Expr) -> Result<Expr, Fail> {
    let f = lift(f, &mut LONGEST.clone())?;
    let f = alone(|| Some(super::simplify::settled(&f))).ok_or(Fail::Hard)?.ok_or(Fail::Undefined)?;
    let nowhere = alone(|| {
        let mut r = super::read::Reader::default();
        r.read(&f).is_none() && r.nowhere
    });
    if nowhere || is_nothing(&f) || alone(|| Some(flat(&f, &|_| None).is_none())) == Some(true) {
        return Err(Fail::Undefined);
    }
    Ok(f)
}
/// Has it values at single places at most, because x is in the exponent of a base that is never positive, like (−|x|)ˣ?
fn is_hollow(f: &Expr, x: &Expr) -> bool {
    use super::form::{Kernel, Sum, kernel};
    use super::read::{Reader, Sign, surely};
    let plain = |s: &Sum| s.kernels().iter().all(|k| matches!(&*kernel(*k), Kernel::Var(_) | Kernel::Letter(_)));
    // (−a²)ˣ is 0 for a = 0, for all x > 0.
    let own = |e: &Expr| letters(e).iter().all(|l| l == x);
    let mut out = false;
    super::check::change(f, &mut |e| {
        if let Expr::Bin('^', a, b) = e
            && !out
            && letters(b).contains(x)
        {
            out = alone(|| {
                let u = Reader::default().read(a)?;
                let sign = surely(&u.n.mul(&u.d)?, &[]);
                // −|x| is 0 at one place, but x − |x| in half of all.
                let single = || u.n.0.len() == 1 && u.n.kernels().iter().all(|k| match &*kernel(*k) {
                    Kernel::Abs(s) | Kernel::Root(_, s) => plain(s),
                    k => matches!(k, Kernel::Var(_) | Kernel::Letter(_)),
                });
                Some(sign == Sign::Neg || sign == Sign::NonPos && own(a) && single())
            }) == Some(true);
        }
        None
    });
    out && !any(f, |e| matches!(e, Expr::Cmd(Op::If, ..) | Expr::Fn(Func::Min | Func::Max, _)))
}
/// `Limit(f, a)`, `Limit(f, x, a)`, the same from one side, or with ∞ in the place of a
fn limit(op: Op, v: &[Expr]) -> Result<Answer, Fail> {
    use super::limit::{End, To, confirmed, differ, is_same, of_parity, seen};
    use crate::limits::Lim;
    let (Some(f), Some(a)) = (v.first(), v.last()) else { return Err(Fail::Hard) };
    if let (Op::Limit, None) = (op, a.infinite()) {
        let [l, r] = [Op::LimitBelow, Op::LimitAbove].map(|op| recall(op, v.to_vec()));
        if [&l, &r].iter().any(|s| matches!(s, Err(Fail::Undefined))) {
            return Err(Fail::Undefined);
        }
        let (l, r) = (l?, r?);
        // √(x + b) at 0 goes to √b, on the left only for b ≠ 0.
        let end = |a: &Answer| match &a.e {
            Expr::Cmd(Op::If, _, p) if p.len() == 2 => (Some(p[0].clone()), End::At(p[1].clone())),
            e => (None, e.infinite().map_or_else(|| End::At(e.clone()), End::Far)),
        };
        let sure = l.sure && r.sure;
        let ((c, a), (d, b)) = (end(&l), end(&r));
        if is_same(&a, &b) {
            return match (c, d, b) {
                (Some(c), Some(d), End::At(e)) if c != d => Ok(Answer { e: Expr::Cmd(Op::If, Kind::Formula, vec![bin('∧', c, d), e]), k: None, sure }),
                (Some(_), None, _) => Ok(Answer { sure, ..l }),
                _ => Ok(Answer { sure, ..r }),
            };
        }
        if l.e.infinite().is_some() || r.e.infinite().is_some() {
            return Err(if sure { Fail::Undefined } else { Fail::Hard });
        }
        // Values that are known only as numbers, on both sides of a place where nothing happens
        return match alike(&l.e, &r.e) {
            Verdict::Same => Ok(Answer { sure: false, ..r }),
            Verdict::Other if sure => Err(Fail::Undefined),
            _ => Err(Fail::Hard),
        };
    }
    let f = ready(f)?;
    let x = variable(&f, v.get(1).filter(|_| v.len() > 2))?;
    let to = match (a.infinite(), op) {
        (Some(dir), Op::Limit) => To::Far(dir),
        (Some(_), _) => return Err(Fail::Undefined),
        (_, op) => To::Beside(a.clone(), if op == Op::LimitBelow { -1 } else { 1 }),
    };
    if let To::Beside(a, _) = &to {
        let nowhere = alone(|| {
            let mut r = super::read::Reader::default();
            r.read(a).is_none() && r.nowhere
        });
        if nowhere {
            return Err(Fail::Undefined);
        }
    }
    let is = |e: Expr, sure: bool| Ok(Answer { e, k: None, sure });
    let far = |s: i32| Expr::Num(f64::from(s) * f64::INFINITY);
    let find = |f: &Expr| -> Option<Result<(End, bool), Fail>> {
        // sin²(x) + cos²(x) is found to be 1 only by somebody who looks for it.
        // What it says only for x > 0 is no help.
        let fits = |a: &Answer| a.sure && a.e != *f && (matches!(f, Expr::Cmd(..)) || !matches!(a.e, Expr::Cmd(..)));
        let shorter = || recall(Op::Simplify, vec![f.clone()]).ok().filter(fits).and_then(|a| super::limit::limit(&a.e, &x, &to))
            // ln(x^b) becomes b ln(x), which has no values for x < 0. For b = 2 the first one does.
            .filter(|e| *e != End::Nothing || super::check::letters(f).iter().all(|l| *l == x));
        let end = super::limit::limit(f, &x, &to).or_else(shorter)?;
        Some(match confirmed(f, &x, &to, &end) {
            Some(false) => Err(Fail::Mistake),
            r => Ok((end, r.is_some())),
        })
    };
    let end = if to == To::Far(1) && matches!(&x, Expr::Letter(c) if matches!(&**c, "n" | "m" | "k" | "N"))
        && let (Some(a), Some(b)) = (of_parity(&f, &x, false), of_parity(&f, &x, true))
    {
        // (−1)ⁿ/n is a sequence: whole numbers n, first the even ones and then the odd ones
        let (a, b) = (find(&a).ok_or(Fail::Hard)??, find(&b).ok_or(Fail::Hard)??);
        if is_same(&a.0, &b.0) {
            Some((a.0, a.1 && b.1))
        } else if differ(&a.0, &b.0) && a.1 && b.1 {
            return Err(Fail::Undefined);
        } else {
            return Err(Fail::Hard);
        }
    } else {
        find(&f).transpose()?
    };
    if let Some((end, sure)) = end {
        return match end {
            End::Nothing | End::Waves if sure => Err(Fail::Undefined),
            End::Nothing | End::Waves => Err(Fail::Hard),
            End::Far(s) => is(far(s), sure),
            End::At(e) => match recall(Op::Simplify, vec![e.clone()]) {
                Ok(a) if a.sure => is(a.e, sure),
                _ => is(e, sure),
            },
        };
    }
    // Only as a number, if there are no letters
    if letters(&f).iter().any(|l| *l != x) || letters(a).iter().any(|l| *l != x) {
        return Err(Fail::Hard);
    }
    let g = with(&f, &x, &Expr::Var(0));
    let s = seen(&g, &to).ok_or(Fail::Hard)?;
    if !s.sure && !super::limit::likely(&g, &to, s.lim) {
        return Err(Fail::Hard);
    }
    match s.lim {
        Lim::Undefined if s.sure => Err(Fail::Undefined),
        Lim::Pole(dir) => is(far(dir), s.sure),
        Lim::At(i) => match Rat::of(s.q) {
            Some(q) => is(super::write::rat(&q), s.sure),
            None if crate::function::enough(i) => is(if i == crate::interval::ZERO { Expr::Num(0.0) } else { Expr::Near(i.known()) }, s.sure),
            None => Err(Fail::Hard),
        },
        _ => Err(Fail::Hard),
    }
}
fn rewritten(op: Op, v: &[Expr]) -> Result<Answer, Fail> {
    let f = ready(v.first().ok_or(Fail::Hard)?)?;
    let asked = v.get(1).filter(|x| matches!(x, Expr::Var(_) | Expr::Letter(_)));
    match op {
        Op::Derivative => {
            let x = variable(&f, asked)?;
            if is_hollow(&f, &x) {
                return Err(Fail::Undefined);
            }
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
                // And after each step it is asked about the edges between pieces.
                let mut step = if any(&e, |e| matches!(e, Expr::Cmd(Op::If, ..))) { left.min(1) } else { left.min(6) };
                let slope = |e: &Expr, n: u32| {
                    let r = alone(|| flat(&super::derive::derivative(e, &x, n)?, &|e| rewrite(e, Way::Simple))).ok_or(Fail::Hard)?;
                    judged(compare(e, n as u8, &r, &x, &[]), r)
                };
                let first = if any(&e, |e| matches!(e, Expr::Fn(Func::Min | Func::Max, _))) { in_pieces(&e).and_then(|p| slope(&p, 1).ok()) } else { None };
                if first.is_some() {
                    step = 1;
                }
                // Where max(sin(x), ln(x)) changes from one to the other cannot be told, but that it does.
                let first = first.or_else(|| {
                    let r = alone(|| super::derive::by_cases(&e, &x, step))?;
                    judged(compare(&e, step as u8, &r, &x, &[]), r).ok()
                });
                let a = match first.map_or_else(|| slope(&e, step), Ok) {
                    // |x| sin(x) has a slope at 0, but its formula has a gap there.
                    Err(Fail::Hard) if let Some(p) = in_pieces(&e) => {
                        step = 1;
                        slope(&p, 1)?
                    }
                    a => a?,
                };
                (e, sure, left) = (a.e, sure && a.sure, left - step);
                if left == 0 {
                    return Ok(Answer { e, k: None, sure });
                }
            }
        }
        Op::Antiderivative => {
            let x = variable(&f, asked)?;
            let r = alone(|| flat(&super::integrate::antiderivative(&f, &x)?, &|e| Some(e.clone()))).or_else(|| {
                let e = in_pieces(&f)?;
                alone(|| flat(&super::integrate::antiderivative(&e, &x)?, &|e| Some(e.clone())))
            }).ok_or(Fail::Hard)?;
            judged(primitive(&r, &f, &x), r)
        }
        _ => {
            let way = match op {
                Op::Simplify => Way::Simple,
                Op::Expand => Way::Expand,
                _ => Way::Factor,
            };
            let r = alone(|| flat(&rewrite(&f, way)?, &|e| rewrite(e, way))).ok_or(Fail::Hard)?;
            let v = match alike(&f, &r) {
                Verdict::Unknown if letters(&f).is_empty() => inside(&f).map_or(Verdict::Unknown, |g| alike(&g, &r)),
                v => v,
            };
            judged(v, r)
        }
    }
}
/// The same number, but what is under a root or in a function is simplified before. For √(1 − 2 sin²(π/4)), the numbers of the
/// machine cannot tell whether it is 0 or has no value, but for √0 they can.
fn inside(f: &Expr) -> Option<Expr> {
    let mut any = false;
    let short = |e: &Expr| recall(Op::Simplify, vec![e.clone()]).ok().filter(|a| a.sure && a.e != *e).map(|a| a.e);
    let e = change(f, &mut |e| {
        let r = match e {
            Expr::Fn(f, v) => {
                let w: Vec<Expr> = v.iter().map(|a| short(a).unwrap_or_else(|| a.clone())).collect();
                (w != *v).then_some(Expr::Fn(*f, w))
            }
            Expr::Bin('^', a, n) => short(a).map(|a| Expr::Bin('^', Box::new(a), n.clone())),
            _ => None,
        };
        any |= r.is_some();
        r
    });
    any.then_some(e)
}

/// Is it the same formula, written in another way?
pub(super) fn alike(f: &Expr, r: &Expr) -> Verdict {
    let l = letters(f);
    let v = |f: &Expr| match if l.contains(&Expr::Var(0)) { Some(&Expr::Var(0)) } else { l.first() } {
        Some(x) => compare(f, 0, r, x, &[]),
        None => equal(f, r),
    };
    // aᵐ · aⁿ = aᵐ⁺ⁿ is said for a > 0.
    match (v(f), r) {
        (Verdict::Gap | Verdict::Other, Expr::Cmd(Op::If, k, p)) if p.len() == 2 => v(&Expr::Cmd(Op::If, *k, vec![p[0].clone(), f.clone()])),
        (v, _) => v,
    }
}
/// max(x, 2) is x for x ≥ 2 and 2 otherwise, and |x| is x for x ≥ 0 and −x otherwise.
fn in_pieces(f: &Expr) -> Option<Expr> {
    let mut any = false;
    let e = change(f, &mut |e| {
        let (c, a, b) = match e {
            Expr::Fn(Func::Abs, v) => (bin('≥', v[0].clone(), Expr::Num(0.0)), v[0].clone(), Expr::Neg(Box::new(v[0].clone()))),
            Expr::Fn(Func::Max, v) => (bin('≥', v[0].clone(), v[1].clone()), v[0].clone(), v[1].clone()),
            Expr::Fn(Func::Min, v) => (bin('≤', v[0].clone(), v[1].clone()), v[0].clone(), v[1].clone()),
            _ => return None,
        };
        any = true;
        // max(2, 3)
        if letters(&c).is_empty() && let Value::Bool(yes) = c.eval(&super::check::Nobody) {
            return Some(if yes { a } else { b });
        }
        Some(Expr::Cmd(Op::If, Kind::Num, vec![c, a, b]))
    });
    lift(&e, &mut LONGEST.clone()).ok().filter(|_| any)
}

fn solutions(v: &[Expr]) -> Result<Answer, Fail> {
    let is_name = |e: &Expr| matches!(e, Expr::Var(_) | Expr::Letter(_));
    let (mut conds, mut asked, mut range) = (vec![], vec![], None);
    for (i, e) in v.iter().enumerate() {
        if let Expr::Tuple(v) = e {
            let ends = v.iter().map(|e| e.eval(&super::check::Nobody).number()).collect::<Option<Vec<_>>>().ok_or(Fail::Undefined)?;
            range = Some(if ends[0] <= ends[1] { (v[0].clone(), v[1].clone()) } else { (v[1].clone(), v[0].clone()) });
        } else if i > 0 && is_name(e) {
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
    let one = list.len() == 1;
    if let Some((a, b)) = range {
        let [x] = &asked[..] else { return Err(Fail::Unknown) };
        list.extend([bin('≤', a, x.clone()), bin('≤', x.clone(), b)]);
    }
    let whole = all('∧', list.clone()).ok_or(Fail::Hard)?;
    let why = |w: Why| match w {
        Why::Hard => Fail::Hard,
        Why::Range => Fail::Range,
        Why::Mistake => Fail::Mistake,
    };
    let others = names.iter().any(|n| !asked.contains(n));
    let s = match &asked[..] {
        // 1 < 2
        [] => return alone(|| solve(&whole, &Expr::Var(0))).map(|s| Answer { e: s.e, k: None, sure: true }).map_err(|_| Fail::Hard),
        [x] if !others || one => alone(|| solve(&whole, x)),
        // Two circles with letters for everything
        _ => within(2, || system(&list, &asked)),
    }.map_err(why)?;
    if others && size(&s.e) > READABLE {
        return Err(Fail::Hard);
    }
    let inequality = one && super::letters::is_inequality(&whole);
    if others && !inequality && !all_fit(&s.e, None, &whole, &names, s.k.as_ref()) {
        return Err(Fail::Mistake);
    }
    Ok(Answer { e: s.e, k: s.k, sure: true })
}
/// Puts numbers in the place of the letters and looks whether all solutions are some.
fn all_fit(e: &Expr, shared: Option<&Expr>, whole: &Expr, names: &[Expr], k: Option<&Expr>) -> bool {
    match e {
        Expr::Bin('∨', a, b) => return all_fit(a, shared, whole, names, k) && all_fit(b, shared, whole, names, k),
        Expr::Cmd(Op::If, _, v) if v.len() == 2 => return all_fit(&v[1], Some(&v[0]), whole, names, k),
        // Inequalities are looked at where they are solved.
        Expr::Cmd(Op::If, ..) => return true,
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
            Expr::Bin('≡' | '≈', x, r) if names.contains(x) => test = with(&test, x, r),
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
    /// Nothing can be calculated with ∞.
    pub fn finite(self) -> Result<Answer, Fail> {
        if self.e.infinite().is_some() { Err(Fail::Undefined) } else { Ok(self) }
    }
    /// As it is written by hand
    pub fn text(&self, s: &dyn Scope) -> String {
        let t = crate::show::formula(&sets(&self.e), s);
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

/// `∅` for no solution and `ℝ` for all numbers, also as the parts of a case distinction
fn sets(e: &Expr) -> Expr {
    match e {
        Expr::Bool(b) => Expr::Letter(if *b { "ℝ" } else { "∅" }.into()),
        Expr::Cmd(Op::If, k, v) => {
            let n = v.len();
            Expr::Cmd(Op::If, *k, v.iter().enumerate().map(|(i, a)| if i % 2 == 1 || i + 1 == n { sets(a) } else { a.clone() }).collect())
        }
        e => e.clone(),
    }
}

/// Longest exact value that is shown when nobody has asked for it
pub const SHOWN: usize = 24;

/// A formula in its shortest form, as a text
#[cfg(test)]
pub fn simple(e: &Expr, s: &dyn Scope) -> String {
    recall(Op::Simplify, vec![e.clone()]).map_or("?".into(), |a| a.text(s))
}

/// Is a number without letters exactly this fraction? None if that is not known.
pub fn is_fraction(e: &Expr, q: crate::rational::Q, s: &dyn Scope) -> Option<bool> {
    let e = closed(e, s, &mut LONGEST.clone()).ok()?;
    alone(|| {
        let u = super::read::Reader::default().read(&e)?.sub(&super::form::Frac::rat(super::int::Rat::of(q)?))?;
        if super::deep::vanishes(&u) { Some(true) } else { super::read::sign_of(&u).map(|s| s == 0) }
    })
}
/// The text for an exact value `e` of a number that is shown as `v`. `Some(None)` if the decimal number says it all,
/// and None if it is not the same number, or too long to read.
pub fn exact_number(e: &Expr, v: f64, digits: usize, most: usize, s: &dyn Scope) -> Option<Option<String>> {
    let a = recall(Op::Simplify, vec![e.clone()]).ok().filter(|a| a.sure && letters(&a.e).is_empty())?;
    let w = a.e.eval(&super::check::Nobody).number()?;
    if (w - v).abs() > 1e-9 * (1e-3 + v.abs()) {
        return None;
    }
    // Everything can be seen in 0.25.
    let unit = 10f64.powi(digits as i32);
    let r = (v * unit).round();
    let said = || {
        // e⁻¹⁰⁰ − 2 is not −2, although no number of the machine lies between them.
        let q = alone(|| super::read::Reader::default().read(&a.e)?.as_rat())?;
        Some(q == Rat::whole(Int::of(r as i64)).div(&Rat::whole(Int::of(unit as i64))))
    };
    if r.abs() < 1e15 && (w * unit - r).abs() < 1e-9 && said() == Some(true) {
        return Some(None);
    }
    let t = crate::show::formula(&a.e, s);
    (t.chars().count() <= most && !t.contains('…')).then_some(Some(t))
}

/// Exact values for what the engine has found with numbers
pub mod exact {
    use super::*;

    /// Is it 0, at least on a part of the axis?
    pub fn is_flat(f: Expr) -> bool {
        let zero = |e: &Expr| *e == Expr::Num(0.0);
        match recall(Op::Simplify, vec![f]) {
            Ok(Answer { e: Expr::Cmd(Op::If, _, v), .. }) => v.chunks(2).any(|p| p.last().is_some_and(zero)),
            r => r.is_ok_and(|a| zero(&a.e)),
        }
    }
    pub fn derivative(f: &Expr, n: u32) -> Option<Expr> {
        if n == 0 { Some(f.clone()) } else { recall(Op::Derivative, vec![f.clone(), Expr::Num(f64::from(n))]).ok().filter(|a| a.sure).map(|a| a.e) }
    }
    /// F(b) − F(a). The engine has the value from its own way, so a jump of F between them cannot go unseen.
    pub fn integral(f: &Expr, a: &Expr, b: &Expr) -> Option<Expr> {
        let g = recall(Op::Antiderivative, vec![f.clone()]).ok().filter(|a| a.sure)?.e;
        let g = if let Expr::Cmd(Op::If, _, v) = g { v.get(1)?.clone() } else { g };
        let mut left = LONGEST;
        Some(bin('-', put(&g, b, &mut left).ok()?, put(&g, a, &mut left).ok()?))
    }
    /// The area between f and g, or the x-axis: the signs change only at zeros of f − g.
    pub fn area(f: &Expr, g: Option<&Expr>, ends: Option<(Expr, Expr)>) -> Option<Expr> {
        let h = match g {
            Some(g) => bin('-', f.clone(), g.clone()),
            None => f.clone(),
        };
        let range = match &ends {
            Some((a, b)) => Some((value(a)?, value(b)?)).map(|(a, b)| (a.min(b), a.max(b))),
            None => None,
        };
        let mut z = zeros(&h, range)?;
        z.sort_by(|a, b| a.0.total_cmp(&b.0));
        if let (Some((a, b)), Some((lo, hi))) = (ends, range) {
            z.retain(|p| lo < p.0 && p.0 < hi);
            let (a, b) = if value(&a)? <= value(&b)? { (a, b) } else { (b, a) };
            z.insert(0, (lo, a));
            z.push((hi, b));
        }
        let parts = z.windows(2).map(|w| Some(Expr::Fn(Func::Abs, vec![integral(&h, &w[0].1, &w[1].1)?]))).collect::<Option<Vec<_>>>()?;
        all('+', parts)
    }
    fn value(e: &Expr) -> Option<f64> {
        e.eval(&super::super::check::Nobody).number()
    }
    /// The zeros of `h` with their formulas. If there are rows of them, those in a range
    fn zeros(h: &Expr, range: Option<(f64, f64)>) -> Option<Vec<(f64, Expr)>> {
        let a = recall(Op::Solve, vec![bin('≡', h.clone(), Expr::Num(0.0))]).ok().filter(|a| a.sure)?;
        let mut todo = vec![&a.e];
        let mut out: Vec<(f64, Expr)> = vec![];
        while let Some(e) = todo.pop() {
            match e {
                Expr::Bool(false) => {}
                Expr::Bin('∨', a, b) => todo.extend([&**a, &**b]),
                Expr::Bin('≡', l, r) if **l == Expr::Var(0) => {
                    let Some(k) = &a.k else {
                        out.push((value(r)?, (**r).clone()));
                        continue;
                    };
                    let at = |n: f64| with(r, k, &Expr::Num(n));
                    let (zero, one, (lo, hi)) = (value(&at(0.0))?, value(&at(1.0))?, range?);
                    let ((a, b), step) = (((lo - zero) / (one - zero), (hi - zero) / (one - zero)), one - zero);
                    let (first, last) = (a.min(b).ceil() - 1.0, a.max(b).floor() + 1.0);
                    if step == 0.0 || last - first > 50.0 || !(last - first).is_finite() {
                        return None;
                    }
                    for n in first as i64..=last as i64 {
                        let e = at(n as f64);
                        out.push((value(&e)?, e));
                    }
                }
                _ => return None,
            }
        }
        Some(out)
    }
    /// The zero of `h` at `x`, and the value of `f` there
    pub fn point(f: &Expr, h: &Expr, x: f64) -> Option<(Expr, Expr)> {
        let far = 1e-9 * (1e-3 + x.abs());
        let mut found: Vec<Expr> = zeros(h, Some((x - far, x + far)))?.into_iter().filter(|z| (z.0 - x).abs() <= far).map(|z| z.1).collect();
        found.dedup();
        let [r] = &found[..] else { return None };
        let mut left = LONGEST;
        Some((r.clone(), put(f, r, &mut left).ok()?))
    }
}
