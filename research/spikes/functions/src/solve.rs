//! Zeros, extrema and integrals with a proof, or an honest "not sure".

use crate::interval::*;
use crate::jet::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sure {
    /// Proven: exactly one zero in the interval, where the function changes its sign
    Yes,
    /// The function touches 0 as far as the numbers of the machine can tell: `(x-1)^2`
    Touch,
    /// Neither proven nor excluded
    Maybe,
}

/// Coefficients of the `d`-th derivative and its derivative
fn der<const N: usize>(j: &Jet<N>, d: usize) -> (I, I) {
    let fac = |n: usize| (1..=n).map(|v| v as f64).product::<f64>();
    (j.c[d].scale(fac(d)), j.c[d + 1].scale(fac(d + 1)))
}

/// The same, but much narrower: the Taylor polynomial at the middle plus the largest rest.
fn tight<const N: usize>(at: &Jet<N>, j: &Jet<N>, d: usize, h: I) -> (I, I) {
    let (mut g, mut dg) = der(j, d);
    if !(j.def && j.cont) || (j.smooth as usize) < N { return (g, dg) }
    let sum = |d: usize| {
        let binom = |n: usize| (n - d + 1..=n).map(|v| v as f64).product::<f64>();
        let mut s = ZERO;
        for k in (d..N).rev() { s = s.mul(h).add(if k == N - 1 { j.c[k] } else { at.c[k] }.scale(binom(k))) }
        s
    };
    (g, dg) = (g.and(sum(d)), dg.and(sum(d + 1)));
    (g, dg)
}

pub struct Zeros { pub list: Vec<(I, Sure)>, pub evals: usize, pub complete: bool }

/// All zeros of the `d`-th derivative in the interval: 0 for zeros, 1 for extrema, 2 for
/// inflection points.
pub fn zeros<const N: usize>(f: &F, par: &[f64], d: usize, a: f64, b: f64) -> Zeros {
    assert!(N >= d + 3);
    let mut z = Zeros { list: vec![], evals: 0, complete: true };
    let tiny = (b - a) * 1e-15;
    let mut rest: Vec<(f64, f64)> = vec![];
    // Slightly wider steps than round ones, so that zeros do not sit on the seams
    let n = 16;
    let at = |i: usize| if i == 0 { a } else if i == n { b } else { a + (b - a) * (i as f64 + 0.137) / n as f64 };
    let mut todo: Vec<(f64, f64)> = (0..n).rev().map(|i| (at(i), at(i + 1))).collect();
    let sign = |x: f64, z: &mut Zeros| {
        z.evals += 1;
        let v = der(&f.jet::<N>(I::at(x), par), d).0;
        if v.is_empty() { None } else if v.lo > 0.0 { Some(1) } else if v.hi < 0.0 { Some(-1) } else { Some(0) }
    };
    while let Some((l, r)) = todo.pop() {
        if z.evals > 200_000 { z.complete = false; break }
        z.evals += 1;
        let j = f.jet::<N>(I::new(l, r), par);
        if j.c[0].is_empty() { continue }
        z.evals += 1;
        let m = l + (r - l) * 0.5;
        let at = f.jet::<N>(I::at(m), par);
        let (g, dg) = tight(&at, &j, d, I::new(l, r).sub(I::at(m)));
        if g.is_empty() || !g.has(0.0) || d == 0 && j.nz { continue }
        if j.def && j.cont && !dg.has(0.0) && dg.width() < f64::INFINITY {
            // Rising or falling: one zero at most.
            match (sign(l, &mut z), sign(r, &mut z)) {
                (Some(p), Some(q)) if p * q > 0 => continue,
                (Some(p), Some(q)) if p * q < 0 => { let x = newton::<N>(f, par, d, I::new(l, r), &mut z.evals); z.list.push((x, Sure::Yes)); continue }
                (Some(p), Some(q)) if p == 0 || q == 0 => {
                    // On the seam or within rounding: look a little further, on both sides.
                    let w = (r - l) * 0.01 + 1e-15 * l.abs().max(r.abs());
                    let (u, v) = (if p == 0 { l - w } else { l }, if q == 0 { r + w } else { r });
                    let k = f.jet::<N>(I::new(u, v), par);
                    let same = k.def && k.cont && !der(&k, d).1.has(0.0);
                    if same && let (Some(p), Some(q)) = (sign(u, &mut z), sign(v, &mut z)) && p * q < 0 {
                        let x = newton::<N>(f, par, d, I::new(u, v), &mut z.evals);
                        if x.hi >= a && x.lo <= b && z.list.last().is_none_or(|p| p.0.hi < x.lo) { z.list.push((x, Sure::Yes)) }
                        continue;
                    }
                }
                _ => {}
            }
        }
        // Below the rounding errors, further steps show nothing new.
        let noise = der(&at, d).0;
        let lost = noise.has(0.0) && noise.width() > 0.0 && g.width() < 4.0 * noise.width();
        if r - l < tiny || m <= l || m >= r || lost { rest.push((l, r)); continue }
        todo.push((m, r));
        todo.push((l, m));
    }
    // What could not be decided, in groups
    let mut i = 0;
    while i < rest.len() {
        let (l, mut r) = rest[i];
        while i + 1 < rest.len() && rest[i + 1].0 <= r + tiny { i += 1; r = rest[i].1 }
        i += 1;
        let x = I::new(l, r).widened(tiny);
        let j = f.jet::<N>(x, par);
        if !(j.def && j.cont) {
            // The edge of the domain, or a tear. An extremum needs the function on both sides.
            let near = der(&f.jet::<N>(I::new(l, r), par), 0).0;
            if d == 0 && near.has(0.0) && near.width() < 1e-3 { z.list.push((x, Sure::Maybe)) }
            continue;
        }
        // The rounding errors of a zero that is already known?
        let known = z.list.iter().any(|p| {
            let u = p.0.or(x);
            u.width() < (r - l) + 1e-9 * (b - a) && !der(&f.jet::<N>(u, par), d).1.has(0.0)
        });
        if known { continue }
        // Does the next derivative have exactly one zero here, and is the function 0 there?
        let mut found = Sure::Maybe;
        let mut at = x;
        for k in [1e-14, 1e-12, 1e-10, 1e-8, 1e-6] {
            let w = x.widened(k * (b - a));
            let j = f.jet::<N>(w, par);
            z.evals += 3;
            let sign = |x: f64| der(&f.jet::<N>(I::at(x), par), d).1;
            let (p, q) = (sign(w.lo), sign(w.hi));
            if j.def && j.cont && !der(&j, d + 1).1.has(0.0) && (p.hi < 0.0 && q.lo > 0.0 || p.lo > 0.0 && q.hi < 0.0) {
                at = newton::<N>(f, par, d + 1, w, &mut z.evals);
                if der(&f.jet::<N>(at, par), d).0.has(0.0) { found = Sure::Touch } else { at = NONE }
                break;
            }
        }
        if !at.is_empty() { z.list.push((at, found)) }
    }
    z.list.sort_by(|p, q| p.0.lo.total_cmp(&q.0.lo));
    z
}

/// Narrows the only zero in `x`, never losing it: interval Newton steps, or halving.
fn newton<const N: usize>(f: &F, par: &[f64], d: usize, mut x: I, evals: &mut usize) -> I {
    let value = |x: f64| f.jet::<N>(I::at(x), par);
    let side = |g: I| if g.lo > 0.0 { 1 } else if g.hi < 0.0 { -1 } else { 0 };
    let left = side(der(&value(x.lo), d).0);
    for _ in 0..200 {
        let m = x.mid();
        *evals += 2;
        let at = value(m);
        let g = der(&at, d).0;
        let dg = tight(&at, &f.jet::<N>(x, par), d, x.sub(I::at(m))).1;
        let mut new = I::at(m).sub(g.div(dg)).and(x);
        if new.is_empty() || new.width() > x.width() * 0.5 {
            // Its sign in the middle tells the half.
            new = match side(g) * left {
                1 => I::new(m, x.hi),
                -1 => I::new(x.lo, m),
                _ => new,
            };
        }
        if new.is_empty() || new.width() >= x.width() * 0.99 { break }
        x = new;
    }
    x
}

/// The integral as an interval that surely contains it, or nothing if the function has gaps or
/// grows beyond all bounds there.
pub fn integral(f: &F, par: &[f64], a: f64, b: f64, tol: f64) -> (Option<I>, usize) {
    const N: usize = 14;
    let (mut sum, mut evals) = (ZERO, 0);
    let mut todo = vec![(a, b)];
    while let Some((l, r)) = todo.pop() {
        evals += 1;
        if evals > 40_000 { return (None, evals) }
        let (m, h) = (l + (r - l) * 0.5, I::at(r).sub(I::at(l)).scale(0.5));
        let (mut c, mut x) = (f.jet::<N>(I::at(m), par), f.jet::<N>(I::new(l, r), par));
        let mut top = N - 2;
        if !x.def && r - l < 1.0 {
            // 0/0 at a round number?
            let u = 10f64.powf((r - l).log10().ceil());
            let p = if l <= 0.0 && r >= 0.0 { 0.0 } else { (m / u).round() * u };
            if p >= l && p <= r && f.is_hole(p, par) {
                (c, x, top) = (f.jet_at::<N>(I::at(m), p, par), f.jet_at::<N>(I::new(l, r), p, par), N - 4);
                if m != p { c = f.jet::<N>(I::at(m), par) }
            }
        }
        if r - l < 1e-13 * (b - a) {
            // Bounded: too narrow to matter. Unbounded: no value, or not provable this way.
            if x.c[0].width() < f64::INFINITY { sum = sum.add(x.c[0].or(ZERO).mul(h).scale(2.0)); continue }
            return (None, evals);
        }
        if x.def && x.c[0].width() * (r - l) <= tol * 1e-3 {
            // Too narrow to matter, also with a jump inside
            sum = sum.add(x.c[0].mul(h).scale(2.0));
            continue;
        }
        if x.def && x.cont {
            // Taylor polynomial at the middle, whose odd parts cancel, and the largest rest
            let mut s = ZERO;
            for k in (0..top).step_by(2) { s = s.add(c.c[k].mul(h.powi(k as u32 + 1)).div(I::at(k as f64 + 1.0))) }
            s = s.add(x.c[top].mul(h.powi(top as u32 + 1)).div(I::at(top as f64 + 1.0)));
            let s = s.scale(2.0);
            let small = tol * ((r - l) / (b - a)).max(1e-3);
            if s.width() <= small { sum = sum.add(s); continue }
        }
        if m <= l || m >= r { return (None, evals) }
        todo.push((m, r));
        todo.push((l, m));
    }
    (Some(sum), evals)
}

/// The usual way: look for changes of sign between samples, then narrow them down.
pub fn guessed(f: &F, a: f64, b: f64, n: usize) -> Vec<f64> {
    let mut out = vec![];
    let at = |i: usize| a + (b - a) * i as f64 / n as f64;
    for i in 0..n {
        let (mut l, mut r) = (at(i), at(i + 1));
        let (p, q) = (f.val(l, &[]), f.val(r, &[]));
        if p == 0.0 { out.push(l); continue }
        if !(p * q < 0.0) { continue }
        for _ in 0..60 {
            let m = (l + r) * 0.5;
            if f.val(m, &[]) * p > 0.0 { l = m } else { r = m }
        }
        out.push(l);
    }
    if f.val(b, &[]) == 0.0 { out.push(b) }
    out
}

/// The usual way: Gauss-Legendre with 5 points on halves until two results agree
pub fn guessed_integral(f: &F, a: f64, b: f64) -> f64 {
    fn g(f: &F, a: f64, b: f64) -> f64 {
        let (m, h) = ((a + b) * 0.5, (b - a) * 0.5);
        [(0.0, 0.568_888_888_888_888_9), (0.538_469_310_105_683_1, 0.478_628_670_499_366_47), (0.906_179_845_938_664, 0.236_926_885_056_189_1)]
            .iter().map(|&(x, w)| if x == 0.0 { w * f.val(m, &[]) } else { w * (f.val(m - h * x, &[]) + f.val(m + h * x, &[])) }).sum::<f64>() * h
    }
    fn go(f: &F, a: f64, b: f64, whole: f64, depth: u32) -> f64 {
        let m = (a + b) * 0.5;
        let (l, r) = (g(f, a, m), g(f, m, b));
        if (l + r - whole).abs() < 1e-11 * (1.0 + whole.abs()) || depth > 30 { l + r } else { go(f, a, m, l, depth + 1) + go(f, m, b, r, depth + 1) }
    }
    go(f, a, b, g(f, a, b), 0)
}
