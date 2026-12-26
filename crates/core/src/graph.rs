//! Graphs of functions that are proven, not guessed: a piece is only drawn as a line when the
//! second derivative shows that the line is nowhere further than a quarter of a pixel from the graph.
//!
//! Places where a graph can be torn (poles, jumps, missing points, ends of the domain) are looked
//! for first. What the graph does beside them comes from [`crate::limits`].

use crate::formula::{Jet, Tape, is_over, work};
use crate::interval::*;
use crate::limits::*;
use crate::rational::Q;

/// How far a line may be from the graph, in pixels
pub const TOL: f64 = 0.25;
/// How much work (see [`work`]) a graph may be. Beyond this the rest is drawn from samples, and marked as unsure: a slow
/// phone needs about a second for it.
const ENOUGH: u64 = 70_000_000;
/// For these samples
const SAMPLES: u64 = 20_000_000;
/// For the places where it can be torn
const TORN: u64 = 40_000_000;

/// Places within this part of a pixel are drawn as one.
const NARROW: f64 = 0.01;

/// The part of the plane that is drawn
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
    /// Pixels per unit
    pub sx: f64,
    pub sy: f64,
}

/// A column that the graph fills
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
    /// Proven, or drawn from samples?
    pub sure: bool,
}

/// An end of the graph, or a missing point
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub x: f64,
    pub y: f64,
    /// The point does not belong to the graph.
    pub open: bool,
    pub sure: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Plot {
    /// Lines in units of the figure
    pub runs: Vec<Vec<(f64, f64)>>,
    pub bands: Vec<Band>,
    pub marks: Vec<Mark>,
    /// Columns where the numbers of the machine are too coarse for the zoom
    pub coarse: usize,
    pub evals: usize,
}

/// A place where the graph is or could be torn
#[derive(Clone, Copy, Debug)]
pub struct Special {
    pub p: Point,
    /// The value at the place itself
    pub here: Side,
    /// Left and right of it
    pub sides: [Side; 2],
    /// More could happen right beside it, closer than anybody can see.
    pub doubt: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Tears {
    /// From left to right
    pub list: Vec<Special>,
    /// Parts of the axis with more places than could be looked at
    pub crowds: Vec<I>,
    pub evals: usize,
}

impl Special {
    fn new(t: &Tape, p: Point, size: f64) -> Special {
        let side = |dir| look_in(t, Place::Beside(p, dir), size, f64::INFINITY);
        Special { p, here: look(t, Place::On(p)), sides: [side(-1), side(1)], doubt: false }
    }
    /// Is the graph continuous there, as far as known?
    pub fn joined(&self) -> bool {
        let Lim::At(v) = self.here.lim else { return false };
        self.sides.iter().all(|s| matches!(s.lim, Lim::At(l) if !l.and(v).is_empty()))
    }
    /// Is it the same that happens there, at places that are no fractions?
    fn looks_like(&self, o: &Special) -> bool {
        let same = |a: &Side, b: &Side| match (a.lim, b.lim) {
            (Lim::At(a), Lim::At(b)) => !a.and(b).is_empty(),
            (a, b) => a == b,
        };
        !self.p.q.known() && !o.p.q.known() && same(&self.here, &o.here) && self.sides.iter().zip(&o.sides).all(|(a, b)| same(a, b))
    }
    /// Does surely nothing happen there?
    fn calm(&self) -> bool {
        self.joined() && self.sure() && !self.doubt
    }
    /// Does surely something happen there, and is everything about it known?
    fn firm(&self) -> bool {
        !self.joined() && !self.gap() && self.sure() && !self.doubt
    }
    /// Is there surely nothing, neither at the place nor beside it?
    fn gap(&self) -> bool {
        self.sure() && [&self.here, &self.sides[0], &self.sides[1]].iter().all(|s| s.lim == Lim::Undefined)
    }
    /// Is everything about this place proven?
    pub fn known(&self) -> bool {
        self.sure() && !self.doubt
    }
    fn sure(&self) -> bool {
        self.here.sure && self.sides.iter().all(|s| s.sure)
    }
    pub fn x(&self) -> f64 {
        let i = self.p.i;
        if self.p.q.known() || i.width() > 1e-13 * i.mag() { i.mid() } else { i.simplest() }
    }
    /// The same place in a narrower interval: what is proven for both sides tells for most numbers in there on which side
    /// they lie.
    fn narrowed(mut self, t: &Tape) -> Special {
        let can = |s: &Side, j: &Jet| match s.lim {
            Lim::Undefined => !j.def,
            _ => !j.is_none() && !(s.whole && j.c[0].and(s.all).is_empty()) && !(s.sign != 0 && j.c[0].sign() == -s.sign),
        };
        let I { lo, hi } = self.p.i;
        if self.p.q.known() || !self.sides.iter().all(|s| s.sure && s.reach > hi - lo) {
            return self;
        }
        for (k, dir) in [-1, 1].into_iter().enumerate() {
            // From the last number that is surely on this side to the first one that may not be
            let (mut on, mut off) = if dir < 0 { (lo, hi) } else { (hi, lo) };
            for _ in 0..80 {
                let m = on + (off - on) * 0.5;
                if m == on || m == off {
                    break;
                }
                let j = t.jet(I::at(m), 1);
                if can(&self.sides[k], &j) && !can(&self.sides[1 - k], &j) { on = m } else { off = m }
            }
            if dir < 0 { self.p.i.lo = on } else { self.p.i.hi = on }
        }
        if self.p.i.lo > self.p.i.hi {
            self.p.i = I { lo, hi };
        }
        self
    }
    /// A place that is too narrow for the numbers of the machine, like the top of a wave in
    /// `floor(sin(x))`: what is there is not known, only what they suggest.
    fn guess(t: &Tape, i: I) -> Special {
        let side = |x: f64, y: f64| {
            let lim = if y.is_finite() { Lim::At(I::at(y)) } else { Lim::Undefined };
            let on = i.has(x);
            Side { lim, sure: false, rise: 0, flat: false, sign: 0, reach: if on { 0.0 } else { f64::MIN_POSITIVE }, whole: !on, all: I::at(y), slant: None, q: Q::NONE, tries: 0 }
        };
        let at = |x: f64| side(x, t.val(x));
        let sides = [at(i.lo.next_down()), at(i.hi.next_up())];
        // The place itself is where the values are different from those around it.
        let x: Vec<f64> = (0..=256).map(|k| i.lo + i.width() * f64::from(k) / 256.0).collect();
        let other: Vec<f64> = x.into_iter().filter(|&x| sides.iter().all(|s| s.lim != at(x).lim)).collect();
        let mid = match other[..] {
            [] => i.mid(),
            [a, ..] => a + (other[other.len() - 1] - a) * 0.5,
        };
        let here = other.iter().copied().min_by(|a, b| (a - mid).abs().total_cmp(&(b - mid).abs())).unwrap_or(mid);
        // Around it, so that its middle is the place
        let w = (here - i.lo).max(i.hi - here);
        let p = if other.is_empty() { i } else { I::new(here - w, here + w) };
        Special { p: Point { i: p, q: Q::NONE }, here: at(here), sides, doubt: true }
    }
}

/// Are there many different values, like those of tan(ln(x)) beside 0, and not only two or three steps?
fn wild(t: &Tape, i: I) -> bool {
    let near = (1..200).map(|k| 0.8f64.powi(k)).flat_map(|k| [k, 1.0 - k]);
    let mut v: Vec<f64> = near.map(|k| t.val(i.lo + i.width() * k)).filter(|y| y.is_finite()).collect();
    v.sort_by(f64::total_cmp);
    v.dedup_by(|b, a| *b - *a <= 1e-3 * (1.0 + a.abs()));
    v.len() > 8
}

/// Finds all places between `a` and `b` where the function has gaps, jumps, or an end. Places
/// closer together than `px` can end up in `crowds`.
pub fn tears(t: &Tape, a: f64, b: f64, px: f64) -> Tears {
    let mut r = Tears::default();
    if !t.torn || a >= b {
        return r;
    }
    if !(b - a).is_finite() {
        r.crowds.push(I::new(a, b));
        return r;
    }
    let torn = |l: f64, r: f64| {
        let j = t.jet(I::new(l, r), 1);
        !j.is_none() && !(j.def && j.cont)
    };
    // Groups of neighbouring cells, one pixel wide each, that could be torn
    let mut groups: Vec<I> = vec![];
    let join = |list: &mut Vec<I>, l: f64, r: f64| match list.last_mut() {
        Some(g) if g.hi >= l => g.hi = r,
        _ => list.push(I::new(l, r)),
    };
    let start = work();
    let spent = || if is_over() { TORN + 1 } else { work() - start };
    let mut todo = vec![(a, b)];
    while let Some((l, r0)) = todo.pop() {
        r.evals += 1;
        if !torn(l, r0) {
            continue;
        }
        let m = l + (r0 - l) * 0.5;
        // Between 0 and 10⁻³⁰⁸ there are as many numbers of the machine as between 1 and 2.
        if r0 - l <= px || m <= l || m >= r0 || r.evals > 30_000 || spent() > TORN / 3 {
            join(&mut groups, l, r0);
        } else {
            todo.push((m, r0));
            todo.push((l, m));
        }
    }
    let mut left = 10_000usize;
    // Those that stand alone first: they matter most if there are too many.
    let gap = |i: usize| {
        let next = |k: Option<usize>| k.and_then(|k| groups.get(k)).map_or(f64::INFINITY, |g| (g.lo - groups[i].hi).abs().min((groups[i].lo - g.hi).abs()));
        next(i.checked_sub(1)).min(next(Some(i + 1)))
    };
    let mut order: Vec<usize> = (0..groups.len()).collect();
    order.sort_by(|&i, &k| gap(k).total_cmp(&gap(i)));
    for (i, g) in order.iter().map(|&k| groups[k]).enumerate() {
        if i >= 200 || left == 0 || spent() > TORN {
            r.crowds.push(g);
            continue;
        }
        let mut budget = left.min(if groups.len() > 20 { 300 } else { 1500 });
        let (old, before) = (r.list.len(), budget);
        let mut crowds = vec![];
        refine(t, g, px.max(g.width()) * 2.0, &mut budget, &mut r.list, &mut crowds);
        left -= before - budget;
        r.evals += before - budget;
        if crowds.is_empty() {
            continue;
        }
        let found = &mut r.list[old..];
        let hull = found.iter().map(|s| s.p.i).chain(crowds.iter().copied()).fold(NONE, I::or);
        if hull.width() <= NARROW * px {
            // One place, as far as the numbers of the machine can tell
            if let [one] = found
                && one.p.q.known()
            {
                one.here.sure = false;
                one.doubt = true;
            } else {
                // Rounding makes 1 / cos(sinh(e^x)) unclear in many numbers around a single pole. But where there
                // is more room than that, there can be two places, like 0 and 10^-7 in sign(log(x) + 7).
                let tight = hull.width() <= 64.0 * f64::EPSILON * hull.mig();
                let one = Special::new(t, Point { i: hull, q: Q::NONE }, px);
                // If both sides of a place in there are proven for a longer way than that, there is no other one. The pole of
                // 1/(π^(x − 4) − 0.01) is close to 0, where x has far more digits than x − 4.
                let one = (tight || one.sides.iter().all(|s| s.whole && s.reach > hull.width())).then_some(one);
                r.list.truncate(old);
                if !tight && wild(t, hull) {
                    r.crowds.push(hull);
                } else {
                    r.list.push(one.filter(|s| s.sure() && !s.joined()).map_or_else(|| Special::guess(t, hull), |s| s.narrowed(t)));
                }
            }
        } else if found.len() > 8 {
            // What was found in a crowd helps nobody.
            r.list.truncate(old);
            r.crowds.push(g);
        } else {
            r.crowds.append(&mut crowds);
        }
    }
    r.crowds.sort_by(|p, q| p.lo.total_cmp(&q.lo));
    let crowds = std::mem::take(&mut r.crowds);
    crowds.iter().for_each(|c| join(&mut r.crowds, c.lo, c.hi));
    r.list.sort_by(|p, q| p.p.i.lo.total_cmp(&q.p.i.lo));
    // The same place from two neighbouring cells, or found twice because of rounding
    let mut list: Vec<Special> = vec![];
    for s in std::mem::take(&mut r.list) {
        match list.last_mut() {
            Some(p) if s.p.i.lo <= p.p.i.hi.next_up() && (p.p.q.known() || s.p.q.known()) => {
                // What is proven is better than what seems to be there.
                if !p.firm() && s.firm() || p.calm() || s.p.q.known() && !s.calm() && (s.firm() || !p.firm()) {
                    *p = s;
                }
            }
            Some(p) if s.p.i.hi - p.p.i.lo <= 64.0 * f64::EPSILON * s.p.i.mag() && !(p.p.q.known() && s.p.q.known()) => {
                let q = [&*p, &s].into_iter().find(|s| s.p.q.known() && !s.calm()).map_or(Q::NONE, |s| s.p.q);
                let i = p.p.i.or(s.p.i);
                let doubt = p.doubt || s.doubt;
                let mut one = Special { doubt, ..Special::new(t, if q.known() { Point::frac(q) } else { Point { i, q } }, px) };
                if one.calm() {
                    one = Special::new(t, Point { i, q: Q::NONE }, px);
                }
                one.p.i = i;
                // What is proven for one of them holds only if the place is in there: tan(x) + 1 seems to be 0 in both, but
                // cos(2x)/(tan(x) + 1) has a pole in one of them, and 0/0 in the other one, where the place is.
                if s.firm() && p.calm() {
                    *p = s;
                } else if !(p.firm() && s.calm()) {
                    *p = one;
                }
            }
            // The same jump in numbers side by side: in floor(acos(x − 1)), the place is only as exact as x − 1.
            Some(p) if s.p.i.lo <= p.p.i.hi.next_up() && s.p.i.hi - p.p.i.lo <= NARROW * px && p.looks_like(&s) => {
                p.p.i = p.p.i.or(s.p.i);
                p.doubt |= s.doubt;
                p.sides[1] = s.sides[1];
            }
            _ => list.push(s),
        }
    }
    r.list = list;
    r
}

fn refine(t: &Tape, g: I, size: f64, budget: &mut usize, list: &mut Vec<Special>, crowds: &mut Vec<I>) {
    let mut todo = vec![g];
    let (old, px) = (list.len(), size / 2.0);
    let mut seen: Option<Special> = None;
    let start = work();
    while let Some(g) = todo.pop() {
        if list.len() - old > 4 && list[list.len() - 1].p.i.hi - list[old].p.i.lo < NARROW * px {
            // Dust: this would go on for every number of the machine.
            crowds.push(g);
            crowds.append(&mut todo);
            return;
        }
        // Is it a simple fraction, and is that the only place around?
        let q = Q::within(g);
        if q.known() && t.exact(q).1 {
            let mut s = match seen {
                Some(s) if s.p.q == q => s,
                _ => {
                    *budget = budget.saturating_sub(40);
                    Special::new(t, Point::frac(q), size)
                }
            };
            seen = Some(s);
            // In the middle of a gap, nothing happens. The end of the gap can be close to it, like -0.73908513... in
            // 1 / max(cos(x) + x, 0).
            let gap = s.gap();
            let p = s.p.i;
            let covers = |s: &Side, d: f64| d <= 0.0 || (s.whole || s.lim == Lim::Undefined && s.sure) && s.reach >= d;
            // Both can also be proven piece by piece: x + ln(x) + 20 is 0 close to its end, and its sign is known only up to there.
            let far = |s: &Side, l: f64, r: f64| {
                let out = s.lim == Lim::Undefined && s.sure;
                (out || s.whole && s.reach > 0.0) && (l >= r || Some(t.jet(I::new(l, r), 1)).is_some_and(|j| if out { j.is_none() } else { j.def && j.cont }))
            };
            let [l, r] = &s.sides;
            let fine = (covers(l, p.hi - g.lo) || far(l, g.lo, (p.lo - l.reach).next_up().min(p.lo.next_down())))
                && (covers(r, g.hi - p.lo) || far(r, (p.hi + r.reach).next_down().max(p.hi.next_up()), g.hi));
            // Nothing happens there, not even a corner, nor anywhere else around: sqrt(ceil(x)) is 0 from −1 to 0.
            if fine && s.calm() && s.sides.iter().all(|s| s.flat) {
                continue;
            }
            // What is proven around it needs no other look: only the rest is searched. On both sides of 0, nobody can tell at
            // once that arccos(1/(1 + 4x²) + sin²(2x)) has no values.
            let proven = |s: &Side| s.reach > 0.0 && (s.whole || s.lim == Lim::Undefined && s.sure);
            if !fine && !gap && !s.calm() && s.sure() && proven(l) && proven(r) {
                let (a, b) = ((p.hi - l.reach).next_up().max(g.lo), (p.lo + r.reach).next_down().min(g.hi));
                if a <= p.lo && b >= p.hi && (a > g.lo || b < g.hi) {
                    todo.extend([I::new(b, g.hi), I::new(a, b), I::new(g.lo, a)].into_iter().filter(|i| i.lo < i.hi));
                    continue;
                }
            }
            // Where nothing happens at the fraction itself, the place is another one close to it.
            let tiny = g.width() <= 1e-6 * px;
            if fine || !gap && !s.calm() && (tiny || g.width() <= 16.0 * f64::EPSILON * g.mag()) {
                s.here.sure &= fine || !tiny;
                s.doubt = !fine && tiny;
                list.push(s);
                continue;
            }
        }
        if g.width() <= 8.0 * f64::EPSILON * g.mag() || g.width() < 1e-300 {
            // As narrow as numbers get. Perhaps one of them is the place itself.
            let mut v = g.lo;
            let mut s = Special::new(t, Point { i: g, q: Q::NONE }, size);
            // Around 0 there are far more numbers than anybody can try, and each can be a lot of work: sin(x/cos(x)) beside π/2
            let (mut left, mut found) = (40, false);
            while v <= g.hi && !s.firm() {
                if left == 0 || work() - start > TORN / 4 || is_over() {
                    s.doubt = true;
                    break;
                }
                left -= 1;
                if let Some(q) = [Q::decimal(v), Q::exact(v)].into_iter().find(|q| q.known() && t.exact(*q).1) {
                    // Where nothing happens at this number, the place is another one: sqrt(ceil(sinh(x))) is the root of
                    // 0 everywhere right of its end, which looks special to the fractions.
                    let at = Special::new(t, Point::frac(q), size);
                    if at.firm() || !found && !(at.calm() || at.gap()) {
                        (s, found) = (at, true);
                    }
                }
                v = v.next_up();
            }
            *budget = budget.saturating_sub(40);
            list.push(s);
            continue;
        }
        if *budget < 4 {
            *budget = 0;
            crowds.push(g);
            continue;
        }
        *budget -= 4;
        let at = |i: usize| if i == 4 { g.hi } else { g.lo + g.width() * i as f64 / 4.0 };
        let mut parts: Vec<I> = vec![];
        for i in 0..4 {
            let (l, r) = (at(i), at(i + 1));
            let j = t.jet(I::new(l, r), 1);
            if j.is_none() || j.def && j.cont {
                continue;
            }
            match parts.last_mut() {
                Some(p) if p.hi >= l && i != 2 => p.hi = r,
                // Two halves instead of the whole again
                Some(p) if p.hi >= l && p.lo > g.lo => p.hi = r,
                _ => parts.push(I::new(l, r)),
            }
        }
        todo.extend(parts.into_iter().rev());
    }
}

struct Job<'a> {
    t: &'a Tape,
    v: Frame,
    out: Plot,
    run: Vec<(f64, f64)>,
    last: Option<(f64, f64)>,
    /// The work that was done before
    start: u64,
    budget: usize,
    doubts: f64,
    cell: bool,
    /// Places around the part that is being drawn where a quotient can be 0/0
    holes: Vec<I>,
    /// The lowest and the highest value at each of them, if the graph only jumps there
    steps: Vec<I>,
    /// Between more places than could be looked at one by one
    crowd: bool,
}

pub fn plot(t: &Tape, v: &Frame) -> Plot {
    let mut j = Job { t, v: *v, out: Plot::default(), run: vec![], last: None, start: work(), budget: 0, doubts: 0.0, cell: false, holes: vec![], steps: vec![], crowd: false };
    if !(v.x1 > v.x0 && v.y1 > v.y0 && v.sx > 0.0 && v.sy > 0.0) || ![v.x0, v.x1, v.y0, v.y1, v.sx, v.sy].iter().all(|v| v.is_finite()) {
        return j.out;
    }
    let px = 1.0 / v.sx;
    let tears = tears(t, v.x0, v.x1, px);
    j.out.evals += tears.evals;
    // Everything that interrupts the axis, from left to right
    enum Stop<'a> {
        At(&'a Special),
        Crowd(I),
    }
    let mut stops: Vec<(I, Stop)> = tears.list.iter().map(|s| (s.p.i, Stop::At(s))).chain(tears.crowds.iter().map(|c| (*c, Stop::Crowd(*c)))).collect();
    stops.sort_by(|p, q| p.0.lo.total_cmp(&q.0.lo));
    j.holes = tears.list.iter().map(|s| s.p.i).collect();
    let step = |s: &Special| [s.here, s.sides[0], s.sides[1]].iter().fold(NONE, |all, s| if let Lim::At(y) = s.lim { all.or(y) } else { all });
    j.steps = tears.list.iter().map(step).collect();
    let mut a = v.x0;
    for (i, stop) in &stops {
        let before = i.lo.next_down();
        match stop {
            Stop::Crowd(c) => {
                j.part(a, c.lo.max(a));
                if c.width() * v.sx > 0.01 || wild(t, *c) {
                    j.crowd = true;
                    j.cells(c.lo.max(a), c.hi);
                    j.crowd = false;
                }
                a = c.hi;
            }
            Stop::At(s) => {
                let mut end = before;
                let near = j.beside(s, 0, a);
                if let Some((d, _)) = near {
                    end = (i.lo - d).min(before).max(a);
                } else if let Some(d) = j.gone(s, 0) {
                    end = (i.lo - d).min(before).max(a);
                }
                if end >= a {
                    j.part(a, end);
                }
                if let Some((_, y)) = near {
                    j.to(end.max(v.x0), (s.x(), y));
                } else if let Some((y, _)) = j.pole(s, 0, before) {
                    j.to(before.max(v.x0), (s.x(), y));
                }
                a = i.hi.next_up();
                if let Some((d, y)) = j.beside(s, 1, v.x1) {
                    let b = (i.hi + d).max(i.hi.next_up()).min(v.x1);
                    j.from((s.x(), y), b);
                    a = b;
                } else {
                    j.cut();
                    if let Some((y, first)) = j.pole(s, 1, a) {
                        j.run = vec![(s.x(), y), (a, first)];
                    } else if let Some(d) = j.gone(s, 1) {
                        a = (i.hi + d).max(a);
                    }
                }
            }
        }
    }
    j.part(a, v.x1);
    j.cut();
    j.out.marks = marks(t, v, &tears);
    let (h, runs) = (v.y1 - v.y0, std::mem::take(&mut j.out.runs));
    j.out.runs = runs.iter().flat_map(|r| clip(r, v.y0 - h, v.y1 + h)).collect();
    j.out
}

/// The parts of a line between two heights. What is far outside would only be large numbers.
pub fn clip(r: &[(f64, f64)], lo: f64, hi: f64) -> Vec<Vec<(f64, f64)>> {
    let mut out: Vec<Vec<(f64, f64)>> = vec![];
    let mut open = false;
    for w in r.windows(2) {
        let (p, q) = (w[0], w[1]);
        if p.1.min(q.1) > hi || p.1.max(q.1) < lo {
            open = false;
            continue;
        }
        let at = |y: f64| (p.0 + (q.0 - p.0) * ((y - p.1) / (q.1 - p.1)), y);
        let cut = |s: (f64, f64)| if s.1 > hi { at(hi) } else if s.1 < lo { at(lo) } else { s };
        let (a, b) = (cut(p), cut(q));
        if !open {
            out.push(vec![a]);
        }
        if let Some(r) = out.last_mut() {
            r.push(b);
        }
        open = b == q;
    }
    out
}

/// Circles where the graph ends without the point itself, dots where the point belongs to it
fn marks(t: &Tape, v: &Frame, tears: &Tears) -> Vec<Mark> {
    let near = |a: I, b: I| !a.and(b).is_empty() || (a.mid() - b.mid()).abs() * v.sy < 0.5;
    // Where nothing happens, nothing is marked.
    let all = tears.list.iter().filter(|s| !s.joined()).map(|s| {
        let mut out: Vec<Mark> = vec![];
        let here = if let Lim::At(y) = s.here.lim { Some(y) } else { None };
        let sure = s.here.sure && s.sides.iter().all(|s| s.sure);
        let mut mark = |y: I, open: bool| {
            let y = y.mid();
            let seen = y >= v.y0 - 8.0 / v.sy && y <= v.y1 + 8.0 / v.sy;
            if seen && out.iter().all(|m: &Mark| m.open != open || (m.y - y).abs() * v.sy >= 0.5) {
                out.push(Mark { x: s.x(), y, open, sure });
            }
        };
        let limits = s.sides.map(|s| if let Lim::At(y) = s.lim { Some(y) } else { None });
        if s.here.lim == Lim::Unknown {
            // Whether the point belongs to the graph is not known.
            return out;
        }
        let open = limits.map(|l| l.filter(|l| here.is_none_or(|h| !near(*l, h))));
        open.iter().flatten().for_each(|l| mark(*l, true));
        if let Some(y) = here {
            let joined = limits.map(|l| l.is_some_and(|l| near(l, y)));
            let alone = s.sides.iter().all(|s| s.lim == Lim::Undefined);
            // Two places closer than the numbers can tell, like 0 and e^-10 in floor(x) / (10 + ln(x)): an end for sure
            let end = s.sides.iter().any(|s| s.lim == Lim::Undefined) && (s.doubt || t.ends_at(s.p.i));
            let torn = s.sides.iter().zip(joined).any(|(s, j)| !j && matches!(s.lim, Lim::At(_) | Lim::Pole(_)));
            if alone || end || torn {
                mark(y, false);
            }
        }
        out
    });
    let one = |s: &&Special| s.sides.iter().filter(|s| s.lim == Lim::Undefined).count() == 1;
    let ends: Vec<f64> = tears.list.iter().filter(one).map(Special::x).collect();
    let all: Vec<Vec<Mark>> = all.filter(|m| !m.is_empty()).collect();
    // Beside the only point of arccos(1/(1 + 4x²) + sin²(2x)) around 0, nobody can tell at once that there are no values, but
    // there is no graph either.
    let empty = |c: &I| (0..64).all(|i| t.val(c.lo + c.width() * (f64::from(i) + 0.5) / 64.0).is_nan());
    let crowds: Vec<&I> = tears.crowds.iter().filter(|c| c.width() * v.sx > 0.01 && !empty(c)).collect();
    // Where they are too dense, marks would only hide the graph. But small steps never hide its end, like 0 in
    // 1 / sqrt(floor(1 / x)).
    let alone = |i: usize| {
        let x = all[i][0].x;
        let end = ends.contains(&x);
        let close = |j: usize| all.get(j).is_some_and(|q| (q[0].x - x).abs() * v.sx < 12.0 && (!end || ends.contains(&q[0].x)));
        let dense = close(i + 1) && (i > 0 && close(i - 1) || close(i + 2)) || i > 1 && close(i - 1) && close(i - 2);
        let crowd = crowds.iter().any(|c| (c.mid() - x).abs() < c.width() * 0.5 + if end { 0.0 } else { 12.0 / v.sx });
        !dense && !crowd
    };
    (0..all.len()).filter(|&i| alone(i)).flat_map(|i| all[i].iter().copied()).collect()
}

impl Job<'_> {
    fn spent(&self) -> u64 {
        work() - self.start
    }
    fn cut(&mut self) {
        if self.run.len() > 1 {
            let r = std::mem::take(&mut self.run);
            self.out.runs.push(r);
        } else {
            self.run.clear();
        }
        self.last = None;
    }
    /// How far from a special place all values are the limit, as far as anybody can see
    fn beside(&self, s: &Special, k: usize, bound: f64) -> Option<(f64, f64)> {
        let tol = TOL / self.v.sy;
        let side = &s.sides[k];
        let Lim::At(y) = side.lim else { return None };
        if y.lo > self.v.y1 + 2.0 * tol || y.hi < self.v.y0 - 2.0 * tol {
            return None;
        }
        let space = if k == 0 { s.p.i.lo - bound } else { bound - s.p.i.hi };
        let mut near = *side;
        if !(near.whole && near.all.width() <= tol && near.reach >= 0.0) {
            near = look_in(self.t, Place::Beside(s.p, 2 * k as i32 - 1), 1.0 / self.v.sx, tol);
        }
        if near.whole && near.all.width() <= tol && near.reach > 0.0 {
            Some((near.reach.min(space.max(0.0)), y.mid()))
        } else {
            // It has a limit, but how fast it gets there is not known.
            Some((0.0, y.mid()))
        }
    }
    /// Beside a pole the graph passes all heights, also those between the last number of the machine
    /// and the pole. The height that it leaves the picture at and the one at the last number, if that is
    /// inside and surely known
    fn pole(&self, s: &Special, k: usize, x: f64) -> Option<(f64, f64)> {
        let Lim::Pole(dir) = s.sides[k].lim else { return None };
        let y = self.t.range(I::at(x));
        if y.is_empty() || !y.is_finite() || self.high(y) > 1.0 {
            return None;
        }
        let y = y.mid();
        let end = if dir > 0 { self.v.y1 + 1.0 / self.v.sy } else { self.v.y0 - 1.0 / self.v.sy };
        (s.sides[k].whole && (end - y) * f64::from(dir) > 0.0).then_some((end, y))
    }
    /// Up to which distance from a pole the graph is surely above or below the picture
    fn gone(&mut self, s: &Special, k: usize) -> Option<f64> {
        if !matches!(s.sides[k].lim, Lim::Pole(_)) {
            return None;
        }
        let start = work();
        [4, 12, 24, 40].into_iter().find_map(|n| {
            // For a long formula, the same question again and again can be more work than the graph.
            if self.spent() > ENOUGH || work() - start > ENOUGH / 10 {
                return None;
            }
            self.out.evals += 4;
            let size = 0.5f64.powi(n) / self.v.sx;
            let near = look_in(self.t, Place::Beside(s.p, 2 * k as i32 - 1), size, f64::INFINITY);
            let far = near.all.lo > self.v.y1 || near.all.hi < self.v.y0;
            (near.sure && near.whole && far && near.reach > 0.0).then_some(near.reach.min(size))
        })
    }
    /// The special place that is nearest to a piece
    fn nearest(&self, x: I) -> Option<usize> {
        let k = self.holes.partition_point(|p| p.hi < x.lo);
        let far = |k: &usize| (self.holes[*k].mid() - x.mid()).abs();
        [k.checked_sub(1), Some(k)].into_iter().flatten().filter(|&k| k < self.holes.len()).min_by(|p, q| far(p).total_cmp(&far(q)))
    }
    /// Can a piece that is too narrow to be seen be left out? Not if the graph could be high there,
    /// unless these are the two heights of a jump.
    fn is_small(&self, x: I) -> bool {
        let y = self.t.range(x);
        if y.is_empty() || self.high(y) <= 1.0 {
            return true;
        }
        let two = if self.crowd {
            // All that can be said here: nothing is higher or lower than what is right beside it.
            let [a, b] = [x.lo - x.width(), x.hi + x.width()].map(|x| self.t.range(I::at(x)));
            if a.is_empty() || b.is_empty() || self.high(a).max(self.high(b)) > 1.0 { NONE } else { a.or(b) }
        } else {
            let near = self.nearest(x).filter(|&k| (self.holes[k].mid() - x.mid()).abs() * self.v.sx < 0.01);
            near.map_or(NONE, |k| self.steps[k])
        };
        !two.is_empty() && self.high(y.or(two)) <= self.high(two) + 1.0
    }
    /// Pixels between the lowest and the highest value in the picture
    fn high(&self, y: I) -> f64 {
        let c = |v: f64| v.clamp(self.v.y0, self.v.y1);
        (c(y.hi) - c(y.lo)) * self.v.sy
    }
    /// The line to a limit at the end of a part
    fn to(&mut self, a: f64, p: (f64, f64)) {
        if self.run.is_empty() {
            let y = self.t.val(a);
            if y.is_finite() && a < p.0 && (y - p.1).abs() * self.v.sy < 1.0 {
                self.run.push((a, y));
            }
        }
        self.run.push(p);
        self.last = None;
    }
    /// The line from a limit at the start of a part
    fn from(&mut self, p: (f64, f64), b: f64) {
        if self.run.last().is_none_or(|q| q.0 != p.0 || (q.1 - p.1).abs() * self.v.sy > 0.5) {
            self.cut();
            self.run.push(p);
        }
        let y = self.t.val(b);
        if b > p.0 && y.is_finite() && (y - p.1).abs() * self.v.sy < 1.0 {
            self.run.push((b, y));
            self.last = Some((b, y));
        } else {
            self.last = Some((b, p.1));
        }
    }
    /// Draws between two special places.
    fn part(&mut self, a: f64, b: f64) {
        if a < b {
            self.cells(a, b);
        }
    }
    fn cells(&mut self, a: f64, b: f64) {
        let n = (32.0 * (b - a) / (self.v.x1 - self.v.x0)).ceil().clamp(1.0, 32.0) as usize;
        let at = |i: usize| if i == n { b } else { a + (b - a) * i as f64 / n as f64 };
        (0..n).for_each(|i| self.go(at(i), at(i + 1)));
    }
    /// The point of the graph at `x`, if the numbers of the machine are fine enough to know it. Far
    /// outside of the picture, it may be less exact: only its direction matters there.
    fn point(&mut self, x: f64) -> Option<(f64, f64)> {
        if let Some(p) = self.last
            && p.0 == x
        {
            return Some(p);
        }
        self.out.evals += 1;
        let y = self.t.jet(I::at(x), 1).c[0];
        let far = (y.lo - self.v.y1).max(self.v.y0 - y.hi).max(0.0) / (self.v.y1 - self.v.y0);
        if !y.is_finite() || y.width() * self.v.sy > TOL * (1.0 + far) {
            return None;
        }
        self.last = Some((x, y.mid()));
        self.last
    }
    fn line(&mut self, a: f64, b: f64) -> bool {
        let Some(p) = self.point(a) else { return false };
        let Some(q) = self.point(b) else { return false };
        // Points right beside a limit are joined with it.
        if self.run.last().is_none_or(|r| (p.0 - r.0).abs() * self.v.sx > 1e-3 || (p.1 - r.1).abs() * self.v.sy > 0.5) {
            self.cut();
            self.run.push(p);
        }
        self.last = Some(q);
        self.run.push(q);
        true
    }
    /// Is the piece settled?
    fn try_piece(&mut self, a: f64, b: f64) -> bool {
        let x = I::new(a, b);
        self.out.evals += 1;
        let j = self.t.jet(x, 3);
        if self.settle(a, b, &j) {
            return true;
        }
        if let Some(p) = self.nearest(x).map(|k| self.holes[k])
            && (p.mid() - x.mid()).abs() < 64.0 * (b - a)
        {
            self.out.evals += 3;
            let j = self.t.near(x, p, 6);
            return self.settle(a, b, &j);
        }
        false
    }
    fn settle(&mut self, a: f64, b: f64, j: &Jet) -> bool {
        let y = j.c[0];
        let (sx, sy) = (self.v.sx, self.v.sy);
        let m = TOL / sy;
        if y.is_empty() || y.lo > self.v.y1 + m || y.hi < self.v.y0 - m {
            self.cut();
            return true;
        }
        let h = b - a;
        let px = h * sx;
        if j.def && j.cont && y.is_finite() {
            let s = j.c[1].mig() * sy / sx;
            let e = j.c[2].mag() * h * h * 0.25 * sy / (1.0 + s * s).sqrt();
            // In half a pixel, a rising or falling graph cannot be anywhere else either.
            if (e <= TOL || px <= 0.5 && s > 0.0) && self.line(a, b) {
                return true;
            }
            if px <= 0.5 && self.high(y) > 2.0 && self.dense(a, b, y) {
                return true;
            }
        }
        if px <= TOL && y.width() * sy <= TOL {
            // All of it fits in a quarter of a pixel. Is there anything?
            self.out.evals += 3;
            let there = |x: f64| self.t.jet(I::at(x), 1).def;
            if !(j.def || there(a) || there(b) || there(a + h * 0.5)) {
                self.cut();
                return true;
            }
            if self.run.last().is_some_and(|q| (q.0 - a).abs() * sx > 0.01 || (q.1 - y.mid()).abs() * sy > 1.0) {
                self.cut();
            }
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
            let x = sample(a, b, i);
            let v = self.t.val(x);
            if v < lo || v > hi {
                // Is it a value of the function, or only noise from rounding?
                let y = self.t.range(I::at(x));
                if !(y.width() * self.v.sy <= TOL || self.high(y) == 0.0) {
                    break;
                }
            }
            (lo, hi) = (lo.min(v), hi.max(v));
            if (c(y.lo) - c(lo)).abs() * self.v.sy < 0.5 && (c(y.hi) - c(hi)).abs() * self.v.sy < 0.5 {
                self.out.evals += i / 4;
                let m = a + (b - a) * 0.5;
                if self.run.last().is_some_and(|q| (q.0 - a).abs() * self.v.sx > 0.5) {
                    self.cut();
                }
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
            if self.budget == 0 || self.doubts > 0.01 || self.spent() > ENOUGH {
                self.doubts = 99.0;
                return;
            }
            self.budget -= 1;
        }
        let px = (b - a) * self.v.sx;
        let m = a + (b - a) * 0.5;
        // One look at a very long formula is much work, too.
        let much = !self.cell && self.spent() > 2 * ENOUGH;
        if much && px <= 1.0 {
            self.cut();
            return self.band(a, b);
        }
        if !(much && px <= 8.0) && self.try_piece(a, b) {
            return;
        }
        let last = m <= a || m >= b;
        if last || self.cell && px <= 1e-4 {
            let small = self.is_small(I::new(a, b));
            if small || last {
                self.doubts += if small { px } else { 99.0 };
                self.cut();
                return;
            }
        }
        if !self.cell && px <= 0.5 {
            // Are the numbers of the machine fine enough for this zoom?
            let y = self.t.range(I::at(m));
            if y.is_finite() && y.width() * self.v.sy > TOL && y.lo < self.v.y1 && y.hi > self.v.y0 {
                self.out.coarse += 1;
                self.cut();
                self.out.bands.push(Band { x0: a, x1: b, y0: y.lo.max(self.v.y0), y1: y.hi.min(self.v.y1), sure: false });
                return;
            }
            // Enough is enough: what is left is drawn from samples and marked as unsure.
            if self.spent() > ENOUGH {
                self.cut();
                return self.band(a, b);
            }
        }
        if !self.cell && px <= 1.0 / 16.0 {
            let (runs, run) = (self.out.runs.len(), self.run.clone());
            (self.cell, self.budget, self.doubts) = (true, 600, 0.0);
            self.go(a, m);
            self.go(m, b);
            self.cell = false;
            if self.doubts > 0.01 {
                self.out.runs.truncate(runs);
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
        let j = self.t.jet(I::new(a, b), 1);
        let y = j.c[0];
        let whole = j.def && j.cont;
        // If there was too much to do, what is left for each of the columns
        let few = SAMPLES as f64 / ((self.v.x1 - self.v.x0) * self.v.sx * 2.0 * self.t.sample() as f64);
        let few = if self.spent() > ENOUGH { few.clamp(8.0, 256.0) as usize } else { 256 };
        let n = few.min(if whole { 64 } else { 256 });
        let (y0, y1) = (self.v.y0, self.v.y1);
        // Near 0/0, values are often nothing but noise from rounding.
        let known = |x: f64| self.t.range(I::at(x)).width() * self.v.sy <= 1.0;
        let xs = (0..n).map(|i| sample(a, b, i));
        let mut v: Vec<(f64, f64)> = xs.map(|x| (self.t.val(x), x)).filter(|p| if whole { p.0.is_finite() } else { (y0..=y1).contains(&p.0) }).collect();
        v.sort_by(|p, q| p.0.total_cmp(&q.0));
        self.out.evals += 1 + n / 4 + if whole { 0 } else { v.len() };
        if !whole && self.spent() > 2 * ENOUGH {
            // Only the lowest and the highest: this is more work than everything else.
            let first = v.iter().position(|p| known(p.1)).unwrap_or(v.len());
            v.drain(..first);
            v.truncate(v.iter().rposition(|p| known(p.1)).map_or(0, |i| i + 1));
        } else if !whole {
            v.retain(|p| known(p.1));
        }
        let v: Vec<f64> = v.into_iter().map(|p| p.0).collect();
        let c = |v: f64| v.clamp(y0, y1);
        if let (true, Some(&lo), Some(&hi)) = (whole, v.first(), v.last()) {
            let sure = (c(y.lo) - c(lo)).abs() * self.v.sy < 1.0 && (c(y.hi) - c(hi)).abs() * self.v.sy < 1.0;
            if lo <= y1 && hi >= y0 {
                self.out.bands.push(Band { x0: a, x1: b, y0: c(if sure { y.lo } else { lo }), y1: c(if sure { y.hi } else { hi }), sure });
            }
            return;
        }
        for g in v.chunk_by(|p, q| (q - p) * self.v.sy < 0.1 * (y1 - y0) * self.v.sy) {
            self.out.bands.push(Band { x0: a, x1: b, y0: g[0], y1: g[g.len() - 1], sure: false });
        }
    }
}

/// Places in a column. Regular steps could always hit the same phase of a wave.
fn sample(a: f64, b: f64, i: usize) -> f64 {
    a + (b - a) * ((i as f64 + 0.5) * 0.618_033_988_749_895).fract()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Doc;
    use crate::value::Value;

    fn tape(f: &str) -> std::sync::Arc<Tape> {
        let mut d = Doc::new();
        let id = d.define(&format!("f(x) = {f}")).unwrap_or_else(|e| panic!("{f}: {e:?}"))[0];
        let Value::Function(g) = d.value(id).clone() else { panic!("{f}") };
        g.tape.clone()
    }
    fn draw(f: &str, x0: f64, x1: f64, y0: f64, y1: f64) -> Plot {
        let v = Frame { x0, x1, y0, y1, sx: 1000.0 / (x1 - x0), sy: 800.0 / (y1 - y0) };
        let p = plot(&tape(f), &v);
        // Lines go from left to right, without anything that is not a number.
        for r in &p.runs {
            assert!(r.len() > 1 && r.iter().all(|p| p.0.is_finite() && p.1.is_finite()), "{f}");
            assert!(r.windows(2).all(|w| w[0].0 <= w[1].0 + 1e-9 * (x1 - x0)), "{f}");
        }
        p
    }
    /// The only point around 0, where the numbers cannot tell at once that there is nothing else, and a circle at the end
    /// of a graph whose sign only a logarithm shows
    #[test]
    fn single_points_and_ends_are_marked() {
        for (a, b) in [(-5.52, 5.45), (-4.7, 6.1), (-3.0, 3.0), (-1.0, 1.0), (-20.0, 20.0)] {
            let marks = |f: &str| draw(f, a, b, -15.0, 15.0).marks.into_iter().filter(|m| m.x.abs() < 0.1).map(|m| (m.x, m.y, m.open, m.sure)).collect::<Vec<_>>();
            assert_eq!(marks("acos((1/(1+(2x)^2)+sin(2x)^2-2)+2)"), [(0.0, 0.0, false, true)], "{a} {b}");
            assert_eq!(marks("sign(cbrt(x)/ln(x)^3)"), [(0.0, -1.0, true, true)], "{a} {b}");
        }
    }
    /// Quotients of two functions that are both 0 at the same irrational place have a gap there, and surely no pole. The
    /// place itself is always in the interval that was found, from wherever it is looked at.
    /// Quotients of functions that only touch 0: the graph has a gap there, and nothing else. What was
    /// left of the numbers after rounding was once drawn as a tall line.
    #[test]
    fn touching_zeros() {
        // As a square of a wave, and in forms that nothing is known of
        let squares = ["(1-cos(2x))/(1+cos(x))", "sin(x)^2/(1+cos(x))", "(1-cos(x)^2)/(1+cos(x))", "sin(x)^2/(1-cos(x))", "cos(x)^2/(1-sin(x))", "cos(x)^2/(2+2sin(x))",
            "(0.5-0.5cos(2x))/(cos(x)+1)", "cos(x)^2/(sin(x)-1)", "(1+cos(x))^2/(1+cos(x))", "sin(x)^3/(-1-cos(x))"];
        let others = ["sin(x)^2/(1+x+cos(x)-x)", "sin(x)^4/(1+cos(x))^2", "(sin(x)-cos(x))^2/(sin(x)+cos(x)-sqrt(2))", "sin(3x)^2/(1+2cos(x)+cos(x)^2)", "(cos(2x)+3+4cos(x))/(1+cos(x))^2",
            "sin(x)^2/(2-cos(2x)-cos(x)^2)", "cos(2x)^2/(tan(x)+1/tan(x)-2)"];
        for (i, f) in squares.iter().chain(&others).enumerate() {
            for (x0, x1, y0, y1) in [(-6.5, 6.7, -3.0, 6.0), (-21.306470988011693, 23.306351849831508, -2.0, 2.0), (1.0, 5.0, -10.0, 10.0), (0.3, 4.9, -5.0, 5.0)] {
                let p = draw(f, x0, x1, y0, y1);
                assert!(p.bands.iter().all(|b| b.y1 - b.y0 < 0.02 * (y1 - y0)), "{f}: {:?}", p.bands);
                assert!(p.runs.iter().flatten().all(|p| p.1 >= 2.0 * y0 - y1 && p.1 <= 2.0 * y1 - y0), "{f}");
                assert!(i >= squares.len() || p.bands.is_empty() && p.marks.iter().all(|m| m.open), "{f}: {:?} {:?}", p.bands, p.marks);
            }
        }
    }
    /// 1 + cos(u) is calculated as a square. It has the same values as the sum, which "+ 0·x" keeps.
    #[test]
    fn squares_of_waves() {
        let mut n = 0;
        for w in ["cos", "sin"] {
            for u in ["x", "2x", "x/3+1", "3-x", "x^2", "ln(x)", "x°"] {
                for (k, c) in [("1", ""), ("1", "-1*"), ("0.7", "0.7"), ("-3", "3"), ("2", "-2"), ("-0.1", "-0.1"), ("1", "2")] {
                    for (sum, p) in [("K+W", ""), ("K-W", ""), ("W+K", ""), ("W-K", ""), ("K-W", "^2"), ("W+K", "^2"), ("-W+K", ""), ("sqrt(K+W)", ""), ("sqrt(K-W)", ""), ("sqrt(W+K)", "^2"), ("sqrt(K-W)", "^2")] {
                        let c = if p.is_empty() { c } else { ["", "-1*"][usize::from(c.starts_with('-'))] };
                        let wave = format!("{c}{w}({u}){p}");
                        let [f, g] = [k.to_string(), format!("{k}+0*x")].map(|k| tape(&sum.replace('K', &format!("({k})")).replace('W', &format!("({wave})"))));
                        for i in 0..20 {
                            let x = I::at([-7.3, 0.001][usize::from(u == "ln(x)")] + f64::from(i) * 0.7391);
                            let (a, b) = (f.range(x), g.range(x));
                            assert!(a.is_empty() || b.is_empty() || a.lo <= b.hi && b.lo <= a.hi, "{sum} with {k} and {wave} at {x:?}: {a:?} {b:?}");
                            let (a, b) = (f.jet(x, 2), g.jet(x, 2));
                            assert!(!(a.def && b.is_none()) && !(b.def && a.is_none()), "{sum} with {k} and {wave} at {x:?}");
                            if a.def && b.def {
                                n += 1;
                                assert!((0..3).all(|i| a.c[i].lo <= b.c[i].hi && b.c[i].lo <= a.c[i].hi), "{sum} with {k} and {wave} at {x:?}: {a:?} {b:?}");
                            }
                        }
                    }
                }
            }
        }
        assert!(n > 10_000, "{n}");
    }
    #[test]
    fn common_zeros() {
        use crate::calculus::{asymptotes, spots};
        // Simple zeros at π/4, −π/4 and 3π/4, at π/3 and −π/3, and at the root of 2, between two numbers of the machine
        let at = |v: f64| (v, v.next_up());
        let (q, t) = (std::f64::consts::FRAC_PI_4, std::f64::consts::FRAC_PI_3);
        type Same = (&'static [&'static str], Vec<(f64, f64)>);
        let all: [Same; 4] = [
            (&["cos(2x)", "tan(x)-1", "sin(x)-cos(x)", "cos(x)+cos(3x)", "sin(4x)", "1-2sin(x)^2", "tan(x)^2-1", "2cos(x)^2-1", "sin(x)^2-cos(x)^2"], vec![at(q)]),
            (&["cos(2x)", "tan(x)+1", "sin(x)+cos(x)", "cos(x)+cos(3x)", "sin(4x)", "1-2cos(x)^2", "tan(x)^2-1"], vec![(-q.next_up(), -q), at(2.356194490192345)]),
            (&["cos(x)-1/2", "sin(3x)", "1+2cos(2x)", "tan(x)^2-3", "4sin(x)^2-3"], vec![at(t.next_down()), (-t, -t.next_down())]),
            (&["x^2-2", "x^4-4", "x-sqrt(2)", "2/x-x", "ln(x^2/2)", "e^(x^2)-e^2"], vec![at(std::f64::consts::SQRT_2.next_down())]),
        ];
        let mut k = 0;
        for (list, places) in &all {
            for (i, n) in list.iter().enumerate() {
                for (lo, hi) in places {
                    let here = |i: I| i.lo <= *lo && i.hi >= *hi;
                    for (a, b) in [(1.0, 1.0), (0.3, 0.71), (0.123, 0.0456), (1e-3, 0.37), (0.02, 1e-5)] {
                        let (a, b) = (lo - a, hi + b);
                        let u = tape(n);
                        let s = spots(&u, 0, a, b);
                        assert!(s.list.iter().any(|s| here(s.p.i)), "{n} between {a} and {b}: {:?}", s.list);
                        for (j, d) in list.iter().enumerate().filter(|d| d.0 != i) {
                            k += 1;
                            let u = tape(&format!("({n})/({d})"));
                            let px = (b - a) * [1e-3, 1e-4, 2.4e-4][(i + j) % 3];
                            let r = tears(&u, a, b, px);
                            let near: Vec<_> = r.list.iter().filter(|s| s.p.i.lo <= *hi && s.p.i.hi >= *lo || (s.p.i.mid() - lo).abs() < 1e-9).collect();
                            assert!(near.len() == 1 && here(near[0].p.i), "({n})/({d}) between {a} and {b}: {near:?}");
                            assert!(!near[0].sides.iter().any(|s| s.sure && !matches!(s.lim, Lim::At(_))), "({n})/({d}) between {a} and {b}: {near:?}");
                            let v = asymptotes(&u, Some((a, b))).map_or(vec![], |a| a.vertical);
                            assert!(!v.iter().any(|s| (s.p.i.mid() - lo).abs() < 1e-9), "({n})/({d}) between {a} and {b}: {v:?}");
                        }
                    }
                }
            }
        }
        assert!(k > 1000, "{k}");
    }
    /// The marks as text: `(` for a missing point, `[` for one that belongs to the graph
    fn marked(f: &str) -> String {
        let p = draw(f, -4.5, 4.5, -5.0, 5.0);
        assert!(p.bands.is_empty() && p.marks.iter().all(|m| m.sure), "{f}: {:?} {:?}", p.bands, p.marks);
        let r = |v: f64| format!("{}", (v * 1000.0).round() / 1000.0 + 0.0);
        p.marks.iter().map(|m| format!("{}{},{}", if m.open { "(" } else { "[" }, r(m.x), r(m.y))).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn ends_and_missing_points() {
        for (f, marks) in [
            ("x^2", ""),
            ("(x^2-4)/(x-2)", "(2,4"),
            ("sin(x)/x", "(0,1"),
            ("abs(x)/x", "(0,-1 (0,1"),
            ("sign(x)", "(0,-1 (0,1 [0,0"),
            ("1/x", ""),
            ("1/x^2", ""),
            ("tan(x)", ""),
            // An end that nobody asked for does not need a dot.
            ("sqrt(x)", ""),
            ("ln(x)", ""),
            ("x ln(x)", "(0,0"),
            ("asin(x)", ""),
            ("If(0 <= x < 3, x)", "[0,0 (3,3"),
            ("If(x < 1, x, x > 1, 4 - x, 0)", "(1,1 (1,3 [1,0"),
            ("If(x < 1, x, 2 - x)", ""),
            ("abs(x)", ""),
            ("cbrt(x)", ""),
            ("x^(1/3)", ""),
            ("sqrt(x^2)", ""),
            ("e^(-1/x^2)", "(0,0"),
            ("e^(1/x)", "(0,0"),
            ("sqrt(cos(x) - 1)", "[0,0"),
            ("sqrt(-x^2)", "[0,0"),
            ("sqrt(x) + sqrt(-x)", "[0,0"),
            ("(x-x)/(x-x)", ""),
            ("(x-x)/(x*x*sqrt(3))", "(0,0"),
            ("x sqrt(2)/(x sqrt(3))", "(0,0.816"),
            ("sqrt(x - 0.1)", ""),
            ("If(x >= 0.1, sqrt(x - 0.1))", "[0.1,0"),
            ("(x^2 - 0.01)/(x - 0.1)", "(0.1,0.2"),
            ("1/(1 + 1/x)", "(0,0"),
            ("x^0", ""),
            ("floor(x/3)", "(-3,-2 [-3,-1 (0,-1 [0,0 (3,0 [3,1"),
        ] {
            assert_eq!(marked(f), marks, "{f}");
        }
    }

    #[test]
    fn a_jump_is_there_only_once() {
        // The numbers around 1 + cos(3) all look like the place of the jump.
        for n in (500..1500).step_by(7) {
            let w = 10.66273774400622 / f64::from(n);
            let t = tears(&tape("floor(acos(x-1))"), -7.597755171868402, 3.064982572137815, w);
            let near: Vec<_> = t.list.iter().filter(|s| (s.x() - 0.0100075033995546).abs() < 1e-9).collect();
            assert!(near.len() == 1 && t.list.len() == 5 || !t.crowds.is_empty(), "{n}: {near:?} {:?}", t.crowds);
        }
        let p = draw("4*floor(acos(x-1))", -7.597755171868402, 3.064982572137815, -15.0, 15.0);
        assert!(p.runs.iter().flatten().all(|p| p.1.fract() == 0.0) && p.runs.len() == 4, "{:?}", p.runs);
    }
    #[test]
    fn nothing_is_joined_over_a_gap() {
        // A line across a pole, a jump, or an empty part would be a false graph.
        for (f, at) in [("1/x", 0.0), ("tan(x)", std::f64::consts::FRAC_PI_2), ("floor(x)", 1.0), ("abs(x)/x", 0.0), ("1/(x - 0.1)", 0.1), ("If(x < 1, x, x + 0.5)", 1.0)] {
            let p = draw(f, -4.5, 4.5, -5.0, 5.0);
            assert!(p.runs.iter().all(|r| r[0].0 >= at - 1e-9 || r[r.len() - 1].0 <= at + 1e-9), "{f}");
        }
        let p = draw("sqrt(x^2 - 1)", -4.5, 4.5, -5.0, 5.0);
        assert_eq!(p.runs.iter().map(|r| (r[0].0, r[r.len() - 1].0)).collect::<Vec<_>>(), [(-4.5, -1.0), (1.0, 4.5)]);
        // But a line without a gap is one piece.
        for f in ["x^2/5", "abs(x) - 1", "sin(x)", "cbrt(x)", "If(x < 1, x, 2 - x)", "(x^2-4)/(x-2)/2"] {
            assert_eq!(draw(f, -4.5, 4.5, -50.0, 50.0).runs.len(), 1, "{f}");
        }
    }

    #[test]
    fn noise_is_never_shown_as_a_graph() {
        // Every number right of this end looks special, because it is the root of 0, but only the end itself is.
        let ends = draw("sqrt(ceil(sinh(x))/2)", -3.0, 1.0, -1.0, 2.0).marks;
        assert!(ends.iter().any(|m| (m.x + 0.881373587019543).abs() < 1e-14 && m.y == 0.0 && m.open && m.sure), "{ends:?}");
        // Endlessly many steps up to the end
        let ends = draw("1/sqrt(floor(1/x))", -2.0, 2.0, -10.0, 10.0).marks;
        assert!(ends.iter().any(|m| m.x == 0.0 && m.y == 0.0 && m.open) && ends.len() < 12, "{ends:?}");
        // Beside the step at asin(1/3), a number of the machine looked like the place where something happens. The graph
        // went from 0 to 1 in a slanted line.
        for px in [1e-3, 0.011076, 0.022] {
            let list = tears(&tape("sqrt(floor(3*sin(x)))"), -4.252142636434698, 6.823709583834377, px).list;
            let s = list.iter().find(|s| (s.p.i.mid() - 0.3398369094541219).abs() < 1e-14).unwrap();
            assert!(s.firm() && s.sides[0].lim != s.sides[1].lim, "{s:?}");
        }
        // Rounding makes steps or a flat line of these. They were drawn without a mark.
        for (f, h) in [("(x + 10^17) - 10^17", 4.0), ("sin(x + 10^17)", 2.0), ("ln(exp(40) + x) - 40", 1e-16)] {
            let p = draw(f, -5.0, 5.0, -h, h);
            assert!(p.runs.is_empty() && p.bands.iter().all(|b| !b.sure) && p.bands.len() > 1000, "{f}: {} {}", p.runs.len(), p.bands.len());
        }
        // x² is 0 for the machine beside 0. That made a line along the y-axis, up to a value that is wrong.
        for f in ["sign(x^2) ln(x)", "sign(x^2)/x"] {
            let p = draw(f, -5.0, 5.0, -2.0, 2.0);
            assert!(p.runs.iter().flatten().all(|p| p.0.abs() > 1e-9), "{f}: {:?}", p.runs);
        }
        // A jump closer to the end of the domain than a pixel: the two parts were joined.
        for f in ["sign(log(x)+7)", "sign(asin(x)+log(x)+x+7)", "If(x > 0, sign(sin(x) - 0.0000001))"] {
            let p = draw(f, -20.0, 20.0, -3.0, 3.0);
            assert!(p.runs.iter().all(|r| r.iter().all(|p| p.1 == r[0].1)), "{f}: {:?}", p.runs);
        }
        // Endlessly many branches within a tenth of a pixel
        assert!(draw("tan(log(3x))", -0.55, 0.55, -2.0, 2.0).bands.iter().any(|b| b.x0 <= 1e-6 && b.x1 >= 1e-6 && !b.sure));
        // What is missing beside 0 is marked, if it is high.
        assert!(!draw("sign(x^4) ln(x)", -1.0, 1.0, -1000.0, 1000.0).bands.is_empty());
        // Jumps are none of that, even many of them.
        for f in ["floor(10x)", "x - floor(x)", "sign(sin(20x))", "sqrt(x) ln(x)"] {
            assert!(draw(f, -20.0, 20.0, -15.0, 15.0).bands.is_empty(), "{f}");
        }
    }

    #[test]
    fn hard_ones_are_marked_or_finished_soon() {
        // Peaks of `floor(sin x)` are single points of height 1.
        let p = draw("floor(sin(x))", -4.5, 4.5, -5.0, 5.0);
        assert!(p.marks.iter().any(|m| (m.x - std::f64::consts::FRAC_PI_2).abs() < 1e-6 && m.y == 1.0 && !m.open), "{:?}", p.marks);
        // The numbers of the machine cannot tell what this looks like that close.
        let p = draw("x^7-7*x^6+21*x^5-35*x^4+35*x^3-21*x^2+7*x-1", 0.99, 1.01, -1e-14, 1e-14);
        assert!(!p.bands.is_empty() && p.bands.iter().all(|b| !b.sure) && p.coarse > 0);
        for f in ["sin(1/x)", "x*sin(1/x)", "sin(1000x)", "floor(1000x)", "1/sin(1/x)", "x/(x-x)", "tan(1/x)", "floor(1/x)", "sin(e^x^2)", "sqrt(sin(100x))"] {
            let p = draw(f, -4.5, 4.5, -5.0, 5.0);
            assert!(p.evals < 400_000, "{f}: {}", p.evals);
        }
        // No picture, no work
        let d = Frame { x0: 1.0, x1: 1.0, y0: 0.0, y1: 1.0, sx: 1.0, sy: 1.0 };
        let t = Tape::new(vec![crate::formula::Op::X]);
        assert!(plot(&t, &d).runs.is_empty() && plot(&t, &Frame { x1: f64::INFINITY, ..d }).runs.is_empty());
    }
}
