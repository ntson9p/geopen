//! Opaque bodies that go through each other: the colour of a place must be that of the nearest body.

use geopen_core::doc::*;
use geopen_core::draw::*;
use geopen_core::geo::*;
use geopen_core::math::*;
use geopen_core::value::*;
use geopen_core::view::*;
use geopen_core::view3::View3;

type P2 = [f64; 2];

struct Rng(u64);
impl Rng {
    fn at(&mut self, a: f64, b: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        a + (b - a) * (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn point(&mut self, r: f64) -> String {
        format!("({:.3},{:.3},{:.3})", self.at(-r, r), self.at(-r, r), self.at(-r, r))
    }
}

/// Where a sight line meets a body first
fn first(v: &Value, l: &Line) -> Option<f64> {
    let flat = |pl: &Plane, inside: &dyn Fn(V3) -> bool| line_plane(l, pl).filter(|&t| inside(l.at(t)));
    match v {
        Value::Solid(s) => line_solid(l, s).first().copied(),
        Value::Sphere { c, r } => line_sphere(l, *c, *r).map(|t| t.0),
        Value::Polygon(p) => {
            let pl = polygon_plane(p)?;
            flat(&pl, &|q| in_polygon(p, pl.n, q))
        }
        Value::Conic(c) => flat(&c.plane(), &|q| c.inside(q)),
        _ => None,
    }
}

/// Areas of a list in the order in which they are painted
fn areas(l: &DrawList) -> Vec<(u32, f32, Vec<P2>)> {
    let (o, mut i, mut path, mut out) = (&l.ops, 0, vec![], vec![]);
    while i < o.len() {
        i += match o[i] {
            code::BEGIN => {
                path = vec![];
                1
            }
            code::MOVE | code::LINE => {
                path.push([o[i + 1] as f64, o[i + 2] as f64]);
                3
            }
            code::CLOSE => 1,
            code::ARC => 8,
            code::STROKE => 5,
            code::TEXT => 9,
            c => {
                out.push((o[i + 1] as u32, o[i + 2], path.clone()));
                if c == code::FILL { 3 } else { 6 }
            }
        };
    }
    out
}

#[test]
fn the_nearest_opaque_body_is_seen() {
    let rounds = std::env::var("ROUNDS").ok().and_then(|s| s.parse().ok()).unwrap_or(1200);
    let mut r = Rng(0x9e37_79b9_1234_5679);
    let (mut seen, mut wrong) = (0, vec![]);
    for round in 0..rounds {
        let (mut d, mut defs) = (Doc::new(), vec![]);
        for color in &[0xd02020, 0x20d020, 0x2020d0][..2 + round % 2] {
            let (a, b, c, t, k, h) = (r.point(3.0), r.point(3.0), r.point(2.0), r.point(4.0), r.at(0.4, 2.0), r.at(0.5, 4.0));
            let cmd = match r.at(0.0, 11.0) as u32 {
                0 => format!("Tetrahedron({a},{b})"),
                1 => format!("Cube({a},{b})"),
                2 => format!("Pyramid(Polygon({a},{b},{c}),{t})"),
                3 => format!("Sphere({a},{k})"),
                4 => format!("Cone({a},{t},{k})"),
                5 => format!("Cylinder({a},{t},{k})"),
                6 => format!("Polygon({a},{b},{c})"),
                7 => format!("Prism(Polygon({a},{b},{c}),{h})"),
                8 => format!("Circle({a},{k},Plane({t},{b},{c}))"),
                9 => format!("Frustum({a},{t},{k},{:.3})", 0.4 * h),
                _ => format!("Octahedron({a},{b})"),
            };
            let ids = d.define(&cmd).unwrap();
            for &i in &ids {
                d.set_style(i, |s| {
                    s.color = *color;
                    s.fill = 1.0;
                });
            }
            defs.push((ids[0], cmd));
        }
        let bodies: Vec<&Value> = defs.iter().map(|x| d.value(x.0)).collect();
        if bodies.iter().any(|b| !b.is_defined()) {
            continue;
        }
        let mut view = View3::default();
        (view.w, view.h, view.perspective) = (900.0, 700.0, round % 4 > 1);
        view.set(r.at(-3.0, 3.0), r.at(-1.5, 1.5));
        view.scale = r.at(30.0, 90.0);
        let set = Settings { axes: [false; 2], grid: [false; 2], ..Settings::default() };
        let mut out = DrawList::default();
        view.render(&Scene { doc: &d, set: &set, theme: LIGHT, selected: &[], hover: None, traces: &[] }, &mut out);
        let fills = areas(&out);
        // The nearest body; nothing is said where two are about as near.
        let near = |s: P2| -> Option<usize> {
            let l = view.ray(s);
            let mut t: Vec<(f64, usize)> = bodies.iter().enumerate().filter_map(|(i, b)| Some((first(b, &l)?, i))).collect();
            t.sort_by(|a, b| a.0.total_cmp(&b.0));
            (t.len() == 1 || t.len() > 1 && t[1].0 - t[0].0 > 0.06).then(|| t[0].1)
        };
        for _ in 0..200 {
            let s = [r.at(0.0, 900.0), r.at(0.0, 700.0)];
            let Some(want) = near(s) else { continue };
            // Round bodies are painted with corners: keep away from every rim.
            let mut around = (0..12).map(|i| (i as f64 * PI / 6.0).sin_cos());
            if around.any(|(a, b)| near([s[0] + 7.0 * b, s[1] + 7.0 * a]) != Some(want)) {
                continue;
            }
            seen += 1;
            let got = fills.iter().rfind(|f| f.1 > 0.5 && inside(&f.2, s)).and_then(|f| (0..3).max_by_key(|i| (f.0 >> (16 - 8 * i)) & 255));
            if got != Some(want) {
                wrong.push(format!("round {round}, {s:?}: {got:?} instead of {want} in {defs:?}"));
            }
        }
    }
    assert!(seen > 10 * rounds, "only {seen} places in {rounds} rounds");
    assert!(wrong.len() * 100_000 <= seen, "{} of {seen} places are wrong, first {}", wrong.len(), wrong[0]);
}
