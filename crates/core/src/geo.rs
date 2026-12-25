//! Pure algorithms on values: intersections, tangents, fitting, sections, transformations.

use crate::math::*;
use crate::value::*;

/// Intersection of two coplanar lines, as the parameters on both.
pub fn line_line(l: &Line, m: &Line) -> Option<(f64, f64)> {
    let n = l.d.cross(m.d);
    let nn = n.dot(n);
    if n.len() <= EPS * l.d.len() * m.d.len() {
        return None;
    }
    let w = m.p - l.p;
    // Skew lines do not meet.
    let gap = w.dot(n).abs() / n.len();
    if gap > 1e-8 * (1.0 + l.p.mag() + m.p.mag() + w.len()) {
        return None;
    }
    Some((w.cross(m.d).dot(n) / nn, w.cross(l.d).dot(n) / nn))
}

pub fn line_plane(l: &Line, p: &Plane) -> Option<f64> {
    let k = l.d.dot(p.n);
    (k.abs() > EPS * l.d.len()).then(|| -p.dist(l.p) / k)
}

/// Parameters (ascending) where the infinite line meets a sphere.
pub fn line_sphere(l: &Line, c: V3, r: f64) -> Option<(f64, f64)> {
    let w = l.p - c;
    quadratic(l.d.dot(l.d), 2.0 * l.d.dot(w), w.dot(w) - r * r)
}

/// Line parameters (ascending) where a line in the conic's plane meets the whole conic.
fn line_conic_coplanar(l: &Line, c: &Conic) -> Option<(f64, f64)> {
    let (x, y) = c.local(l.p);
    let (dx, dy) = (l.d.dot(c.u), l.d.dot(c.v));
    let q = c.implicit();
    let a = q[0] * dx * dx + q[2] * dy * dy;
    let (s, t) = quadratic(
        a,
        2.0 * (q[0] * x * dx + q[2] * y * dy) + q[3] * dx,
        q[0] * x * x + q[2] * y * y + q[3] * x + q[5],
    )?;
    // Past an asymptote one point comes back from the other end of the line.
    Some(if a < 0.0 { (t, s) } else { (s, t) })
}

fn in_plane(l: &Line, p: &Plane) -> bool {
    p.contains(l.p) && p.contains(l.p + l.d)
}

/// Is a point of the conic's plane that lies on the full curve also on the arc?
fn on_arc(c: &Conic, p: V3) -> bool {
    if c.arc.is_none() {
        return true;
    }
    let (x, y) = c.local(p);
    c.has(y.atan2(x))
}

fn line_conic(l: &Line, c: &Conic) -> [Option<V3>; 2] {
    let ok = |t: f64| (l.has(t) && on_arc(c, l.at(t))).then(|| l.at(t));
    let pl = c.plane();
    if in_plane(l, &pl) {
        return match line_conic_coplanar(l, c) {
            Some((s, t)) => [ok(s), ok(t)],
            None => [None; 2],
        };
    }
    // Piercing the conic's plane exactly on the curve.
    let p = line_plane(l, &pl).filter(|&t| l.has(t)).map(|t| l.at(t)).filter(|&p| on_conic(c, p));
    [p, None]
}

/// Is a point (in 3D) on the curve?
pub fn on_conic(c: &Conic, p: V3) -> bool {
    let q = c.at(c.nearest(p));
    q.dist(p) <= 1e-7 * (c.a + p.dist(c.c)) + 1e-12 * p.mag()
}

/// All common points of two conics. Slots are stable for circles; for other conics the
/// points are ordered along the first curve.
fn conic_conic(c: &Conic, d: &Conic) -> Vec<Option<V3>> {
    let (pc, pd) = (c.plane(), d.plane());
    if !parallel(pc.n, pd.n) || !pc.contains(d.c) {
        // Different planes: common points lie on the line shared by the planes.
        let Some(l) = plane_plane(&pc, &pd) else { return vec![] };
        return line_conic(&l, c).into_iter().map(|p| p.filter(|&p| on_conic(d, p))).collect();
    }
    if c.is_circle() && d.is_circle() {
        return circle_circle(c, d).map(|p| p.filter(|&p| on_arc(c, p) && on_arc(d, p))).to_vec();
    }
    // Put the rational parametrisation of `c` into the implicit equation of `d`: a quartic.
    let q = d.implicit();
    let (o, e) = (c.c - d.c, |w: V3| (w.dot(d.u), w.dot(d.v)));
    let ((ux, uy), (vx, vy), (ox, oy)) = (e(c.u), e(c.v), e(o));
    // Each coordinate of d's frame is P(w) / w^s with quadratic P, highest power first.
    let quad = |x1: [Cx; 3], y1: [Cx; 3], one: [Cx; 3]| {
        let lin = |a: f64, b: f64, k: f64| -> [Cx; 3] {
            std::array::from_fn(|i| {
                cx(
                    a * x1[i].re + b * y1[i].re + k * one[i].re,
                    a * x1[i].im + b * y1[i].im + k * one[i].im,
                )
            })
        };
        let (x, y) = (lin(ux, vx, ox), lin(uy, vy, oy));
        let mut out = [cx(0.0, 0.0); 5];
        for i in 0..3 {
            for j in 0..3 {
                for (k, p, r) in [(q[0], x, x), (q[2], y, y), (q[3], x, one), (q[5], one, one)] {
                    let (a, b) = (p[i], r[j]);
                    out[i + j].re += k * (a.re * b.re - a.im * b.im);
                    out[i + j].im += k * (a.re * b.im + a.im * b.re);
                }
            }
        }
        out
    };
    let (z, r) = (cx(0.0, 0.0), |x: f64| cx(x, 0.0));
    let (a, b) = (c.a, c.b);
    let coef = match c.kind {
        ConicKind::Ellipse => quad(
            [r(a / 2.0), z, r(a / 2.0)],
            [cx(0.0, -b / 2.0), z, cx(0.0, b / 2.0)],
            [z, r(1.0), z],
        ),
        ConicKind::Hyperbola => quad([r(a / 2.0), z, r(a / 2.0)], [r(b / 2.0), z, r(-b / 2.0)], [z, r(1.0), z]),
        ConicKind::Parabola => quad([r(a), z, z], [z, r(2.0 * a), z], [z, z, r(1.0)]),
    };
    // Hyperbolas with the same asymptotes meet only by rounding, very far away.
    let far = 1e6 * (c.a + c.b + d.a + d.b + c.c.dist(d.c));
    let f = |p: V3| {
        let (x, y) = d.local(p);
        q[0] * x * x + q[2] * y * y + q[3] * x + q[5]
    };
    let mut ts: Vec<f64> = vec![];
    for w in poly_roots(&coef) {
        let mut t = match c.kind {
            ConicKind::Ellipse if (w.abs() - 1.0).abs() < 1e-4 => w.im.atan2(w.re),
            ConicKind::Ellipse => continue,
            ConicKind::Hyperbola if w.abs() < 1e-9 => continue,
            _ if w.im.abs() > 1e-4 * (1.0 + w.abs()) => continue,
            _ => w.re,
        };
        // Newton polish on the real curve.
        for _ in 0..30 {
            let h = 1e-6 * (1.0 + t.abs());
            let (y, dy) = (f(c.at(t)), (f(c.at(t + h)) - f(c.at(t - h))) / (2.0 * h));
            if y == 0.0 || dy.abs() < 1e-300 {
                break;
            }
            let s = (y / dy).clamp(-0.1 * (1.0 + t.abs()), 0.1 * (1.0 + t.abs()));
            t -= s;
            if s.abs() < 1e-15 * (1.0 + t.abs()) {
                break;
            }
        }
        if c.kind == ConicKind::Ellipse {
            t = wrap(t);
        }
        let p = c.at(t);
        let near = d.at(d.nearest(p)).dist(p) <= 1e-6 * (1.0 + p.dist(c.c));
        if near && p.dist(c.c) < far && !ts.iter().any(|&s| c.at(s).dist(p) <= 1e-5 * (c.a + c.b)) {
            ts.push(t);
        }
    }
    ts.sort_by(f64::total_cmp);
    ts.into_iter().map(|t| Some(c.at(t)).filter(|&p| on_arc(c, p) && on_arc(d, p))).collect()
}

fn circle_circle(c: &Conic, d: &Conic) -> [Option<V3>; 2] {
    let w = d.c - c.c;
    let k = w.len();
    let Some(e) = w.unit() else { return [None; 2] };
    let x = (k * k + c.a * c.a - d.a * d.a) / (2.0 * k);
    let h2 = c.a * c.a - x * x;
    if h2 < -1e-10 * c.a * c.a.max(k) || k <= EPS * c.a {
        return [None; 2];
    }
    let h = canonical(c.n()).cross(e) * h2.max(0.0).sqrt();
    let m = c.c + e * x;
    [Some(m + h), Some(m - h)]
}

pub fn plane_plane(a: &Plane, b: &Plane) -> Option<Line> {
    let d = a.n.cross(b.n);
    if d.len() <= 1e-9 {
        return None;
    }
    // Closest point to a's anchor that lies on both planes.
    let along = d.cross(a.n);
    let q = a.p + along * (-b.dist(a.p) / along.dot(b.n));
    Some(Line { p: q, d: canonical(d.unit()?), ext: Extent::Line })
}

pub fn plane_sphere(p: &Plane, c: V3, r: f64) -> Option<Conic> {
    let h = p.dist(c);
    let q = r * r - h * h;
    (q > 1e-12 * r * r).then(|| Conic::circle(p.foot(c), q.sqrt(), p.n))
}

pub fn sphere_sphere(c: V3, r: f64, d: V3, s: f64) -> Option<Conic> {
    let w = d - c;
    let k = w.len();
    let e = w.unit()?;
    let x = (k * k + r * r - s * s) / (2.0 * k);
    let q = r * r - x * x;
    (q > 1e-12 * r * r).then(|| Conic::circle(c + e * x, q.sqrt(), canonical(e)))
}

/// Closed boundary runs of flat or sampled shapes, as point lists.
pub fn outline(v: &Value) -> Option<Vec<(Vec<V3>, bool)>> {
    match v {
        Value::Polygon(p) => Some(vec![(p.clone(), true)]),
        Value::Curve { runs, closed } => Some(runs.iter().map(|r| (r.clone(), *closed)).collect()),
        _ => None,
    }
}

fn sides(v: &Value) -> Vec<Line> {
    let mut out = vec![];
    for (p, closed) in outline(v).unwrap_or_default() {
        for i in 0..p.len().saturating_sub(!closed as usize) {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            if a != b {
                out.push(Line { p: a, d: b - a, ext: Extent::Segment });
            }
        }
    }
    out
}

/// Line parameters where the infinite line crosses the surface of a solid, ascending.
pub fn line_solid(l: &Line, s: &Solid) -> Vec<f64> {
    let mut ts = vec![];
    match s {
        Solid::Poly { faces, .. } => {
            for i in 0..faces.len() {
                let f = s.face(i).unwrap_or_default();
                let Some(pl) = polygon_plane(&f) else { continue };
                if let Some(t) = line_plane(l, &pl) {
                    let q = l.p + l.d * t;
                    if in_polygon(&f, pl.n, q) || near_boundary(&f, q) {
                        ts.push(t);
                    }
                }
            }
        }
        Solid::Cone { base, apex, cut } => {
            // Homogeneous coordinates: scale each point of the line onto the base plane.
            let n = base.n();
            let h = (*apex - base.c).dot(n);
            let q = base.implicit();
            // Point X on the cone iff its projection from the apex onto the base plane is on the base.
            let (w0, w1) = ((l.p - *apex).dot(n), l.d.dot(n));
            // projected = apex + (X − apex)·(−h / w); multiply through by w.
            let a = *apex - base.c;
            let f = |e: V3| {
                let (ax, x0, x1) = (a.dot(e), (l.p - *apex).dot(e), l.d.dot(e));
                (ax * w0 - h * x0, ax * w1 - h * x1)
            };
            let ((x0, x1), (y0, y1)) = (f(base.u), f(base.v));
            if let Some((s0, s1)) = quadratic(
                q[0] * x1 * x1 + q[2] * y1 * y1 + q[5] * w1 * w1,
                2.0 * (q[0] * x0 * x1 + q[2] * y0 * y1 + q[5] * w0 * w1),
                q[0] * x0 * x0 + q[2] * y0 * y0 + q[5] * w0 * w0,
            ) {
                for t in [s0, s1] {
                    let k = (l.p + l.d * t - base.c).dot(n) / h;
                    if (-1e-9..=cut + 1e-9).contains(&k) {
                        ts.push(t);
                    }
                }
            }
            s.rims().iter().for_each(|c| push_disk(l, c, &mut ts));
        }
        Solid::Cylinder { base, h } => {
            let n = base.n();
            let hn = h.dot(n);
            let q = base.implicit();
            let f = |e: V3| {
                let sh = h.dot(e) / hn;
                let (p, d) = (l.p - base.c, l.d);
                (p.dot(e) - p.dot(n) * sh, d.dot(e) - d.dot(n) * sh)
            };
            let ((x0, x1), (y0, y1)) = (f(base.u), f(base.v));
            if hypot(x1, y1) > EPS * l.d.len()
                && let Some((s0, s1)) = quadratic(
                    q[0] * x1 * x1 + q[2] * y1 * y1,
                    2.0 * (q[0] * x0 * x1 + q[2] * y0 * y1),
                    q[0] * x0 * x0 + q[2] * y0 * y0 + q[5],
                )
            {
                for t in [s0, s1] {
                    let k = (l.p + l.d * t - base.c).dot(n) / hn;
                    if (-1e-9..=1.0 + 1e-9).contains(&k) {
                        ts.push(t);
                    }
                }
            }
            push_disk(l, base, &mut ts);
            push_disk(l, &Conic { c: base.c + *h, ..*base }, &mut ts);
        }
    }
    ts.sort_by(f64::total_cmp);
    let k = l.d.len();
    ts.dedup_by(|a, b| (*a - *b).abs() * k < 1e-9 * (1.0 + l.p.mag()));
    ts
}

fn push_disk(l: &Line, c: &Conic, ts: &mut Vec<f64>) {
    if let Some(t) = line_plane(l, &c.plane()) {
        let q = l.p + l.d * t;
        if c.inside(q) || on_conic(c, q) {
            ts.push(t);
        }
    }
}

fn near_boundary(p: &[V3], q: V3) -> bool {
    (0..p.len()).any(|i| {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let l = Line { p: a, d: b - a, ext: Extent::Segment };
        l.at(l.clamp(l.param(q))).dist(q) <= 1e-9 * (1.0 + q.mag())
    })
}

/// How many intersection slots a pair of kinds can have.
pub const MAX_SLOTS: usize = 64;

/// Common points of two objects. The position in the list is the stable identity of the
/// solution; `None` marks a solution that does not exist right now.
pub fn intersect(a: &Value, b: &Value) -> Vec<Option<V3>> {
    use Value as W;
    match (a, b) {
        (W::Line(l), W::Line(m)) => vec![
            line_line(l, m).filter(|&(s, t)| l.has(s) && m.has(t)).map(|(s, _)| l.at(s)),
        ],
        (W::Line(l), W::Conic(c)) | (W::Conic(c), W::Line(l)) => line_conic(l, c).to_vec(),
        (W::Conic(c), W::Conic(d)) => conic_conic(c, d),
        (W::Line(l), W::Plane(p)) | (W::Plane(p), W::Line(l)) => {
            vec![line_plane(l, p).filter(|&t| l.has(t)).map(|t| l.at(t))]
        }
        (W::Conic(c), W::Plane(p)) | (W::Plane(p), W::Conic(c)) => match plane_plane(&c.plane(), p) {
            Some(l) => line_conic(&l, c).to_vec(),
            None => vec![],
        },
        (W::Line(l), W::Sphere { c, r }) | (W::Sphere { c, r }, W::Line(l)) => match line_sphere(l, *c, *r) {
            Some((s, t)) => [s, t].map(|t| l.has(t).then(|| l.at(t))).to_vec(),
            None => vec![None; 2],
        },
        (W::Conic(k), W::Sphere { c, r }) | (W::Sphere { c, r }, W::Conic(k)) => {
            match plane_sphere(&k.plane(), *c, *r) {
                Some(d) => conic_conic(k, &d),
                None => vec![],
            }
        }
        (W::Line(l), W::Solid(s)) | (W::Solid(s), W::Line(l)) => {
            line_solid(l, s).into_iter().map(|t| l.has(t).then(|| l.at(t))).collect()
        }
        // Flat regions pierced by a line, or cut along their boundary in their own plane.
        (W::Line(l), f @ (W::Polygon(_) | W::Curve { .. })) | (f @ (W::Polygon(_) | W::Curve { .. }), W::Line(l)) => {
            let plane = f.plane();
            if let (W::Polygon(p), Some(pl)) = (f, plane)
                && !in_plane(l, &pl)
            {
                return vec![
                    line_plane(l, &pl)
                        .filter(|&t| l.has(t))
                        .map(|t| l.at(t))
                        .filter(|&q| in_polygon(p, pl.n, q) || near_boundary(p, q)),
                ];
            }
            // Solutions beyond the end of a segment count as well, so that the others keep their number.
            collect(sides(f).iter().filter_map(|s| line_line(l, s).filter(|&(_, v)| s.has(v)).map(|(u, _)| (u, l.at(u)))))
                .into_iter()
                .map(|p| p.filter(|&p| l.has(l.param(p))))
                .collect()
        }
        (W::Conic(c), f @ (W::Polygon(_) | W::Curve { .. })) | (f @ (W::Polygon(_) | W::Curve { .. }), W::Conic(c)) => {
            collect(sides(f).iter().enumerate().flat_map(|(i, s)| {
                line_conic(s, c).into_iter().flatten().map(move |p| (i as f64 + s.param(p), p)).collect::<Vec<_>>()
            }))
        }
        (f @ (W::Polygon(_) | W::Curve { .. }), g @ (W::Polygon(_) | W::Curve { .. })) => {
            let gs = sides(g);
            collect(sides(f).iter().enumerate().flat_map(|(i, s)| {
                gs.iter()
                    .filter_map(|t| line_line(s, t).filter(|&(u, v)| s.has(u) && t.has(v)))
                    .map(|(u, _)| (i as f64 + u, s.at(u)))
                    .collect::<Vec<_>>()
            }))
        }
        _ => vec![],
    }
}

/// Sorts candidates by their position along the curve and merges duplicates.
fn collect(it: impl Iterator<Item = (f64, V3)>) -> Vec<Option<V3>> {
    let mut v: Vec<(f64, V3)> = it.collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<Option<V3>> = vec![];
    for (_, p) in v {
        if !out.iter().flatten().any(|q| q.dist(p) <= 1e-9 * (1.0 + p.mag())) {
            out.push(Some(p));
        }
    }
    out.truncate(MAX_SLOTS);
    out
}

/// Lines through `p` touching the conic. Both slots are equal when `p` is on the curve.
pub fn tangents(p: V3, c: &Conic) -> Option<[Line; 2]> {
    if !c.plane().contains(p) {
        return None;
    }
    let (x, y) = c.local(p);
    let q = c.implicit();
    let f = q[0] * x * x + q[2] * y * y + q[3] * x + q[5];
    let grad = |x: f64, y: f64| (2.0 * q[0] * x + q[3], 2.0 * q[2] * y);
    // The equation of a parabola is in units of length.
    let unit = if c.kind == ConicKind::Parabola { c.a * c.a } else { 1.0 };
    if f.abs() <= 1e-9 * (1.0 + (x / c.a).powi(2)) * unit || on_conic(c, p) {
        let (gx, gy) = grad(x, y);
        let d = (c.v * gx - c.u * gy).unit()? * c.a;
        return Some([Line { p, d, ext: Extent::Line }; 2]);
    }
    // Touching points lie on the polar line of p.
    let polar = polar(p, c)?;
    let (s, t) = line_conic_coplanar(&polar, c)?;
    let l = |t: f64| Line { p, d: polar.p + polar.d * t - p, ext: Extent::Line };
    let (l, m) = (l(s), l(t));
    // Order by turning direction, so that the two solutions keep their identity. The points
    // of a hyperbola are in order already, and its tangents may touch different branches.
    if c.kind == ConicKind::Hyperbola {
        return Some([l, m]);
    }
    Some(if l.d.cross(m.d).dot(canonical(c.n())) >= 0.0 { [l, m] } else { [m, l] })
}

/// Tangents parallel to direction `d`.
pub fn tangents_along(d: V3, c: &Conic) -> Option<[Line; 2]> {
    if d.dot(c.n()).abs() > 1e-9 * d.len() {
        return None;
    }
    let (dx, dy) = (d.dot(c.u), d.dot(c.v));
    let q = c.implicit();
    // Gradient is orthogonal to d on a diameter: 2A x dx + D dx + 2C y dy = 0.
    let (a, b, k) = (2.0 * q[0] * dx, 2.0 * q[2] * dy, q[3] * dx);
    let nn = a * a + b * b;
    if nn < 1e-300 {
        return None;
    }
    let o = c.c + (c.u * a + c.v * b) * (-k / nn);
    let dia = Line { p: o, d: (c.v * a - c.u * b).unit()? * c.a, ext: Extent::Line };
    let (s, t) = line_conic_coplanar(&dia, c)?;
    let l = |t: f64| Line { p: dia.p + dia.d * t, d, ext: Extent::Line };
    Some([l(s), l(t)])
}

/// Polar line of `p`; `None` for the centre.
pub fn polar(p: V3, c: &Conic) -> Option<Line> {
    if !c.plane().contains(p) {
        return None;
    }
    let (x, y) = c.local(p);
    let q = c.implicit();
    let (a, b) = (q[0] * x + q[3] / 2.0, q[2] * y);
    let k = q[3] / 2.0 * x + q[5];
    let nn = a * a + b * b;
    if c.kind != ConicKind::Parabola && nn.sqrt() * c.a.max(c.b) < 1e-12 {
        return None;
    }
    let o = c.c + (c.u * a + c.v * b) * (-k / nn);
    Some(Line { p: o, d: (c.v * a - c.u * b).unit()? * c.a, ext: Extent::Line })
}

/// Common tangents of two circles: slots 0–1 outer, 2–3 inner.
pub fn common_tangents(c: &Conic, d: &Conic) -> [Option<Line>; 4] {
    let n = canonical(c.n());
    if !c.is_circle() || !d.is_circle() || !c.plane().contains(d.c) || !parallel(c.n(), d.n()) {
        return [None; 4];
    }
    let w = d.c - c.c;
    let Some(e) = w.unit() else { return [None; 4] };
    let g = n.cross(e);
    let one = |inner: bool, s: f64| {
        let r2 = if inner { -d.a } else { d.a };
        let k = (c.a - r2) / w.len();
        if k.abs() > 1.0 + 1e-12 {
            return None;
        }
        let m = e * k.clamp(-1.0, 1.0) + g * (s * (1.0 - k * k).max(0.0).sqrt());
        let (p, q) = (c.c + m * c.a, d.c + m * r2);
        let dir = if p.dist(q) > 1e-9 * w.len() { q - p } else { n.cross(m) * w.len() };
        Some(Line { p, d: dir, ext: Extent::Line })
    };
    [one(false, 1.0), one(false, -1.0), one(true, 1.0), one(true, -1.0)]
}

pub fn circle3(a: V3, b: V3, c: V3) -> Option<Conic> {
    let (u, v) = (b - a, c - a);
    let n = u.cross(v);
    let nn = n.dot(n);
    if n.len() <= 1e-10 * u.len() * v.len() || nn == 0.0 {
        return None;
    }
    let o = (v.cross(n) * u.dot(u) + n.cross(u) * v.dot(v)) * (0.5 / nn);
    Some(Conic::circle(a + o, o.len(), canonical(n.unit()?)))
}

pub fn sphere4(a: V3, b: V3, c: V3, d: V3) -> Option<(V3, f64)> {
    let (u, v, w) = (b - a, c - a, d - a);
    let det = u.dot(v.cross(w));
    if det.abs() <= 1e-10 * u.len() * v.len() * w.len() {
        return None;
    }
    let o = (v.cross(w) * u.dot(u) + w.cross(u) * v.dot(v) + u.cross(v) * w.dot(w)) * (0.5 / det);
    Some((a + o, o.len()))
}

/// Conic through five points of a plane. Degenerate cases (three on a line) give `None`.
pub fn conic5(p: &[V3; 5]) -> Option<Conic> {
    let pl = polygon_plane(&p[..3]).or_else(|| polygon_plane(&p[1..4])).or_else(|| polygon_plane(&p[2..5]))?;
    if !p.iter().all(|&q| pl.dist(q).abs() <= 1e-7 * (1.0 + q.mag())) {
        return None;
    }
    // Centre and scale the points for a well-conditioned system.
    let c = p.iter().fold(ORIGIN, |s, &q| s + q) * 0.2;
    let s = p.iter().map(|q| q.dist(c)).fold(0.0, f64::max);
    if s < 1e-300 {
        return None;
    }
    let (u, v) = basis(pl.n);
    let rows = p.map(|q| {
        let (x, y) = ((q - c).dot(u) / s, (q - c).dot(v) / s);
        [x * x, x * y, y * y, x, y, 1.0]
    });
    let k = conic_from(null_vector(rows)?)?;
    let at = |x: f64, y: f64| c + u * (x * s) + v * (y * s);
    let o = at(k.c.x, k.c.y);
    Some(Conic {
        c: o,
        u: at(k.c.x + k.u.x, k.c.y + k.u.y) - o,
        v: at(k.c.x + k.v.x, k.c.y + k.v.y) - o,
        ..k
    })
    .map(|k| {
        let (l, a, b) = (1.0 / s, k.a * s, k.b * s);
        Conic { u: k.u * l, v: k.v * l, a, b, ..k }
    })
}

/// Canonical form of `A x² + B xy + C y² + D x + E y + F = 0` in the xy-plane.
pub fn conic_from(q: [f64; 6]) -> Option<Conic> {
    let [a, b, c, d, e, f] = q;
    let size = a.abs().max(b.abs()).max(c.abs());
    if size < 1e-12 * d.abs().max(e.abs()).max(f.abs()) {
        return None;
    }
    // Rotate the axes so that the mixed term vanishes.
    let th = 0.5 * b.atan2(a - c);
    let (s, k) = th.sin_cos();
    let (l1, l2) = (a * k * k + b * k * s + c * s * s, a * s * s - b * k * s + c * k * k);
    let (d1, e1) = (d * k + e * s, e * k - d * s);
    let (u, v) = (v3(k, s, 0.0), v3(-s, k, 0.0));
    let full = |kind, x: f64, y: f64, u, v, a, b| {
        Some(Conic { kind, c: (v3(k, s, 0.0) * x) + (v3(-s, k, 0.0) * y), u, v, a, b, arc: None, sector: false })
    };
    let tiny = 1e-9 * size;
    if l1.abs() <= tiny || l2.abs() <= tiny {
        // Parabola: one squared term only.
        let (l, p, r, u, v, swap) = if l1.abs() <= tiny { (l2, d1, e1, u, v, false) } else { (l1, e1, d1, v, -u, true) };
        if p.abs() <= 1e-9 * size {
            return None;
        }
        let y0 = -r / (2.0 * l);
        let x0 = -(f - r * r / (4.0 * l)) / p;
        let g = -p / (4.0 * l);
        let (x, y) = if swap { (y0, x0) } else { (x0, y0) };
        return if g > 0.0 { full(ConicKind::Parabola, x, y, u, v, g, g) } else { full(ConicKind::Parabola, x, y, -u, -v, -g, -g) };
    }
    let (x0, y0) = (-d1 / (2.0 * l1), -e1 / (2.0 * l2));
    let r = d1 * d1 / (4.0 * l1) + e1 * e1 / (4.0 * l2) - f;
    if r.abs() <= 1e-10 * size.max(f.abs()) {
        return None; // a pair of lines or a single point
    }
    let (p, q) = (r / l1, r / l2);
    match (p > 0.0, q > 0.0) {
        (true, true) if p >= q => full(ConicKind::Ellipse, x0, y0, u, v, p.sqrt(), q.sqrt()),
        (true, true) => full(ConicKind::Ellipse, x0, y0, v, -u, q.sqrt(), p.sqrt()),
        (true, false) => full(ConicKind::Hyperbola, x0, y0, u, v, p.sqrt(), (-q).sqrt()),
        (false, true) => full(ConicKind::Hyperbola, x0, y0, v, -u, q.sqrt(), (-p).sqrt()),
        _ => None,
    }
}

/// A corner of a body, twice, or the ends of an edge that a plane cuts, the smaller one first
pub type Spot = (u32, u32);
pub type Side = (Spot, Spot);

/// How far the corners are above a plane. In the plane it is exactly 0.
pub fn heights(verts: &[V3], pl: &Plane) -> Vec<f64> {
    let size = verts.iter().map(|v| v.dist(verts[0])).fold(0.0, f64::max);
    let near = |p: V3| 1e-9 * size + 1e-12 * p.mag().max(pl.p.mag());
    verts.iter().map(|&p| Some(pl.dist(p)).filter(|d| d.abs() > near(p)).unwrap_or(0.0)).collect()
}
pub fn spot(verts: &[V3], h: &[f64], (a, b): Spot) -> V3 {
    let (a, b) = (a as usize, b as usize);
    if a == b { verts[a] } else { verts[a].lerp(verts[b], h[a] / (h[a] - h[b])) }
}

/// The parts of all faces above a plane, and the sides in the plane that they leave open,
/// against the direction of the faces.
pub fn above(verts: &[V3], faces: &[Vec<u32>], h: &[f64]) -> Option<(Vec<Vec<Spot>>, Vec<Side>)> {
    let d = |i: u32| h[i as usize];
    let (mut parts, mut rim) = (vec![], vec![]);
    for f in faces.iter().filter(|f| f.iter().any(|&i| d(i) > 0.0)) {
        if f.iter().all(|&i| d(i) >= 0.0) && f.iter().filter(|&&i| d(i) == 0.0).count() < 2 {
            parts.push(f.iter().map(|&i| (i, i)).collect());
            continue;
        }
        // Pieces of the outline above the plane, each from the plane to the plane
        let from = f.iter().position(|&i| d(i) <= 0.0)?;
        let mut open: Vec<Vec<Spot>> = vec![];
        for k in from..from + f.len() {
            let (a, b) = (f[k % f.len()], f[(k + 1) % f.len()]);
            let cross = (a.min(b), a.max(b));
            if d(b) > 0.0 && d(a) <= 0.0 {
                open.push(vec![if d(a) == 0.0 { (a, a) } else { cross }]);
            }
            if d(a) > 0.0 || d(b) > 0.0 {
                let end = if d(b) < 0.0 { cross } else { (b, b) };
                open.last_mut()?.push(end);
            }
        }
        // Next to the plane the face lies between the first and the second end, the third and the fourth …
        let mut ends: Vec<(usize, bool)> = (0..open.len()).flat_map(|i| [(i, false), (i, true)]).collect();
        let at = |&(i, last): &(usize, bool)| spot(verts, h, if last { open[i][open[i].len() - 1] } else { open[i][0] });
        let o = at(ends.first()?);
        let u = ends.iter().map(|e| at(e) - o).max_by(|x, y| x.len().total_cmp(&y.len()))?;
        ends.sort_by(|x, y| (at(x) - o).dot(u).total_cmp(&(at(y) - o).dot(u)));
        // Two pieces may touch in a corner of the plane: one of them ends where the other begins.
        for k in (1..ends.len() - 1).step_by(2) {
            if ends[k].1 == ends[k - 1].1 {
                ends.swap(k, k + 1);
            }
        }
        let mut left: Vec<usize> = (0..open.len()).collect();
        while let Some(first) = left.pop() {
            let (mut g, mut i) = (vec![], first);
            loop {
                g.extend(&open[i]);
                let next = ends[ends.iter().position(|e| *e == (i, true))? ^ 1];
                if next.1 {
                    return None;
                }
                let (x, y) = (open[i][open[i].len() - 1], open[next.0][0]);
                if x == y { g.pop(); } else { rim.push((y, x)); }
                i = next.0;
                if i == first {
                    break;
                }
                left.retain(|&k| k != i);
            }
            parts.push(g);
        }
    }
    Some((parts, rim))
}

/// Joins sides to closed outlines that pass every corner once.
pub fn rings(mut rim: Vec<Side>) -> Option<Vec<Vec<Spot>>> {
    // There is nothing between two sides that run along each other.
    while let Some((i, j)) = (0..rim.len()).find_map(|i| Some((i, rim[i + 1..].iter().position(|r| *r == (rim[i].1, rim[i].0))? + i + 1))) {
        rim.remove(j);
        rim.remove(i);
    }
    let (mut out, mut way) = (vec![], Vec::<Spot>::new());
    while let Some(k) = way.last().map_or(rim.len().checked_sub(1), |e| rim.iter().position(|r| r.0 == *e)) {
        let (a, b) = rim.remove(k);
        if way.is_empty() {
            way.push(a);
        }
        if let Some(i) = way.iter().position(|w| *w == b) {
            out.push(way.split_off(i));
            if i > 0 {
                way.push(b);
            }
        } else {
            way.push(b);
        }
    }
    way.is_empty().then_some(out)
}

/// Cross-section of a solid with a plane.
pub fn section(pl: &Plane, s: &Solid) -> Option<Value> {
    match s {
        Solid::Poly { verts, faces } => {
            let h = heights(verts, pl);
            let (_, mut rim) = above(verts, faces, &h)?;
            // Faces in the plane with the body below them belong to the section, too.
            let flat = |f: &&Vec<u32>| f.iter().all(|&i| h[i as usize] == 0.0);
            let corners = |f: &[u32]| f.iter().map(|&i| verts[i as usize]).collect::<Vec<_>>();
            for f in faces.iter().filter(flat).filter(|f| newell(&corners(f)).dot(pl.n) > 0.0) {
                rim.extend((0..f.len()).map(|k| (f[(k + 1) % f.len()], f[k])).map(|(a, b)| ((a, a), (b, b))));
            }
            let size = verts.iter().map(|v| v.dist(verts[0])).fold(0.0, f64::max);
            let mut loops: Vec<Vec<V3>> = vec![];
            for r in rings(rim)? {
                let mut p: Vec<(Spot, V3)> = r.into_iter().map(|k| (k, spot(verts, &h, k))).collect();
                p.dedup_by(|a, b| a.1.dist(b.1) <= 1e-9 * size);
                while p.len() > 1 && p[0].1.dist(p[p.len() - 1].1) <= 1e-9 * size {
                    p.pop();
                }
                // Where the outline goes straight through a corner of the body, it has none itself.
                let n = p.len();
                let bent = |k: usize| !parallel(p[k].1 - p[(k + n - 1) % n].1, p[(k + 1) % n].1 - p[k].1);
                loops.push((0..n).filter(|&k| p[k].0.0 != p[k].0.1 || bent(k)).map(|k| p[k].1).collect());
            }
            loops.retain(|p| p.len() >= 3 && polygon_area(p) > 1e-12 * size * size);
            match loops.len() {
                0 => None,
                1 => loops.pop().map(Value::Polygon),
                _ => Some(Value::Curve { runs: loops, closed: true }),
            }
        }
        Solid::Cone { base, .. } | Solid::Cylinder { base, .. } => {
            let ruling = |t: f64| s.ruling(t).unwrap_or(Line { p: base.at(t), d: ORIGIN, ext: Extent::Segment });
            let rims = s.rims();
            // Signed distance of a rim from the plane: g + r cos(t - m). Where is it zero?
            let roots = |c: &Conic| {
                let (g, x, y) = (pl.dist(c.c), c.a * pl.n.dot(c.u), c.b * pl.n.dot(c.v));
                let (r, m) = (x.hypot(y), y.atan2(x));
                (g.abs() < r).then(|| (-g / r).acos()).map(|w| [wrap(m - w), wrap(m + w)])
            };
            let size = base.a + base.b + ruling(0.0).d.len();
            // How far the plane is from the apex, or how much a ruling of a cylinder leaves it
            let away = match s {
                Solid::Cone { apex, .. } => pl.dist(*apex),
                Solid::Cylinder { h, .. } => pl.n.dot(*h),
                Solid::Poly { .. } => 0.0,
            };
            if away.abs() <= 1e-9 * size {
                // The plane contains rulings: a triangle or four corners.
                let [a, b] = roots(base)?.map(ruling);
                let mut v = vec![a.p, b.p, b.p + b.d];
                if s.tip().is_none() {
                    v.push(a.p + a.d);
                }
                return Some(Value::Polygon(v));
            }
            let mut cuts: Vec<f64> = rims.iter().filter_map(roots).flatten().collect();
            cuts.sort_by(f64::total_cmp);
            let all = cuts.is_empty();
            if all {
                cuts.push(0.0);
            }
            const N: usize = 180;
            let mut pts: Vec<V3> = vec![];
            for (i, &a) in cuts.iter().enumerate() {
                let b = cuts.get(i + 1).copied().unwrap_or(cuts[0] + TAU);
                let on = |t: f64| line_plane(&ruling(t), pl);
                // From one crossing of a rim to the next, all rulings meet the plane or none does.
                if on(0.5 * (a + b)).is_some_and(|k| (0.0..=1.0).contains(&k)) {
                    let at = |t: f64| on(t).map(|k| ruling(t).at(k.clamp(0.0, 1.0)));
                    pts.extend((0..=N).filter_map(|i| at(a + (b - a) * i as f64 / N as f64)));
                }
            }
            if pts.is_empty() {
                return None;
            }
            if all {
                let five = [0.0, 1.1, 2.3, 3.7, 5.0].map(|a| {
                    let l = ruling(a);
                    line_plane(&l, pl).map(|k| l.at(k))
                });
                if let [Some(a), Some(b), Some(c), Some(d), Some(e)] = five
                    && let Some(mut k) = conic5(&[a, b, c, d, e])
                    && k.kind == ConicKind::Ellipse
                {
                    if (k.a - k.b).abs() < 1e-9 * k.a {
                        k = Conic::circle(k.c, k.a, pl.n);
                    }
                    return Some(Value::Conic(k));
                }
            }
            if pts.len() < 3 {
                return None;
            }
            // Convex solid, convex section: order the points around their centre.
            let c = pts.iter().fold(ORIGIN, |s, &p| s + p) * (1.0 / pts.len() as f64);
            let (u, v) = basis(pl.n);
            let ang = |p: &V3| (*p - c).dot(v).atan2((*p - c).dot(u));
            pts.sort_by(|p, q| ang(p).total_cmp(&ang(q)));
            let size = pts.iter().map(|p| p.dist(c)).fold(0.0, f64::max);
            pts.dedup_by(|a, b| a.dist(*b) <= 1e-9 * size);
            (pts.len() >= 3 && polygon_area(&pts) > 1e-9 * size * size)
                .then_some(Value::Curve { runs: vec![pts], closed: true })
        }
    }
}

/// A similarity: rotation/reflection `m` times scale `k`, then a shift.
#[derive(Clone, Copy, Debug)]
pub struct Xf {
    /// Images of the unit vectors (orthonormal, possibly left-handed).
    pub m: [V3; 3],
    pub k: f64,
    pub t: V3,
}

impl Xf {
    pub fn dir(&self, d: V3) -> V3 {
        self.m[0] * d.x + self.m[1] * d.y + self.m[2] * d.z
    }
    pub fn pt(&self, p: V3) -> V3 {
        self.dir(p) * self.k + self.t
    }
    fn fixing(m: [V3; 3], k: f64, c: V3) -> Xf {
        let mut x = Xf { m, k, t: ORIGIN };
        x.t = c - x.pt(c);
        x
    }
    /// This movement first, then `o`.
    pub fn then(&self, o: &Xf) -> Xf {
        Xf { m: self.m.map(|c| o.dir(c)), k: self.k * o.k, t: o.pt(self.t) }
    }
    pub fn translate(v: V3) -> Xf {
        Xf { m: [X, Y, Z], k: 1.0, t: v }
    }
    pub fn rotate(c: V3, n: V3, a: f64) -> Xf {
        Xf::fixing([X.rotated(n, a), Y.rotated(n, a), Z.rotated(n, a)], 1.0, c)
    }
    pub fn dilate(c: V3, k: f64) -> Xf {
        let s = if k < 0.0 { -1.0 } else { 1.0 };
        Xf::fixing([X * s, Y * s, Z * s], k.abs(), c)
    }
    pub fn mirror_plane(p: &Plane) -> Xf {
        let f = |e: V3| e - p.n * (2.0 * e.dot(p.n));
        Xf::fixing([f(X), f(Y), f(Z)], 1.0, p.p)
    }
    pub fn mirror_line(p: V3, d: V3) -> Option<Xf> {
        let u = d.unit()?;
        let f = |e: V3| u * (2.0 * e.dot(u)) - e;
        Some(Xf::fixing([f(X), f(Y), f(Z)], 1.0, p))
    }
    pub fn mirror_point(p: V3) -> Xf {
        Xf::dilate(p, -1.0)
    }
    /// Does it turn the plane or space inside out?
    fn det(&self) -> f64 {
        self.m[0].dot(self.m[1].cross(self.m[2]))
    }

    fn conic(&self, c: &Conic) -> Conic {
        let (u, v) = (self.dir(c.u), self.dir(c.v));
        let mut out = Conic { c: self.pt(c.c), u, v, a: c.a * self.k, b: c.b * self.k, ..*c };
        if out.is_circle() {
            // Back to the standard frame, so that points keep a predictable parameter.
            let n = canonical(out.n());
            let (bu, bv) = basis(n);
            if let Some((s, w)) = c.arc {
                let (mut p, q) = (out.at(s), out.at(s + w));
                if out.n().dot(n) < 0.0 {
                    p = q;
                }
                out.arc = Some((wrap((p - out.c).dot(bv).atan2((p - out.c).dot(bu))), w));
            }
            (out.u, out.v) = (bu, bv);
        }
        out
    }

    pub fn apply(&self, x: &Value) -> Value {
        match x {
            Value::Point(p) => Value::Point(self.pt(*p)),
            Value::Vector { at, v } => Value::Vector { at: self.pt(*at), v: self.dir(*v) * self.k },
            Value::Line(l) => Value::Line(Line { p: self.pt(l.p), d: self.dir(l.d) * self.k, ext: l.ext }),
            Value::Plane(p) => Value::Plane(Plane { p: self.pt(p.p), n: canonical(self.dir(p.n)) }),
            Value::Conic(c) => Value::Conic(self.conic(c)),
            Value::Polygon(p) => Value::Polygon(p.iter().map(|&q| self.pt(q)).collect()),
            Value::Sphere { c, r } => Value::Sphere { c: self.pt(*c), r: r * self.k },
            Value::Solid(Solid::Poly { verts, faces }) => {
                let flip = self.det() < 0.0;
                Value::Solid(Solid::Poly {
                    verts: verts.iter().map(|&q| self.pt(q)).collect(),
                    faces: faces
                        .iter()
                        .map(|f| if flip { f.iter().rev().copied().collect() } else { f.clone() })
                        .collect(),
                })
            }
            Value::Solid(Solid::Cone { base, apex, cut }) => {
                Value::Solid(Solid::Cone { base: self.conic(base), apex: self.pt(*apex), cut: *cut })
            }
            Value::Solid(Solid::Cylinder { base, h }) => {
                Value::Solid(Solid::Cylinder { base: self.conic(base), h: self.dir(*h) * self.k })
            }
            Value::Text { s, at } => Value::Text { s: s.clone(), at: self.pt(*at) },
            Value::Curve { runs, closed } => Value::Curve {
                runs: runs.iter().map(|r| r.iter().map(|&q| self.pt(q)).collect()).collect(),
                closed: *closed,
            },
            _ => Value::Undef,
        }
    }
}

/// Inversion in a circle.
pub fn invert(x: &Value, k: &Conic) -> Option<Value> {
    let r2 = k.a * k.a;
    let inv = |p: V3| {
        let d = p - k.c;
        let q = d.dot(d);
        (q > 1e-24 * r2).then(|| k.c + d * (r2 / q))
    };
    if !k.is_circle() {
        return None;
    }
    match x {
        Value::Point(p) => inv(*p).map(Value::Point),
        Value::Line(l) if l.ext == Extent::Line => {
            let f = l.p + l.d * l.param(k.c);
            if f.dist(k.c) <= 1e-9 * (k.a + l.p.mag()) {
                return Some(x.clone());
            }
            let q = inv(f)?;
            Some(Value::Conic(Conic::circle(k.c.lerp(q, 0.5), k.c.dist(q) / 2.0, canonical(k.n()))))
        }
        Value::Conic(c) if c.is_circle() && c.arc.is_none() => {
            let w = c.c - k.c;
            let n = canonical(k.n());
            let e = w.unit().unwrap_or(k.u);
            let (p, q) = (c.c + e * c.a, c.c - e * c.a);
            match (inv(p).filter(|_| p.dist(k.c) > 1e-9 * c.a), inv(q).filter(|_| q.dist(k.c) > 1e-9 * c.a)) {
                (Some(p), Some(q)) => Some(Value::Conic(Conic::circle(p.lerp(q, 0.5), p.dist(q) / 2.0, n))),
                (Some(p), None) | (None, Some(p)) => {
                    Some(Value::Line(Line { p, d: n.cross(e) * k.a, ext: Extent::Line }))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Distance between two objects, with the pair of nearest points.
pub fn distance(a: &Value, b: &Value) -> Option<(f64, V3, V3)> {
    use Value as W;
    let two = |p: V3, q: V3| Some((p.dist(q), p, q));
    match (a, b) {
        (W::Point(p), W::Point(q)) => two(*p, *q),
        (W::Point(p), _) => nearest(b, *p).and_then(|q| two(*p, q)),
        (_, W::Point(_)) => distance(b, a).map(|(d, p, q)| (d, q, p)),
        (W::Line(l), W::Line(m)) => line_distance(l, m),
        (W::Line(l), W::Plane(p)) => match line_plane(l, p) {
            Some(t) if l.has(t) => two(l.at(t), l.at(t)),
            _ => {
                let (s, t) = l.range();
                let q = [s, t].into_iter().filter(|x| x.is_finite()).chain([0.0].into_iter().filter(|_| l.ext == Extent::Line));
                let q = q.map(|x| l.at(x)).min_by(|a, b| p.dist(*a).abs().total_cmp(&p.dist(*b).abs()))?;
                two(q, p.foot(q))
            }
        },
        (W::Plane(_), W::Line(_)) => distance(b, a).map(|(d, p, q)| (d, q, p)),
        (W::Plane(p), W::Plane(q)) => {
            if parallel(p.n, q.n) { two(p.p, q.foot(p.p)) } else { two(p.p, p.p).map(|(_, a, b)| (0.0, a, b)) }
        }
        _ => None,
    }
}

fn line_distance(l: &Line, m: &Line) -> Option<(f64, V3, V3)> {
    let (a, b, c) = (l.d.dot(l.d), l.d.dot(m.d), m.d.dot(m.d));
    let w = l.p - m.p;
    let (d, e) = (l.d.dot(w), m.d.dot(w));
    let den = a * c - b * b;
    let mut best: Option<(f64, V3, V3)> = None;
    let mut tryp = |s: f64, t: f64| {
        if s.is_finite() && t.is_finite() {
            let (p, q) = (l.at(l.clamp(s)), m.at(m.clamp(t)));
            let k = p.dist(q);
            if best.is_none_or(|b| k < b.0) {
                best = Some((k, p, q));
            }
        }
    };
    if den > 1e-14 * a * c {
        tryp((b * e - c * d) / den, (a * e - b * d) / den);
    }
    // Nearest pairs that involve an end point.
    for s in [0.0, 1.0].into_iter().filter(|&s| l.has(s)) {
        tryp(s, m.param(l.at(s)));
    }
    for t in [0.0, 1.0].into_iter().filter(|&t| m.has(t)) {
        tryp(l.param(m.at(t)), t);
    }
    best
}

/// Point of the object nearest to `p`. For solids and regions this is on the boundary
/// curve or surface.
pub fn nearest(x: &Value, p: V3) -> Option<V3> {
    match x {
        Value::Point(q) => Some(*q),
        Value::Line(l) => Some(l.at(l.clamp(l.param(p)))),
        Value::Plane(pl) => Some(pl.foot(p)),
        Value::Conic(c) => Some(c.at(c.nearest(p))),
        Value::Sphere { c, r } => Some(*c + (p - *c).unit().unwrap_or(Z) * *r),
        Value::Polygon(_) | Value::Curve { .. } => sides(x)
            .iter()
            .map(|l| l.at(l.clamp(l.param(p))))
            .min_by(|a, b| a.dist(p).total_cmp(&b.dist(p))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(k: ConicKind, x: f64, y: f64, a: f64, b: f64, rot: f64) -> Conic {
        Conic { kind: k, c: v3(x, y, 0.0), u: X.rotated(Z, rot), v: Y.rotated(Z, rot), a, b, arc: None, sector: false }
    }

    #[test]
    fn conics_meet_on_both_curves() {
        use ConicKind::*;
        let mut found = 0;
        for (i, k1) in [Ellipse, Parabola, Hyperbola].into_iter().enumerate() {
            for (j, k2) in [Ellipse, Parabola, Hyperbola].into_iter().enumerate() {
                for s in 0..60 {
                    let r = |m: usize| ((s * 7919 + i * 31 + j * 17 + m * 104729) % 1000) as f64 / 1000.0;
                    let a = c(k1, r(1), r(2), 0.5 + r(3) * 2.0, 0.5 + r(4), r(5) * 6.0);
                    let b = c(k2, r(6) * 2.0, r(7) * 2.0, 0.5 + r(8) * 2.0, 0.5 + r(9), r(10) * 6.0);
                    let (p, q) = (conic_conic(&a, &b), conic_conic(&b, &a));
                    assert_eq!(p.len(), q.len(), "{a:?} {b:?}");
                    assert!(p.len() <= 4 && p.len() % 2 == 0, "{} {a:?} {b:?}", p.len());
                    for x in p.iter().flatten() {
                        assert!(on_conic(&a, *x) && on_conic(&b, *x));
                        found += 1;
                    }
                }
            }
        }
        assert!(found > 500, "{found}");
    }

    #[test]
    fn five_points_give_back_the_conic() {
        use ConicKind::*;
        for k in [Ellipse, Parabola, Hyperbola] {
            for s in 0..20 {
                let a = c(k, s as f64, 3.0, 2.0, 1.0, s as f64 * 0.37);
                let f = conic5(&[0.3, 1.0, 1.9, 2.6, 3.1].map(|t| a.at(t))).unwrap();
                assert_eq!(f.kind, k);
                for t in [0.5, 1.5, 2.2, 5.0] {
                    assert!(on_conic(&f, a.at(t)), "{k:?} {s} {f:?}");
                }
            }
        }
    }

    #[test]
    fn circumcircle() {
        let k = circle3(v3(0.0, 0.0, 0.0), v3(4.0, 0.0, 0.0), v3(0.0, 3.0, 0.0)).unwrap();
        assert!(k.c.dist(v3(2.0, 1.5, 0.0)) < 1e-12 && (k.a - 2.5).abs() < 1e-12);
    }
}
