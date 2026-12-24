//! Working and looking from unusual places: near the horizon, inside of a body, from below. And what is said about objects.

use geopen_core::draw::{DrawList, code};
use geopen_core::engine::{Engine, Mods};
use geopen_core::math::*;
use geopen_core::value::Value;
use geopen_core::view::{Proj, label_place};

const M: Mods = Mods { shift: false, add: false, alt: false, touch: false };

fn eng(cmds: &str) -> Engine {
    let mut e = Engine::new();
    e.resize(0, 800.0, 600.0);
    e.resize(1, 800.0, 600.0);
    for c in cmds.split(';').map(str::trim).filter(|c| !c.is_empty()) {
        e.command(c).unwrap_or_else(|x| panic!("{c}: {x:?}"));
    }
    e
}
fn id(e: &Engine, name: &str) -> u32 {
    e.doc.find(name).unwrap_or_else(|| panic!("{name} is missing"))
}
fn at(e: &Engine, name: &str) -> V3 {
    match e.doc.value(id(e, name)) {
        Value::Point(p) | Value::Text { at: p, .. } => *p,
        v => panic!("{name}: {v:?}"),
    }
}
fn drag(e: &mut Engine, view: usize, from: [f64; 2], to: &[[f64; 2]]) {
    e.pointer_down(view, from[0], from[1], 0, M);
    to.iter().for_each(|p| e.pointer_move(view, p[0], p[1], true, M));
    let end = to.last().unwrap_or(&from);
    e.pointer_up(view, end[0], end[1], M);
}
/// Is this said about the objects now, and always?
fn said(cmds: &str, move_to: Option<(&str, V3)>, names: &str, key: &str) -> Option<(bool, bool)> {
    let mut e = eng(cmds);
    if let Some((n, p)) = move_to {
        let i = id(&e, n);
        e.doc.move_point(i, p);
        e.doc.update(&[i]);
    }
    let ids: Vec<u32> = names.split(' ').map(|n| id(&e, n)).collect();
    geopen_core::relate::relations(&e.doc, &ids).iter().find(|r| r.key == key).map(|r| (r.now, r.always))
}

#[test]
fn accidents_are_not_called_theorems() {
    // P can go to another side, another face, or away from the axis.
    let t = "t = Polygon((0,0),(4,0),(1,3)); s = Segment((0,0),(4,0)); P = Point(t)";
    assert_eq!(said(t, Some(("P", v3(1.0, 0.0, 0.0))), "P s", "on"), Some((true, false)));
    let k = "k = Cube((0,0,0),(3,0,0)); f = Face(k,1); q = Plane(f); P = Point(k)";
    assert_eq!(said(k, Some(("P", v3(1.0, 1.0, 0.0))), "P q", "on"), Some((true, false)));
    assert_eq!(said("P = (100000, 0)", None, "P xAxis", "on"), Some((true, false)));
    assert_eq!(said("A = (3,0); c = Circle((0,0),3)", None, "A c", "on"), Some((true, false)));
    // These are.
    assert_eq!(said("c = Circle((0,0),3); P = Point(c)", None, "P c", "on"), Some((true, true)));
    assert_eq!(said("A = (100000,2); B = (100004,1); M = Midpoint(A,B); s = Segment(A,B)", None, "M s", "on"), Some((true, true)));
}

#[test]
fn a_point_is_on_its_own_path() {
    let l = "c = Circle((0,0),3); P = Point(c); M = Midpoint(P,(5,1)); l = Locus(M,P); N = Midpoint(P,(5,1.02)); X = (2.5,0.5)";
    assert_eq!(said(l, None, "M l", "on"), Some((true, true)));
    assert_eq!(said(l, Some(("P", v3(-1.0, 2.0, 0.0))), "M l", "on"), Some((true, true)));
    assert_eq!(said(l, None, "N l", "on"), Some((false, false)));
    assert_eq!(said(l, None, "X l", "on"), Some((false, false)));
    // The path of a point on a line is straight; a crooked neighbour of a corner does not help.
    let l = "s = Segment((0,0),(4,0)); P = Point(s); M = Midpoint(P,(0,3)); l = Locus(M,P); N = (1,1.501)";
    assert_eq!(said(l, None, "M l", "on"), Some((true, true)));
    assert_eq!(said(l, None, "N l", "on"), Some((false, false)));
}

#[test]
fn moving_with_the_point_tool_is_one_step() {
    for view in [0, 1] {
        let mut e = eng("A = (1,1); B = (3,1)");
        e.set_tool("point");
        let s = if view == 0 { e.v2.at(v3(1.0, 1.0, 0.0)) } else { e.v3.project(v3(1.0, 1.0, 0.0)) };
        drag(&mut e, view, s, &[[s[0] + 20.0, s[1] + 20.0], [s[0] + 50.0, s[1] + 50.0]]);
        assert!(at(&e, "A").dist(v3(1.0, 1.0, 0.0)) > 0.5);
        e.undo();
        assert_eq!((at(&e, "A"), at(&e, "B")), (v3(1.0, 1.0, 0.0), v3(3.0, 1.0, 0.0)));
        // A new point that is moved right away is one step as well. In space this turns the view.
        drag(&mut e, view, [250.0, 420.0], &[[240.0, 440.0], [220.0, 460.0]]);
        assert_eq!(e.doc.find("C").is_some(), view == 0);
        if view == 0 {
            e.undo();
        }
        assert!(e.doc.find("C").is_none() && e.doc.find("B").is_some());
    }
}

#[test]
fn points_on_the_flat_ends_of_round_bodies() {
    for (body, z, pitch) in [("Cone((0,0,0),(0,0,3),2)", 0.0, -1.0), ("Cylinder((0,0,0),(0,0,3),2)", 0.0, -1.0), ("Cylinder((0,0,0),(0,0,3),2)", 3.0, 1.0)] {
        let mut e = eng(&format!("k = {body}"));
        e.look(0.3, pitch);
        e.set_tool("point");
        let want = v3(0.5, 0.2, z);
        let s = e.v3.project(want);
        drag(&mut e, 1, s, &[]);
        assert!(at(&e, "A").dist(want) < 0.02, "{body}: {:?}", at(&e, "A"));
        // It can go on to the side and back, and is there again when the file is opened.
        e.set_tool("move");
        let end = v3(-0.7, 0.9, z);
        let (s, t) = (e.v3.project(at(&e, "A")), e.v3.project(end));
        drag(&mut e, 1, s, &[[400.0, 20.0], t]);
        assert!(at(&e, "A").dist(end) < 0.05, "{body}: {:?}", at(&e, "A"));
        let file = e.save();
        let old = at(&e, "A");
        e.load(&file).unwrap();
        assert_eq!(at(&e, "A"), old);
    }
}

#[test]
fn nothing_lands_behind_the_viewer() {
    let view = |cmds: &str, pitch: f64| {
        let mut e = eng(cmds);
        e.settings("{\"perspective\":true}");
        e.look(0.5, pitch);
        e
    };
    let mut e = view("", 0.06);
    e.set_tool("point");
    drag(&mut e, 1, [400.0, 40.0], &[]);
    assert!(e.doc.find("A").is_none(), "above the horizon is no ground");
    drag(&mut e, 1, [400.0, 500.0], &[]);
    assert!(e.v3.in_front(at(&e, "A")));

    // Dragging up over the horizon: a single point, two of them, a point of a plane, a text
    let ways: Vec<[f64; 2]> = (0..40).map(|i| [400.0, 300.0 - 7.0 * i as f64]).collect();
    for (cmds, name, both) in [("A = (0,0,0); B = (1,0,0)", "A", false), ("A = (0,0,0); B = (1,0,0)", "A", true), ("p = Plane((0,0,0),(1,0,0),(0,1,0)); A = PointIn(p)", "A", false)] {
        let mut e = view(cmds, 0.15);
        if both {
            let ids = [id(&e, "A"), id(&e, "B")];
            e.select(&ids);
        }
        let s = e.v3.project(at(&e, name));
        e.pointer_down(1, s[0], s[1], 0, M);
        for p in &ways {
            e.pointer_move(1, p[0], p[1], true, M);
            let q = at(&e, name);
            assert!(e.v3.in_front(q) && q.z.abs() < 1e-9, "{cmds}, {p:?}: {q:?}");
        }
    }
    let mut e = view("T = \"hello\"", 0.15);
    let spot = |e: &Engine| e.v3.project(at(e, "T"));
    let s = spot(&e);
    e.pointer_down(1, s[0] + 8.0, s[1], 0, M);
    for p in &ways {
        e.pointer_move(1, p[0], p[1], true, M);
        assert!(e.v3.in_front(at(&e, "T")));
    }

    // What is behind the viewer cannot be hit.
    let e = view("", 0.3);
    let c = e.v3.e() * (1400.0 / e.v3.scale + 5.0);
    for cmd in [format!("S = Sphere(({},{},{}),1)", c.x, c.y, c.z), format!("S = ({},{},{})", c.x, c.y, c.z), format!("S = Cube(({},{},{}),({},{},{}))", c.x, c.y, c.z, c.x + 1.0, c.y, c.z)] {
        let e = view(&cmd, 0.3);
        assert_eq!(e.object_at(1, 400.0, 300.0, false), None, "{cmd}");
    }
}

/// Areas with corners, balls and strokes of a list: code, colour and opacity
fn marks(l: &DrawList) -> Vec<(f32, u32, f32)> {
    let (o, mut i, mut dot, mut out) = (&l.ops, 0, false, vec![]);
    while i < o.len() {
        i += match o[i] {
            code::BEGIN => {
                dot = false;
                1
            }
            code::CLOSE => 1,
            code::MOVE | code::LINE => 3,
            code::ARC => {
                dot = true; // the round mark of a point
                8
            }
            c @ (code::FILL | code::STROKE | code::BALL) => {
                if !(dot && c == code::FILL) {
                    out.push((c, o[i + 1] as u32, o[i + 2]));
                }
                if c == code::FILL { 3 } else if c == code::STROKE { 5 } else { 6 }
            }
            _ => 9,
        };
    }
    out
}

#[test]
fn faces_stay_when_the_viewer_goes_into_a_body() {
    let mut e = eng("k = Cube((0,0,0),(4,0,0))");
    e.settings("{\"perspective\":true,\"axes3\":false,\"grid3\":false}");
    e.fit(1);
    let fills = |e: &mut Engine| marks(e.render(1)).iter().filter(|m| m.0 == code::FILL && m.2 < 0.9).count();
    let all = fills(&mut e);
    let mut behind = 0;
    for _ in 0..14 {
        let s = e.v3.project(v3(4.0, 3.0, 3.0));
        e.zoom(1, s[0], s[1], 1.3);
        if !e.v3.in_front(v3(4.0, 4.0, 4.0)) {
            behind += 1;
            assert!(fills(&mut e) >= all - 1, "{} of {all} faces", fills(&mut e));
        }
        assert!(e.render(1).ops.iter().all(|v| v.is_finite()));
    }
    assert!(behind > 3);
}

#[test]
fn full_is_opaque_and_heads_of_arrows_are_covered() {
    let mut e = eng("k = Cube((0,0,0),(2,0,0)); v = Vector((-1,1,1),(-3,1,1))");
    e.settings("{\"grid3\":false,\"axes3\":false}");
    let (k, v) = (id(&e, "k"), id(&e, "v"));
    e.style(&[k], "{\"fill\":1}", true);
    e.style(&[v], "{\"color\":\"#ff0000\"}", true);
    e.look(0.0, 0.3);
    let m = marks(e.render(1));
    let faces: Vec<usize> = (0..m.len()).filter(|&i| m[i].0 == code::FILL && m[i].1 != 0xff0000).collect();
    let head = (0..m.len()).find(|&i| m[i].0 == code::FILL && m[i].1 == 0xff0000).unwrap();
    assert!(m.iter().filter(|m| m.0 == code::FILL && m.1 != 0xff0000 && m.2 > 0.8).all(|m| m.2 == 1.0));
    assert!(head < faces[0], "the body is painted over the head");
    e.look(std::f64::consts::PI, 0.3);
    let m = marks(e.render(1));
    let head = (0..m.len()).find(|&i| m[i].0 == code::FILL && m[i].1 == 0xff0000).unwrap();
    let last = (0..m.len()).rfind(|&i| m[i].0 == code::FILL && m[i].1 != 0xff0000).unwrap();
    assert!(head > last && m[head].2 == 1.0, "seen from the other side it is in front");
    // A sphere has an opaque disc under its light.
    let mut e = eng("s = Sphere((0,0,0),2)");
    let s = id(&e, "s");
    e.style(&[s], "{\"fill\":1}", true);
    let m = marks(e.render(1));
    let ball = m.iter().position(|m| m.0 == code::BALL).unwrap();
    assert!(m[..ball].iter().any(|m| m.0 == code::FILL && m.2 == 1.0) && m[ball].2 == 1.0);
}

#[test]
fn labels_that_are_not_shown_cannot_be_moved() {
    let mut e = eng("A = (0,0); B = (3,1); s = Segment(A,B)");
    let s = id(&e, "s");
    e.style(&[s], "{\"label\":\"name\"}", true);
    let q = label_place(&e.v2, e.doc.get(s).unwrap(), e.doc.value(s)).unwrap().0;
    let off = |e: &Engine| e.doc.get(s).unwrap().style.off;
    e.set_step(Some(1));
    drag(&mut e, 0, q, &[[q[0] + 30.0, q[1] + 10.0]]);
    assert_eq!(off(&e), [0.0, 0.0]);
    e.set_step(None);
    let q = label_place(&e.v2, e.doc.get(s).unwrap(), e.doc.value(s)).unwrap().0;
    drag(&mut e, 0, q, &[[q[0] + 30.0, q[1] + 10.0]]);
    assert!(off(&e) != [0.0, 0.0], "a label that is shown can be moved");
}

#[test]
fn parabolas_in_space_are_smooth_at_every_zoom() {
    let mut e = eng("c = Parabola((0,0.25),Line((0,-0.25),(1,-0.25)))");
    e.settings("{\"axes3\":false,\"grid3\":false}");
    e.look(-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2); // from above
    for scale in [50.0, 1000.0, 11_000.0, 133_000.0] {
        e.v3.target = v3(0.5, 0.25, 0.0);
        e.v3.scale = scale;
        // The curve y = x² passes the middle of the window.
        let o = e.render(1).ops.clone();
        let (mut i, mut last, mut far, mut seen) = (0, [0.0f32; 2], 0.0f64, 0);
        while i < o.len() {
            i += match o[i] {
                code::MOVE | code::LINE => {
                    let p = [o[i + 1], o[i + 2]];
                    if o[i] == code::LINE {
                        for k in 0..=20 {
                            let t = k as f32 / 20.0;
                            let q = [(last[0] + (p[0] - last[0]) * t) as f64, (last[1] + (p[1] - last[1]) * t) as f64];
                            if q[0] > 0.0 && q[0] < 800.0 && q[1] > 0.0 && q[1] < 600.0 {
                                let (x, y) = (0.5 + (q[0] - 400.0) / scale, 0.25 - (q[1] - 300.0) / scale);
                                far = far.max((y - x * x).abs() / (1.0 + 4.0 * x * x).sqrt() * scale);
                                seen += 1;
                            }
                        }
                    }
                    last = p;
                    3
                }
                code::BEGIN | code::CLOSE => 1,
                code::ARC => 8,
                code::FILL => 3,
                code::STROKE => 5,
                code::BALL => 6,
                _ => 9,
            };
        }
        assert!(seen > 0 && far < 0.6, "{scale}: {far} pixels beside the curve ({seen})");
    }
}

#[test]
fn latex_is_valid_and_says_the_same() {
    let mut e = eng("A = (0,0)");
    let a = id(&e, "A");
    let mut text = |s: &str| {
        let mut json = String::from("{\"label\":\"caption\",\"caption\":");
        geopen_core::json::quote(&mut json, s);
        e.style(&[a], &(json + "}"), true);
        let t = e.tikz(0);
        let node = t.lines().rfind(|l| l.contains("\\node")).unwrap().to_string();
        node[node.find("] at ").unwrap()..].split_once(") {").unwrap().1.trim_end_matches("};").to_string()
    };
    for (s, want) in [
        ("A", "$A$"), ("A_{1}", "$A_{1}$"), ("A_1", "$A\\_1$"), ("45°", "$45^\\circ $"), ("x^2", "$x\\mbox{\\textasciicircum}2$"), ("√2", "$\\surd 2$"),
        ("Ω", "$\\Omega $"), ("Δ ABC", "$\\Delta$ ABC"), ("a or b", "$a\\ or\\ b$"), ("{x", "$\\{x$"), ("50 %", "$50 \\%$"),
    ] {
        assert_eq!(text(s), want, "{s}");
    }
    // Every brace is closed and no formula stays open, whatever is typed.
    for s in ["a_b_c", "45°²", "height < 3 | x > y", "tall_{a%b#c}", "one\n[two]", "\\end{x}", "$$", "}{", "~^~", "A'²", "Tam giác đều"] {
        let t = text(s);
        let (mut depth, mut math, mut skip) = (0i32, false, false);
        for c in t.chars() {
            if std::mem::take(&mut skip) {
                continue;
            }
            match c {
                '\\' => skip = true,
                '{' => depth += 1,
                '}' => depth -= 1,
                '$' => math = !math,
                _ => {}
            }
            assert!(depth >= 0, "{s}: {t}");
        }
        assert!(depth == 0 && !math, "{s}: {t}");
    }
    // Nothing far outside of the picture: TeX knows no length beyond 5.75 m.
    let e = {
        let mut e = eng("A = (1000,0); B = (0,0); c = Circle(A, B); s = Segment(A,B); d = Circle(B,1); t = Polygon(A,B,(0,700))");
        e.zoom(0, 400.0, 300.0, 30.0);
        e
    };
    let t = e.tikz(0);
    let big = t.split(['(', ')', ',', ' ']).filter_map(|x| x.parse::<f64>().ok()).fold(0.0f64, |m, v| m.max(v.abs()));
    assert!(big < 300.0, "{big}");
    assert!(t.contains("\\draw") && t.contains("\\fill"));
}

#[test]
fn far_out_on_narrow_curves() {
    for (curve, on) in [("Parabola((0,0.02),Line((0,-0.02),(1,-0.02)))", v3(1.0, 12.5, 0.0)), ("Hyperbola((-1.001,0),(1.001,0),(1,0.01))", v3(15.0, 0.6, 0.0))] {
        let mut e = eng(&format!("c = {curve}; P = Point(c)"));
        let i = id(&e, "P");
        e.look(-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2);
        e.v3.scale = 20.0;
        // Both ends of the curve, and back
        for want in [on, v3(-on.x, on.y, 0.0), on] {
            e.doc.move_point(i, want);
            e.doc.update(&[i]);
            let want = at(&e, "P");
            let s = e.v3.project(want);
            e.doc.move_point(i, v3(0.0, 0.0, 0.0));
            e.doc.update(&[i]);
            let from = e.v3.project(at(&e, "P"));
            drag(&mut e, 1, from, &[[300.0, 200.0], s]);
            assert!(at(&e, "P").dist(want) * e.v3.scale < 1.0, "{curve}: {:?} is not {want:?}", at(&e, "P"));
        }
    }
}

#[test]
fn everything_leaves_a_trace_in_space() {
    for cmd in [
        "x = Vector(A, B)", "x = Segment(A, B)", "x = Line(A, B)", "x = Sphere(A, 1)", "x = Circle(A, 1)", "x = Polygon(A, B, (1,3))", "x = Angle(B, A, (1,3))",
        "x = Parabola(A, Line((0,5),(1,5)))", "x = Hyperbola(A, B, (1,3))", "x = Polyline(A, B, (1,3))",
    ] {
        let mut e = eng(&format!("A = (0,0); B = (2,1); s = {}", cmd.strip_prefix("x = ").unwrap()));
        let (a, x) = (id(&e, "A"), id(&e, "s"));
        e.style(&[x], "{\"trace\":true}", true);
        let faint = |e: &mut Engine| marks(e.render(1)).iter().filter(|m| m.0 == code::STROKE && (m.2 - 0.35).abs() < 1e-6).count();
        let old = faint(&mut e);
        e.set_value(a, [0.5, -0.5, 0.0], true);
        assert!(faint(&mut e) > old, "{cmd}");
        let empty = {
            let o = &e.render(1).ops;
            (1..o.len()).any(|i| o[i - 1] == code::BEGIN && o[i] == code::STROKE && o.get(i + 4).is_some_and(|d| *d == 0.0) && (o[i + 2] - 0.35).abs() < 1e-6)
        };
        assert!(!empty, "{cmd}: the trace has no line");
    }
}
