//! Expressions and the command language: `Circle(A, 2r + 1)`, `(1, 2)`, `x^2 + y^2 = 4`.

use std::sync::Arc;

use crate::algebra::check::letters;
use crate::algebra::command::{Fail, answer, number};
use crate::algebra::int::{Int, Rat};
use crate::function::{Fun, check, doubt};
use crate::math::*;
use crate::ops::{Kind, Op, Out, cmd_name, eval, find_cmd, out_kind, wants_index};
use crate::value::*;

pub type Id = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Func {
    Sqrt, Sin, Cos, Tan, Asin, Acos, Atan, Abs, Floor, Ceil, Round, Ln, Log, Exp, Min, Max, X, Y, Z,
    Cbrt, Root, LogB, Cot, Sec, Csc, Sinh, Cosh, Tanh, Sign,
}

const FUNCS: &[(&str, Func, usize)] = &[
    ("sqrt", Func::Sqrt, 1), ("sin", Func::Sin, 1), ("cos", Func::Cos, 1), ("tan", Func::Tan, 1),
    ("asin", Func::Asin, 1), ("acos", Func::Acos, 1), ("atan", Func::Atan, 1), ("abs", Func::Abs, 1),
    ("floor", Func::Floor, 1), ("ceil", Func::Ceil, 1), ("round", Func::Round, 1), ("ln", Func::Ln, 1),
    ("log", Func::Log, 1), ("exp", Func::Exp, 1), ("min", Func::Min, 2), ("max", Func::Max, 2),
    ("x", Func::X, 1), ("y", Func::Y, 1), ("z", Func::Z, 1),
    ("cbrt", Func::Cbrt, 1), ("root", Func::Root, 2), ("log", Func::LogB, 2), ("cot", Func::Cot, 1), ("sec", Func::Sec, 1), ("csc", Func::Csc, 1),
    ("sinh", Func::Sinh, 1), ("cosh", Func::Cosh, 1), ("tanh", Func::Tanh, 1), ("sign", Func::Sign, 1),
];

impl Func {
    pub fn name(self) -> &'static str {
        FUNCS.iter().find(|x| x.1 == self).map_or("", |x| x.0)
    }
}

/// Other names that are understood
const SAME: &[(&str, &str)] = &[
    ("arcsin", "asin"), ("arccos", "acos"), ("arctan", "atan"), ("lg", "log"), ("tg", "tan"), ("arctg", "atan"), ("cotg", "cot"), ("ctg", "cot"), ("cosec", "csc"), ("sgn", "sign"), ("sh", "sinh"),
    ("ch", "cosh"), ("th", "tanh"),
];

/// Functions that other programs know. asinh(x) is not a·sinh(x), not even with a number a.
pub const FOREIGN: &[&str] = &[
    "asinh", "acosh", "atanh", "arsinh", "arcosh", "artanh", "arcsinh", "arccosh", "arctanh", "acot", "asec", "acsc", "arccot", "arcsec", "arccsc", "arcctg", "arccotg",
    "coth", "sech", "csch", "cosech", "acoth", "asech", "acsch", "arcoth", "arsech", "arcsch", "cth", "arsh", "arch", "arth", "arcth", "versin", "ld", "lb",
];

/// Would `name(x)` be something else than the function with this name?
pub fn callable(name: &str) -> bool {
    let name = without_primes(name).0;
    func_name(name).is_some() || crate::ops::is_cmd(name)
}

pub(crate) fn func_name(n: &str) -> Option<&'static str> {
    let n = SAME.iter().find(|a| a.0 == n).map_or(n, |a| a.1);
    FUNCS.iter().find(|f| f.0 == n).map(|f| f.0)
}

/// Would somebody read a function or π in these letters, like ln in l·n?
pub fn has_name_inside(letters: &str) -> bool {
    FUNCS.iter().map(|f| f.0).chain(SAME.iter().map(|f| f.0)).chain(["pi"]).any(|f| f.len() > 1 && letters.contains(f))
}

/// Names that objects cannot have. The functions after `z` came later: files may use their names.
pub fn reserved(name: &str) -> bool {
    matches!(name, "true" | "false" | "pi" | "π" | "e" | "x" | "y" | "z" | "xy" | "yz" | "xz") || FUNCS[..19].iter().any(|f| f.0 == name)
}

/// The highest derivative that can be written
const PRIMES: usize = 9;

/// `f''` is `f` and 2.
pub fn without_primes(name: &str) -> (&str, usize) {
    let base = name.trim_end_matches('\'');
    (base, name.len() - base.len())
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Num(f64),
    Deg(Box<Expr>),
    Pi,
    E,
    Ref(Id),
    /// Coordinates `x`, `y`, `z` in an equation. The first one is also the variable of a function.
    Var(u8),
    Neg(Box<Expr>),
    Bool(bool),
    Not(Box<Expr>),
    /// `+ - * / ^`, comparisons `< > ≤ ≥ ≡ ≠` (`≡` is written `==`) and `∧ ∨`
    Bin(char, Box<Expr>, Box<Expr>),
    Fn(Func, Vec<Expr>),
    Tuple(Vec<Expr>),
    Cmd(Op, Kind, Vec<Expr>),
    /// The value of a function or of its nth derivative
    Call(Id, u8, Box<Expr>),
    /// An expression in x that stands for a function, as in `Root(x^2 - 2)`
    Lambda(Box<Expr>),
    /// A letter without a value, as in `Expand((a + b)^2)`
    Letter(Arc<str>),
    /// A number with more digits than those of the machine have
    Big(Arc<Rat>),
    /// A number that is known only as one of the machine, like a measured length
    Near(f64),
}

/// A message for the user: a key for translation and a detail.
#[derive(Clone, Debug, PartialEq)]
pub struct Error {
    pub key: &'static str,
    pub detail: String,
}

pub fn err<T>(key: &'static str, detail: impl Into<String>) -> Result<T, Error> {
    Err(Error { key, detail: detail.into() })
}

/// Access to the objects an expression can refer to.
pub trait Scope {
    fn lookup(&self, name: &str) -> Option<Id>;
    fn kind(&self, id: Id) -> Kind;
    fn value(&self, id: Id) -> &Value;
    fn name(&self, id: Id) -> &str;
    /// The letter of the variable
    fn var(&self) -> &str {
        "x"
    }
    /// The letter of the variable of another function
    fn var_of(&self, _: Id) -> &str {
        "x"
    }
    /// Decimals of values
    fn digits(&self) -> usize {
        2
    }
    /// The object as a formula without other objects in it, which are looked up in `top`. `left` counts how much
    /// can still be written.
    fn exact(&self, id: Id, _top: &dyn Scope, _left: &mut usize) -> Result<Expr, Fail> {
        number(self.value(id))
    }
    /// The equation of a line, a circle or another conic
    fn equation(&self, _: Id, _top: &dyn Scope, _left: &mut usize) -> Result<Expr, Fail> {
        Err(Fail::Hard)
    }
    /// Is it a number that was typed, and not one that was calculated or measured?
    fn is_typed(&self, _: Id) -> bool {
        false
    }
    /// Is the other object needed for this one?
    fn uses(&self, id: Id, other: Id) -> bool {
        id == other
    }
    /// Is a number needed for it that is looked for at the moment?
    fn is_open(&self, _: Id) -> bool {
        false
    }
}

/// The same objects, but some names are letters without a meaning.
pub struct Without<'a>(pub &'a dyn Scope, pub &'a [String]);

impl Scope for Without<'_> {
    fn lookup(&self, name: &str) -> Option<Id> {
        self.0.lookup(name).filter(|_| !self.1.iter().any(|n| n == name))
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
    fn var_of(&self, id: Id) -> &str {
        self.0.var_of(id)
    }
    fn digits(&self) -> usize {
        self.0.digits()
    }
    fn exact(&self, id: Id, top: &dyn Scope, left: &mut usize) -> Result<Expr, Fail> {
        self.0.exact(id, top, left)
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
        self.0.is_open(id)
    }
}

/// The same objects, seen from a function with another variable
pub struct Within<'a>(pub &'a dyn Scope, pub &'a str);

impl Scope for Within<'_> {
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
        self.1
    }
    fn var_of(&self, id: Id) -> &str {
        self.0.var_of(id)
    }
    fn digits(&self) -> usize {
        self.0.digits()
    }
    fn exact(&self, id: Id, top: &dyn Scope, left: &mut usize) -> Result<Expr, Fail> {
        self.0.exact(id, top, left)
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
        self.0.is_open(id)
    }
}

impl Expr {
    pub fn deps(&self, out: &mut Vec<Id>) {
        match self {
            Expr::Ref(i) => {
                if !out.contains(i) {
                    out.push(*i);
                }
            }
            Expr::Call(i, _, a) => {
                Expr::Ref(*i).deps(out);
                a.deps(out);
            }
            Expr::Deg(a) | Expr::Neg(a) | Expr::Not(a) | Expr::Lambda(a) => a.deps(out),
            Expr::Bin(_, a, b) => {
                a.deps(out);
                b.deps(out);
            }
            Expr::Fn(_, v) | Expr::Tuple(v) | Expr::Cmd(_, _, v) => v.iter().for_each(|e| e.deps(out)),
            _ => {}
        }
    }

    /// Calls `f` with every command in it.
    pub fn commands(&self, f: &mut impl FnMut(Op, &[Expr])) {
        match self {
            Expr::Call(_, _, a) | Expr::Deg(a) | Expr::Neg(a) | Expr::Not(a) | Expr::Lambda(a) => a.commands(f),
            Expr::Bin(_, a, b) => {
                a.commands(f);
                b.commands(f);
            }
            Expr::Fn(_, v) | Expr::Tuple(v) => v.iter().for_each(|e| e.commands(f)),
            Expr::Cmd(op, _, v) => {
                v.iter().for_each(|e| e.commands(f));
                f(*op, v);
            }
            _ => {}
        }
    }
    /// Calls `f` with every derivative `f'(…)` in it: the object, and which derivative.
    pub fn derivatives(&self, f: &mut impl FnMut(Id, u8)) {
        match self {
            Expr::Call(i, d, a) => {
                if *d > 0 {
                    f(*i, *d);
                }
                a.derivatives(f);
            }
            Expr::Deg(a) | Expr::Neg(a) | Expr::Not(a) | Expr::Lambda(a) => a.derivatives(f),
            Expr::Bin(_, a, b) => {
                a.derivatives(f);
                b.derivatives(f);
            }
            Expr::Fn(_, v) | Expr::Tuple(v) | Expr::Cmd(_, _, v) => v.iter().for_each(|e| e.derivatives(f)),
            _ => {}
        }
    }

    /// Replaces the objects it refers to.
    pub fn rename(&mut self, f: &impl Fn(Id) -> Id) {
        match self {
            Expr::Ref(i) => *i = f(*i),
            Expr::Call(i, _, a) => {
                *i = f(*i);
                a.rename(f);
            }
            Expr::Deg(a) | Expr::Neg(a) | Expr::Not(a) | Expr::Lambda(a) => a.rename(f),
            Expr::Bin(_, a, b) => {
                a.rename(f);
                b.rename(f);
            }
            Expr::Fn(_, v) | Expr::Tuple(v) | Expr::Cmd(_, _, v) => v.iter_mut().for_each(|e| e.rename(f)),
            _ => {}
        }
    }

    /// 1 for ∞ and −1 for −∞, which stand only where x goes to in a limit, and for the limit itself
    pub fn infinite(&self) -> Option<i32> {
        match self {
            Expr::Num(v) if v.is_infinite() => Some(if *v > 0.0 { 1 } else { -1 }),
            _ => None,
        }
    }
    /// Is this `|u|`?
    pub fn is_abs_of(&self, u: &Expr) -> bool {
        matches!(self, Expr::Fn(Func::Abs, v) if v.first() == Some(u))
    }
    pub fn has_vars(&self) -> bool {
        match self {
            Expr::Var(_) => true,
            Expr::Deg(a) | Expr::Neg(a) | Expr::Not(a) | Expr::Call(_, _, a) => a.has_vars(),
            Expr::Bin(_, a, b) => a.has_vars() || b.has_vars(),
            // The solutions of an equation in x are no function of x.
            Expr::Cmd(_, Kind::Formula, _) => false,
            // The antiderivative of 3 is 3x.
            Expr::Cmd(Op::Antiderivative, ..) => true,
            Expr::Cmd(op, _, v) if op.is_limit() => free_vars(v).any(|_| true),
            Expr::Fn(_, v) | Expr::Tuple(v) | Expr::Cmd(_, _, v) => v.iter().any(Expr::has_vars),
            _ => false,
        }
    }
    /// Does it use x and neither y nor z?
    pub fn only_x(&self) -> bool {
        self.has_vars() && !self.has_other_vars()
    }
    fn has_other_vars(&self) -> bool {
        match self {
            Expr::Var(i) => *i > 0,
            Expr::Deg(a) | Expr::Neg(a) | Expr::Not(a) | Expr::Call(_, _, a) => a.has_other_vars(),
            Expr::Bin(_, a, b) => a.has_other_vars() || b.has_other_vars(),
            Expr::Cmd(_, Kind::Formula, _) => false,
            Expr::Cmd(op, _, v) if op.is_limit() => free_vars(v).any(|e| e != Expr::Var(0)),
            Expr::Fn(_, v) | Expr::Tuple(v) | Expr::Cmd(_, _, v) => v.iter().any(Expr::has_other_vars),
            _ => false,
        }
    }
    /// The degree if it is written as a polynomial, whatever the sliders are now
    pub fn degree(&self) -> Option<u32> {
        match self {
            e if !e.has_vars() => Some(0),
            Expr::Var(_) => Some(1),
            Expr::Neg(a) => a.degree(),
            Expr::Bin('+' | '-', a, b) => Some(a.degree()?.max(b.degree()?)),
            Expr::Bin('*', a, b) => Some(a.degree()? + b.degree()?),
            Expr::Bin('/', a, b) if !b.has_vars() => a.degree(),
            Expr::Bin('^', a, b) => match **b {
                Expr::Num(n) if n.fract() == 0.0 && (0.0..=1000.0).contains(&n) => Some(a.degree()?.saturating_mul(n as u32)),
                _ => None,
            },
            _ => None,
        }
    }

    /// Picks solution 1 for commands that were written without a solution index.
    pub fn first_solution(&mut self, s: &dyn Scope) {
        match self {
            Expr::Deg(a) | Expr::Neg(a) | Expr::Not(a) | Expr::Call(_, _, a) | Expr::Lambda(a) => a.first_solution(s),
            Expr::Bin(_, a, b) => {
                a.first_solution(s);
                b.first_solution(s);
            }
            Expr::Fn(_, v) | Expr::Tuple(v) => v.iter_mut().for_each(|e| e.first_solution(s)),
            Expr::Cmd(op, _, v) => {
                v.iter_mut().for_each(|e| e.first_solution(s));
                let kinds: Option<Vec<Kind>> = v.iter().map(|e| e.kind(s).ok()).collect();
                if kinds.is_some_and(|k| wants_index(*op, &k)) {
                    v.push(Expr::Num(1.0));
                }
            }
            _ => {}
        }
    }

    /// Kind of the result, or an error for things like `A * B` with points.
    pub fn kind(&self, s: &dyn Scope) -> Result<Kind, Error> {
        use Kind as K;
        let vecs = |k: K| matches!(k, K::Point | K::Vector);
        let nums = |k: K| matches!(k, K::Num | K::Angle);
        Ok(match self {
            Expr::Num(_) | Expr::Pi | Expr::E | Expr::Var(_) | Expr::Letter(_) | Expr::Big(_) | Expr::Near(_) => K::Num,
            Expr::Deg(_) => K::Angle,
            Expr::Bool(_) => K::Bool,
            Expr::Not(a) => match a.kind(s)? {
                k @ (K::Bool | K::Formula) => k,
                k => return err("type", format!("! {}", k.name())),
            },
            Expr::Ref(i) => s.kind(*i),
            Expr::Lambda(_) => K::Function,
            Expr::Call(_, _, a) => match a.kind(s)? {
                K::Formula => K::Formula,
                k if nums(k) => K::Num,
                k => return err("type", k.name()),
            },
            Expr::Neg(a) => match a.kind(s)? {
                k if vecs(k) || nums(k) || k == K::Formula => k,
                k => return err("type", k.name()),
            },
            Expr::Bin(op, a, b) => {
                let (x, y) = (a.kind(s)?, b.kind(s)?);
                match op {
                    // What has a formula in it is one.
                    _ if [(x, y), (y, x)].iter().any(|p| p.0 == K::Formula && (nums(p.1) || matches!(p.1, K::Formula | K::Bool))) => K::Formula,
                    '∧' | '∨' if x == K::Bool && y == K::Bool => K::Bool,
                    '<' | '>' | '≤' | '≥' | '≡' | '≠' if nums(x) && nums(y) => {
                        // `α > 30` instead of `α > 30°` would compare with 30 radians. In a function like
                        // `If(atan(x) > 1, …)`, these are numbers.
                        for (k, e) in [(x, b), (y, a)] {
                            if let (K::Angle, Expr::Num(v)) = (k, &**e)
                                && *v != 0.0
                                && !self.has_vars()
                            {
                                return err("type", format!("{} {} {}?", x.name(), shown_op(*op), if k == x { format!("{v}°") } else { y.name().into() }));
                            }
                        }
                        K::Bool
                    }
                    '≡' | '≠' if vecs(x) && x == y || x == K::Bool && y == K::Bool => K::Bool,
                    '<' | '>' | '≤' | '≥' | '≡' | '≠' | '∧' | '∨' => return err("type", format!("{} {} {}", x.name(), shown_op(*op), y.name())),
                    '+' | '-' if x == K::Point && y == K::Point && *op == '-' => K::Vector,
                    '+' | '-' if vecs(x) && vecs(y) => {
                        if x == K::Point || y == K::Point { K::Point } else { K::Vector }
                    }
                    '*' if vecs(x) && nums(y) => x,
                    '*' if nums(x) && vecs(y) => y,
                    '/' if vecs(x) && nums(y) => x,
                    '+' | '-' if x == K::Angle && y == K::Angle => K::Angle,
                    '*' | '/' if x == K::Angle && y == K::Num => K::Angle,
                    '*' if x == K::Num && y == K::Angle => K::Angle,
                    _ if nums(x) && nums(y) => K::Num,
                    _ => return err("type", format!("{} {op} {}", x.name(), y.name())),
                }
            }
            Expr::Fn(f, v) => {
                let mut formula = false;
                for a in v {
                    let k = a.kind(s)?;
                    let ok = match f {
                        Func::X | Func::Y | Func::Z => vecs(k),
                        _ => nums(k) || k == K::Formula,
                    };
                    if !ok {
                        return err("type", k.name());
                    }
                    formula |= k == K::Formula;
                }
                match f {
                    _ if formula => K::Formula,
                    Func::Asin | Func::Acos | Func::Atan => K::Angle,
                    _ => K::Num,
                }
            }
            Expr::Tuple(v) => {
                for a in v {
                    let k = a.kind(s)?;
                    if !nums(k) {
                        return err("type", k.name());
                    }
                }
                K::Point
            }
            Expr::Cmd(_, k, _) => *k,
        })
    }

    pub fn eval(&self, s: &dyn Scope) -> Value {
        self.calc(s, ORIGIN).filter(Value::is_finite).unwrap_or(Value::Undef)
    }

    fn calc(&self, s: &dyn Scope, at: V3) -> Option<Value> {
        let num = |e: &Expr| match e.calc(s, at)? {
            Value::Num(n) => Some(n.v),
            Value::Angle(a) => Some(a.v),
            _ => None,
        };
        let ang = |v: f64| Some(Value::Num(Num { v, unit: Unit::Angle, at: None }));
        let n = |v: f64| Some(Value::num(v));
        match self {
            Expr::Num(v) => n(*v),
            Expr::Deg(e) => ang(num(e)? * PI / 180.0),
            Expr::Pi => n(PI),
            Expr::E => n(std::f64::consts::E),
            Expr::Var(i) => n([at.x, at.y, at.z][*i as usize]),
            Expr::Letter(_) => None,
            Expr::Big(r) => n(r.interval().mid()),
            Expr::Near(v) => n(*v),
            Expr::Bool(b) => Some(Value::Bool(*b)),
            Expr::Not(a) => match a.calc(s, at)? {
                Value::Bool(b) => Some(Value::Bool(!b)),
                _ => None,
            },
            Expr::Ref(i) => match s.value(*i) {
                Value::Undef => None,
                Value::Area(a) => n(a.v),
                v => Some(v.clone()),
            },
            Expr::Lambda(a) => Some(Value::Function(Arc::new(Fun::new(a, s)))),
            Expr::Call(i, d, a) => n(crate::study::function(s.value(*i))?.at(num(a)?, *d)?),
            Expr::Neg(a) => match a.calc(s, at)? {
                Value::Num(k) => Some(Value::Num(Num { v: -k.v, at: None, ..k })),
                Value::Angle(k) => ang(-k.v),
                Value::Point(p) => Some(Value::Point(-p)),
                Value::Vector { at, v } => Some(Value::Vector { at, v: -v }),
                _ => None,
            },
            Expr::Bin(op @ ('∧' | '∨'), a, b) => {
                let side = |e: &Expr| if let Some(Value::Bool(b)) = e.calc(s, at) { Some(b) } else { None };
                // One side can be enough: `false ∧ ?` is false.
                let strong = *op == '∨';
                match (side(a), side(b)) {
                    (Some(x), _) | (_, Some(x)) if x == strong => Some(Value::Bool(strong)),
                    (Some(_), Some(_)) => Some(Value::Bool(!strong)),
                    _ => None,
                }
            }
            Expr::Bin(op @ ('<' | '>' | '≤' | '≥' | '≡' | '≠'), a, b) => {
                let (x, y) = (a.calc(s, at)?, b.calc(s, at)?);
                let real = |v: &Value| match v {
                    Value::Num(n) => Some(n.v),
                    Value::Angle(a) => Some(a.v),
                    _ => None,
                };
                // √−1 is neither smaller nor larger than 2.
                if [&x, &y].iter().any(|v| real(v).is_some_and(f64::is_nan)) {
                    return None;
                }
                // Rounding errors do not count: 0.1 + 0.2 is 0.3.
                let same = |x: f64, y: f64| (x - y).abs() <= 1e-10 * x.abs().max(y.abs()).max(1.0);
                let place = |v: &Value| match v {
                    Value::Point(p) => Some(*p),
                    Value::Vector { v, .. } => Some(*v),
                    _ => None,
                };
                let (order, eq) = if let (Some(x), Some(y)) = (real(&x), real(&y)) {
                    (x < y, same(x, y))
                } else if let (Some(p), Some(q)) = (place(&x), place(&y)) {
                    (false, same(p.x, q.x) && same(p.y, q.y) && same(p.z, q.z))
                } else if let (Value::Bool(x), Value::Bool(y)) = (&x, &y) {
                    (false, x == y)
                } else {
                    return None;
                };
                Some(Value::Bool(match op {
                    '<' => order && !eq,
                    '>' => !order && !eq,
                    '≤' => order || eq,
                    '≥' => !order || eq,
                    '≡' => eq,
                    _ => !eq,
                }))
            }
            Expr::Bin(op, a, b) => {
                enum T { N(f64, bool), V(V3, bool) }
                let split = |v: Value| match v {
                    Value::Num(k) => Some(T::N(k.v, k.unit == Unit::Angle)),
                    Value::Angle(k) => Some(T::N(k.v, true)),
                    Value::Point(p) => Some(T::V(p, true)),
                    Value::Vector { v, .. } => Some(T::V(v, false)),
                    _ => None,
                };
                let vec = |p: V3, is_pt: bool| {
                    Some(if is_pt { Value::Point(p) } else { Value::Vector { at: ORIGIN, v: p } })
                };
                match (split(a.calc(s, at)?)?, split(b.calc(s, at)?)?) {
                    (T::N(x, xa), T::N(y, ya)) => {
                        let v = match op {
                            '+' => x + y,
                            '-' => x - y,
                            '*' => x * y,
                            '/' => x / y,
                            // Integer powers stay exact, also for negative bases.
                            _ if y.fract() == 0.0 && y.abs() < 1024.0 => x.powi(y as i32),
                            _ => x.powf(y),
                        };
                        let is_angle = match op {
                            '+' | '-' => xa && ya,
                            '*' => xa != ya,
                            '/' => xa && !ya,
                            _ => false,
                        };
                        if is_angle { ang(v) } else { n(v) }
                    }
                    (T::V(p, a), T::V(q, b)) => match op {
                        '+' => vec(p + q, a || b),
                        '-' if a && b => Some(Value::Vector { at: q, v: p - q }),
                        '-' => vec(p - q, a || b),
                        _ => None,
                    },
                    (T::V(p, a), T::N(k, _)) => match op {
                        '*' => vec(p * k, a),
                        '/' if k != 0.0 => vec(p * (1.0 / k), a),
                        _ => None,
                    },
                    (T::N(k, _), T::V(p, a)) if *op == '*' => vec(p * k, a),
                    _ => None,
                }
            }
            Expr::Fn(f, v) => {
                if matches!(f, Func::X | Func::Y | Func::Z) {
                    let p = match v.first()?.calc(s, at)? {
                        Value::Point(p) => p,
                        Value::Vector { v, .. } => v,
                        _ => return None,
                    };
                    return n(match f {
                        Func::X => p.x,
                        Func::Y => p.y,
                        _ => p.z,
                    });
                }
                let x = num(v.first()?)?;
                match f {
                    Func::Sqrt => n(x.sqrt()),
                    Func::Sin => n(sin_cos(x).0),
                    Func::Cos => n(sin_cos(x).1),
                    Func::Tan => {
                        let (s, c) = sin_cos(x);
                        n(s / c)
                    }
                    Func::Asin => ang(x.asin()),
                    Func::Acos => ang(x.acos()),
                    Func::Atan => ang(x.atan()),
                    Func::Abs => n(x.abs()),
                    Func::Floor => n(x.floor()),
                    Func::Ceil => n(x.ceil()),
                    Func::Round => n(x.round()),
                    Func::Ln => n(x.ln()),
                    Func::Log => n(x.log10()),
                    Func::Exp => n(x.exp()),
                    Func::Min => n(x.min(num(v.get(1)?)?)),
                    Func::Max => n(x.max(num(v.get(1)?)?)),
                    Func::Cbrt => n(x.cbrt()),
                    // root(n, x)
                    Func::Root => {
                        let (k, x) = (x, num(v.get(1)?)?);
                        let odd = k.fract() == 0.0 && k % 2.0 != 0.0;
                        if k < 1.0 || k.fract() != 0.0 {
                            return None;
                        }
                        let r = if x < 0.0 && odd { -(-x).powf(1.0 / k) } else { x.powf(1.0 / k) };
                        // 8^(1/3) is 2.
                        n(if r.round().powi(k as i32) == x { r.round() } else { r })
                    }
                    // log(base, x)
                    Func::LogB => {
                        let y = num(v.get(1)?)?;
                        let r = y.ln() / x.ln();
                        n(if r.abs() < 1000.0 && x.powi(r.round() as i32) == y { r.round() } else { r })
                    }
                    Func::Cot => {
                        let (s, c) = sin_cos(x);
                        n(c / s)
                    }
                    Func::Sec => n(1.0 / sin_cos(x).1),
                    Func::Csc => n(1.0 / sin_cos(x).0),
                    Func::Sinh => n(x.sinh()),
                    Func::Cosh => n(x.cosh()),
                    Func::Tanh => n(x.tanh()),
                    Func::Sign => n(if x == 0.0 { 0.0 } else { x.signum() }),
                    Func::X | Func::Y | Func::Z => None,
                }
            }
            Expr::Tuple(v) => {
                let z = match v.get(2) {
                    Some(e) => num(e)?,
                    None => 0.0,
                };
                Some(Value::Point(v3(num(&v[0])?, num(v.get(1)?)?, z)))
            }
            Expr::Cmd(op, k, v) if op.is_algebra() => {
                let a = answer(*op, v, s).map_err(|f| doubt(f == Fail::Undefined)).ok()?;
                doubt(a.sure);
                if *k != Kind::Formula && a.e.infinite().is_some() {
                    return None;
                }
                if *k == Kind::Formula { a.value(*k, s) } else { a.e.calc(s, at) }
            }
            Expr::Cmd(Op::Study, _, v) => crate::table::study(v, s).ok(),
            Expr::Cmd(op, _, v) => {
                let a: Vec<Value> = v.iter().map(|e| e.calc(s, at).unwrap_or(Value::Undef)).collect();
                Some(match eval(*op, &a, [0.0; 3]) {
                    Value::Area(a) => Value::num(a.v),
                    v => v,
                })
            }
        }
    }

    /// Solves `self = 0` for lines, planes, conics and spheres.
    pub fn solve(&self, s: &dyn Scope) -> Value {
        self.solve_inner(s).filter(Value::is_finite).unwrap_or(Value::Undef)
    }

    fn solve_inner(&self, s: &dyn Scope) -> Option<Value> {
        let f = |p: V3| match self.calc(s, p)? {
            Value::Num(n) if n.v.is_finite() => Some(n.v),
            Value::Angle(a) => Some(a.v),
            _ => None,
        };
        // The unit of length comes from the equation, so that huge, tiny and far curves keep
        // their precision.
        let q = Quadratic::sample(&f, ORIGIN, 1.0)?;
        let (sq, lin) = (q.square(), q.lin.iter().fold(0.0f64, |m, v| m.max(v.abs())));
        let unit = if sq > 1e-14 * lin.max(q.c.abs()) { (q.c.abs() / sq).sqrt().max(lin / sq) } else { q.c.abs() / lin };
        let h = whole_unit(unit);
        let q = Quadratic::sample(&f, ORIGIN, h)?;
        let size = q.size();
        if !q.fits(&f, ORIGIN, h, size)? {
            return None;
        }
        let zero = |v: f64| v.abs() <= 1e-12 * size;
        let flat = zero(q.lin[2]) && zero(q.sq[2]) && zero(q.xz) && zero(q.yz);
        if zero(q.square()) {
            let n = v3(q.lin[0], q.lin[1], if flat { 0.0 } else { q.lin[2] });
            let p = n * (-q.c / n.dot(n) * h);
            return if flat {
                Some(Value::Line(Line { p, d: v3(n.y, -n.x, 0.0).unit()?, ext: Extent::Line }))
            } else {
                Some(Value::Plane(Plane { p, n: canonical(n.unit()?) }))
            };
        }
        let same = zero(q.sq[0] - q.sq[1]) && zero(q.xy);
        let center = if flat {
            let det = 4.0 * q.sq[0] * q.sq[1] - q.xy * q.xy;
            let k = 1.0 / det;
            (det.abs() > 1e-9 * q.square().powi(2)).then(|| {
                v3((q.xy * q.lin[1] - 2.0 * q.sq[1] * q.lin[0]) * k, (q.xy * q.lin[0] - 2.0 * q.sq[0] * q.lin[1]) * k, 0.0)
            })
        } else if same && zero(q.sq[0] - q.sq[2]) && zero(q.xz) && zero(q.yz) {
            Some(v3(q.lin[0], q.lin[1], q.lin[2]) * (-0.5 / q.sq[0]))
        } else {
            return None;
        };
        let Some(center) = center else {
            let c = crate::geo::conic_from([q.sq[0], q.xy, q.sq[1], q.lin[0], q.lin[1], q.c])?;
            return Some(Value::Conic(Conic { c: c.c * h, a: c.a * h, b: c.b * h, ..c }));
        };
        // Around the centre the constant is the only other number: no digits cancel out.
        let o = center * h;
        let k = f(o)?;
        if k.abs() <= 1e-13 * size {
            return None; // a pair of lines or a single point
        }
        if !flat {
            let r2 = -k / q.sq[0];
            return (r2 > 0.0).then(|| Value::Sphere { c: o, r: r2.sqrt() * h });
        }
        if same {
            let r2 = -k / q.sq[0];
            return (r2 > 0.0).then(|| Value::Conic(Conic::circle(o, r2.sqrt() * h, Z)));
        }
        let u = (k.abs() / q.square()).sqrt();
        let g = u * u / k.abs();
        let c = crate::geo::conic_from([q.sq[0] * g, q.xy * g, q.sq[1] * g, 0.0, 0.0, k.signum()])?;
        Some(Value::Conic(Conic { c: o, a: c.a * u * h, b: c.b * u * h, ..c }))
    }

    pub fn show(&self, s: &dyn Scope) -> String {
        self.text(s).0
    }

    /// Text and binding strength.
    fn text(&self, s: &dyn Scope) -> (String, u8) {
        let wrap = |e: &Expr, min: u8| {
            let (t, p) = e.text(s);
            if p < min { format!("({t})") } else { t }
        };
        let list = |v: &[Expr]| v.iter().map(|e| e.show(s)).collect::<Vec<_>>().join(", ");
        match self {
            Expr::Num(v) => (show_num(*v), if *v < 0.0 { 4 } else { 9 }),
            Expr::Deg(e) => (format!("{}°", wrap(e, 9)), 8),
            Expr::Pi => ("pi".into(), 9),
            Expr::E => ("e".into(), 9),
            Expr::Var(0) => (s.var().into(), 9),
            Expr::Var(i) => (["x", "y", "z"][*i as usize].into(), 9),
            Expr::Ref(i) => (s.name(*i).into(), 9),
            Expr::Lambda(e) => (e.show(s), 0),
            Expr::Letter(c) => (c.to_string(), 9),
            Expr::Big(r) if let Some(t) = r.decimal() => (t, if r.sign() < 0 { 4 } else { 9 }),
            Expr::Big(r) => (format!("{} / {}", r.n, r.d), 5),
            Expr::Near(v) => (show_num(*v), if *v < 0.0 { 4 } else { 9 }),
            Expr::Call(i, d, e) => (format!("{}{}({})", s.name(*i), "'".repeat(*d as usize), e.show(s)), 9),
            Expr::Neg(e) => (format!("-{}", wrap(e, 6)), 4),
            Expr::Bool(b) => (b.to_string(), 9),
            Expr::Not(e) => (format!("!{}", wrap(e, 9)), 9),
            Expr::Bin(op, a, b) => match op {
                '∨' => (format!("{} || {}", wrap(a, 1), wrap(b, 2)), 1),
                // `0 < x && x < 2` is easier to read as `0 < x < 2`.
                '∧' if let (Expr::Bin(o, x, m), Expr::Bin(p, n, y)) = (&**a, &**b)
                    && m == n
                    && [['<', '≤'], ['>', '≥']].iter().any(|k| k.contains(o) && k.contains(p)) =>
                {
                    (format!("{} {} {} {} {}", wrap(x, 4), shown_op(*o), wrap(m, 4), shown_op(*p), wrap(y, 4)), 3)
                }
                '∧' => (format!("{} && {}", wrap(a, 2), wrap(b, 3)), 2),
                '<' | '>' | '≤' | '≥' | '≡' | '≠' => (format!("{} {} {}", wrap(a, 4), shown_op(*op), wrap(b, 4)), 3),
                '+' => (format!("{} + {}", wrap(a, 4), wrap(b, 5)), 4),
                '-' => (format!("{} - {}", wrap(a, 4), wrap(b, 5)), 4),
                '*' => (format!("{} * {}", wrap(a, 5), wrap(b, 6)), 5),
                '/' => (format!("{} / {}", wrap(a, 5), wrap(b, 6)), 5),
                _ => (format!("{}^{}", wrap(a, 8), wrap(b, 7)), 7),
            },
            Expr::Fn(f, v) => {
                (format!("{}({})", f.name(), list(v)), 9)
            }
            Expr::Tuple(v) => (format!("({})", list(v)), 9),
            Expr::Cmd(op, _, v) => (show_cmd(*op, v, s), 9),
        }
    }
}

/// How a comparison is written.
fn shown_op(op: char) -> &'static str {
    match op {
        '<' => "<",
        '>' => ">",
        '≤' => "<=",
        '≥' => ">=",
        '≡' => "==",
        '≠' => "!=",
        '∧' => "&&",
        _ => "||",
    }
}

/// A sign as it was typed
fn sign(c: char) -> String {
    if matches!(c, '≤' | '≥' | '≡' | '≠' | '∧' | '∨') { shown_op(c).into() } else { c.into() }
}

pub fn show_cmd(op: Op, args: &[Expr], s: &dyn Scope) -> String {
    if args.is_empty() {
        return cmd_name(op, &[]).into();
    }
    let kinds: Vec<Kind> = args.iter().map(|a| a.kind(s).unwrap_or(Kind::Num)).collect();
    let args = args.iter().map(|e| e.show(s)).collect::<Vec<_>>().join(", ");
    // An equation has one sign only.
    let args = if op == Op::Solve { args.replace(" == ", " = ") } else { args };
    let name = cmd_name(op, &kinds);
    // `solve(…)` where a number of an older file is called `Solve`
    let taken = |n: &str| crate::ops::is_later(n) && s.lookup(n).is_some();
    if !taken(name) {
        return format!("{name}({args})");
    }
    let other = |k: u32| name.chars().enumerate().map(|(i, c)| if k >> i & 1 == 1 { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }).collect::<String>();
    format!("{}({args})", (0..1 << name.len()).map(other).find(|n| !taken(n)).unwrap_or(name.into()))
}

/// A power of two near `v`, which scales without rounding.
fn whole_unit(v: f64) -> f64 {
    if v.is_normal() { 2f64.powi(v.log2().round().clamp(-200.0, 200.0) as i32) } else { 1.0 }
}

/// `c + lin·p + sq·p² + xy x y + …`
struct Quadratic {
    c: f64,
    lin: [f64; 3],
    sq: [f64; 3],
    xy: f64,
    xz: f64,
    yz: f64,
}

impl Quadratic {
    /// The polynomial of degree two through ten samples at the distance `h` from `o`,
    /// in units of `h`.
    fn sample(f: &dyn Fn(V3) -> Option<f64>, o: V3, h: f64) -> Option<Quadratic> {
        let at = |p: V3| f(o + p * h);
        let c = at(ORIGIN)?;
        let e = [X, Y, Z];
        let (mut lin, mut sq) = ([0.0; 3], [0.0; 3]);
        for i in 0..3 {
            let (p, m) = (at(e[i])?, at(-e[i])?);
            (lin[i], sq[i]) = ((p - m) / 2.0, (p + m) / 2.0 - c);
        }
        let mix = |i: usize, j: usize| -> Option<f64> {
            Some((at(e[i] + e[j])? - at(e[i] - e[j])? - at(e[j] - e[i])? + at(-(e[i] + e[j]))?) / 4.0)
        };
        Some(Quadratic { c, lin, sq, xy: mix(0, 1)?, xz: mix(0, 2)?, yz: mix(1, 2)? })
    }
    /// Largest coefficient of the second degree
    fn square(&self) -> f64 {
        self.sq.iter().chain(&[self.xy, self.xz, self.yz]).fold(0.0, |m, v| m.max(v.abs()))
    }
    fn size(&self) -> f64 {
        self.lin.iter().chain(&[self.c]).fold(self.square(), |m, v| m.max(v.abs()))
    }
    /// Is the function really a polynomial of this kind?
    fn fits(&self, f: &dyn Fn(V3) -> Option<f64>, o: V3, h: f64, size: f64) -> Option<bool> {
        for p in [v3(2.0, -3.0, 1.5), v3(-1.7, 0.6, 2.9)] {
            let q = self.c + self.lin[0] * p.x + self.lin[1] * p.y + self.lin[2] * p.z
                + self.sq[0] * p.x * p.x + self.sq[1] * p.y * p.y + self.sq[2] * p.z * p.z
                + self.xy * p.x * p.y + self.xz * p.x * p.z + self.yz * p.y * p.z;
            if (q - f(o + p * h)?).abs() > 1e-7 * size {
                return Some(false);
            }
        }
        Some(true)
    }
}

/// Shortest text that reads back as the same number.
pub fn show_num(v: f64) -> String {
    if v.is_infinite() {
        return if v > 0.0 { "∞" } else { "-∞" }.into();
    }
    let v = if v == 0.0 { 0.0 } else { v };
    format!("{v}")
}

/// The number that was typed, if the one of the machine is another one: 9007199254740993 would be 9007199254740992.
fn all_digits(t: &str, v: f64) -> Result<Option<Rat>, ()> {
    let (m, e) = t.split_once(['e', 'E']).map_or((t, Ok(0)), |(m, e)| (m, e.parse::<i64>()));
    let (a, b) = m.split_once('.').unwrap_or((m, ""));
    let digits = [a, b].concat();
    let digits = digits.trim_start_matches('0');
    // Every number with 15 digits is another one for the machine.
    if digits.is_empty() || v.is_normal() && digits.trim_end_matches('0').len() <= 15 {
        return Ok(None);
    }
    let e = e.map_err(|_| ())?.checked_sub(b.len() as i64).filter(|e| e.abs() <= 1000 && digits.len() <= 1000).ok_or(())?;
    let (n, p) = (Int::parse(digits).ok_or(())?, Int::of(10).pow(e.unsigned_abs() as u32));
    let r = if e < 0 { Rat::new(n, p) } else { Rat::whole(n.mul(&p)) };
    Ok((crate::algebra::read::decimal(v).as_ref() != Some(&r)).then_some(r))
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    /// A number with more digits than those of the machine have
    Big(Arc<Rat>),
    Name(String),
    Str(String),
    Sym(char),
    End,
}

/// Where a comma may be a decimal one, see [`with_points`]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Commas {
    /// Not in a pair of numbers, which is a point, unless it is what a function gets or has a power: `ln(0,5)`, `(0,5)^2`
    Numbers,
    /// Also in `(0,5)x`. This makes sense only where a formula is expected and no point.
    Pairs,
    /// Also between the arguments of commands: `Circle(A, 1,5)`
    Commands,
}

/// In this order
pub const COMMAS: [Commas; 3] = [Commas::Numbers, Commas::Pairs, Commas::Commands];

/// `0,5x` for people who write 0.5 with a comma. Only for text that cannot be read as it is: `(0,5)` is a point.
/// A comma between two digits without a blank is taken as a decimal one, all others separate things.
pub fn with_points(src: &str, s: &dyn Scope, which: Commas) -> Option<String> {
    let c: Vec<char> = src.chars().collect();
    let mut text = false;
    // For every open bracket: do commas between digits separate things in it?
    let mut lists: Vec<bool> = vec![];
    let out: String = (0..c.len())
        .map(|i| {
            text ^= matches!(c[i], '"' | '“' | '”');
            match c[i] {
                '(' | '{' | '[' if !text => {
                    let blank = c[..i].iter().rev().take_while(|c| **c == ' ').count();
                    let name: Vec<char> = c[..i - blank].iter().rev().take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '\'')).copied().collect();
                    let name: String = name.into_iter().rev().collect();
                    // `max(1, 2,3)` is most likely the maximum of three numbers.
                    let several = FUNCS.iter().any(|f| f.0 == name && f.2 > 1);
                    let command = which < Commas::Commands && crate::ops::is_cmd(&name);
                    let n = c[i..].iter().position(|c| *c == ')').unwrap_or(0);
                    let numbers = n > 0 && c[i + 1..i + n].iter().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | ' ' | '-' | '+' | '−'));
                    let called = name.chars().next().is_some_and(char::is_alphabetic) && s.lookup(&name).is_none_or(|i| matches!(s.kind(i), Kind::Function | Kind::Line | Kind::Conic));
                    let power = c[(i + n + 1).min(c.len())..].iter().find(|c| **c != ' ').is_some_and(|&c| c == '^' || raised(c).is_some());
                    lists.push(several || command || which != Commas::Pairs && numbers && !called && !power);
                }
                ')' | '}' | ']' if !text => drop(lists.pop()),
                _ => {}
            }
            if c[i] == ',' && !text && lists.last() != Some(&true) && between(&c, i) && !pointed(&c, i) { '.' } else { c[i] }
        })
        .collect();
    (out != src).then_some(out)
}
/// Is there a digit on both sides?
fn between(c: &[char], i: usize) -> bool {
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    i > 0 && digit(i - 1) && digit(i + 1)
}
/// The dot in `1.5,2` shows that this comma is none.
fn pointed(c: &[char], i: usize) -> bool {
    let number = |c: &&char| c.is_ascii_digit() || **c == '.';
    c[..i].iter().rev().take_while(number).chain(c[i + 1..].iter().take_while(number)).any(|c| *c == '.')
}

/// Where a semicolon separates things, a comma is a decimal one: `(1,5; 2)` and `Circle((0; 0); 2,5)`.
fn semicolons(c: &mut [char]) -> Result<(), Error> {
    // For every open bracket: where it begins, its commas, and whether there is a semicolon in it
    let mut open: Vec<(usize, Vec<usize>, bool)> = vec![];
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '"' => {
                i += 1;
                while i < c.len() && c[i] != '"' {
                    i += 1 + usize::from(c[i] == '\\');
                }
            }
            '(' | '{' | '[' => open.push((i, vec![], false)),
            ';' => open.last_mut().into_iter().for_each(|o| o.2 = true),
            ',' => open.last_mut().into_iter().for_each(|o| o.1.push(i)),
            ')' | '}' | ']' => {
                for k in open.pop().filter(|o| o.2).map(|o| o.1).unwrap_or_default() {
                    let far = |d: Option<&char>| d.is_some_and(char::is_ascii_digit);
                    if between(c, k) && !pointed(c, k) {
                        c[k] = '.';
                    } else if far(c[..k].iter().rev().find(|c| **c != ' ')) && far(c[k + 1..].iter().find(|c| **c != ' ')) {
                        // `(1, 5; 2)`
                        let numbers = |c: &char| c.is_ascii_digit() || matches!(c, '.' | ' ' | ',');
                        let from = k - c[..k].iter().rev().take_while(|c| numbers(c)).count();
                        let to = k + 1 + c[k + 1..].iter().take_while(|c| numbers(c)).count();
                        return err("unclear", c[from..to].iter().collect::<String>().trim());
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    Ok(())
}

fn lex(src: &str) -> Result<Vec<Tok>, Error> {
    // Signs that keyboards of phones write instead of ' and "
    let mut c: Vec<char> = Vec::with_capacity(src.len());
    let mut chars = src.chars();
    let mut last = None;
    while let Some(ch) = chars.next() {
        let last = last.replace(ch).filter(|l| ('₀'..='₉').contains(l));
        if last.is_some() && ch.is_alphanumeric() && !('₀'..='₉').contains(&ch) {
            c.push(' '); // `log₂x`
        }
        match ch {
            '"' | '“' | '”' => {
                // A text stays as it is.
                c.push('"');
                while let Some(t) = chars.next() {
                    if t == '"' || ch != '"' && t == '”' {
                        c.push('"');
                        break;
                    }
                    c.push(t);
                    if t == '\\' {
                        c.extend(chars.next());
                    }
                }
            }
            '′' | '’' | '‘' | '´' => c.push('\''),
            '″' => c.extend(['\'', '\'']),
            // `log₂(x)` and `A₁`
            '₀'..='₉' => {
                if last.is_none() {
                    c.push('_');
                }
                c.extend(char::from_digit(ch as u32 - '₀' as u32, 10));
            }
            _ => c.push(ch),
        }
    }
    semicolons(&mut c)?;
    let mut out = vec![];
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch.is_ascii_digit() || ch == '.' && c.get(i + 1).is_some_and(char::is_ascii_digit) {
            let s = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                i += 1;
            }
            // 1e-9, but not the constant in "2e"
            if i < c.len() && matches!(c[i], 'e' | 'E') {
                let k = i + 1 + usize::from(matches!(c.get(i + 1), Some('+' | '-')));
                if c.get(k).is_some_and(char::is_ascii_digit) {
                    // `2e+1` is 2·e + 1 in a lesson and 20 on a calculator. The numbers that programs print this way are
                    // very small or very large, like 1e-7 and 1e+21.
                    let n = c[k..].iter().take_while(|c| c.is_ascii_digit()).fold(0.0, |n, c| n * 10.0 + f64::from(*c as u32 - 48));
                    if c[i] == 'e' && k > i + 1 && n < if c[i + 1] == '-' { 7.0 } else { 21.0 } {
                        let (a, b): (String, String) = (c[s..i].iter().collect(), c[k..].iter().take_while(|c| c.is_ascii_digit()).collect());
                        return err("unclear", format!("{a}e{0}{b}\u{1f}{a}e {0} {b}  /  {a}E{0}{b}", c[i + 1]));
                    }
                    i = k;
                    while i < c.len() && c[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            let t: String = c[s..i].iter().collect();
            match t.parse::<f64>() {
                Ok(v) if v.is_finite() => out.push(match all_digits(&t, v) {
                    Ok(None) => Tok::Num(v),
                    Ok(Some(r)) => Tok::Big(Arc::new(r)),
                    Err(()) => return err("syntax", t),
                }),
                _ => return err("syntax", t),
            }
        } else if let Some(n) = name_len(&c[i..]) {
            out.push(Tok::Name(c[i..i + n].iter().filter(|c| !matches!(c, '{' | '}')).collect()));
            i += n;
        } else if ch == '"' {
            let mut s = String::new();
            i += 1;
            loop {
                match c.get(i) {
                    None => return err("syntax", "\""),
                    Some('"') => break,
                    Some('\\') if i + 1 < c.len() => {
                        i += 1;
                        s.push(if c[i] == 'n' { '\n' } else { c[i] });
                    }
                    Some(&x) => s.push(x),
                }
                i += 1;
            }
            i += 1;
            out.push(Tok::Str(s));
        } else if ch == '_' && matches!(out.last(), Some(Tok::Name(n)) if n.eq_ignore_ascii_case("lim")) {
            // lim_{x→0}
            i += 1;
        } else if let Some((_, sym)) = [("->", '→'), ("<=", '≤'), (">=", '≥'), ("==", '≡'), ("!=", '≠'), ("<>", '≠'), ("&&", '∧'), ("||", '∨'), ("**", '^')]
            .iter()
            .find(|(t, _)| t.chars().eq(c[i..].iter().copied().take(2)))
        {
            out.push(Tok::Sym(*sym));
            i += 2;
        } else {
            out.push(Tok::Sym(match ch {
                '−' | '–' | '—' => '-',
                '×' | '·' | '⋅' => '*',
                '÷' => '/',
                _ if raised(ch).is_some() || ch == '⁻' => {
                    let minus = ch == '⁻';
                    i += usize::from(minus);
                    let mut n = 0.0;
                    let from = i;
                    while let Some(d) = c.get(i).copied().and_then(raised) {
                        n = n * 10.0 + f64::from(d);
                        i += 1;
                    }
                    if minus && i == from {
                        // lim(x→2⁻)
                        out.push(Tok::Sym('⁻'));
                        continue;
                    }
                    if i == from || n > 1e6 {
                        return err("syntax", ch);
                    }
                    out.extend([Tok::Sym('^'), Tok::Num(if minus { -n } else { n })]);
                    continue;
                }
                '|' | '√' | '∛' => ch,
                '+' | '-' | '*' | '/' | '^' | '(' | ')' | '{' | '}' | ',' | ';' | '=' | ':' | '°' => ch,
                '<' | '>' | '≤' | '≥' | '≠' | '∧' | '∨' | '!' => ch,
                '¬' => '!',
                '→' | '∞' | '⁺' => ch,
                _ => return err("syntax", ch),
            }));
            i += 1;
        }
    }
    out.push(Tok::End);
    Ok(out)
}

/// Digits such as in `x³`
fn raised(c: char) -> Option<u32> {
    "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|d| d == c).map(|i| i as u32)
}

/// Length of the object name at the start: a letter, then letters, digits, primes and
/// one subscript such as `_12` or `_{12}`.
fn name_len(c: &[char]) -> Option<usize> {
    if !c.first()?.is_alphabetic() {
        return None;
    }
    let mut i = 1;
    while i < c.len() && (c[i].is_alphanumeric() && raised(c[i]).is_none()) {
        i += 1;
    }
    if c.get(i) == Some(&'_') {
        if c.get(i + 1) == Some(&'{') {
            let end = c[i..].iter().position(|&x| x == '}')?;
            if end > 2 && c[i + 2..i + end].iter().all(|x| x.is_alphanumeric()) {
                i += end + 1;
            }
        } else if c.get(i + 1).is_some_and(|x| x.is_alphanumeric()) {
            i += 2;
            while i < c.len() && c[i].is_alphanumeric() && raised(c[i]).is_none() {
                i += 1;
            }
        }
    }
    while c.get(i) == Some(&'\'') {
        i += 1;
    }
    Some(i)
}

/// `A_{12}` and `A_12` are the same name. Objects carry it without braces.
pub fn plain_name(s: &str) -> String {
    s.trim().replace(['{', '}'], "")
}

pub fn valid_name(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    c.len() <= 40 && name_len(&c) == Some(c.len()) && !reserved(s)
}

/// What a line of input means.
#[derive(Debug)]
pub enum Stmt {
    /// `left = right` or a single expression, moved to one side when it is an equation
    Expr(Expr),
    Equation(Expr, Expr),
    /// The letter of the variable and the formula
    Function(String, Expr),
    Text(String),
}

struct Parser<'a> {
    t: Vec<Tok>,
    i: usize,
    s: &'a dyn Scope,
    /// Open brackets
    depth: usize,
    /// Height of the expression that was read last. Expressions are walked recursively, so
    /// a long chain such as `1 + 1 + …` must have an end as well.
    high: usize,
    /// The variable of the function that is read. Without one, x, y and z are coordinates.
    var: Option<String>,
    /// Open `|`
    bars: usize,
    /// A letter without a meaning that could become a slider
    missing: Option<String>,
    /// In the conditions of `If(x = 1, 2, x)`, a single `=` compares.
    equal: bool,
    /// Were there semicolons between the things in the bracket that was read last?
    semicolon: bool,
    /// Inside of a command for algebra, letters without a meaning stay letters. These do even if they have one:
    /// the unknowns of an equation.
    free: Option<Vec<String>>,
}

const HIGHEST: usize = 400;

/// Parses `[name =|:] definition` or `name(x) = formula`.
pub fn parse(src: &str, s: &dyn Scope) -> Result<(Option<String>, Stmt), Error> {
    parse_as(src, s, None)
}

/// The same. With a variable it is the formula of a function, even if it is only a number.
pub fn parse_as(src: &str, s: &dyn Scope, var: Option<&str>) -> Result<(Option<String>, Stmt), Error> {
    parser(src, s, var)?.stmt(src)
}

fn parser<'a>(src: &str, s: &'a dyn Scope, var: Option<&str>) -> Result<Parser<'a>, Error> {
    if src.len() > 100_000 {
        return err("syntax", "too long");
    }
    let mut t = lex(src)?;
    // In `E - a^2`, where E is a formula with letters, a is one of them. In `E = a^2` it is not.
    let formula = |t: &Tok| matches!(t, Tok::Name(n) if s.lookup(n).is_some_and(|i| s.kind(i) == Kind::Formula));
    // `x > 0 and x < 3`
    for t in t.iter_mut().skip(1) {
        let Tok::Name(n) = t else { continue };
        let sign = match &n[..] {
            "and" | "và" => '∧',
            "or" | "hoặc" => '∨',
            _ => continue,
        };
        if s.lookup(n).is_none() {
            *t = Tok::Sym(sign);
        }
    }
    as_limits(&mut t, s)?;
    let own = matches!(t.get(1), Some(Tok::Sym('=' | ':')));
    let free = t.iter().skip(own.into()).any(formula).then(Vec::new);
    Ok(Parser { t, i: 0, s, depth: 0, high: 0, var: var.map(String::from), bars: 0, missing: None, equal: false, semicolon: false, free })
}

/// The place behind the bracket that begins at `i`
fn closed_at(t: &[Tok], i: usize) -> Option<usize> {
    let mut depth = 0;
    for (k, t) in t.iter().enumerate().skip(i) {
        depth += match t {
            Tok::Sym('(' | '{') => 1,
            Tok::Sym(')' | '}') => -1,
            _ => 0,
        };
        if depth == 0 {
            return Some(k + 1);
        }
    }
    None
}
/// `lim(x→0) sin(x)/x`, `lim_{x→0} …` and `lim x→0 …` become `Limit(sin(x)/x, x, 0)`. What stands behind it, up to the end
/// of the bracket, belongs to it: whether the 1 of `lim(x→0) f(x) + 1` is in the limit or not makes no difference.
fn as_limits(t: &mut Vec<Tok>, s: &dyn Scope) -> Result<(), Error> {
    let arrow = Tok::Sym('→');
    while let Some(i) = t.iter().rposition(|t| matches!(t, Tok::Name(n) if n.eq_ignore_ascii_case("lim") || n.to_lowercase().starts_with("lim_"))) {
        let Tok::Name(name) = &t[i] else { break };
        if s.lookup(name).is_some() && !t[i + 1..].contains(&arrow) {
            break;
        }
        let name = name.clone();
        let bad = || err("syntax", "lim");
        // What stands under it, and where the formula starts
        let (var, from, to, body) = match (&t[i + 1], t.get(i + 2)) {
            // lim_x→0
            (a, _) if *a == arrow && name.len() > 4 => {
                let end = place_end(t, i + 2)?;
                (Tok::Name(name[4..].into()), i + 2, end, end)
            }
            (Tok::Name(x), Some(a)) if *a == arrow => {
                let end = place_end(t, i + 3)?;
                (Tok::Name(x.clone()), i + 3, end, end)
            }
            (Tok::Sym('(' | '{'), Some(Tok::Name(x))) if t.get(i + 3) == Some(&arrow) => {
                let Some(end) = closed_at(t, i + 1) else { return bad() };
                (Tok::Name(x.clone()), i + 4, end - 1, end)
            }
            // lim(sin(x)/x, x→0)
            (Tok::Sym('('), _) => {
                t[i] = Tok::Name("Limit".into());
                continue;
            }
            _ => return bad(),
        };
        let mut depth = 0;
        let end = body + t[body..].iter().position(|t| {
            depth += match t {
                Tok::Sym('(' | '{') => 1,
                Tok::Sym(')' | '}') => -1,
                _ => 0,
            };
            depth < 0 || *t == Tok::End || depth == 0 && matches!(t, Tok::Sym(',' | ';' | '=' | ':' | '<' | '>' | '≤' | '≥' | '≠' | '≡' | '∧' | '∨'))
        }).unwrap_or(0);
        if end <= body || to <= from {
            return bad();
        }
        let comma = Tok::Sym(',');
        let new = [&[Tok::Name("Limit".into()), Tok::Sym('(')], &t[body..end], &[comma.clone(), var, comma], &t[from..to], &[Tok::Sym(')')]].concat();
        t.splice(i..end, new);
    }
    Ok(())
}
/// Where the number ends that x goes to in `lim x→π/2⁻ tan(x)`, if there is no bracket around it
fn place_end(t: &[Tok], from: usize) -> Result<usize, Error> {
    let mut i = from + usize::from(matches!(t.get(from), Some(Tok::Sym('+' | '-'))));
    loop {
        i = match t.get(i) {
            Some(Tok::Sym('(')) => closed_at(t, i).unwrap_or(t.len()),
            Some(Tok::Sym('∞')) => i + 1,
            Some(Tok::Num(_) | Tok::Big(_)) => i + 1 + usize::from(matches!(t.get(i + 1), Some(Tok::Name(n)) if matches!(&n[..], "pi" | "π"))),
            Some(Tok::Name(_)) => i + 1,
            _ => return err("syntax", "lim"),
        };
        match t.get(i) {
            Some(Tok::Sym('*' | '/' | '^')) => i += 1,
            Some(Tok::Sym('⁺' | '⁻')) => return Ok(i + 1),
            // `lim x→0+ 1/x` or `lim x→0 (−1/x)`?
            Some(Tok::Sym(c @ ('+' | '-'))) => return err("unclear", format!("lim x→a{0} …\u{1f}lim(x→a{0}) …  /  lim(x→a) ({0}…)", sign(*c))),
            _ => return Ok(i),
        }
    }
}

/// The letter in a function or an equation that has no meaning yet: `a` in `f(x) = a x^2`.
/// A slider can give it one.
pub fn missing(src: &str, s: &dyn Scope, var: Option<&str>) -> Option<String> {
    let mut p = parser(src, s, var).ok()?;
    let x = |t: &Tok| if let Tok::Name(n) = t { n == "x" || n.ends_with('x') && n.chars().count() == 2 || func_name(n).is_some() } else { false };
    if var.is_none() && p.head().is_none() && !p.t.iter().any(x) {
        return None;
    }
    p.stmt(src).err()?;
    p.missing
}

/// Curves that cannot be drawn yet. A slider in place of their parameter would make a number or a point of them.
pub fn trap(src: &str, s: &dyn Scope) -> Option<Error> {
    let t = lex(src).ok()?;
    let new = |t: &Tok, names: &[&str]| matches!(t, Tok::Name(n) if names.contains(&&n[..]) && s.lookup(n).is_none());
    let own = usize::from(matches!(t.get(1), Some(Tok::Sym('=' | ':')))) * 2;
    if own > 0 && matches!(&t[0], Tok::Name(n) if matches!(&n[..], "r" | "ρ")) && t[own..].iter().any(|t| new(t, &["θ", "ϑ", "φ", "ϕ"])) {
        return err::<()>("polar", src).err();
    }
    // `(cos(t), sin(t))` and `C = (t, t^2), 0 <= t <= 1`
    let mut depth = 0;
    let mut things = 1;
    let mut end = None;
    for (i, t) in t.iter().enumerate().skip(own) {
        match t {
            Tok::Sym('(') => depth += 1,
            Tok::Sym(')') => depth -= 1,
            Tok::Sym(',' | ';') if depth == 1 => things += 1,
            _ => {}
        }
        if depth == 0 {
            end = Some(i);
            break;
        }
    }
    let end = end.filter(|&i| t[own] == Tok::Sym('(') && matches!(t.get(i + 1), Some(Tok::End | Tok::Sym(','))))?;
    ((2..=3).contains(&things) && t[own..end].iter().any(|t| new(t, &["t"]))).then(|| err::<()>("parameter", src).err()).flatten()
}

/// Reads a condition such as `a > 2 && b`. A single `=` compares here as well.
pub fn parse_condition(src: &str, s: &dyn Scope) -> Result<Expr, Error> {
    let mut p = parser(src, s, None)?;
    p.t.iter_mut().filter(|t| **t == Tok::Sym('=')).for_each(|t| *t = Tok::Sym('≡'));
    let mut e = p.logic()?;
    p.end()?;
    match e.kind(s)? {
        Kind::Bool if !e.has_vars() => {
            e.first_solution(s);
            Ok(e)
        }
        k => err("condition", if e.has_vars() { src } else { k.name() }),
    }
}

impl Parser<'_> {
    /// `f(x) =` at the start
    fn head(&self) -> Option<(String, String)> {
        let [Tok::Name(f), Tok::Sym('('), Tok::Name(x), Tok::Sym(')'), Tok::Sym('=' | ':'), ..] = &self.t[..] else { return None };
        let fine = !reserved(f) && !matches!(x.as_str(), "e" | "pi" | "π" | "true" | "false");
        fine.then(|| (f.clone(), x.clone()))
    }

    /// The name in `A(1, 2)`, which is another way to write `A = (1, 2)`
    fn point(&self) -> Option<String> {
        let (Tok::Name(n), Some(Tok::Sym('('))) = (&self.t[0], self.t.get(1)) else { return None };
        let mut c = n.chars();
        let fits = c.next().is_some_and(char::is_uppercase) && c.all(|c| !c.is_alphabetic()) && self.s.lookup(n).is_none_or(|i| self.s.kind(i) == Kind::Point);
        let mut depth = 0;
        let mut things = 1;
        for (i, t) in self.t.iter().enumerate().skip(1) {
            match t {
                Tok::Sym('(' | '{') => depth += 1,
                Tok::Sym(')' | '}') => depth -= 1,
                Tok::Sym(',' | ';') if depth == 1 => things += 1,
                _ => {}
            }
            if depth == 0 {
                return (fits && (2..=3).contains(&things) && self.t.get(i + 1) == Some(&Tok::End)).then(|| n.clone());
            }
        }
        None
    }

    fn stmt(&mut self, src: &str) -> Result<(Option<String>, Stmt), Error> {
        let mut name = None;
        let head = self.head().is_some();
        if let [Tok::Name(y), Tok::Sym('('), Tok::Name(x), Tok::Sym(')'), Tok::Sym('='), ..] = &self.t[..]
            && y == "y"
            && x == "x"
        {
            // `y(x) = x^2`: a function without a name
            (self.var, self.i) = (Some("x".into()), 5);
        } else if let (Some(_), [Tok::Name(y), Tok::Sym('='), ..]) = (&self.var, &self.t[..])
            && y == "y"
        {
            // A new formula for a function, written as `y = x^2`
            self.i = 2;
        } else if let Some((f, x)) = self.head() {
            let old = self.s.lookup(&f).is_some_and(|i| self.s.kind(i) == Kind::Function);
            if callable(&f) && !old || self.s.lookup(without_primes(&f).0).is_some_and(|i| self.s.kind(i) == Kind::Function && f.ends_with('\'')) {
                return err("name", f);
            }
            (name, self.var) = (Some(f), Some(x));
            self.i = 5;
            if self.t[4] == Tok::Sym(':') {
                self.eat('=');
            }
        } else if let Some(n) = self.point() {
            (name, self.i) = (Some(n), 1);
        } else if let (Tok::Name(n), Tok::Sym(c @ ('=' | ':'))) = (&self.t[0], self.t.get(1).unwrap_or(&Tok::End)) {
            // `y = 2x` is an equation, `r = 3` a definition.
            if *c == ':' || !matches!(n.as_str(), "x" | "y" | "z" | "xy" | "yz" | "xz") {
                name = Some(n.clone());
                self.i = 2;
                // `c: r = 3` is not useful, but `c := …` is common.
                if *c == ':' && self.peek() == &Tok::Sym('=') {
                    self.i = 3;
                }
            }
        }
        if let Tok::Str(t) = self.peek().clone() {
            if head {
                return err("type", Kind::Text.name());
            }
            self.i += 1;
            return if self.peek() == &Tok::End { Ok((name, Stmt::Text(t))) } else { err("syntax", t) };
        }
        let from = self.i;
        let mut e = self.logic()?;
        if self.peek() == &Tok::Sym('=') && self.var.is_some() && self.i > from {
            // An equation in the place of a function
            self.var = None;
            self.i = from;
            e = self.logic()?;
        }
        if self.eat('=') {
            let r = self.expr()?;
            if e == Expr::Var(1) && r.only_x() && is_number(self.s, &r) && self.eat(',') {
                // `y = x^2, 0 <= x < 2`
                let e = self.part(r)?;
                self.end()?;
                return Ok((name, Stmt::Function("x".into(), e)));
            }
            self.end()?;
            return if e.has_vars() || r.has_vars() { Ok((name, Stmt::Equation(e, r))) } else { err("equation", src) };
        }
        if self.var.is_none() && self.free.is_some() && e.kind(self.s) == Ok(Kind::Formula) {
            self.end()?;
            return Ok((name, Stmt::Expr(e)));
        }
        if e.only_x() || self.var.is_some() && is_number(self.s, &e) {
            // `f(x) = x^2, 0 <= x < 3`
            if self.eat(',') {
                e = self.part(e)?;
            }
            self.end()?;
            match e.kind(self.s)? {
                Kind::Num | Kind::Angle => check(&e, self.s)?,
                k => return err("type", k.name()),
            }
            // With s(t) = 5t², `Derivative(s)` is a function of t as well.
            let var = match (&self.var, &e) {
                (Some(v), _) => v.clone(),
                (_, Expr::Cmd(op, ..)) if op.is_algebra() => self.variable(from, self.i).unwrap_or("x".into()),
                _ => "x".into(),
            };
            return Ok((name, Stmt::Function(var, e)));
        }
        self.end()?;
        if e.has_vars() {
            return err("equation", src);
        }
        // `f(x) = S` with the solutions S of an equation
        match e.kind(self.s)? {
            // A line `t(x) = Tangent(2, f)` is a function, but `f(x) = (1, 2)` is none.
            k if head && !matches!(k, Kind::Function | Kind::Line | Kind::Conic) => err("type", k.name()),
            _ => Ok((name, Stmt::Expr(e))),
        }
    }

    /// A function only where the condition holds that follows
    fn part(&mut self, e: Expr) -> Result<Expr, Error> {
        let c = self.logic()?;
        match c.kind(self.s)? {
            Kind::Bool => Ok(Expr::Cmd(Op::If, Kind::Num, vec![c, e])),
            k => err("condition", k.name()),
        }
    }

    fn peek(&self) -> &Tok {
        self.t.get(self.i).unwrap_or(&Tok::End)
    }
    fn eat(&mut self, c: char) -> bool {
        let ok = self.peek() == &Tok::Sym(c);
        self.i += ok as usize;
        ok
    }
    fn need(&mut self, c: char) -> Result<(), Error> {
        if self.eat(c) { Ok(()) } else { err("syntax", format!("{c} ?")) }
    }
    fn end(&self) -> Result<(), Error> {
        match self.peek() {
            Tok::End => Ok(()),
            Tok::Name(n) => err("syntax", n.clone()),
            Tok::Num(n) => err("syntax", show_num(*n)),
            Tok::Big(r) => err("syntax", r.to_string()),
            Tok::Str(s) => err("syntax", s.clone()),
            Tok::Sym('∞') => err("infinity", ""),
            Tok::Sym(c) => err("syntax", sign(*c)),
        }
    }

    /// Conditions: `||` binds less than `&&`, and that less than comparisons.
    fn logic(&mut self) -> Result<Expr, Error> {
        let mut a = self.all()?;
        while self.eat('∨') {
            let high = self.high;
            a = Expr::Bin('∨', Box::new(a), Box::new(self.all()?));
            self.grow(high)?;
        }
        Ok(a)
    }
    fn all(&mut self) -> Result<Expr, Error> {
        let mut a = self.compare()?;
        while self.eat('∧') {
            let high = self.high;
            a = Expr::Bin('∧', Box::new(a), Box::new(self.compare()?));
            self.grow(high)?;
        }
        Ok(a)
    }
    fn compare(&mut self) -> Result<Expr, Error> {
        let mut left = self.expr()?;
        let mut out: Option<Expr> = None;
        // `0 < a < 2` means both.
        while let Some(op) = ['<', '>', '≤', '≥', '≡', '≠'].into_iter().find(|&c| self.eat(c)).or_else(|| (self.equal && self.eat('=')).then_some('≡')) {
            let high = self.high;
            let right = self.expr()?;
            let c = Expr::Bin(op, Box::new(left), Box::new(right.clone()));
            left = right;
            self.grow(high)?;
            out = Some(match out {
                None => c,
                Some(o) => {
                    self.grow(0)?;
                    Expr::Bin('∧', Box::new(o), Box::new(c))
                }
            });
        }
        Ok(out.unwrap_or(left))
    }

    fn expr(&mut self) -> Result<Expr, Error> {
        self.depth += 1;
        if self.depth > 60 {
            return err("syntax", "too deep");
        }
        let mut a = self.term()?;
        loop {
            let op = if self.eat('+') { '+' } else if self.eat('-') { '-' } else { break };
            let high = self.high;
            a = Expr::Bin(op, Box::new(a), Box::new(self.term()?));
            self.grow(high)?;
        }
        self.depth -= 1;
        Ok(a)
    }

    fn term(&mut self) -> Result<Expr, Error> {
        let mut a = self.unary()?;
        loop {
            let high = self.high;
            let op = if self.eat('*') {
                '*'
            } else if self.eat('/') {
                '/'
            // 3x 4y, a 2^x and (x + 1) 2, but not 10 000
            } else if matches!(self.peek(), Tok::Name(_) | Tok::Sym('(' | '√' | '∛'))
                || self.peek() == &Tok::Sym('|') && self.bars == 0
                || matches!(self.peek(), Tok::Num(_) | Tok::Big(_)) && !matches!(self.i.checked_sub(1).and_then(|i| self.t.get(i)), Some(Tok::Num(_) | Tok::Big(_)))
            {
                a = Expr::Bin('*', Box::new(a), Box::new(self.power()?));
                self.grow(high)?;
                continue;
            } else {
                return Ok(a);
            };
            a = Expr::Bin(op, Box::new(a), Box::new(self.unary()?));
            self.grow(high)?;
        }
    }

    /// The expression just read becomes part of a larger one, beside one of the height `other`.
    fn grow(&mut self, other: usize) -> Result<(), Error> {
        self.high = self.high.max(other) + 1;
        if self.high > HIGHEST { err("syntax", "too long") } else { Ok(()) }
    }

    fn unary(&mut self) -> Result<Expr, Error> {
        if self.eat('-') {
            self.depth += 1;
            if self.depth > 60 {
                return err("syntax", "too deep");
            }
            let e = self.unary()?;
            self.depth -= 1;
            self.grow(0)?;
            return Ok(match e {
                Expr::Num(v) => Expr::Num(-v),
                Expr::Big(r) => Expr::Big(Arc::new(r.neg())),
                // `-30°` is a value like `30°`.
                Expr::Deg(v) if matches!(*v, Expr::Num(_)) => {
                    let Expr::Num(v) = *v else { return err("syntax", "°") };
                    Expr::Deg(Box::new(Expr::Num(-v)))
                }
                e => Expr::Neg(Box::new(e)),
            });
        }
        self.eat('+');
        self.power()
    }

    fn power(&mut self) -> Result<Expr, Error> {
        let mut a = self.atom()?;
        while self.eat('°') {
            a = Expr::Deg(Box::new(a));
            self.grow(0)?;
        }
        if self.eat('^') {
            self.depth += 1;
            if self.depth > 60 {
                return err("syntax", "too deep");
            }
            let high = self.high;
            let b = self.unary()?;
            self.depth -= 1;
            self.grow(high)?;
            return Ok(Expr::Bin('^', Box::new(a), Box::new(b)));
        }
        Ok(a)
    }

    fn args(&mut self) -> Result<Vec<Expr>, Error> {
        let mut v = vec![];
        let mut high = 0;
        if self.eat(')') {
            return Ok(v);
        }
        let bars = std::mem::take(&mut self.bars);
        let mut semicolon = false;
        loop {
            v.push(self.logic()?);
            self.grow(high)?;
            high = self.high - 1;
            let next = self.eat(';');
            semicolon |= next;
            if !(next || self.eat(',')) {
                self.need(')')?;
                (self.bars, self.semicolon) = (bars, semicolon);
                return Ok(v);
            }
        }
    }

    fn atom(&mut self) -> Result<Expr, Error> {
        let t = self.peek().clone();
        self.i += 1;
        self.high = 0;
        match t {
            Tok::Num(v) => Ok(Expr::Num(v)),
            Tok::Big(r) => Ok(Expr::Big(r)),
            Tok::Sym('(') => {
                let mut v = self.args()?;
                let angle = |e: &Expr| e.kind(self.s) == Ok(Kind::Angle);
                match v.len() {
                    1 => Ok(v.remove(0)),
                    // `(5; 60°)`: a distance and a direction
                    2 if self.semicolon && angle(&v[1]) && !angle(&v[0]) => {
                        let (Some(a), Some(r)) = (v.pop(), v.pop()) else { return err("syntax", "( )") };
                        self.grow(0)?;
                        self.grow(0)?;
                        Ok(Expr::Tuple([Func::Cos, Func::Sin].map(|f| Expr::Bin('*', Box::new(r.clone()), Box::new(Expr::Fn(f, vec![a.clone()])))).into()))
                    }
                    3 if self.semicolon && v[1..].iter().any(angle) && !angle(&v[0]) => err("type", Kind::Angle.name()),
                    2 | 3 => Ok(Expr::Tuple(v)),
                    _ => err("syntax", "( )"),
                }
            }
            Tok::Name(n) => self.named(n),
            // `||x| - 1|`: two of them
            Tok::Sym('∨') => {
                self.i -= 1;
                self.t.splice(self.i..=self.i, [Tok::Sym('|'), Tok::Sym('|')]);
                self.atom()
            }
            Tok::Sym('|') => {
                self.bars += 1;
                let e = self.expr()?;
                if self.peek() == &Tok::Sym('∨') {
                    self.t.splice(self.i..=self.i, [Tok::Sym('|'), Tok::Sym('|')]);
                }
                self.need('|')?;
                self.bars -= 1;
                self.grow(0)?;
                Ok(Expr::Fn(Func::Abs, vec![e]))
            }
            Tok::Sym(c @ ('√' | '∛')) => {
                self.depth += 1;
                if self.depth > 60 {
                    return err("syntax", "too deep");
                }
                let e = self.atom()?;
                self.depth -= 1;
                self.grow(0)?;
                Ok(Expr::Fn(if c == '√' { Func::Sqrt } else { Func::Cbrt }, vec![e]))
            }
            // ⁴√5
            Tok::Sym('^') if let (Tok::Num(n), Some(Tok::Sym('√'))) = (self.peek().clone(), self.t.get(self.i + 1)) && n.fract() == 0.0 && (2.0..100.0).contains(&n) => {
                self.i += 1;
                Ok(match self.atom()? {
                    Expr::Fn(_, mut v) => Expr::Fn(Func::Root, vec![Expr::Num(n), v.remove(0)]),
                    e => e,
                })
            }
            Tok::Sym('!') => {
                self.depth += 1;
                if self.depth > 60 {
                    return err("syntax", "too deep");
                }
                let e = self.atom()?;
                self.depth -= 1;
                self.grow(0)?;
                Ok(Expr::Not(Box::new(e)))
            }
            Tok::End => err("syntax", "…"),
            Tok::Sym('∞') => err("infinity", ""),
            Tok::Sym(c) => err("syntax", sign(c)),
            Tok::Str(s) => err("syntax", s),
        }
    }

    fn is_num(&self, e: &Expr) -> bool {
        is_number(self.s, e)
    }

    /// Reads what follows the name of a built-in function: `(x)`, `^2(x)` or `2x`.
    fn applied(&mut self, n: &'static str) -> Result<Expr, Error> {
        // `sin²(x)` is the square of `sin(x)`, and `sin⁻¹` the inverse function.
        let mut power = None;
        if self.eat('^') {
            let minus = self.eat('-');
            let Tok::Num(k) = *self.peek() else { return err("syntax", format!("{n}^ ?")) };
            self.i += 1;
            power = Some(if minus { -k } else { k });
        }
        let mut n = n;
        if power == Some(-1.0) {
            let Some(inverse) = [("sin", "asin"), ("cos", "acos"), ("tan", "atan")].iter().find(|p| p.0 == n) else { return err("syntax", format!("{n}^-1")) };
            (n, power) = (inverse.1, None);
        }
        let v = if self.eat('(') {
            self.args()?
        } else {
            // `sin 2x` ends before a sign and before the next function.
            let mut a = self.power()?;
            let letter = |t: &Tok| {
                let Tok::Name(n) = t else { return t == &Tok::Sym('√') };
                reserved_letter(n) || func_name(n).is_none() && self.s.lookup(without_primes(n).0).is_none_or(|i| self.s.kind(i) != Kind::Function)
            };
            while letter(self.t.get(self.i).unwrap_or(&Tok::End)) {
                let high = self.high;
                a = Expr::Bin('*', Box::new(a), Box::new(self.power()?));
                self.grow(high)?;
            }
            vec![a]
        };
        let Some(f) = FUNCS.iter().find(|f| f.0 == n && f.2 == v.len()) else { return err("arguments", n) };
        self.grow(0)?;
        let e = Expr::Fn(f.1, v);
        let Some(k) = power else { return Ok(e) };
        self.grow(0)?;
        Ok(Expr::Bin('^', Box::new(e), Box::new(Expr::Num(k))))
    }

    /// Letters written without a sign between them: `ax` is a·x and `xsin(x)` is x·sin(x).
    /// Only together with the variable, so that a wrong name stays an error.
    fn letters(&self, n: &str, call: bool) -> Option<Vec<String>> {
        let c: Vec<char> = n.chars().collect();
        if !(2..=10).contains(&c.len()) || !c.iter().all(|c| c.is_alphabetic()) || FOREIGN.contains(&n) {
            return None;
        }
        let var = |c: char| self.var.as_ref().map_or(('x'..='z').contains(&c), |v| v.chars().eq([c]));
        let known = |c: char| var(c) || matches!(c, 'e' | 'π') || self.loose() || self.s.lookup(&c.to_string()).is_some_and(|i| matches!(self.s.kind(i), Kind::Num | Kind::Angle));
        let one = |c: &[char]| c.iter().map(char::to_string).collect::<Vec<_>>();
        for k in 1..c.len() {
            let end: String = c[k..].iter().collect();
            let f = func_name(&end).is_some() && !reserved_letter(&end) || self.glued(&end, call).is_some() || call && self.s.lookup(&end).is_some_and(|i| self.s.kind(i) == Kind::Function);
            if f && c[..k].iter().all(|&c| known(c)) {
                let mut v = one(&c[..k]);
                v.push(end);
                return Some(v);
            }
        }
        let fits = c.iter().any(|&c| var(c)) && (c.iter().all(|&c| known(c)) || c.len() == 2 && var(c[1])) || self.loose() && c.len() <= if call { 2 } else { 4 };
        fits.then(|| one(&c))
    }

    /// `sinx`, `lnx` and `sin2x`, written without a blank: the function and the rest. But neither `sin2(x)` nor `log2x`,
    /// which could mean something else.
    fn glued(&self, n: &str, call: bool) -> Option<(String, Vec<Tok>)> {
        let f = FUNCS[..19].iter().chain(&FUNCS[22..]).map(|f| f.0).chain(SAME.iter().map(|s| s.0)).filter(|f| n.starts_with(f) && !reserved_letter(f)).max_by_key(|f| f.len())?;
        let rest = &n[f.len()..];
        let letters = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        let digits = &rest[..rest.len() - letters.len()];
        let var = |c: char| self.var.as_ref().map_or(c == 'x', |v| v.chars().eq([c]));
        let known = |c: char| var(c) || matches!(c, 'e' | 'π') || self.loose() && letters.chars().count() == 1 || self.s.lookup(&c.to_string()).is_some_and(|i| matches!(self.s.kind(i), Kind::Num | Kind::Angle));
        if call || letters.is_empty() || !letters.chars().all(known) || !digits.is_empty() && matches!(f, "log" | "lg") {
            return None;
        }
        let mut t: Vec<Tok> = digits.parse().ok().map(Tok::Num).into_iter().collect();
        t.extend(letters.chars().map(|c| Tok::Name(c.into())));
        Some((f.into(), t))
    }

    fn named(&mut self, n: String) -> Result<Expr, Error> {
        let call = self.peek() == &Tok::Sym('(');
        if self.var.as_deref() == Some(&n) && !(call && reserved_letter(&n)) {
            return Ok(Expr::Var(0));
        }
        if self.free.as_ref().is_some_and(|f| f.contains(&n)) {
            return Ok(Expr::Letter(n.into()));
        }
        let object = self.s.lookup(&n);
        if let Some(f) = func_name(&n).filter(|_| call || object.is_none())
            && !(reserved_letter(&n) && !call)
        {
            let open = self.i;
            let e = self.applied(f)?;
            // `x(A)` is the coordinate of a point, `x(x - 2)` a product.
            if let Expr::Fn(g @ (Func::X | Func::Y | Func::Z), v) = &e
                && self.is_num(&v[0])
            {
                let i = match self.var.as_deref() {
                    Some(v) if v == n => 0,
                    Some(_) => return err("unknown", n),
                    None => [Func::X, Func::Y, Func::Z].iter().position(|f| f == g).unwrap_or(0),
                };
                self.i = open;
                self.high = 0;
                return Ok(Expr::Var(i as u8));
            }
            return Ok(e);
        }
        // Also when an object has the same name, unless this was possible before there was such a command
        let own = crate::ops::is_later(&n) && object.is_some_and(|i| matches!(self.s.kind(i), Kind::Num | Kind::Angle | Kind::Function));
        if call
            && !own
            && let Some(op) = crate::ops::algebra(&n)
        {
            let parts = self.parts();
            // `Integral(f, 0, 2)` is a number.
            if op != Op::Antiderivative || parts.len() < 3 {
                return self.algebra(&n, op, &parts);
            }
        }
        if call && !own && crate::ops::is_cmd(&n) {
            self.i += 1;
            let equal = std::mem::replace(&mut self.equal, n.eq_ignore_ascii_case("if"));
            let v = self.args();
            self.equal = equal;
            let mut v = v?;
            let kinds = |v: &[Expr]| v.iter().map(|e| e.kind(self.s)).collect::<Result<Vec<_>, _>>();
            let mut k = kinds(&v)?;
            let mut cmd = find_cmd(&n, &k);
            if cmd.is_none() {
                // A formula with x stands for a function.
                for e in v.iter_mut().filter(|e| e.only_x() && self.is_num(e)) {
                    *e = match std::mem::replace(e, Expr::E) {
                        Expr::Call(i, 0, a) if *a == Expr::Var(0) => Expr::Ref(i),
                        e => {
                            check(&e, self.s)?;
                            Expr::Lambda(Box::new(e))
                        }
                    };
                }
                k = kinds(&v)?;
                cmd = find_cmd(&n, &k);
                self.grow(0)?;
            }
            if cmd.is_none() && self.complete(&n, &k, &mut v) {
                k = kinds(&v)?;
                cmd = find_cmd(&n, &k);
                self.grow(0)?;
            }
            return match cmd {
                Some((op, out, _)) => Ok(Expr::Cmd(op, resolve_kind(op, out, &k), v)),
                None => {
                    let k: Vec<_> = k.iter().map(|k| k.name()).collect();
                    err("arguments", format!("{n}({})", k.join(", ")))
                }
            };
        }
        // `f(2)`, `f'(x)`, and `f` alone for `f(x)`. A line or a parabola is one, too, but it can have an image f'.
        let (base, primes) = without_primes(&n);
        let line = |i: &Id| call && matches!(self.s.kind(*i), Kind::Line | Kind::Conic);
        let own = object.filter(line);
        let of = self.s.lookup(base).filter(|i| self.s.kind(*i) == Kind::Function || object.is_none() && line(i));
        if let Some(i) = own.or(of) {
            let primes = if own.is_some() { 0 } else { primes };
            if primes > PRIMES {
                return err("syntax", n);
            }
            if let [Tok::Sym('^'), Tok::Num(k), Tok::Sym('('), ..] = &self.t[self.i.min(self.t.len())..] {
                // It could mean f(f(x)) as well.
                return err("syntax", format!("{n}(…)^{k} ?"));
            }
            // With s(t) = 5t², `Derivative(s, t)` is the one of s(t).
            let own = || self.s.var_of(i);
            let bare = if self.free.as_ref().is_some_and(|f| f.iter().any(|n| n == own())) { Expr::Letter(own().into()) } else { Expr::Var(0) };
            let mut v = if self.eat('(') { self.args()? } else { vec![bare] };
            if v.len() != 1 {
                return err("arguments", n);
            }
            let a = v.remove(0);
            if !self.is_num(&a) {
                return err("type", format!("{n}({})", a.kind(self.s)?.name()));
            }
            self.grow(0)?;
            return Ok(Expr::Call(i, primes as u8, Box::new(a)));
        }
        if let Some(i) = object {
            return Ok(Expr::Ref(i));
        }
        match n.as_str() {
            "true" => return Ok(Expr::Bool(true)),
            "false" => return Ok(Expr::Bool(false)),
            "pi" | "π" => return Ok(Expr::Pi),
            "e" => return Ok(Expr::E),
            _ => {}
        }
        if self.var.is_none() {
            match n.as_str() {
                "x" => return Ok(Expr::Var(0)),
                "y" => return Ok(Expr::Var(1)),
                "z" => return Ok(Expr::Var(2)),
                _ => {}
            }
        }
        if let Some((f, t)) = self.glued(&n, call) {
            if let Some(g) = [("asin", "sin"), ("acos", "cos"), ("atan", "tan")].iter().find(|p| p.0 == f).map(|p| p.1) {
                // a·sin(x) or arcsin(x)?
                let x = &n[f.len()..];
                return err("unclear", format!("{n}\u{1f}a {g}({x})  /  arc{g}({x})"));
            }
            self.i -= 1;
            self.t.splice(self.i..=self.i, std::iter::once(Tok::Name(f)).chain(t));
            return self.atom();
        }
        // `log_2(x)`, `log2(x)`
        let short = n.strip_prefix("log").filter(|b| b.parse::<u32>().is_ok());
        if let Some(b) = n.strip_prefix("log_").or(short.filter(|_| call)) {
            let base = match b.parse::<u32>() {
                Ok(b) => Expr::Num(f64::from(b)),
                _ => match self.s.lookup(b).filter(|&i| matches!(self.s.kind(i), Kind::Num | Kind::Angle)) {
                    Some(i) => Expr::Ref(i),
                    None if b == "e" => Expr::E,
                    None => return err("unknown", b),
                },
            };
            let with_base = |e: Expr| match e {
                Expr::Fn(Func::Log, mut v) => Some(Expr::Fn(Func::LogB, vec![base.clone(), v.remove(0)])),
                _ => None,
            };
            // Also `log_2 x` and `log_2^3(x)`
            let e = match self.applied("log")? {
                Expr::Bin('^', a, k) => with_base(*a).map(|a| Expr::Bin('^', Box::new(a), k)),
                e => with_base(e),
            };
            return e.map_or_else(|| err("arguments", n), Ok);
        }
        if let Some(v) = self.letters(&n, call) {
            self.i -= 1;
            self.t.splice(self.i..=self.i, v.into_iter().map(Tok::Name));
            return self.atom();
        }
        if call && n.chars().count() > 1 {
            return err("command", n);
        }
        // `a(x - 1)` is a product, but `g(x)` rather a function that does not exist.
        let letter = n.split_once('_').map_or(&n[..], |(l, _)| l);
        // In `K = P (1 + r)^n`, P is a letter, but in `P(x)` and `f(x + 1)` it is not.
        let short = matches!(self.t.get(self.i + 2), Some(Tok::Sym(')')));
        let factor = !call || !"fghpquvFGHPQ".contains(letter) || self.loose() && !short && !"fgh".contains(letter);
        // v0 is a letter as well as v_0.
        let numbered = self.loose() && !call && letter.trim_end_matches(|c: char| c.is_ascii_digit()).chars().count() == 1;
        if (letter.chars().count() == 1 || numbered) && !reserved(&n) && factor {
            if self.loose() {
                return Ok(Expr::Letter(n.into()));
            }
            if n == "i" {
                // `z = 2 + 3i` is not the plane z = 5.
                return err("complex", n);
            }
            self.missing.get_or_insert(n.clone());
        }
        err("unknown", n)
    }

    /// Shorter forms of some commands: `Rotate(A, 90°)` around the origin, `Pyramid(A, B, C, S)` with the corners of its base
    fn complete(&self, n: &str, k: &[Kind], v: &mut Vec<Expr>) -> bool {
        let is = |names: &[&str]| names.iter().any(|m| crate::ops::is_same(n, m));
        let points = k.iter().take_while(|k| **k == Kind::Point).count();
        let number = |k: &Kind| matches!(k, Kind::Num | Kind::Angle);
        let corners = |v: Vec<Expr>| Expr::Cmd(Op::Polygon, Kind::Polygon, v);
        if is(&["Rotate", "Dilate"]) && k.len() == 2 && number(&k[1]) {
            v.push(Expr::Tuple(vec![Expr::Num(0.0), Expr::Num(0.0)]));
        } else if is(&["Translate"]) && k.len() == 2 && matches!(v[1], Expr::Tuple(_)) {
            let to = v.remove(1);
            v.push(Expr::Cmd(Op::VectorOf, Kind::Vector, vec![to]));
        } else if is(&["Pyramid", "Prism"]) && points > 2 && (points > 3 && points == k.len() || points + 1 == k.len() && number(&k[points])) {
            let top = v.remove(k.len() - 1);
            *v = vec![corners(std::mem::take(v)), top];
        } else if is(&["Area", "Perimeter"]) && points > 2 && points == k.len() {
            *v = vec![corners(std::mem::take(v))];
        } else {
            return false;
        }
        true
    }

    /// May a letter without a meaning stay a letter? In `f(x) = Expand(a (x + 1))`, a is a slider.
    fn loose(&self) -> bool {
        self.free.is_some() && self.var.is_none()
    }
    /// Where the arguments in the bracket that begins here start and end
    fn parts(&self) -> Vec<(usize, usize)> {
        let (mut depth, mut out, mut from) = (0, vec![], self.i + 1);
        for (i, t) in self.t.iter().enumerate().skip(self.i) {
            match *t {
                Tok::Sym('(' | '{') => depth += 1,
                Tok::Sym(c @ (',' | ';' | ')')) if depth == 1 => {
                    out.push((from, i));
                    from = i + 1;
                    if c == ')' {
                        break;
                    }
                }
                Tok::Sym(')' | '}') => depth -= 1,
                _ => {}
            }
        }
        out
    }
    /// `Expand((a + b)^2)`, `Derivative(f, 2)`, `Solve(x + y = 3, x - y = 1)`
    fn algebra(&mut self, n: &str, op: Op, parts: &[(usize, usize)]) -> Result<Expr, Error> {
        // `Solve({x + y = 3, x - y = 1}, {x, y})`
        let braces = |c: char| self.t[self.i..].iter().filter(|t| **t == Tok::Sym(c)).count();
        if op == Op::Solve && braces('{') > 0 && braces('{') == braces('}') {
            let i = self.i;
            let mut k = 0;
            self.t.retain(|t| {
                k += 1;
                k <= i || !matches!(t, Tok::Sym('{' | '}'))
            });
            return self.algebra(n, op, &self.parts());
        }
        if op.is_limit() && let Some(op) = self.goes_to(n, op, parts)? {
            return self.algebra(n, op, &self.parts());
        }
        // A name alone behind the first argument is an unknown, even if there is a number with this name.
        let is_num = |i: Id| matches!(self.s.kind(i), Kind::Num | Kind::Angle);
        let mut names = self.free.clone().unwrap_or_default();
        // In `Limit(f, a)`, a is where x goes to.
        let named = if op.is_limit() { usize::from(parts.len() > 2) } else { parts.len() };
        for &(a, b) in parts.iter().skip(1).take(named) {
            if let [Tok::Name(n)] = &self.t[a..b]
                && !reserved(n)
                && func_name(n).is_none()
                && self.s.lookup(n).is_none_or(|i| is_num(i) || self.stands_for_itself(n, a))
            {
                names.push(n.clone());
            }
        }
        // `Solve(s = 6)` with s(t) = 5t² + t
        if op == Op::Solve
            && names.is_empty()
            && self.var.is_none()
            && let to = parts.last().map_or(self.i, |p| p.1)
            && let Some(v) = self.variable(self.i, to)
            && (self.s.lookup(&v).is_none() || !self.t[self.i..to].contains(&Tok::Name(v.clone())))
        {
            names.push(v);
        }
        let start = (self.t.clone(), self.i);
        let mut v = self.with_free(op, names)?;
        // Is there a function in it with this number? Then it is an unknown in the function as well.
        let used = |f: &Expr, i: Id| {
            let mut d = vec![];
            f.deps(&mut d);
            d.iter().any(|&d| self.s.uses(d, i))
        };
        if let (Op::Derivative, [f, k @ Expr::Letter(c), ..]) = (op, &v[..])
            && let Some(i) = self.s.lookup(c)
            && !letters(f).contains(k)
            && !used(f, i)
        {
            // `Derivative(f, n)` with a number n
            (self.t, self.i) = start;
            v = self.with_free(op, self.free.clone().unwrap_or_default())?;
        } else if op == Op::Solve
            && let Some(at) = v.len().checked_sub(2).filter(|i| *i > 0)
        {
            // `Solve(f(x) = 0, a, b)` with two numbers a and b, but not `Solve(f(1) = 0, f(2) = 3, a, b)`
            let lone = v[..at].iter().all(|f| letters(f).is_empty() || matches!(f, Expr::Letter(_)));
            let known = |e: &Expr| {
                let number = if let Expr::Letter(c) = e { self.s.lookup(c) } else { None };
                number.is_some_and(|i| !v[..at].iter().any(|f| letters(f).contains(e) || lone && used(f, i)))
            };
            if v[at..].iter().any(known) {
                let names = v[1..].iter().filter(|e| !known(e)).filter_map(|e| if let Expr::Letter(c) = e { Some(c.to_string()) } else { None }).collect();
                (self.t, self.i) = start;
                v = self.with_free(op, names)?;
            }
        }
        // `Derivative(g)` is 1 for a number g, but who writes this means a function.
        if let Some(Expr::Letter(c)) = v.first()
            && (op.is_limit() || matches!(op, Op::Derivative | Op::Antiderivative))
            && matches!(c.split('_').next(), Some("f" | "g" | "h" | "F" | "G" | "H"))
            && !v[1..].contains(&v[0])
        {
            return err("unknown", &**c);
        }
        // The formula of a line or a parabola. Of an equation, `Solve` needs all.
        for e in &mut v {
            if let Expr::Ref(i) = e
                && op != Op::Solve
                && matches!(self.s.kind(*i), Kind::Line | Kind::Conic)
            {
                *e = Expr::Call(*i, 0, Box::new(Expr::Var(0)));
            }
        }
        let k = v.iter().map(|e| e.kind(self.s)).collect::<Result<Vec<_>, _>>()?;
        let formula = |k: Kind| matches!(k, Kind::Num | Kind::Angle | Kind::Formula);
        let unknown = |e: &Expr| matches!(e, Expr::Var(_) | Expr::Letter(_));
        let fixed = |i: usize| self.is_num(&v[i]) && letters(&v[i]).is_empty();
        let fits = !v.is_empty() && match op {
            Op::Derivative => formula(k[0]) && match v.len() {
                1 => true,
                2 => unknown(&v[1]) || fixed(1),
                n => n == 3 && unknown(&v[1]) && fixed(2),
            },
            Op::Antiderivative => formula(k[0]) && v.iter().skip(1).all(unknown),
            // Numbers only as the two ends of a range
            Op::Solve => {
                let n = (0..v.len()).filter(|&i| fixed(i)).count();
                k.iter().all(|&k| formula(k) || matches!(k, Kind::Bool | Kind::Line | Kind::Circle | Kind::Conic)) && (n == 0 || n == 2 && crate::algebra::command::range(&v, self.s).is_some())
            }
            op if op.is_limit() => {
                let to = v.len() - 1;
                let x = limit_letter(&v);
                (1..3).contains(&to) && formula(k[0]) && (to == 1 || unknown(&v[1])) && formula(k[to]) && !letters(&v[to]).contains(&x) && (op == Op::Limit || v[to].infinite().is_none())
            }
            _ => v.len() == 1 && formula(k[0]),
        };
        if !fits {
            let k: Vec<_> = k.iter().map(|k| k.name()).collect();
            return err("arguments", format!("{n}({})", k.join(", ")));
        }
        let own = op.is_limit().then(|| limit_letter(&v));
        let x = |e: &Expr| letters(e).iter().all(|l| *l == Expr::Var(0) || Some(l) == own.as_ref());
        let plain = op != Op::Solve && k.iter().all(|&k| k != Kind::Formula) && v.iter().all(x);
        self.grow(0)?;
        Ok(Expr::Cmd(op, if plain { Kind::Num } else { Kind::Formula }, v))
    }
    /// `Limit(f, x→2⁺)` becomes `LimitAbove(f, x, 2)`, and the names of ∞ become a number. None if there is nothing to do.
    fn goes_to(&mut self, n: &str, op: Op, parts: &[(usize, usize)]) -> Result<Option<Op>, Error> {
        let Some(&(a, b)) = parts.last().filter(|p| p.0 < p.1) else { return Ok(None) };
        if let Some(i) = (a..b).find(|&i| self.t[i] == Tok::Sym('→')) {
            if parts.len() != 2 || i != a + 1 {
                return err("syntax", "→");
            }
            self.t[i] = Tok::Sym(',');
            return Ok(Some(op));
        }
        if let Tok::Sym(c @ ('+' | '-' | '⁺' | '⁻')) = self.t[b - 1]
            && b - a > 1
        {
            if op != Op::Limit {
                return err("arguments", format!("{n}(…{})", sign(c)));
            }
            self.t.remove(b - 1);
            return Ok(Some(if matches!(c, '+' | '⁺') { Op::LimitAbove } else { Op::LimitBelow }));
        }
        let s = match (&self.t[a], b - a) {
            (Tok::Sym('+'), 2) => 1.0,
            (Tok::Sym('-'), 2) => -1.0,
            (_, 1) => 1.0,
            _ => return Ok(None),
        };
        let is = match &self.t[b - 1] {
            Tok::Sym('∞') => true,
            Tok::Name(n) => matches!(&n.to_lowercase()[..], "infinity" | "infty" | "inf" | "oo") && self.s.lookup(n).is_none(),
            _ => false,
        };
        if !is {
            return Ok(None);
        }
        self.t.splice(a..b, [Tok::Num(s * f64::INFINITY)]);
        Ok(Some(op))
    }
    /// In `Solve(1/f = 1/b + 1/g, f)`, f is a letter, whatever else has this name in the figure. The arguments
    /// in front of it end at `to`.
    fn stands_for_itself(&self, n: &str, to: usize) -> bool {
        let letter = n.chars().count() == 1;
        (self.i + 1..to).any(|i| match &self.t[i] {
            Tok::Name(m) => m == n && self.t[i + 1] != Tok::Sym('(') || letter && m.contains(n) && func_name(m).is_none() && self.s.lookup(m).is_none(),
            _ => false,
        })
    }
    /// The variable of the functions here that are written without one, if it is not x and nothing else is a variable
    fn variable(&self, from: usize, to: usize) -> Option<String> {
        let mut out: Option<&str> = None;
        for i in from..to.min(self.t.len()) {
            let Tok::Name(n) = &self.t[i] else { continue };
            if matches!(n.as_str(), "x" | "y" | "z") {
                return None;
            }
            let f = self.s.lookup(n).or_else(|| self.s.lookup(without_primes(n).0)).filter(|&f| self.s.kind(f) == Kind::Function);
            if let Some(f) = f.filter(|_| self.t.get(i + 1) != Some(&Tok::Sym('('))) {
                let v = self.s.var_of(f);
                if v == "x" || out.is_some_and(|o| o != v) {
                    return None;
                }
                out = Some(v);
            }
        }
        out.map(String::from)
    }
    fn with_free(&mut self, op: Op, names: Vec<String>) -> Result<Vec<Expr>, Error> {
        self.i += 1;
        let equal = std::mem::replace(&mut self.equal, op == Op::Solve);
        let free = self.free.replace(names);
        let v = self.args();
        (self.equal, self.free) = (equal, free);
        v
    }
}

/// The letter that goes somewhere in the limit with these arguments: the one that is named, x, or the only one
pub fn limit_letter(v: &[Expr]) -> Expr {
    let l = letters(&v[0]);
    if v.len() > 2 { v[1].clone() } else if l.len() == 1 { l[0].clone() } else { Expr::Var(0) }
}
/// x, y and z in the arguments of a limit, if they are not what goes somewhere
fn free_vars(v: &[Expr]) -> impl Iterator<Item = Expr> {
    let x = limit_letter(v);
    v.iter().flat_map(letters).filter(move |l| *l != x && matches!(l, Expr::Var(_)))
}

fn is_number(s: &dyn Scope, e: &Expr) -> bool {
    matches!(e.kind(s), Ok(Kind::Num | Kind::Angle))
}

/// `x`, `y` and `z` are functions only in front of a bracket.
fn reserved_letter(n: &str) -> bool {
    matches!(n, "x" | "y" | "z")
}

pub fn resolve_kind(op: Op, out: Out, kinds: &[Kind]) -> Kind {
    out_kind(op, out, kinds.first().copied())
}

/// Splits a text such as `AB = {Distance(A, B)}` into literal parts and expressions.
pub fn parse_text(src: &str, s: &dyn Scope) -> (Vec<String>, Vec<Expr>) {
    let (mut lits, mut exprs) = (vec![String::new()], vec![]);
    let mut rest = src;
    while let Some(i) = rest.find('{') {
        // Braces inside a formula belong to subscripts such as A_{1}.
        let mut depth = 0;
        let Some(n) = rest[i..].char_indices().find_map(|(k, c)| {
            depth += match c {
                '{' => 1,
                '}' => -1,
                _ => 0,
            };
            (depth == 0).then_some(k)
        }) else {
            break;
        };
        let inner = &rest[i + 1..i + n];
        let last = lits.len() - 1;
        // `A_{1}` is a subscript, not a formula.
        let parsed = if rest[..i].ends_with('_') { None } else { parse(inner, s).ok() };
        match parsed {
            Some((None, Stmt::Expr(e))) => {
                lits[last].push_str(&rest[..i]);
                exprs.push(e);
                lits.push(String::new());
            }
            // The formula of a function, and `{Derivative(f)}`
            Some((None, Stmt::Function(_, e))) if matches!(e, Expr::Call(..)) || matches!(e, Expr::Cmd(op, ..) if op.is_algebra()) => {
                lits[last].push_str(&rest[..i]);
                exprs.push(match e {
                    Expr::Call(i, 0, a) if *a == Expr::Var(0) => Expr::Ref(i),
                    e => Expr::Lambda(Box::new(e)),
                });
                lits.push(String::new());
            }
            _ => lits[last].push_str(&rest[..i + n + 1]),
        }
        rest = &rest[i + n + 1..];
    }
    let last = lits.len() - 1;
    lits[last].push_str(rest);
    (lits, exprs)
}
