//! Awkward situations that once gave a wrong result, a lost drawing or a crash.

use geopen_core::engine::{Engine, Mods};
use geopen_core::value::{ConicKind, Value};

struct Fig(Engine);

impl Fig {
    fn new(cmds: &str) -> Fig {
        let mut e = Engine::new();
        e.resize(0, 800.0, 600.0);
        e.resize(1, 800.0, 600.0);
        let mut f = Fig(e);
        f.run(cmds);
        f
    }
    fn run(&mut self, cmds: &str) {
        for c in cmds.split(';').map(str::trim).filter(|c| !c.is_empty()) {
            self.0.command(c).unwrap_or_else(|e| panic!("{c}: {e:?}"));
        }
    }
    fn id(&self, name: &str) -> u32 {
        self.0.doc.find(name).unwrap_or_else(|| panic!("{name} is missing"))
    }
    fn value(&self, name: &str) -> &Value {
        self.0.doc.value(self.id(name))
    }
    fn text(&self, name: &str) -> String {
        geopen_core::show::value(self.value(name), 2)
    }
    fn defined(&self, name: &str) -> bool {
        self.value(name).is_defined()
    }
    fn set(&mut self, name: &str, v: f64) {
        let id = self.id(name);
        self.0.set_value(id, [v, 0.0, 0.0], true);
    }
    fn at(&mut self, name: &str, x: f64, y: f64) {
        let id = self.id(name);
        self.0.set_value(id, [x, y, 0.0], true);
    }
    /// Saves, loads and compares every value and the next file.
    fn reopen(&self) -> Fig {
        let file = self.0.save();
        let mut e = Engine::new();
        e.resize(0, 800.0, 600.0);
        e.resize(1, 800.0, 600.0);
        e.load(&file).unwrap_or_else(|e| panic!("{e:?}\n{file}"));
        assert_eq!(e.values(), self.0.values());
        assert_eq!(e.save(), file);
        Fig(e)
    }
    fn click(&mut self, view: usize, x: f64, y: f64) {
        let m = Mods::default();
        self.0.pointer_move(view, x, y, false, m);
        self.0.pointer_down(view, x, y, 0, m);
        self.0.pointer_up(view, x, y, m);
    }
}

fn number(v: &Value) -> f64 {
    if let Value::Num(n) = v { n.v } else { panic!("{v:?}") }
}
fn point(v: &Value) -> [f64; 2] {
    if let Value::Point(p) = v { [p.x, p.y] } else { panic!("{v:?}") }
}

#[test]
fn files_open_again() {
    // Sides chosen with the pointer
    for tool in ["midpoint", "slope", "perpendicular"] {
        let mut f = Fig::new("n = Polygon((0,0),(4,0),(0,3))");
        assert!(f.0.set_tool(tool), "{tool}");
        f.click(0, 500.0, 300.0); // on the side at the bottom
        f.click(0, 300.0, 200.0);
        f.0.cancel();
        assert!(f.0.save().contains("Side(n, 1)"), "{tool}: {}", f.0.save());
        f.reopen();
    }
    for cmds in [
        "n = Polygon((0,0),(4,0),(0,3)); s = Side(n,2); r = Edge(n,1); M = Midpoint(Side(n,3))",
        "f = Line((0,0),(1,1)); A = (3,0); P = Projection(A,f); Q = ClosestPoint(f,A); d = Distance(A, Projection(A,f))",
        "u: 3 = y; k = 5; v: k = y; w: k = x + y",
        "w = -30°; v = 2 * w; u = 30°",
        "A = (0,0); f = Segment(A,A); P = Point(f)",
        "k = Cube((0,0,0),(2,0,0)); P = Point(k); Q = PointIn(Face(k,2))",
    ] {
        Fig::new(cmds).reopen();
    }
    // An object may be called like a command.
    let mut f = Fig::new("p = Polygon((0,0),(4,0),(0,3)); S = Area(p); T = Area(p)/2; U = S + 1");
    let id = f.id("S");
    f.0.rename(id, "Area").unwrap();
    f.run("V = Area(p) + Area; W = Area * (1 + Area)");
    assert_eq!((f.text("V"), f.text("W")), ("12".into(), "42".into()));
    f.reopen();
    // Images of objects with the longest names
    let long = "A".repeat(40);
    Fig::new(&format!("{long} = (1,2); f = Line((0,0),(1,0)); Reflect({long}, f)")).reopen();
}

#[test]
fn equations_keep_their_kind() {
    let mut f = Fig::new("r = 2; c: x^2 + y^2 = r; s: x^2 + y^2 + z^2 = r; g: r*x + r*y = 1");
    f.set("r", -1.0);
    assert!(!f.defined("c") && !f.defined("s") && f.defined("g"));
    let mut f = f.reopen();
    f.set("r", 0.0);
    assert!(!f.defined("g"));
    let mut f = f.reopen();
    f.set("r", 4.0);
    assert_eq!(f.text("c"), "x² + y² = 4");
    assert!(f.defined("s") && f.defined("g"));
    // A plane that is upright for one value of the slider
    let mut f = Fig::new("a = 1; g: x + a*z = 1; S = Section(g, Cube((0,0),(2,0))); k: x^2 + (a+1)*y^2 = 4; P = Point(k)");
    f.set("a", 0.0);
    assert!(matches!(f.value("g"), Value::Plane(p) if p.n.x == 1.0), "{:?}", f.value("g"));
    assert_eq!(f.text("S"), "4");
    let mut f = f.reopen();
    f.set("a", 3.0);
    assert!(matches!(f.value("g"), Value::Plane(_)) && f.defined("S"));
    assert!(matches!(f.value("k"), Value::Conic(c) if (c.a - 2.0).abs() < 1e-12 && (c.b - 1.0).abs() < 1e-12));
}

#[test]
fn long_input_is_refused() {
    let mut f = Fig::new("A = (1,2)");
    let sum = |n: usize| vec!["1"; n].join("+");
    f.run(&format!("s = {}", sum(300)));
    assert_eq!(f.text("s"), "300");
    let long = [
        sum(10_000), format!("y = {}", vec!["x"; 5000].join("+")), format!("1{}", "°".repeat(5000)), vec!["2"; 5000].join("*"),
        format!("{}1", "(1+".repeat(300)), format!("{}1", "-".repeat(5000)), vec!["2"; 5000].join("^"), format!("\"{{{}}}\"", sum(9000)),
        format!("(({}), 1)", sum(5000)), format!("({}+1)*({})", sum(390), sum(390)),
    ];
    for l in &long {
        let _ = f.0.command(l);
    }
    assert_eq!(f.text("A"), "(1, 2)");
    // Many short parts are fine.
    f.run(&format!("p = Polyline({})", (0..3000).map(|i| format!("({i}+1, 2)")).collect::<Vec<_>>().join(", ")));
    assert!(f.defined("p"));
}

#[test]
fn round_bodies_are_cut_exactly() {
    let f = Fig::new(
        "k = Circle((0,0),1); p = Plane((0,0),(0,0,4),(1,0,0)); Y = Cylinder(k,4); K = Cone(k,4); a = Area(Section(p,Y)); b = Area(Section(p,K)); \
         q = Section(Plane((0,0),(1,0),(0,1)), Y); r = Section(Plane((0,0,4),(1,0,4),(0,1,4)), Y); t = Section(Plane((0,0,2),(1,0,2),(0,1,3)), Y); \
         u = Section(Plane((0,0,1),(1,0,1),(0,1,4)), Y); w = Section(Plane((5,0),(5,1),(5,0,1)), Y); v = Section(Plane((0,0.5),(1,0.5),(0,0.5,1)), K)",
    );
    assert_eq!((f.text("a"), f.text("b")), ("8".into(), "4".into()));
    for n in ["q", "r", "t"] {
        assert!(matches!(f.value(n), Value::Conic(_)), "{n}: {:?}", f.value(n));
    }
    assert!(f.defined("u") && f.defined("v") && !f.defined("w"));
    // A plane that touches a body along a face
    let f = Fig::new("k = Cube((0,0),(2,0)); a = Area(Section(xOyPlane, k)); b = Area(Section(Plane((0,0,2),(1,0,2),(0,1,2)), k)); s = Section(Plane((0,0),(0,1),(-1,0,1)), k)");
    assert_eq!((f.text("a"), f.text("b")), ("4".into(), "4".into()));
    assert!(!f.defined("s"));
}

#[test]
fn solutions_keep_their_number() {
    let mut f = Fig::new(
        "A = (-5,0.3); B = (5,0.4); f = Segment(A,B); c = Polygon((-2,-2),(2,-2),(2,2),(-2,2)); P = Intersect(f,c,1); Q = Intersect(f,c,2); \
         K = Cube((-2,-2,-2),(2,-2,-2)); R = Intersect(f,K,1); S = Intersect(f,K,2)",
    );
    let q = point(f.value("Q"));
    assert!(q[0] == 2.0 && point(f.value("P"))[0] == -2.0);
    f.at("A", 0.0, 0.35);
    assert!(!f.defined("P") && !f.defined("R"));
    assert!((point(f.value("Q"))[0] - 2.0).abs() < 1e-12 && (point(f.value("S"))[0] - 2.0).abs() < 1e-12);

    // A line through a turning direction meets a hyperbola in points that move steadily.
    let mut f = Fig::new("h: x^2/4 - y^2 = 1; A = (0.3,0.1); B = (1,1); g = Line(A,B); P = Intersect(g,h,1); Q = Intersect(g,h,2); T = (0.5,0.2); t = Tangent(T,h)");
    let mut old: Option<([f64; 2], [f64; 2])> = None;
    for i in 0..4000 {
        let w = i as f64 * std::f64::consts::TAU / 4000.0;
        f.at("B", 0.3 + w.cos(), 0.1 + w.sin());
        if !f.defined("P") || !f.defined("Q") {
            old = None;
            continue;
        }
        let now = (point(f.value("P")), point(f.value("Q")));
        if let Some(o) = old {
            let d = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
            let size = 1.0 + d(now.0, now.1);
            // Far away a point may leave at one end of the line and come back at the other.
            if size < 50.0 {
                assert!(d(o.0, now.0) + d(o.1, now.1) <= d(o.0, now.1) + d(o.1, now.0) + 0.05, "{i}: {o:?} {now:?}");
            }
        }
        old = Some(now);
    }
}

#[test]
fn special_positions() {
    let mut f = Fig::new(
        "k = Circle((0,0),1); g = Line((0,0),(1,0)); a = Reflect(g,k); c = Circle((1,0),1); b = Reflect(c,k); \
         A = (0,1); f = Line(A,(1,1)); m = Reflect(f,k); M = Point(m)",
    );
    assert_eq!((f.text("a"), f.text("b")), ("y = 0".into(), "2x = 1".into()));
    assert!(matches!(f.value("m"), Value::Conic(_)));
    f.at("A", 0.5, 0.5);
    assert!(matches!(f.value("m"), Value::Line(_)) && f.defined("M"), "{:?}", f.value("m"));
    f.reopen();

    let f = Fig::new("h: x^2/9 - y^2/4 = 1; k: x^2/9 - y^2/4 = 2; s = Arc((0,0),(0,2),(0,0))");
    assert!(f.0.doc.read("Intersect(h,k)").is_err());
    assert!(!f.defined("s"));

    // Points on a body with flat faces, and loci of expressions
    let mut f = Fig::new("K = Cube((0,0),(2,0)); P = Point(K); c = Circle((0,0),2); A = (6,0); Q = Point(c); l = Locus(Midpoint(A,Q), Q)");
    let id = f.id("P");
    f.0.set_value(id, [1.0, 0.7, 5.0], true);
    assert_eq!(f.text("P"), "(1, 0.7, 2)");
    f.0.set_value(id, [9.0, 1.0, 1.0], true);
    assert_eq!(f.text("P"), "(2, 1, 1)");
    let Value::Curve { runs, .. } = f.value("l") else { panic!("{:?}", f.value("l")) };
    assert!(runs[0].iter().all(|p| ((p.x - 3.0).hypot(p.y) - 1.0).abs() < 1e-9));
    f.reopen();

    // Tiny figures have the same tangents as large ones.
    for s in ["1", "0.000001", "1000000"] {
        let f = Fig::new(&format!("s = {s}; k = Circle((0,0), 3*s); P = (5*s, 0); t = Tangent(P,k); d = Distance((0,0), t_1)/s; w = Angle(t_1, t_2)"));
        assert_eq!((f.text("d"), f.text("w")), ("3".into(), "73.74°".into()), "{s}");
    }
}

#[test]
fn equations_a_pupil_types() {
    let mut f = Fig::new("h: xy = 1; k: 2xy = 4; p: y = x(x-2); q: y = x(x-2)^2/4 - x^3/4; A = (3,4); a = x(A) + y(A); m = 2; n: y = m(x+1)");
    assert!(matches!(f.value("h"), Value::Conic(c) if c.kind == ConicKind::Hyperbola));
    assert!(matches!(f.value("k"), Value::Conic(c) if c.kind == ConicKind::Hyperbola));
    assert_eq!(f.text("q"), "x² − x + y = 0");
    assert_eq!((f.text("p"), f.text("a"), f.text("n")), ("x² − 2x − y = 0".into(), "7".into(), "2x − y = −2".into()));
    assert!(f.0.command("xy = 1").is_ok_and(|v| matches!(f.0.doc.value(v[0]), Value::Conic(_))));
    let id = f.id("A");
    assert!(f.0.rename(id, "xy").is_err());

    // Large, far and tiny circles
    for (eq, x, y, r) in [
        ("x^2+y^2 = 1000000^2", 0.0, 0.0, 1e6),
        ("(x-1000000)^2 + y^2 = 4", 1e6, 0.0, 2.0),
        ("(x-10000)^2+(y-10000)^2 = 0.01", 1e4, 1e4, 0.1),
        ("x^2+y^2 = 0.000001^2", 0.0, 0.0, 1e-6),
        ("3x^2+3y^2 - 6x = 9", 1.0, 0.0, 2.0),
        ("(x-0.1)^2+(y-0.3)^2 = 0.0000000001", 0.1, 0.3, 1e-5),
    ] {
        let f = Fig::new(&format!("c: {eq}"));
        let Value::Conic(c) = f.value("c") else { panic!("{eq}") };
        assert!(c.is_circle(), "{eq}");
        assert!((c.c.x - x).abs() <= 1e-9 * (r + x.abs()) && (c.c.y - y).abs() <= 1e-9 * (r + y.abs()), "{eq} {:?}", c.c);
        assert!((c.a - r).abs() < 1e-6 * r, "{eq} {}", c.a);
        f.reopen();
    }
    let f = Fig::new("s: (x-1000)^2 + (y+2000)^2 + z^2 = 0.25; k: (x-5000)^2/9 + (y-1)^2 = 1; l: x + y = 10000000000; g: x + 2y + 3z = 1000000");
    assert!(matches!(f.value("s"), Value::Sphere { r, .. } if (r - 0.5).abs() < 1e-7));
    assert!(matches!(f.value("k"), Value::Conic(c) if (c.a - 3.0).abs() < 1e-6 && (c.b - 1.0).abs() < 1e-6 && (c.c.x - 5000.0).abs() < 1e-6));
    assert!(matches!(f.value("l"), Value::Line(_)) && matches!(f.value("g"), Value::Plane(_)));
    // Two lines, a single point and nothing at all are not curves.
    let mut f = Fig::new("");
    for eq in ["x^2 - y^2 = 0", "(x-0.1)*(y-0.3) = 0", "x^2 + y^2 = 0", "x^2 + y^2 = -1", "x^2 = 4", "x^3 = y^2", "(x-1000)^2 + (y-0.7)^2 = 0", "x = x", "x - x = 1"] {
        assert!(f.0.command(eq).is_err(), "{eq}: {:?}", f.0.values());
    }
    // But this is the graph of a function.
    let v = f.0.command("x^3 = y").unwrap()[0];
    assert!(matches!(f.0.doc.value(v), Value::Function(_)));
}

#[test]
fn equations_are_shown_right() {
    let f = Fig::new(
        "a: y = 1000x; b: y = 300x + 1.3; c: x^2 + y^2/10000 = 1; d: y = 1000x^2; m: y = 1234.567x; f: y = 0.0001x + 1; \
         g: x = 0.004; h: y = 0.123x^2; i: x + y = 1; j: x + 0.001z = 2; k: 4x^2 + 9y^2 = 36",
    );
    for (n, t) in [
        ("a", "1000x − y = 0"), ("b", "3000x − 10y = −13"), ("c", "10000x² + y² = 10000"), ("d", "1000x² − y = 0"), ("m", "1234.57x − y = 0"),
        ("f", "x − 10000y = −10000"), ("h", "x² − 8.13y = 0"), ("i", "x + y = 1"), ("j", "1000x + z = 2000"), ("k", "4x² + 9y² = 36"),
    ] {
        assert_eq!(f.text(n), t, "{n}");
    }
}

#[test]
fn fit_shows_the_drawing() {
    for (cmds, names) in [
        ("A = (0,0); B = (1,0); l: x + y = 40", "A B"),
        ("Q = Polyline((0,0),(4,0),(4,4)); A = (9,1); B = (9,2)", "A B"),
        ("A = (3,3); B = (900,3)", "A B"),
    ] {
        let mut f = Fig::new(cmds);
        f.0.fit(0);
        for n in names.split(' ') {
            let p = point(f.value(n));
            let s = [400.0 + (p[0] - f.0.v2.x) * f.0.v2.scale, 300.0 - (p[1] - f.0.v2.y) * f.0.v2.scale];
            assert!(s[0] > 0.0 && s[0] < 800.0 && s[1] > 0.0 && s[1] < 600.0, "{cmds}: {n} at {s:?}");
        }
    }
}

#[test]
fn sides_of_a_section_can_be_picked() {
    let mut f = Fig::new("k = Cube((0,0,-1),(2,0,-1)); n = Section(xOyPlane, k)");
    let id = f.id("k");
    f.0.style(&[id], r#"{"visible":false}"#, true);
    f.0.set_tool("slope");
    f.click(0, 450.0, 300.0);
    assert!(f.0.save().contains("Slope(Side(n,"), "{}", f.0.save());
    f.reopen();
}

#[test]
fn changes_end_an_unfinished_tool() {
    let mut f = Fig::new("a = 1; A = (1,1)");
    let id = f.id("a");
    f.0.set_tool("segment");
    f.click(0, 200.0, 200.0);
    f.0.set_value(id, [3.0, 0.0, 0.0], true);
    f.0.escape();
    assert_eq!(number(f.value("a")), 3.0);
    f.0.set_tool("segment");
    f.click(0, 200.0, 200.0);
    f.0.style(&[id], r#"{"visible":false}"#, true);
    f.0.escape();
    assert!(!f.0.doc.get(id).unwrap().style.visible);
    assert_eq!(f.0.doc.iter().count(), 2, "{}", f.0.objects());
    f.0.undo();
    f.0.undo();
    assert_eq!(number(f.value("a")), 1.0);

    // Undo while a point is dragged ends the movement.
    f.0.set_tool("move");
    let m = Mods::default();
    f.0.pointer_down(0, 450.0, 250.0, 0, m);
    f.0.pointer_move(0, 500.0, 200.0, true, m);
    assert_eq!(f.text("A"), "(2, 2)");
    f.0.undo();
    f.0.pointer_move(0, 550.0, 200.0, true, m);
    f.0.pointer_up(0, 550.0, 200.0, m);
    assert_eq!(f.text("A"), "(1, 1)");

    // The same name again is no step.
    f.0.forget();
    let id = f.id("A");
    f.0.rename(id, "A").unwrap();
    assert!(!f.0.can_undo());
}

#[test]
fn any_window_size_can_be_drawn() {
    let mut f = Fig::new("A = (0,0); k = Cube((0,0),(2,0)); c = Circle(A,2); l: y = x");
    for (w, h) in [(0.0, 0.0), (1.0, 1.0), (10.0, 300.0), (300.0, 5.0), (24.0, 12.0), (30000.0, 2.0)] {
        for v in [0, 1] {
            f.0.resize(v, w, h);
            f.0.render(v);
            f.0.fit(v);
            f.0.render(v);
            f.0.svg(v);
        }
    }
}
