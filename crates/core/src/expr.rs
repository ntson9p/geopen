//! Expressions and the command language: `Circle(A, 2r + 1)`, `(1, 2)`, `x^2 + y^2 = 4`.

use crate::math::*;
use crate::ops::{Kind, Op, Out, cmd_name, eval, find_cmd, out_kind, wants_index};
use crate::value::*;

pub type Id = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Func {
    Sqrt, Sin, Cos, Tan, Asin, Acos, Atan, Abs, Floor, Ceil, Round, Ln, Log, Exp, Min, Max, X, Y, Z,
}

const FUNCS: &[(&str, Func, usize)] = &[
    ("sqrt", Func::Sqrt, 1), ("sin", Func::Sin, 1), ("cos", Func::Cos, 1), ("tan", Func::Tan, 1),
    ("asin", Func::Asin, 1), ("acos", Func::Acos, 1), ("atan", Func::Atan, 1), ("abs", Func::Abs, 1),
    ("floor", Func::Floor, 1), ("ceil", Func::Ceil, 1), ("round", Func::Round, 1), ("ln", Func::Ln, 1),
    ("log", Func::Log, 1), ("exp", Func::Exp, 1), ("min", Func::Min, 2), ("max", Func::Max, 2),
    ("x", Func::X, 1), ("y", Func::Y, 1), ("z", Func::Z, 1),
];

/// Names that objects cannot have.
pub fn reserved(name: &str) -> bool {
    matches!(name, "true" | "false" | "pi" | "π" | "e" | "x" | "y" | "z" | "xy" | "yz" | "xz") || FUNCS.iter().any(|f| f.0 == name)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Num(f64),
    Deg(Box<Expr>),
    Pi,
    E,
    Ref(Id),
    /// Coordinates `x`, `y`, `z` in an equation
    Var(u8),
    Neg(Box<Expr>),
    Bool(bool),
    Not(Box<Expr>),
    /// `+ - * / ^`, comparisons `< > ≤ ≥ ≡ ≠` (`≡` is written `==`) and `∧ ∨`
    Bin(char, Box<Expr>, Box<Expr>),
    Fn(Func, Vec<Expr>),
    Tuple(Vec<Expr>),
    Cmd(Op, Kind, Vec<Expr>),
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
}

impl Expr {
    pub fn deps(&self, out: &mut Vec<Id>) {
        match self {
            Expr::Ref(i) => {
                if !out.contains(i) {
                    out.push(*i);
                }
            }
            Expr::Deg(a) | Expr::Neg(a) | Expr::Not(a) => a.deps(out),
            Expr::Bin(_, a, b) => {
                a.deps(out);
                b.deps(out);
            }
            Expr::Fn(_, v) | Expr::Tuple(v) | Expr::Cmd(_, _, v) => v.iter().for_each(|e| e.deps(out)),
            _ => {}
        }
    }

    /// Replaces the objects it refers to.
    pub fn rename(&mut self, f: &impl Fn(Id) -> Id) {
        match self {
            Expr::Ref(i) => *i = f(*i),
            Expr::Deg(a) | Expr::Neg(a) | Expr::Not(a) => a.rename(f),
            Expr::Bin(_, a, b) => {
                a.rename(f);
                b.rename(f);
            }
            Expr::Fn(_, v) | Expr::Tuple(v) | Expr::Cmd(_, _, v) => v.iter_mut().for_each(|e| e.rename(f)),
            _ => {}
        }
    }

    pub fn has_vars(&self) -> bool {
        match self {
            Expr::Var(_) => true,
            Expr::Deg(a) | Expr::Neg(a) | Expr::Not(a) => a.has_vars(),
            Expr::Bin(_, a, b) => a.has_vars() || b.has_vars(),
            Expr::Fn(_, v) | Expr::Tuple(v) | Expr::Cmd(_, _, v) => v.iter().any(Expr::has_vars),
            _ => false,
        }
    }

    /// Picks solution 1 for commands that were written without a solution index.
    pub fn first_solution(&mut self, s: &dyn Scope) {
        match self {
            Expr::Deg(a) | Expr::Neg(a) | Expr::Not(a) => a.first_solution(s),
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
            Expr::Num(_) | Expr::Pi | Expr::E | Expr::Var(_) => K::Num,
            Expr::Deg(_) => K::Angle,
            Expr::Bool(_) => K::Bool,
            Expr::Not(a) => match a.kind(s)? {
                K::Bool => K::Bool,
                k => return err("type", format!("! {}", k.name())),
            },
            Expr::Ref(i) => s.kind(*i),
            Expr::Neg(a) => match a.kind(s)? {
                k if vecs(k) || nums(k) => k,
                k => return err("type", k.name()),
            },
            Expr::Bin(op, a, b) => {
                let (x, y) = (a.kind(s)?, b.kind(s)?);
                match op {
                    '∧' | '∨' if x == K::Bool && y == K::Bool => K::Bool,
                    '<' | '>' | '≤' | '≥' | '≡' | '≠' if nums(x) && nums(y) => {
                        // `α > 30` instead of `α > 30°` would compare with 30 radians.
                        for (k, e) in [(x, b), (y, a)] {
                            if let (K::Angle, Expr::Num(v)) = (k, &**e)
                                && *v != 0.0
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
                for a in v {
                    let k = a.kind(s)?;
                    let ok = match f {
                        Func::X | Func::Y | Func::Z => vecs(k),
                        _ => nums(k),
                    };
                    if !ok {
                        return err("type", k.name());
                    }
                }
                match f {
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
            Expr::Bool(b) => Some(Value::Bool(*b)),
            Expr::Not(a) => match a.calc(s, at)? {
                Value::Bool(b) => Some(Value::Bool(!b)),
                _ => None,
            },
            Expr::Ref(i) => Some(s.value(*i).clone()).filter(Value::is_defined),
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
            Expr::Cmd(op, _, v) => {
                let a: Vec<Value> = v.iter().map(|e| e.calc(s, at).unwrap_or(Value::Undef)).collect();
                Some(eval(*op, &a, [0.0; 3]))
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
            Expr::Var(i) => (["x", "y", "z"][*i as usize].into(), 9),
            Expr::Ref(i) => (s.name(*i).into(), 9),
            Expr::Neg(e) => (format!("-{}", wrap(e, 6)), 4),
            Expr::Bool(b) => (b.to_string(), 9),
            Expr::Not(e) => (format!("!{}", wrap(e, 9)), 9),
            Expr::Bin(op, a, b) => match op {
                '∨' => (format!("{} || {}", wrap(a, 1), wrap(b, 2)), 1),
                '∧' => (format!("{} && {}", wrap(a, 2), wrap(b, 3)), 2),
                '<' | '>' | '≤' | '≥' | '≡' | '≠' => (format!("{} {} {}", wrap(a, 4), shown_op(*op), wrap(b, 4)), 3),
                '+' => (format!("{} + {}", wrap(a, 4), wrap(b, 5)), 4),
                '-' => (format!("{} - {}", wrap(a, 4), wrap(b, 5)), 4),
                '*' => (format!("{} * {}", wrap(a, 5), wrap(b, 6)), 5),
                '/' => (format!("{} / {}", wrap(a, 5), wrap(b, 6)), 5),
                _ => (format!("{}^{}", wrap(a, 8), wrap(b, 7)), 7),
            },
            Expr::Fn(f, v) => {
                let n = FUNCS.iter().find(|x| x.1 == *f).map_or("", |x| x.0);
                (format!("{n}({})", list(v)), 9)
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
    format!("{}({})", cmd_name(op, &kinds), args.iter().map(|e| e.show(s)).collect::<Vec<_>>().join(", "))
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
    let v = if v == 0.0 { 0.0 } else { v };
    format!("{v}")
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Name(String),
    Str(String),
    Sym(char),
    End,
}

fn lex(src: &str) -> Result<Vec<Tok>, Error> {
    let c: Vec<char> = src.chars().collect();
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
                    i = k;
                    while i < c.len() && c[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            let t: String = c[s..i].iter().collect();
            match t.parse::<f64>() {
                Ok(v) if v.is_finite() => out.push(Tok::Num(v)),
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
        } else if let Some((_, sym)) = [("<=", '≤'), (">=", '≥'), ("==", '≡'), ("!=", '≠'), ("<>", '≠'), ("&&", '∧'), ("||", '∨')]
            .iter()
            .find(|(t, _)| t.chars().eq(c[i..].iter().copied().take(2)))
        {
            out.push(Tok::Sym(*sym));
            i += 2;
        } else {
            out.push(Tok::Sym(match ch {
                '−' | '–' => '-',
                '×' | '·' | '⋅' => '*',
                '÷' => '/',
                '²' => {
                    out.push(Tok::Sym('^'));
                    out.push(Tok::Num(2.0));
                    i += 1;
                    continue;
                }
                '+' | '-' | '*' | '/' | '^' | '(' | ')' | ',' | ';' | '=' | ':' | '°' => ch,
                '<' | '>' | '≤' | '≥' | '≠' | '∧' | '∨' | '!' => ch,
                '¬' => '!',
                _ => return err("syntax", ch),
            }));
            i += 1;
        }
    }
    out.push(Tok::End);
    Ok(out)
}

/// Length of the object name at the start: a letter, then letters, digits, primes and
/// one subscript such as `_12` or `_{12}`.
fn name_len(c: &[char]) -> Option<usize> {
    if !c.first()?.is_alphabetic() {
        return None;
    }
    let mut i = 1;
    while i < c.len() && (c[i].is_alphanumeric() && !matches!(c[i], '²' | '³')) {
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
            while i < c.len() && c[i].is_alphanumeric() && !matches!(c[i], '²' | '³') {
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
}

const HIGHEST: usize = 400;

/// Parses `[name =|:] definition`.
pub fn parse(src: &str, s: &dyn Scope) -> Result<(Option<String>, Stmt), Error> {
    if src.len() > 100_000 {
        return err("syntax", "too long");
    }
    let mut p = Parser { t: lex(src)?, i: 0, s, depth: 0, high: 0 };
    let mut name = None;
    if let (Tok::Name(n), Tok::Sym(c @ ('=' | ':'))) = (&p.t[0], p.t.get(1).unwrap_or(&Tok::End)) {
        // `y = 2x` is an equation, `r = 3` a definition.
        if *c == ':' || !matches!(n.as_str(), "x" | "y" | "z" | "xy" | "yz" | "xz") {
            name = Some(n.clone());
            p.i = 2;
            // `c: r = 3` is not useful, but `c := …` is common.
            if *c == ':' && p.peek() == &Tok::Sym('=') {
                p.i = 3;
            }
        }
    }
    if let Tok::Str(t) = p.peek().clone() {
        p.i += 1;
        return if p.peek() == &Tok::End { Ok((name, Stmt::Text(t))) } else { err("syntax", t) };
    }
    let e = p.logic()?;
    if p.eat('=') {
        let r = p.expr()?;
        p.end()?;
        return if e.has_vars() || r.has_vars() { Ok((name, Stmt::Equation(e, r))) } else { err("equation", src) };
    }
    p.end()?;
    if e.has_vars() {
        return err("equation", src);
    }
    Ok((name, Stmt::Expr(e)))
}

/// Reads a condition such as `a > 2 && b`. A single `=` compares here as well.
pub fn parse_condition(src: &str, s: &dyn Scope) -> Result<Expr, Error> {
    if src.len() > 100_000 {
        return err("syntax", "too long");
    }
    let t = lex(src)?.into_iter().map(|t| if t == Tok::Sym('=') { Tok::Sym('≡') } else { t }).collect();
    let mut p = Parser { t, i: 0, s, depth: 0, high: 0 };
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
            Tok::Str(s) => err("syntax", s.clone()),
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
        while let Some(op) = ['<', '>', '≤', '≥', '≡', '≠'].into_iter().find(|&c| self.eat(c)) {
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
            } else if matches!(self.peek(), Tok::Name(_) | Tok::Sym('(')) {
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
        loop {
            v.push(self.logic()?);
            self.grow(high)?;
            high = self.high - 1;
            if !(self.eat(',') || self.eat(';')) {
                self.need(')')?;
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
            Tok::Sym('(') => {
                let mut v = self.args()?;
                match v.len() {
                    1 => Ok(v.remove(0)),
                    2 | 3 => Ok(Expr::Tuple(v)),
                    _ => err("syntax", "( )"),
                }
            }
            Tok::Name(n) => self.named(n),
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
            Tok::Sym(c) => err("syntax", sign(c)),
            Tok::Str(s) => err("syntax", s),
        }
    }

    fn named(&mut self, n: String) -> Result<Expr, Error> {
        let call = self.peek() == &Tok::Sym('(');
        if call {
            if let Some(f) = FUNCS.iter().find(|f| f.0 == n) {
                let open = self.i;
                self.i += 1;
                let v = self.args()?;
                if v.len() != f.2 {
                    return err("arguments", n);
                }
                // `x(A)` is the coordinate of a point, `x(x - 2)` a product.
                let var = ["x", "y", "z"].iter().position(|v| *v == n);
                if let Some(i) = var.filter(|_| matches!(v[0].kind(self.s), Ok(Kind::Num | Kind::Angle))) {
                    self.i = open;
                    self.high = 0;
                    return Ok(Expr::Var(i as u8));
                }
                return Ok(Expr::Fn(f.1, v));
            }
            // Also when an object has the same name
            if crate::ops::is_cmd(&n) {
                self.i += 1;
                let v = self.args()?;
                let kinds = v.iter().map(|e| e.kind(self.s)).collect::<Result<Vec<_>, _>>()?;
                return match find_cmd(&n, &kinds) {
                    Some((op, out, _)) => Ok(Expr::Cmd(op, resolve_kind(op, out, &kinds), v)),
                    None => {
                        let k: Vec<_> = kinds.iter().map(|k| k.name()).collect();
                        err("arguments", format!("{n}({})", k.join(", ")))
                    }
                };
            }
        }
        if let Some(i) = self.s.lookup(&n) {
            return Ok(Expr::Ref(i));
        }
        match n.as_str() {
            "true" => Ok(Expr::Bool(true)),
            "false" => Ok(Expr::Bool(false)),
            "pi" | "π" => Ok(Expr::Pi),
            "e" => Ok(Expr::E),
            "x" => Ok(Expr::Var(0)),
            "y" => Ok(Expr::Var(1)),
            "z" => Ok(Expr::Var(2)),
            // "xy" means x·y in an equation
            "xy" | "yz" | "xz" => {
                let v = |c: char| Box::new(Expr::Var(c as u8 - b'x'));
                let mut c = n.chars();
                Ok(Expr::Bin('*', v(c.next().unwrap_or('x')), v(c.next().unwrap_or('y'))))
            }
            _ if call && n.len() > 1 => err("command", n),
            _ => err("unknown", n),
        }
    }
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
            _ => lits[last].push_str(&rest[..i + n + 1]),
        }
        rest = &rest[i + n + 1..];
    }
    let last = lits.len() - 1;
    lits[last].push_str(rest);
    (lits, exprs)
}
