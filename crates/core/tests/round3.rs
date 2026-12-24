//! Faults that the third review of the kernel found.

use geopen_core::doc::*;
use geopen_core::draw::*;
use geopen_core::engine::*;
use geopen_core::geo::*;
use geopen_core::math::*;
use geopen_core::value::*;
use geopen_core::view::*;
use geopen_core::view3::*;

fn doc(cmds: &str) -> Doc {
    let mut d = Doc::new();
    for c in cmds.split(';') {
        d.define(c.trim()).unwrap_or_else(|e| panic!("{c}: {e:?}"));
    }
    d
}
fn eng(cmds: &str) -> Engine {
    let mut e = Engine::new();
    e.resize(0, 800.0, 600.0);
    e.resize(1, 800.0, 600.0);
    for c in cmds.split(';').filter(|c| !c.is_empty()) {
        e.command(c.trim()).unwrap_or_else(|x| panic!("{c}: {x:?}"));
    }
    e
}
fn id(e: &Engine, n: &str) -> u32 {
    e.doc.find(n).unwrap()
}
fn num(d: &Doc, what: &str) -> f64 {
    let mut d = d.clone();
    let i = d.define(what).unwrap_or_else(|e| panic!("{what}: {e:?}"))[0];
    match d.value(i) {
        Value::Num(n) => n.v,
        Value::Angle(a) => a.v,
        v => panic!("{what} is {v:?}"),
    }
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-7 * (1.0 + b.abs()), "{a} instead of {b}");
}

struct Rng(u64);
impl Rng {
    fn at(&mut self, a: f64, b: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        a + (b - a) * (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn point(&mut self, s: f64) -> V3 {
        v3(self.at(-s, s), self.at(-s, s), self.at(-s, s))
    }
}

#[test]
fn a_condition_can_choose_a_measured_angle() {
    let d = doc("A = (0,0); B = (4,0); C = (0,3); r = 3; a = Angle(B, A, C); b = 30°; v = If(r > 2, a, b); w = If(r > 2, b, a); D = Rotate(B, v, A)");
    near(num(&d, "v"), PI / 2.0);
    near(num(&d, "w"), PI / 6.0);
    near(num(&d, "y(D)"), 4.0);
}

#[test]
fn the_last_step_shows_everything() {
    // The corners of a cube belong to it. They stay when its parts take its place.
    let mut e = eng("A = (0,0,0); B = (2,0,0); k = Cube(A,B); p = Plane((0,0,1), xOyPlane); h = Cut(k, p)");
    let full = e.svg(1);
    e.set_step(Some(99));
    assert_eq!(e.svg(1), full);
    e.set_step(Some(2));
    assert_ne!(e.svg(1), full);
}

#[test]
fn a_new_object_does_not_get_the_trace_of_one_that_is_undone() {
    let make = |e: &mut Engine| {
        e.command("s = Segment((0,0), (3,3))").unwrap();
    };
    let mut e = eng("O = (0,0)");
    e.command("A = (1,1)").unwrap();
    let a = id(&e, "A");
    e.style(&[a], "{\"trace\":true}", true);
    for i in 0..5 {
        e.set_value(a, [i as f64, 2.0, 0.0], true);
    }
    while e.doc.find("A").is_some() {
        assert!(e.undo());
    }
    make(&mut e);
    let mut f = eng("O = (0,0)");
    make(&mut f);
    assert_eq!(e.svg(0), f.svg(0));
    assert!(e.state().contains("\"traces\":false"));
}

#[test]
fn tangents_and_polars_of_small_parabolas() {
    for s in [1.0, 1e-2, 1e-4, 1e-6] {
        let d = doc(&format!("F = (0,{s}); c = Parabola(F, Line((0,{0}), (1,{0}))); D = (0,{0})", -s));
        // From a point of the directrix the two tangents are perpendicular.
        near(num(&d, "Angle(Tangent(D, c, 1), Tangent(D, c, 2))"), PI / 2.0);
        near(num(&d, &format!("Distance(F, Polar(D, c)) / {s}")), 0.0);
        near(num(&d, &format!("Distance(D, Polar(D, c)) / {s}")), 2.0);
    }
}

#[test]
fn the_closest_point_of_leaning_bodies() {
    let mut r = Rng(0x51ab_90c4_7713_0021);
    for round in 0..60 {
        let mut p = |s: f64| {
            let p = r.point(s);
            format!("({:.3},{:.3},{:.3})", p.x, p.y, p.z)
        };
        let (c, h, q) = (format!("Circle({},{},{})", p(3.0), p(3.0), p(3.0)), p(3.0), p(5.0));
        let body = ["Cone", "Cylinder", "Frustum"][round % 3];
        let cut = if round % 3 == 2 { ",0.5" } else { "" };
        let mut d = doc(&format!("k = {body}({c},{h}{cut}); Q = {q}"));
        let Value::Solid(k) = d.value(d.find("k").unwrap()).clone() else { continue };
        let Value::Point(q) = *d.value(d.find("Q").unwrap()) else { unreachable!() };
        let got = num(&d, "Distance(Q, ClosestPoint(k, Q))");
        // No point of the surface is closer: many of them, on the side and on the ends.
        let mut best = f64::MAX;
        for i in 0..720 {
            let l = k.ruling(TAU * i as f64 / 720.0).unwrap();
            best = best.min(l.at(l.clamp(l.param(q))).dist(q));
        }
        assert!(got <= best + 1e-9, "{:?}: {got} but there is {best}", d.show_def(d.get(d.find("k").unwrap()).unwrap()));
        // A point of the surface stays where it is.
        d.define("W = ClosestPoint(k, Q)").unwrap();
        near(num(&d, "Distance(W, ClosestPoint(k, W))"), 0.0);
    }
}

#[test]
fn distances_from_bodies() {
    let d = doc("A = (0,0,0); k = Cube(A, (2,0,0))");
    near(num(&d, "Distance((1,1,5), k)"), 3.0);
    near(num(&d, "Distance(k, (3,1,3))"), 2f64.sqrt());
    near(num(&d, "Distance((0,0,5), Cone((0,0,0), (0,0,2), 1))"), 3.0);
}

#[test]
fn the_distance_tool_measures_the_height_over_a_face() {
    // Not the way to its nearest side
    let mut e = eng("t = Polygon((-2,-2,0), (2,-2,0), (2,2,0), (-2,2,0)); S = (0,0,3)");
    e.look(0.6, 0.5);
    e.set_tool("distance");
    let m = Mods { shift: false, add: false, alt: false, touch: false };
    for p in [v3(0.0, 0.0, 3.0), v3(0.7, -0.6, 0.0)] {
        let s = e.v3.project(p);
        e.pointer_move(1, s[0], s[1], false, m);
        e.pointer_down(1, s[0], s[1], 0, m);
        e.pointer_up(1, s[0], s[1], m);
    }
    let Some((n, v)) = e.doc.iter().last() else { unreachable!() };
    let Value::Num(x) = v else { panic!("{} is {v:?}", e.doc.show_def(n)) };
    near(x.v, 3.0);
}

#[test]
fn a_plane_through_a_side_with_an_extra_corner() {
    let d = doc("k = Prism(Polygon((0,0), (1,0), (2,0), (2,2), (0,2)), 3); q = Plane((0,0,0), (1,0,0), (0,2,3)); h = Cut(k, q)");
    near(num(&d, "Volume(h_1)"), 6.0);
    near(num(&d, "Volume(h_2)"), 6.0);
}

#[test]
fn a_body_stays_if_it_cannot_be_divided() {
    for (body, plane) in [("Cone((0,0,0), (0,0,4), 2)", "Plane((0,0,1), (1,0,1.5), (0,1,1))"), ("Cylinder((0,0,0), (0,0,4), 2)", "Plane((0,0,2), (1,0,2.5), (0,1,2))")] {
        let e = eng(&format!("k = {body}; q = {plane}; h = Cut(k, q)"));
        assert!(!e.doc.value(id(&e, "h_1")).is_defined());
        assert!(e.doc.get(id(&e, "k")).unwrap().style.visible, "{body}");
    }
}

#[test]
fn a_locus_follows_every_part_of_the_path() {
    half_as_long("Section(Plane((0,2,0), (1,2,0), (0,2,1)), Prism(Polygon((0,0), (4,0), (4,3), (2,1), (0,3)), 2))");
    half_as_long("Net(Cube((0,0,0), (2,0,0)), 1)");
}
#[test]
fn a_locus_has_all_corners_of_the_path() {
    half_as_long("Polygon((0,0), (4,0), (5,3), (2,4), (0,3), (-1,2), (-1,1))");
}
fn half_as_long(path: &str) {
    let d = doc(&format!("O = (0,0,0); s = {path}; P = Point(s); M = Midpoint(O, P); l = Locus(M, P)"));
    near(num(&d, "Length(l)"), num(&d, "Length(s)") / 2.0);
}

/// Filled areas: colour, opacity, outline
fn areas(l: &DrawList) -> Vec<(u32, f32, Vec<[f64; 2]>)> {
    let (o, mut i, mut path, mut out) = (&l.ops, 0, vec![], vec![]);
    while i < o.len() {
        i += match o[i] {
            code::BEGIN => {
                path.clear();
                1
            }
            code::MOVE | code::LINE => {
                path.push([f64::from(o[i + 1]), f64::from(o[i + 2])]);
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
fn round_bodies_have_a_wall_when_seen_from_inside() {
    let mut r = Rng(0x9e37_79b9_1234_5679);
    let (mut seen, mut wrong) = (0, vec![]);
    for round in 0..240 {
        let body = ["Sphere((0,0,0), 2)", "Cylinder((0,0,-2), (0,0,2), 2)", "Cone((0,0,-2), (0,0,3), 3)", "Frustum((0,0,-2), (0,0,2), 3, 1.5)"][round % 4];
        // With and without something that touches the body
        let mut d = doc(&format!("k = {body}{}", if round % 8 > 3 { "; t = Polygon((5,5,1), (-5,5,1), (0,-6,0))" } else { "" }));
        let (k, t) = (d.find("k").unwrap(), d.find("t"));
        let color = 0x20d020;
        d.set_style(k, |s| (s.color, s.fill) = (color, 1.0));
        t.into_iter().for_each(|t| d.set_style(t, |s| (s.color, s.fill) = (0xd02020, 1.0)));
        let mut view = View3::default();
        (view.w, view.h, view.perspective) = (900.0, 700.0, true);
        view.set(r.at(-3.0, 3.0), r.at(-1.5, 1.5));
        view.scale = r.at(300.0, 1200.0);
        view.target = r.point(0.7) - view.e() * (1400.0 / view.scale);
        let v = d.value(k).clone();
        let walls = |l: &Line| match &v {
            Value::Solid(s) => line_solid(l, s),
            Value::Sphere { c, r } => line_sphere(l, *c, *r).map(|t| vec![t.0, t.1]).unwrap_or_default(),
            _ => vec![],
        };
        let set = Settings { axes: [false; 2], grid: [false; 2], ..Settings::default() };
        let mut out = DrawList::default();
        view.render(&Scene { doc: &d, set: &set, theme: LIGHT, selected: &[], hover: None, traces: &[] }, &mut out);
        let fills = areas(&out);
        for _ in 0..60 {
            let s = [r.at(0.0, 900.0), r.at(0.0, 700.0)];
            let l = view.ray(s);
            // Well in front of the viewer, and the plane well behind the wall
            let Some(w) = walls(&l).into_iter().find(|&w| w > 0.0).filter(|&w| view.depth(l.at(w)) < 0.9 * view.depth_limit()) else { continue };
            let other = t.and_then(|t| if let Value::Polygon(p) = d.value(t) { line_plane(&l, &polygon_plane(p)?) } else { None });
            if other.is_some_and(|o| o > 0.0 && o < w + 0.3) {
                continue;
            }
            // Rims are painted with corners, under a line.
            if matches!(&v, Value::Solid(s) if s.rims().iter().any(|c| c.at(c.nearest(l.at(w))).dist(l.at(w)) < 0.05)) {
                continue;
            }
            seen += 1;
            let green = |c: u32| (c >> 8) & 255 > ((c >> 16) & 255).max(c & 255);
            if !fills.iter().rfind(|f| f.1 > 0.9 && inside(&f.2, s)).is_some_and(|f| green(f.0)) {
                wrong.push(format!("round {round}, {body}, {s:?}"));
            }
        }
    }
    assert!(seen > 5000, "{seen}");
    assert!(wrong.is_empty(), "{} of {seen}, first {}", wrong.len(), wrong[0]);
}

#[test]
fn nothing_behind_the_viewer_has_a_label() {
    for (cmds, name) in [("m = Distance((-1,0,9), (1,0,9))", "m"), ("k = Cube((-1,-1,9), (1,-1,9))", "k"), ("s = Segment((-1,0,9), (1,0,9))", "s")] {
        let mut e = eng(cmds);
        e.settings("{\"perspective\":true}");
        let i = id(&e, name);
        e.style(&[i], "{\"label\":\"name\"}", true);
        let has = |e: &mut Engine| e.svg(1).contains(&format!(">{name}<"));
        // From above, first from far away and then from below the object
        e.v3.set(0.0, 1.6);
        e.v3.scale = 40.0;
        assert!(has(&mut e), "{cmds}");
        e.v3.scale = 200.0;
        assert!(!has(&mut e), "{cmds}");
    }
}

#[test]
fn a_segment_that_ends_behind_the_viewer_has_its_label_in_the_window() {
    let mut d = doc("s = Segment((0,0,0), (3,1,40))");
    let s = d.find("s").unwrap();
    d.set_style(s, |s| s.label = Label::Name);
    let mut view = View3::default();
    (view.w, view.h, view.scale, view.perspective) = (800.0, 600.0, 60.0, true);
    view.set(0.3, 1.2);
    let (n, v) = (d.get(s).unwrap(), d.value(s));
    assert!(!view.in_front(v3(3.0, 1.0, 40.0)));
    let ([x, y], _) = label_place(&view, n, v).unwrap();
    assert!((0.0..800.0).contains(&x) && (0.0..600.0).contains(&y), "{x} {y}");
}

#[test]
fn cross_sections_far_from_the_origin() {
    let mut r = Rng(0x77aa_1234_0bcd_9e31);
    for round in 0..3000 {
        let mut p = || (r.at(0.0, 1.0), r.at(0.0, 1.0), r.at(1.0, 3.0));
        let (a, b, c) = (p(), p(), p());
        let area = |x: f64| {
            let q = |p: (f64, f64, f64)| format!("({},{},{})", p.0 + x, p.1 - x, p.2);
            let body = [format!("Cone(({x},{0},0), ({x},{0},4), 2)", -x), format!("Frustum(Circle(({x},{0},0), 2, zAxis), ({x}+1,{0},8), 0.5)", -x)];
            let d = doc(&format!("s = Section(Plane({},{},{}), {})", q(a), q(b), q(c), body[round % 2]));
            if d.value(d.find("s").unwrap()).is_defined() { num(&d, "Area(s)") } else { 0.0 }
        };
        assert!((area(0.0) - area(1e6)).abs() < 1e-3, "{a:?} {b:?} {c:?}");
    }
}
