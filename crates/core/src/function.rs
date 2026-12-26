//! Functions of the figure: an expression with x becomes a [`Tape`] that can be evaluated with
//! proven bounds.

use std::cell::Cell;
use std::sync::{Arc, Mutex};

use crate::algebra::command::{Fail, answer};
use crate::expr::{Error, Expr, Func, Scope, err};
use crate::calculus::close_range;
use crate::formula::{MAX, Op, Tape};
use crate::graph::{Frame, Plot, Special, plot, tears};
use crate::interval::*;
use crate::limits::{Lim, Place, Point, Side, look};
use crate::ops;
use crate::rational::Q;
use crate::value::Value;

thread_local! {
    static DOUBT: Cell<bool> = const { Cell::new(false) };
    static DIGITS: Cell<usize> = const { Cell::new(2) };
}
/// Results are shown with this many decimals from now on.
pub fn set_digits(n: usize) {
    DIGITS.set(n);
}
pub fn digits() -> usize {
    DIGITS.get()
}
/// Is a number known in all digits that are shown? The last ones of the machine are never certain.
pub fn enough(v: I) -> bool {
    let shown = 0.05 * 0.1f64.powi(DIGITS.get() as i32);
    v.is_finite() && v.width() <= (1e-9 * (1.0 + v.mag())).min(shown.max(16.0 * f64::EPSILON * v.mag()))
}

/// A result that is only as good as the numbers of the machine, and not proven, says so here.
pub fn doubt(sure: bool) {
    if !sure {
        DOUBT.set(true);
    }
}
/// Runs a calculation and tells whether its result is in doubt.
pub fn with_doubt<T>(f: impl FnOnce() -> T) -> (T, bool) {
    let old = DOUBT.replace(false);
    let v = f();
    (v, DOUBT.replace(old))
}

#[derive(Debug)]
pub struct Fun {
    pub tape: Arc<Tape>,
    /// The formula with the present values of its sliders, for reading
    pub text: String,
    /// The last pictures. Dragging something else does not change them.
    plots: Mutex<Vec<(Frame, Arc<Plot>)>>,
}

impl PartialEq for Fun {
    fn eq(&self, o: &Fun) -> bool {
        (Arc::ptr_eq(&self.tape, &o.tape) || self.tape == o.tape) && self.text == o.text
    }
}

impl Fun {
    /// The function with this formula. What has no value now, like an object that is not defined
    /// at the moment, makes the function undefined.
    pub fn new(e: &Expr, s: &dyn Scope) -> Fun {
        Fun { tape: Arc::new(compile(e, s)), text: crate::show::formula(e, s), plots: Mutex::new(vec![]) }
    }
    /// The function with these steps, which nobody typed
    pub fn of(t: Tape) -> Fun {
        Fun { tape: Arc::new(t), text: String::new(), plots: Mutex::new(vec![]) }
    }
    /// The value at `x`, or the one of a derivative
    pub fn at(&self, x: f64, d: u8) -> Option<f64> {
        let (y, sure) = self.look(x, d)?;
        doubt(sure);
        Some(y)
    }
    fn look(&self, x: f64, d: u8) -> Option<(f64, bool)> {
        if !x.is_finite() {
            return None;
        }
        // The number π/2 of the machine is only close to the place that is meant.
        let (v, sure) = self.on(Point::meant(x), d)?;
        Some((v.best(), sure && enough(v)))
    }
    /// All values in a small interval, if there is one everywhere. [`Fun::on`] takes an interval for the special place in it, so that
    /// 5x + 2 is 0 close to −2/5, and e⁶⁴ (5x + 2) − x is 2/5. But the zero of this is another number.
    pub fn plain(&self, i: I) -> Option<I> {
        let j = self.tape.jet(i, 1);
        (j.def && j.der(0).is_finite()).then(|| j.der(0))
    }
    /// The same as an interval, without a look at how many digits are known
    pub fn on(&self, p: Point, d: u8) -> Option<(I, bool)> {
        let (Point { i, q }, k) = (p, usize::from(d));
        if k + 1 > MAX {
            return None;
        }
        let j = self.tape.jet(i, k + 1);
        if j.is_none() {
            return None;
        }
        if k == 0 && q.known() {
            let v = self.tape.exact(q).0;
            if v.known() {
                return Some((v.interval(), true));
            }
        }
        if !q.known() && !(j.def && usize::from(j.smooth) >= k && j.der(k).is_finite()) {
            let derived = self.derivative(d);
            if let Some(s) = tears(&derived, i.lo, i.hi, 0.0).list.first() {
                return match s.here.lim {
                    Lim::At(v) if v.is_finite() => Some((v, s.here.sure)),
                    l => {
                        // The number is meant to be the place, like π for the corner of acos(cos(x)). But if there seems
                        // to be nothing on one side, it can be rounding: tanh(23) is so close to 1 that asin(tanh(x))
                        // seems to end there.
                        let end = s.sides.iter().any(|s| s.lim == Lim::Undefined && !s.sure);
                        // And cos(arcsin(1)) · acos(cos(x)) has no corner at all, because the first factor is 0. But
                        // floor(x/π) has the same slope on both sides of a jump, and sin(x)/(x − π) of a gap.
                        // What is not known on one side does not differ from the other side. That there is no number must be proven.
                        let known = |s: &Side| s.sure && s.lim != Lim::Unknown;
                        let differs = |s: &Special| match (s.sides[0].lim, s.sides[1].lim) {
                            (Lim::At(a), Lim::At(b)) => a.and(b).is_empty(),
                            _ => s.sides.iter().all(known),
                        };
                        let own = || tears(&self.tape, i.lo, i.hi, 0.0).list.first().is_some_and(|s| differs(s) || s.here.lim == Lim::Undefined);
                        let sure = || s.here.sure || !end && (d == 0 || differs(s) || own());
                        doubt(l == Lim::Undefined && sure());
                        None
                    }
                };
            }
        }
        let v = j.der(k);
        let fine = |v: I| v.is_finite() && v.width() <= 1e-9 * (1.0 + v.mag());
        let calm = j.def && usize::from(j.smooth) >= k;
        if calm && fine(v) {
            return Some((if k == 0 { v.and(close_range(&self.tape, i).unwrap_or(v)) } else { v }, true));
        }
        let derived;
        let t = if d == 0 {
            &*self.tape
        } else {
            derived = self.derivative(d);
            &derived
        };
        let s = look(t, Place::On(p));
        match s.lim {
            Lim::Undefined => {
                doubt(s.sure);
                None
            }
            Lim::At(v) if v.is_finite() => Some((v, s.sure)),
            // It has a value, but the first digits of it are all that is known.
            _ if calm && v.is_finite() && v.width() <= 1e-3 * v.mag() => Some((v, false)),
            // Nobody knows whether it has one.
            _ => {
                doubt(false);
                None
            }
        }
    }
    pub fn derivative(&self, d: u8) -> Tape {
        if d == 0 { (*self.tape).clone() } else { Tape::new(vec![Op::X, Op::Call(self.tape.clone(), d)]) }
    }
    pub fn plot(&self, v: &Frame) -> Arc<Plot> {
        let Ok(mut list) = self.plots.lock() else { return Arc::new(plot(&self.tape, v)) };
        if let Some(i) = list.iter().position(|p| p.0 == *v) {
            return list[i].1.clone();
        }
        let p = Arc::new(plot(&self.tape, v));
        if list.len() > 2 {
            list.remove(0);
        }
        list.push((*v, p.clone()));
        p
    }
}

/// Can this be the formula of a function? Its variable is `Var(0)`.
pub fn check(e: &Expr, s: &dyn Scope) -> Result<(), Error> {
    let all = |v: &[Expr]| v.iter().try_for_each(|e| check(e, s));
    match e {
        Expr::Var(0) => Ok(()),
        Expr::Var(i) => err("unknown", ["x", "y", "z"][usize::from(*i).min(2)]),
        Expr::Deg(a) | Expr::Neg(a) | Expr::Not(a) | Expr::Call(_, _, a) => check(a, s),
        Expr::Bin(_, a, b) => {
            check(a, s)?;
            check(b, s)
        }
        Expr::Fn(Func::X | Func::Y | Func::Z, _) | Expr::Tuple(_) if e.has_vars() => err("infunction", e.show(s)),
        Expr::Fn(_, v) => all(v),
        Expr::Cmd(ops::Op::If, _, v) => all(v),
        Expr::Cmd(op, ..) if op.is_algebra() => Ok(()),
        Expr::Cmd(..) if e.has_vars() => err("infunction", e.show(s)),
        Expr::Letter(c) => err("unknown", &**c),
        _ => Ok(()),
    }
}

/// Is a formula without letters a line or a parabola after all, like `x(x-2)^2/4 - x^3/4`? A
/// polynomial of degree n is known from n + 1 values: its third differences must all be 0.
pub fn quadratic(e: &Expr, s: &dyn Scope) -> bool {
    let mut ids = vec![];
    e.deps(&mut ids);
    let Some(n) = e.degree().filter(|n| ids.is_empty() && *n <= 24) else { return false };
    let t = compile(e, s);
    let mut v: Vec<Q> = (0..=i128::from(n.max(3))).map(|x| t.exact(Q::int(x)).0).collect();
    for _ in 0..3 {
        v = v.windows(2).map(|w| w[1].sub(w[0])).collect();
    }
    v.iter().all(|q| q.known() && q.is_zero())
}

fn compile(e: &Expr, s: &dyn Scope) -> Tape {
    let mut c = Code { s, ops: vec![] };
    c.num(e);
    Tape::new(c.ops)
}

/// 1 + cos(x) = 2·cos(x/2)², 1 − sin(x) = 2·sin(π/4 − x/2)², 1 − cos(x)² = sin(x)²: such a sum only
/// touches 0, which cannot be proven from its values. The square of a wave shows it. The number in
/// front is a `Neg` if it is below 0.
fn as_square(e: &Expr) -> Option<(Expr, Expr)> {
    /// c · cos(u)ⁿ as c, whether it is a sine, u and n
    fn wave(e: &Expr) -> Option<(f64, bool, &Expr, bool)> {
        Some(match e {
            Expr::Neg(a) => {
                let (c, s, u, n) = wave(a)?;
                (-c, s, u, n)
            }
            Expr::Bin('*', a, b) => match (&**a, &**b) {
                (Expr::Num(k), w) | (w, Expr::Num(k)) => {
                    let (c, s, u, n) = wave(w)?;
                    (if c.abs() == 1.0 { c * k } else { return None }, s, u, n)
                }
                _ => return None,
            },
            Expr::Bin('^', a, b) if **b == Expr::Num(2.0) => match wave(a)? {
                (1.0, s, u, false) => (1.0, s, u, true),
                _ => return None,
            },
            Expr::Fn(f @ (Func::Sin | Func::Cos), v) => (1.0, *f == Func::Sin, v.first().filter(|u| u.has_vars())?, false),
            _ => return None,
        })
    }
    let number = |e: &Expr| match e {
        Expr::Num(k) => Some(*k),
        Expr::Neg(a) if let Expr::Num(k) = **a => Some(-k),
        _ => None,
    };
    let bin = |o: char, a: Expr, b: Expr| Expr::Bin(o, Box::new(a), Box::new(b));
    let Expr::Bin(o @ ('+' | '-'), a, b) = e else { return None };
    let minus = if *o == '-' { -1.0 } else { 1.0 };
    let (k, (c, sine, u, square)) = match (number(a), number(b)) {
        (Some(k), None) => {
            let w = wave(b)?;
            (k, (w.0 * minus, w.1, w.2, w.3))
        }
        (None, Some(k)) => (k * minus, wave(a)?),
        _ => return None,
    };
    if k == 0.0 || !k.is_finite() || c.abs() != k.abs() {
        return None;
    }
    let same = c == k;
    let f = |f: Func, u: Expr| Expr::Fn(f, vec![u]);
    let half = || match u {
        Expr::Bin('*', a, v) if **a == Expr::Num(2.0) => (**v).clone(),
        _ => bin('/', u.clone(), Expr::Num(2.0)),
    };
    let u = match (square, sine) {
        // cos² + 1 is never 0.
        (true, _) if same => return None,
        (true, _) => f(if sine { Func::Cos } else { Func::Sin }, u.clone()),
        (false, false) => f(if same { Func::Cos } else { Func::Sin }, half()),
        (false, true) => f(Func::Sin, bin(if same { '+' } else { '-' }, bin('/', Expr::Pi, Expr::Num(4.0)), half())),
    };
    let n = Expr::Num(k.abs());
    let n = if square { n } else { bin('*', Expr::Num(2.0), n) };
    Some((if k < 0.0 { Expr::Neg(Box::new(n)) } else { n }, u))
}

struct Code<'a> {
    s: &'a dyn Scope,
    ops: Vec<Op>,
}

impl Code<'_> {
    fn undef(&mut self) {
        self.ops.push(Op::Con(NONE, Q::NONE));
    }
    /// Adds a step for the values since `from`, and calculates it at once if they do not depend on x.
    fn step(&mut self, from: usize, op: Op) {
        self.ops.push(op);
        let part = &self.ops[from..];
        if part.contains(&Op::X) || part.len() > 4 {
            return;
        }
        let t = Tape::new(part.to_vec());
        let (j, q) = (t.jet(ZERO, 1), t.exact(Q::ZERO).0);
        let v = if j.is_none() {
            Op::Con(NONE, Q::NONE)
        } else if q.known() {
            Op::frac(q)
        } else if j.def {
            Op::Con(j.c[0], q)
        } else {
            return;
        };
        self.ops.truncate(from);
        self.ops.push(v);
    }
    fn two(&mut self, a: &Expr, b: &Expr, op: Op) {
        let from = self.ops.len();
        self.num(a);
        self.num(b);
        self.step(from, op);
    }
    fn one(&mut self, a: &Expr, op: Op) {
        let from = self.ops.len();
        if !a.has_vars() && self.known(a, &op) {
            return;
        }
        // √(1 + cos(x)) = √2·|cos(x/2)|
        if op == Op::Root(2)
            && let Some((k, u)) = as_square(a).filter(|s| !matches!(s.0, Expr::Neg(_)))
        {
            self.one(&k, Op::Root(2));
            self.one(&u, Op::Abs);
            return self.step(from, Op::Mul);
        }
        self.num(a);
        // √(u²) = |u|, ∛(u³) = u: without rounding, and with exact corners
        if let (Op::Root(m), Some(Op::Pow(n))) = (&op, self.ops.last())
            && n % m == 0
            && *n > 0
            && self.ops.len() > from + 1
        {
            let k = n / m;
            self.ops.pop();
            if m % 2 == 0 && k % 2 == 1 {
                self.step(from, Op::Abs);
            }
            if k > 1 {
                self.step(from, Op::Pow(k));
            }
            return;
        }
        self.step(from, op);
    }
    /// Values that are fractions although there are none on the way: sin 30°, tan(π/4), ln e, √2²
    fn known(&mut self, a: &Expr, op: &Op) -> bool {
        let q = match op {
            Op::Sin | Op::Cos | Op::Tan => {
                let Some(t) = self.turns(a) else { return false };
                let k = |parts: i128, n: i128| {
                    let k = t.mul(Q::int(parts));
                    k.is_whole().then(|| k.n.rem_euclid(n))
                };
                let sin = |k: i128| match k % 12 {
                    0 | 6 => Q::ZERO,
                    1 | 5 => Q::frac(1, 2),
                    3 => Q::ONE,
                    7 | 11 => Q::frac(-1, 2),
                    9 => Q::int(-1),
                    _ => Q::NONE,
                };
                match op {
                    Op::Sin => k(6, 12).map_or(Q::NONE, sin),
                    Op::Cos => k(6, 12).map_or(Q::NONE, |k| sin(k + 3)),
                    _ => match k(4, 4) {
                        Some(2) => {
                            self.undef();
                            return true;
                        }
                        Some(k) => Q::int([0, 1, 0, -1][k as usize]),
                        None => Q::NONE,
                    },
                }
            }
            Op::Ln if *a == Expr::E => Q::ONE,
            Op::Pow(n) => {
                let (m, u) = match a {
                    Expr::Fn(Func::Sqrt, v) => (2, v.first()),
                    Expr::Fn(Func::Cbrt, v) => (3, v.first()),
                    Expr::Bin('^', u, e) if **e == Expr::Num(0.5) => (2, Some(&**u)),
                    _ => return false,
                };
                let q = u.map_or(Q::NONE, |u| self.fraction(u));
                if n % m == 0 && (m == 3 || q.sign() >= 0) { q.pow(n / m) } else { Q::NONE }
            }
            _ => return false,
        };
        if q.known() {
            self.ops.push(Op::frac(q));
        }
        q.known()
    }
    /// A number without letters, if it is a fraction
    fn fraction(&mut self, e: &Expr) -> Q {
        if e.has_vars() {
            return Q::NONE;
        }
        let from = self.ops.len();
        self.num(e);
        let q = self.con(from).map_or(Q::NONE, |c| c.1);
        self.ops.truncate(from);
        q
    }
    /// An angle as a multiple of π, if it is written as one
    fn turns(&mut self, e: &Expr) -> Option<Q> {
        let q = match e {
            Expr::Pi => Q::ONE,
            Expr::Deg(a) => self.fraction(a).div(Q::int(180)),
            Expr::Neg(a) => self.turns(a)?.neg(),
            Expr::Bin('+', a, b) => self.turns(a)?.add(self.turns(b)?),
            Expr::Bin('-', a, b) => self.turns(a)?.sub(self.turns(b)?),
            Expr::Bin('/', a, b) => self.turns(a)?.div(self.fraction(b)),
            Expr::Bin('*', a, b) => match self.turns(b) {
                Some(t) => t.mul(self.fraction(a)),
                None => self.turns(a)?.mul(self.fraction(b)),
            },
            _ => return None,
        };
        q.known().then_some(q)
    }
    /// The number that stands alone since `from`
    fn con(&self, from: usize) -> Option<(I, Q)> {
        match self.ops[from..] {
            [Op::Con(i, q)] => Some((i, q)),
            _ => None,
        }
    }
    fn number(&mut self, v: Option<f64>) {
        match v.filter(|v| v.is_finite()) {
            Some(v) => self.ops.push(Op::meant(v, 0.0)),
            None => self.undef(),
        }
    }
    fn num(&mut self, e: &Expr) {
        let from = self.ops.len();
        match e {
            // 0.30000000000000004 as it was typed, and not the number of the machine that is closest to it
            Expr::Num(v) if v.is_finite() && Q::typed(*v, 15).is_none() && let Some(r) = crate::algebra::read::decimal(*v) => self.ops.push(Op::Con(r.interval(), r.q())),
            Expr::Num(v) => self.ops.push(Op::num(*v)),
            Expr::Big(r) => self.ops.push(Op::Con(r.interval(), r.q())),
            Expr::Near(v) => self.ops.push(Op::measured(*v, 0.0)),
            Expr::Deg(a) => {
                self.num(a);
                self.ops.push(Op::Con(PI_I.div(I::at(180.0)), Q::NONE));
                self.step(from, Op::Mul);
            }
            Expr::Pi => self.ops.push(Op::Con(PI_I, Q::NONE)),
            Expr::E => self.ops.push(Op::Con(E_I, Q::NONE)),
            Expr::Var(0) => self.ops.push(Op::X),
            Expr::Neg(a) => self.one(a, Op::Neg),
            Expr::Bin('+' | '-', ..) if let Some((k, u)) = as_square(e) => {
                self.num(&k);
                self.one(&u, Op::Pow(2));
                self.step(from, Op::Mul);
            }
            Expr::Bin('+', a, b) => self.two(a, b, Op::Add),
            // The same twice gives 0, but only where it has a value.
            Expr::Bin('-', a, b) if a == b => self.two(a, &Expr::Num(0.0), Op::Mul),
            Expr::Bin('-', a, b) => self.two(a, b, Op::Sub),
            Expr::Bin('*', a, b) if a == b => self.one(a, Op::Pow(2)),
            Expr::Bin('*', a, b) => self.two(a, b, Op::Mul),
            Expr::Bin('/', a, b) if a == b && a.has_vars() => {
                self.num(a);
                self.ops.extend([Op::num(0.0), Op::Equal, Op::Not, Op::num(1.0), Op::If(1, false)]);
            }
            // |u| / u and u / |u| are the sign of u, but have no value at 0.
            Expr::Bin('/', a, b) if a.has_vars() && (a.is_abs_of(b) || b.is_abs_of(a)) => {
                let u = if a.is_abs_of(b) { b } else { a };
                self.num(u);
                self.ops.extend([Op::num(0.0), Op::Equal, Op::Not]);
                self.one(u, Op::Sign);
                self.ops.push(Op::If(1, false));
            }
            Expr::Bin('/', a, b) => self.two(a, b, Op::Div),
            Expr::Bin('^', a, b) => self.power(a, b),
            Expr::Fn(f, v) => self.func(*f, v, e),
            Expr::Call(i, d, a) => {
                let Some(f) = crate::study::function(self.s.value(*i)) else { return self.undef() };
                if **a == Expr::Var(0) && *d == 0 {
                    return self.ops.extend_from_slice(&f.tape.ops);
                }
                let f = Op::Call(f.tape.clone(), *d);
                self.one(a, f);
            }
            Expr::Cmd(ops::Op::If, _, v) => {
                if !e.has_vars() {
                    // Without letters it is one of the pieces.
                    let mut piece = None;
                    for p in v.chunks(2) {
                        match p {
                            [c, a] => match self.decided(c) {
                                Some(true) => piece = Some(a),
                                Some(false) => continue,
                                None => break,
                            },
                            _ => piece = p.first(),
                        }
                        break;
                    }
                    if let Some(a) = piece {
                        return self.num(a);
                    }
                }
                for p in v.chunks(2) {
                    if let [c, a] = p {
                        self.test(c);
                        self.num(a);
                    } else {
                        self.num(&p[0]);
                    }
                }
                self.ops.push(Op::If((v.len() / 2).min(255) as u8, v.len() % 2 == 1));
            }
            Expr::Cmd(op, ops::Kind::Num, v) if op.is_algebra() => match answer(*op, v, self.s) {
                Ok(a) if a.e.infinite().is_some() => {
                    doubt(a.sure);
                    self.undef();
                }
                Ok(a) => {
                    doubt(a.sure);
                    // (x + a)¹² has the same values as its 13 terms, but they are found sooner and more exactly.
                    let typed = *op == ops::Op::Expand && v.len() == 1 && v[0].degree().is_some_and(|n| n > 3);
                    self.num(if typed { &v[0] } else { &a.e });
                }
                Err(why) => {
                    doubt(why == Fail::Undefined);
                    self.undef();
                }
            },
            Expr::Ref(i) if let Value::Function(f) = self.s.value(*i) => self.ops.extend_from_slice(&f.tape.ops),
            _ if e.has_vars() => self.undef(),
            Expr::Ref(i) if self.s.is_typed(*i) => self.number(e.eval(self.s).number()),
            _ => match e.eval(self.s).number().filter(|v| v.is_finite()) {
                Some(v) => self.ops.push(Op::measured(v, 0.0)),
                None => self.undef(),
            },
        }
    }
    fn power(&mut self, a: &Expr, b: &Expr) {
        let from = self.ops.len();
        if *a == Expr::E {
            if self.undone(Func::Exp, b) {
                return;
            }
            return self.one(b, Op::Exp);
        }
        self.num(b);
        let Some((i, q)) = self.con(from) else {
            // The base comes first.
            self.ops.truncate(from);
            self.num(a);
            let zero = self.con(from).is_some_and(|c| c.1.is_zero());
            self.ops.truncate(from);
            if zero {
                // 0^b is 0 for b > 0 and has no value otherwise.
                self.ops.push(Op::num(0.0));
                self.num(b);
                return self.ops.extend([Op::Less, Op::num(0.0), Op::If(1, false)]);
            }
            return self.two(a, b, Op::Power);
        };
        self.ops.truncate(from);
        // π − 1 − (π − 3) is 2, so that numbers below 0 have such a power, too.
        let whole = Q::int(i.mid().round().clamp(-1e6, 1e6) as i128);
        let near = !q.known() && !whole.interval().and(i).is_empty();
        let same = if near { crate::algebra::command::is_fraction(b, whole, self.s) } else { Some(false) };
        doubt(same.is_some());
        let q = if same == Some(true) { whole } else { q };
        if q.is_whole() && q.n.abs() <= 1_000_000 {
            let n = q.n.unsigned_abs() as u32;
            if q.n < 0 {
                self.ops.push(Op::num(1.0));
                self.one(a, Op::Pow(n));
                return self.step(from, Op::Div);
            }
            return self.one(a, Op::Pow(n));
        }
        if i.is_empty() {
            return self.undef();
        }
        if q == Q::frac(1, 2) {
            return self.one(a, Op::Root(2));
        }
        self.one(a, Op::Real(i, q));
    }
    fn func(&mut self, f: Func, v: &[Expr], e: &Expr) {
        let from = self.ops.len();
        let (Some(a), b) = (v.first(), v.get(1)) else { return self.undef() };
        if self.undone(f, a) {
            return;
        }
        let op = match f {
            Func::Sqrt => Op::Root(2),
            Func::Cbrt => Op::Root(3),
            Func::Sin => Op::Sin,
            Func::Cos => Op::Cos,
            Func::Tan => Op::Tan,
            Func::Asin => Op::Asin,
            Func::Acos => Op::Acos,
            Func::Atan => Op::Atan,
            Func::Sinh => Op::Sinh,
            Func::Cosh => Op::Cosh,
            Func::Tanh => Op::Tanh,
            Func::Abs => Op::Abs,
            Func::Floor => Op::Floor,
            Func::Ceil => Op::Ceil,
            Func::Round => Op::Round,
            Func::Sign => Op::Sign,
            Func::Ln => Op::Ln,
            Func::Log => Op::Log10,
            Func::Exp => Op::Exp,
            Func::Min | Func::Max => {
                let Some(b) = b else { return self.undef() };
                if a == b {
                    return self.num(a);
                }
                return self.two(a, b, if f == Func::Min { Op::Min } else { Op::Max });
            }
            Func::Root => {
                let Some(b) = b else { return self.undef() };
                self.num(a);
                let n = self.con(from).map(|c| c.1).filter(|q| q.is_whole() && (1..=i128::from(i32::MAX)).contains(&q.n));
                self.ops.truncate(from);
                return match n {
                    Some(n) if n.n == 1 => self.num(b),
                    Some(n) => self.one(b, Op::Root(n.n as u32)),
                    None => self.undef(),
                };
            }
            // log(b, x) = ln x / ln b
            Func::LogB => {
                let Some(b) = b else { return self.undef() };
                let q = self.fraction(b).log(self.fraction(a));
                if q.known() {
                    return self.ops.push(Op::frac(q));
                }
                self.num(a);
                let base = self.con(from);
                self.ops.truncate(from);
                if base.is_some_and(|b| b.1 == Q::int(10)) {
                    return self.one(b, Op::Log10);
                }
                self.one(b, Op::Ln);
                self.one(a, Op::Ln);
                return self.step(from, Op::Div);
            }
            Func::Cot => {
                self.one(a, Op::Cos);
                self.one(a, Op::Sin);
                return self.step(from, Op::Div);
            }
            Func::Sec | Func::Csc => {
                self.ops.push(Op::num(1.0));
                self.one(a, if f == Func::Sec { Op::Cos } else { Op::Sin });
                return self.step(from, Op::Div);
            }
            // Coordinates of a point
            Func::X | Func::Y | Func::Z => return if e.has_vars() { self.undef() } else { self.number(e.eval(self.s).number()) },
        };
        self.one(a, op);
    }
    /// `cos(acos(u))` and others are `u` itself wherever they have a value: exactly, without any rounding.
    fn undone(&mut self, f: Func, a: &Expr) -> bool {
        let (g, u) = match a {
            Expr::Fn(g, v) if let [u] = &v[..] => (*g, u),
            Expr::Bin('^', e, u) if **e == Expr::E => (Func::Exp, &**u),
            _ => return false,
        };
        if !u.has_vars() {
            let q = self.fraction(u);
            let same = match (f, g) {
                (Func::Tan, Func::Atan) | (Func::Ln, Func::Exp) => q.known(),
                (Func::Exp, Func::Ln) => q.sign() > 0,
                (Func::Cos, Func::Acos) | (Func::Sin, Func::Asin) => q.known() && q.n.abs() <= q.d,
                _ => false,
            };
            if same {
                self.ops.push(Op::frac(q));
            }
            return same;
        }
        match (f, g) {
            (Func::Tan, Func::Atan) | (Func::Ln, Func::Exp) => {
                self.num(u);
                return true;
            }
            // 0 < u
            (Func::Exp, Func::Ln) => {
                self.ops.push(Op::num(0.0));
                self.num(u);
                self.ops.push(Op::Less);
            }
            // Not 1 < |u|
            (Func::Cos, Func::Acos) | (Func::Sin, Func::Asin) => {
                self.ops.push(Op::num(1.0));
                self.one(u, Op::Abs);
                self.ops.extend([Op::Less, Op::Not]);
            }
            _ => return false,
        }
        self.num(u);
        self.ops.push(Op::If(1, false));
        true
    }
    /// Is a condition without letters surely true, or surely false?
    fn decided(&mut self, c: &Expr) -> Option<bool> {
        let from = self.ops.len();
        self.test(c);
        self.ops.extend([Op::num(1.0), Op::num(0.0), Op::If(1, true)]);
        let q = Tape::new(self.ops.split_off(from)).exact(Q::ZERO).0;
        q.known().then(|| q == Q::ONE)
    }
    fn test(&mut self, e: &Expr) {
        // A condition that is always true or always false. Its numbers differ, so it is not mistaken
        // for one that changes.
        let fixed = |c: &mut Self, b: bool| c.ops.extend([Op::num(if b { 0.0 } else { 2.0 }), Op::num(1.0), Op::Less]);
        match e {
            Expr::Not(a) => {
                self.test(a);
                self.ops.push(Op::Not);
            }
            Expr::Bin(op @ ('∧' | '∨'), a, b) => {
                self.test(a);
                self.test(b);
                self.ops.push(if *op == '∧' { Op::And } else { Op::Or });
            }
            Expr::Bin(op @ ('<' | '>' | '≤' | '≥' | '≡' | '≠'), a, b) if e.has_vars() => {
                let (a, b) = if matches!(op, '>' | '≥') { (b, a) } else { (a, b) };
                for e in [a, b] {
                    self.num(e);
                }
                self.ops.push(match op {
                    '<' | '>' => Op::Less,
                    '≤' | '≥' => Op::LessEq,
                    _ => Op::Equal,
                });
                if *op == '≠' {
                    self.ops.push(Op::Not);
                }
            }
            // Without letters: the same with the present numbers
            _ => match e.eval(self.s) {
                Value::Bool(b) => fixed(self, b),
                // Without a value of the condition there is none at all.
                _ => {
                    self.undef();
                    self.ops.extend([Op::num(0.0), Op::Equal]);
                }
            },
        }
    }
}
