//! Which parts of a line are behind something? Solved exactly in the construction, not on
//! pixels, so the dashes are the same at every size and also in exported files.

use crate::geo::*;
use crate::math::*;
use crate::value::*;
use crate::view3::View3;

pub type P2 = [f64; 2];
pub type Box2 = [f64; 4];

/// Something that covers what is behind it.
pub struct Occluder {
    pub shape: Shape,
    pub bb: Box2,
    /// Nothing behind it can be seen, not even dimly
    pub opaque: bool,
}

pub enum Shape {
    /// Flat face with its outline in space and on the screen
    Face { plane: Plane, pts: Vec<V3>, scr: Vec<P2> },
    Ball { c: V3, r: f64 },
    /// Cone or cylinder with its base circles and the outline rulings
    Round { solid: Solid, rims: Vec<Conic>, rulings: Vec<(V3, V3)> },
}

/// Box of a body that reaches behind the viewer
const EVERYWHERE: Box2 = [-1e300, -1e300, 1e300, 1e300];

pub fn box_of(p: &[P2]) -> Box2 {
    p.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| {
        [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]
    })
}

pub fn overlap(a: &Box2, b: &Box2) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

fn cross2(a: P2, b: P2, c: P2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

impl Occluder {
    pub fn face(v: &View3, pts: Vec<V3>) -> Option<Occluder> {
        let plane = polygon_plane(&pts)?;
        let pts = v.front_part(pts);
        if pts.len() < 3 {
            return None;
        }
        let scr: Vec<P2> = pts.iter().map(|&p| v.project(p)).collect();
        // A face seen exactly from the side covers nothing.
        let e = v.toward(pts[0]);
        if plane.n.dot(e).abs() < 1e-9 {
            return None;
        }
        Some(Occluder { bb: box_of(&scr), shape: Shape::Face { plane, pts, scr }, opaque: false })
    }
    pub fn ball(v: &View3, c: V3, r: f64) -> Occluder {
        let ring: Vec<P2> = v.ball_outline(c, r).map_or(vec![], |k| (0..32).map(|i| v.project(k.at(TAU * i as f64 / 32.0))).collect());
        let b = if v.depth(c) + r > v.depth_limit() { EVERYWHERE } else { box_of(&ring) };
        Occluder { shape: Shape::Ball { c, r }, opaque: false, bb: [b[0] - 2.0, b[1] - 2.0, b[2] + 2.0, b[3] + 2.0] }
    }
    pub fn round(v: &View3, s: &Solid) -> Occluder {
        let (rims, rulings) = (rims(s), rulings(v, s));
        let mut pts: Vec<V3> = rims.iter().flat_map(|k| (0..48).map(|i| k.at(TAU * i as f64 / 48.0))).collect();
        if let Solid::Cone { apex, .. } = s {
            pts.push(*apex);
        }
        let front = pts.iter().all(|&p| v.in_front(p));
        let b = if front { box_of(&pts.iter().map(|&p| v.project(p)).collect::<Vec<_>>()) } else { EVERYWHERE };
        Occluder {
            shape: Shape::Round { solid: s.clone(), rims, rulings },
            opaque: false,
            bb: [b[0] - 2.0, b[1] - 2.0, b[2] + 2.0, b[3] + 2.0],
        }
    }

    /// Is `p` behind this object? `eps` is the distance that counts as "on it".
    pub fn hides(&self, v: &View3, p: V3, s: P2, eps: f64) -> bool {
        if s[0] < self.bb[0] || s[0] > self.bb[2] || s[1] < self.bb[1] || s[1] > self.bb[3] {
            return false;
        }
        let e = v.toward(p);
        let max = v.distance_to_eye(p);
        let ok = |t: f64| t > eps && t < max;
        match &self.shape {
            Shape::Face { plane, scr, .. } => {
                let k = plane.n.dot(e);
                k.abs() > 1e-12 && ok(-plane.dist(p) / k) && crate::view::inside(scr, s)
            }
            Shape::Ball { c, r } => {
                line_sphere(&Line { p, d: e, ext: Extent::Line }, *c, *r).is_some_and(|(_, t)| ok(t))
            }
            Shape::Round { solid, .. } => {
                line_solid(&Line { p, d: e, ext: Extent::Line }, solid).into_iter().any(ok)
            }
        }
    }

    /// Parameters where the segment `a + t·d` may change between hidden and visible.
    fn breaks(&self, v: &View3, l: &Line, sa: P2, sb: P2, out: &mut Vec<f64>) {
        let mut edge = |p: V3, q: V3, sp: P2, sq: P2| {
            // Only edges that really cross the segment on the screen.
            if cross2(sa, sb, sp) * cross2(sa, sb, sq) <= 0.0 && cross2(sp, sq, sa) * cross2(sp, sq, sb) <= 0.0 {
                let m = (q - p).cross(v.toward(p));
                let k = l.d.dot(m);
                if k != 0.0 {
                    out.push((p - l.p).dot(m) / k);
                }
            }
        };
        match &self.shape {
            Shape::Face { plane, pts, scr } => {
                for i in 0..pts.len() {
                    let j = (i + 1) % pts.len();
                    edge(pts[i], pts[j], scr[i], scr[j]);
                }
                out.extend(line_plane(l, plane));
            }
            Shape::Ball { c, r } => {
                if let Some((s, t)) = line_sphere(l, *c, *r) {
                    out.extend([s, t]);
                }
                let (s, t) = v.ball_silhouette(l, *c, *r).unwrap_or((-1.0, -1.0));
                out.extend([s, t]);
            }
            Shape::Round { solid, rims, rulings } => {
                for &(p, q) in rulings {
                    if let [p, q, ..] = v.front_part(vec![p, q])[..] {
                        edge(p, q, v.project(p), v.project(q));
                    }
                }
                for k in rims {
                    if let Some((s, t)) = v.rim_silhouette(l, k) {
                        out.extend([s, t]);
                    }
                }
                out.extend(line_solid(l, solid));
            }
        }
    }
}

/// Base circles of a cone or cylinder.
pub fn rims(s: &Solid) -> Vec<Conic> {
    match s {
        Solid::Cone { base, .. } => vec![*base],
        Solid::Cylinder { base, h } => vec![*base, Conic { c: base.c + *h, ..*base }],
        Solid::Poly { .. } => vec![],
    }
}

/// Base parameters of the two rulings that form the outline of a cone or cylinder.
pub fn ruling_params(v: &View3, s: &Solid) -> Option<(f64, f64)> {
    // The surface normal along a ruling is perpendicular to the view direction:
    // A cos t + B sin t = C.
    let (base, a, b, c) = match s {
        Solid::Cone { base, apex } => {
            let e = v.toward(*apex) * v.distance_or_one(*apex);
            let m = (*apex - base.c).cross(e);
            (base, base.b * base.v.dot(m), -base.a * base.u.dot(m), -base.a * base.b * e.dot(base.n()))
        }
        Solid::Cylinder { base, h } => {
            let (e, k) = match v.eye() {
                Some(eye) => (eye - base.c, base.a * base.b * h.dot(base.n())),
                None => (v.e(), 0.0),
            };
            let m = h.cross(e);
            (base, base.b * base.v.dot(m), -base.a * base.u.dot(m), k)
        }
        Solid::Poly { .. } => return None,
    };
    let r = hypot(a, b);
    let k = c / r;
    if r < 1e-12 * base.a * base.b || k.abs() >= 1.0 {
        return None;
    }
    let (m, w) = (b.atan2(a), k.acos());
    Some((m - w, m + w))
}

pub fn rulings(v: &View3, s: &Solid) -> Vec<(V3, V3)> {
    let Some((t0, t1)) = ruling_params(v, s) else { return vec![] };
    match s {
        Solid::Cone { base, apex } => vec![(base.at(t0), *apex), (base.at(t1), *apex)],
        Solid::Cylinder { base, h } => vec![(base.at(t0), base.at(t0) + *h), (base.at(t1), base.at(t1) + *h)],
        Solid::Poly { .. } => vec![],
    }
}

/// Splits `[t0, t1]` of a straight line into visible and hidden pieces `(from, to, hidden)`.
pub fn split_line(v: &View3, occ: &[Occluder], l: &Line, range: (f64, f64), eps: f64) -> Vec<(f64, f64, bool)> {
    let (a, b) = (l.at(range.0), l.at(range.1));
    let (sa, sb) = (v.project(a), v.project(b));
    let bb = box_of(&[sa, sb]);
    let near: Vec<&Occluder> = occ.iter().filter(|o| overlap(&o.bb, &bb)).collect();
    if near.is_empty() {
        return vec![(range.0, range.1, false)];
    }
    let mut ts = vec![];
    for o in &near {
        o.breaks(v, l, sa, sb, &mut ts);
    }
    ts.retain(|t| *t > range.0 && *t < range.1);
    ts.extend([range.0, range.1]);
    ts.sort_by(f64::total_cmp);
    let mut out: Vec<(f64, f64, bool)> = vec![];
    // Pieces shorter than a hundredth of a pixel do not matter.
    let px = hypot(sa[0] - sb[0], sa[1] - sb[1]).max(1e-9);
    let tiny = 0.01 / px * (range.1 - range.0);
    for w in ts.windows(2) {
        if w[1] - w[0] <= tiny {
            continue;
        }
        let p = l.at(0.5 * (w[0] + w[1]));
        let s = v.project(p);
        let h = near.iter().any(|o| o.hides(v, p, s, eps));
        match out.last_mut() {
            Some(last) if last.2 == h => last.1 = w[1],
            Some(last) => {
                let from = last.1;
                out.push((from, w[1], h));
            }
            None => out.push((range.0, w[1], h)),
        }
    }
    match out.last_mut() {
        Some(last) => last.1 = range.1,
        None => out.push((range.0, range.1, false)),
    }
    out
}

/// Splits a smooth curve into visible and hidden runs of screen points.
pub fn split_curve(
    v: &View3,
    occ: &[Occluder],
    f: &dyn Fn(f64) -> V3,
    (a, b): (f64, f64),
    n: usize,
    eps: f64,
) -> Vec<(Vec<P2>, bool)> {
    let mut ts: Vec<f64> = (0..=n).map(|i| a + (b - a) * i as f64 / n as f64).collect();
    let mut pts: Vec<V3> = ts.iter().map(|&t| f(t)).collect();
    let mut scr: Vec<P2> = pts.iter().map(|&p| v.project(p)).collect();
    let bb = box_of(&scr);
    let near: Vec<&Occluder> = occ.iter().filter(|o| overlap(&o.bb, &bb)).collect();
    // Something narrow may cover only a part between two steps: look there, too.
    let mut sides: Vec<(P2, P2)> = vec![];
    for o in &near {
        match &o.shape {
            Shape::Face { scr, .. } => sides.extend((0..scr.len()).map(|i| (scr[i], scr[(i + 1) % scr.len()]))),
            Shape::Round { rulings, .. } => sides.extend(rulings.iter().map(|r| (v.project(r.0), v.project(r.1)))),
            Shape::Ball { .. } => {}
        }
    }
    let mut more: Vec<f64> = vec![];
    for i in 0..if sides.len() < 2 { 0 } else { n } {
        let (p, q) = (scr[i], scr[i + 1]);
        let step = box_of(&[p, q]);
        let mut cut: Vec<f64> = sides
            .iter()
            .filter(|s| overlap(&box_of(&[s.0, s.1]), &step))
            .filter_map(|s| {
                let (x, y) = (cross2(s.0, s.1, p), cross2(s.0, s.1, q));
                (x * y < 0.0 && cross2(p, q, s.0) * cross2(p, q, s.1) <= 0.0).then_some(x / (x - y))
            })
            .collect();
        cut.sort_by(f64::total_cmp);
        more.extend(cut.windows(2).filter(|w| w[1] - w[0] > 1e-3).map(|w| ts[i] + (ts[i + 1] - ts[i]) * 0.5 * (w[0] + w[1])));
    }
    if !more.is_empty() {
        ts.extend(more);
        ts.sort_by(f64::total_cmp);
        if b < a {
            ts.reverse();
        }
        pts = ts.iter().map(|&t| f(t)).collect();
        scr = pts.iter().map(|&p| v.project(p)).collect();
    }
    let hidden = |p: V3, s: P2| near.iter().any(|o| o.hides(v, p, s, eps));
    let mut out: Vec<(Vec<P2>, bool)> = vec![];
    let mut state = None;
    for i in 0..ts.len() {
        if !v.in_front(pts[i]) {
            state = None;
            continue;
        }
        let h = hidden(pts[i], scr[i]);
        match state {
            None => out.push((vec![scr[i]], h)),
            Some(old) => {
                if old != h {
                    // Find the place where it changes.
                    let (mut lo, mut hi) = (ts[i - 1], ts[i]);
                    for _ in 0..24 {
                        let m = 0.5 * (lo + hi);
                        let p = f(m);
                        if hidden(p, v.project(p)) == old { lo = m } else { hi = m }
                    }
                    let s = v.project(f(0.5 * (lo + hi)));
                    if let Some(r) = out.last_mut() {
                        r.0.push(s);
                    }
                    out.push((vec![s], h));
                }
                if let Some(r) = out.last_mut() {
                    r.0.push(scr[i]);
                }
            }
        }
        state = Some(h);
    }
    out.retain(|r| r.0.len() > 1);
    out
}
