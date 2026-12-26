//! Prints what the engine makes of formulas, for the independent checks in `judge/`.
//!
//! `cargo run --release --example judge -- graphs < cases`, or `calculus`, `commands`, `algebra`, `limits` or `studies` instead of `graphs`:
//! one case per line, `formula ; x0 x1 y0 y1`
//!
//! `speed` judges by itself: no command and no drawing may be more work than [`MOST`]. Work is counted and not measured, so
//! it is the same on every machine.

use std::io::Read;

use geopen_core::algebra::command::answer;
use geopen_core::calculus;
use geopen_core::doc::Doc;
use geopen_core::engine::Engine;
use geopen_core::expr::{Expr, Stmt, parse};
use geopen_core::formula::work;
use geopen_core::graph::Frame;
use geopen_core::ops::Op;
use geopen_core::value::Value;

/// What a command gives, as it is shown: numbers, null for undefined, and whether it is marked with ≈
fn ask(d: &mut Doc, src: &str) -> String {
    let start = std::time::Instant::now();
    let r = match d.define(src) {
        Err(e) => format!("{:?}", e.key),
        Ok(ids) => {
            let one = |v: &Value| match v {
                Value::Point(p) => format!("[{:?},{:?}]", p.x, p.y),
                Value::Line(l) => format!("[{:?},{:?},{:?},{:?}]", l.p.x, l.p.y, l.d.x, l.d.y),
                v => v.number().map_or("null".into(), |v| format!("[{v:?}]")),
            };
            let list: Vec<_> = ids.iter().map(|&i| format!("[{},{}]", one(d.value(i)), u8::from(d.in_doubt(i)))).collect();
            format!("[{}]", list.join(","))
        }
    };
    format!("[{src:?},{r},{:.1}]", start.elapsed().as_secs_f64() * 1000.0)
}

/// Commands without a range, at special places and with special parts
fn commands() -> Vec<String> {
    let mut out: Vec<String> = ["Root(f)", "Extremum(f)", "InflectionPoint(f)", "Asymptote(f)"].map(String::from).into();
    for p in ["0", "1", "-1", "2", "1/3", "4/3", "0.3", "-0.7", "1.0000001", "pi", "pi/2", "sqrt(2)", "1000"] {
        out.extend([format!("f({p})"), format!("f'({p})"), format!("f''({p})"), format!("Tangent({p}, f)")]);
    }
    for (a, b, n) in [("0", "2", 2), ("-1", "1", 5), ("1/3", "7/3", 6), ("0.1", "0.7", 3), ("-3", "4", 7)] {
        out.extend(["LowerSum", "UpperSum", "TrapezoidalSum"].map(|c| format!("{c}(f, {a}, {b}, {n})")));
        out.extend(["0", "0.5", "1"].map(|t| format!("RectangleSum(f, {a}, {b}, {n}, {t})")));
    }
    out.extend(["(0, 0)", "(1, 2)", "(-3, 0.5)"].map(|p| format!("ClosestPoint({p}, f)")));
    out
}

/// Commands for algebra
const ALGEBRA: &[&str] = &[
    "Simplify(f)", "Expand(f)", "Factor(f)", "Derivative(f)", "Derivative(f, 2)", "Integral(f)", "Solve(f(x) = 0)", "Solve(f(x) = 1, -5, 5)", "Solve(f(x) > 1)",
    "Solve(f(x) <= 1/2, 0, 3)", "Solve(f(x) = x)",
];
const LIMITS: &[&str] = &["Limit(f, 0)", "Limit(f, 1)", "Limit(f, -1/2)", "Limit(f, pi)", "Limit(f, ∞)", "Limit(f, -∞)"];
/// One side of a condition. 1… is a decimal number that is close to 1, but not 1: it gets its zeros, so that the judge can tell.
fn side(e: &Expr, d: &Doc) -> String {
    let t = e.show(d);
    let n = if let Expr::Bin('+', n, _) = e { n } else { e };
    if !matches!(n, Expr::Near(_)) || t.contains('.') {
        return t;
    }
    let n = t.find(|c: char| !c.is_ascii_digit() && c != '-' && c != '(').unwrap_or(t.len());
    format!("{}.{:012}{}", &t[..n], 0, &t[n..])
}
/// An answer as a list for JSON: ["∨", a, b], ["≡", "x", "sqrt(2)"], ["if", condition, a, …], or a formula as text
fn tree(e: &Expr, d: &Doc) -> String {
    match e {
        Expr::Bin(o @ ('∨' | '∧'), a, b) => format!("[\"{o}\",{},{}]", tree(a, d), tree(b, d)),
        Expr::Bin(o @ ('≡' | '≈' | '≠' | '<' | '>' | '≤' | '≥'), a, b) => format!("[\"{o}\",{:?},{:?}]", side(a, d), side(b, d)),
        Expr::Bool(b) => b.to_string(),
        Expr::Cmd(Op::If, _, v) => format!("[\"if\",{}]", v.iter().map(|e| tree(e, d)).collect::<Vec<_>>().join(",")),
        e if let Some(s) = e.infinite() => format!("\"{}\"", if s > 0 { "oo" } else { "-oo" }),
        e => format!("{:?}", e.show(d)),
    }
}
/// Limits from both sides at places where school formulas have gaps, and far out
fn limits(d: &Doc) -> Vec<String> {
    let places = ["0", "1", "-1", "2", "-2", "3", "1/2", "-1/3", "0.1", "pi", "pi/2", "sqrt(2)", "ln(2)"];
    let all = places.iter().flat_map(|p| ["LimitBelow", "LimitAbove"].map(|c| format!("{c}(f, {p})")));
    all.chain(["-∞", "∞"].map(|p| format!("Limit(f, {p})"))).map(|c| algebra(d, &c)).collect()
}
fn algebra(d: &Doc, src: &str) -> String {
    let start = std::time::Instant::now();
    let r = match parse(src, d) {
        Ok((_, Stmt::Expr(Expr::Cmd(op, _, v)) | Stmt::Function(_, Expr::Cmd(op, _, v)))) => match answer(op, &v, d) {
            Ok(a) if op.is_limit() => format!("{},{}", tree(&a.e, d), a.sure),
            Ok(a) => format!("{},{}", tree(&a.e, d), a.k.map_or("null".into(), |k| format!("{:?}", k.show(d)))),
            Err(e) => format!("[\"no\",\"{e:?}\"],null"),
        },
        r => panic!("{src}: {r:?}"),
    };
    format!("[{src:?},{r},{:.1}]", start.elapsed().as_secs_f64() * 1000.0)
}

/// A study as the page gets it, with the formula of each text in it: `sqrt(2)` for `√2`
fn study(d: &mut Doc, src: &str) -> String {
    let start = std::time::Instant::now();
    let r = d.define(src);
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    let id = match r {
        Ok(ids) => ids[0],
        Err(e) => return format!("[{src:?},[\"no\",{:?}],{ms:.1}]", e.key),
    };
    let Value::Study(s) = d.value(id).clone() else { panic!("{src}") };
    let (text, mut read) = (s.json(12), std::collections::BTreeMap::new());
    let mut look = |t: &str| {
        let t = t.trim_start_matches("≈ ");
        if let Ok((_, Stmt::Expr(e) | Stmt::Function(_, e))) = parse(t, d) {
            let list = if let Expr::Tuple(v) = &e { v.iter().collect() } else { vec![&e] };
            read.insert(t.to_string(), format!("{:?}", list.iter().map(|e| e.show(d)).collect::<Vec<_>>()));
        }
    };
    // No text in it contains a quotation mark.
    for t in text.split('"').skip(1).step_by(2) {
        look(t);
        [" = ", " ≈ "].iter().filter_map(|m| t.split_once(m)).for_each(|p| look(p.1));
    }
    let read: Vec<_> = read.iter().map(|(k, v)| format!("{k:?}:{v}")).collect();
    let letter = |k: &Option<Expr>| k.as_ref().map_or("null".into(), |k| format!("{:?}", k.show(d)));
    let domain = s.s.domain.as_ref().map_or("true".into(), |e| tree(e, d));
    let zeros = s.s.zeros.as_ref().map_or("null".into(), |a| format!("[{},{}]", tree(&a.e, d), letter(&a.k)));
    format!("[{src:?},{{\"study\":{text},\"read\":{{{}}},\"domain\":[{domain},{}],\"zeros\":{zeros},\"slope\":{}}},{ms:.1}]", read.join(","), letter(&s.s.k), tree(&s.s.slope, d))
}

/// Commands whose numbers can have an exact value
const EXACT: &[&str] = &[
    "Integral(f, 0, 1)", "Integral(f, 1, 3)", "Integral(f, -2, -1)", "Root(f, -5, 5)", "Extremum(f, -5, 5)", "InflectionPoint(f, -5, 5)", "f(2/3)", "f'(1/3)", "f(pi/3)",
];
/// The numbers of each object, and the exact values of them as formulas
fn exact(d: &mut Doc, src: &str) -> String {
    let ids = d.define(src).unwrap_or_default();
    let list: Vec<_> = ids.iter().filter_map(|&i| {
        let text = d.exact_text(i)?;
        let v = match d.value(i) {
            Value::Point(p) => vec![p.x, p.y],
            v => vec![v.number()?],
        };
        let Ok((_, Stmt::Expr(e))) = parse(&text, d) else { panic!("{src}: {text}") };
        let e = if let Expr::Tuple(e) = e { e } else { vec![e] };
        Some(format!("[{v:?},{:?}]", e.iter().map(|e| e.show(d)).collect::<Vec<_>>()))
    }).collect();
    format!("[{src:?},[{}]]", list.join(","))
}

/// Two or three seconds on a slow phone
const MOST: u64 = 300_000_000;
/// The most work for a command with this function, or for the drawing with it, and which command that is
fn speed(f: &str, n: &[f64]) -> (u64, String) {
    let mut worst = (0, String::new());
    let all = ALGEBRA.iter().chain(EXACT).chain(LIMITS).map(|c| (*c).into()).chain(commands()).chain(["Area(f, -2, 3)", "Solve(f(x) > 0)", "Intersect(f, x)", "Study(f)", "Study(f, -2, 3)"].map(String::from));
    for c in [String::new()].into_iter().chain(all) {
        let mut e = Engine::new();
        e.resize(0, 800.0, 600.0);
        e.v2.scale = 800.0 / (n[1] - n[0]);
        let mut time = |g: &dyn Fn(&mut Engine), what: String| {
            let start = work();
            g(&mut e);
            worst = std::cmp::max((work() - start, what), std::mem::take(&mut worst));
        };
        time(&|e| drop(e.command(&format!("f(x) = {f}"))), "f".into());
        time(&|e| { e.render(0); }, "drawing".into());
        if !c.is_empty() {
            time(&|e| drop(e.command(&c)), c.clone());
            time(&|e| { e.render(0); e.objects(); }, format!("drawing with {c}"));
        }
    }
    worst
}

fn fast(lines: &[&str]) -> bool {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let one = || {
        let mut out = vec![];
        while let Some(l) = lines.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            let (f, rest) = l.split_once(';').unwrap();
            let n: Vec<f64> = rest.split_whitespace().map(|v| v.parse().unwrap()).collect();
            out.push((speed(f.trim(), &n), f.trim()));
        }
        out
    };
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let mut most: Vec<_> = std::thread::scope(|s| {
        // A browser has less room for calls inside of calls than a computer: a rule that goes on for too long is found here.
        let all: Vec<_> = (0..cores).map(|_| std::thread::Builder::new().stack_size(512 << 10).spawn_scoped(s, one).unwrap()).collect();
        all.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    most.sort_by(|a, b| b.cmp(a));
    let much = most.iter().filter(|m| m.0.0 > MOST).count();
    for ((w, c), f) in &most[..much] {
        println!("SLOW   {f} {c}: {} M", w / 1_000_000);
    }
    let list: Vec<_> = most.iter().take(3).map(|((w, c), f)| format!("{} M: {f} {c}", w / 1_000_000)).collect();
    println!("{} functions, {much} with too much work; most {}", most.len(), list.join(", "));
    much == 0
}

fn main() {
    let mut src = String::new();
    std::io::stdin().read_to_string(&mut src).unwrap();
    let mode = std::env::args().nth(1).unwrap_or("graphs".into());
    let lines: Vec<&str> = src.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).collect();
    if mode == "speed" {
        std::process::exit(i32::from(!fast(&lines)));
    }
    let mut out = vec![];
    for line in lines {
        let (f, rest) = line.split_once(';').unwrap();
        let mut d = Doc::new();
        let id = match d.define(&format!("f(x) = {}", f.trim())) {
            Ok(ids) => ids[0],
            // It rightly asks whether 3 is meant as 3°.
            Err(e) if e.detail.starts_with("angle") => continue,
            Err(e) => panic!("{f}: {e:?}"),
        };
        let Value::Function(fun) = d.value(id).clone() else { panic!("{f}") };
        let n: Vec<f64> = rest.split_whitespace().map(|v| v.parse().unwrap()).collect();
        match &*mode {
            "graphs" => {
                let v = Frame { x0: n[0], x1: n[1], y0: n[2], y1: n[3], sx: 1000.0 / (n[1] - n[0]), sy: 800.0 / (n[3] - n[2]) };
                let start = std::time::Instant::now();
                let p = fun.plot(&v);
                let ms = start.elapsed().as_secs_f64() * 1000.0;
                let bands: Vec<_> = p.bands.iter().map(|b| (b.x0, b.x1, b.y0, b.y1, i32::from(b.sure))).map(|b| [b.0, b.1, b.2, b.3, f64::from(b.4)]).collect();
                let marks: Vec<_> = p.marks.iter().map(|m| [m.x, m.y, f64::from(u8::from(m.open)), f64::from(u8::from(m.sure))]).collect();
                let runs: Vec<Vec<[f64; 2]>> = p.runs.iter().map(|r| r.iter().map(|p| [p.0, p.1]).collect()).collect();
                out.push(format!(
                    "{{\"f\":{:?},\"view\":{n:?},\"ms\":{ms:.3},\"evals\":{},\"coarse\":{},\"runs\":{runs:?},\"bands\":{bands:?},\"marks\":{marks:?}}}",
                    f.trim(), p.evals, p.coarse
                ));
            }
            "calculus" => {
                let start = std::time::Instant::now();
                let time = || (start.elapsed().as_secs_f64() * 1e4).round() / 10.0;
                let mut each = vec![];
                let mut spots = vec![];
                for k in 0..3 {
                    spots.push(calculus::spots(&fun.tape, k, n[0], n[1]));
                    each.push(time());
                }
                let v = calculus::integral(&fun.tape, n[0], n[1], (n[0], n[1])).ok();
                let ms = time();
                let list = |s: &calculus::Spots| s.list.iter().map(|s| format!("[{:?},{},{:?},{:?}]", s.x(), u8::from(s.sure), s.p.i.lo, s.p.i.hi)).collect::<Vec<_>>().join(",");
                let spots: Vec<_> = spots.iter().map(|s| format!("[[{}],{},{}]", list(s), s.all, s.flat)).collect();
                let v = v.map_or("null".into(), |v| format!("[{:?},{:?}]", v.lo, v.hi));
                out.push(format!("{{\"f\":{:?},\"view\":{n:?},\"ms\":{ms:.3},\"each\":{each:?},\"spots\":[{}],\"integral\":{v}}}", f.trim(), spots.join(",")));
            }
            "commands" => {
                let all: Vec<_> = commands().iter().map(|c| ask(&mut d, c)).collect();
                out.push(format!("{{\"f\":{:?},\"view\":{n:?},\"all\":[{}]}}", f.trim(), all.join(",")));
            }
            "algebra" => {
                let all: Vec<_> = ALGEBRA.iter().map(|c| algebra(&d, c)).collect();
                // A number without an exact value is written with many digits.
                d.set_digits(12);
                let exact: Vec<_> = EXACT.iter().map(|c| exact(&mut d, c)).collect();
                out.push(format!("{{\"f\":{:?},\"all\":[{}],\"exact\":[{}]}}", f.trim(), all.join(","), exact.join(",")));
            }
            "limits" => out.push(format!("{{\"f\":{:?},\"all\":[{}]}}", f.trim(), limits(&d).join(","))),
            "studies" => {
                let all: Vec<_> = ["Study(f)", "Study(f, -2, 3)", "Study(f, 0, 2pi)"].iter().map(|c| study(&mut d, c)).collect();
                out.push(format!("{{\"f\":{:?},\"all\":[{}]}}", f.trim(), all.join(",")));
            }
            _ => panic!("{mode}?"),
        }
    }
    println!("[{}]", out.join(",\n"));
}
