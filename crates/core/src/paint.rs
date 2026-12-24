//! Back-to-front order of translucent faces.

use crate::geo::*;
use crate::hidden::*;
use crate::math::*;
use crate::value::*;
use crate::view3::View3;

pub enum Surface {
    Flat(Plane),
    /// Near (`true`) or far side of a sphere
    Ball(V3, f64, bool),
    /// Near or far side of a cone or cylinder
    Round(Solid, bool),
}

/// One area to fill.
pub struct Patch {
    pub pts: Vec<V3>,
    pub scr: Vec<P2>,
    pub bb: Box2,
    pub surface: Surface,
    pub color: u32,
    pub alpha: f32,
}

impl Patch {
    pub fn new(v: &View3, pts: Vec<V3>, surface: Surface, color: u32, alpha: f32) -> Patch {
        let pts = v.front_part(pts);
        let scr: Vec<P2> = pts.iter().map(|&p| v.project(p)).collect();
        Patch { bb: box_of(&scr), pts, scr, surface, color, alpha }
    }
    pub fn flat(v: &View3, pts: Vec<V3>, color: u32, alpha: f32) -> Option<Patch> {
        let pl = polygon_plane(&pts)?;
        (alpha > 0.0).then(|| Patch::new(v, pts, Surface::Flat(pl), color, alpha)).filter(|p| p.pts.len() > 2)
    }
    fn depth(&self, v: &View3, s: P2) -> Option<f64> {
        let l = v.ray(s);
        let t = match &self.surface {
            Surface::Flat(p) => line_plane(&l, p)?,
            Surface::Ball(c, r, near) => {
                let (a, b) = line_sphere(&l, *c, *r)?;
                if *near { a } else { b }
            }
            Surface::Round(s, near) => {
                let ts = line_solid(&l, s);
                *(if *near { ts.first() } else { ts.last() })?
            }
        };
        Some(v.depth(l.at(t)))
    }
}

/// Cuts flat patches along the lines where they go through each other, so that every pair
/// has a clear front and back.
pub fn cut(v: &View3, mut list: Vec<Patch>, tol: f64) -> Vec<Patch> {
    let mut done: Vec<Patch> = vec![];
    let mut budget = 400;
    while let Some(p) = list.pop() {
        let mut pieces = vec![p];
        for q in done.iter().chain(&list) {
            let mut next = vec![];
            for p in pieces {
                match (budget > 0).then(|| split(v, &p, q, tol)).flatten() {
                    Some([a, b]) => {
                        budget -= 1;
                        next.extend([a, b]);
                    }
                    None => next.push(p),
                }
            }
            pieces = next;
        }
        done.append(&mut pieces);
    }
    done
}

fn split(v: &View3, p: &Patch, q: &Patch, tol: f64) -> Option<[Patch; 2]> {
    let (Surface::Flat(a), Surface::Flat(b)) = (&p.surface, &q.surface) else { return None };
    if !overlap(&p.bb, &q.bb) {
        return None;
    }
    let side = |pl: &Plane, pts: &[V3]| {
        let (lo, hi) = pts.iter().map(|&x| pl.dist(x)).fold((0.0f64, 0.0f64), |(l, h), d| (l.min(d), h.max(d)));
        lo < -tol && hi > tol
    };
    if !side(b, &p.pts) || !side(a, &q.pts) {
        return None;
    }
    // Do both outlines really reach the common line at the same place?
    let l = plane_plane(a, b)?;
    let spans = |pts: &[V3], pl: &Plane| {
        let mut t: Vec<f64> = (0..pts.len())
            .filter_map(|i| {
                let (x, y) = (pts[i], pts[(i + 1) % pts.len()]);
                let (dx, dy) = (pl.dist(x), pl.dist(y));
                ((dx >= 0.0) != (dy >= 0.0)).then(|| l.param(x.lerp(y, dx / (dx - dy))))
            })
            .collect();
        t.sort_by(f64::total_cmp);
        t.as_chunks::<2>().0.iter().map(|c| (c[0], c[1])).collect::<Vec<_>>()
    };
    let (s, t) = (spans(&p.pts, b), spans(&q.pts, a));
    let min = tol / l.d.len();
    if !s.iter().any(|x| t.iter().any(|y| x.1.min(y.1) - x.0.max(y.0) > min)) {
        return None;
    }
    let half = |sign: f64| {
        let mut out = vec![];
        for i in 0..p.pts.len() {
            let (x, y) = (p.pts[i], p.pts[(i + 1) % p.pts.len()]);
            let (dx, dy) = (b.dist(x) * sign, b.dist(y) * sign);
            if dx >= 0.0 {
                out.push(x);
            }
            if (dx >= 0.0) != (dy >= 0.0) {
                out.push(x.lerp(y, dx / (dx - dy)));
            }
        }
        Patch::new(v, out, Surface::Flat(*a), p.color, p.alpha)
    };
    Some([half(1.0), half(-1.0)])
}

/// Positive if `a` is in front of `b` where they overlap on the screen.
fn compare(v: &View3, a: &Patch, b: &Patch, tol: f64) -> f64 {
    let diff = |s: P2| match (a.depth(v, s), b.depth(v, s)) {
        (Some(x), Some(y)) if (x - y).abs() > tol => x - y,
        _ => 0.0,
    };
    for (p, q) in [(a, b), (b, a)] {
        for &s in &p.scr {
            if s[0] >= q.bb[0] && s[0] <= q.bb[2] && s[1] >= q.bb[1] && s[1] <= q.bb[3] && crate::view::inside(&q.scr, s) {
                let d = diff(s);
                if d != 0.0 {
                    return d;
                }
            }
        }
    }
    for i in 0..a.scr.len() {
        let (p, q) = (a.scr[i], a.scr[(i + 1) % a.scr.len()]);
        if !overlap(&box_of(&[p, q]), &b.bb) {
            continue;
        }
        for j in 0..b.scr.len() {
            let (r, s) = (b.scr[j], b.scr[(j + 1) % b.scr.len()]);
            let k = (q[0] - p[0]) * (s[1] - r[1]) - (q[1] - p[1]) * (s[0] - r[0]);
            if k.abs() < 1e-9 {
                continue;
            }
            let t = ((r[0] - p[0]) * (s[1] - r[1]) - (r[1] - p[1]) * (s[0] - r[0])) / k;
            let u = ((r[0] - p[0]) * (q[1] - p[1]) - (r[1] - p[1]) * (q[0] - p[0])) / k;
            if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
                let d = diff([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]);
                if d != 0.0 {
                    return d;
                }
            }
        }
    }
    0.0
}

/// Indices of the patches from back to front.
pub fn order(v: &View3, list: &[Patch], tol: f64) -> Vec<usize> {
    let n = list.len();
    let mut after: Vec<Vec<usize>> = vec![vec![]; n];
    let mut waits = vec![0usize; n];
    for i in 0..n {
        for j in 0..i {
            if !overlap(&list[i].bb, &list[j].bb) {
                continue;
            }
            let d = compare(v, &list[i], &list[j], tol);
            if d != 0.0 {
                let (back, front) = if d > 0.0 { (j, i) } else { (i, j) };
                after[back].push(front);
                waits[front] += 1;
            }
        }
    }
    let depth: Vec<f64> = list
        .iter()
        .map(|p| p.pts.iter().map(|&q| v.depth(q)).sum::<f64>() / p.pts.len().max(1) as f64)
        .collect();
    let mut left: Vec<usize> = (0..n).collect();
    let mut out = Vec::with_capacity(n);
    while !left.is_empty() {
        // Nothing waits behind it; in a cycle take the one with the fewest left.
        let k = (0..left.len())
            .min_by(|&a, &b| {
                let (a, b) = (left[a], left[b]);
                waits[a].cmp(&waits[b]).then(depth[a].total_cmp(&depth[b])).then(a.cmp(&b))
            })
            .unwrap_or(0);
        let i = left.swap_remove(k);
        for &j in &after[i] {
            waits[j] = waits[j].saturating_sub(1);
        }
        out.push(i);
    }
    out
}
