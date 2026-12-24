//! Compares the exact splitting of lines into visible and hidden parts with a second,
//! deliberately different and slow way: walking from points of the line to the viewer.

use geopen_core::doc::Doc;
use geopen_core::hidden::{Occluder, split_curve, split_line};
use geopen_core::math::*;
use geopen_core::value::*;
use geopen_core::view3::View3;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn at(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }
    fn point(&mut self, r: f64) -> V3 {
        v3(self.at(-r, r), self.at(-r, r), self.at(-r, r))
    }
}

/// At most zero inside of a round body, and convex.
fn gauge(v: &Value, q: V3) -> f64 {
    let disc = |k: &Conic, d: V3| (d.dot(k.u) / k.a).hypot(d.dot(k.v) / k.b);
    match v {
        Value::Sphere { c, r } => q.dist(*c) / r - 1.0,
        Value::Solid(Solid::Cone { base, apex, cut }) => {
            let n = base.u.cross(base.v);
            let s = (q - base.c).dot(n) / (*apex - base.c).dot(n);
            (disc(base, q - base.c - (*apex - base.c) * s) + s - 1.0).max(-s).max(s - cut)
        }
        Value::Solid(Solid::Cylinder { base, h }) => {
            let n = base.u.cross(base.v);
            let s = (q - base.c).dot(n) / h.dot(n);
            (disc(base, q - base.c - *h * s) - 1.0).max(-s).max(s - 1.0)
        }
        _ => unreachable!(),
    }
}

/// `None`: too close to call.
fn covered(v: &Value, p: V3, e: V3, far: f64) -> Option<bool> {
    let face = |f: &[V3]| -> Option<bool> {
        let mut n = ORIGIN;
        for i in 0..f.len() {
            n = n + (f[i] - f[0]).cross(f[(i + 1) % f.len()] - f[0]);
        }
        let n = n.unit()?;
        let k = e.dot(n);
        if k.abs() < 1e-3 {
            return None;
        }
        let t = (f[0] - p).dot(n) / k;
        if t.abs() < 1e-4 {
            return None; // the point lies on the face
        }
        if t < 0.0 || t > far {
            return Some(false);
        }
        // Winding number from angles
        let q = p + e * t;
        let mut w = 0.0;
        for i in 0..f.len() {
            let (a, b) = (f[i] - q, f[(i + 1) % f.len()] - q);
            let l = b - a;
            let foot = a - l * (a.dot(l) / l.dot(l)).clamp(-1.0, 0.0);
            if foot.len() < 1e-3 {
                return None;
            }
            w += a.cross(b).dot(n).atan2(a.dot(b));
        }
        Some(w.abs() > 3.0)
    };
    let faces = |fs: Vec<Vec<V3>>, p: V3| {
        let mut out = Some(false);
        for f in fs {
            // A point on the outline of a face is not behind this face.
            let on = (0..f.len()).any(|i| {
                let (a, b) = (f[i], f[(i + 1) % f.len()]);
                let k = ((p - a).dot(b - a) / (b - a).dot(b - a)).clamp(0.0, 1.0);
                p.dist(a.lerp(b, k)) < 1e-9
            });
            match if on { Some(false) } else { face(&f) } {
                Some(true) => return Some(true),
                None => out = None,
                _ => {}
            }
        }
        out
    };
    match v {
        Value::Polygon(f) => faces(vec![f.clone()], p),
        Value::Solid(s @ Solid::Poly { faces: f, .. }) => faces((0..f.len()).filter_map(|i| s.face(i)).collect(), p),
        v => {
            let (mut a, mut b) = (1e-6, far.min(60.0));
            let g = |t: f64| gauge(v, p + e * t);
            for _ in 0..90 {
                let (x, y) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
                if g(x) < g(y) { b = y } else { a = x }
            }
            let m = g(a);
            (m.abs() > 1e-4).then_some(m < 0.0)
        }
    }
}

#[test]
fn agrees_with_walking_to_the_viewer() {
    let mut r = Rng(0x1234_5678_9abc_def1);
    let mut curves = (0, 0);
    let (mut compared, mut hidden, mut skipped) = (0, 0, 0);
    for round in 0..600 {
        // One to three random bodies
        let mut d = Doc::new();
        let mut lines: Vec<Line> = vec![];
        let mut bodies: Vec<Value> = vec![];
        for _ in 0..1 + round % 3 {
            let mut p = |k: f64| {
                let q = r.point(k);
                format!("({:.3},{:.3},{:.3})", q.x, q.y, q.z)
            };
            let (a, b, c, t) = (p(3.0), p(3.0), p(3.0), p(4.0));
            let (z, h) = (p(1.0), r.at(0.5, 4.0));
            let k = r.at(0.4, 2.0);
            let cmd = match (r.next() * 15.0) as u32 {
                0 => format!("Tetrahedron({a},{b})"),
                1 => format!("Cube({a},{b})"),
                2 => format!("Pyramid(Polygon({a},{b},{c}),{t})"),
                3 => format!("Sphere({a},{k})"),
                4 => format!("Cone({a},{t},{k})"),
                5 => format!("Cylinder({a},{t},{k})"),
                6 => format!("Polygon({a},{b},{c})"),
                // An arrow head as base: not convex
                7 => format!("Prism(Polygon((0,0),(3,-2),(1,0),(3,2)),{h})"),
                8 => format!("Octahedron({z},{b})"),
                9 => format!("Dodecahedron({z},{b})"),
                10 => format!("Icosahedron({z},{b})"),
                11 => format!("Frustum(Polygon({a},{b},{c}),{t},{:.3})", 0.2 + 0.15 * k),
                12 => format!("Frustum({a},{t},{k},{:.3})", 0.3 * h),
                13 => format!("Frustum(Circle({a},{k},Plane({z},{b},{c})),{t},{:.3})", 0.2 * h),
                _ => format!("Cut(Icosahedron({z},{b}),Plane({a},{c},{t}))"),
            };
            let Ok(ids) = d.define(&cmd) else { continue };
            let v = d.value(ids[0]).clone();
            match &v {
                Value::Solid(s @ Solid::Poly { verts, .. }) => {
                    // A plane that divides a body can leave edges that are shorter than a pixel.
                    lines.extend(s.edges().iter().map(|&(a, b)| (verts[a as usize], verts[b as usize])).filter(|(a, b)| a.dist(*b) > 0.01).map(|(a, b)| {
                        Line { p: a, d: b - a, ext: Extent::Segment }
                    }));
                }
                Value::Undef => continue,
                _ => {}
            }
            bodies.push(v);
        }
        for _ in 0..6 {
            let (a, b) = (r.point(6.0), r.point(6.0));
            lines.push(Line { p: a, d: b - a, ext: Extent::Segment });
        }
        let mut view = View3::default();
        (view.w, view.h, view.perspective) = (900.0, 700.0, round % 2 == 1);
        view.set(r.at(-3.0, 3.0), r.at(-1.5, 1.5));
        view.target = r.point(1.0);
        view.scale = r.at(20.0, 90.0);

        let mut occ: Vec<Occluder> = vec![];
        for b in &bodies {
            match b {
                Value::Polygon(p) => occ.extend(Occluder::face(&view, p.clone())),
                Value::Sphere { c, r } => occ.push(Occluder::ball(&view, *c, *r)),
                Value::Solid(s @ Solid::Poly { faces, .. }) => occ.extend((0..faces.len()).filter_map(|i| Occluder::face(&view, s.face(i)?))),
                Value::Solid(s) => occ.push(Occluder::round(&view, s)),
                _ => {}
            }
        }
        // Circles, which are followed step by step
        for _ in 0..2 {
            let c = Conic::circle(r.point(3.0), r.at(0.5, 3.0), r.point(1.0));
            let at = |t: f64| c.at(t);
            let runs = split_curve(&view, &occ, &at, (0.0, TAU), 64, 1e-6);
            for i in 0..80 {
                let q = at(i as f64 / 80.0 * TAU + 0.01);
                let s = view.project(q);
                let e = view.toward(q);
                let far = view.eye().map_or(1e9, |o| o.dist(q));
                let all: Vec<_> = bodies.iter().map(|b| covered(b, q, e, far)).collect();
                let want = if all.contains(&Some(true)) { true } else if all.contains(&None) { continue } else { false };
                // The nearest drawn piece
                let d = |a: [f64; 2], b: [f64; 2]| geopen_core::view::segment_dist(s, a, b).0;
                let dist = |h: bool| {
                    runs.iter().filter(|r| r.1 == h).flat_map(|r| r.0.windows(2).map(|w| d(w[0], w[1]))).fold(f64::MAX, f64::min)
                };
                curves.0 += 1;
                if dist(want) > dist(!want) + 1.0 {
                    curves.1 += 1;
                }
            }
        }
        for l in &lines {
            let parts = split_line(&view, &occ, l, (0.0, 1.0), 1e-6);
            assert!(parts[0].0 == 0.0 && parts.last().unwrap().1 == 1.0 && parts.windows(2).all(|w| w[0].1 == w[1].0 && w[0].2 != w[1].2), "{parts:?}");
            const N: usize = 48;
            let slow = |i: usize| {
                let q = l.at((i as f64 + 0.37) / N as f64);
                let e = view.toward(q);
                let far = view.eye().map_or(1e9, |o| o.dist(q));
                let mut sure = true;
                for b in &bodies {
                    match covered(b, q, e, far) {
                        Some(true) => return Some(true),
                        None => sure = false,
                        _ => {}
                    }
                }
                sure.then_some(false)
            };
            for i in 0..N {
                let t = (i as f64 + 0.37) / N as f64;
                // Changes closer than this are a matter of rounding.
                if parts.iter().any(|p| (p.0 - t).abs() < 2e-3 && p.0 > 0.0) {
                    continue;
                }
                let fast = parts.iter().find(|p| p.0 <= t && t <= p.1).unwrap().2;
                match slow(i) {
                    Some(h) => {
                        compared += 1;
                        hidden += h as u32;
                        assert_eq!(fast, h, "scene {round}, t = {t}, {l:?}\n{:?}", d.iter().map(|(n, _)| d.show_def(n)).collect::<Vec<_>>());
                    }
                    None => skipped += 1,
                }
            }
        }
    }
    assert!(curves.0 > 50_000 && curves.1 * 10_000 < curves.0, "{} of {} points on circles are wrong", curves.1, curves.0);
    println!("{compared} points compared, {hidden} hidden, {skipped} skipped");
    assert!(compared > 100_000 && hidden > 20_000 && skipped < compared / 20, "{compared} {hidden} {skipped}");
}
