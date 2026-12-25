//! `solve` reads lines `z formula ; from to` (zeros), `e` (extrema), `w` (inflection), `i` (integral)
use functions::{interval::*, jet::*, solve::*};
use std::time::Instant;

fn main() {
    for l in std::io::stdin().lines().map(|l| l.unwrap()).filter(|l| l.contains(';')) {
        let (s, v) = l[1..].split_once(';').unwrap();
        let n: Vec<f64> = v.split_whitespace().map(|n| n.parse().unwrap()).collect();
        let f = parse(s);
        let t = Instant::now();
        if l.starts_with('i') {
            let (r, evals) = integral(&f, &[], n[0], n[1], 1e-11);
            let ms = t.elapsed().as_secs_f64() * 1e3;
            let (lo, hi) = r.map_or((f64::NAN, f64::NAN), |r| (r.lo, r.hi));
            println!("{}|i|{:?}|{:?}|{lo:?}|{hi:?}|{:?}|{evals}|{ms:.3}", s.trim(), n[0], n[1], guessed_integral(&f, n[0], n[1]));
        } else {
            let d = match &l[..1] { "z" => 0, "e" => 1, _ => 2 };
            let r = zeros::<5>(&f, &[], d, n[0], n[1]);
            let ms = t.elapsed().as_secs_f64() * 1e3;
            let list: Vec<String> = r.list.iter().map(|(x, s): &(I, Sure)| format!("{:?},{:?},{s:?}", x.lo, x.hi)).collect();
            let g: Vec<String> = if d == 0 { guessed(&f, n[0], n[1], 1000).iter().map(|x| format!("{x:?}")).collect() } else { vec![] };
            println!("{}|{}|{:?}|{:?}|{}|{}|{}|{}|{ms:.3}", s.trim(), &l[..1], n[0], n[1], list.join(" "), g.join(" "), r.complete, r.evals);
        }
    }
}
