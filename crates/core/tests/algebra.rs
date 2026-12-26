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

/// Every object with its value and its exact value
fn list(d: &Doc) -> Vec<String> {
    let doubt = |id| if d.in_doubt(id) { "≈ " } else { "" };
    d.iter().filter(|(n, _)| n.id >= 4).map(|(n, v)| {
        let exact = d.exact_text(n.id).map_or(String::new(), |t| format!("   = {t}"));
        let v = if v.is_defined() { None } else { d.limit_text(n.op, &n.args) }.unwrap_or_else(|| show::value(v, 5));
        format!("{}: {}   →  {}{v}{exact}", n.name, d.show_def(n), doubt(n.id))
    }).collect()
}
fn parsed(json: &str) -> Result<Doc, String> {
    let Some(Json::Arr(list)) = Json::parse(json) else { panic!("{json}") };
    Doc::read_objects(&list).map_err(|e| format!("error {} {}", e.key, e.detail))
}

/// Constructions that somebody has looked at. An empty line begins a new one. A line is typed, or one of these:
/// `name := text` types a new text for an object, `rename a b`, `copy name` (with everything that it needs), `load`
/// with a file, `save` writes and reads everything again, `all` lists the objects. With WRITE, the file is written
/// again, to look at what has changed.
#[test]
fn constructions() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/algebra.txt");
    let old = std::fs::read_to_string(path).unwrap();
    let mut out = String::new();
    let mut d = Doc::new();
    let error = |e: geopen_core::expr::Error| format!("error {} {}", e.key, e.detail.replace('\u{1f}', ", as in "));
    for l in old.lines().filter(|l| !l.starts_with(' ')) {
        let before: Vec<_> = d.iter().map(|(n, _)| n.id).collect();
        let named = |d: &Doc, n: &str| d.find(n).unwrap_or_else(|| panic!("{l}: no {n}"));
        let answer: Vec<String> = match l.split(' ').collect::<Vec<_>>()[..] {
            [""] => {
                d = Doc::new();
                vec![]
            }
            ["all"] => list(&d),
            ["rename", a, b] => {
                let id = named(&d, a);
                d.rename(id, b).map_or_else(|e| vec![error(e)], |_| vec![])
            }
            ["copy", a] => {
                let all = d.closure(&[named(&d, a)]);
                let mut s = String::new();
                d.write_some(&mut s, |i| all.contains(&i));
                let copy = parsed(&s).unwrap_or_else(|e| panic!("{l}: {e}"));
                d.insert(&copy, geopen_core::math::v3(0.0, 0.0, 0.0));
                let n = list(&d).len() - (d.iter().count() - before.len());
                list(&d).split_off(n)
            }
            ["save"] => {
                let was = list(&d);
                let mut s = String::new();
                d.write_objects(&mut s);
                match parsed(&s) {
                    Err(e) => vec![e],
                    Ok(o) => {
                        d = o;
                        let now = list(&d);
                        if now == was { vec!["the same".into()] } else { now }
                    }
                }
            }
            ["load", ..] => match parsed(&l[5..]) {
                Err(e) => vec![e],
                Ok(o) => {
                    d = o;
                    list(&d)
                }
            },
            [a, ":=", ..] => {
                let id = named(&d, a);
                match d.define_with_sliders(l.split_once(" := ").unwrap().1, Some(id)) {
                    Err(e) => vec![error(e)],
                    Ok(_) => list(&d).into_iter().filter(|t| t.starts_with(&format!("{a}: "))).collect(),
                }
            }
            _ => match d.define_with_sliders(l, None) {
                Err(e) => vec![error(e)],
                Ok(_) => {
                    let new: Vec<String> = d.iter().filter(|(n, _)| !before.contains(&n.id)).map(|(n, _)| n.name.clone()).collect();
                    let changed = |t: &String| {
                        let n = t.split(':').next().unwrap();
                        new.iter().any(|w| w == n) || new.is_empty() && l.starts_with(n)
                    };
                    list(&d).into_iter().filter(changed).collect()
                }
            },
        };
        out += &format!("{l}\n");
        answer.iter().for_each(|a| out += &format!("    {a}\n"));
    }
    if std::env::var("WRITE").is_ok() {
        std::fs::write(path, &out).unwrap();
    }
    let bad: Vec<String> = out.lines().zip(old.lines()).filter(|(a, b)| a != b).map(|(a, b)| format!("{a}\n      and not\n{b}")).collect();
    assert!(bad.is_empty() && out.lines().count() == old.lines().count(), "{} lines are different:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}

/// asinh(x) is not a·sinh(x), and nobody sees that it was read in this way.
#[test]
fn functions_of_other_programs() {
    let first = |t: &str| {
        let mut d = Doc::new();
        d.define_with_sliders(t, None).map(|_| list(&d).pop().unwrap()).map_err(|e| format!("{} {}", e.key, e.detail))
    };
    for f in geopen_core::expr::FOREIGN {
        for t in [format!("Simplify({f}(x))"), format!("Solve(y = {f}(x), x)"), format!("f(x) = {f}(x)")] {
            assert_eq!(first(&t), Err(format!("command {f}")), "{t}");
        }
    }
    let ends = |t: &str, end: &str| assert!(first(t).is_ok_and(|a| a.ends_with(end)), "{t}: {:?}", first(t));
    ends("Simplify(arctg(x))", "arctan(x)");
    ends("Simplify(ctg(x))", "cot(x)");
    ends("Simplify(bsinh(x))", "b·sinh(x)");
    ends("Simplify(xsinh(x))", "x·sinh(x)");
    // What is shown can be typed again.
    ends("Simplify(l d (x + 1))", "dl(x + 1)");
    ends("Solve(d x = l^2 d + l d a, x)", "x = al + l², d ≠ 0");
    ends("Expand(l d (x + a^2))", "a²dl + dlx");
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

/// The command that is proposed in a message has to work, or none is proposed.
#[test]
fn a_message_proposes_what_works() {
    let example = |d: &mut Doc, src: &str| d.define_with_sliders(src, None).unwrap_err().detail.split_once('\u{1f}').map(|e| e.1.to_string());
    let mut d = doc(&["f(x) = sin(x)", "g(x) = cos(x)"]);
    for (src, want) in [
        ("Derivative(b t^3, 2)", "Derivative(b t^3, t, 2)"),
        ("Derivative(b t^3)", "Derivative(b t^3, t)"),
        ("S = Solve(m a = 3)", "Solve(m * a = 3, a)"),
        ("Solve(x sin(x) = 1) ", "Solve(x sin(x) = 1, -5, 5)"),
        ("Integral(1/ln(x))", "Integral(1/ln(x), 2, 3)"),
        ("Integral(sin(x)/x)", "Integral(sin(x)/x, 0, 1)"),
        ("Root(f)", "Root(f, -5, 5)"),
        ("Intersect(f, g)", "Intersect(f, g, -5, 5)"),
        ("Solve(1/x > a, x)", ""),
        ("Solve(p x^5 + x = 1, x)", ""),
        ("Integral(sin(b^2 x^2), x)", ""),
    ] {
        assert_eq!(example(&mut d, src).unwrap_or_default(), want, "{src}");
        if !want.is_empty() {
            assert!(doc(&["f(x) = sin(x)", "g(x) = cos(x)"]).define_with_sliders(want, None).is_ok(), "{want}");
        }
    }
}

/// A number behind a letter or a bracket is multiplied, but 10 000 is no product.
#[test]
fn products_with_blanks() {
    let mut d = doc(&["A = Simplify(3x 4)", "B = Expand((x + 1) 2)", "C = Simplify(a 2^t)", "c = 5 (2) 3"]);
    assert_eq!([value(&d, "A"), value(&d, "B"), value(&d, "C"), value(&d, "c")], ["12x", "2x + 2", "a·2^t", "30"]);
    for src in ["10 000", "Simplify(3 4)", "x + 1 2", "2^3 4"] {
        assert_eq!(key(&mut d, src), "syntax", "{src}");
    }
}

/// Many formulas beside each other are calculated once only.
#[test]
fn many_answers_are_kept() {
    let mut d = Doc::new();
    for i in 0..150 {
        run(&mut d, &format!("n_{i} = Simplify(sqrt({}) + sqrt({}) + sin(pi/{}))", i + 2, 2 * i + 4, i + 3));
    }
    let all = |d: &Doc| d.iter().map(|(n, _)| d.exact_text(n.id)).collect::<Vec<_>>();
    let first = all(&d);
    let t = std::time::Instant::now();
    for _ in 0..10 {
        assert_eq!(all(&d), first);
    }
    assert!(t.elapsed().as_millis() < 1500, "{:?}", t.elapsed());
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
    assert_eq!(["a", "b", "c", "e1", "e2"].map(|n| value(&d, n)), ["−27", "9", "?", "≈ ?", "≈ ?"]);
}
