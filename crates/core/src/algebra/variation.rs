//! The study of a function as in a schoolbook: where it has values, the sign of its derivative, where it rises and falls, its
//! extrema, limits, asymptotes and symmetry. All of it together is the table of variation.
//!
//! The places and signs are sets that algebra has found and the engine for graphs has looked at (see [`super::solve::truth`]).
//! Between two places of the table, the derivative exists and keeps its sign, so the function is monotonic there. At the end,
//! the table must fit together: where an arrow rises, its end must be higher than its start.

use super::command::{Answer, Fail, both, recall};
use super::derive::derive;
use super::form::*;
use super::limit::{End, is_same};
use super::read::*;
use super::simplify::{all, bin, neat};
use super::solve::{Why, is_zero_at, truth, unknown};
use super::zeros::{Set, continuous, depends, has, is_rough, order, put, ratio, repeats, sorted};
use super::write::{decimals, has_decimals};
use super::{alone, deep, within};
use super::check::{Nobody, change, letters, with};
use super::int::Rat;
use crate::calculus;
use crate::expr::{Expr, Func};
use crate::function::{Fun, enough, with_doubt};
use crate::interval::{ALL, I};
use crate::limits::{Lim, Place, Point, look};
use crate::ops::Op;
use crate::rational::Q;

/// A place on the axis or the height of a point, perhaps ∞ or −∞
#[derive(Clone, Debug, PartialEq)]
pub struct Num {
    pub e: Expr,
    /// The number surely lies in here.
    pub i: I,
    /// Is `e` only the rounded number, because there is no formula for it?
    pub rough: bool,
}
impl Num {
    fn far(dir: i32) -> Num {
        let v = f64::from(dir) * f64::INFINITY;
        Num { e: Expr::Num(v), i: I::new(v, v), rough: false }
    }
    pub fn infinite(&self) -> Option<i32> {
        self.e.infinite()
    }
    /// The number that is shown if there is no room for the formula. A limit that is only seen, but not proven, can be anywhere (`i`),
    /// and `e` is what it seems to be.
    pub fn about(&self) -> f64 {
        let i = if self.i.is_finite() || self.infinite().is_some() { self.i } else { super::limit::number(&self.e).unwrap_or(self.i) };
        i.known()
    }
    fn near(i: I) -> Num {
        Num { e: Expr::Near(i.known()), i, rough: true }
    }
    /// For a number that is known as a formula
    fn exact(e: Expr) -> Option<Num> {
        let i = super::limit::number(&e)?;
        let rough = matches!(e, Expr::Near(_));
        Some(Num { e, i, rough })
    }
    fn end(&self) -> End {
        self.infinite().map_or_else(|| End::At(self.e.clone()), End::Far)
    }
}
/// −1, 0 or 1. None if they are too close to tell.
fn compared(a: &Num, b: &Num) -> Option<i32> {
    match (a.infinite(), b.infinite()) {
        (None, None) => {}
        (x, y) => return Some((x.unwrap_or(0) - y.unwrap_or(0)).signum()),
    }
    if a.i.hi < b.i.lo {
        return Some(-1);
    }
    if a.i.lo > b.i.hi {
        return Some(1);
    }
    if a.rough || b.rough {
        return None;
    }
    alone(|| {
        let mut r = Reader::default();
        order(&r.read(&a.e)?, &r.read(&b.e)?)
    })
}

/// What is known about the derivative at a place
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slope {
    /// It is 0.
    Zero,
    /// It has a value other than 0. This is an end of the range that was asked for.
    Any,
    /// The function has a value, but no derivative.
    None,
    /// There is no value.
    Gap,
    /// The place is ∞ or −∞.
    Far,
}
/// A column of the table
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub x: Num,
    pub slope: Slope,
    pub y: Option<Num>,
    /// Where the function goes on the left and on the right, if it has values there
    pub sides: [Option<Num>; 2],
    /// Do both sides go to the value? With values on one side only, does that one?
    pub joined: bool,
}
/// What is between two columns
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    Rising,
    Falling,
    Constant,
    /// There are no values.
    Nothing,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// x = a
    Vertical(Num),
    /// y = m x + b, on the left, on the right or on both sides
    Other { m: Num, b: Num, left: bool, right: bool },
    /// There may be one on this side, but this is not known.
    Unknown(i32),
}
/// The largest or the smallest value of a function
#[derive(Clone, Debug, PartialEq)]
pub enum Most {
    /// There is none.
    Nothing,
    /// The value, and in which columns of the table it is
    At(Num, Vec<usize>),
    Unknown,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Symmetry {
    /// The line x = a
    Axis(Num),
    Center(Num, Num),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Study {
    /// The derivative
    pub slope: Expr,
    /// Where the function has values, as a condition for x. None if that is everywhere.
    pub domain: Option<Expr>,
    /// The letter in it that stands for all whole numbers
    pub k: Option<Expr>,
    pub marks: Vec<Mark>,
    /// One less than marks
    pub spans: Vec<Span>,
    pub lines: Vec<Line>,
    pub symmetry: Option<Symmetry>,
    /// If the function repeats, the table shows one period.
    pub period: Option<Expr>,
    /// Does the table end where the next period starts, without a gap?
    pub ring: bool,
    /// Is it only about the range that was asked for?
    pub ranged: bool,
    /// Where the function is 0, if that is known
    pub zeros: Option<Answer>,
    /// Its value at 0, if it has one there
    pub start: Option<Num>,
}

/// More columns than this are no table that anybody could read.
const MOST: usize = 40;

/// The most work for one height. (x − 1)/((x + 1)^(2/3) − |x + 1|) at 6√3 − 11 could need all that a study may do, and in the end
/// it is only known as a decimal number.
const HEIGHT: u64 = 40_000_000;

fn why(w: Why) -> Fail {
    match w {
        Why::Hard => Fail::Hard,
        Why::Range => Fail::Range,
        Why::Mistake => Fail::Mistake,
    }
}

/// The study of `f`, on the whole axis or on a range with both of its ends. In `f`, `x` is the only letter.
pub fn study(f: &Expr, x: &Expr, range: Option<(Expr, Expr)>) -> Result<Study, Fail> {
    crate::formula::up_to(super::ALL, || studied(f, x, range))
}
fn studied(f: &Expr, x: &Expr, range: Option<(Expr, Expr)>) -> Result<Study, Fail> {
    if letters(f).iter().any(|l| l != x) {
        return Err(Fail::Unknown);
    }
    let f = with(f, x, &Expr::Var(0));
    let slope = recall(Op::Derivative, vec![f.clone()])?;
    if !slope.sure {
        return Err(Fail::Hard);
    }
    let mut s = within(4, || Work::new(f.clone(), slope.e, range.clone())?.study())?;
    let mut zeros = vec![bin('≡', f.clone(), Expr::Num(0.0))];
    zeros.extend(range.map(|(a, b)| Expr::Tuple(vec![a, b])));
    s.zeros = recall(Op::Solve, zeros).ok();
    if has_decimals(&f) {
        s.decimals();
    }
    Ok(s)
}

struct Work {
    f: Expr,
    slope: Expr,
    fun: Fun,
    v: K,
    range: Option<(Expr, Expr)>,
    ends: Option<(Frac, Frac)>,
    period: Option<Expr>,
}
/// Where the function has values, where it has a derivative, and where that is above, below and equal to 0
struct Signs {
    there: Set,
    smooth: Set,
    up: Set,
    down: Set,
    flat: Set,
}
impl Signs {
    fn all(&self) -> [&Set; 5] {
        [&self.there, &self.smooth, &self.up, &self.down, &self.flat]
    }
}

impl Work {
    fn new(f: Expr, slope: Expr, range: Option<(Expr, Expr)>) -> Result<Work, Fail> {
        let ends = match &range {
            Some((a, b)) => {
                let mut r = Reader::default();
                let (a, b) = (r.read(a).ok_or(Fail::Hard)?, r.read(b).ok_or(Fail::Hard)?);
                if order(&a, &b) != Some(-1) {
                    return Err(Fail::Undefined);
                }
                Some((a, b))
            }
            None => None,
        };
        let v = unknown(&Expr::Var(0)).ok_or(Fail::Hard)?;
        Ok(Work { fun: Fun::new(&f, &Nobody), f, slope, v, range, ends, period: None })
    }
    /// Where a condition holds, in the range if there is one
    fn set(&self, op: char, a: &Expr, b: Expr) -> Result<Set, Fail> {
        let mut parts = vec![];
        if let Some((a, b)) = &self.range {
            parts.extend([bin('≤', a.clone(), Expr::Var(0)), bin('≤', Expr::Var(0), b.clone())]);
        }
        parts.push(both(&bin(op, a.clone(), b))?.0);
        truth(&all('∧', parts).ok_or(Fail::Hard)?, self.v, None).map_err(why)
    }
    fn signs(&self) -> Result<Signs, Fail> {
        let zero = || Expr::Num(0.0);
        let (f, g) = (&self.f, &self.slope);
        let there = self.set('≡', f, f.clone())?;
        if there.is_thin() {
            return Err(Fail::Undefined);
        }
        let s = Signs { there, smooth: self.set('≡', g, g.clone())?, up: self.set('>', g, zero())?, down: self.set('<', g, zero())?, flat: self.set('≡', g, zero())? };
        Ok(s)
    }

    fn study(mut self) -> Result<Study, Fail> {
        let ranged = self.range.is_some();
        let (mut s, t) = match self.signs() {
            Ok(s) => {
                // sin(x), tan(x): one period says it all.
                let again = s.all().iter().any(|s| s.step.is_some());
                let t = if again { Some(self.period_of(&s).ok_or(Fail::Range)?) } else { None };
                (s, t)
            }
            Err(e @ (Fail::Range | Fail::Hard)) if !ranged => {
                // Another try, which is only about one period
                let t = self.own_period().ok_or(e)?;
                let half = t.scale(&Rat::frac(1, 2));
                self.range = Some((neat(&half.neg()), neat(&half)));
                let s = self.signs()?;
                let all = |s: &Set| s.repeated(&t).ok_or(Fail::Hard);
                (Signs { there: all(&s.there)?, smooth: all(&s.smooth)?, up: all(&s.up)?, down: all(&s.down)?, flat: all(&s.flat)? }, Some(t))
            }
            Err(e) => return Err(e),
        };
        let there_at_0 = s.there.has(&Frac::int(0)).unwrap_or(false);
        // The domain in words, before anything is cut off
        let k = Expr::Letter("k".into());
        let domain = s.there.write(&Expr::Var(0), Some(&k)).ok_or(Fail::Hard)?;
        let k = s.there.step.is_some().then_some(k);
        let mut whole = s.there.clone();
        if let Some(t) = t {
            let half = t.scale(&Rat::frac(1, 2));
            self.period = Some(neat(&t));
            let ends = (half.neg(), half);
            whole = s.there.cut(&ends.0, &ends.1).ok_or(Fail::Hard)?;
            // cot(x) is shown from 0 to π rather than in two parts.
            let gaps: Vec<&Frac> = whole.at.iter().zip(&whole.on).filter(|p| !p.1).map(|p| p.0).collect();
            let ends = match gaps[..] {
                [g] if !is_rough(g) && order(g, &ends.0) != Some(0) && !whole.open.contains(&false) => (g.clone(), g.add(&t).ok_or(Fail::Hard)?),
                _ => ends,
            };
            let cut = |s: &Set| s.cut(&ends.0, &ends.1).ok_or(Fail::Hard);
            s = Signs { there: cut(&s.there)?, smooth: cut(&s.smooth)?, up: cut(&s.up)?, down: cut(&s.down)?, flat: cut(&s.flat)? };
            self.ends = Some(ends);
        }
        // The places of all of them
        let mut at: Vec<Frac> = vec![];
        for p in self.ends.iter().flat_map(|(a, b)| [a, b]).chain(s.all().iter().flat_map(|s| &s.at)) {
            if !at.iter().any(|a| order(a, p) == Some(0)) {
                at.push(p.clone());
            }
        }
        let at = sorted(at).ok_or(Fail::Hard)?;
        let rows = s.all().map(|s| s.along(&at));
        let [Some(there), Some(smooth), Some(up), Some(down), Some(flat)] = rows else { return Err(Fail::Hard) };
        // At each place and between two of them, exactly one of these must be true.
        let one = |up: bool, down: bool, flat: bool, smooth: bool, there: bool| {
            usize::from(up) + usize::from(down) + usize::from(flat) == usize::from(smooth) && (there || !smooth)
        };
        let on = (0..at.len()).all(|i| one(up.0[i], down.0[i], flat.0[i], smooth.0[i], there.0[i]));
        let open = (0..=at.len()).all(|i| one(up.1[i], down.1[i], flat.1[i], smooth.1[i], there.1[i]));
        if !on || !open {
            return Err(Fail::Mistake);
        }
        let mut spans = vec![];
        for i in 0..=at.len() {
            spans.push(if up.1[i] {
                Span::Rising
            } else if down.1[i] {
                Span::Falling
            } else if flat.1[i] {
                Span::Constant
            } else if !there.1[i] {
                Span::Nothing
            } else {
                // Values without a derivative on a whole part of the axis: nobody knows such a formula.
                return Err(Fail::Hard);
            });
        }
        // Only what lies in the range, and no parts without values at its ends
        let (mut first, mut last, mut ring) = (0, at.len(), false);
        if let Some((a, b)) = &self.ends {
            let place = |p: &Frac| at.iter().position(|q| order(p, q) == Some(0)).ok_or(Fail::Hard);
            (first, last) = (place(a)?, place(b)? + 1);
            (spans[first], spans[last]) = (Span::Nothing, Span::Nothing);
            let all = (first, last);
            // The value of √(sin(x)) at −π comes again at π.
            let again = |other: usize| self.period.is_some() && spans[other] != Span::Nothing;
            while first + 2 < last && spans[first + 1] == Span::Nothing && (!there.0[first] || first == all.0 && again(last - 1)) {
                first += 1;
            }
            while first + 2 < last && spans[last - 1] == Span::Nothing && (!there.0[last - 1] || last == all.1 && first == all.0 && again(first + 1)) {
                last -= 1;
            }
            ring = self.period.is_some() && all == (first, last);
        }
        if last - first > MOST {
            return Err(Fail::Range);
        }
        let mut marks = vec![];
        for (i, p) in at.iter().enumerate().take(last).skip(first) {
            let slope = match (there.0[i], smooth.0[i], flat.0[i]) {
                (false, ..) => Slope::Gap,
                (_, false, _) => Slope::None,
                (.., true) => Slope::Zero,
                _ => Slope::Any,
            };
            let mut m = self.mark(p, slope, [spans[i], spans[i + 1]])?;
            // On the other side of the end of a range, the function can go on.
            let end = |a: &Frac| ranged && order(a, p) == Some(0);
            let ends = self.ends.as_ref().map_or([false; 2], |(a, b)| [end(a), end(b)]);
            let on = |side: usize| m.sides[side].is_some() || ends[side] && !matches!(self.look(p, 2 * side as i32 - 1), Some(Lim::Undefined));
            // If it jumps right there, like {10, x ≤ 3; 1.5} from −2 to 3, it has no derivative at the end either.
            let jumps = |side: usize| ends[side] && match (self.look(p, 2 * side as i32 - 1), m.y.as_ref().map(|y| y.i)) {
                (Some(Lim::At(a)), Some(b)) => a.and(b).is_empty(),
                (Some(Lim::Pole(_)), _) => true,
                _ => false,
            };
            if slope == Slope::None && m.joined && on(0) && on(1) && !jumps(0) && !jumps(1) {
                // Another place right beside it could be taken for this one.
                let close = |q: &Frac| q.interval().zip(p.interval()).is_none_or(|(a, b)| (a.mid() - b.mid()).abs() < 1e-12 * (1.0 + b.mag()));
                if m.x.rough && [i.checked_sub(1).and_then(|i| at.get(i)), at.get(i + 1)].into_iter().flatten().any(close) {
                    return Err(Fail::Hard);
                }
                m.slope = self.corner(p, &m.x)?;
            }
            marks.push(m);
        }
        // Beyond the last places
        for (dir, i) in [(-1, first), (1, last)] {
            if spans[i] == Span::Nothing {
                continue;
            }
            let y = self.far(dir)?;
            let m = Mark { x: Num::far(dir), slope: Slope::Far, y: None, sides: if dir < 0 { [None, Some(y)] } else { [Some(y), None] }, joined: false };
            if dir < 0 { marks.insert(0, m) } else { marks.push(m) }
        }
        let first = first + usize::from(marks.first().is_none_or(|m| m.slope != Slope::Far));
        let mut spans = spans[first..first + marks.len() - 1].to_vec();
        // |x|^1.5 + x just goes on at 0: there is nothing to see.
        for i in (1..marks.len().max(1) - 1).rev() {
            if marks[i].slope != Slope::Any {
                continue;
            }
            if spans[i] != spans[i - 1] {
                return Err(Fail::Mistake);
            }
            marks.remove(i);
            spans.remove(i);
        }
        self.check(&marks, &spans)?;
        let lines = self.lines(&marks, &spans)?;
        let symmetry = if ranged { None } else { self.symmetry(&whole, &marks) };
        let zero = Frac::int(0);
        let start = match (there_at_0, Self::point(&zero)) {
            (true, Some(p)) => self.value(&zero, &Num { e: Expr::Num(0.0), i: p.i, rough: false }, p, false).ok(),
            _ => None,
        };
        Ok(Study { slope: self.slope, domain, k, marks, spans, lines, symmetry, period: self.period, ring, ranged, zeros: None, start })
    }

    /// The shortest step after which the function is the same again
    fn period_of(&self, s: &Signs) -> Option<Frac> {
        let step = s.all().iter().filter_map(|s| s.step.clone()).reduce(|a, b| if order(&a, &b) == Some(1) { a } else { b })?;
        let mut r = Reader::default();
        let u = r.read(&self.f)?;
        let n = (1..=12).find(|n| self.again(&u, &r.conds, &step.scale(&Rat::int(*n))))?;
        self.shortest(&u, &r.conds, step.scale(&Rat::int(n)))
    }
    /// The shortest part of a step that is one as well. None if there could be a shorter one that nobody can see in the formula.
    fn shortest(&self, u: &Frac, conds: &[Cond], mut t: Frac) -> Option<Frac> {
        for p in [2, 3, 5, 7, 11] {
            // Numbers first: the formula of sin(x + π/5) is a long one.
            loop {
                let s = t.scale(&Rat::frac(1, p));
                if self.changes(&s) {
                    break;
                }
                self.again(u, conds, &s).then_some(())?;
                t = s;
            }
        }
        Some(t)
    }
    /// Is the function surely another one after a step?
    fn changes(&self, t: &Frac) -> bool {
        let Some(t) = t.interval() else { return false };
        (0..200).any(|k| {
            // sin(x)²/sin(x)² + tan(2x) has a gap at 0 that tan(2x) has not.
            let x = if k == 0 { I::at(0.0) } else { I::at(f64::from(k * 37 % 200 - 100) * 0.03125 + 0.013671875).mul(t) };
            let ((a, b), doubt) = with_doubt(|| (self.fun.tape.jet(x, 1), self.fun.tape.jet(x.add(t), 1)));
            !doubt && (a.def && b.is_none() || a.is_none() && b.def || a.def && b.def && a.der(0).and(b.der(0)).is_empty())
        })
    }
    /// Is everything the same after a step? √(cos(x))⁴ is only another way to write cos(x)², but not where cos(x) is negative.
    fn again(&self, u: &Frac, conds: &[Cond], t: &Frac) -> bool {
        let next = |u: &Frac| put(u, self.v, &Frac::sum(Sum::kernel(self.v)).add(t)?).ok();
        let same = |a: &Sum, b: &Sum| next(&Frac::sum(a.clone())).is_some_and(|a| deep::same(&a, &Frac::sum(b.clone())));
        repeats(u, self.v, t) && conds.iter().all(|c| conds.iter().any(|d| match (c, d) {
            (Cond::NonZero(a), Cond::NonZero(b)) => same(a, b) || same(a, &b.neg()),
            (Cond::NonNeg(a), Cond::NonNeg(b)) | (Cond::Pos(a), Cond::Pos(b)) => same(a, b),
            (Cond::Power(a, v), Cond::Power(b, w)) => next(a).is_some_and(|a| deep::same(&a, b)) && next(v).is_some_and(|v| deep::same(&v, w)),
            _ => false,
        }))
    }
    /// The same from the formula alone: x stands only in sines, cosines and tangents
    fn own_period(&self) -> Option<Frac> {
        fn step(u: &Frac, v: K, all: &mut Vec<Frac>) -> Option<()> {
            for k in u.kernels().into_iter().filter(|k| has(*k, v)) {
                let kind = kernel(k);
                match &*kind {
                    Kernel::Fn(Func::Sin | Func::Cos | Func::Tan, a) => {
                        // k in sin(k x + c)
                        let next = put(&a[0], v, &Frac::sum(Sum::kernel(v)).add(&Frac::int(1))?).ok()?;
                        let by = next.sub(&a[0])?;
                        if by.is_fixed() {
                            let by = if sign_of(&by)? < 0 { by.neg() } else { by };
                            all.push(pi().scale(&Rat::int(2)).div(&by)?);
                        } else {
                            step(&a[0], v, all)?;
                        }
                    }
                    Kernel::Fn(_, a) => a.iter().try_for_each(|a| step(a, v, all))?,
                    Kernel::Exp(a) => step(a, v, all)?,
                    Kernel::Root(_, s) | Kernel::Abs(s) => step(&Frac::sum(s.clone()), v, all)?,
                    _ => return None,
                }
            }
            Some(())
        }
        let mut r = Reader::default();
        let u = r.read(&self.f)?;
        let mut all = vec![];
        step(&u, self.v, &mut all)?;
        for c in &r.conds {
            match c {
                Cond::NonZero(s) | Cond::NonNeg(s) | Cond::Pos(s) => step(&Frac::sum(s.clone()), self.v, &mut all)?,
                Cond::Power(b, w) => [b, w].into_iter().try_for_each(|u| step(u, self.v, &mut all))?,
            }
        }
        let mut t = all.pop()?;
        for s in all {
            let n = ratio(&s, &t)?.n;
            t = t.scale(&Rat::whole(n));
        }
        let t = [1, 2, 3, 4].into_iter().map(|n| t.scale(&Rat::frac(1, n))).find(|t| self.again(&u, &r.conds, t))?;
        self.shortest(&u, &r.conds, t)
    }

    fn point(p: &Frac) -> Option<Point> {
        let q = p.as_rat().map_or(Q::NONE, |r| r.q());
        Some(Point { i: if q.known() { q.interval() } else { p.interval()? }, q })
    }
    fn mark(&self, p: &Frac, slope: Slope, spans: [Span; 2]) -> Result<Mark, Fail> {
        let beside = spans.map(|s| s != Span::Nothing);
        let place = Self::point(p).ok_or(Fail::Hard)?;
        let rough = is_rough(p);
        let x = Num { e: neat(p), i: place.i, rough: rough || matches!(neat(p), Expr::Near(_)) };
        let y = if slope == Slope::Gap { None } else { Some(self.value(p, &x, place, slope == Slope::None)?) };
        // Where there is a derivative, there is no jump.
        if let (Slope::Zero | Slope::Any, Some(v)) = (slope, &y) {
            return Ok(Mark { x, slope, sides: beside.map(|b| b.then(|| v.clone())), y, joined: true });
        }
        let mut sides = [None, None];
        let u = Reader::default().read(&self.f);
        // √u, |u| and ln(u) have no jumps wherever they have a value.
        let whole = u.as_ref().is_some_and(|u| u.kernels().iter().all(|k| continuous(*k, self.v)));
        let pole = x.rough && y.is_none() && u.is_some_and(|u| self.grows(&u, p));
        for (i, dir) in [-1, 1].into_iter().enumerate().filter(|d| beside[d.0]) {
            sides[i] = Some(match (&y, spans[i]) {
                (Some(y), _) if whole => y.clone(),
                // It rises to ∞ on the left side, and from −∞ on the right side.
                (_, Span::Rising) if pole => Num::far(-dir),
                (_, Span::Falling) if pole => Num::far(dir),
                (y, _) => self.side(&x, place, dir, y.as_ref())?,
            });
        }
        let joined = y.as_ref().is_some_and(|y| sides.iter().flatten().all(|s| is_same(&s.end(), &y.end())));
        Ok(Mark { x, slope, y, sides, joined })
    }
    /// Where the function goes right beside a place, as the engine for graphs sees it
    fn look(&self, p: &Frac, dir: i32) -> Option<Lim> {
        Some(look(&self.fun.tape, Place::Beside(Self::point(p)?, dir))).filter(|s| s.sure).map(|s| s.lim)
    }
    /// The formula of the derivative has no value here, but the function has one and does not jump. Is there surely no derivative?
    /// |x|^1.5 has one at 0, and 3|x|·√|x|/(2x) does not show it. What counts is where the derivative goes on both sides.
    fn corner(&self, p: &Frac, x: &Num) -> Result<Slope, Fail> {
        let slope = |y: i32| if y == 0 { Slope::Zero } else { Slope::Any };
        let u = Reader::default().read(&self.f);
        // The derivative of arcsin(sin(x)) is cos(x)/|cos(x)|.
        let on = |dir| self.beside(derive(&self.beside(u.clone()?, p, dir)?, self.v)?, p, dir);
        let (l, r) = (on(-1), on(1));
        let at = |u: &Frac| {
            let seen = || with_doubt(|| Fun::new(&neat(u), &Nobody).on(Self::point(p)?, 0));
            put(u, self.v, p).ok().and_then(|u| u.interval()).or_else(|| Some(seen()).filter(|s| !s.1)?.0.filter(|y| y.1).map(|y| y.0))
        };
        // Below 0: it grows without bounds. Above 0: it goes to 0.
        let size = |u: &Option<Frac>| {
            let u = u.as_ref()?;
            if u.is_zero() { Some(1) } else { Some(self.order_at(&u.n, p)?.sub(&self.order_at(&u.d, p)?).sign()) }
        };
        match (size(&l), size(&r)) {
            (Some(-1), _) | (_, Some(-1)) => return Ok(Slope::None),
            (Some(1), Some(1)) => return Ok(Slope::Zero),
            (Some(0), Some(1)) | (Some(1), Some(0)) => return Ok(Slope::None),
            _ => {}
        }
        if let (Some(l), Some(r)) = (&l, &r)
            && let (Some(a), Some(b)) = (at(l), at(r))
        {
            if a.and(b).is_empty() {
                return Ok(Slope::None);
            }
            if l.sub(r).is_some_and(|d| self.vanishes(&d.n, p) && !self.vanishes(&d.d, p)) && a.sign() != 0 {
                return Ok(Slope::Any);
            }
        }
        if !x.rough {
            let to = |op| self.limit(op, &self.slope, &x.e);
            let (l, r) = (to(Op::LimitBelow), to(Op::LimitAbove));
            if [&l, &r].iter().any(|n| n.as_ref().is_some_and(|n| n.infinite().is_some())) {
                return Ok(Slope::None);
            }
            if let (Some(l), Some(r)) = (l, r) {
                match compared(&l, &r) {
                    Some(0) => return Ok(slope(if l.e == Expr::Num(0.0) { 0 } else { 1 })),
                    Some(_) => return Ok(Slope::None),
                    None => {}
                }
            }
        }
        Err(Fail::Hard)
    }
    /// How fast does a sum go to 0 at a place? (x − 1)²·√(x − 1) does it with the power 5/2 at 1.
    fn order_at(&self, s: &Sum, p: &Frac) -> Option<Rat> {
        let steep = |k: K| match &*kernel(k) {
            Kernel::Root(n, s) if has(k, self.v) && self.vanishes(s, p) => Some((*n, s.clone())),
            _ => None,
        };
        // The roots that are 0 there, and what they are multiplied by
        let mut groups: Vec<(Vec<(K, Power)>, Sum)> = vec![];
        for (m, c) in &s.0 {
            let (roots, rest): (Vec<_>, Vec<_>) = m.iter().partition(|f| steep(f.0).is_some());
            let t = Sum(vec![(rest, c.clone())]);
            match groups.iter_mut().find(|g| g.0 == roots) {
                Some(g) => g.1 = g.1.add(&t),
                None => groups.push((roots, t)),
            }
        }
        let mut all = vec![];
        for (roots, rest) in groups {
            let mut u = Frac::sum(rest);
            let mut n = 0;
            while put(&u, self.v, p).ok()?.interval()?.sign() == 0 {
                if n == 6 || !self.vanishes(&u.n, p) {
                    return None;
                }
                (u, n) = (derive(&u, self.v)?, n + 1);
            }
            let mut order = Rat::int(n);
            for (k, e) in roots {
                let (n, s) = steep(k)?;
                order = order.add(&self.order_at(&s, p)?.mul(&e.rat()).mul(&Rat::frac(1, n.into())));
            }
            all.push(order);
        }
        // Two of the same size could cancel each other.
        let least = all.iter().min_by(|a, b| a.sub(b).sign().cmp(&0))?;
        (all.iter().filter(|a| *a == least).count() == 1).then(|| least.clone())
    }
    /// A formula right beside a place: there, |u| is u or −u, and max(u, w) is one of both
    fn beside(&self, mut g: Frac, p: &Frac, dir: i32) -> Option<Frac> {
        // The first derivative that is not 0 says on which side s is positive.
        let sign = |s: &Sum| {
            let mut u = Frac::sum(s.clone());
            for n in 0..6 {
                if !self.vanishes(&u.n, p) {
                    let i = put(&u, self.v, p).ok()?.interval()?;
                    return Some(i.sign() * if n % 2 == 1 { dir } else { 1 }).filter(|s| *s != 0);
                }
                u = derive(&u, self.v)?;
            }
            None
        };
        fn find(u: &Frac, test: &mut impl FnMut(K) -> bool) -> Option<K> {
            u.kernels().into_iter().find_map(|k| match &*kernel(k) {
                Kernel::Exp(u) => find(u, test),
                Kernel::Root(_, s) | Kernel::Abs(s) => find(&Frac::sum(s.clone()), test),
                Kernel::Fn(_, a) => a.iter().find_map(|a| find(a, test)),
                _ => None,
            }.or_else(|| test(k).then_some(k)))
        }
        let difference = |k: K| match &*kernel(k) {
            Kernel::Abs(s) => Some(s.clone()),
            Kernel::Fn(Func::Min | Func::Max, a) => {
                let d = a[0].sub(&a[1])?;
                d.n.mul(&d.d)
            }
            _ => None,
        };
        for _ in 0..8 {
            let Some(k) = find(&g, &mut |k| has(k, self.v) && difference(k).is_some_and(|s| self.vanishes(&s, p))) else { return Some(g) };
            let sign = sign(&difference(k)?)?;
            let by = match &*kernel(k) {
                Kernel::Abs(s) => Frac::sum(if sign > 0 { s.clone() } else { s.neg() }),
                Kernel::Fn(f, a) => a[usize::from((*f == Func::Max) != (sign > 0))].clone(),
                _ => return None,
            };
            g = put(&g, k, &by).ok()?;
        }
        None
    }
    /// Is a sum 0 at a place where the derivative ends? If nobody knows more about the place than its digits: does the sum go through
    /// 0 there, and only once? Where |u| goes through 0, the derivative ends as well, and the table has no other place so close to it.
    /// (This is no proof for a formula whose zero is no place of the table: x/2 + 5 is not quite 0 at the top of e^(−2x²) − (x/2 + 5)².)
    fn vanishes(&self, s: &Sum, p: &Frac) -> bool {
        is_zero_at(s, self.v, p) || (is_rough(p) || matches!(neat(p), Expr::Near(_))) && p.interval().is_some_and(|i| {
            let f = Fun::new(&neat(&Frac::sum(s.clone())), &Nobody);
            let i = i.widened(1e-13 * (1.0 + i.mag()));
            let sign = |x: f64| f.on(Point::at(x), 0).filter(|y| y.1).map_or(0, |y| y.0.sign());
            let (j, doubt) = with_doubt(|| f.tape.jet(i, 2));
            !doubt && j.def && j.cont && j.der(1).sign() != 0 && sign(i.lo) * sign(i.hi) < 0
        })
    }
    /// The height. Is this a place where the derivative ends (`edge`), like the one where one piece of max(u, w) begins?
    fn value(&self, at: &Frac, x: &Num, p: Point, edge: bool) -> Result<Num, Fail> {
        let on = |f: &Fun| {
            let (seen, doubt) = with_doubt(|| f.on(p, 0));
            seen.filter(|s| s.1 && !doubt).map(|s| s.0)
        };
        let seen = on(&self.fun);
        if !x.rough
            && let Ok(a) = crate::formula::up_to(HEIGHT, || recall(Op::Simplify, vec![with(&self.f, &Expr::Var(0), &x.e)]))
            && a.sure
            && let Some(n) = Num::exact(a.e)
        {
            let other = |i: I| i.and(n.i).is_empty();
            if seen.is_some_and(other) && (p.q.known() || self.fun.plain(p.i).is_none_or(other)) {
                return Err(Fail::Mistake);
            }
            // Cases that nobody could tell apart are not an answer.
            let mut cases = false;
            change(&n.e, &mut |e| {
                cases |= matches!(e, Expr::Cmd(..));
                None
            });
            if !cases {
                return Ok(n);
            }
        }
        if x.rough {
            // √(x³ − 3x − 1) at a zero of x³ − 3x − 1: what is surely 0 there becomes 0.
            let mut f = self.f.clone();
            if edge {
                // There, max(u, 2) is 2.
                f = change(&f, &mut |e| match e {
                    Expr::Fn(Func::Min | Func::Max, a) if let [a, b] = &a[..] => {
                        let c = [a, b].into_iter().find(|c| !c.has_vars())?;
                        let d = Reader::default().read(&bin('-', a.clone(), b.clone()))?;
                        self.vanishes(&d.n, at).then(|| c.clone())
                    }
                    _ => None,
                });
            }
            let f = change(&f, &mut |e| (matches!(e, Expr::Bin('+' | '-' | '*' | '/' | '^', ..) | Expr::Neg(_) | Expr::Fn(..)) && self.is_0(e, at)).then_some(Expr::Num(0.0)));
            if letters(&f).is_empty() && let Ok(a) = recall(Op::Simplify, vec![f.clone()]) && a.sure && let Some(n) = Num::exact(a.e) {
                return Ok(n);
            }
            if f != self.f {
                return on(&Fun::new(&f, &Nobody)).filter(|i| enough(*i)).map(Num::near).ok_or(Fail::Hard);
            }
        }
        seen.filter(|i| enough(*i)).map(Num::near).ok_or(Fail::Hard)
    }
    /// Has a part of the formula surely a value at a place, and is it 0?
    fn is_0(&self, e: &Expr, at: &Frac) -> bool {
        let mut r = Reader::default();
        let Some(u) = r.read(e) else { return false };
        let none = |c: &Cond| match c {
            Cond::NonZero(s) | Cond::Pos(s) => is_zero_at(s, self.v, at),
            Cond::NonNeg(_) => false,
            Cond::Power(..) => true,
        };
        depends(&u, self.v) && is_zero_at(&u.n, self.v, at) && !is_zero_at(&u.d, self.v, at) && !r.conds.iter().any(none)
    }
    /// Does |u| grow without bounds beside a place that is known only by its digits, where u has no value? This is so for 1/s
    /// and ln(s), if s is 0 there.
    fn grows(&self, u: &Frac, at: &Frac) -> bool {
        let other = |s: &Frac| put(s, self.v, at).ok().and_then(|u| u.interval()).is_some_and(|i| i.sign() != 0);
        let (n, d) = (Frac::sum(u.n.clone()), Frac::sum(u.d.clone()));
        if is_zero_at(&u.d, self.v, at) {
            return other(&n);
        }
        let log = u.kernels().into_iter().find(|k| matches!(&*kernel(*k), Kernel::Fn(Func::Ln, a) if is_zero_at(&a[0].n, self.v, at) || is_zero_at(&a[0].d, self.v, at)));
        let Some(log) = log else { return false };
        // The factor of its highest power
        let top = |s: &Sum| {
            let power = |t: &(Vec<(K, Power)>, Rat)| t.0.iter().find(|p| p.0 == log).map_or(Power::int(0), |p| p.1);
            let most = s.0.iter().map(power).max_by(|a, b| (a.n * b.d).cmp(&(b.n * a.d)))?;
            let rest = s.0.iter().filter(|t| power(t) == most).map(|t| (t.0.iter().filter(|p| p.0 != log).copied().collect(), t.1.clone()));
            Some((rest.map(|t| Frac::sum(Sum(vec![t]))).try_fold(Frac::int(0), |s, t| s.add(&t))?, most))
        };
        let (Some((c, a)), Some((_, b))) = (top(&u.n), top(&u.d)) else { return false };
        b.n == 0 && a.n > 0 && other(&c) && other(&d)
    }
    /// Where the function goes beside a place. Since it is monotonic there, it goes somewhere.
    fn side(&self, x: &Num, p: Point, dir: i32, y: Option<&Num>) -> Result<Num, Fail> {
        if !x.rough {
            let op = if dir < 0 { Op::LimitBelow } else { Op::LimitAbove };
            if let Some(n) = self.limit(op, &self.f, &x.e) {
                return Ok(n);
            }
        }
        // In one piece on both sides of it
        if let Some(y) = y
            && [1e-3, 1e-6, 1e-9, 1e-12].iter().map(|k| self.fun.tape.jet(p.i.widened(k * (1.0 + p.i.mag())), 1)).any(|j| j.def && j.cont)
        {
            return Ok(y.clone());
        }
        let s = look(&self.fun.tape, Place::Beside(p, dir));
        match s.lim {
            Lim::Pole(d) if s.sure => Ok(Num::far(d)),
            // With a value there, it must be known whether this is another one.
            Lim::At(i) if s.sure && enough(i) && y.is_none_or(|y| y.i.and(i).is_empty()) => Ok(Num::near(i)),
            _ => Err(Fail::Hard),
        }
    }
    fn far(&self, dir: i32) -> Result<Num, Fail> {
        let to = Expr::Num(f64::from(dir) * f64::INFINITY);
        if let Some(n) = self.limit(Op::Limit, &self.f, &to) {
            return Ok(n);
        }
        let s = look(&self.fun.tape, Place::Far(dir));
        match s.lim {
            Lim::Pole(d) if s.sure => Ok(Num::far(d)),
            Lim::At(i) if s.sure && enough(i) => Ok(Num::near(i)),
            // It is seen, but not proven: a number that is only known by its digits, or an end that could be anywhere.
            _ => recall(Op::Limit, vec![self.f.clone(), to]).ok().and_then(|a| match a.e.infinite() {
                Some(_) => Some(Num { e: a.e, i: ALL, rough: true }),
                None => Some(Num { rough: true, i: ALL, ..Num::exact(a.e)? }),
            }).ok_or(Fail::Hard),
        }
    }
    fn limit(&self, op: Op, f: &Expr, to: &Expr) -> Option<Num> {
        let a = recall(op, vec![f.clone(), to.clone()]).ok().filter(|a| a.sure)?;
        match a.e.infinite() {
            Some(d) => Some(Num::far(d)),
            None => Num::exact(a.e).filter(|n| enough(n.i)),
        }
    }

    /// Does everything fit together? Arrows go in the right direction, and what the engine finds between two places is there, too.
    fn check(&self, marks: &[Mark], spans: &[Span]) -> Result<(), Fail> {
        for (w, span) in marks.windows(2).zip(spans) {
            let (Some(l), Some(r)) = (&w[0].sides[1], &w[1].sides[0]) else {
                if *span == Span::Nothing { continue } else { return Err(Fail::Mistake) }
            };
            let sign = match span {
                Span::Rising => 1,
                Span::Falling => -1,
                Span::Constant => 0,
                Span::Nothing => return Err(Fail::Mistake),
            };
            if compared(r, l).is_some_and(|c| c != sign) {
                return Err(Fail::Mistake);
            }
            let (a, b) = (w[0].x.i.hi, w[1].x.i.lo);
            let place = |t: f64| match (a.is_finite(), b.is_finite()) {
                (true, true) => a + (b - a) * t,
                (true, _) => a + 1.0 / (1.0 - t) - 1.0,
                (_, true) => b - 1.0 / t + 1.0,
                _ => (t - 0.5) * 8.0,
            };
            // So close to a place that is something special, a number of the machine stands for that place.
            if b - a <= 1e-10 * (1.0 + a.abs() + b.abs()) {
                continue;
            }
            for x in [0.03, 0.17, 0.5, 0.71, 0.96].map(place) {
                let p = Point::at(x);
                let ((y, no), (d, unsure)) = (with_doubt(|| self.fun.on(p, 0)), with_doubt(|| self.fun.on(p, 1)));
                let (low, high) = if sign < 0 { (r, l) } else { (l, r) };
                let wrong = match y {
                    None => !no,
                    Some((y, sure)) => sure && !no && (y.hi < low.i.lo || y.lo > high.i.hi),
                };
                if wrong || d.is_some_and(|(d, sure)| sure && !unsure && d.sign() != 0 && d.sign() != sign) {
                    return Err(Fail::Mistake);
                }
            }
        }
        Ok(())
    }

    fn lines(&self, marks: &[Mark], spans: &[Span]) -> Result<Vec<Line>, Fail> {
        let mut out: Vec<Line> = vec![];
        for m in marks.iter().filter(|m| m.slope != Slope::Far && m.sides.iter().flatten().any(|s| s.infinite().is_some())) {
            out.push(Line::Vertical(m.x.clone()));
        }
        let x = Expr::Var(0);
        for (dir, m, span, side) in [(-1, marks.first(), spans.first(), 1), (1, marks.last(), spans.last(), 0)] {
            let (Some(m), Some(span)) = (m, span) else { continue };
            let Some(y) = m.sides[side].as_ref().filter(|_| m.slope == Slope::Far) else { continue };
            let to = Expr::Num(f64::from(dir) * f64::INFINITY);
            let zero = || Num { e: Expr::Num(0.0), i: crate::interval::ZERO, rough: false };
            let (m, b) = if y.infinite().is_none() {
                if *span == Span::Constant {
                    continue;
                }
                (zero(), y.clone())
            } else {
                // If f'(x) goes to m, f(x)/x does so, too.
                let m = self.limit(Op::Limit, &bin('/', self.f.clone(), x.clone()), &to).or_else(|| self.limit(Op::Limit, &self.slope, &to));
                let Some(m) = m.filter(|_| !y.rough) else {
                    out.push(Line::Unknown(dir));
                    continue;
                };
                // √x has the slope 0 at the end, but no asymptote.
                if m.infinite().is_some() || compared(&m, &zero()) == Some(0) {
                    continue;
                }
                let rest = bin('-', self.f.clone(), bin('*', m.e.clone(), x.clone()));
                let Some(b) = self.limit(Op::Limit, &rest, &to) else {
                    out.push(Line::Unknown(dir));
                    continue;
                };
                if b.infinite().is_some() {
                    continue;
                }
                match calculus::straight(&self.fun.tape, dir, (m.i, b.i)) {
                    Some(true) => continue,
                    Some(false) => {}
                    None => {
                        out.push(Line::Unknown(dir));
                        continue;
                    }
                }
                (m, b)
            };
            let same = |l: &&mut Line| matches!(l, Line::Other { m: n, b: c, .. } if is_same(&m.end(), &n.end()) && is_same(&b.end(), &c.end()));
            if let Some(Line::Other { left, right, .. }) = out.iter_mut().find(same) {
                (*left, *right) = (*left || dir < 0, *right || dir > 0);
            } else {
                out.push(Line::Other { m, b, left: dir < 0, right: dir > 0 });
            }
        }
        Ok(out)
    }

    /// An axis or a center of the graph. That none is found says nothing.
    fn symmetry(&self, there: &Set, marks: &[Mark]) -> Option<Symmetry> {
        let mut r = Reader::default();
        let u = r.read(&self.f)?;
        let half = Rat::frac(1, 2);
        let mut middle: Vec<Frac> = vec![Frac::int(0)];
        let inside: Vec<&Mark> = marks.iter().filter(|m| m.slope != Slope::Far && !m.x.rough).collect();
        if let (Some(a), Some(b), None) = (inside.first(), inside.last(), &self.period) {
            middle.push(r.read(&a.x.e)?.add(&r.read(&b.x.e)?)?.scale(&half));
        }
        if let Ok(a) = recall(Op::Derivative, vec![self.f.clone(), Expr::Num(2.0)])
            && inside.is_empty()
            && let Ok(s) = self.set('≡', &a.e, Expr::Num(0.0))
            && s.step.is_none()
            && let (Some(a), Some(b)) = (s.at.first(), s.at.last())
        {
            middle.push(a.add(b)?.scale(&half));
        }
        let num = |p: &Frac| Num::exact(neat(p));
        for c in &middle {
            if is_rough(c) {
                continue;
            }
            let other = c.scale(&Rat::int(2)).sub(&Frac::sum(Sum::kernel(self.v)))?;
            let Ok(w) = put(&u, self.v, &other) else { continue };
            // The gaps, too
            if !there.mirrored(c).and_then(|m| m.same(there)).unwrap_or(false) {
                continue;
            }
            if deep::same(&w, &u) {
                return Some(Symmetry::Axis(num(c)?));
            }
            let d = u.add(&w)?;
            let twice = if depends(&d, self.v) { if there.has(c)? { put(&u, self.v, c).ok()?.scale(&Rat::int(2)) } else { Frac::int(0) } } else { d.clone() };
            if deep::same(&d, &twice) {
                return Some(Symmetry::Center(num(c)?, num(&twice.scale(&half))?));
            }
        }
        None
    }
}

impl Study {
    /// 0.42 instead of 21/50, for somebody who writes decimals
    fn decimals(&mut self) {
        let one = |n: &mut Num| n.e = decimals(&n.e);
        for m in &mut self.marks {
            one(&mut m.x);
            m.sides.iter_mut().flatten().chain(&mut m.y).for_each(one);
        }
        for l in &mut self.lines {
            match l {
                Line::Vertical(x) => one(x),
                Line::Other { m, b, .. } => [m, b].into_iter().for_each(one),
                Line::Unknown(_) => {}
            }
        }
        match &mut self.symmetry {
            Some(Symmetry::Axis(a)) => one(a),
            Some(Symmetry::Center(a, b)) => [a, b].into_iter().for_each(one),
            None => {}
        }
        self.start.iter_mut().for_each(one);
        for e in self.domain.iter_mut().chain(&mut self.period).chain([&mut self.slope]) {
            *e = decimals(e);
        }
    }
    /// Is the graph highest (1) or lowest (−1) at a column, compared with everything beside it?
    pub fn extremum(&self, i: usize) -> Option<i32> {
        let m = &self.marks[i];
        let last = self.marks.len() - 1;
        let (before, after) = match i {
            // After a whole period, everything comes again.
            0 if !self.ring => return None,
            _ if i == last && !self.ring => return None,
            _ if i == 0 || i == last => (self.spans[last - 1], self.spans[0]),
            _ => (self.spans[i - 1], self.spans[i]),
        };
        if m.y.is_none() || !m.joined || (i == 0 || i == last) && !(self.marks[0].joined && self.marks[last].joined) {
            return None;
        }
        match (before, after) {
            (Span::Rising, Span::Falling) => Some(1),
            (Span::Falling, Span::Rising) => Some(-1),
            _ => None,
        }
    }
    /// The largest (1) or smallest (−1) value and the columns where it is
    pub fn most(&self, dir: i32) -> Most {
        let mut all: Vec<&Num> = vec![];
        for n in self.marks.iter().flat_map(|m| m.sides.iter().flatten().chain(&m.y)) {
            if !all.contains(&n) {
                all.push(n);
            }
        }
        // Those that no other one surely exceeds
        let best: Vec<&Num> = all.iter().filter(|n| !all.iter().any(|o| compared(o, n) == Some(dir))).copied().collect();
        if best.iter().any(|n| n.infinite().is_some()) {
            return Most::Nothing;
        }
        // Two rounded numbers can be too close to tell.
        let Some(b) = best.first().copied().cloned().filter(|b| best.iter().all(|n| **n == *b || compared(n, b) == Some(0))) else { return Most::Unknown };
        let is = |m: &Mark| m.y.as_ref().is_some_and(|y| *y == b || compared(y, &b) == Some(0));
        let at: Vec<usize> = (0..self.marks.len()).filter(|&i| is(&self.marks[i])).collect();
        if at.is_empty() { Most::Nothing } else { Most::At(b, at) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::{Stmt, parse};

    fn text(e: &Expr) -> String {
        crate::show::formula(e, &Nobody)
    }
    fn num(n: &Num) -> String {
        match n.infinite() {
            Some(d) => format!("{}{}", if n.rough { "≈" } else { "" }, if d > 0 { "+∞" } else { "−∞" }),
            None => format!("{}{}", if n.rough { "≈" } else { "" }, text(&n.e)),
        }
    }
    /// The table in one line: place, slope, heights, and what is between them
    pub(super) fn line(s: &Study) -> String {
        let mut out = String::new();
        for (i, m) in s.marks.iter().enumerate() {
            let slope = match m.slope {
                Slope::Zero => " 0",
                Slope::None => " ∦",
                Slope::Gap => " ‖",
                Slope::Any | Slope::Far => "",
            };
            let [l, r] = m.sides.each_ref().map(|s| s.as_ref().map_or(String::new(), num));
            let y = match &m.y {
                Some(y) if m.joined => num(y),
                Some(y) => format!("{l}|{}|{r}", num(y)),
                None if m.slope == Slope::Far => l + &r,
                None => format!("{l}‖{r}"),
            };
            let kind = s.extremum(i).map_or("", |k| if k > 0 { " max" } else { " min" });
            out += &format!("[{}{slope}: {y}{kind}]", num(&m.x));
            out += s.spans.get(i).map_or("", |s| match s {
                Span::Rising => " ↗ ",
                Span::Falling => " ↘ ",
                Span::Constant => " → ",
                Span::Nothing => " ▨ ",
            });
        }
        if let Some(d) = &s.domain {
            out += &format!("; D: {}", text(d));
        }
        for l in &s.lines {
            out += &match l {
                Line::Vertical(x) => format!("; x = {}", num(x)),
                Line::Unknown(dir) => format!("; y = ? ({}∞)", if *dir < 0 { "−" } else { "+" }),
                Line::Other { m, b, left, right } => format!("; y = {}·x + {}{}", num(m), num(b), if *left && *right { "" } else if *left { " (−∞)" } else { " (+∞)" }),
            };
        }
        match &s.symmetry {
            Some(Symmetry::Axis(a)) => out += &format!("; axis x = {}", num(a)),
            Some(Symmetry::Center(a, b)) => out += &format!("; center ({}, {})", num(a), num(b)),
            None => {}
        }
        if let Some(t) = &s.period {
            out += &format!("; period {}", text(t));
        }
        for (dir, name) in [(1, "largest"), (-1, "smallest")] {
            match s.most(dir) {
                Most::At(n, at) => out += &format!("; {name} {} at {}", num(&n), at.iter().map(|&i| num(&s.marks[i].x)).collect::<Vec<_>>().join(", ")),
                Most::Nothing => {}
                Most::Unknown => out += &format!("; {name} ?"),
            }
        }
        out
    }
    fn read(src: &str) -> Expr {
        match parse(src, &Nobody) {
            Ok((_, Stmt::Expr(e) | Stmt::Function(_, e))) => e,
            e => panic!("{src}: {e:?}"),
        }
    }
    pub(super) fn show(src: &str) -> String {
        let p: Vec<&str> = src.split(" ; ").collect();
        let range = (p.len() > 2).then(|| (read(p[1]), read(p[2])));
        match study(&read(p[0]), &Expr::Var(0), range) {
            Ok(s) => line(&s),
            Err(e) => format!("{e:?}"),
        }
    }
    /// Functions from schoolbooks and their tables, which were checked by hand. With WRITE, the file is written anew.
    #[test]
    fn tables() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/studies.txt");
        let old = std::fs::read_to_string(path).unwrap();
        let new: String = old.lines().filter(|l| !l.is_empty() && !l.starts_with(' ')).map(|l| format!("{l}\n    {}\n", show(l))).collect();
        if std::env::var("WRITE").is_ok() {
            std::fs::write(path, new).unwrap();
        } else if let Some((a, b)) = new.lines().zip(old.lines()).find(|(a, b)| a != b) {
            panic!("{a}\ninstead of\n{b}");
        }
    }
    /// Other parts of the program must agree: the solutions of f(x) = 0 are where the arrows cross 0, and the engine for graphs
    /// finds the same asymptotes.
    fn strange(f: &Expr, s: &Study) -> Option<String> {
        if let (Some(a), None) = (&s.zeros, &s.period) {
            fn count(e: &Expr) -> Option<usize> {
                match e {
                    Expr::Bin('∨', a, b) => Some(count(a)? + count(b)?),
                    Expr::Bin('≡' | '≈', _, b) => b.eval(&Nobody).number().map(|_| 1),
                    Expr::Bool(false) => Some(0),
                    _ => None,
                }
            }
            let sign = |n: &Num| n.infinite().unwrap_or_else(|| n.i.sign());
            // Zeros in the table, unless a height is too close to 0
            let mut n = 0;
            let mut sure = true;
            for (i, m) in s.marks.iter().enumerate() {
                if let Some(y) = &m.y {
                    n += usize::from(y.e == Expr::Num(0.0));
                    sure &= y.e == Expr::Num(0.0) || sign(y) != 0;
                }
                if let (Some(l), Some(r)) = (&m.sides[1], s.marks.get(i + 1).and_then(|m| m.sides[0].as_ref())) {
                    if s.spans[i] == Span::Constant {
                        sure &= sign(l) != 0;
                    }
                    n += usize::from(sign(l) * sign(r) < 0);
                    sure &= [l, r].iter().all(|n| n.e == Expr::Num(0.0) || sign(n) != 0);
                }
            }
            if let (Some(k), true) = (count(&a.e), sure) && k != n {
                return Some(format!("{n} zeros in the table, but {}", text(&a.e)));
            }
        }
        let fun = Fun::new(f, &Nobody);
        let r = calculus::asymptotes(&fun.tape, None).filter(|r| r.all)?;
        let near = |a: &I, b: &I| !I::new(a.lo - 1e-6 * (1.0 + a.lo.abs()), a.hi + 1e-6 * (1.0 + a.hi.abs())).and(*b).is_empty();
        let others: Vec<_> = s.lines.iter().filter_map(|l| if let Line::Other { m, b, .. } = l { Some((m, b)) } else { None }).collect();
        let unknown = s.lines.iter().any(|l| matches!(l, Line::Unknown(_)));
        // 0/(x − 5) is a line itself.
        let is_line = [s.spans.first(), s.spans.last()].contains(&Some(&Span::Constant));
        for (m, b, _) in &r.others {
            if !unknown && !is_line && !others.iter().any(|o| near(&o.0.i, m) && near(&o.1.i, b)) {
                return Some(format!("the graph has the asymptote {} x + {}", m.mid(), b.mid()));
            }
        }
        for o in &others {
            if !r.others.iter().any(|l| near(&o.0.i, &l.0) && near(&o.1.i, &l.1)) {
                return Some(format!("the graph has no asymptote {} x + {}", num(o.0), num(o.1)));
            }
        }
        if s.period.is_none() {
            let v = s.lines.iter().filter(|l| matches!(l, Line::Vertical(_))).count();
            if v != r.vertical.len() {
                return Some(format!("{} vertical asymptotes in the graph", r.vertical.len()));
            }
        }
        None
    }
    /// Nothing contradicts itself, whatever the formula is.
    #[test]
    fn random_studies() {
        let (mut bad, mut good, mut all) = (vec![], 0, 0);
        for i in super::super::tests::seeds(150) {
            let mut c = super::super::check::Chance(i.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let depth = 1 + c.next(4) as u32;
            let f = super::super::tests::formula(&mut c, depth, false);
            if super::super::tests::is_empty(&f) {
                continue;
            }
            all += 1;
            match study(&f, &Expr::Var(0), None) {
                Ok(s) => {
                    good += 1;
                    if let Some(why) = strange(&f, &s) {
                        bad.push(format!("{i}: {}: {why}\n    {}", text(&f), line(&s)));
                    }
                }
                Err(Fail::Mistake) => bad.push(format!("{i}: {}", text(&f))),
                Err(_) => {}
            }
        }
        println!("{all} functions, {good} tables");
        assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
    }
    /// Not a test: shows the tables of the formulas in a file.
    #[test]
    #[ignore]
    fn shown() {
        for l in std::fs::read_to_string(std::env::var("FILE").unwrap()).unwrap().lines().filter(|l| !l.is_empty()) {
            let (w, t) = (crate::formula::work(), std::time::Instant::now());
            println!("{l}\n      {}  ({} M, {} ms)", show(l), (crate::formula::work() - w) / 1_000_000, t.elapsed().as_millis());
        }
    }
}
