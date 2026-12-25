//! Human-readable values.

use crate::expr::{Expr, Func, Id, Scope, show_num};
use crate::math::*;
use crate::ops::{Kind, Op};
use crate::value::*;

/// Rounds to `d` decimals without trailing zeros and without "-0". The numbers of the machine have not
/// more than 14 digits that can be trusted.
pub fn number(v: f64, d: usize) -> String {
    if v.abs() >= 1e15 {
        return format!("{v:.3e}");
    }
    let d = if v.abs() < 100.0 { d.min(13) } else { d.min(13usize.saturating_sub(v.abs().log10() as usize)) };
    let s = format!("{v:.d$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    if s == "-0" || s.is_empty() { "0".into() } else { s.replace('-', "−") }
}

pub fn point(p: V3, d: usize) -> String {
    let n = |v| number(v, d);
    if p.z == 0.0 {
        format!("({}, {})", n(p.x), n(p.y))
    } else {
        format!("({}, {}, {})", n(p.x), n(p.y), n(p.z))
    }
}

/// Sum of `coefficient · symbol`, skipping zeros: `2x − y + 3`.
fn sum(t: &[(f64, &str)], d: usize) -> String {
    let mut out = String::new();
    for &(k, s) in t {
        let a = number(k.abs(), d);
        if a == "0" {
            continue;
        }
        let a = if a == "1" && !s.is_empty() { String::new() } else { a };
        out += match (out.is_empty(), k < 0.0) {
            (true, false) => "",
            (true, true) => "−",
            (false, false) => " + ",
            (false, true) => " − ",
        };
        out += &a;
        out += s;
    }
    if out.is_empty() { "0".into() } else { out }
}

/// `(x − 2)²` or `x²`.
fn square(v: &str, c: f64, d: usize) -> String {
    match number(c.abs(), d).as_str() {
        "0" => format!("{v}²"),
        a if c < 0.0 => format!("({v} + {a})²"),
        a => format!("({v} − {a})²"),
    }
}

/// Scales coefficients so that equations look like the ones in a textbook. `vars` are the
/// places that belong to each variable: at least one of them must stay visible. What is smaller
/// than the part `noise` of the largest one is nothing but rounding.
fn tidy(k: &mut [f64], vars: &[&[usize]], d: usize, noise: f64) {
    // A number without a variable can be as large as it likes: y = 0.001 x + 1000000
    let max = vars.iter().flat_map(|v| v.iter()).fold(0.0f64, |m, &i| m.max(k[i].abs()));
    k.iter_mut().filter(|v| v.abs() <= noise * max).for_each(|v| *v = 0.0);
    let Some(first) = k.iter().copied().find(|v| *v != 0.0) else { return };
    // Small whole numbers if possible, otherwise a leading 1.
    let base = k.iter().filter(|v| **v != 0.0).fold(f64::INFINITY, |m, v| m.min(v.abs()));
    let mut f = 1.0 / first;
    let least = vars.iter().map(|v| v.iter().fold(0.0f64, |m, &i| m.max(k[i].abs()))).filter(|&v| v > 0.0).fold(f64::INFINITY, f64::min);
    if least * f.abs() < 10f64.powi(1 - d as i32).clamp(1e-3, 1.0) {
        f = first.signum() / least;
    }
    for m in 1..=12 {
        let s = m as f64 / base;
        if k.iter().all(|v| (v * s - (v * s).round()).abs() < 1e-6 && (v * s).abs() < 1e5) {
            f = s * first.signum();
            break;
        }
    }
    for v in k.iter_mut() {
        *v *= f;
        if (*v - v.round()).abs() < 1e-6 && v.round() != 0.0 {
            *v = v.round();
        }
    }
}

pub fn value(v: &Value, d: usize) -> String {
    match v {
        Value::Undef => "?".into(),
        Value::Num(n) if n.unit == Unit::Angle => degrees(n.v, d),
        Value::Num(n) => number(n.v, d),
        Value::Area(a) => number(a.v, d),
        Value::Bool(b) => b.to_string(),
        Value::Text { s, .. } => s.clone(),
        Value::Point(p) => point(*p, d),
        Value::Vector { v, .. } => point(*v, d),
        Value::Angle(a) => degrees(a.v, d),
        Value::Line(l) => match l.ext {
            Extent::Segment => number(l.d.len(), d),
            _ if l.d.z == 0.0 && l.p.z == 0.0 => {
                let mut k = [l.d.y, -l.d.x, l.d.y * l.p.x - l.d.x * l.p.y];
                tidy(&mut k, &[&[0], &[1]], d, 1e-12);
                format!("{} = {}", sum(&[(k[0], "x"), (k[1], "y")], d), number(k[2], d))
            }
            _ => {
                let mut k = [l.d.x, l.d.y, l.d.z];
                tidy(&mut k, &[&[0], &[1], &[2]], d, 1e-12);
                format!("{} + λ {}", point3(l.p, d), point3(v3(k[0], k[1], k[2]), d))
            }
        },
        Value::Plane(p) => {
            let mut k = [p.n.x, p.n.y, p.n.z, p.n.dot(p.p)];
            tidy(&mut k, &[&[0], &[1], &[2]], d, 1e-12);
            format!("{} = {}", sum(&[(k[0], "x"), (k[1], "y"), (k[2], "z")], d), number(k[3], d))
        }
        Value::Conic(c) => conic(c, d),
        Value::Polygon(p) => number(polygon_area(p), d),
        Value::Curve { runs, closed: true } => number(runs.iter().map(|r| polygon_area(r)).sum(), d),
        Value::Curve { .. } => String::new(),
        Value::Function(f) => f.text.clone(),
        Value::Sphere { c, r } => format!(
            "{} + {} + {} = {}",
            square("x", c.x, d), square("y", c.y, d), square("z", c.z, d), number(r * r, d)
        ),
        Value::Solid(s) => number(s.volume(), d),
    }
}

/// A formula as it is written by hand, with the present values of its sliders: `2x² − 1`
pub fn formula(e: &Expr, s: &dyn Scope) -> String {
    write(e, s).0
}

/// The same with the names of the sliders: `ax² − 1`
pub fn formula_with_names(e: &Expr, s: &dyn Scope) -> String {
    write(e, &Named(s)).0
}

/// A scope in which every number stands for its name
struct Named<'a>(&'a dyn Scope);

impl Scope for Named<'_> {
    fn lookup(&self, name: &str) -> Option<Id> {
        self.0.lookup(name)
    }
    fn kind(&self, id: Id) -> Kind {
        self.0.kind(id)
    }
    fn value(&self, _: Id) -> &Value {
        &Value::Undef
    }
    fn name(&self, id: Id) -> &str {
        self.0.name(id)
    }
    fn var(&self) -> &str {
        self.0.var()
    }
    fn digits(&self) -> usize {
        self.0.digits()
    }
}

/// Slider values are rounded, unless they are short.
pub fn short(v: f64, d: usize) -> String {
    let n = (d..=6).find(|&n| number(v, n).replace('−', "-").parse() == Ok(v)).unwrap_or(d);
    number(v, n)
}

/// The text and how strongly it holds together: 1 comparison, 2 sum, 3 product, 4 number in front of a letter, 5 power, 6 letter
fn write(e: &Expr, s: &dyn Scope) -> (String, u8) {
    let at = |e: &Expr, min: u8| {
        let (t, k) = write(e, s);
        if k < min { format!("({t})") } else { t }
    };
    let num = |v: f64, t: String| (t, if v < 0.0 { 2 } else { 6 });
    match e {
        Expr::Num(v) => num(*v, show_num(*v).replace('-', "−")),
        Expr::Pi => ("π".into(), 6),
        Expr::E => ("e".into(), 6),
        Expr::Var(_) => (s.var().into(), 6),
        Expr::Deg(a) => (format!("{}°", at(a, 6)), 5),
        Expr::Ref(i) => match s.value(*i).number() {
            Some(v) => num(v, short(v, s.digits())),
            None => (s.name(*i).into(), 6),
        },
        Expr::Neg(a) => (format!("−{}", at(a, 3)), 2),
        Expr::Bin(op @ ('+' | '-'), a, b) => {
            let (l, (r, k)) = (write(a, s), write(b, s));
            // `x² + −3x` is x² − 3x.
            let (minus, r) = match r.strip_prefix('−').filter(|r| k == 2 && !r.contains([' '])) {
                Some(r) => (*op == '+', r.to_string()),
                None => (*op == '-', if k < 2 || k == 2 && *op == '-' { format!("({r})") } else { r }),
            };
            if l.0 == "0" {
                return if minus { (format!("−{r}"), 2) } else { (r, 2) };
            }
            if r == "0" {
                return l;
            }
            (format!("{} {} {r}", if l.1 < 2 { format!("({})", l.0) } else { l.0 }, if minus { '−' } else { '+' }), 2)
        }
        Expr::Bin('*', a, b) => {
            let ((l, i), (r, j)) = (write(a, s), write(b, s));
            // 0 · x is 0, but 0 · ln(x) has no value for x < 0.
            if (l == "0" || r == "0") && e.degree().is_some() {
                return ("0".into(), 6);
            }
            if l == "1" {
                return (r, j);
            }
            if l == "−1" {
                return (format!("−{}", if j < 3 { format!("({r})") } else { r }), 2);
            }
            let digit = |t: &str| t.starts_with(|c: char| c.is_ascii_digit() || c == '.');
            let minus = i == 2 && l.starts_with('−') && !l.contains(' ');
            let l = if i < 3 && !minus { format!("({l})") } else { l };
            let r = if j < 3 { format!("({r})") } else { r };
            // `ax²`, but `a·sin(x)`
            let short = matches!(last(a), Expr::Ref(i) if l.ends_with(s.name(*i)) && s.name(*i).chars().count() == 1)
                && match &**b {
                    Expr::Var(_) => true,
                    Expr::Bin('^', x, _) => matches!(**x, Expr::Var(_)),
                    _ => false,
                };
            let joined = l.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '−')) && !digit(&r) || r.starts_with('(') || short;
            (format!("{l}{}{r}", if joined { "" } else { "·" }), if minus { 2 } else { 3 })
        }
        Expr::Bin('/', a, b) => (format!("{}/{}", at(a, 3), at(b, 5)), 3),
        Expr::Bin('^', a, b) => {
            let up = match **b {
                Expr::Num(n) if n.fract() == 0.0 && n.abs() < 1000.0 => {
                    let t: String = show_num(n).chars().map(|c| if c == '-' { '⁻' } else { ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'][c.to_digit(10).unwrap_or(0) as usize] }).collect();
                    t
                }
                _ => format!("^{}", at(b, 6)),
            };
            let l = match &**a {
                // sin²(x)
                Expr::Fn(f, v) if v.len() == 1 && !up.starts_with(['^', '⁻']) && !matches!(f, Func::Sqrt | Func::Cbrt | Func::Abs) => {
                    let (n, x) = (word(*f), write(&v[0], s).0);
                    return (format!("{n}{up}({x})"), 5);
                }
                a => at(a, 6),
            };
            (format!("{l}{up}"), 5)
        }
        Expr::Bin('≡', a, b) => (format!("{} = {}", at(a, 2), at(b, 2)), 1),
        Expr::Bin(op @ ('<' | '>' | '≤' | '≥' | '≠'), a, b) => (format!("{} {op} {}", at(a, 2), at(b, 2)), 1),
        Expr::Bin('∧', a, b) => match (&**a, &**b) {
            (Expr::Bin(o @ ('<' | '≤' | '>' | '≥'), x, m), Expr::Bin(p @ ('<' | '≤' | '>' | '≥'), n, y)) if m == n && matches!(o, '<' | '≤') == matches!(p, '<' | '≤') => {
                (format!("{} {o} {} {p} {}", at(x, 2), at(m, 2), at(y, 2)), 1)
            }
            _ => (format!("{} ∧ {}", at(a, 1), at(b, 1)), 1),
        },
        Expr::Bin('∨', a, b) => (format!("{} ∨ {}", at(a, 1), at(b, 1)), 0),
        Expr::Bin(op, a, b) => (format!("{} {op} {}", at(a, 6), at(b, 6)), 0),
        Expr::Bool(b) => (b.to_string(), 6),
        Expr::Not(a) => (format!("¬{}", at(a, 6)), 5),
        Expr::Fn(Func::Abs, v) if v.len() == 1 => (format!("|{}|", write(&v[0], s).0), 6),
        Expr::Fn(f @ (Func::Sqrt | Func::Cbrt), v) if v.len() == 1 => {
            let a = &v[0];
            let (t, k) = write(a, s);
            (format!("{}{}", if *f == Func::Sqrt { '√' } else { '∛' }, if k < 6 || t.chars().count() > 1 && !matches!(a, Expr::Num(_)) { format!("({t})") } else { t }), 6)
        }
        Expr::Call(i, d, a) => (format!("{}{}({})", s.name(*i), "′".repeat(*d as usize), write(a, s).0), 6),
        Expr::Lambda(a) => write(a, s),
        Expr::Cmd(Op::If, _, v) if v.len() == 2 => (format!("{}, {}", write(&v[1], s).0, write(&v[0], s).0), 0),
        Expr::Cmd(Op::If, _, v) => {
            let part = |p: &[Expr]| match p {
                [c, a] => format!("{}, {}", write(a, s).0, write(c, s).0),
                _ => write(&p[0], s).0,
            };
            (format!("{{{}}}", v.chunks(2).map(part).collect::<Vec<_>>().join("; ")), 6)
        }
        Expr::Cmd(..) | Expr::Tuple(_) | Expr::Fn(Func::X | Func::Y | Func::Z, _) => match e.eval(s).number() {
            Some(v) => num(v, short(v, s.digits())),
            None => (e.show(s), 6),
        },
        Expr::Fn(f, v) => (format!("{}({})", word(*f), v.iter().map(|e| write(e, s).0).collect::<Vec<_>>().join(", ")), 6),
    }
}

/// The last factor of a product
fn last(e: &Expr) -> &Expr {
    if let Expr::Bin('*', _, b) | Expr::Neg(b) = e { last(b) } else { e }
}

fn word(f: Func) -> &'static str {
    match f {
        Func::Asin => "arcsin",
        Func::Acos => "arccos",
        Func::Atan => "arctan",
        f => f.name(),
    }
}

fn point3(p: V3, d: usize) -> String {
    format!("({}, {}, {})", number(p.x, d), number(p.y, d), number(p.z, d))
}

pub fn degrees(a: f64, d: usize) -> String {
    number(a * 180.0 / PI, d) + "°"
}

/// The equation of a conic in the drawing plane: the factors of x², xy, y², x and y, and the number
/// on the other side
pub fn equation(c: &Conic) -> [f64; 6] {
    let q = c.implicit();
    let (u, v, o) = (c.u, c.v, c.c);
    let (ou, ov) = (o.dot(u), o.dot(v));
    [
        q[0] * u.x * u.x + q[2] * v.x * v.x,
        2.0 * (q[0] * u.x * u.y + q[2] * v.x * v.y),
        q[0] * u.y * u.y + q[2] * v.y * v.y,
        -2.0 * (q[0] * ou * u.x + q[2] * ov * v.x) + q[3] * u.x,
        -2.0 * (q[0] * ou * u.y + q[2] * ov * v.y) + q[3] * u.y,
        -(q[0] * ou * ou + q[2] * ov * ov - q[3] * ou + q[5]),
    ]
}

fn conic(c: &Conic, d: usize) -> String {
    if c.arc.is_some() {
        return number(c.length().unwrap_or(0.0), d);
    }
    if c.n().z.abs() < 1.0 - 1e-12 || c.c.z != 0.0 {
        return if c.is_circle() { format!("r = {}", number(c.a, d)) } else { String::new() };
    }
    if c.is_circle() {
        return format!("{} + {} = {}", square("x", c.c.x, d), square("y", c.c.y, d), number(c.a * c.a, d));
    }
    let mut k = equation(c);
    tidy(&mut k, &[&[0, 1, 3], &[2, 1, 4]], d, 1e-9);
    format!(
        "{} = {}",
        sum(&[(k[0], "x²"), (k[1], "xy"), (k[2], "y²"), (k[3], "x"), (k[4], "y")], d),
        number(k[5], d)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_like_a_textbook() {
        let l = |a: V3, b: V3| value(&Value::Line(Line { p: a, d: b - a, ext: Extent::Line }), 2);
        assert_eq!(l(v3(0.0, 1.0, 0.0), v3(1.0, 3.0, 0.0)), "2x − y = −1");
        assert_eq!(l(ORIGIN, v3(1.0, 0.0, 0.0)), "y = 0");
        let c = Conic::circle(v3(1.0, -2.0, 0.0), 2.0, Z);
        assert_eq!(value(&Value::Conic(c), 2), "(x − 1)² + (y + 2)² = 4");
        assert_eq!(number(-0.001, 2), "0");
        assert_eq!(number(1200.0, 2), "1200");
        assert_eq!(number(1e11 / 11.0, 12), "9090909090.9091");
        // The tangent of x³ at 1000 is not vertical.
        let steep = Value::Line(Line { p: V3 { x: 1000.0, y: 1e9, z: 0.0 }, d: V3 { x: 1.0, y: 3e6, z: 0.0 }, ext: Extent::Line });
        assert_eq!((value(&steep, 2), value(&steep, 10)), ("3000000x − y = 2000000000".into(), "3000000x − y = 2000000000".into()));
        assert_eq!(number(123456789012345.0, 5), "123456789012345");
        let e = Conic { kind: ConicKind::Ellipse, c: ORIGIN, u: X, v: Y, a: 5.0, b: 3.0, arc: None, sector: false };
        assert_eq!(value(&Value::Conic(e), 2), "9x² + 25y² = 225");
    }
}
