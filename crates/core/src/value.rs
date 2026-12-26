//! The values objects can take. 2D objects are 3D objects that lie in the plane `z = 0`.

use std::sync::Arc;

use crate::function::Fun;
use crate::math::*;

/// A line, ray or segment through `p` and `p + d`. The parameter `t` counts in units of `d`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub p: V3,
    pub d: V3,
    pub ext: Extent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extent {
    Line,
    Ray,
    Segment,
}

impl Line {
    pub fn at(&self, t: f64) -> V3 {
        // Hit both end points exactly.
        if t == 1.0 { self.p + self.d } else { self.p + self.d * t }
    }
    pub fn range(&self) -> (f64, f64) {
        match self.ext {
            Extent::Line => (f64::NEG_INFINITY, f64::INFINITY),
            Extent::Ray => (0.0, f64::INFINITY),
            Extent::Segment => (0.0, 1.0),
        }
    }
    pub fn param(&self, q: V3) -> f64 {
        (q - self.p).dot(self.d) / self.d.dot(self.d)
    }
    pub fn clamp(&self, t: f64) -> f64 {
        let (a, b) = self.range();
        t.clamp(a, b)
    }
    /// Is parameter `t` on the object, allowing for rounding at the ends?
    pub fn has(&self, t: f64) -> bool {
        let (a, b) = self.range();
        t >= a - 1e-9 && t <= b + 1e-9
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub p: V3,
    /// Unit normal.
    pub n: V3,
}

impl Plane {
    pub fn dist(&self, q: V3) -> f64 {
        (q - self.p).dot(self.n)
    }
    pub fn foot(&self, q: V3) -> V3 {
        q - self.n * self.dist(q)
    }
    pub fn contains(&self, q: V3) -> bool {
        self.dist(q).abs() <= 1e-9 * (1.0 + q.mag() + self.p.mag())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConicKind {
    /// `c + a cos t · u + b sin t · v`; a circle when `a == b`
    Ellipse,
    /// `c + f t² · u + 2 f t · v` where `f` is stored in `a`
    Parabola,
    /// `c + a/2 (w + 1/w) · u + b/2 (w - 1/w) · v`, `w ≠ 0`; `w < 0` is the second branch
    Hyperbola,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Conic {
    pub kind: ConicKind,
    pub c: V3,
    pub u: V3,
    pub v: V3,
    pub a: f64,
    pub b: f64,
    /// Start angle and positive sweep, for circular arcs and sectors.
    pub arc: Option<(f64, f64)>,
    pub sector: bool,
}

impl Conic {
    pub fn circle(c: V3, r: f64, n: V3) -> Conic {
        let (u, v) = basis(n);
        Conic { kind: ConicKind::Ellipse, c, u, v, a: r, b: r, arc: None, sector: false }
    }
    pub fn is_circle(&self) -> bool {
        self.kind == ConicKind::Ellipse && (self.a - self.b).abs() <= 1e-9 * self.a
    }
    pub fn n(&self) -> V3 {
        self.u.cross(self.v)
    }
    pub fn plane(&self) -> Plane {
        Plane { p: self.c, n: self.n() }
    }
    /// Point for the conic's own parameter (see [`ConicKind`]).
    pub fn at(&self, t: f64) -> V3 {
        let (x, y) = match self.kind {
            ConicKind::Ellipse => {
                let (s, c) = sin_cos(t);
                (self.a * c, self.b * s)
            }
            ConicKind::Parabola => (self.a * t * t, 2.0 * self.a * t),
            ConicKind::Hyperbola => (0.5 * self.a * (t + 1.0 / t), 0.5 * self.b * (t - 1.0 / t)),
        };
        self.c + self.u * x + self.v * y
    }
    pub fn local(&self, p: V3) -> (f64, f64) {
        let d = p - self.c;
        (d.dot(self.u), d.dot(self.v))
    }
    /// `[A, B, C, D, E, F]` of `A x² + B xy + C y² + D x + E y + F = 0` in the local frame.
    pub fn implicit(&self) -> [f64; 6] {
        match self.kind {
            ConicKind::Ellipse => [1.0 / (self.a * self.a), 0.0, 1.0 / (self.b * self.b), 0.0, 0.0, -1.0],
            ConicKind::Hyperbola => [1.0 / (self.a * self.a), 0.0, -1.0 / (self.b * self.b), 0.0, 0.0, -1.0],
            ConicKind::Parabola => [0.0, 0.0, 1.0, -4.0 * self.a, 0.0, 0.0],
        }
    }
    /// Is the parameter inside the arc (always true for full conics)?
    pub fn has(&self, t: f64) -> bool {
        match self.arc {
            None => true,
            Some((s, w)) => {
                let k = wrap(t - s);
                k <= w + 1e-9 || k >= TAU - 1e-9
            }
        }
    }
    /// Parameter of the point of the curve nearest to `p`.
    pub fn nearest(&self, p: V3) -> f64 {
        let (x, y) = self.local(p);
        match self.kind {
            ConicKind::Ellipse => {
                let t = if self.is_circle() {
                    y.atan2(x)
                } else {
                    minimize(|t| hypot(self.a * t.cos() - x, self.b * t.sin() - y), 0.0, TAU, 96)
                };
                match self.arc {
                    Some((s, w)) if !self.has(t) => {
                        let k = wrap(t - s);
                        if k - w < TAU - k { s + w } else { s }
                    }
                    _ => t,
                }
            }
            ConicKind::Parabola => {
                // Distance² has derivative 4f²t³ + (8f² − 4fx)·t − 4fy (over a constant).
                let f = self.a;
                let k = (x.abs() / f).sqrt() + (y / f).abs() + 2.0;
                minimize(|t| hypot(f * t * t - x, 2.0 * f * t - y), -k, k, 200)
            }
            ConicKind::Hyperbola => {
                let s = if x < 0.0 { -1.0 } else { 1.0 };
                let k = ((x / self.a).abs() + (y / self.b).abs() + 2.0).ln() + 1.0;
                let f = |e: f64| {
                    let w = s * e.exp();
                    hypot(0.5 * self.a * (w + 1.0 / w) - x, 0.5 * self.b * (w - 1.0 / w) - y)
                };
                s * minimize(f, -k, k, 200).exp()
            }
        }
    }
    pub fn length(&self) -> Option<f64> {
        if self.kind != ConicKind::Ellipse {
            return None;
        }
        if let Some((_, w)) = self.arc {
            return Some(self.a * w);
        }
        // Gauss–Kummer via the arithmetic-geometric mean: exact to machine precision.
        let (mut a, mut b) = (self.a.max(self.b), self.a.min(self.b));
        let (a0, mut s, mut p) = (a, 0.5 * (a * a - b * b), 0.5);
        for _ in 0..40 {
            let (x, c) = (0.5 * (a + b), 0.5 * (a - b));
            b = (a * b).sqrt();
            a = x;
            p *= 2.0;
            s += p * c * c;
            if c.abs() < 1e-16 * a0 {
                break;
            }
        }
        Some(TAU * (a0 * a0 - s) / a)
    }
    pub fn area(&self) -> Option<f64> {
        if self.kind != ConicKind::Ellipse {
            return None;
        }
        Some(match self.arc {
            None => PI * self.a * self.b,
            Some((_, w)) if self.sector => 0.5 * self.a * self.a * w,
            Some((_, w)) => 0.5 * self.a * self.a * (w - w.sin()),
        })
    }
    pub fn foci(&self) -> (V3, V3) {
        match self.kind {
            ConicKind::Ellipse => {
                let (major, e) = if self.a >= self.b { (self.u, self.a) } else { (self.v, self.b) };
                let f = (e * e - self.a.min(self.b).powi(2)).max(0.0).sqrt();
                (self.c - major * f, self.c + major * f)
            }
            ConicKind::Hyperbola => {
                let f = hypot(self.a, self.b);
                (self.c - self.u * f, self.c + self.u * f)
            }
            ConicKind::Parabola => (self.c + self.u * self.a, self.c + self.u * self.a),
        }
    }
    /// End points of an arc.
    pub fn ends(&self) -> Option<(V3, V3)> {
        self.arc.map(|(s, w)| (self.at(s), self.at(s + w)))
    }
    /// Does the filled shape contain a point of its plane?
    pub fn inside(&self, p: V3) -> bool {
        let (x, y) = self.local(p);
        let q = self.implicit();
        let f = q[0] * x * x + q[2] * y * y + q[3] * x + q[5];
        match self.kind {
            ConicKind::Ellipse => {
                f <= 1e-12
                    && match (self.arc, self.ends()) {
                        (Some((s, w)), _) if self.sector => wrap(y.atan2(x) - s) <= w,
                        // Circular segment: on the arc's side of the chord.
                        (Some(_), Some((e0, e1))) => (e1 - e0).cross(p - e0).dot(self.n()) <= 0.0,
                        _ => true,
                    }
            }
            ConicKind::Parabola => f <= 0.0,
            ConicKind::Hyperbola => f >= 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    None,
    Length,
    Area,
    Volume,
    Angle,
}

/// A number, optionally with a place in the drawing where it is shown (measurements).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Num {
    pub v: f64,
    pub unit: Unit,
    pub at: Option<V3>,
}

/// An angle at `at` from unit direction `u`, turning by `v` radians around `n`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Angle {
    pub v: f64,
    pub at: V3,
    pub u: V3,
    pub n: V3,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Solid {
    /// Faces list vertex indices counter-clockwise seen from outside.
    Poly { verts: Vec<V3>, faces: Vec<Vec<u32>> },
    /// From the base to `cut` of the way to the apex: 1 for a whole cone
    Cone { base: Conic, apex: V3, cut: f64 },
    Cylinder { base: Conic, h: V3 },
}

impl Solid {
    /// Each edge once, in a stable order.
    pub fn edges(&self) -> Vec<(u32, u32)> {
        let mut out: Vec<(u32, u32)> = vec![];
        if let Solid::Poly { faces, .. } = self {
            for f in faces {
                for i in 0..f.len() {
                    let (a, b) = (f[i], f[(i + 1) % f.len()]);
                    let e = (a.min(b), a.max(b));
                    if !out.contains(&e) {
                        out.push(e);
                    }
                }
            }
            out.sort_unstable();
        }
        out
    }
    pub fn face(&self, i: usize) -> Option<Vec<V3>> {
        match self {
            Solid::Poly { verts, faces } => {
                Some(faces.get(i)?.iter().map(|&k| verts[k as usize]).collect())
            }
            _ => None,
        }
    }
    pub fn volume(&self) -> f64 {
        match self {
            Solid::Poly { verts, faces } => {
                let o = verts.first().copied().unwrap_or_default();
                let mut s = 0.0;
                for f in faces {
                    for k in 1..f.len() - 1 {
                        let (a, b, c) = (verts[f[0] as usize] - o, verts[f[k] as usize] - o, verts[f[k + 1] as usize] - o);
                        s += a.dot(b.cross(c));
                    }
                }
                s.abs() / 6.0
            }
            Solid::Cone { base, apex, cut } => {
                let whole = PI * base.a * base.b * (*apex - base.c).dot(base.n()).abs() / 3.0;
                // 1 - (1 - cut)³ without loss for thin slices
                whole * cut * (3.0 - cut * (3.0 - cut))
            }
            Solid::Cylinder { base, h } => PI * base.a * base.b * h.dot(base.n()).abs(),
        }
    }
    /// Total surface area.
    pub fn area(&self) -> f64 {
        match self {
            Solid::Poly { verts, faces } => faces
                .iter()
                .map(|f| polygon_area(&f.iter().map(|&k| verts[k as usize]).collect::<Vec<_>>()))
                .sum(),
            // The lateral area has a closed form for right cones only; integrate the rulings.
            Solid::Cone { base, apex, cut } => {
                PI * base.a * base.b * (1.0 + (1.0 - cut) * (1.0 - cut))
                    + integrate_ring(|t| (base.at(t), base_tangent(base, t), *apex - base.at(t)), 0.5) * cut * (2.0 - cut)
            }
            Solid::Cylinder { base, h } => {
                2.0 * PI * base.a * base.b + integrate_ring(|t| (base.at(t), base_tangent(base, t), *h), 1.0)
            }
        }
    }
    /// The flat ends of a cone or cylinder, first the base.
    pub fn rims(&self) -> Vec<Conic> {
        match self {
            Solid::Cone { base, cut: 1.0, .. } => vec![*base],
            Solid::Cone { base, apex, cut } => {
                let k = 1.0 - cut;
                vec![*base, Conic { c: base.c.lerp(*apex, *cut), a: base.a * k, b: base.b * k, ..*base }]
            }
            Solid::Cylinder { base, h } => vec![*base, Conic { c: base.c + *h, ..*base }],
            Solid::Poly { .. } => vec![],
        }
    }
    /// The point of a cone, if it has one.
    pub fn tip(&self) -> Option<V3> {
        if let Solid::Cone { apex, cut: 1.0, .. } = self { Some(*apex) } else { None }
    }
    /// The straight line on the side of a cone or cylinder that starts at the parameter `t` of the base.
    pub fn ruling(&self, t: f64) -> Option<Line> {
        let (p, d) = match self {
            Solid::Cone { base, apex, cut } => (base.at(t), (*apex - base.at(t)) * *cut),
            Solid::Cylinder { base, h } => (base.at(t), *h),
            Solid::Poly { .. } => return None,
        };
        Some(Line { p, d, ext: Extent::Segment })
    }
    pub fn center(&self) -> V3 {
        match self {
            Solid::Poly { verts, .. } => {
                verts.iter().fold(ORIGIN, |s, &p| s + p) * (1.0 / verts.len().max(1) as f64)
            }
            Solid::Cone { base, apex, cut } => {
                let k = 1.0 - cut;
                base.c.lerp(*apex, 0.25 * cut * (1.0 + 2.0 * k + 3.0 * k * k) / (1.0 + k + k * k))
            }
            Solid::Cylinder { base, h } => base.c + *h * 0.5,
        }
    }
}

fn base_tangent(c: &Conic, t: f64) -> V3 {
    c.v * (c.b * t.cos()) - c.u * (c.a * t.sin())
}

/// Periodic trapezoid rule, which converges exponentially for smooth rings.
fn integrate_ring(f: impl Fn(f64) -> (V3, V3, V3), k: f64) -> f64 {
    const N: usize = 256;
    let s: f64 = (0..N)
        .map(|i| {
            let (_, d, r) = f(TAU * i as f64 / N as f64);
            d.cross(r).len()
        })
        .sum();
    s * TAU / N as f64 * k
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Undef,
    Num(Num),
    Bool(bool),
    Text { s: String, at: V3 },
    Point(V3),
    Vector { at: V3, v: V3 },
    Line(Line),
    Plane(Plane),
    Conic(Conic),
    Polygon(Vec<V3>),
    Sphere { c: V3, r: f64 },
    Solid(Solid),
    Angle(Angle),
    /// Sampled curves: loci and cross-sections. `closed` ones are filled.
    Curve { runs: Vec<Vec<V3>>, closed: bool },
    /// The graph of a function in the plane z = 0
    Function(Arc<Fun>),
    /// A number with the area it belongs to
    Area(Arc<Area>),
    /// A formula with letters, or the solutions of an equation. It has no place in the figure.
    Formula(Arc<Formula>),
    /// The table of variation of a function
    Study(Arc<crate::table::Studied>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    pub e: crate::expr::Expr,
    /// As it is written by hand
    pub text: String,
}

/// The area between a graph and the x-axis or another graph, or bars
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    /// What it measures: an integral can be negative.
    pub v: f64,
    /// Where to write that
    pub at: V3,
    pub from: f64,
    pub to: f64,
    pub f: Arc<Fun>,
    pub g: Option<Arc<Fun>>,
    /// Left, right, and the heights there. If there are any, only they are drawn.
    pub bars: Vec<[f64; 4]>,
}

impl Area {
    /// Is the point in it?
    pub fn has(&self, p: V3) -> bool {
        let between = |y: f64, z: f64| p.y >= y.min(z) && p.y <= y.max(z);
        if !self.bars.is_empty() {
            return self.bars.iter().any(|b| p.x >= b[0] && p.x <= b[1] && between(0.0, b[2] + (b[3] - b[2]) * (p.x - b[0]) / (b[1] - b[0])));
        }
        p.x >= self.from && p.x <= self.to && between(self.f.tape.val(p.x), self.g.as_ref().map_or(0.0, |g| g.tape.val(p.x)))
    }
}

impl Value {
    pub fn num(v: f64) -> Value {
        Value::Num(Num { v, unit: Unit::None, at: None })
    }
    /// Of a number or an angle
    pub fn number(&self) -> Option<f64> {
        match self {
            Value::Num(n) => Some(n.v),
            Value::Angle(a) => Some(a.v),
            Value::Area(a) => Some(a.v),
            _ => None,
        }
    }
    pub fn is_defined(&self) -> bool {
        *self != Value::Undef
    }
    /// A value with NaN or infinite parts must never leave the kernel.
    pub fn is_finite(&self) -> bool {
        let c = |c: &Conic| {
            c.c.is_finite() && c.u.is_finite() && c.v.is_finite() && c.a.is_finite() && c.b.is_finite()
                && c.arc.is_none_or(|(s, w)| s.is_finite() && w.is_finite())
        };
        match self {
            Value::Undef | Value::Bool(_) | Value::Function(_) | Value::Formula(_) | Value::Study(_) => true,
            Value::Num(n) => n.v.is_finite() && n.at.is_none_or(V3::is_finite),
            Value::Area(a) => a.v.is_finite() && a.at.is_finite() && a.from.is_finite() && a.to.is_finite(),
            Value::Text { at, .. } => at.is_finite(),
            Value::Point(p) => p.is_finite(),
            Value::Vector { at, v } => at.is_finite() && v.is_finite(),
            Value::Line(l) => l.p.is_finite() && l.d.is_finite(),
            Value::Plane(p) => p.p.is_finite() && p.n.is_finite(),
            Value::Conic(k) => c(k),
            Value::Polygon(p) => p.iter().all(|p| p.is_finite()),
            Value::Sphere { c, r } => c.is_finite() && r.is_finite(),
            Value::Solid(Solid::Poly { verts, .. }) => verts.iter().all(|p| p.is_finite()),
            Value::Solid(Solid::Cone { base, apex, cut }) => c(base) && apex.is_finite() && cut.is_finite(),
            Value::Solid(Solid::Cylinder { base, h }) => c(base) && h.is_finite(),
            Value::Angle(a) => a.v.is_finite() && a.at.is_finite() && a.u.is_finite() && a.n.is_finite(),
            Value::Curve { runs, .. } => runs.iter().flatten().all(|p| p.is_finite()),
        }
    }
    /// The plane a flat object lies in.
    pub fn plane(&self) -> Option<Plane> {
        match self {
            Value::Plane(p) => Some(*p),
            Value::Conic(c) => Some(c.plane()),
            Value::Polygon(p) => polygon_plane(p),
            Value::Curve { runs, closed: true } => polygon_plane(runs.first()?),
            _ => None,
        }
    }
}

/// Twice the vector area (Newell's method): works for non-convex polygons.
pub fn newell(p: &[V3]) -> V3 {
    let o = p.first().copied().unwrap_or_default();
    (1..p.len().max(2) - 1).fold(ORIGIN, |s, i| s + (p[i] - o).cross(p[i + 1] - o))
}

pub fn polygon_area(p: &[V3]) -> f64 {
    0.5 * newell(p).len()
}

/// `None` when the points are collinear or do not lie in one plane.
pub fn polygon_plane(p: &[V3]) -> Option<Plane> {
    if p.len() < 3 {
        return None;
    }
    let size = p.iter().map(|q| q.dist(p[0])).fold(0.0, f64::max);
    let mut n = newell(p);
    if n.len() <= 1e-9 * size * size {
        // Self-intersecting polygons can have zero area: fall back to any corner.
        n = (1..p.len() - 1)
            .map(|i| (p[i] - p[0]).cross(p[i + 1] - p[0]))
            .max_by(|a, b| a.len().total_cmp(&b.len()))?;
        if n.len() <= 1e-9 * size * size {
            return None;
        }
    }
    let plane = Plane { p: p[0], n: canonical(n.unit()?) };
    p.iter().all(|q| plane.dist(*q).abs() <= 1e-7 * (size + q.mag())).then_some(plane)
}

/// Even-odd test for a point in the polygon's plane.
pub fn in_polygon(p: &[V3], n: V3, q: V3) -> bool {
    // Drop the dominant axis of the normal.
    let f: fn(V3) -> (f64, f64) = if n.z.abs() >= n.x.abs() && n.z.abs() >= n.y.abs() {
        |p| (p.x, p.y)
    } else if n.x.abs() >= n.y.abs() {
        |p| (p.y, p.z)
    } else {
        |p| (p.x, p.z)
    };
    let (x, y) = f(q);
    let mut inside = false;
    for i in 0..p.len() {
        let ((x1, y1), (x2, y2)) = (f(p[i]), f(p[(i + 1) % p.len()]));
        if (y1 > y) != (y2 > y) && x < (x2 - x1) * (y - y1) / (y2 - y1) + x1 {
            inside = !inside;
        }
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ellipse_perimeter() {
        let mut c = Conic::circle(ORIGIN, 2.0, Z);
        assert!((c.length().unwrap() - 4.0 * PI).abs() < 1e-12);
        c.b = 1.0;
        assert!((c.length().unwrap() - 9.688448220547675).abs() < 1e-12);
    }

    #[test]
    fn nearest_point_is_on_curve_and_closest() {
        for kind in [ConicKind::Ellipse, ConicKind::Parabola, ConicKind::Hyperbola] {
            let c = Conic { kind, c: v3(1.0, 2.0, 0.0), u: X, v: Y, a: 1.5, b: 0.7, arc: None, sector: false };
            for i in 0..40 {
                let p = v3((i * 7 % 11) as f64 - 5.0, (i * 5 % 13) as f64 - 6.0, 0.0);
                let d = c.at(c.nearest(p)).dist(p);
                for k in -300..=300 {
                    let t = k as f64 * 0.02 + 0.0101;
                    assert!(d <= c.at(t).dist(p) + 1e-6, "{kind:?} {p:?} {t}");
                }
            }
        }
    }
}
