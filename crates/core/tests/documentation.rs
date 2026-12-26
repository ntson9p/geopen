//! Every command in docs/commands.md works, and every command is in there.

use geopen_core::doc::Doc;
use geopen_core::ops::{ALGEBRA, CMDS, is_cmd};

fn page() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/commands.md")).unwrap()
}

#[test]
fn examples_work() {
    let page = page();
    let intro = page.split("```").nth(1).unwrap();
    let mut d = Doc::new();
    for l in intro.lines().filter(|l| !l.is_empty()) {
        let cmd = l.split("   ").next().unwrap().trim();
        if cmd == "C = A + 2 (B - A)" || cmd == "Midpoint(A, B)" {
            let _ = d.define("B = (4, 1)");
        }
        d.define(cmd).unwrap_or_else(|e| panic!("{cmd}: {e:?}"));
    }

    let mut d = Doc::new();
    for l in page.split("```").nth(3).unwrap().lines().filter(|l| !l.is_empty()) {
        d.define_with_sliders(l.split("   ").next().unwrap().trim(), None).unwrap_or_else(|e| panic!("{l}: {e:?}"));
    }
    let mut d = Doc::new();
    for l in page.split("```").nth(5).unwrap().lines().filter(|l| !l.is_empty()) {
        d.define(l.split("   ").next().unwrap().trim()).unwrap_or_else(|e| panic!("{l}: {e:?}"));
    }

    let mut tried = 0;
    let mut functions = false;
    for row in page.lines().filter(|l| l.starts_with("| `") || l.starts_with("## ")) {
        if row.starts_with('#') {
            functions = row == "## Functions" || row == "## Algebra";
            continue;
        }
        for cmd in row.split('|').nth(1).unwrap().split('`').skip(1).step_by(2) {
            let mut d = Doc::new();
            for c in [
                "A = (0, 0, 0)", "B = (4, 0, 0)", "C = (1, 3, 0)", "D = (1, 1, 4)", "E = (5, 4, 0)", "f = Line((0,1), (3,2))", "g = Line(B, C)", "h = Line(B, D)",
                "s = Segment(A, B)", "u = Vector(A, C)", "c = Circle(C, 2)", "d = Circle(E, 1.5)", "p = Plane((0,0,1), (1,0,1.2), (0,1,1.5))", "q = Plane((0,0,1), (1,0,3), (0,1,2))",
                "t = Polygon(A, B, C)", "k = Pyramid(t, D)", "b = Sphere(D, 4)", "r = 0.5", "o = Circle(B, C)", "P = Point(c)", "M = Midpoint(P, A)",
            ] {
                d.define(c).unwrap_or_else(|e| panic!("{c}: {e:?}"));
            }
            if functions {
                d = Doc::new();
                for c in ["A = (0, 0)", "f(x) = x^3 - 3x", "g(x) = x", "h: y = x/2 + 1/4", "r = 0.5"] {
                    d.define(c).unwrap_or_else(|e| panic!("{c}: {e:?}"));
                }
            }
            if cmd == "Locus(M, r)" {
                d.define("M2 = (r, r^2)").unwrap();
            }
            let cmd = if cmd == "Locus(M, r)" { "Locus(M2, r)" } else { cmd };
            // Five points in the plane for a conic
            let cmd = if cmd.starts_with("Conic") { "Conic(A, B, C, (1, -2), E)" } else { cmd };
            let ids = d.define(cmd).unwrap_or_else(|e| panic!("{cmd}: {e:?}"));
            let limit = |i| d.get(i).and_then(|n| d.limit_text(n.op, &n.args));
            assert!(ids.iter().any(|&i| d.value(i).is_defined() || limit(i).is_some()), "{cmd} gives nothing");
            // The same comes back from a file.
            let mut file = String::new();
            d.write_objects(&mut file);
            let json = geopen_core::json::Json::parse(&format!("{{\"o\":{file}}}")).unwrap();
            let e = Doc::read_objects(json.arr("o").unwrap()).unwrap_or_else(|e| panic!("{cmd}: {e:?}"));
            for ((n, v), (m, w)) in d.iter().zip(e.iter()) {
                assert_eq!((d.show_def(n), v), (e.show_def(m), w), "{cmd}");
            }
            tried += 1;
        }
    }
    assert!(tried > 100, "{tried}");
}

/// The figures in the README
#[test]
fn readme_works() {
    let page = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md")).unwrap();
    let mut tried = 0;
    for figure in page.split("<geo-pen readonly").skip(1) {
        let cmds = figure.split_once('>').unwrap().1.split("</geo-pen>").next().unwrap();
        let mut d = Doc::new();
        for l in cmds.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let ids = d.define(l).unwrap_or_else(|e| panic!("{l}: {e:?}"));
            assert!(ids.iter().all(|&i| d.value(i).is_defined()), "{l}");
            tried += 1;
        }
    }
    assert!(tried >= 9, "{tried}");
}

#[test]
fn nothing_is_missing() {
    let page = page();
    for name in CMDS.iter().map(|c| c.name).chain(ALGEBRA.iter().map(|a| a.0)) {
        assert!(page.contains(&format!("`{name}(")), "{name} is not described");
    }
    for alias in page.split("Other spellings").nth(1).unwrap().split('`').skip(1).step_by(2) {
        assert!(is_cmd(alias), "{alias}");
    }
}
