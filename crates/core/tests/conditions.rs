//! Objects that are true or false, comparisons, `If`, and objects that are drawn only sometimes.

use geopen_core::doc::Doc;
use geopen_core::engine::Engine;
use geopen_core::json::Json;
use geopen_core::value::Value;

fn doc(lines: &str) -> Doc {
    let mut d = Doc::new();
    for l in lines.split(';') {
        d.define(l).unwrap_or_else(|e| panic!("{l}: {e:?}"));
    }
    d
}
fn holds(d: &Doc, cond: &str) -> Option<bool> {
    let mut d = d.clone();
    let id = d.define(&format!("test_q: {cond}")).unwrap_or_else(|e| panic!("{cond}: {e:?}"))[0];
    if let Value::Bool(b) = d.value(id) { Some(*b) } else { None }
}
fn objects(e: &Engine) -> Vec<(String, bool, Option<String>)> {
    let j = Json::parse(&format!("{{\"o\":{}}}", e.objects())).unwrap();
    j.arr("o").unwrap().iter().map(|o| (o.str("name").unwrap().into(), o.bool("on").unwrap_or(false), o.str("when").map(Into::into))).collect()
}

#[test]
fn comparisons() {
    let d = doc("a = 2;b = 3;w = 30°;A = (1,2);B = (1,2);C = (0,0);t = true;f = false;u = Vector(C, A);n = sqrt(-1)");
    for (c, want) in [
        ("a < b", true), ("a > b", false), ("a <= 2", true), ("a ≥ 2", true), ("a == 2", true), ("a != 2", false), ("a ≠ b", true),
        ("0.1 + 0.2 == 0.3", true), ("0.1 + 0.2 > 0.3", false), ("1 < a < b", true), ("1 < a < 2", false), ("3 > a > 1", true),
        ("a < b && b < 4", true), ("a > b || b == 3", true), ("!(a > b)", true), ("!t || f", false), ("t ∧ ¬f", true),
        ("a > b && t || t", true), ("t || a > b && f", true), ("(t || a > b) && f", false),
        ("w > 29°", true), ("w < 0", false), ("w == pi/6", true), ("Distance(A, C) > a", true), ("A == B", true), ("A != C", true),
        ("t == f", false), ("a + 1 == b", true), ("-a < -1", true), ("t || n > 1", true), ("f && n > 1", false),
    ] {
        assert_eq!(holds(&d, c), Some(want), "{c}");
    }
    assert_eq!(holds(&d, "n > 1"), None);
    assert_eq!(holds(&d, "t && n > 1"), None);
    let mut d = d;
    for wrong in ["w > 30", "30 < w", "a > A", "A < B", "a && b", "!a", "t + 1", "t < f", "A == u", "true = 3", "a >", "< 2", "Circle(A, t)", "a = b = 2", "x > 2", "Segment(A, B) == a"] {
        assert!(d.define(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn written_as_they_are_read() {
    assert_eq!(Doc::new().define("z = 1 == 2").unwrap_err().detail, "==");
    let mut d = doc("a = 2;b = 3;t = true;s = false;A = (1,2)");
    for (src, shown) in [
        ("a<=2", "a <= 2"), ("a ≥ 2", "a >= 2"), ("0<a<2", "0 < a < 2"), ("0<a && a<b", "0 < a < b"), ("a<b && a<3", "a < b && a < 3"), ("(a>1||t)&&s", "(a > 1 || t) && s"), ("a>1||(t&&s)", "a > 1 || t && s"),
        ("!(a>1)", "!(a > 1)"), ("!t", "!t"), ("(a>1)==t", "(a > 1) == t"), ("a-(b-1)>-a*b", "a - (b - 1) > (-a) * b"), ("true", "true"),
        ("If(a>1, 2, -a^2)", "If(a > 1, 2, -a^2)"), ("If(t, A, (0,0))", "If(t, A, (0, 0))"), ("a^-b", "a^(-b)"), ("(a^b)^2 - -3", "(a^b)^2 - (-3)"),
    ] {
        let id = d.define(src).unwrap_or_else(|e| panic!("{src}: {e:?}"))[0];
        assert_eq!(d.show_def(d.get(id).unwrap()), shown);
        let v = d.value(id).clone();
        let again = d.define(shown).unwrap()[0];
        assert_eq!((d.show_def(d.get(again).unwrap()), d.value(again)), (shown.to_string(), &v));
    }
    let mut file = String::new();
    d.write_objects(&mut file);
    let e = Doc::read_objects(Json::parse(&format!("{{\"o\":{file}}}")).unwrap().arr("o").unwrap()).unwrap();
    assert!(d.iter().map(|x| x.1).eq(e.iter().map(|x| x.1)));
}

#[test]
fn choice() {
    let d = doc("a = 2;A = (1,2);r = If(a > 1, 5, sqrt(-1));q = If(a > 3, 5, sqrt(-1));P = If(a > 3, A, (7,7));w = If(a > 1, 30°, 1);c = Circle(A, If(a > 1, 2, 3))");
    let v = |n: &str| d.value(d.find(n).unwrap()).clone();
    assert_eq!(v("r"), Value::num(5.0));
    assert_eq!(v("q"), Value::Undef);
    assert!(matches!(v("P"), Value::Point(p) if p.x == 7.0));
    assert!(matches!(v("c"), Value::Conic(c) if c.a == 2.0));
}

#[test]
fn products_of_vectors() {
    let d = doc("A = (1,1,1);u = Vector(A, (2,1,1));v = Vector((-3,3,0));p = Dot(u, v);w = Cross(u, v);a = Angle(u, v);right = Dot(w, u) == 0 && Dot(w, v) == 0");
    let v = |n: &str| d.value(d.find(n).unwrap()).clone();
    assert_eq!(v("p"), Value::num(-3.0));
    assert!(matches!(v("w"), Value::Vector { v, .. } if (v.x, v.y, v.z) == (0.0, 0.0, 3.0)));
    assert!(matches!(v("a"), Value::Angle(a) if (a.v - 0.75 * std::f64::consts::PI).abs() < 1e-12));
    assert_eq!(v("right"), Value::Bool(true));
}

#[test]
fn drawn_only_sometimes() {
    let mut e = Engine::new();
    e.resize(0, 600.0, 400.0);
    e.resize(1, 600.0, 400.0);
    for l in ["A = (0,0)", "B = (2,0)", "s = Segment(A, B)", "a = 1", "show = true"] {
        e.command(l).unwrap();
    }
    let id = |e: &Engine, n: &str| e.doc.find(n).unwrap();
    let (s, a, show) = (id(&e, "s"), id(&e, "a"), id(&e, "show"));
    let full = e.svg(0);
    e.set_when(&[s], "a > 2", true).unwrap();
    assert_eq!(objects(&e)[2].2.as_deref(), Some("a > 2"));
    let without = e.svg(0);
    assert!(without.len() < full.len());
    let [m, b] = [[300.0 + 1.0 * e.v2.scale, 200.0], [300.0, 200.0]];
    let _ = b;
    assert_eq!(e.object_at(0, m[0] - e.v2.x * e.v2.scale, m[1] + e.v2.y * e.v2.scale, false), None);
    e.set_value(a, [3.0, 0.0, 0.0], true);
    assert_eq!(e.svg(0).matches("<path").count(), full.matches("<path").count());
    assert_eq!(e.object_at(0, m[0] - e.v2.x * e.v2.scale, m[1] + e.v2.y * e.v2.scale, false), Some(s));

    // Names in conditions follow, files and copies keep them.
    e.rename(a, "t").unwrap();
    assert_eq!(objects(&e)[2].2.as_deref(), Some("t > 2"));
    let file = e.save();
    let mut f = Engine::new();
    f.resize(0, 600.0, 400.0);
    f.resize(1, 600.0, 400.0);
    f.load(&file).unwrap();
    assert_eq!(objects(&f)[2].2.as_deref(), Some("t > 2"));
    assert_eq!(f.save(), file);
    let part = e.copy(&[s]);
    e.paste(0, &part).unwrap();
    let last = objects(&e).into_iter().filter(|o| o.2.is_some()).nth(1).unwrap();
    assert_eq!(last.2.as_deref(), Some("a > 2"));
    e.undo();

    // A box to tick
    e.set_when(&[s], "show", true).unwrap();
    assert!(objects(&e)[4].1);
    e.set_value(show, [0.0; 3], true);
    assert!(!objects(&e)[4].1);
    assert_eq!(e.svg(0).len(), without.len());
    assert!(e.undo());
    assert!(objects(&e)[4].1);

    // Its kind cannot change while it is asked for, and without it the condition goes away.
    assert!(e.command("show = 3").is_err());
    e.command("show = t > 1").unwrap();
    assert!(e.set_when(&[s], "t", true).is_err());
    assert!(e.set_when(&[s], "nobody > 2", true).is_err());
    assert_eq!(objects(&e)[2].2.as_deref(), Some("show"));
    e.delete(&[show]);
    assert_eq!(objects(&e)[2].2, None);
    e.undo();
    assert_eq!(objects(&e)[2].2.as_deref(), Some("show"));
    e.set_when(&[s], "t = 3", true).unwrap();
    assert_eq!(objects(&e)[2].2.as_deref(), Some("t == 3"));
    e.set_when(&[s], " ", true).unwrap();
    assert_eq!(objects(&e)[2].2, None);
    // A condition may use what depends on the object itself.
    e.set_when(&[id(&e, "A")], "Length(s) < 5", true).unwrap();
    let file = e.save();
    f.load(&file).unwrap();
    assert_eq!(f.save(), file);
}
