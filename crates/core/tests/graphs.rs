//! Drawing with graphs of functions: clicking, dragging, zooming, saving.

use geopen_core::engine::{Engine, Mods};
use geopen_core::expr::Scope;
use geopen_core::math::*;
use geopen_core::value::Value;
use geopen_core::view::{Proj, Strokes, label, label_box, sort_hits};

struct Fig(Engine);

impl Fig {
    fn new(cmds: &[&str]) -> Fig {
        let mut e = Engine::new();
        e.resize(0, 800.0, 600.0);
        e.resize(1, 800.0, 600.0);
        for c in cmds {
            e.command(c).unwrap_or_else(|e| panic!("{c}: {e:?}"));
        }
        Fig(e)
    }
    fn id(&self, name: &str) -> u32 {
        self.0.doc.find(name).unwrap_or_else(|| panic!("{name} is missing"))
    }
    fn point(&self, name: &str) -> [f64; 2] {
        match self.0.doc.value(self.id(name)) {
            Value::Point(p) => [p.x, p.y],
            v => panic!("{name} = {v:?}"),
        }
    }
    fn at(&self, x: f64, y: f64) -> [f64; 2] {
        self.0.v2.at(v3(x, y, 0.0))
    }
    fn click(&mut self, x: f64, y: f64) {
        let (s, m) = (self.at(x, y), Mods::default());
        self.0.pointer_move(0, s[0], s[1], false, m);
        self.0.pointer_down(0, s[0], s[1], 0, m);
        self.0.pointer_up(0, s[0], s[1], m);
    }
    fn drag(&mut self, a: [f64; 2], b: [f64; 2], m: Mods) {
        let (a, b) = (self.at(a[0], a[1]), self.at(b[0], b[1]));
        self.0.pointer_down(0, a[0], a[1], 0, m);
        for i in 1..=5 {
            let t = f64::from(i) / 5.0;
            self.0.pointer_move(0, a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, true, m);
        }
        self.0.pointer_up(0, b[0], b[1], m);
    }
    fn last(&self) -> String {
        let (n, _) = self.0.doc.iter().last().unwrap();
        self.0.doc.show_def(n)
    }
    fn under(&self, x: f64, y: f64) -> Vec<String> {
        let mut v = self.0.v2.hits(&self.0.doc, &self.0.set, self.at(x, y), 9.0);
        sort_hits(&mut v);
        v.iter().map(|h| self.0.doc.name(h.id).to_string()).collect()
    }
}
const M: Mods = Mods { shift: false, add: false, alt: false, touch: false };

#[test]
fn letters_become_sliders_and_graphs_get_colours() {
    let mut f = Fig::new(&["f(x) = a x^2 + b", "g(x) = f'(x)", "y = sin(x)", "p(x) = 2"]);
    let names: Vec<_> = f.0.doc.iter().map(|(n, _)| n.name.clone()).collect();
    assert_eq!(names, ["a", "b", "f", "g", "h", "p"]);
    let color = |f: &Fig, n: &str| f.0.doc.get(f.id(n)).unwrap().style.color;
    let all: Vec<u32> = ["f", "g", "h", "p"].iter().map(|n| color(&f, n)).collect();
    assert!((1..4).all(|i| !all[..i].contains(&all[i])), "{all:x?}");
    // Changing the formula keeps the colour; one that is free again is used again.
    f.0.command("g(x) = x^3 + c").unwrap();
    assert_eq!(color(&f, "g"), all[1]);
    f.0.delete(&[f.id("g")]);
    f.0.command("k(x) = x").unwrap();
    assert_eq!(color(&f, "k"), all[1]);
    // Everything in one step
    let n = f.0.doc.len();
    f.0.command("m(x) = u x + v").unwrap();
    assert_eq!(f.0.doc.len(), n + 3);
    f.0.undo();
    assert_eq!(f.0.doc.len(), n);
    // A new formula for an object can bring sliders, too.
    f.0.redefine(f.id("p"), "t x").unwrap();
    assert!(f.0.doc.find("t").is_some());
    assert!(f.0.redefine(f.id("p"), "x + + ").is_err());
}

#[test]
fn points_run_along_a_graph() {
    let mut f = Fig::new(&["f(x) = x^2 / 2"]);
    f.0.set_tool("point");
    f.click(1.0, 0.5);
    assert_eq!((f.last().as_str(), f.point("A")), ("Point(f)", [1.0, 0.5]));
    f.0.set_tool("move");
    // Next to a line of the grid it stays there, elsewhere it takes a short number.
    f.drag([1.0, 0.5], [2.03, 2.0], M);
    assert_eq!(f.point("A"), [2.0, 2.0]);
    f.drag([2.0, 2.0], [-1.71, 1.71 * 1.71 / 2.0], Mods { alt: true, ..M });
    let [x, y] = f.point("A");
    assert!((x + 1.71).abs() < 0.02 && y == x * x / 2.0 && (x * 1000.0).fract() == 0.0, "{x} {y}");
    f.0.undo();
    assert_eq!(f.point("A"), [2.0, 2.0]);
    // Far away from the graph the closest point counts.
    f.drag([2.0, 2.0], [0.0, -3.0], M);
    assert_eq!(f.point("A"), [0.0, 0.0]);
    // The point is where the graph is, whatever happens to the graph.
    f.0.command("f(x) = x^2 + 3").unwrap();
    assert_eq!(f.point("A"), [0.0, 3.0]);
}

#[test]
fn points_do_not_fall_into_holes() {
    let mut f = Fig::new(&["f(x) = (x^2 - 4)/(x - 2)", "A = Point(f)"]);
    f.drag(f.point("A"), [2.0, 4.0], M);
    let [x, y] = f.point("A");
    assert!(x != 2.0 && (x - 2.0).abs() < 1e-3 && (y - 4.0).abs() < 1e-3);
    f.drag([x, y], [1.9, 3.9], M);
    f.0.select(&[f.id("A")]);
    let before = f.point("A")[0];
    for _ in 0..3 {
        f.0.nudge(0, 1.0, 0.0, 0.0);
        assert!(f.point("A")[0].is_finite());
    }
    assert!(before < 2.0 && f.point("A")[0] > 2.0);
    // At the end of the domain
    let mut f = Fig::new(&["f(x) = sqrt(x)", "A = Point(f)"]);
    f.drag(f.point("A"), [-3.0, 0.2], M);
    assert_eq!(f.point("A"), [0.0, 0.0]);
}

#[test]
fn steep_graphs_can_be_followed() {
    let mut f = Fig::new(&["f(x) = tan(x)", "A = Point(f)"]);
    f.drag(f.point("A"), [1.38, 5.2], Mods { alt: true, ..M });
    let [x, y] = f.point("A");
    assert!((x - 1.38).abs() < 0.03 && (y - 5.2).abs() < 0.05, "{x} {y}");
}

#[test]
fn crossings_are_caught() {
    let mut f = Fig::new(&["f(x) = x^2 - 2", "g(x) = x", "h: y = 7"]);
    f.0.set_tool("point");
    f.click(2.0, 2.0);
    assert_eq!(f.last(), "Intersect(f, g, 2)");
    assert_eq!(f.point("A"), [2.0, 2.0]);
    f.click(-3.0, 7.0 - 1e-3);
    assert_eq!((f.last().as_str(), f.point("B")), ("Intersect(f, h, 1)", [-3.0, 7.0]));
    // Endless many: only those that can be seen are counted.
    let mut f = Fig::new(&["f(x) = sin(x)", "g(x) = 0.5"]);
    f.0.set_tool("point");
    f.click(std::f64::consts::PI / 6.0, 0.5);
    let [x, y] = f.point("A");
    assert!((x - std::f64::consts::PI / 6.0).abs() < 1e-15 && y == 0.5, "{x} {y} {}", f.last());
    assert_eq!(f.last(), "Intersect(f, g, -8, 8, 3)");
    // Again the same one
    let n = f.0.doc.len();
    f.click(std::f64::consts::PI / 6.0, 0.5);
    assert_eq!(f.0.doc.len(), n);
    // With an axis
    f.0.set_tool("point");
    f.click(std::f64::consts::PI, 0.0);
    assert_eq!(f.point("B")[1], 0.0);
    assert_eq!(f.last(), "Intersect(xAxis, f, -8, 8, 4)");
    f.0.command("h(x) = 2 - x^2").unwrap();
    f.click(0.05, 2.05);
    assert_eq!((f.last().as_str(), f.point("C")), ("Intersect(yAxis, h, 1)", [0.0, 2.0]));
    // Tools that wait for a line accept an axis, but new points are more important.
    f.0.set_tool("intersect");
    f.click(1.0, 1.0);
    f.click(3.7, 0.0);
    assert_eq!(f.0.doc.iter().filter(|(n, _)| f.0.doc.show_def(n).starts_with("Intersect(xAxis, h")).count(), 2);
    f.0.set_tool("perpendicular");
    f.click(-3.0, 0.0);
    f.click(-4.8, 0.0);
    assert!(f.last().ends_with("xAxis)"), "{}", f.last());
}

#[test]
fn what_is_under_the_pointer() {
    let f = Fig::new(&["f(x) = x^2", "a = Integral(f, 0, 2)", "g(x) = floor(x) - 3", "u = UpperSum(f, -2, 0, 4)"]);
    assert_eq!(f.under(1.0, 1.0)[0], "f");
    assert_eq!(f.under(1.9, 1.0), ["a"]);
    assert_eq!(f.under(1.0, 1.9), Vec::<String>::new());
    assert_eq!(f.under(-1.9, 3.9), ["f", "u"]);
    assert_eq!(f.under(-2.2, 1.0), Vec::<String>::new());
    // Between two steps there is nothing.
    assert_eq!(f.under(1.0, -2.0)[0], "g");
    assert_eq!(f.under(1.0, -2.5), Vec::<String>::new());
}

#[test]
fn axes_have_their_own_scales() {
    let mut f = Fig::new(&["A = (1, 1)", "c = Circle(A, 2)", "h: y = x", "f(x) = x^2"]);
    f.0.set_ratio(0.1);
    let v = f.0.v2;
    assert_eq!((v.scale, v.ratio, v.sy()), (50.0, 0.1, 5.0));
    // Objects are found where they are seen.
    for t in [0.0, 1.0, 2.0, 3.0, 4.0, 5.0f64] {
        assert!(f.under(1.0 + 2.0 * t.cos(), 1.0 + 2.0 * t.sin()).contains(&"c".into()), "{t}");
    }
    assert_eq!(f.under(1.0, -9.0), Vec::<String>::new());
    assert!(f.under(-3.0, -2.0).contains(&"h".into()));
    assert!(f.under(6.0, 36.0).contains(&"f".into()));
    // Points on them follow the pointer.
    for (path, at) in [("c", [3.0, 1.0]), ("h", [5.0, 5.0]), ("f", [6.0, 36.0]), ("f", [7.0, 49.0])] {
        f.0.command(&format!("P = Point({path})")).unwrap();
        f.drag(f.point("P"), at, Mods { alt: true, ..M });
        let ([x, y], [u, w]) = (f.point("P"), at);
        assert!(((x - u) * 50.0).hypot((y - w) * 5.0) < 1.5, "{path}: {x} {y}");
        f.0.delete(&[f.id("P")]);
    }
    // The grid catches free points on both axes.
    f.0.set_tool("point");
    f.click(-4.02, 40.3);
    assert_eq!(f.point("B"), [-4.0, 40.0]);
    // Saved with the drawing
    let file = f.0.save();
    let mut e = Engine::new();
    e.resize(0, 800.0, 600.0);
    e.load(&file).unwrap();
    assert_eq!((e.v2.ratio, e.v2.scale, e.v2.x, e.v2.y), (0.1, 50.0, 0.0, 0.0));
    assert_eq!(e.save(), file);
    // In a smaller window the same part is seen.
    e.resize(0, 400.0, 300.0);
    assert_eq!((e.v2.ratio, e.v2.scale), (0.1, 25.0));
    e.home(0);
    assert_eq!((e.v2.ratio, e.v2.scale), (1.0, 50.0));
}

#[test]
fn an_axis_can_be_stretched() {
    let mut f = Fig::new(&["f(x) = x^4"]);
    let shift = Mods { shift: true, ..M };
    let (from, to) = (f.at(0.0, 4.0), f.at(0.0, 2.0));
    f.drag([0.0, 4.0], [0.0, 2.0], shift);
    assert_eq!((f.0.v2.scale, f.0.v2.sy()), (50.0, 25.0));
    // The number that was grabbed is under the pointer.
    assert!((f.at(0.0, 4.0)[1] - to[1]).abs() < 1e-6, "{from:?}");
    f.drag([3.0, 0.0], [6.0, 0.0], shift);
    assert!((f.0.v2.scale - 100.0).abs() < 1e-9 && (f.0.v2.sy() - 25.0).abs() < 1e-9);
    // Beside the axes shift selects, and without it the drawing moves.
    let v = f.0.v2;
    f.drag([1.0, 5.0], [2.0, 6.0], shift);
    assert_eq!(f.0.v2, v);
    f.drag([1.0, 0.0], [2.0, 0.0], M);
    assert_eq!((f.0.v2.scale, f.0.v2.ratio), (v.scale, v.ratio));
    assert!(f.0.v2.x != v.x);
    f.0.set_ratio(1.0);
    assert_eq!(f.0.v2.ratio, 1.0);
}

#[test]
fn fit_shows_what_matters() {
    for (cmds, inside) in [
        (&["f(x) = x^3 - 12x + 100"][..], &[[-2.0, 116.0], [2.0, 84.0]][..]),
        (&["f(x) = x^2 - 6x + 5"], &[[1.0, 0.0], [5.0, 0.0], [3.0, -4.0], [0.0, 0.0]]),
        (&["f(x) = 1/(x - 20)"], &[[20.0, 0.0]]),
        (&["f(x) = x^2", "A = (30, 2)"], &[[0.0, 0.0], [30.0, 2.0]]),
        (&["f(x) = sin(x)"], &[[3.0, 1.0], [-3.0, -1.0]]),
        (&["f(x) = 5000 - 20x"], &[[250.0, 0.0]]),
        (&["f(x) = 0.001 x^2 - 0.001"], &[[1.0, 0.0], [-1.0, 0.0], [0.0, -0.001]]),
        (&["f(x) = 1/x + 4", "Integral(f, 1, 3)"], &[[1.0, 5.0], [1.0, 0.0], [3.0, 4.3]]),
        (&["f(x) = 1/sqrt(x)", "Integral(f, 0, 1)"], &[[0.0, 0.0], [1.0, 1.0], [0.1, 3.0]]),
        (&["f(x) = x^2, 6 <= x <= 8"], &[[6.0, 36.0], [8.0, 64.0]]),
        (&["f(x) = sqrt(x - 3)"], &[[3.0, 0.0]]),
        (&["f(x) = 4 - x", "UpperSum(f, -4, 3, 7)"], &[[-4.0, 8.0], [3.0, 0.0]]),
    ] {
        let mut f = Fig::new(cmds);
        f.0.fit(0);
        for p in inside {
            let [x, y] = f.at(p[0], p[1]);
            assert!((0.0..=800.0).contains(&x) && (0.0..=600.0).contains(&y), "{cmds:?} {p:?} {x} {y} {:?}", f.0.v2);
        }
        // Not only a line along an axis or an upright one
        let id = f.0.doc.iter().next().unwrap().0.id;
        let Value::Function(g) = f.0.doc.value(id) else { panic!() };
        let plot = g.plot(&f.0.v2.frame().unwrap());
        let y: Vec<f64> = plot.runs.iter().flatten().map(|p| f.at(p.0, p.1)[1].clamp(0.0, 600.0)).collect();
        let (lo, hi) = y.iter().fold((f64::MAX, f64::MIN), |m, &v| (m.0.min(v), m.1.max(v)));
        assert!(hi - lo > 60.0, "{cmds:?} {lo} {hi}");
    }
    // Equal scales as long as they show enough
    for (cmds, same) in [
        (&["f(x) = x^4 - 5x^2 + 4"][..], true),
        (&["f(x) = x^3 / 6 - 1.5x", "g(x) = f'(x)"], true),
        (&["a = 1", "f(x) = 4 - x^2", "g(x) = a x", "s = Area(f, g)"], true),
        (&["f(x) = x^10"], true),
        (&["f(x) = tan(x)"], true),
        (&["f(x) = 5"], true),
        (&["f(x) = x^2 + 8"], true),
        (&["f(x) = 1000x^2"], false),
        (&["f(x) = 100 sin(x)"], false),
        (&["f(x) = x^3 - 100x"], false),
        (&["f(x) = x^2 / 1000"], false),
        (&["f(x) = x^2", "g(x) = 100"], false),
    ] {
        let mut f = Fig::new(cmds);
        f.0.fit(0);
        assert_eq!(f.0.v2.ratio == 1.0, same, "{cmds:?} {}", f.0.v2.ratio);
    }
    // In space
    let mut f = Fig::new(&["f(x) = sin(20x), 2 < x < 4"]);
    f.0.fit(1);
    for p in [v3(2.0, -1.0, 0.0), v3(2.0, 1.0, 0.0), v3(4.0, -1.0, 0.0), v3(4.0, 1.0, 0.0)] {
        let [x, y] = f.0.v3.at(p);
        assert!((0.0..=800.0).contains(&x) && (0.0..=600.0).contains(&y), "{p:?} {x} {y}");
    }
    // Circles stay round.
    let mut f = Fig::new(&["f(x) = 1000x^2", "c = Circle((0,0), 2)"]);
    f.0.fit(0);
    assert_eq!(f.0.v2.ratio, 1.0);
}

#[test]
fn files_with_functions_open_again() {
    let f = Fig::new(&[
        "f(x) = a x^3 - x, -2 <= x < 3", "g(t) = f'(t)", "R = Root(f)", "E = Extremum(sin(x), 0, 7)", "s = Asymptote(1/(x^2 - 1))",
        "A = Point(f)", "t = Tangent(A, f)", "i = Integral(f, 0, 1)", "u = UpperSum(f, 0, 1, 5)", "I = Intersect(f, g)", "k = Area(f, 0, 1)",
        "h(x) = If(x < 0, -x, x < 2, x, 2)", "v = f(2) + 2i", "T = Tangent(1, f)",
    ]);
    let file = f.0.save();
    let mut e = Engine::new();
    e.resize(0, 800.0, 600.0);
    e.resize(1, 800.0, 600.0);
    e.load(&file).unwrap_or_else(|e| panic!("{e:?}\n{file}"));
    assert_eq!(e.values(), f.0.values());
    assert_eq!(e.save(), file);
    assert_eq!(e.objects(), f.0.objects());
}

#[test]
fn graphs_leave_traces() {
    let mut f = Fig::new(&["f(x) = a x^2"]);
    f.0.style(&[f.id("f")], "{\"trace\":true}", true);
    let (a, n) = (f.id("a"), f.0.render(0).ops.len());
    for i in 0..150 {
        f.0.set_value(a, [f64::from(i) * 0.1, 0.0, 0.0], false);
    }
    let m = f.0.render(0).ops.len();
    assert!(m > 20 * n / 10 && f.0.render(1).ops.len() > n);
    f.0.clear_traces();
    assert!(f.0.render(0).ops.len() < m / 2);
}

#[test]
fn relations_with_graphs() {
    let f = Fig::new(&["f(x) = x^2", "A = (1, 1)", "B = (1, 2)", "g(x) = x^2", "t = Tangent(1, f)", "C = Point(f)"]);
    let say = |a: &str, b: &str| f.0.relations(&[f.id(a), f.id(b)]);
    assert!(say("A", "f").contains("\"key\":\"on\""), "{}", say("A", "f"));
    assert!(say("f", "C").contains("\"always\":true"), "{}", say("f", "C"));
    assert!(!say("B", "f").contains("\"now\":true"));
    let _ = (say("f", "g"), say("f", "t"));
}

#[test]
fn tools_for_functions() {
    let mut f = Fig::new(&["f(x) = x^3 - 3x", "g(x) = sin(x)", "h(x) = x"]);
    let names = |f: &Fig, from: usize| f.0.doc.iter().skip(from).map(|(n, _)| f.0.doc.show_def(n)).collect::<Vec<_>>();
    f.0.set_tool("root");
    f.click(-1.0, 2.0);
    assert_eq!(names(&f, 3), ["Root(f, 1)", "Root(f, 2)", "Root(f, 3)"]);
    assert!((f.point("A")[0] + 3f64.sqrt()).abs() < 1e-15);
    // Endless many: what can be seen, and a word about it
    f.click(1.5, 1.5f64.sin());
    assert_eq!(names(&f, 6), (1..=5).map(|i| format!("Root(g, -8, 8, {i})")).collect::<Vec<_>>());
    assert!(f.0.state().contains("\"notice\":\"ranged|−8 … 8\""), "{}", f.0.state());
    // One step
    f.0.undo();
    assert_eq!(f.0.doc.len(), 6);
    f.0.set_tool("derivative");
    f.click(-1.0, 2.0);
    assert_eq!(f.last(), "f'(x)");
    // The limits slide on the axis.
    f.0.set_tool("integral");
    f.click(-2.2, (-2.2f64).sin());
    f.click(1.02, 0.3);
    f.click(2.98, -1.0);
    assert!(f.last().starts_with("Integral(g, x("), "{}", f.last());
    let (i, limit) = (f.0.doc.iter().last().unwrap().0.id, f.0.doc.iter().nth(f.0.doc.len() - 3).unwrap().0.name.clone());
    assert!((f.0.numbers(i).unwrap()[0] - (1f64.cos() - 3f64.cos())).abs() < 1e-13);
    assert_eq!(f.point(&limit), [1.0, 0.0]);
    f.0.set_tool("move");
    f.drag([1.0, 0.0], [0.0, 2.0], M);
    assert!((f.0.numbers(i).unwrap()[0] - (1.0 - 3f64.cos())).abs() < 1e-13);
    // A tangent at a point of the graph
    f.0.set_tool("tangent");
    f.click(-3.5, (-3.5f64).sin());
    f.click(-4.0, (-4.0f64).sin());
    assert_eq!(f.0.doc.iter().filter(|(n, _)| f.0.doc.show_def(n).starts_with("Tangent(")).count(), 1);
    // The area between two graphs, and one that is not there
    f.0.set_tool("areaBetween");
    f.click(-1.0, 2.0);
    f.click(-3.0, -3.0);
    assert_eq!(f.last(), "Area(f, h)");
    assert_eq!(f.0.numbers(f.0.doc.iter().last().unwrap().0.id), Some(vec![8.0]));
    let n = f.0.doc.len();
    f.0.command("w(x) = x + 5").unwrap();
    f.click(-3.0, -3.0);
    f.click(-3.0, 2.0);
    // It is there as soon as the graphs meet.
    assert_eq!(f.0.doc.len(), n + 2);
    assert!(f.0.state().contains("\"notice\":\"undefined|"), "{}", f.0.state());
}

/// `y = x^2` is a parabola and `y = 2x + 1` a line, but both are functions, too.
#[test]
fn lines_and_parabolas_are_functions() {
    let mut f = Fig::new(&["c: y = x^2", "d: y = 2x + 1", "q: y^2 = x"]);
    assert_eq!([f.0.at(f.id("c"), 3.0), f.0.at(f.id("d"), 3.0), f.0.at(f.id("q"), 4.0)], [Some(9.0), Some(7.0), None]);
    f.0.set_tool("derivative");
    f.click(2.0, 4.0);
    assert_eq!(f.last(), "c'(x)");
    assert_eq!(f.0.at(f.0.doc.iter().last().unwrap().0.id, 3.0), Some(6.0));
    // Nobody can take the name that the derivative is written with.
    let c = f.id("c");
    assert_eq!(f.0.command("c' = 3").map_err(|e| e.key), Err("taken"));
    f.0.command("k' = (1, 1)").unwrap();
    assert_eq!(f.0.rename(c, "k").map_err(|e| e.key), Err("taken"));
    f.0.rename(c, "m").unwrap();
    assert_eq!(f.last(), "(1, 1)");
    // The image of a line has this name already.
    f.0.command("d' = Reflect(d, xAxis)").unwrap();
    f.0.command("v = d'(2)").unwrap();
    assert_eq!(f.0.numbers(f.id("v")), Some(vec![-5.0]));
    f.0.set_tool("derivative");
    let n = f.0.doc.len();
    f.click(-3.0, -5.0);
    assert_eq!(f.0.doc.len(), n + 2);
    assert_eq!(f.0.at(f.0.doc.iter().last().unwrap().0.id, 7.0), Some(2.0));
    f.0.undo();
    assert_eq!(f.0.doc.len(), n);
    // This one is no function.
    f.click(4.0, 2.0);
    assert!(f.0.state().contains("\"notice\":\"graph|q\""), "{}", f.0.state());
    let t = f.0.table(&[f.id("m"), f.id("d"), f.id("q")], "0,5", "1", "0,5").unwrap();
    assert!(t.contains("[\"0.25\",\"1\"]") && t.contains("[\"2\",\"3\"]") && t.contains("[null,null]"), "{t}");
    assert_eq!(f.0.table(&[f.id("m")], "0", "1", "0").map_err(|e| e.key), Err("step"));
    let s = f.0.save();
    let mut g = Engine::new();
    g.load(&s).unwrap();
    assert_eq!((g.save(), g.values()), (s, f.0.values()));
}

/// A point that is dragged to the top of a circle is there, and the tangent is level.
#[test]
fn points_on_paths_get_round_places() {
    for (path, to, want) in [("Circle((3, 3), 2)", [3.0000003, 5.0000001], [3.0, 5.0]), ("Circle((0.13, 0.27), 2)", [-1.8699, 0.2702], [-1.87, 0.27]), ("y = x/2", [2.003, 0.999], [2.0, 1.0])] {
        let mut f = Fig::new(&[&format!("c: {path}"), "P = Point(c)", "t = Tangent(P, c)"][..if path.starts_with('y') { 2 } else { 3 }]);
        let p = f.point("P");
        f.0.set_tool("move");
        f.drag(p, to, M);
        let q = f.point("P");
        assert!((q[0] - want[0]).hypot(q[1] - want[1]) < 1e-14, "{path} {q:?}");
    }
}

#[test]
fn labels_of_graphs_and_areas_keep_apart() {
    for lines in [
        &["f(x) = x^2/4", "Integral(f, 0, 2)", "LowerSum(f, 0, 2, 4)", "UpperSum(f, 0, 2, 4)", "TrapezoidalSum(f, 0, 2, 4)"][..],
        &["f(x) = sin(x)", "g(x) = sin(x) + 0.1", "h(x) = sin(x) + 0.2", "p(x) = sin(x) - 0.1"],
        &["f(x) = x^2", "g(x) = 1.01x^2", "h(x) = 1.02x^2"],
        &["f(x) = x^2", "g(x) = 2 - x^2", "Area(f, g)", "Intersect(f, g)", "A_1 = (0, 1)"],
    ] {
        let mut f = Fig::new(lines);
        let shown: Vec<_> = f.0.doc.iter().map(|(n, _)| n.id).collect();
        f.0.style(&shown, "{\"label\":\"both\"}", true);
        let (pr, doc, set) = (&f.0.v2, &f.0.doc, &f.0.set);
        let shown: Vec<_> = doc.iter().collect();
        let st = Strokes::new(pr, &[], shown.iter().copied()).spread(pr, doc, set, &shown);
        let tags = shown.iter().filter(|(_, v)| matches!(v, Value::Function(_) | Value::Area(_))).filter_map(|(n, v)| label(pr, doc, set, n, v, &st));
        let boxes: Vec<_> = tags.map(|t| label_box(t.at, t.anchor, &t.text, f64::from(set.font))).collect();
        assert!(boxes.len() >= 3, "{lines:?}");
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[..i] {
                assert!(!(a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]), "{lines:?} {a:?} {b:?}");
            }
        }
    }
}

#[test]
fn sums_ask_for_the_number_of_bars() {
    let mut f = Fig::new(&["f(x) = x^2 / 4"]);
    f.0.set_tool("upperSum");
    for (x, y) in [(3.0, 2.25), (0.0, 0.1), (2.0, 0.1)] {
        f.click(x, y);
    }
    assert!(f.0.state().contains("\"ask\":\"number\",\"default\":\"8\""), "{}", f.0.state());
    for (n, key) in [("0", "bars"), ("2.5", "bars"), ("0,5", "bars"), ("-4", "bars"), ("100000", "bars"), ("A", "type"), ("4 4 (", "syntax")] {
        assert_eq!(f.0.answer(n).map_err(|e| e.key), Err(key), "{n}");
    }
    f.0.answer("4").unwrap();
    assert_eq!(f.last(), "UpperSum(f, x(A), x(B), 4)");
    assert_eq!(f.0.numbers(f.0.doc.iter().last().unwrap().0.id), Some(vec![0.9375]));
}

#[test]
fn a_table_of_values() {
    let f = Fig::new(&["f(x) = 1/x", "g(t) = sqrt(t)", "a = 2", "h(x) = sin(x) / a"]);
    let ids = [f.id("f"), f.id("g"), f.id("a")];
    assert_eq!(
        f.0.table(&ids, "-1", "1", "0.5").unwrap(),
        "{\"x\":[\"−1\",\"−0.5\",\"0\",\"0.5\",\"1\"],\"columns\":[{\"id\":10,\"name\":\"f(x)\",\"values\":[\"−1\",\"−2\",null,\"2\",\"1\"]},\
         {\"id\":11,\"name\":\"g(t)\",\"values\":[null,null,\"0\",\"0.71\",\"1\"]}]}".replace("\"id\":10", &format!("\"id\":{}", ids[0])).replace("\"id\":11", &format!("\"id\":{}", ids[1])));
    // Terms as limits, and steps that a machine cannot write down
    let t = f.0.table(&[f.id("h")], "0", "2 pi", "pi / 2").unwrap();
    assert!(t.contains("[\"0\",\"0.5\",\"0\",\"−0.5\",\"0\"]"), "{t}");
    let t = f.0.table(&[f.id("f")], "0", "1", "0.1").unwrap();
    assert!(t.contains("\"0.3\",\"0.4\"") && t.contains("\"1\"]"), "{t}");
    assert_eq!(f.0.table(&ids, "1", "-1", "0.5"), f.0.table(&ids, "-1", "1", "0.5"));
    for (a, b, c) in [("0", "1", "0"), ("0", "1", "-1"), ("0", "1", "0.0001"), ("0", "1", "x"), ("", "1", "1"), ("0", "1/0", "1")] {
        assert!(f.0.table(&ids, a, b, c).is_err(), "{a} {b} {c}");
    }
    assert_eq!((f.0.at(f.id("f"), 4.0), f.0.at(f.id("f"), 0.0), f.0.at(f.id("a"), 0.0)), (Some(0.25), None, None));
}

#[test]
fn texts_tell_what_is_not_certain() {
    let f = Fig::new(&["f(x) = a x^2 - 1", "i = Integral(exp(-x^2), 0, 1)", "g(x) = f'(x)"]);
    let all = f.0.objects();
    assert!(all.contains("\"var\":\"x\",\"plain\":false") && all.contains("\"plain\":true") && all.contains("\"area\":true"), "{all}");
    assert!(f.0.values().contains("\"0.75\""));
    let mut f = f;
    f.0.style(&[f.id("f")], "{\"label\":\"both\"}", true);
    assert!(f.0.svg(0).contains("f(x) = x² − 1"));
    // No proof is found for a function that is hardly ever smooth.
    f.0.command("w = Integral(floor(100000 sin(x)), 0, 1)").unwrap();
    let w = f.id("w");
    if f.0.doc.in_doubt(w) && f.0.doc.value(w).is_defined() {
        assert!(f.0.values().contains("≈ ") && f.0.svg(0).contains("w ≈ "));
    }
}

#[test]
fn formulas_like_in_a_book() {
    let f = Fig::new(&["a = 2", "b = -1", "c_1 = 3", "A = (1, 2)"]);
    let mut f = f;
    for (src, want) in [
        ("a x^2 + b x + c_1", "ax² + bx + c_1"),
        ("2a x - b", "2ax − b"),
        ("-a x^3", "−ax³"),
        ("a sin(b x)", "a·sin(bx)"),
        ("c_1 x + 3x", "c_1·x + 3x"),
        ("x(A) x / a", "x(A)·x/a"),
        ("a^2 x e^(b x)", "a²·x·e^(bx)"),
        ("a x b", "ax·b"),
        ("(x - a)(x - b)", "(x − a)(x − b)"),
    ] {
        let ids = f.0.command(&format!("q(x) = {src}")).unwrap();
        assert_eq!(f.0.doc.formula(f.0.doc.get(ids[0]).unwrap()), want);
        assert!(f.0.objects().contains(&format!("\"formula\":\"{want}\"")));
        f.0.undo();
    }
}
