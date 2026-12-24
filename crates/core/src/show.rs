//! Human-readable values.

use crate::math::*;
use crate::value::*;

/// Rounds to `d` decimals without trailing zeros and without "-0".
pub fn number(v: f64, d: usize) -> String {
    if v.abs() >= 1e15 {
        return format!("{v:.3e}");
    }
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
/// places that belong to each variable: at least one of them must stay visible.
fn tidy(k: &mut [f64], vars: &[&[usize]], d: usize) {
    let max = k.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    k.iter_mut().filter(|v| v.abs() <= 1e-9 * max).for_each(|v| *v = 0.0);
    let Some(first) = k.iter().copied().find(|v| v.abs() > 1e-9 * max) else { return };
    // Small whole numbers if possible, otherwise a leading 1.
    let base = k.iter().filter(|v| v.abs() > 1e-9 * max).fold(f64::INFINITY, |m, v| m.min(v.abs()));
    let mut f = 1.0 / first;
    let least = vars.iter().map(|v| v.iter().fold(0.0f64, |m, &i| m.max(k[i].abs()))).filter(|&v| v > 0.0).fold(f64::INFINITY, f64::min);
    if least * f.abs() < 10f64.powi(1 - d as i32).min(1.0) {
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
        if (*v - v.round()).abs() < 1e-6 {
            *v = v.round();
        }
    }
}

pub fn value(v: &Value, d: usize) -> String {
    match v {
        Value::Undef => "?".into(),
        Value::Num(n) if n.unit == Unit::Angle => degrees(n.v, d),
        Value::Num(n) => number(n.v, d),
        Value::Bool(b) => b.to_string(),
        Value::Text { s, .. } => s.clone(),
        Value::Point(p) => point(*p, d),
        Value::Vector { v, .. } => point(*v, d),
        Value::Angle(a) => degrees(a.v, d),
        Value::Line(l) => match l.ext {
            Extent::Segment => number(l.d.len(), d),
            _ if l.d.z == 0.0 && l.p.z == 0.0 => {
                let mut k = [l.d.y, -l.d.x, l.d.y * l.p.x - l.d.x * l.p.y];
                tidy(&mut k, &[&[0], &[1]], d);
                format!("{} = {}", sum(&[(k[0], "x"), (k[1], "y")], d), number(k[2], d))
            }
            _ => {
                let mut k = [l.d.x, l.d.y, l.d.z];
                tidy(&mut k, &[&[0], &[1], &[2]], d);
                format!("{} + λ {}", point3(l.p, d), point3(v3(k[0], k[1], k[2]), d))
            }
        },
        Value::Plane(p) => {
            let mut k = [p.n.x, p.n.y, p.n.z, p.n.dot(p.p)];
            tidy(&mut k, &[&[0], &[1], &[2]], d);
            format!("{} = {}", sum(&[(k[0], "x"), (k[1], "y"), (k[2], "z")], d), number(k[3], d))
        }
        Value::Conic(c) => conic(c, d),
        Value::Polygon(p) => number(polygon_area(p), d),
        Value::Curve { runs, closed: true } => number(runs.iter().map(|r| polygon_area(r)).sum(), d),
        Value::Curve { .. } => String::new(),
        Value::Sphere { c, r } => format!(
            "{} + {} + {} = {}",
            square("x", c.x, d), square("y", c.y, d), square("z", c.z, d), number(r * r, d)
        ),
        Value::Solid(s) => number(s.volume(), d),
    }
}

fn point3(p: V3, d: usize) -> String {
    format!("({}, {}, {})", number(p.x, d), number(p.y, d), number(p.z, d))
}

pub fn degrees(a: f64, d: usize) -> String {
    number(a * 180.0 / PI, d) + "°"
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
    // Implicit equation in world coordinates.
    let q = c.implicit();
    let (u, v, o) = (c.u, c.v, c.c);
    let (ou, ov) = (o.dot(u), o.dot(v));
    let mut k = [
        q[0] * u.x * u.x + q[2] * v.x * v.x,
        2.0 * (q[0] * u.x * u.y + q[2] * v.x * v.y),
        q[0] * u.y * u.y + q[2] * v.y * v.y,
        -2.0 * (q[0] * ou * u.x + q[2] * ov * v.x) + q[3] * u.x,
        -2.0 * (q[0] * ou * u.y + q[2] * ov * v.y) + q[3] * u.y,
        -(q[0] * ou * ou + q[2] * ov * ov - q[3] * ou + q[5]),
    ];
    tidy(&mut k, &[&[0, 1, 3], &[2, 1, 4]], d);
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
        let e = Conic { kind: ConicKind::Ellipse, c: ORIGIN, u: X, v: Y, a: 5.0, b: 3.0, arc: None, sector: false };
        assert_eq!(value(&Value::Conic(e), 2), "9x² + 25y² = 225");
    }
}
