//! Algebra as somebody uses it: commands are typed, objects change, files are saved and loaded.

use geopen_core::doc::Doc;
use geopen_core::engine::Engine;
use geopen_core::json::Json;
use geopen_core::ops::Kind;
use geopen_core::show;

fn run(d: &mut Doc, src: &str) {
    if let Err(e) = d.define_with_sliders(src, None) {
        panic!("{src}: {} {}", e.key, e.detail);
    }
}
fn doc(lines: &[&str]) -> Doc {
    let mut d = Doc::new();
    lines.iter().for_each(|l| run(&mut d, l));
    d
}
fn value(d: &Doc, name: &str) -> String {
    let id = d.find(name).unwrap_or_else(|| panic!("no {name}"));
    let v = show::value(d.value(id), 2);
    if d.in_doubt(id) { format!("≈ {v}") } else { v }
}
fn def(d: &Doc, name: &str) -> String {
    d.show_def(d.get(d.find(name).unwrap()).unwrap())
}
fn exact(d: &Doc, name: &str) -> String {
    d.exact_text(d.find(name).unwrap_or_else(|| panic!("no {name}"))).unwrap_or("-".into())
}
fn again(d: &Doc) -> Doc {
    let mut s = String::new();
    d.write_objects(&mut s);
    let Some(Json::Arr(list)) = Json::parse(&s) else { panic!("{s}") };
    Doc::read_objects(&list).unwrap_or_else(|e| panic!("{} {}\n{s}", e.key, e.detail))
}
fn key(d: &mut Doc, src: &str) -> String {
    let n = d.len();
    let e = d.define_with_sliders(src, None).err().unwrap_or_else(|| panic!("{src} was read"));
    assert_eq!(d.len(), n, "{src} has left something");
    e.key.to_string()
}

#[test]
fn it_is_said_why_there_is_no_answer() {
    let mut d = Doc::new();
    assert_eq!(key(&mut d, "Integral(e^(x^2))"), "nointegral");
    assert_eq!(key(&mut d, "Solve(x^x = 1/4)"), "unsolved");
    assert_eq!(key(&mut d, "Solve(x sin(x) = 1)"), "range");
    assert_eq!(key(&mut d, "Solve(a b = 1)"), "which");
    assert_eq!(key(&mut d, "Derivative(a t^2)"), "which");
    assert_eq!(key(&mut d, "f(x) = Integral(e^(x^2)) + 1"), "nointegral");
    // The numbers of the machine cannot tell these from 0, but algebra can.
    assert_eq!(key(&mut d, "Root(sin(x)^2 + cos(x)^2 - 1, -5, 5)"), "flat");
    assert_eq!(key(&mut d, "Root(x x + e^x - x^2, -50, 50)"), "unproven");
    // Nothing is wrong with a formula that has no value.
    run(&mut d, "s = Simplify(1/0)");
    assert_eq!(value(&d, "s"), "?");
}

#[test]
fn letters_stay_letters() {
    let mut d = doc(&["E = Expand((a + b)^2)"]);
    assert_eq!(value(&d, "E"), "a² + 2ab + b²");
    // A slider that comes later does not change the formula, also not after loading.
    run(&mut d, "a = 3");
    assert_eq!(value(&d, "E"), "a² + 2ab + b²");
    assert_eq!(value(&again(&d), "E"), "a² + 2ab + b²");
    // But in a new formula it has its value.
    run(&mut d, "F = Expand((a + b)^2)");
    assert_eq!(value(&d, "F"), "b² + 6b + 9");
    assert_eq!(value(&again(&d), "F"), "b² + 6b + 9");
    // The same text once more changes nothing.
    let e = d.find("E").unwrap();
    d.redefine(e, "Expand((a + b)^2)").unwrap();
    assert_eq!(value(&d, "E"), "a² + 2ab + b²");
    d.redefine(e, "Expand((a + b)^3)").unwrap();
    assert_eq!(value(&d, "E"), "b³ + 9b² + 27b + 27");
}

#[test]
fn a_new_name_cannot_mix_letters_up() {
    let mut d = doc(&["s = 3", "E = Expand((s + b)^2)"]);
    let s = d.find("s").unwrap();
    assert!(d.rename(s, "b").is_err());
    d.rename(s, "t").unwrap();
    assert_eq!(def(&d, "E"), "Expand((t + b)^2)");
    assert_eq!(value(&d, "E"), "b² + 6b + 9");
    // A number in front of a formula with a letter of the same name
    let mut d = doc(&["s = 3", "G = Expand((a + b)^2)"]);
    let s = d.find("s").unwrap();
    d.rename(s, "b").unwrap();
    assert_eq!(value(&again(&d), "G"), "a² + 2ab + b²");
    assert_eq!(value(&again(&again(&d)), "G"), "a² + 2ab + b²");
}

#[test]
fn solve_is_written_with_one_sign() {
    let d = doc(&["S = Solve(x^2 == 4)", "T = Solve({x + y = 3, x - y = 1}, {x, y})", "U = Solve(x^2 < 4 && x != 1)"]);
    assert_eq!(def(&d, "S"), "Solve(x^2 = 4)");
    assert_eq!(def(&d, "T"), "Solve(x + y = 3, x - y = 1, x, y)");
    assert_eq!(value(&d, "T"), "x = 2 ∧ y = 1");
    let e = again(&d);
    for n in ["S", "T", "U"] {
        assert_eq!(value(&d, n), value(&e, n));
        assert_eq!(def(&d, n), def(&e, n));
    }
}

#[test]
fn formulas_go_on() {
    let mut d = doc(&["E = Expand((a + b)^2)", "F = E - a^2", "G = x E", "f(x) = x^3 - 3x", "g(x) = Derivative(f)", "h(x) = Integral(g) + 1", "R = Solve(g(x) = 0)"]);
    assert_eq!(value(&d, "F"), "b(2a + b)");
    assert_eq!(value(&d, "g"), "3x² − 3");
    assert_eq!(value(&d, "h"), "x³ − 3x + 1");
    assert_eq!(value(&d, "R"), "x = −1 ∨ x = 1");
    let f = d.find("f").unwrap();
    d.redefine(f, "x^3 - 6x").unwrap();
    assert_eq!(value(&d, "g"), "3x² − 6");
    assert_eq!(value(&d, "R"), "x = −√2 ∨ x = √2");
    assert_eq!(d.get(d.find("g").unwrap()).unwrap().kind, Kind::Function);
}

#[test]
fn exact_values() {
    let d = doc(&[
        "f(x) = x^2 - 2", "A = Root(f, 1)", "B = Root(f, 2)", "p = 1/3 + 1/4", "q = sqrt(12)", "r = 0.25 + 0.5", "s = Integral(x^2, 0, 1)", "t = Integral(1/x, 1, 2)",
        "h(x) = x^3 - x", "E = Extremum(h, 1)", "W = InflectionPoint(h, 1)", "d(x) = f'(x) + 1", "a = 3", "da(x) = a f'(x)", "g(x) = x", "M = Intersect(f, g, 1)", "u = Integral(e^(-x^2), 0, 1)",
        "n = Simplify(sqrt(8))", "P = (1, 1)", "O = (0, 0)", "l = Distance(P, O)", "w = sin(pi/3)", "k(x) = sin(x) - 1/2", "Z = Root(k, 0, 1, 1)",
        "S = Area(f, g)", "T = Area(k, 0, pi)", "U = Area(f, 0, 2)", "v = Integral(k, 0, pi)", "y1 = sqrt(2)", "y2 = 2/3", "y3 = Integral(1/(1+x^2), 0, 1)", "y4 = Integral(ln(x), 0, 1)", "y5 = Integral(1/x^2, 1, 2)", "y6 = f(sqrt(3))", "y7=f(1/3)",
        "j(x) = 1/sqrt(x)", "y8 = j'(1/3)",
    ]);
    let all: Vec<String> = ["A", "B", "p", "q", "r", "s", "t", "E", "W", "M", "u", "n", "l", "w", "Z", "S", "T", "U", "v", "y1", "y2", "y3", "y4", "y5", "y6", "y7", "y8", "d", "da"].iter().map(|n| format!("{n} {} {}", value(&d, n), exact(&d, n))).collect();
    assert_eq!(all, [
        "A (−1.41, 0) (−√2, 0)", "B (1.41, 0) (√2, 0)", "p 0.58 7/12", "q 3.46 2√3", "r 0.75 -", "s 0.33 1/3", "t 0.69 ln(2)",
        "E (−0.58, 0.38) (−√3/3, 2√3/9)", "W (0, 0) -", "M (−1, −1) -", "u 0.75 -", "n 2.83 2√2", "l 1.41 -", "w 0.87 √3/2", "Z (0.52, 0) (π/6, 0)",
        "S 4.5 -", "T 0.94 2√3 − π/6 − 2", "U 2.44 (8√2 − 4)/3", "v 0.43 2 − π/2", "y1 1.41 -", "y2 0.67 -", "y3 0.79 π/4", "y4 −1 -", "y5 0.5 -",
        "y6 1 -", "y7 −1.89 −17/9", "y8 −2.6 −3√3/2", "d f′(x) + 1 2x + 1", "da 3f′(x) 6x",
    ]);
}

#[test]
fn another_way_to_write_a_function_has_no_graph_of_its_own() {
    let mut e = Engine::new();
    for c in ["f(x) = (x + 1)^2", "g(x) = Expand(f)", "h(x) = Factor(f(x))", "k(x) = Derivative(f)", "m(x) = Expand((x + 2)^2)", "n(x) = Expand(f + 1)"] {
        e.command(c).unwrap_or_else(|e| panic!("{c}: {e:?}"));
    }
    let seen: Vec<bool> = e.doc.iter().map(|(n, _)| n.style.visible).collect();
    assert_eq!(seen, [true, false, false, true, true, true]);
}

#[test]
fn a_condition_can_stand_behind_no_solution() {
    let d = doc(&["S = Solve(a x = 1, x)", "T = Solve(0 x = a, x)", "f(x) = |x| + x", "U = Solve(f(x) = 0)"]);
    assert_eq!(value(&d, "S"), "x = 1/a, a ≠ 0");
    assert_eq!(value(&d, "T"), "∅, a ≠ 0");
    assert_eq!(value(&d, "U"), "x ≤ 0");
}

#[test]
fn exponents_can_be_whole_without_looking_so() {
    let d = doc(&[
        "f(x) = x^(ln(8)/ln(2))", "a = f(-3)", "g(x) = x^(pi - 1 - (pi - 3))", "b = g(-3)", "h(x) = x^(3 + pi*10^(-16))", "c = h(-3)",
        // It is 1, but that is not found, so it is not claimed that there is no value.
        "k(x) = x^(cos(pi/7) - cos(2pi/7) + cos(3pi/7) + 1/2)", "e1 = k(-3)", "m(x) = 2^(-x^x)*2^(x^x)", "e2 = m(10)",
    ]);
    let all: Vec<_> = ["a", "b", "c", "e1", "e2"].iter().map(|n| (value(&d, n), d.in_doubt(d.find(n).unwrap()))).collect();
    assert_eq!(all, [("−27".into(), false), ("9".into(), false), ("?".into(), false), ("?".into(), true), ("?".into(), true)]);
}
