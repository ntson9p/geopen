//! Regular solids, frustums, bodies that a plane divides, and the parts of a conic.

use geopen_core::doc::Doc;
use geopen_core::engine::Engine;
use geopen_core::json::Json;
use geopen_core::math::*;
use geopen_core::value::*;

fn doc(lines: &str) -> Doc {
    let mut d = Doc::new();
    for l in lines.split(';').map(str::trim) {
        d.define(l).unwrap_or_else(|e| panic!("{l}: {e:?}"));
    }
    d
}
fn val<'a>(d: &'a Doc, name: &str) -> &'a Value {
    d.value(d.find(name).unwrap_or_else(|| panic!("{name} is missing")))
}
fn num(d: &Doc, expr: &str) -> f64 {
    let mut d = d.clone();
    let id = d.define(&format!("test_q = {expr}")).unwrap_or_else(|e| panic!("{expr}: {e:?}"))[0];
    match d.value(id) {
        Value::Num(n) => n.v,
        Value::Angle(a) => a.v,
        _ => f64::NAN,
    }
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{a} is not {b}");
}

/// Closed, every edge between two faces that run along it in opposite directions, flat faces, seen from outside.
fn sound(v: &Value) -> (usize, usize, usize) {
    let Value::Solid(s @ Solid::Poly { verts, faces }) = v else { panic!("no body: {v:?}") };
    let edges = s.edges();
    assert_eq!(verts.len() + faces.len(), edges.len() + 2, "Euler");
    for &(a, b) in &edges {
        let runs = |a: u32, b: u32| faces.iter().flat_map(|f| (0..f.len()).map(move |i| (f[i], f[(i + 1) % f.len()]))).filter(|&e| e == (a, b)).count();
        assert_eq!((runs(a, b), runs(b, a)), (1, 1));
        assert!(verts[a as usize].dist(verts[b as usize]) > 1e-9);
    }
    let c = s.center();
    for i in 0..faces.len() {
        let f = s.face(i).unwrap();
        assert!(polygon_plane(&f).is_some());
        assert!(newell(&f).dot(f[0] - c) > 0.0, "face {i} looks inwards");
    }
    (verts.len(), edges.len(), faces.len())
}

#[test]
fn regular_solids() {
    let s5 = 5f64.sqrt();
    for (cmd, size, volume, area) in [
        ("Tetrahedron", (4, 6, 4), 1.0 / (6.0 * 2f64.sqrt()), 3f64.sqrt()),
        ("Cube", (8, 12, 6), 1.0, 6.0),
        ("Octahedron", (6, 12, 8), 2f64.sqrt() / 3.0, 2.0 * 3f64.sqrt()),
        ("Dodecahedron", (20, 30, 12), (15.0 + 7.0 * s5) / 4.0, 3.0 * (25.0 + 10.0 * s5).sqrt()),
        ("Icosahedron", (12, 30, 20), 5.0 * (3.0 + s5) / 12.0, 5.0 * 3f64.sqrt()),
    ] {
        for (b, a) in [("(1,0,0)", 1.0), ("(-2,1,2)", 3.0), ("(0,0,5)", 5.0)] {
            let d = doc(&format!("A = (0.3,-2,1); B = A + {b}; k = {cmd}(A, B)"));
            assert_eq!(sound(val(&d, "k")), size, "{cmd}");
            near(num(&d, "Volume(k)"), volume * f64::powi(a, 3));
            near(num(&d, "Area(k)"), area * a * a);
            let Value::Solid(s @ Solid::Poly { verts, .. }) = val(&d, "k") else { unreachable!() };
            assert_eq!((Value::Point(verts[0]), Value::Point(verts[1])), (val(&d, "A").clone(), val(&d, "B").clone()));
            s.edges().iter().for_each(|&(p, q)| near(verts[p as usize].dist(verts[q as usize]), a));
            // All corners lie on one sphere and all faces touch another one.
            assert!(val(&doc(&format!("A = (0,0,0); B = {b}; k = Circumsphere({cmd}(A, B)); i = Insphere({cmd}(A, B))")), "i").is_defined());
        }
    }
}

#[test]
fn frustums() {
    let d = doc("A = (0,0,0); B = (4,0,0); C = (4,3,0); D = (0,3,0); S = (1,1,6); t = Polygon(A,B,C,D); k = Frustum(t, S, 0.5); p = Pyramid(t, S); q = Plane((0,0,3), xOyPlane); c = Cut(p, q)");
    assert_eq!(sound(val(&d, "k")), (8, 12, 6));
    // V = h/3 (B + B' + √(B B'))
    near(num(&d, "Volume(k)"), 3.0 / 3.0 * (12.0 + 3.0 + 6.0));
    near(num(&d, "Volume(c_1)") + num(&d, "Volume(c_2)"), 24.0);
    near(num(&d, "Volume(c_1)"), 3.0);
    near(num(&d, "Volume(c_2)"), 21.0);
    for t in ["0", "1", "-0.2", "1.5"] {
        let mut d = d.clone();
        d.define(&format!("m = Frustum(t, S, {t})")).unwrap();
        assert!(!val(&d, "m").is_defined(), "{t}");
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[test]
fn planes_divide_bodies() {
    let mut r = Rng(0x2545_f491_4f6c_dd1d);
    let mut cuts = 0;
    for body in ["Cube(A,B)", "Tetrahedron(A,B)", "Octahedron(A,B)", "Dodecahedron(A,B)", "Icosahedron(A,B)", "Pyramid(Polygon(A,B,5),(1,1,4))", "Prism(Polygon(A,B,7),(1,1,3))"] {
        for _ in 0..200 {
            let mut p = || (0..3).map(|_| format!("{:.3}", r.next() * 6.0 - 2.0)).collect::<Vec<_>>().join(",");
            let mut d = doc(&format!("A = (0,0,0); B = (2,0,0); k = {body}; p = Plane(({}),({}),({}))", p(), p(), p()));
            let ids = d.define("c = Cut(k, p)").unwrap();
            assert_eq!(ids.len(), 2);
            let parts: Vec<&Value> = ids.iter().map(|&i| d.value(i)).filter(|v| v.is_defined()).collect();
            let whole = num(&d, "Volume(k)");
            let sum: f64 = parts.iter().map(|v| if let Value::Solid(s) = v { s.volume() } else { 0.0 }).sum();
            near(sum, whole);
            if parts.len() == 2 {
                cuts += 1;
                let sizes: Vec<_> = parts.iter().map(|v| sound(v)).collect();
                // Both have the cross-section as a face.
                let area = num(&d, "Area(Section(p, k))");
                let (a, b, w) = (num(&d, "Area(c_1)"), num(&d, "Area(c_2)"), num(&d, "Area(k)"));
                near(a + b, w + 2.0 * area);
                assert!(sizes.iter().all(|s| s.2 >= 4));
                let Value::Plane(p) = val(&d, "p") else { unreachable!() };
                for (v, side) in parts.iter().zip([1.0, -1.0]) {
                    let Value::Solid(Solid::Poly { verts, .. }) = v else { unreachable!() };
                    assert!(verts.iter().all(|&q| p.dist(q) * side > -1e-7));
                }
            }
        }
    }
    assert!(cuts > 600, "{cuts}");
}

#[test]
fn planes_divide_bodies_with_notches() {
    let mut r = Rng(0x1234_5678_9abc_def1);
    let mut cuts = 0;
    for round in 0..3000 {
        // A star with corners at whole numbers, so that the plane often passes corners and sides
        let n = 4 + round % 6;
        let base: Vec<String> = (0..n)
            .map(|i| {
                let (w, l) = (std::f64::consts::TAU * i as f64 / n as f64, if i % 2 == 0 { 6.0 } else { 1.0 + 3.0 * r.next() });
                format!("({},{})", (l * w.cos()).round(), (l * w.sin()).round())
            })
            .collect();
        let mut p = || (0..3).map(|_| (r.next() * 9.0 - 4.0).round().to_string()).collect::<Vec<_>>().join(",");
        let body = ["Prism(t, (1,1,4))", "Pyramid(t, (1,0,4))"][round % 2];
        let d = doc(&format!("t = Polygon({}); k = {body}; p = Plane(({}),({}),({})); c = Cut(k, p)", base.join(","), p(), p(), p()));
        if !val(&d, "p").is_defined() || num(&d, "Volume(k)").is_nan() {
            continue;
        }
        let parts: Vec<&Value> = ["c_1", "c_2"].into_iter().map(|n| val(&d, n)).filter(|v| v.is_defined()).collect();
        let volume = |v: &Value| if let Value::Solid(s) = v { s.volume() } else { 0.0 };
        near(parts.iter().map(|v| volume(v)).sum(), num(&d, "Volume(k)"));
        if parts.len() < 2 {
            continue;
        }
        cuts += 1;
        let (Value::Plane(p), Value::Solid(k)) = (val(&d, "p"), val(&d, "k")) else { unreachable!() };
        // A face in the plane belongs to the cross-section, but is new on one side only.
        let Solid::Poly { faces, .. } = k else { unreachable!() };
        let flat: f64 = (0..faces.len()).filter_map(|i| k.face(i)).filter(|f| f.iter().all(|&q| p.contains(q))).map(|f| polygon_area(&f)).sum();
        near(num(&d, "Area(c_1)") + num(&d, "Area(c_2)") + 2.0 * flat, num(&d, "Area(k)") + 2.0 * num(&d, "Area(Section(p, k))"));
        for (v, side) in parts.iter().zip([1.0, -1.0]) {
            let Value::Solid(Solid::Poly { verts, faces }) = v else { unreachable!() };
            assert!(verts.iter().all(|&q| p.dist(q) * side > -1e-7));
            // The surface is closed: it goes along every edge as often in one direction as in the other.
            let edges: Vec<(u32, u32)> = faces.iter().flat_map(|f| (0..f.len()).map(move |i| (f[i], f[(i + 1) % f.len()]))).collect();
            assert!(edges.iter().all(|&(a, b)| a != b && edges.iter().filter(|&&e| e == (a, b)).count() == edges.iter().filter(|&&e| e == (b, a)).count()));
        }
    }
    assert!(cuts > 1500, "{cuts}");
}

#[test]
fn cross_sections_with_faces_in_the_plane() {
    // Steps up and down, two feet, and a notch whose corner the plane passes
    let step = "Polygon((0,0),(2,0),(2,1),(3,1),(3,2),(1,2),(1,1),(0,1))";
    let gate = "Polygon((0,0),(1,0),(1,2),(3,2),(3,0),(4,0),(4,3),(0,3))";
    let notch = "Polygon((0,0),(4,0),(4,3),(2,1),(0,3))";
    for (base, y, area, corners) in [(step, "1", 6.0, 4), (step, "0", 4.0, 4), (step, "2", 4.0, 4), (gate, "0", 4.0, 8), (gate, "2", 8.0, 4), (gate, "3", 8.0, 4), (gate, "1", 4.0, 8), (notch, "1", 8.0, 4), (notch, "2", 4.0, 8)] {
        for (a, b) in [("(1,Y,0)", "(0,Y,1)"), ("(0,Y,1)", "(1,Y,0)")] {
            let d = doc(&format!("k = Prism({base}, 2); s = Section(Plane((0,Y,0),{a},{b}), k)").replace('Y', y));
            let n: usize = match val(&d, "s") {
                Value::Polygon(p) => p.len(),
                Value::Curve { runs, .. } => runs.iter().map(Vec::len).sum(),
                v => panic!("{v:?}"),
            };
            near(num(&d, "Area(s)"), area);
            assert_eq!(n, corners, "{base} at {y}");
        }
    }
    // Only an edge or a corner in the plane
    for plane in ["Plane((0,3,0),(0,3,1),(1,3,0))", "Plane((0,3,0),(1,3,0),(0,4,1))"] {
        assert!(!val(&doc(&format!("k = Prism({notch}, 2); s = Section({plane}, k)")), "s").is_defined(), "{plane}");
    }
}

#[test]
fn special_positions_of_the_plane() {
    let base = "A = (0,0,0); B = (2,0,0); k = Cube(A,B)";
    for (plane, volumes) in [
        // Through four corners, through three, through two and the middle of edges
        ("Plane((0,0,0),(2,0,0),(2,2,2))", [Some(4.0), Some(4.0)]),
        ("Plane((2,0,0),(0,2,0),(0,0,2))", [Some(8.0 - 8.0 / 6.0), Some(8.0 / 6.0)]),
        ("Plane((0,0,0),(2,2,0),(1,1,2))", [Some(4.0), Some(4.0)]),
        // Along a face, through an edge or a corner only, and beside it
        ("Plane((0,0,0),(2,0,0),(0,2,0))", [Some(8.0), None]),
        ("Plane((0,0,2),(2,0,2),(0,2,2))", [None, Some(8.0)]),
        ("Plane((0,0,0),(2,0,0),(0,-1,1))", [Some(8.0), None]),
        ("Plane((0,0,0),(1,-1,0),(0,1,-1))", [Some(8.0), None]),
        ("Plane((0,0,9),(2,0,9),(0,2,9))", [None, Some(8.0)]),
    ] {
        let d = doc(&format!("{base}; p = {plane}; c = Cut(k, p)"));
        let got = ["c_1", "c_2"].map(|n| if let Value::Solid(s) = val(&d, n) { Some(s.volume()) } else { None });
        let mut want = volumes;
        if got[0].is_some() != want[0].is_some() || got[0].zip(want[0]).is_some_and(|(a, b)| (a - b).abs() > 1e-9) {
            want.reverse(); // which side is first depends on the plane
        }
        for (a, b) in got.iter().zip(want) {
            assert_eq!(a.is_some(), b.is_some(), "{plane}: {got:?}");
            a.zip(b).into_iter().for_each(|(a, b)| near(a, b));
        }
    }
    // An arrow head falls into three pieces, two of them on the same side, or into two.
    let arrow = "k = Prism(Polygon((0,0),(3,-2),(1,0),(3,2)), 1)";
    let d = doc(&format!("{arrow}; p = Plane((2,0,0),(2,1,0),(2,0,1)); c = Cut(k, p)"));
    let mut got = [num(&d, "Volume(c_1)"), num(&d, "Volume(c_2)")];
    got.sort_by(f64::total_cmp);
    near(got[0], 1.0 / 3.0);
    near(got[1], 5.0 / 3.0);
    let d = doc(&format!("{arrow}; p = Plane((0,0,0),(1,0,0),(0,0,1)); c = Cut(k, p)"));
    near(num(&d, "Volume(c_1)"), num(&d, "Volume(k)") / 2.0);
}

#[test]
fn a_divided_body_is_replaced_by_its_parts() {
    let mut e = Engine::new();
    for c in ["A = (0,0,0)", "B = (2,0,0)", "k = Cube(A,B)", "p = Plane((0,0,1), xOyPlane)", "c = Cut(k, p)"] {
        e.command(c).unwrap();
    }
    let look = |e: &Engine| {
        let j = Json::parse(&format!("{{\"o\":{}}}", e.objects())).unwrap();
        let o = j.arr("o").unwrap().iter().map(|o| (o.str("name").unwrap().to_string(), (o.bool("visible").unwrap(), o.str("color").unwrap().to_string()))).collect::<std::collections::HashMap<_, _>>();
        (o["k"].0, o["c_1"].clone(), o["c_2"].clone())
    };
    let (k, a, b) = look(&e);
    assert!(!k && a.0 && b.0 && a.1 != b.1);
    e.undo();
    let j = Json::parse(&format!("{{\"o\":{}}}", e.objects())).unwrap();
    assert!(j.arr("o").unwrap().iter().all(|o| o.str("name") != Some("k") || o.bool("visible") == Some(true)));
    e.redo();
    assert_eq!(look(&e), (k, a, b));
}

#[test]
fn excircles() {
    let d = doc("A = (-2.1,-1.3); B = (4.2,-0.7); C = (0.6,3.4); k = Excircle(A,B,C); i = Incircle(A,B,C); a = Distance(B,C); b = Distance(C,A); c = Distance(A,B); s = (a+b+c)/2");
    near(num(&d, "Radius(k)") * num(&d, "s - a"), num(&d, "Area(Polygon(A,B,C))"));
    for l in ["Line(A,B)", "Line(B,C)", "Line(C,A)"] {
        near(num(&d, &format!("Distance(Center(k), {l})")), num(&d, "Radius(k)"));
    }
    // It lies on the other side of BC than A.
    assert!(num(&d, "Distance(Center(k), A)") > num(&d, "Distance(Center(i), A)"));
    let Value::Conic(k) = val(&d, "k") else { panic!() };
    let (Value::Point(a), Value::Point(b), Value::Point(c)) = (val(&d, "A"), val(&d, "B"), val(&d, "C")) else { panic!() };
    assert!((*c - *b).cross(*a - *b).dot((*c - *b).cross(k.c - *b)) < 0.0);
    assert!(!val(&doc("k = Excircle((0,0),(1,1),(2,2))"), "k").is_defined());
}

#[test]
fn parts_of_conics() {
    // Focus and directrix define a conic: the ratio of the distances is the same for all points.
    for (cmd, e, n) in [
        ("Ellipse((1,1),(5,3),(2,4))", None, 2),
        ("Hyperbola((1,1),(5,3),(1,4))", None, 2),
        ("Parabola((1,1),Line((0,4),(5,3)))", Some(1.0), 1),
        // Turned out of the ground
        ("Ellipse((1,1,0),(5,3,1),(2,4,2))", None, 2),
    ] {
        for i in 1..=n {
            let d = doc(&format!("c = {cmd}; P = Point(c); F = Focus(c,{i}); l = Directrix(c,{i}); a = Axis(c,1); V = Vertex(c,{i})"));
            let id = d.find("P").unwrap();
            let mut ratios = vec![];
            for k in 0..12 {
                let mut d = d.clone();
                d.move_point(id, V3 { x: 9.0 * (k as f64).cos(), y: 9.0 * (k as f64).sin(), z: 0.3 });
                ratios.push(num(&d, "Distance(P,F)/Distance(P,l)"));
            }
            ratios.iter().for_each(|&r| near(r, e.unwrap_or(ratios[0])));
            assert!(if cmd.starts_with('E') { ratios[0] < 1.0 } else { ratios[0] >= 1.0 - 1e-9 });
            near(num(&d, "Distance(F,a)"), 0.0);
            near(num(&d, "Distance(V,a)"), 0.0);
            near(num(&d, "Distance(V,c)"), 0.0);
            near(num(&d, "Angle(a,l)"), std::f64::consts::FRAC_PI_2);
        }
    }
    // The second axis belongs to the shorter half, also when the conic comes from an equation.
    let d = doc("c: x^2/4 + y^2/9 = 1; a = Axis(c,1); b = Axis(c,2); V = Vertex(c)");
    near(num(&d, "Angle(a, yAxis)"), 0.0);
    near(num(&d, "Angle(b, xAxis)"), 0.0);
    near(num(&d, "Distance(Vertex(c,1), Vertex(c,2))"), 6.0);
    near(num(&d, "Distance(Vertex(c,3), Vertex(c,4))"), 4.0);
    let d = doc("c: x^2/4 - y^2/9 = 1; g = Asymptote(c)");
    near(num(&d, "Slope(Asymptote(c,1))"), -1.5);
    near(num(&d, "Slope(Asymptote(c,2))"), 1.5);
    // What does not exist
    let mut d = doc("c = Circle((0,0),2); k = Ellipse((0,0),(2,0),(1,3))");
    for q in ["Axis(c,1)", "Directrix(c,1)", "Asymptote(c,1)", "Asymptote(k,1)", "Vertex(c,1)", "Vertex(k,5)"] {
        let id = d.define(q).unwrap_or_else(|x| panic!("{q}: {x:?}"))[0];
        assert!(!d.value(id).is_defined(), "{q}");
    }
}

#[test]
fn truncated_cones() {
    let d = doc("A = (0,0,0); B = (0,0,4); k = Frustum(A, B, 3, 1); m = Frustum(B, A, 1, 3); c = Circle(A, 3); w = Cone(c, (0,0,6)); f = Frustum(c, (0,0,6), 2/3); y1 = Frustum(A, B, 2, 2)");
    // V = πh/3 (r² + rq + q²), side π (r + q) l
    let (v, l) = (PI * 4.0 / 3.0 * 13.0, (16.0f64 + 4.0).sqrt());
    for n in ["k", "m", "f"] {
        near(num(&d, &format!("Volume({n})")), v);
        near(num(&d, &format!("Area({n})")), PI * (9.0 + 1.0 + 4.0 * l));
    }
    near(num(&d, "Volume(y1)"), PI * 16.0);
    // The centre of a body is its centre of gravity: that of the whole is between those of the parts.
    let d2 = doc("w = Cone((0,0,0),(0,0,6),3); p = Plane((0,0,4),xOyPlane); c = Cut(w, p)");
    let at = |n: &str| match val(&d2, n) {
        Value::Solid(s) => s.center() * s.volume(),
        v => panic!("{v:?}"),
    };
    assert!((at("w") - at("c_1") - at("c_2")).mag() < 1e-9);
    // Nothing without a height, a radius or a top
    for bad in ["Frustum(A, A, 3, 1)", "Frustum(A, B, 3, 0)", "Frustum(A, B, 0, 3)", "Frustum(A, B, -1, 3)", "Frustum(c, B, 0)", "Frustum(c, B, 1)", "Frustum(c, (5,5,0), 0.5)"] {
        let mut d = d.clone();
        d.define(&format!("bad = {bad}")).unwrap();
        assert!(!val(&d, "bad").is_defined(), "{bad}");
    }
    // Sections: a circle parallel to the ends, a trapezoid through the axis, a cut-off oval
    near(num(&d, "Area(Section(k, Plane((0,0,2), xOyPlane)))"), PI * 4.0);
    near(num(&d, "Area(Section(k, Plane((0,0,0),(1,0,0),(0,0,1))))"), 0.5 * (6.0 + 2.0) * 4.0);
    assert!(!val(&doc("k = Frustum((0,0,0),(0,0,4),3,1); s = Section(k, Plane((0,0,5), xOyPlane))"), "s").is_defined());
    // A steep plane meets both ends. Compared with the sum over thin strips
    let steep = "Plane((0.5,0,0),(0.5,1,0),(1,0,4))";
    let (n, tilt) = (200_000, (16.0f64 + 0.25).sqrt() / 4.0);
    let strips: f64 = (0..n).map(|i| {
        let z = 4.0 * (i as f64 + 0.5) / n as f64;
        let (r, x) = (3.0 - z / 2.0, 0.5 + z / 8.0);
        2.0 * (r * r - x * x).max(0.0).sqrt() * 4.0 / n as f64 * tilt
    }).sum();
    let got = num(&d, &format!("Area(Section(k, {steep}))"));
    assert!((got - strips).abs() < 2e-3 * strips, "{got} {strips}");
    // The sphere through both rims, and the one that touches everything if h² = 4rq
    let s = doc("k = Frustum((0,0,0),(0,0,4),3,1); s = Circumsphere(k); i = Insphere(k); j = Insphere(Frustum((0,0,0),(0,0,4),4,1)); P = (3,0,0); Q = (0,1,4)");
    near(num(&s, "Distance(Center(s), P)"), num(&s, "Radius(s)"));
    near(num(&s, "Distance(Center(s), Q)"), num(&s, "Radius(s)"));
    assert!(!val(&s, "i").is_defined());
    near(num(&s, "Radius(j)"), 2.0);
}

#[test]
fn planes_divide_round_bodies() {
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    for body in ["Cone(c, S)", "Cylinder(c, S)", "Frustum(c, S, 0.7)"] {
        for _ in 0..100 {
            let mut x = |a: f64, b: f64| format!("{:.4}", a + (b - a) * r.next());
            let d = doc(&format!(
                "A = (0,0,0); c = Circle(A, 2, Plane(A,(1,0,{}),(0,1,{}))); S = ({},{},4); k = {body}; p = Plane(({},{},{}), c); h = Cut(k, p)",
                x(-0.5, 0.5), x(-0.5, 0.5), x(-1.0, 1.0), x(-1.0, 1.0), x(-1.0, 1.0), x(-1.0, 1.0), x(-1.0, 5.0)
            ));
            let whole = num(&d, "Volume(k)");
            let parts: Vec<&str> = ["h_1", "h_2"].into_iter().filter(|n| val(&d, n).is_defined()).collect();
            near(parts.iter().map(|n| num(&d, &format!("Volume({n})"))).sum(), whole);
            if let [a, b] = parts[..] {
                let cut = num(&d, "Area(Section(p, k))");
                near(num(&d, &format!("Area({a})")) + num(&d, &format!("Area({b})")), num(&d, "Area(k)") + 2.0 * cut);
            }
        }
    }
    // Only along the base: other parts would be no cones.
    assert!(!val(&doc("k = Cone((0,0,0),(0,0,4),2); h = Cut(k, Plane((0,0,1),(1,0,1),(0,1,2)))"), "h_1").is_defined());
}

#[test]
fn points_on_truncated_cones() {
    let mut r = Rng(0x1234_5678_9abc_def1);
    let mut d = doc("k = Frustum((1,0,0),(0,1,3),2,0.8); P = Point(k)");
    let p = d.find("P").unwrap();
    let Value::Solid(k) = val(&d, "k").clone() else { panic!() };
    for _ in 0..2000 {
        // A place on the side or on one of the ends
        let l = k.ruling(TAU * r.next()).unwrap();
        let (rims, u) = (k.rims(), r.next());
        let want = match (r.next() * 3.0) as u32 {
            0 => l.at(u),
            1 => l.p.lerp(rims[0].c, u),
            _ => (l.p + l.d).lerp(rims[1].c, u),
        };
        d.move_point(p, want);
        d.update(&[p]);
        let Value::Point(got) = *d.value(p) else { panic!() };
        assert!(got.dist(want) < 1e-6, "{got:?} is not {want:?}");
    }
}
