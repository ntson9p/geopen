//! Human-readable values.

use crate::algebra::command::{Fail, answer};
use crate::expr::{Expr, Func, Id, Scope, show_num};
use crate::math::*;
use crate::ops::{Kind, Op};
use crate::value::*;

/// Rounds to `d` decimals without trailing zeros and without "-0". The numbers of the machine have not
/// more than 14 digits that can be trusted.
pub fn number(v: f64, d: usize) -> String {
    if v.abs() >= 1e15 && v.is_finite() {
        // 2.688·10⁴³: e is a number here, so nobody should read 2.688e43.
        return powers_of_ten(v, d.clamp(3, 13));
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
        Value::Formula(f) => f.text.clone(),
        Value::Study(s) => s.line(d),
        Value::Sphere { c, r } => format!(
            "{} + {} + {} = {}",
            square("x", c.x, d), square("y", c.y, d), square("z", c.z, d), number(r * r, d)
        ),
        Value::Solid(s) => number(s.volume(), d),
    }
}

/// A formula as it is written by hand, with the present values of its sliders: `2x² − 1`
pub fn formula(e: &Expr, s: &dyn Scope) -> String {
    write(e, s).whole()
}

/// The same with the names of the sliders: `ax² − 1`
pub fn formula_with_names(e: &Expr, s: &dyn Scope) -> String {
    write(e, &Named(s)).whole()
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
    fn var(&self) -> &str {
        self.0.var()
    }
    fn var_of(&self, id: Id) -> &str {
        self.0.var_of(id)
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

/// A part of a formula
struct Part {
    /// Without a minus in front
    t: String,
    /// How strongly it holds together: 0 pieces, 1 comparison, 2 sum, 3 product, 5 power or root, 6 letter
    k: u8,
    /// Is there a minus in front of a single product?
    minus: bool,
    /// Its value if it is a fixed number, and whether that is the value of a slider
    v: Option<f64>,
    slider: bool,
}

impl Part {
    fn new(t: impl Into<String>, k: u8) -> Part {
        Part { t: t.into(), k, minus: false, v: None, slider: false }
    }
    fn number(v: f64, t: String) -> Part {
        let minus = t.starts_with('−');
        Part { t: t.trim_start_matches('−').into(), k: 6, minus, v: Some(v), slider: false }
    }
    fn whole(self) -> String {
        if self.minus { format!("−{}", self.t) } else { self.t }
    }
    /// In brackets if it holds together less than `min`
    fn at(self, min: u8) -> String {
        if (if self.minus { 2 } else { self.k }) < min { format!("({})", self.whole()) } else { self.whole() }
    }
    fn neg(self) -> Part {
        let v = self.v.map(|v| -v);
        if self.minus {
            return Part { minus: false, v, ..self };
        }
        if v == Some(0.0) {
            return self;
        }
        if self.k < 3 { Part { minus: true, ..Part::new(format!("({})", self.t), 6) } } else { Part { minus: true, v, ..self } }
    }
}

/// Has it a value for every x?
fn everywhere(e: &Expr, s: &dyn Scope) -> bool {
    match e {
        Expr::Num(_) | Expr::Pi | Expr::E | Expr::Var(_) | Expr::Letter(_) | Expr::Big(_) | Expr::Near(_) => true,
        Expr::Ref(i) => s.value(*i).number().is_some(),
        Expr::Neg(a) | Expr::Deg(a) => everywhere(a, s),
        Expr::Bin('+' | '-' | '*', a, b) => everywhere(a, s) && everywhere(b, s),
        Expr::Bin('^', a, n) => everywhere(a, s) && matches!(**n, Expr::Num(n) if n > 0.0 && n.fract() == 0.0),
        Expr::Fn(f, v) => {
            use Func::*;
            matches!(f, Sin | Cos | Exp | Abs | Atan | Sinh | Cosh | Tanh | Floor | Ceil | Round | Sign | Cbrt | Min | Max) && v.iter().all(|a| everywhere(a, s))
        }
        _ => false,
    }
}

fn write(e: &Expr, s: &dyn Scope) -> Part {
    let at = |e: &Expr, min: u8| write(e, s).at(min);
    let all = |e: &Expr| write(e, s).whole();
    // x > 1.32…: this number has no end. The same for 0.75… + 2kπ.
    let side = |e: &Expr| match e {
        Expr::Bin('+', n, t) if let Some(n) = endless(n, s.digits()) => format!("{n} + {}", at(t, 2)),
        e => endless(e, s.digits()).unwrap_or_else(|| at(e, 2)),
    };
    // The value of a slider
    let slider = |v: f64| Part { slider: true, ..Part::number(v, short(v, s.digits())) };
    match e {
        Expr::Num(v) => Part::number(*v, show_num(*v).replace('-', "−")),
        Expr::Near(v) => slider(*v),
        Expr::Letter(c) => Part::new(&**c, 6),
        Expr::Big(r) if let Some(t) = r.decimal() => Part::number(r.interval().mid(), t.replace('-', "−")),
        Expr::Big(r) => Part { minus: r.sign() < 0, ..Part::new(format!("{}/{}", r.n.abs(), r.d), 3) },
        Expr::Pi => Part::new("π", 6),
        Expr::E => Part::new("e", 6),
        Expr::Var(0) => Part::new(s.var(), 6),
        Expr::Var(i) => Part::new(if *i == 1 { "y" } else { "z" }, 6),
        Expr::Deg(a) => Part::new(format!("{}°", at(a, 6)), 5),
        Expr::Ref(i) => s.value(*i).number().map_or_else(|| Part::new(s.name(*i), 6), slider),
        Expr::Neg(a) => write(a, s).neg(),
        Expr::Bin(op @ ('+' | '-'), a, b) => {
            let (l, r) = (write(a, s), write(b, s));
            if r.v == Some(0.0) {
                return l;
            }
            let r = if *op == '-' { r.neg() } else { r };
            if l.v == Some(0.0) {
                return r;
            }
            let l = l.at(2);
            // `x² + −3x + 1` is x² − 3x + 1.
            let r = if r.minus || r.k >= 2 { r.whole() } else { format!("({})", r.t) };
            Part::new(match r.strip_prefix('−') {
                Some(r) => format!("{l} − {r}"),
                None => format!("{l} + {r}"),
            }, 2)
        }
        Expr::Bin('*', a, b) => {
            let (l, r) = (write(a, s), write(b, s));
            // 0 · x is 0, but 0 · ln(x) has no value for x < 0.
            if l.v == Some(0.0) && everywhere(b, s) || r.v == Some(0.0) && everywhere(a, s) {
                return Part { slider: l.slider || r.slider, ..Part::number(0.0, "0".into()) };
            }
            if l.v == Some(1.0) {
                return r;
            }
            if l.v == Some(-1.0) {
                return r.neg();
            }
            if let (Some(x), Some(y), true) = (l.v, r.v, l.slider || r.slider) {
                // `2 · 1.5 x` is 3x, if that is not rounded.
                let v = (x * y * 1e12).round() / 1e12;
                let t = short(v, s.digits());
                if t.replace('−', "-").parse() == Ok(v) {
                    return slider(v);
                }
            }
            if r.v == Some(1.0) && r.slider {
                return l;
            }
            // 3⁴√5 is 3⁴ · √5.
            let digit = |t: &str| t.starts_with(|c: char| c.is_ascii_digit() || c == '.' || UP.contains(&c));
            let minus = l.minus;
            let number = l.v.is_some();
            let l = if l.k < 3 { format!("({})", l.t) } else { l.t };
            let r = r.at(3);
            // `ax²`, but `a·sin(x)`
            let letter = |e: &Expr| match e {
                Expr::Var(_) => true,
                Expr::Letter(c) => c.chars().count() == 1,
                _ => false,
            };
            let power = |e: &Expr| if let Expr::Bin('^', x, n) = e { letter(x) && matches!(**n, Expr::Num(n) if n.fract() == 0.0 && n >= 0.0) } else { letter(e) };
            let short = (matches!(last(a), Expr::Ref(i) if l.ends_with(s.name(*i)) && s.name(*i).chars().count() == 1) || power(last(a)))
                && match &**b {
                    Expr::Bin('^', x, _) => letter(x),
                    // 2kπ
                    Expr::Pi => letter(last(a)),
                    e => letter(e),
                };
            // Everybody reads `x/2(x + 1)` in another way.
            // l·n is not ln.
            let run: String = {
                let mut v: Vec<char> = l.chars().rev().take_while(|c| c.is_alphabetic()).collect();
                v.reverse();
                v.extend(r.chars().take_while(|c| c.is_alphabetic()));
                v.into_iter().collect()
            };
            let short = short && !crate::expr::has_name_inside(&run);
            let joined = number && !digit(&r) || r.starts_with('(') && !l.contains(['/', '√', '∛', '^']) && !crate::expr::FOREIGN.contains(&&run[..]) || short;
            Part { minus, ..Part::new(format!("{l}{}{r}", if joined { "" } else { "·" }), 3) }
        }
        Expr::Bin('/', a, b) => {
            let (l, r) = (write(a, s), write(b, s));
            if r.v == Some(1.0) && r.slider {
                return l;
            }
            let minus = l.minus;
            let l = if l.k < 3 { format!("({})", l.t) } else { l.t };
            Part { minus, ..Part::new(format!("{l}/{}", r.at(5)), 3) }
        }
        Expr::Bin('^', a, b) => {
            let r = write(b, s);
            if r.v == Some(1.0) && r.slider {
                return write(a, s);
            }
            let up = match r.v {
                Some(n) if n.fract() == 0.0 && n.abs() < 1000.0 => {
                    raised(&show_num(n))
                }
                _ => format!("^{}", r.at(6)),
            };
            if let Expr::Fn(f, v) = &**a
                && v.len() == 1
                && !up.starts_with(['^', '⁻'])
                && !matches!(f, Func::Sqrt | Func::Cbrt | Func::Abs | Func::X | Func::Y | Func::Z)
            {
                // sin²(x)
                return Part::new(format!("{}{up}({})", word(*f), all(&v[0])), 5);
            }
            Part::new(format!("{}{up}", at(a, 6)), 5)
        }
        Expr::Bin('≡', a, b) => Part::new(format!("{} = {}", at(a, 2), at(b, 2)), 1),
        Expr::Bin('≈', a, b) => {
            // x ≈ 0.75 + 2kπ
            let b = match &**b {
                Expr::Near(v) => about(*v, s.digits()),
                Expr::Bin('+', n, t) if let Expr::Near(v) = **n => format!("{} + {}", about(v, s.digits()), at(t, 2)),
                b => at(b, 2),
            };
            Part::new(format!("{} ≈ {b}", at(a, 2)), 1)
        }
        Expr::Bin(op @ ('<' | '>' | '≤' | '≥' | '≠'), a, b) => {
            Part::new(format!("{} {op} {}", side(a), side(b)), 1)
        }
        Expr::Bin('∧', a, b) => match (&**a, &**b) {
            (Expr::Bin(o @ ('<' | '≤' | '>' | '≥'), x, m), Expr::Bin(p @ ('<' | '≤' | '>' | '≥'), n, y)) if m == n && matches!(o, '<' | '≤') == matches!(p, '<' | '≤') => {
                Part::new(format!("{} {o} {} {p} {}", side(x), at(m, 2), side(y)), 1)
            }
            _ => Part::new(format!("{} ∧ {}", at(a, 1), at(b, 1)), 1),
        },
        Expr::Bin('∨', a, b) => Part::new(format!("{} ∨ {}", all(a), at(b, 1)), 0),
        Expr::Bin(op, a, b) => Part::new(format!("{} {op} {}", at(a, 6), at(b, 6)), 0),
        Expr::Bool(b) => Part::new(b.to_string(), 6),
        Expr::Not(a) => Part::new(format!("¬{}", at(a, 6)), 5),
        Expr::Fn(Func::Abs, v) if v.len() == 1 => Part::new(format!("|{}|", all(&v[0])), 6),
        Expr::Fn(f @ (Func::Sqrt | Func::Cbrt | Func::Root), v)
            if v.len() == 1 || matches!(v[..], [Expr::Num(n), _] if n.fract() == 0.0 && (2.0..100.0).contains(&n)) =>
        {
            let a = write(&v[v.len() - 1], s);
            let one = !a.minus && a.k == 6 && (a.t.chars().count() == 1 || a.v.is_some());
            let t = a.whole();
            // (√x)², because √x² can mean something else
            let sign = match (f, &v[0]) {
                (Func::Root, Expr::Num(2.0)) => "√".to_string(),
                (Func::Root, Expr::Num(3.0)) => "∛".to_string(),
                (Func::Root, Expr::Num(n)) => show_num(*n).chars().filter_map(|c| c.to_digit(10)).map(|d| UP[d as usize]).chain(['√']).collect(),
                (Func::Cbrt, _) => "∛".to_string(),
                _ => "√".to_string(),
            };
            Part::new(format!("{sign}{}", if one { t } else { format!("({t})") }), 5)
        }
        Expr::Call(i, d, a) => Part::new(format!("{}{}({})", s.name(*i), "′".repeat(*d as usize), all(a)), 6),
        Expr::Lambda(a) => write(a, s),
        Expr::Cmd(Op::If, _, v) if v.len() == 2 => Part::new(format!("{}, {}", all(&v[1]), all(&v[0])), 0),
        Expr::Cmd(Op::If, _, v) => {
            // A piece can have a condition of its own.
            let part = |p: &[Expr]| match p {
                [c, a] => format!("{}, {}", at(a, 1), all(c)),
                _ => at(&p[0], 1),
            };
            Part::new(format!("{{{}}}", v.chunks(2).map(part).collect::<Vec<_>>().join("; ")), 6)
        }
        Expr::Cmd(op, _, v) if op.is_algebra() => match answer(*op, v, s) {
            Ok(a) => write(&a.e, s),
            Err(_) => Part::new("?", 6),
        },
        Expr::Cmd(..) | Expr::Tuple(_) | Expr::Fn(Func::X | Func::Y | Func::Z, _) => e.eval(s).number().map_or_else(|| Part::new(e.show(s), 6), slider),
        Expr::Fn(f, v) => Part::new(format!("{}({})", word(*f), v.iter().map(all).collect::<Vec<_>>().join(", ")), 6),
    }
}

/// So many decimals that two digits can be seen, also of 0.0041
fn small(v: f64, d: usize) -> usize {
    if v != 0.0 && v.abs() * 10f64.powi(d as i32) < 1.0 { (1.0 - v.abs().log10().floor()).min(300.0) as usize } else { d }
}
/// 2.06·10⁻⁹ rather than 0.0000000021
pub(crate) fn about(v: f64, d: usize) -> String {
    if v == 0.0 || v.abs() >= 1e-6 {
        return number(v, small(v, d));
    }
    powers_of_ten(v, d)
}
fn powers_of_ten(v: f64, d: usize) -> String {
    let t = format!("{v:.d$e}");
    let (t, n) = t.split_once('e').unwrap_or((&t, "0"));
    format!("{}·10{}", number(t.parse().unwrap_or(0.0), d), raised(n))
}
/// A whole number as an exponent
fn raised(n: &str) -> String {
    n.chars().map(|c| if c == '-' { '⁻' } else { UP[c.to_digit(10).unwrap_or(0) as usize] }).collect()
}
/// The first digits of a number that has no end: 1.49… for 1.4953
fn endless(e: &Expr, d: usize) -> Option<String> {
    let Expr::Near(v) = e else { return None };
    let (size, unit) = (v.abs(), 10f64.powi(d as i32));
    // Not for 1.2999999999999998, which is 1.3 without the noise
    if size * unit < 1.0 {
        // 2.06…·10⁻⁹
        let t = about(*v, d);
        return Some(t.split_once('·').map_or_else(|| format!("{t}…"), |(a, b)| format!("{a}…·{b}")));
    }
    if size > 1e9 || (size * unit - (size * unit).round()).abs() < 1e-9 * size * unit {
        return Some(number(*v, d) + "…");
    }
    let t = format!("{size:.*}", d + 1);
    let end = t.len() - if d == 0 { 2 } else { 1 };
    // The last digit was rounded, but not further than the one that is cut off, unless that was 9.
    let t = if t[..end].parse::<f64>().is_ok_and(|w| w <= size) { t[..end].to_string() } else { format!("{:.d$}", size - 0.5 / unit) };
    Some(format!("{}{t}…", if *v < 0.0 { "−" } else { "" }))
}

const UP: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];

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
        assert_eq!(number(100f64.exp(), 2), "2.688·10⁴³");
        assert_eq!(number(-1e80, 2), "−1·10⁸⁰");
        assert_eq!(number(123456789012345678.0, 7), "1.2345679·10¹⁷");
        let e = Conic { kind: ConicKind::Ellipse, c: ORIGIN, u: X, v: Y, a: 5.0, b: 3.0, arc: None, sector: false };
        assert_eq!(value(&Value::Conic(e), 2), "9x² + 25y² = 225");
    }

    /// Random formulas with sliders: what is shown is read as the same function again.
    #[test]
    fn formulas_mean_what_they_show() {
        use crate::doc::Doc;
        let mut x = 88172645463325252u64;
        let mut rnd = |n: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 11) % n
        };
        fn make(d: u64, rnd: &mut impl FnMut(u64) -> u64) -> String {
            if d == 0 || rnd(6) == 0 {
                return ["x", "x", "a", "b", "c", "2", "3", "0.5", "1", "(-2)", "(-x)", "pi"][rnd(12) as usize].into();
            }
            let mut a = || make(d - 1, rnd);
            let (p, q) = (a(), a());
            match rnd(14) {
                0 | 1 => format!("({p}) + ({q})"),
                2 | 3 => format!("({p}) - ({q})"),
                4..=6 => format!("({p}) * ({q})"),
                7 => format!("({p}) / ({q})"),
                8 => format!("-({p})"),
                9 => format!("({p})^{}", ["2", "3", "(-1)", "a", "0.5"][rnd(5) as usize]),
                10 => format!("sqrt({p})"),
                11 => format!("abs({p})"),
                12 => format!("sin({p})^2"),
                _ => format!("{}({p})", ["sin", "exp", "cbrt", "atan", "ln"][rnd(5) as usize]),
            }
        }
        for _ in 0..4000 {
            let mut d = Doc::new();
            for n in ["a", "b", "c"] {
                d.define(&format!("{n} = {}", ["0", "1", "-1", "2", "-3", "0.5", "-1.5"][rnd(7) as usize])).unwrap();
            }
            let f = make(1 + rnd(4), &mut rnd);
            // Without the sliders that make it 0 all along
            let Ok(ids) = d.define(&format!("f(x) = {f}")) else { continue };
            let t = value(d.value(ids[0]), 6);
            let back = d.define(&format!("g(x) = {t}")).unwrap_or_else(|e| panic!("{f}: {t}: {e:?}"));
            let (Value::Function(f0), Value::Function(g0)) = (d.value(ids[0]), d.value(back[0])) else { panic!() };
            for x in [-3.7, -1.3, -0.4, 0.3, 0.9, 1.6, 4.1] {
                let same = match (f0.at(x, 0), g0.at(x, 0)) {
                    (Some(a), Some(b)) => (a - b).abs() <= 1e-9 * (1.0 + a.abs()),
                    (a, b) => a == b,
                };
                assert!(same, "{f} shows {t}, at {x}: {:?} {:?}", f0.at(x, 0), g0.at(x, 0));
            }
        }
    }
}
