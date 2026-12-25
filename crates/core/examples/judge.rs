//! Prints what the engine makes of formulas, for the independent checks in `judge/`.
//!
//! `cargo run --release --example judge -- graphs < cases`, or `calculus` instead of `graphs`: one case
//! per line, `formula ; x0 x1 y0 y1`

use std::io::Read;

use geopen_core::calculus;
use geopen_core::doc::Doc;
use geopen_core::graph::Frame;
use geopen_core::value::Value;

fn main() {
    let mut src = String::new();
    std::io::stdin().read_to_string(&mut src).unwrap();
    let mode = std::env::args().nth(1).unwrap_or("graphs".into());
    let mut out = vec![];
    for line in src.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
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
                let list = |s: &calculus::Spots| s.list.iter().map(|s| format!("[{:?},{}]", s.x(), u8::from(s.sure))).collect::<Vec<_>>().join(",");
                let spots: Vec<_> = spots.iter().map(|s| format!("[[{}],{},{}]", list(s), s.all, s.flat)).collect();
                let v = v.map_or("null".into(), |v| format!("[{:?},{:?}]", v.lo, v.hi));
                out.push(format!("{{\"f\":{:?},\"view\":{n:?},\"ms\":{ms:.3},\"each\":{each:?},\"spots\":[{}],\"integral\":{v}}}", f.trim(), spots.join(",")));
            }
            _ => panic!("{mode}?"),
        }
    }
    println!("[{}]", out.join(",\n"));
}
