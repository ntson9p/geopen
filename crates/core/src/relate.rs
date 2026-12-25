//! What two or more objects have to do with each other, now and in every position.
//!
//! A statement that holds for the drawing on screen may be a coincidence. Moving all free
//! points at random and looking again tells the difference: a relation that is not a theorem
//! survives a dozen random positions with probability practically zero.

use crate::doc::*;
use crate::expr::Id;
use crate::geo;
use crate::math::*;
use crate::ops::{self, Kind, Op, Ty};
use crate::value::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Relation {
    pub key: &'static str,
    /// Extra information, such as the ratio `3 : 2`
    pub detail: String,
    pub now: bool,
    pub always: bool,
}

const EPS: f64 = 1e-8;

fn size(v: &[&Value]) -> f64 {
    let mut s = 0.0f64;
    for v in v {
        let p = match v {
            Value::Point(p) => p.mag(),
            Value::Line(l) => l.p.mag() + if l.ext == Extent::Segment { l.d.len() } else { 0.0 },
            Value::Vector { v, .. } => v.len(),
            Value::Conic(c) => c.c.mag() + c.a.min(1e6),
            Value::Polygon(p) => p.iter().fold(0.0, |m: f64, p| m.max(p.mag())),
            Value::Sphere { c, r } => c.mag() + r,
            Value::Plane(p) => p.p.mag(),
            Value::Solid(s) => s.center().mag() + s.volume().cbrt(),
            _ => 0.0,
        };
        s = s.max(p);
    }
    s.max(1e-9)
}

fn dir(v: &Value) -> Option<V3> {
    match v {
        Value::Line(l) => l.d.unit(),
        Value::Vector { v, .. } => v.unit(),
        _ => None,
    }
}
fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Num(n) => Some(n.v),
        Value::Angle(a) => Some(a.v),
        Value::Line(l) if l.ext == Extent::Segment => Some(l.d.len()),
        _ => None,
    }
}
fn circle(v: &Value) -> Option<(V3, f64)> {
    match v {
        Value::Conic(c) if c.is_circle() => Some((c.c, c.a)),
        Value::Sphere { c, r } => Some((*c, *r)),
        _ => None,
    }
}
/// Small whole numbers with the same ratio.
fn ratio(a: f64, b: f64) -> Option<String> {
    if !(a > 0.0 && b > 0.0) {
        return None;
    }
    (1..=12).find_map(|q| {
        let p = a / b * q as f64;
        ((p - p.round()).abs() <= 1e-8 * p.max(1.0) && (1.0..=12.0).contains(&p.round())).then(|| format!("{} : {q}", p.round()))
    })
}
fn flat(v: &Value) -> bool {
    crate::view2::is_flat(v)
}

/// Everything that can be said about objects of these kinds, true or not.
fn look(v: &[&Value]) -> Vec<(&'static str, String, bool)> {
    let s = size(v);
    let mut out: Vec<(&'static str, String, bool)> = vec![];
    let mut say = |k: &'static str, b: bool| out.push((k, String::new(), b));
    let near = |x: f64| x.abs() <= EPS * s;
    match v {
        [Value::Point(a), Value::Point(b)] => say("same", near(a.dist(*b))),
        [Value::Point(p), Value::Function(f)] | [Value::Function(f), Value::Point(p)] => {
            // How far away it is above or below, measured at right angles to the graph
            let steep = f.at(p.x, 1).filter(|d| d.is_finite()).unwrap_or(0.0);
            let y = f.at(p.x, 0).unwrap_or(f64::INFINITY);
            say("on", near(p.z) && near((y - p.y) / hypot(1.0, steep)));
        }
        [Value::Point(p), x] | [x, Value::Point(p)] => {
            if let Some(q) = geo::nearest(x, *p) {
                say("on", near(q.dist(*p)));
            }
        }
        [a, b] if dir(a).is_some() && dir(b).is_some() => {
            let (d, e) = (dir(a).unwrap_or(X), dir(b).unwrap_or(X));
            let par = d.cross(e).len() <= EPS;
            say("parallel", par);
            say("perpendicular", d.dot(e).abs() <= EPS);
            if let (Value::Line(l), Value::Line(m)) = (a, b) {
                say("sameLine", par && near((m.p - l.p).cross(d).len()));
                if !par && !(flat(a) && flat(b)) {
                    // Without the ends of segments
                    let gap = (m.p - l.p).dot(d.cross(e)) / d.cross(e).len();
                    say("coplanar", near(gap));
                }
                if l.ext == Extent::Segment && m.ext == Extent::Segment {
                    say("equalLength", (l.d.len() - m.d.len()).abs() <= EPS * l.d.len().max(m.d.len()));
                }
            }
        }
        [a, b] if circle(a).is_some() && circle(b).is_some() => {
            let ((c, r), (d, t)) = (circle(a).unwrap_or((ORIGIN, 0.0)), circle(b).unwrap_or((ORIGIN, 0.0)));
            let k = c.dist(d);
            let same_plane = match (a, b) {
                (Value::Conic(x), Value::Conic(y)) => parallel(x.n(), y.n()) && near((d - c).dot(x.n())),
                _ => true,
            };
            say("equalRadius", (r - t).abs() <= EPS * r.max(t));
            say("concentric", near(k));
            say("tangent", same_plane && (near(k - (r + t)) || near(k - (r - t).abs()) && !near(k)));
        }
        [Value::Line(l), x] | [x, Value::Line(l)] if circle(x).is_some() || matches!(x, Value::Conic(_)) => {
            if let Value::Conic(c) = x {
                let n = c.n();
                if !(near((l.p - c.c).dot(n)) && l.d.unit().is_some_and(|d| d.dot(n).abs() <= EPS)) {
                    if let Some(d) = l.d.unit() {
                        say("perpendicular", d.cross(n).len() <= EPS);
                        say("parallel", d.dot(n).abs() <= EPS);
                    }
                    return out;
                }
                // The line as `m · (x, y) = k` in the frame of the conic
                let d = l.d.unit().unwrap_or(X);
                let m = d.cross(n);
                let (mx, my) = (m.dot(c.u), m.dot(c.v));
                let k = (l.p - c.c).dot(m);
                match c.kind {
                    ConicKind::Ellipse => say("tangent", near(k.abs() - hypot(c.a * mx, c.b * my))),
                    ConicKind::Hyperbola => {
                        let q = (c.a * mx).powi(2) - (c.b * my).powi(2);
                        say("tangent", q > 0.0 && near(k.abs() - q.sqrt()));
                    }
                    ConicKind::Parabola => {
                        // The mirror image of the focus lies on the directrix.
                        let f = c.foci().0;
                        let g = f - m * (2.0 * (f - l.p).dot(m));
                        say("tangent", near((g - c.c).dot(c.u) + (f - c.c).len()) && mx.abs() > EPS);
                    }
                }
                say("center", near((c.c - l.p).cross(d).len()) && c.kind != ConicKind::Parabola);
            } else if let Some((c, r)) = circle(x) {
                let d = (c - l.p).cross(l.d.unit().unwrap_or(X)).len();
                say("tangent", near(d - r));
                say("center", near(d));
            }
        }
        [x, Value::Sphere { c, r }] | [Value::Sphere { c, r }, x] if x.plane().is_some() => {
            let d = x.plane().map_or(0.0, |p| p.dist(*c).abs());
            say("tangent", near(d - r));
            say("center", near(d));
        }
        [x, y] if dir(x).is_some() && y.plane().is_some() || dir(y).is_some() && x.plane().is_some() => {
            let (d, p) = if let (Some(d), Some(p)) = (dir(x), y.plane()) { (d, p) } else { (dir(y).unwrap_or(X), x.plane().unwrap_or(Plane { p: ORIGIN, n: Z })) };
            say("perpendicular", d.cross(p.n).len() <= EPS);
            say("parallel", d.dot(p.n).abs() <= EPS);
            if let Value::Line(l) = if dir(x).is_some() { x } else { y } {
                say("inside", d.dot(p.n).abs() <= EPS && near(p.dist(l.p)));
            }
        }
        [x, y] if x.plane().is_some() && y.plane().is_some() => {
            let (p, q) = (x.plane().unwrap_or(Plane { p: ORIGIN, n: Z }), y.plane().unwrap_or(Plane { p: ORIGIN, n: Z }));
            if !(flat(x) && flat(y)) {
                let par = p.n.cross(q.n).len() <= EPS;
                say("parallel", par);
                say("perpendicular", p.n.dot(q.n).abs() <= EPS);
                say("coplanar", par && near(p.dist(q.p)));
            }
            if let (Value::Polygon(a), Value::Polygon(b)) = (x, y) {
                let (f, g) = (polygon_area(a), polygon_area(b));
                say("equalArea", (f - g).abs() <= EPS * f.max(g));
                if a.len() == b.len() {
                    let (con, sim) = alike(a, b);
                    say("congruent", con);
                    say("similar", sim);
                }
            }
        }
        [Value::Solid(a), Value::Solid(b)] => {
            let (f, g) = (a.volume(), b.volume());
            say("equalVolume", (f - g).abs() <= EPS * f.max(g));
        }
        [Value::Num(a), Value::Num(b)] => say("equal", (a.v - b.v).abs() <= EPS * a.v.abs().max(b.v.abs())),
        [Value::Angle(a), Value::Angle(b)] => {
            say("equal", (a.v - b.v).abs() <= EPS * 10.0);
            say("complementary", (a.v + b.v - PI / 2.0).abs() <= EPS * 10.0);
            say("supplementary", (a.v + b.v - PI).abs() <= EPS * 10.0);
        }
        _ if v.len() >= 3 => {
            let pts: Vec<V3> = v.iter().filter_map(|v| if let Value::Point(p) = v { Some(*p) } else { None }).collect();
            let lines: Vec<&Line> = v.iter().filter_map(|v| if let Value::Line(l) = v { Some(l) } else { None }).collect();
            if pts.len() == v.len() {
                let far = pts.iter().copied().max_by(|a, b| a.dist(pts[0]).total_cmp(&b.dist(pts[0]))).unwrap_or(pts[0]);
                let d = (far - pts[0]).unit().unwrap_or(X);
                let col = pts.iter().all(|p| near((*p - pts[0]).cross(d).len()));
                say("collinear", col);
                if pts.len() >= 4 {
                    let c = pts.iter().find_map(|p| geo::circle3(pts[0], far, *p));
                    let on = |c: Conic| pts.iter().all(|p| near((*p - c.c).dot(c.n())) && near(p.dist(c.c) - c.a));
                    say("concyclic", !col && c.is_some_and(on));
                    if pts.iter().any(|p| !near(p.z)) {
                        say("coplanar", c.is_none_or(|c| pts.iter().all(|p| near((*p - c.c).dot(c.n())))));
                    }
                }
            } else if lines.len() == v.len() {
                let d = |l: &Line| l.d.unit().unwrap_or(X);
                let par = lines.iter().all(|l| d(l).cross(d(lines[0])).len() <= EPS);
                say("parallel", par);
                let meet = lines.iter().skip(1).find_map(|l| {
                    let (s, _) = geo::line_line(&Line { ext: Extent::Line, ..*lines[0] }, &Line { ext: Extent::Line, ..**l })?;
                    Some(lines[0].at(s))
                });
                say("concurrent", !par && meet.is_some_and(|p| lines.iter().all(|l| near((p - l.p).cross(d(l)).len()))));
                if lines.iter().all(|l| l.ext == Extent::Segment) {
                    let k = lines[0].d.len();
                    say("equalLength", lines.iter().all(|l| (l.d.len() - k).abs() <= EPS * k.max(l.d.len())));
                }
            }
        }
        _ => {}
    }
    if let [a, b] = v
        && let (Some(x), Some(y)) = (number(a), number(b))
        && let Some(r) = ratio(x, y).filter(|r| r != "1 : 1")
    {
        out.push(("ratio", r, true));
    }
    out
}

/// Congruent and similar, whatever the order and orientation of the corners.
fn alike(a: &[V3], b: &[V3]) -> (bool, bool) {
    let n = a.len();
    // Distances of all pairs fix a figure up to movement.
    let k = (polygon_area(b) / polygon_area(a)).sqrt();
    if !k.is_finite() || k <= 0.0 || n > 40 {
        return (false, false);
    }
    let m = (0..n).fold(0.0f64, |m, i| m.max(b[0].dist(b[i])));
    let fits = |shift: usize, back: bool| {
        let at = |i: usize| if back { b[(shift + n - i) % n] } else { b[(shift + i) % n] };
        (0..n).all(|i| (0..i).all(|j| (a[i].dist(a[j]) * k - at(i).dist(at(j))).abs() <= 1e-7 * m))
    };
    let sim = (0..n).any(|s| fits(s, false) || fits(s, true));
    (sim && (k - 1.0).abs() <= EPS, sim)
}

/// Is this curve made of points that are joined by short lines, and not exact between them?
fn is_sampled(d: &Doc, id: Id) -> bool {
    d.get(id).is_some_and(|n| match n.op {
        Op::Locus => true,
        Op::Section => n.args.iter().any(|a| matches!(a.eval(d), Value::Solid(Solid::Cone { .. } | Solid::Cylinder { .. }))),
        _ => false,
    })
}
/// Is a point as close to such a curve as the real curve can be there?
fn beside(runs: &[Vec<V3>], p: V3) -> bool {
    let gap = |a: V3, b: V3| {
        let l = Line { p: a, d: b - a, ext: Extent::Segment };
        l.at(l.clamp(l.param(p))).dist(p)
    };
    let near = runs.iter().flat_map(|r| (1..r.len()).map(move |i| (gap(r[i - 1], r[i]), r, i))).min_by(|a, b| a.0.total_cmp(&b.0));
    near.is_some_and(|(far, r, i)| {
        // How much the curve bends at the ends of the piece. At a corner only the other end counts.
        let bend = |k: usize| {
            let (a, b) = (r.get(k.checked_sub(1)?)?, r.get(k + 1)?);
            let l = Line { p: *a, d: *b - *a, ext: Extent::Line };
            Some(l.at(l.param(r[k])).dist(r[k]))
        };
        [bend(i - 1), bend(i)].into_iter().flatten().min_by(f64::total_cmp).is_some_and(|b| far <= 0.6 * b)
    })
}

/// Points that show where an object is and how large it is.
fn corners(v: &Value, out: &mut Vec<V3>) {
    match v {
        Value::Point(p) => out.push(*p),
        Value::Line(l) => {
            out.push(l.p);
            if l.ext == Extent::Segment {
                out.push(l.p + l.d);
            }
        }
        Value::Conic(c) => out.extend([c.c - c.u * c.a, c.c + c.u * c.a, c.c + c.v * c.b]),
        Value::Polygon(p) => out.extend(p),
        Value::Curve { runs, .. } => out.extend(runs.iter().flatten()),
        Value::Sphere { c, r } => out.extend([*c - X * *r, *c + X * *r, *c + Z * *r]),
        Value::Solid(Solid::Poly { verts, .. }) => out.extend(verts),
        Value::Solid(k) => {
            k.rims().iter().for_each(|c| corners(&Value::Conic(*c), out));
            out.extend(k.tip());
        }
        _ => {}
    }
}

/// Relations of the objects, each checked now and in random other positions.
pub fn relations(doc: &Doc, ids: &[Id]) -> Vec<Relation> {
    let of = |d: &Doc| {
        let v: Vec<&Value> = ids.iter().map(|&i| d.value(i)).collect();
        if !v.iter().all(|v| v.is_defined()) {
            return vec![];
        }
        let mut out = look(&v);
        if let [Value::Point(p), Value::Curve { runs, .. }] | [Value::Curve { runs, .. }, Value::Point(p)] = v[..]
            && ids.iter().any(|&i| is_sampled(d, i))
        {
            out.iter_mut().filter(|r| r.0 == "on").for_each(|r| r.2 |= beside(runs, *p));
        }
        out
    };
    let mut out: Vec<Relation> =
        of(doc).into_iter().map(|(key, detail, now)| Relation { key, detail, now, always: now }).collect();
    if !out.iter().any(|r| r.now) {
        return out;
    }
    // Free objects that these ones depend on
    let mut free: Vec<Id> = vec![];
    let mut todo = ids.to_vec();
    let mut seen: Vec<Id> = vec![];
    while let Some(i) = todo.pop() {
        if seen.contains(&i) {
            continue;
        }
        seen.push(i);
        let Some(n) = doc.get(i) else { continue };
        if i >= FIRST_ID && matches!(n.op, Op::Free | Op::PointOn | Op::PointIn) && n.kind != Kind::Text {
            free.push(i);
        }
        todo.extend(n.deps());
    }
    let mut r = 0x9e37_79b9_7f4a_7c15u64;
    let mut rnd = || {
        r ^= r << 13;
        r ^= r >> 7;
        r ^= r << 17;
        (r >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    };
    // The spread of everything involved sets how far the points are moved, also when most of it
    // is given by numbers and only one point is free.
    let mut pts: Vec<V3> = vec![];
    for &i in &seen {
        if i >= FIRST_ID {
            corners(doc.value(i), &mut pts);
            doc.get(i).iter().flat_map(|n| &n.args).for_each(|e| corners(&e.eval(doc), &mut pts));
        }
    }
    let far = pts.iter().fold(0.0f64, |m, p| m.max(p.dist(pts[0])));
    let mag = pts.iter().fold(0.0f64, |m, p| m.max(p.mag()));
    let reach = far.max(0.1 * mag).max(1e-3) * 0.4;
    let mut d = doc.clone();
    let mut good = 0;
    for _ in 0..40 {
        for &i in &free {
            let Some(n) = doc.get(i) else { continue };
            match *doc.value(i) {
                Value::Point(p) => {
                    let z = if p.z == 0.0 && n.op == Op::Free { 0.0 } else { rnd() };
                    // A point on a path has to reach all of it, for example every side of a polygon.
                    let k = if n.op == Op::Free { reach } else { 2.5 * reach };
                    let q = p + v3(rnd(), rnd(), z) * k;
                    if n.op == Op::Free {
                        d.set_state(i, [q.x, q.y, q.z]); // locked points move here, too
                    } else {
                        d.move_point(i, q);
                    }
                }
                Value::Num(_) | Value::Angle(_) => {
                    let v = n.st[0] * (1.0 + 0.4 * rnd()) + if n.st[0] == 0.0 { rnd() } else { 0.0 };
                    d.set_state(i, [v, 0.0, 0.0]);
                }
                _ => {}
            }
        }
        d.update(&free);
        let now = of(&d);
        if now.is_empty() {
            continue; // not defined in this position
        }
        good += 1;
        for r in &mut out {
            r.always &= now.iter().any(|n| n.0 == r.key && n.1 == r.detail && n.2);
        }
        if good >= 12 || !out.iter().any(|r| r.always) {
            break;
        }
    }
    if good < 3 && !free.is_empty() {
        out.iter_mut().for_each(|r| r.always = false);
    }
    out
}

/// Can these objects be compared at all?
pub fn comparable(doc: &Doc, id: Id) -> bool {
    doc.get(id).is_some_and(|n| ops::Ty::X.accepts(n.kind) && n.kind != Kind::Text || Ty::N.accepts(n.kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(cmds: &str, names: &str) -> String {
        let mut d = Doc::new();
        for c in cmds.split(';') {
            d.define(c.trim()).unwrap_or_else(|e| panic!("{c}: {e:?}"));
        }
        let ids: Vec<Id> = names.split(' ').map(|n| d.find(n).unwrap_or_else(|| panic!("{n} in {:?}", d.iter().map(|x| x.0.name.clone()).collect::<Vec<_>>()))).collect();
        relations(&d, &ids)
            .iter()
            .map(|r| format!("{}{}{}", if !r.now { "-" } else if r.always { "+" } else { "?" }, r.key, r.detail))
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn theorems_and_coincidences() {
        let tri = "A = (0,0); B = (4,0); C = (1,3); a = Segment(B,C); b = Segment(A,C); c = Segment(A,B)";
        // The midline
        assert_eq!(check(&format!("{tri}; M = Midpoint(A,C); N = Midpoint(B,C); m = Segment(M,N)"), "m c"),
            "+parallel -perpendicular -sameLine -equalLength +ratio1 : 2");
        // Perpendicular by accident
        assert_eq!(check("A = (0,0); B = (1,0); C = (0,1); f = Line(A,B); g = Line(A,C)", "f g"), "-parallel ?perpendicular -sameLine");
        // The Euler line
        assert_eq!(check(&format!("{tri}; O = Circumcenter(A,B,C); H = Orthocenter(A,B,C); G = Centroid(A,B,C)"), "O H G"), "+collinear");
        // Altitudes meet
        assert_eq!(check(&format!("{tri}; p = Perpendicular(A,a); q = Perpendicular(B,b); r = Perpendicular(C,c)"), "p q r"), "-parallel +concurrent");
        // Thales
        assert_eq!(check("A = (0,0); B = (4,0); k = Circle(Midpoint(A,B), A); C = Point(k); f = Line(C,A); g = Line(C,B)", "f g"),
            "-parallel +perpendicular -sameLine");
        // Nine points
        assert_eq!(check(&format!("{tri}; D = Midpoint(a); E = Midpoint(b); F = Midpoint(c); P = Intersect(Perpendicular(A,a), a)"), "D E F P"),
            "-collinear +concyclic");
        assert_eq!(check("A = (0,0); B = (3,1); c = Circle(A,B); t = Tangent(B, c)", "t c"), "+tangent -center");
        assert_eq!(check("A = (0,0); B = (3,1); C = (1,4); c = Ellipse(A,B,C); t = Tangent(C, c)", "t c"), "+tangent -center");
        assert_eq!(check("A = (0,0); d = Line((-2,1), (-1,-3)); c = Parabola(A,d); C = Point(c); t = Tangent(C, c)", "t c"), "+tangent -center");
        assert_eq!(check("A = (0,0); B = (4,0); C = (1,3); D = (0.5,1); c = Hyperbola(A,B,D); C2 = Point(c); t = Tangent(C2, c)", "t c"), "+tangent -center");
        assert_eq!(check(&format!("{tri}; k = Polygon(A,B,C); P = (5,5); l = Reflect(k, Line(P, A))"), "k l"), "+equalArea +congruent +similar");
        assert_eq!(check("A = (0,0); B = (0,2)", "A B"), "-same");
        assert_eq!(check(&format!("{tri}; u = Angle(B,A,C); w = Angle(Rotate(B,40°,C), Rotate(A,40°,C), C)"), "u w"), "+equal -complementary -supplementary");
    }

    #[test]
    fn in_space() {
        let cube = "A = (0,0,0); B = (2,0,0); q = Cube(A,B); d = Line(Vertex(q,1), Vertex(q,7))";
        assert_eq!(check(&format!("{cube}; p = Plane(Vertex(q,2), Vertex(q,4), Vertex(q,5))"), "d p"), "+perpendicular -parallel -inside");
        assert_eq!(check("A = (0,0,0); B = (4,0,0); C = (1,3,0); D = (1,1,3); s = Sphere(A,B,C,D); p = PerpendicularPlane(D, Line(Center(s), D))", "p s"), "+tangent -center");
        assert_eq!(check("A = (0,0,0); B = (4,0,0); C = (1,3,0); D = (1,1,3); f = Line(A,B); g = Line(C,D)", "f g"),
            "-parallel ?perpendicular -sameLine -coplanar");
    }
}
