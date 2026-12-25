//! Graphs that are proven, not guessed: a piece is only drawn as a line when the second derivative
//! shows that the line is nowhere further than `TOL` pixels from the graph.

use crate::interval::*;
use crate::jet::*;

pub const TOL: f64 = 0.25;

#[derive(Clone, Copy, Debug)]
pub struct View { pub x0: f64, pub x1: f64, pub y0: f64, pub y1: f64, pub w: f64, pub h: f64 }

#[derive(Clone, Debug, Default)]
pub struct Plot {
    /// Lines in units of the figure
    pub runs: Vec<Vec<(f64, f64)>>,
    /// Columns that the graph fills: from x, to x, lowest, highest, proven to be that high
    pub bands: Vec<(f64, f64, f64, f64, bool)>,
    /// Places where the graph is torn: poles, jumps
    pub breaks: Vec<(f64, f64)>,
    pub evals: usize,
    /// Points where the numbers of the machine are too coarse for the zoom
    pub coarse: usize,
}

struct Job<'a> {
    f: &'a F, par: &'a [f64], v: View, sx: f64, sy: f64,
    out: Plot, run: Vec<(f64, f64)>, last: Option<(f64, f64)>,
    budget: usize, doubts: f64, cell: bool,
    /// Points where the formula is 0/0 with a limit
    holes: Vec<f64>,
}

pub fn plot(f: &F, par: &[f64], v: View) -> Plot {
    let mut j = Job { f, par, v, sx: v.w / (v.x1 - v.x0), sy: v.h / (v.y1 - v.y0), out: Plot::default(), run: vec![], last: None, budget: 0, doubts: 0.0, cell: false, holes: vec![] };
    j.find_holes();
    let n = 32;
    let at = |i: usize| v.x0 + (v.x1 - v.x0) * i as f64 / n as f64;
    for i in 0..n { j.go(at(i), at(i + 1)); }
    j.cut();
    j.out
}

impl Job<'_> {
    fn cut(&mut self) {
        if self.run.len() > 1 { let r = std::mem::take(&mut self.run); self.out.runs.push(r) } else { self.run.clear() }
    }
    fn find_holes(&mut self) {
        if !self.f.0.contains(&Op::Div) { return }
        let w = self.v.x1 - self.v.x0;
        let step = 10f64.powf((w / 20.0).log10().ceil());
        let (a, b) = ((self.v.x0 / step).floor() as i64, (self.v.x1 / step).ceil() as i64);
        for i in a..=b {
            let p = i as f64 * step;
            if self.f.is_hole(p, self.par) { self.holes.push(p) }
        }
        self.out.evals += (b - a) as usize;
    }
    /// The point of the graph at `x`, or right beside it, towards `to`, if there is none
    fn point(&mut self, x: f64, to: f64) -> (f64, f64) {
        if let Some(p) = self.last && p.0 == x { return p }
        self.out.evals += 1;
        let mut y = self.f.jet::<1>(I::at(x), self.par).c[0];
        if y.is_empty() { y = self.f.jet_at::<6>(I::at(x), x, self.par).c[0] }
        if y.is_empty() {
            let x = x + (to - x) * 1e-6;
            return (x, self.f.jet::<1>(I::at(x), self.par).c[0].mid());
        }
        self.last = Some((x, y.mid()));
        (x, y.mid())
    }
    fn line(&mut self, a: f64, b: f64) {
        let (p, q) = (self.point(a, b), self.point(b, a));
        if self.run.last().is_none_or(|r| r.0 != p.0) { self.cut(); self.run.push(p) }
        self.run.push(q);
    }
    /// Is the piece settled?
    fn try_piece(&mut self, a: f64, b: f64) -> bool {
        let x = I::new(a, b);
        self.out.evals += 1;
        let j = self.f.jet::<3>(x, self.par);
        if self.settle(a, b, j) { return true }
        let near = self.holes.iter().copied().min_by(|p, q| (p - x.mid()).abs().total_cmp(&(q - x.mid()).abs()));
        if let Some(p) = near && (p - x.mid()).abs() < 64.0 * (b - a) {
            self.out.evals += 3;
            let j = self.f.jet_at::<6>(x, p, self.par);
            return self.settle(a, b, j);
        }
        false
    }
    fn settle<const N: usize>(&mut self, a: f64, b: f64, j: Jet<N>) -> bool {
        let y = j.c[0];
        if y.is_empty() { self.cut(); return true }
        let m = TOL / self.sy;
        if y.lo > self.v.y1 + m || y.hi < self.v.y0 - m { self.cut(); return true }
        let h = b - a;
        let px = h * self.sx;
        if j.def && j.cont && y.width() < f64::INFINITY {
            let s = j.c[1].mig() * self.sy / self.sx;
            let e = j.c[2].mag() * h * h * 0.25 * self.sy / (1.0 + s * s).sqrt();
            // In half a pixel, a rising or falling graph cannot be anywhere else either.
            if e <= TOL || px <= 0.5 && s > 0.0 { self.line(a, b); return true }
            if px <= 0.5 && y.width() * self.sy > 2.0 && self.dense(a, b, y) { return true }
        }
        if px <= TOL && y.width() * self.sy <= TOL {
            // All of it fits in a quarter of a pixel. Is there anything?
            self.out.evals += 3;
            let there = |x: f64| !self.f.jet::<1>(I::at(x), self.par).c[0].is_empty();
            if !(j.def || there(a) || there(b) || there(a + h * 0.5)) { self.cut(); return true }
            if self.run.last().is_some_and(|q| (q.0 - a).abs() * self.sx > 0.01) { self.cut() }
            self.run.push((a, y.mid()));
            self.run.push((b, y.mid()));
            self.last = Some((b, y.mid()));
            return true;
        }
        false
    }
    /// A column that the graph crosses many times: it fills everything from the lowest to the
    /// highest value, because it has no gaps there.
    fn dense(&mut self, a: f64, b: f64, y: I) -> bool {
        let c = |v: f64| v.clamp(self.v.y0, self.v.y1);
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for i in 0..96 {
            // No regular steps, which could always hit the same phase
            let v = self.f.val(a + (b - a) * ((i as f64 + 0.5) * 0.618_033_988_749_895).fract(), self.par);
            (lo, hi) = (lo.min(v), hi.max(v));
            if (c(y.lo) - c(lo)).abs() * self.sy < 0.5 && (c(y.hi) - c(hi)).abs() * self.sy < 0.5 {
                self.out.evals += i / 4;
                let m = a + (b - a) * 0.5;
                if self.run.last().is_some_and(|q| (q.0 - a).abs() * self.sx > 0.5) { self.cut() }
                self.run.push((m, lo));
                self.run.push((m, hi));
                self.last = None;
                return true;
            }
        }
        self.out.evals += 24;
        false
    }
    fn go(&mut self, a: f64, b: f64) {
        if self.cell {
            if self.budget == 0 || self.doubts > 0.01 { self.doubts = 99.0; return }
            self.budget -= 1;
        }
        if self.try_piece(a, b) { return }
        let px = (b - a) * self.sx;
        let m = a + (b - a) * 0.5;
        if self.cell && (px <= 1e-4 || m <= a || m >= b) {
            self.doubts += px;
            self.cut();
            self.out.breaks.push((a, b));
            return;
        }
        if !self.cell && px <= 0.5 {
            // Enough is enough: what is left is drawn from samples and marked as unsure.
            if self.out.evals > 60_000 { self.cut(); return self.band(a, b) }
            // Are the numbers of the machine fine enough for this zoom?
            let y = self.f.jet::<1>(I::at(m), self.par).c[0];
            if y.width() < f64::INFINITY && y.width() * self.sy > TOL {
                self.out.coarse += 1;
                self.cut();
                if y.lo < self.v.y1 && y.hi > self.v.y0 { self.out.bands.push((a, b, y.lo.max(self.v.y0), y.hi.min(self.v.y1), false)) }
                return;
            }
        }
        if !self.cell && px <= 1.0 / 16.0 {
            let (runs, breaks, run) = (self.out.runs.len(), self.out.breaks.len(), self.run.clone());
            (self.cell, self.budget, self.doubts) = (true, 600, 0.0);
            self.go(a, m);
            self.go(m, b);
            self.cell = false;
            if self.doubts > 0.01 {
                self.out.runs.truncate(runs);
                self.out.breaks.truncate(breaks);
                self.run = run;
                self.cut();
                self.band(a, b);
            }
            return;
        }
        self.go(a, m);
        self.go(m, b);
    }
    /// A column that could not be settled. Only a function without gaps surely takes all values
    /// between two others; with gaps, just the neighbourhood of its samples is drawn.
    fn band(&mut self, a: f64, b: f64) {
        let j = self.f.jet::<1>(I::new(a, b), self.par);
        let y = j.c[0];
        let whole = j.def && j.cont;
        let n = if whole { 64 } else { 256 };
        // No regular steps, which could always hit the same phase
        let mut v: Vec<f64> = (0..n).map(|i| self.f.val(a + (b - a) * ((i as f64 + 0.5) * 0.618_033_988_749_895).fract(), self.par)).filter(|v| v.is_finite()).collect();
        self.out.evals += 1 + n / 4;
        v.sort_by(f64::total_cmp);
        let (y0, y1) = (self.v.y0, self.v.y1);
        let c = |v: f64| v.clamp(y0, y1);
        if let (true, Some(&lo), Some(&hi)) = (whole, v.first(), v.last()) {
            let sure = (c(y.lo) - c(lo)).abs() * self.sy < 1.0 && (c(y.hi) - c(hi)).abs() * self.sy < 1.0;
            if lo <= y1 && hi >= y0 { self.out.bands.push((a, b, c(if sure { y.lo } else { lo }), c(if sure { y.hi } else { hi }), sure)) }
            return;
        }
        v.retain(|v| (y0..=y1).contains(v));
        if v.is_empty() { self.out.breaks.push((a, b)) }
        for g in v.chunk_by(|p, q| (q - p) * self.sy < 0.1 * self.v.h) { self.out.bands.push((a, b, g[0], g[g.len() - 1], false)) }
    }
}

/// What most programs do: one value for each pixel, joined by lines.
pub fn sampled(f: &F, par: &[f64], v: View) -> Plot {
    let mut p = Plot::default();
    let n = v.w as usize;
    let mut run = vec![];
    for i in 0..=n {
        let x = v.x0 + (v.x1 - v.x0) * i as f64 / n as f64;
        let y = f.val(x, par);
        if y.is_finite() { run.push((x, y)) } else if !run.is_empty() { p.runs.push(std::mem::take(&mut run)) }
    }
    p.evals = n + 1;
    if run.len() > 1 { p.runs.push(run) }
    p
}

/// The usual improvement: more points where the line bends, and a cut where a tiny step still
/// makes a large jump.
pub fn adaptive(f: &F, par: &[f64], v: View) -> Plot {
    let (sx, sy) = (v.w / (v.x1 - v.x0), v.h / (v.y1 - v.y0));
    let mut p = Plot::default();
    struct S<'a> { f: &'a F, par: &'a [f64], sx: f64, sy: f64, h: f64, p: Plot, run: Vec<(f64, f64)> }
    impl S<'_> {
        fn cut(&mut self) { if self.run.len() > 1 { let r = std::mem::take(&mut self.run); self.p.runs.push(r) } self.run.clear() }
        fn go(&mut self, a: (f64, f64), b: (f64, f64), depth: u32) {
            let x = a.0 + (b.0 - a.0) * 0.5;
            let m = (x, self.f.val(x, self.par));
            self.p.evals += 1;
            let ok = |v: f64| v.is_finite();
            if !ok(a.1) && !ok(m.1) && !ok(b.1) { return self.cut() }
            let bend = ((a.1 + b.1) * 0.5 - m.1).abs() * self.sy / (1.0 + ((b.1 - a.1) * self.sy / ((b.0 - a.0) * self.sx)).powi(2)).sqrt();
            if ok(bend) && bend < 0.25 && depth > 0 {
                if self.run.is_empty() { self.run.push(a) }
                self.run.push(b);
                return;
            }
            if depth > 12 {
                if ok(a.1) && ok(b.1) && (a.1 - b.1).abs() * self.sy < self.h { if self.run.is_empty() { self.run.push(a) } self.run.push(b) } else { self.cut() }
                return;
            }
            self.go(a, m, depth + 1);
            self.go(m, b, depth + 1);
        }
    }
    let mut s = S { f, par, sx, sy, h: v.h, p: Plot::default(), run: vec![] };
    let n = 100;
    let at = |i: usize| { let x = v.x0 + (v.x1 - v.x0) * i as f64 / n as f64; (x, f.val(x, par)) };
    for i in 0..n { s.go(at(i), at(i + 1), 0) }
    s.cut();
    std::mem::swap(&mut p, &mut s.p);
    p
}
