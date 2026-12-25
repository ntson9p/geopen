//! `draw cases.txt out.json` draws every case in three ways and measures the time.
use functions::{jet::*, plot::*};
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&a[1]).unwrap();
    let mut out = String::from("[");
    let mut total = [0.0; 3];
    for l in text.lines().filter(|l| !l.starts_with('#') && l.contains(';')) {
        let (s, v) = l.split_once(';').unwrap();
        let n: Vec<f64> = v.split_whitespace().map(|n| n.parse().unwrap()).collect();
        let (f, s) = (parse(s), s.trim());
        // Also in an odd view, where nothing falls on round numbers
        let w = n[1] - n[0];
        for n in [n.clone(), vec![n[0] - w * 0.013717, n[1] + w * 0.0211313, n[2], n[3]]] {
        let v = View { x0: n[0], x1: n[1], y0: n[2], y1: n[3], w: 1000.0, h: 800.0 };
        for (k, (name, draw)) in [("sampled", sampled as fn(&F, &[f64], View) -> Plot), ("adaptive", adaptive), ("proven", plot)].into_iter().enumerate() {
            let p = draw(&f, &[], v);
            let t = Instant::now();
            for _ in 0..5 { std::hint::black_box(draw(&f, &[], v)); }
            let ms = t.elapsed().as_secs_f64() * 200.0;
            total[k] += ms;
            if k == 2 {
                println!("{s:50} {:?}  {ms:6.3} ms {:6} evals {:4} lines {:5} points {:3} bands ({} unsure) {:3} breaks {} coarse", &n[..2], p.evals, p.runs.len(), p.runs.iter().map(Vec::len).sum::<usize>(), p.bands.len(), p.bands.iter().filter(|b| !b.4).count(), p.breaks.len(), p.coarse);
            }
            if out.len() > 1 { out.push(',') }
            let runs: Vec<String> = p.runs.iter().map(|r| format!("[{}]", r.iter().map(|p| format!("[{:?},{:?}]", p.0, p.1)).collect::<Vec<_>>().join(","))).collect();
            let bands: Vec<String> = p.bands.iter().map(|b| format!("[{:?},{:?},{:?},{:?},{}]", b.0, b.1, b.2, b.3, b.4 as u8)).collect();
            out += &format!("{{\"f\":\"{s}\",\"how\":\"{name}\",\"view\":{n:?},\"ms\":{ms},\"evals\":{},\"runs\":[{}],\"bands\":[{}]}}\n", p.evals, runs.join(","), bands.join(","));
        }
        }
    }
    out.push(']');
    std::fs::write(&a[2], out).unwrap();
    println!("total ms: sampled {:.2}, adaptive {:.2}, proven {:.2}", total[0], total[1], total[2]);
}
