//! Formulas in one variable, evaluated on whole intervals together with their derivatives.
//!
//! The coefficients `f, f', f''/2, f'''/6, …` follow from the rules of differentiation, so
//! nothing is estimated from neighbouring values. See [`crate::interval`] for the rounding.

use crate::interval::*;
use crate::rational::Q;
use std::cell::Cell;
use std::cmp::Ordering;
use std::sync::Arc;

/// How many coefficients there can be
pub const MAX: usize = 16;

thread_local! {
    static WORK: Cell<u64> = const { Cell::new(0) };
    /// The work after which everything is given up
    static UNTIL: Cell<u64> = const { Cell::new(u64::MAX) };
    /// What [`owe`] has added inside of the innermost [`up_to`]
    static OWED: Cell<u64> = const { Cell::new(0) };
}
/// How much was calculated so far, in units that take about a nanosecond on a fast computer. Limits for the work are
/// written in these and not in seconds, so that every machine finds the same.
pub fn work() -> u64 {
    WORK.get()
}
pub(crate) fn worked(n: usize) {
    WORK.set(WORK.get().wrapping_add(n as u64));
}
/// Has all of it been too much work?
pub(crate) fn is_over() -> bool {
    work() >= UNTIL.get()
}
/// May this much be done? If that would be too much, everything is given up.
pub(crate) fn may(n: usize) -> bool {
    let is = work().saturating_add(n as u64) < UNTIL.get();
    if !is {
        UNTIL.set(0);
    }
    is
}
/// Runs many calculations one after the other, which are given up when all of them together have been too much work.
pub(crate) fn up_to<T>(most: u64, f: impl FnOnce() -> T) -> T {
    let (until, owed) = (UNTIL.get(), OWED.replace(0));
    let own = until.min(work() + most);
    UNTIL.set(own);
    let r = f();
    // What was given up because of the limit around this one is over for all that comes after it, too.
    let given_up = UNTIL.get() == 0 && own == until;
    UNTIL.set(if given_up { 0 } else { until });
    owe(OWED.replace(owed));
    r
}
/// The result and how much work it is, no matter what was known already. This is only for the inside of [`up_to`].
pub(crate) fn worth<T>(f: impl FnOnce() -> T) -> (T, u64) {
    let before = (work(), OWED.get());
    let r = f();
    (r, work() - before.0 + OWED.get() - before.1)
}
/// Something was known already. It counts as if it were done again: what is given up must not depend on what was asked before.
pub(crate) fn owe(work: u64) {
    if UNTIL.get() < u64::MAX {
        UNTIL.set(UNTIL.get().saturating_sub(work));
        OWED.set(OWED.get() + work);
    }
}

/// Steps for a machine with a stack: `x 2 ^ 1 +`
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    X,
    /// A number, and the same as a fraction if it is one
    Con(I, Q),
    Add,
    Sub,
    Mul,
    Div,
    Neg,
    Pow(u32),
    /// `x^(1/n)`; for odd `n` also of negative numbers
    Root(u32),
    /// A power with a fixed exponent, for `x ≥ 0`
    Real(I, Q),
    /// `a^b`, for `a > 0`
    Power,
    Exp,
    Ln,
    Log10,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sinh,
    Cosh,
    Tanh,
    Abs,
    Floor,
    Ceil,
    Round,
    Sign,
    Min,
    Max,
    // Conditions have a stack of their own.
    Less,
    LessEq,
    Equal,
    And,
    Or,
    Not,
    /// So many pairs of a condition and a value, and perhaps a value for the rest
    If(u8, bool),
    /// Another function, or one of its derivatives, at the value on the stack
    Call(Arc<Tape>, u8),
}

impl Op {
    /// A number that was typed: 0.1 means a tenth.
    pub fn num(v: f64) -> Op {
        // More than 15 digits are not typed but calculated.
        let q = Q::decimal(v);
        Op::Con(if q.known() && q == Q::exact(v) { I::at(v) } else { I::decimal(v) }, q)
    }
    /// A number that was calculated from others: the decimal or fraction it is meant to be, or all
    /// numbers that it can be because of rounding. `off` is the size of others that were added.
    pub fn meant(v: f64, off: f64) -> Op {
        // One in fifteen lengths like √5 has only 15 digits as a number of the machine.
        match Op::measured(v, off) {
            Op::Con(_, q) if !q.known() && off == 0.0 && Q::typed(v, 15).is_some_and(|q| q.known()) => Op::num(v),
            r => r,
        }
    }
    /// The same for a length or another number that nobody has typed
    pub fn measured(v: f64, off: f64) -> Op {
        let typed = |digits: usize| Q::typed(v, digits).is_some_and(|q| q.known());
        if off == 0.0 && typed(12) || v == v.round() && v.abs() < 1e9 {
            return Op::num(v);
        }
        let i = I::at(v).widened(8.0 * f64::EPSILON * (v.abs() + off));
        let s = if i.has(0.0) { 0.0 } else { i.simplest() };
        let q = Q::decimal(s);
        if q.known() && q.d <= 1_000_000_000 && q.n.abs() <= 1_000_000_000_000 {
            return Op::frac(q);
        }
        let q = Q::within(i);
        if q.known() && q.d <= 10_000 && q.n.abs() <= 100_000_000 { Op::frac(q) } else { Op::Con(i, Q::NONE) }
    }
    /// A number of the machine, with all its digits
    pub fn at(v: f64) -> Op {
        Op::Con(I::at(v), Q::exact(v))
    }
    pub fn frac(q: Q) -> Op {
        Op::Con(q.interval(), q)
    }
}

/// The values of a formula on an interval. There is room for `C` coefficients: most of the time only few are asked for,
/// and carrying the others around takes longer than calculating.
#[derive(Clone, Copy, Debug)]
pub struct Jet<const C: usize = MAX> {
    /// `c[k]` contains the k-th derivative divided by `k!`, wherever that exists. All are empty
    /// if the formula has no value anywhere in the interval.
    pub c: [I; C],
    pub n: usize,
    /// Surely defined everywhere in the interval
    pub def: bool,
    /// Surely continuous wherever it is defined
    pub cont: bool,
    /// So many derivatives surely exist and are continuous, also across the ends of the interval
    pub smooth: u8,
    /// Surely never 0, also if the interval of values is everything: 1/x
    pub nz: bool,
    /// Does not depend on x
    con: bool,
}

pub const FREE: u8 = u8::MAX;

/// What a condition can be in an interval
#[derive(Clone, Copy, Debug)]
struct Tri {
    t: bool,
    f: bool,
    /// It surely has a value everywhere.
    def: bool,
    /// It can change at a point of the interval or at its ends.
    edge: bool,
}

#[allow(clippy::should_implement_trait)]
impl<const C: usize> Jet<C> {
    pub fn num(v: I, n: usize) -> Jet<C> {
        let mut c = [ZERO; C];
        c[0] = v;
        let j = Jet { c, n, def: true, cont: true, smooth: FREE, nz: false, con: true };
        if v.is_empty() { j.none() } else { j }
    }
    /// The variable itself
    pub fn x(v: I, n: usize) -> Jet<C> {
        let mut j = Jet::num(v, n);
        j.c[1] = if v.is_empty() { NONE } else { ONE };
        j.con = false;
        j
    }
    pub fn none(mut self) -> Jet<C> {
        self.c = [NONE; C];
        Jet { def: false, cont: true, smooth: 0, nz: true, con: false, ..self }
    }
    pub fn is_none(&self) -> bool {
        self.c[0].is_empty()
    }
    pub fn nonzero(&self) -> bool {
        self.nz || !self.c[0].has(0.0)
    }
    /// The k-th derivative itself
    pub fn der(&self, k: usize) -> I {
        self.c[k].scale((1..=k).map(|v| v as f64).product())
    }
    fn with<const D: usize>(&self, o: &Jet<D>, c: [I; C]) -> Jet<C> {
        Jet {
            c, n: self.n, def: self.def && o.def, cont: self.cont && o.cont, smooth: self.smooth.min(o.smooth), nz: false,
            con: self.con && o.con,
        }
    }
    /// Nothing is known about the derivatives from the `from`-th on.
    fn unknown(mut self, from: usize) -> Jet<C> {
        self.c[from.min(C)..].iter_mut().for_each(|c| *c = ALL);
        self.con = false;
        self
    }
    fn first(mut self, v: I) -> Jet<C> {
        let w = self.c[0].and(v);
        if !w.is_empty() {
            self.c[0] = w;
        }
        self
    }
    fn neg(&self) -> Jet<C> {
        let mut r = *self;
        r.c[..self.n].iter_mut().for_each(|c| *c = c.neg());
        r
    }
    fn add(&self, o: &Jet<C>) -> Jet<C> {
        if self.is_none() || o.is_none() {
            return self.none();
        }
        if self.con && !o.con {
            return o.add(self);
        }
        let mut c = self.c;
        c[0] = c[0].add(o.c[0]);
        if !o.con {
            (1..self.n).for_each(|k| c[k] = c[k].add(o.c[k]));
        }
        self.with(o, c)
    }
    fn mul(&self, o: &Jet<C>) -> Jet<C> {
        if self.is_none() || o.is_none() {
            return self.none();
        }
        // Nothing but 0, not only at one place like sign(x)
        let zero = |j: &Jet<C>| j.con && j.c[0] == ZERO && j.cont && j.smooth == FREE;
        if self.def && o.def && (zero(self) || zero(o)) {
            // 0 · arccos x has no derivative at 1, where it ends.
            let smooth = if self.smooth.min(o.smooth) == 0 { 0 } else { FREE };
            return Jet { smooth, ..Jet::num(ZERO, self.n) };
        }
        if self.con && !o.con {
            return o.mul(self);
        }
        let mut c = self.c;
        for k in (0..self.n).rev() {
            c[k] = if o.con {
                c[k].mul(o.c[0])
            } else {
                (1..=k).fold(self.c[k].mul(o.c[0]), |s, j| s.add(self.c[k - j].mul(o.c[j])))
            };
        }
        Jet { nz: self.nonzero() && o.nonzero(), ..self.with(o, c) }
    }
    fn div(&self, o: &Jet<C>) -> Jet<C> {
        if self.is_none() || o.is_none() || o.c[0] == ZERO {
            return self.none();
        }
        let mut c = [ZERO; C];
        for k in 0..self.n {
            let s = if o.con { self.c[k] } else { (1..=k).fold(self.c[k], |s, j| s.sub(o.c[j].mul(c[k - j]))) };
            c[k] = s.div(o.c[0]);
        }
        let r = Jet { nz: self.nonzero(), ..self.with(o, c) };
        if o.nonzero() { r } else { Jet { def: false, cont: false, smooth: 0, ..r }.unknown(1) }
    }
    /// `g` contains the coefficients of a function at the values of this one. The result has
    /// those of both, one after the other.
    fn then(&self, g: &[I]) -> Jet<C> {
        let mut c = [ZERO; C];
        if self.con {
            c[0] = g[0];
            return self.with(self, c);
        }
        // Horner's scheme with the powers of u − u₀, cut after `n` places
        let last = (1..self.n).rev().find(|&k| self.c[k] != ZERO).unwrap_or(0);
        for (i, g) in g[..self.n].iter().enumerate().rev() {
            // The lower places are still needed, so from the top down
            for k in (1..self.n - i).rev() {
                c[k] = (1..=k.min(last)).fold(ZERO, |s, j| s.add(self.c[j].mul(c[k - j])));
            }
            c[0] = *g;
        }
        self.with(self, c)
    }
    fn pow(&self, n: u32) -> Jet<C> {
        let u = self.c[0];
        if n == 2 && !self.is_none() {
            let mut c = [ZERO; C];
            c[0] = u.powi(2);
            for k in 1..if self.con { 1 } else { self.n } {
                c[k] = (0..k.div_ceil(2)).fold(ZERO, |s, j| s.add(self.c[j].mul(self.c[k - j]))).scale(2.0);
                if k % 2 == 0 {
                    c[k] = c[k].add(self.c[k / 2].powi(2));
                }
            }
            return Jet { nz: self.nonzero(), ..self.with(self, c) };
        }
        let mut g = [ZERO; C];
        // `n over k`, which is exact as long as it fits
        let mut b = ONE;
        for (k, g) in (0..=n).zip(&mut g[..self.n]) {
            *g = u.powi(n - k).mul(b);
            b = b.scale(f64::from(n - k)).div(I::at(f64::from(k) + 1.0));
        }
        if self.is_none() { self.none() } else { Jet { nz: n == 0 || self.nonzero(), ..self.then(&g) } }
    }
    /// A power with a fixed exponent. At 0 the higher derivatives can be infinite.
    fn real(&self, e: I) -> Jet<C> {
        let x = self.c[0].and(I::new(0.0, f64::INFINITY));
        // 0 to the power of −1 has no value.
        if x.is_empty() || x == ZERO && e.lo <= 0.0 {
            return self.none();
        }
        let mut g = [ZERO; C];
        let mut b = ONE;
        for (k, g) in g[..self.n].iter_mut().enumerate() {
            let j = I::at(k as f64);
            *g = x.powf(e.sub(j)).mul(b);
            b = b.mul(e.sub(j)).div(I::at(k as f64 + 1.0));
        }
        let r = Jet { nz: self.nonzero(), ..self.then(&g) };
        if self.c[0].lo > 0.0 {
            return r;
        }
        // Below 0 there is nothing: at the end of the domain, there is no derivative.
        Jet { def: self.def && self.c[0].lo >= 0.0 && e.lo > 0.0, smooth: 0, ..r }
    }
    fn root(&self, n: u32) -> Jet<C> {
        let x = self.c[0];
        let r = |v: f64| {
            let v = I::at(v);
            let w = if n == 2 { v.sqrt() } else { v.powf(ONE.div(I::at(f64::from(n)))) };
            // Roots like 2 and 0.5 are exact.
            let s = (w.mid() * 1024.0).round() / 1024.0;
            if w.width() > 0.0 && I::at(s).powi(n) == v { I::at(s) } else { w }
        };
        let roots = |x: I| I::new(r(x.lo).lo, r(x.hi).hi);
        let even = n.is_multiple_of(2);
        if self.is_none() || even && x.hi < 0.0 {
            return self.none();
        }
        if !even && x.lo < 0.0 && x.hi <= 0.0 {
            return self.neg().root(n).neg();
        }
        if even || x.lo >= 0.0 {
            let e = ONE.div(I::at(f64::from(n)));
            return self.real(e).first(roots(x.and(I::new(0.0, f64::INFINITY))));
        }
        // On both sides of 0 it rises, at 0 infinitely fast.
        let y = I::new(-r(-x.lo).hi, r(x.hi).hi);
        let mut g = [ALL; C];
        (g[0], g[1]) = (y, ONE.div(y.powi(n - 1).scale(f64::from(n))));
        Jet { nz: self.nonzero(), smooth: 0, ..self.then(&g) }
    }
    /// `j · c[j]`: the derivative, moved by one place
    fn slope(&self) -> [I; C] {
        let mut w = self.c;
        (2..self.n).filter(|&j| self.c[j] != ZERO).for_each(|j| w[j] = w[j].scale(j as f64));
        w
    }
    fn exp(&self) -> Jet<C> {
        if self.is_none() {
            return self.none();
        }
        let mut c = [ZERO; C];
        c[0] = self.c[0].exp();
        if !self.con {
            let w = self.slope();
            for k in 1..self.n {
                let s = (1..=k).filter(|&j| w[j] != ZERO).fold(ZERO, |s, j| s.add(w[j].mul(c[k - j])));
                c[k] = s.div(I::at(k as f64));
            }
        }
        Jet { nz: true, ..self.with(self, c) }
    }
    fn ln(&self, ten: bool) -> Jet<C> {
        let x = self.c[0].and(I::new(0.0, f64::INFINITY));
        if x.is_empty() || x.hi <= 0.0 {
            return self.none();
        }
        let mut c = [ZERO; C];
        c[0] = x.ln();
        if !self.con {
            for k in 1..self.n {
                let s = (1..k).fold(ZERO, |s, j| s.add(c[j].mul(self.c[k - j]).scale(j as f64)));
                c[k] = self.c[k].sub(s.div(I::at(k as f64))).div(x);
            }
        }
        if ten {
            c[0] = x.log10();
            let k = ONE.div(I::at(10.0).ln());
            c[1..self.n].iter_mut().for_each(|c| *c = c.mul(k));
        }
        let r = self.with(self, c);
        if self.c[0].lo > 0.0 { r } else { Jet { def: false, smooth: 0, ..r } }
    }
    /// Sine and cosine, or the hyperbolic ones
    fn waves(&self, hyp: bool) -> (Jet<C>, Jet<C>) {
        if self.is_none() {
            return (self.none(), self.none());
        }
        let u = self.c[0];
        let (mut s, mut c) = ([ZERO; C], [ZERO; C]);
        (s[0], c[0]) = if hyp { (u.sinh(), u.cosh()) } else { (u.sin(), u.cos()) };
        if !self.con {
            let w = self.slope();
            for k in 1..self.n {
                for (j, w) in w.iter().enumerate().take(k + 1).skip(1).filter(|w| *w.1 != ZERO) {
                    s[k] = s[k].add(w.mul(c[k - j]));
                    let t = w.mul(s[k - j]);
                    c[k] = if hyp { c[k].add(t) } else { c[k].sub(t) };
                }
                let k0 = I::at(k as f64);
                (s[k], c[k]) = (s[k].div(k0), c[k].div(k0));
            }
        }
        (self.with(self, s), Jet { nz: hyp, ..self.with(self, c) })
    }
    fn tan(&self) -> Jet<C> {
        let (s, c) = self.waves(false);
        let r = s.div(&c);
        if c.c[0].has(0.0) || self.is_none() || self.c[0].width() > 3.0 {
            return r;
        }
        // Between two poles it rises.
        let u = self.c[0];
        r.first(I::at(u.lo).sin().div(I::at(u.lo).cos()).or(I::at(u.hi).sin().div(I::at(u.hi).cos())))
    }
    /// The function whose value is `c0` and whose derivative is `self' · s`
    fn integrate(&self, c0: I, s: &Jet<C>) -> Jet<C> {
        let mut c = [ZERO; C];
        c[0] = c0;
        if s.is_none() {
            return self.with(self, c).unknown(1);
        }
        if !self.con {
            let w = self.slope();
            for k in 1..self.n {
                let t = (1..=k).filter(|&j| w[j] != ZERO).fold(ZERO, |t, j| t.add(w[j].mul(s.c[k - j])));
                c[k] = t.div(I::at(k as f64));
            }
        }
        self.with(self, c)
    }
    fn asin(&self) -> Jet<C> {
        let x = self.c[0].and(I::new(-1.0, 1.0));
        if x.is_empty() {
            return self.none();
        }
        let r = self.integrate(x.asin(), &Jet::num(ONE, self.n).add(&self.pow(2).neg()).real(I::at(-0.5)));
        if self.c[0].mag() < 1.0 { r } else { Jet { def: self.def && self.c[0].mag() <= 1.0, smooth: 0, ..r } }
    }
    fn acos(&self) -> Jet<C> {
        let r = self.asin().neg();
        if r.is_none() { r } else { Jet { c: { let mut c = r.c; c[0] = self.c[0].acos(); c }, ..r } }
    }
    fn atan(&self) -> Jet<C> {
        if self.is_none() { self.none() } else { self.integrate(self.c[0].atan(), &Jet::num(ONE, self.n).div(&Jet::num(ONE, self.n).add(&self.pow(2)))) }
    }
    fn tanh(&self) -> Jet<C> {
        if self.is_none() {
            return self.none();
        }
        // t' = 1 − t²
        let (mut t, mut w) = ([ZERO; C], [ZERO; C]);
        t[0] = self.c[0].tanh();
        // Far out this is much smaller than the rounding errors of t².
        w[0] = ONE.sub(t[0].powi(2)).and(I::new(0.0, 1.0)).and(ONE.div(self.c[0].cosh().powi(2)));
        if !self.con {
            let u = self.slope();
            for k in 1..self.n {
                let s = (1..=k).filter(|&j| u[j] != ZERO).fold(ZERO, |s, j| s.add(u[j].mul(w[k - j])));
                t[k] = s.div(I::at(k as f64));
                w[k] = (0..=k).fold(ZERO, |s, j| s.sub(t[j].mul(t[k - j])));
            }
        }
        Jet { nz: self.nonzero(), ..self.with(self, t) }
    }
    fn abs(&self) -> Jet<C> {
        let x = self.c[0];
        if self.is_none() {
            return self.none();
        }
        if x.lo >= 0.0 || x.hi <= 0.0 {
            let r = if x.lo >= 0.0 { *self } else { self.neg() };
            // At 0 itself it has a corner, also if only one side belongs to the interval.
            return if x.has(0.0) { Jet { smooth: 0, ..r } } else { r };
        }
        let mut r = Jet { smooth: 0, ..*self };
        r.c[0] = I::new(0.0, x.mag());
        r.c[1] = self.c[1].or(self.c[1].neg());
        r.unknown(2)
    }
    /// A function with steps. `edge` tells whether a step can be at one of the ends.
    fn step(&self, f: fn(f64) -> f64, edge: fn(f64) -> bool) -> Jet<C> {
        if self.is_none() {
            return self.none();
        }
        let x = self.c[0];
        let v = I::new(f(x.lo), f(x.hi));
        let r = Jet { def: self.def, cont: self.cont, smooth: self.smooth, ..Jet::num(v, self.n) };
        if v.lo < v.hi {
            return Jet { cont: false, smooth: 0, ..r }.unknown(1);
        }
        if edge(x.lo) || edge(x.hi) { Jet { smooth: 0, ..r } } else { r }
    }
    fn max(&self, o: &Jet<C>) -> Jet<C> {
        let (a, b) = (self.c[0], o.c[0]);
        if self.is_none() || o.is_none() {
            return self.none();
        }
        let flags = self.with(o, self.c);
        let pick = |j: &Jet<C>, smooth: u8| Jet { def: flags.def, cont: flags.cont, smooth, ..*j };
        if a.lo > b.hi {
            return pick(self, flags.smooth);
        }
        if b.lo > a.hi {
            return pick(o, flags.smooth);
        }
        let mut r = self.or(o);
        r.c[0] = I::new(a.lo.max(b.lo), a.hi.max(b.hi));
        (r.def, r.cont) = (flags.def, flags.cont);
        r.unknown(2)
    }
    /// Everything that one of the two can be
    fn or(&self, o: &Jet<C>) -> Jet<C> {
        let mut c = self.c;
        (0..self.n).for_each(|k| c[k] = c[k].or(o.c[k]));
        Jet { c, n: self.n, def: self.def && o.def, cont: false, smooth: 0, nz: self.nonzero() && o.nonzero(), con: false }
    }
    /// The `d`-th derivative of a function as a function of its own
    pub fn shifted(&self, d: usize) -> Jet<C> {
        if d == 0 || self.is_none() {
            return *self;
        }
        let mut r = *self;
        for k in 0..C {
            // (k+1)(k+2) … (k+d)
            r.c[k] = if k + d < self.n { self.c[k + d].scale((k + 1..=k + d).map(|v| v as f64).product()) } else { ALL };
        }
        r.nz = false;
        let ok = usize::from(self.smooth) >= d;
        Jet { def: r.def && ok, cont: r.cont && ok, smooth: if self.smooth == FREE { FREE } else { self.smooth.saturating_sub(d as u8) }, ..r }
    }

    /// With room for more or fewer coefficients. Nothing is known about those that are not there.
    fn sized<const D: usize>(&self) -> Jet<D> {
        let mut c = [if self.is_none() { NONE } else { ALL }; D];
        c.iter_mut().zip(&self.c[..self.n]).for_each(|(c, v)| *c = *v);
        Jet { c, n: self.n.min(D), def: self.def, cont: self.cont, smooth: self.smooth, nz: self.nz, con: self.con }
    }
    /// Only the first `n` coefficients
    pub fn cut(self, n: usize) -> Jet<C> {
        Jet { n, ..self }
    }

    /// Quotient of two functions that are both 0 at a point `p` of the interval. `n` and `d` are
    /// their values there. `N(x) = (x-p)^m n(x)`, and the coefficients of `n` are those of `N`,
    /// moved by `m` places. `p` itself, where the quotient has no value, does not count.
    fn div_at(&self, o: &Jet<C>, n: &Jet<C>, d: &Jet<C>) -> Jet<C> {
        let zeros = |j: &Jet<C>| {
            let size = j.c[1..j.n].iter().fold(0.0f64, |m, c| if c.is_finite() { m.max(c.mag()) } else { m });
            j.c[..j.n].iter().take_while(|c| **c == ZERO || c.has(0.0) && c.mag() < 1e-12 * size).count()
        };
        let m = zeros(d);
        let fine = |j: &Jet<C>| j.def && j.cont && usize::from(j.smooth) >= m;
        if m == 0 || m + 1 >= self.n || zeros(n) < m || !fine(self) || !fine(o) {
            return self.div(o);
        }
        let mv = |j: &Jet<C>| {
            let mut r = *j;
            (0..C).for_each(|k| r.c[k] = if k + m < j.n { j.c[k + m] } else { ALL });
            Jet { nz: false, con: false, ..r }
        };
        mv(self).div(&mv(o))
    }
}

/// A formula. It has no variables but x: numbers of the figure are already filled in.
#[derive(Clone, Debug, PartialEq)]
pub struct Tape {
    pub ops: Vec<Op>,
    /// How much work one evaluation is, with all functions that are called
    pub cost: usize,
    /// Can it have gaps or jumps at all?
    pub torn: bool,
    weight: Weight,
}

/// How long the steps of a formula take, in the units of [`work`], without the functions that are called: once, and for
/// every pair of coefficients
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Weight {
    once: usize,
    pair: usize,
}
impl Weight {
    /// Measured
    fn of(op: &Op) -> Weight {
        let (once, pair) = match op {
            Op::Mul => (20, 6),
            Op::Div => (20, 18),
            Op::Pow(_) => (40, 18),
            Op::Exp | Op::Ln | Op::Log10 => (30, 18),
            Op::Sin | Op::Cos | Op::Sinh | Op::Cosh => (60, 36),
            Op::Tan | Op::Tanh | Op::Asin | Op::Acos | Op::Atan => (80, 50),
            Op::Root(_) | Op::Real(..) | Op::Power => (150, 80),
            _ => (25, 1),
        };
        Weight { once, pair }
    }
}

/// Formulas beyond this have no value: functions that call each other can grow without limits.
const COSTLY: usize = 20_000;

impl Tape {
    pub fn new(ops: Vec<Op>) -> Tape {
        let cost = ops.iter().map(|o| if let Op::Call(t, _) = o { t.cost } else { 1 }).fold(0, usize::saturating_add);
        if cost > COSTLY {
            return Tape::new(vec![Op::Con(NONE, Q::NONE)]);
        }
        let weight = ops.iter().map(Weight::of).fold(Weight::default(), |s, w| Weight { once: s.once + w.once, pair: s.pair + w.pair });
        let whole = |o: &Op| match o {
            Op::X | Op::Add | Op::Sub | Op::Mul | Op::Neg | Op::Pow(_) | Op::Exp | Op::Sin | Op::Cos | Op::Atan => true,
            Op::Sinh | Op::Cosh | Op::Tanh | Op::Abs | Op::Min | Op::Max => true,
            Op::Con(v, _) => !v.is_empty(),
            Op::Root(n) => n % 2 == 1,
            Op::Call(t, 0) => !t.torn,
            _ => false,
        };
        Tape { torn: !ops.iter().all(whole), cost, weight, ops }
    }
    /// How much work it is to calculate one value, once as a number and once as an interval
    pub fn sample(&self) -> usize {
        self.weight.once + 5 * self.cost
    }
    /// `y = m x + b`
    pub fn line(m: f64, b: f64) -> Tape {
        Tape::new(vec![Op::X, Op::at(m), Op::Mul, Op::at(b), Op::Add])
    }
    /// This minus another one
    pub fn minus(self: &Arc<Tape>, o: &Arc<Tape>) -> Tape {
        if self.ops == o.ops {
            // 0, but only where there are values
            return Tape::new([&self.ops[..], &[Op::frac(Q::ZERO), Op::Mul]].concat());
        }
        let all = [&self.ops[..], &o.ops[..], &[Op::Sub]].concat();
        Tape::new(all)
    }

    /// The first `n` coefficients everywhere in `x`
    pub fn jet(&self, x: I, n: usize) -> Jet {
        self.jets([x], n)[0]
    }
    /// The same near a point `p` where a quotient can be 0/0
    pub fn near(&self, x: I, p: I, n: usize) -> Jet {
        self.jets([x.or(p), p], n)[0]
    }
    /// The values in an interval
    pub fn range(&self, x: I) -> I {
        self.run([Jet::<2>::x(x, 1)])[0].c[0]
    }
    fn jets<const M: usize>(&self, x: [I; M], n: usize) -> [Jet; M] {
        fn run<const C: usize, const M: usize>(t: &Tape, x: [I; M], n: usize) -> [Jet; M] {
            t.run(x.map(|x| Jet::<C>::x(x, n))).map(|j| j.sized())
        }
        match n {
            0..=2 => run::<2, M>(self, x, n),
            3..=4 => run::<4, M>(self, x, n),
            5..=8 => run::<8, M>(self, x, n),
            _ => self.run(x.map(|x| Jet::x(x, n))),
        }
    }

    fn run<const C: usize, const M: usize>(&self, x: [Jet<C>; M]) -> [Jet<C>; M] {
        let n = x[0].n;
        worked(M * (self.weight.once + self.weight.pair * (n * n - 1)));
        let mut st: Vec<[Jet<C>; M]> = Vec::with_capacity(8);
        let mut tr: Vec<[Tri; M]> = vec![];
        for op in &self.ops {
            match op {
                Op::X => st.push(x),
                Op::Con(v, _) => st.push([Jet::num(*v, n); M]),
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Power | Op::Min | Op::Max => {
                    let (Some(b), Some(a)) = (st.pop(), st.pop()) else { break };
                    st.push(std::array::from_fn(|i| {
                        let (a0, b0) = (&a[i], &b[i]);
                        if *op == Op::Div && M == 2 && b0.c[0].has(0.0) { a0.div_at(b0, &a[M - 1], &b[M - 1]) } else { two(op, a0, b0) }
                    }));
                }
                Op::Less | Op::LessEq | Op::Equal => {
                    let (Some(b), Some(a)) = (st.pop(), st.pop()) else { break };
                    tr.push(std::array::from_fn(|i| compare(op, &a[i], &b[i])));
                }
                Op::And | Op::Or => {
                    let (Some(b), Some(a)) = (tr.pop(), tr.pop()) else { break };
                    // `a or b` is `not (not a and not b)`.
                    let all = |a: Tri, b: Tri| {
                        let never = |x: Tri| x.def && !x.t;
                        let def = a.def && b.def || never(a) || never(b);
                        Tri { t: a.t && b.t, f: a.f || b.f, def, edge: a.edge || b.edge }
                    };
                    tr.push(std::array::from_fn(|i| if *op == Op::And { all(a[i], b[i]) } else { all(a[i].not(), b[i].not()).not() }));
                }
                Op::Not => {
                    let Some(a) = tr.pop() else { break };
                    tr.push(a.map(Tri::not));
                }
                Op::If(k, rest) => {
                    let k = usize::from(*k);
                    let (Some(s0), Some(t0)) = (st.len().checked_sub(k + usize::from(*rest)), tr.len().checked_sub(k)) else { break };
                    let v = std::array::from_fn(|i| choose(&st[s0..], &tr[t0..], i, k));
                    st.truncate(s0);
                    tr.truncate(t0);
                    st.push(v);
                }
                Op::Call(t, 0) => {
                    let Some(a) = st.pop() else { break };
                    st.push(if a[0].is_none() { a } else { t.run(a) });
                }
                Op::Call(t, d) => {
                    let Some(a) = st.pop() else { break };
                    let d = usize::from(*d);
                    let g = t.jets(a.map(|a| a.c[0]), (n + d).min(MAX));
                    st.push(std::array::from_fn(|i| {
                        let g = Jet { n, ..g[i].shifted(d) };
                        if a[i].is_none() || g.is_none() { a[i].none() } else { let r = a[i].then(&g.c); let f = r.with(&g, r.c); Jet { con: r.con, ..f } }
                    }));
                }
                _ => {
                    let Some(a) = st.last_mut() else { break };
                    a.iter_mut().for_each(|a| *a = unary(op, a));
                }
            }
        }
        st.pop().unwrap_or([Jet::num(NONE, n); M])
    }

    /// The value at a fraction, if that is a fraction too, and whether something happens there
    /// that can tear the graph: a division by 0, a condition that changes, the end of a domain.
    pub fn exact(&self, x: Q) -> (Q, bool) {
        worked(self.ops.len() * 60);
        let (mut st, mut tr, mut torn): (Vec<Q>, Vec<Option<bool>>, bool) = (vec![], vec![], false);
        // Of numbers that are no fractions like √3: does it surely exist (1), and is it not 0 (2)?
        let mut is: Vec<u8> = vec![];
        // And between which numbers are they? That is enough to compare them with others.
        let mut js: Vec<Jet<2>> = vec![];
        let order = |a: Q, b: Q, i: &Jet<2>, j: &Jet<2>| match a.cmp(b) {
            None if i.def && j.def && i.c[0].hi < j.c[0].lo => Some(Ordering::Less),
            None if i.def && j.def && i.c[0].lo > j.c[0].hi => Some(Ordering::Greater),
            c => c,
        };
        for op in &self.ops {
            let mut some = 0;
            let mut j = Jet::num(NONE, 1);
            let v = match op {
                Op::X => x,
                Op::Con(v, q) => {
                    some = if v.is_empty() { 0 } else if v.has(0.0) { 1 } else { 2 };
                    j = Jet::num(*v, 1);
                    *q
                }
                Op::Less | Op::LessEq | Op::Equal => {
                    let (Some(b), Some(a)) = (st.pop(), st.pop()) else { break };
                    is.truncate(st.len());
                    let (Some(l), Some(k)) = (js.pop(), js.pop()) else { break };
                    let c = order(a, b, &k, &l);
                    torn |= c == Some(Ordering::Equal);
                    tr.push(c.map(|c| match op { Op::Less => c.is_lt(), Op::LessEq => c.is_le(), _ => c.is_eq() }));
                    continue;
                }
                Op::And | Op::Or => {
                    let (Some(b), Some(a)) = (tr.pop(), tr.pop()) else { break };
                    let strong = *op == Op::Or;
                    tr.push(if a == Some(strong) || b == Some(strong) { Some(strong) } else { a.and(b).map(|_| !strong) });
                    continue;
                }
                Op::Not => {
                    let Some(a) = tr.pop() else { break };
                    tr.push(a.map(|a| !a));
                    continue;
                }
                Op::If(k, rest) => {
                    let k = usize::from(*k);
                    let (Some(s0), Some(t0)) = (st.len().checked_sub(k + usize::from(*rest)), tr.len().checked_sub(k)) else { break };
                    let v = match tr[t0..].iter().position(|t| *t != Some(false)) {
                        Some(i) if tr[t0 + i].is_some() => Some(s0 + i),
                        None if *rest => Some(s0 + k),
                        _ => None,
                    };
                    some = v.map_or(0, |i| is[i]);
                    if let Some(i) = v {
                        j = js[i];
                    }
                    js.truncate(s0);
                    let v = v.map_or(Q::NONE, |i| st[i]);
                    st.truncate(s0);
                    is.truncate(s0);
                    tr.truncate(t0);
                    v
                }
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Power | Op::Min | Op::Max => {
                    let (Some(b), Some(a)) = (st.pop(), st.pop()) else { break };
                    let (Some(n), Some(m)) = (is.pop(), is.pop()) else { break };
                    let (Some(l), Some(k)) = (js.pop(), js.pop()) else { break };
                    j = two(op, &k, &l);
                    match op {
                        Op::Mul | Op::Div => some = if *op == Op::Mul || n == 2 { m.min(n) } else { 0 },
                        Op::Power => {}
                        _ => some = m.min(n).min(1),
                    }
                    match op {
                        Op::Add => a.add(b),
                        Op::Sub => a.sub(b),
                        // 0 times √3
                        Op::Mul if some > 0 && (a.is_zero() || b.is_zero()) => Q::ZERO,
                        Op::Mul => a.mul(b),
                        Op::Div if some > 0 && a.is_zero() => a,
                        Op::Div => {
                            torn |= b.is_zero();
                            a.div(b)
                        }
                        Op::Power => {
                            torn |= a.is_zero();
                            let k = u32::try_from(b.n.unsigned_abs()).unwrap_or(u32::MAX);
                            if a.is_zero() && b.sign() > 0 { a } else if b.is_whole() && a.sign() > 0 { if b.n < 0 { Q::ONE.div(a.pow(k)) } else { a.pow(k) } } else { Q::NONE }
                        }
                        _ => match order(a, b, &k, &l) {
                            None => Q::NONE,
                            Some(c) => {
                                torn |= c.is_eq();
                                if c.is_lt() == (*op == Op::Min) { a } else { b }
                            }
                        },
                    }
                }
                _ => {
                    let (Some(a), Some(m), Some(k)) = (st.pop(), is.pop(), js.pop()) else { break };
                    j = match op {
                        Op::Call(t, d) => if k.is_none() { k } else { Tape::jet(t, k.c[0], usize::from(*d) + 1).shifted(usize::from(*d)).cut(1).sized() },
                        _ => unary(op, &k),
                    };
                    some = match op {
                        Op::Exp | Op::Cosh => 2 * m.min(1),
                        Op::Neg | Op::Pow(_) | Op::Abs | Op::Sinh | Op::Tanh | Op::Atan => m,
                        Op::Sin | Op::Cos | Op::Floor | Op::Ceil | Op::Round | Op::Sign => m.min(1),
                        _ => 0,
                    };
                    let (zero, one) = (a.is_zero(), a == Q::ONE);
                    // Only at 0 and 1 do these have values that are fractions.
                    let only = |at: bool, v: Q| if at { v } else { Q::NONE };
                    match op {
                        Op::Neg => a.neg(),
                        Op::Pow(n) => a.pow(*n),
                        Op::Root(n) => {
                            torn |= zero;
                            a.root(*n)
                        }
                        // 8^(2/3) = 4
                        Op::Real(_, e) => {
                            torn |= zero;
                            let v = if a.sign() > 0 && e.known() && e.d < 100 { a.root(e.d as u32).pow(u32::try_from(e.n.abs()).unwrap_or(u32::MAX)) } else { Q::NONE };
                            if one { Q::ONE } else if e.n < 0 && v.known() { Q::ONE.div(v) } else { v }
                        }
                        Op::Ln => {
                            torn |= zero;
                            only(one, Q::ZERO)
                        }
                        // Only 10, 100, 0.1 ... have whole logarithms.
                        Op::Log10 => {
                            torn |= zero;
                            if one || a.n == 1 && a.d % 10 == 0 || a.d == 1 && a.n % 10 == 0 { a.log(Q::int(10)) } else { Q::NONE }
                        }
                        Op::Exp | Op::Cos | Op::Cosh => only(zero, Q::ONE),
                        Op::Sin | Op::Tan | Op::Sinh | Op::Tanh | Op::Atan => only(zero, Q::ZERO),
                        Op::Asin | Op::Acos => {
                            torn |= one || a == Q::int(-1);
                            only(if *op == Op::Asin { zero } else { one }, Q::ZERO)
                        }
                        Op::Abs => {
                            torn |= zero;
                            if a.sign() < 0 { a.neg() } else { a }
                        }
                        Op::Sign => {
                            torn |= zero;
                            if a.known() { Q::int(i128::from(a.sign())) } else { a }
                        }
                        Op::Floor | Op::Ceil => {
                            torn |= a.is_whole();
                            if *op == Op::Floor { a.floor() } else { a.neg().floor().neg() }
                        }
                        Op::Round => {
                            torn |= a.d == 2;
                            // Halves are rounded away from 0.
                            let r = |a: Q| a.add(Q::frac(1, 2)).floor();
                            if a.sign() < 0 { r(a.neg()).neg() } else { r(a) }
                        }
                        Op::Call(t, d) => {
                            let (v, w) = t.exact(a);
                            torn |= w;
                            if *d == 0 { v } else { Q::NONE }
                        }
                        _ => Q::NONE,
                    }
                }
            };
            // A step of a number like √3
            let step = matches!(op, Op::Floor | Op::Ceil | Op::Round | Op::Sign) && !v.known() && j.def && j.c[0].lo == j.c[0].hi;
            let v = if step { Q::exact(j.c[0].lo) } else { v };
            st.push(v);
            js.push(if v.known() { Jet::num(v.interval(), 1) } else { j });
            is.push(match v.known() {
                true => if v.is_zero() { 1 } else { 2 },
                // Limits can tell it as well: arccos 0 is π/2.
                false if j.def && !j.c[0].has(0.0) => 2,
                false => some.max(u8::from(j.def)),
            });
        }
        (st.pop().unwrap_or(Q::NONE), torn)
    }

    /// Can a condition change its answer at `p`? Then an end of the graph there was asked for.
    pub fn ends_at(&self, p: I) -> bool {
        // Where the formula of each value on the stack starts
        let (mut st, mut tr): (Vec<usize>, Vec<usize>) = (vec![], vec![]);
        for (i, op) in self.ops.iter().enumerate() {
            match op {
                Op::X | Op::Con(..) => st.push(i),
                Op::Less | Op::LessEq | Op::Equal => {
                    let (Some(_), Some(s)) = (st.pop(), st.pop()) else { break };
                    let d = Tape::new([&self.ops[s..i], &[Op::Sub]].concat()).range(p);
                    if d.has(0.0) && d.width() < 1e-6 {
                        return true;
                    }
                    tr.push(s);
                }
                Op::And | Op::Or => drop(tr.pop()),
                Op::Not => {}
                Op::If(k, rest) => {
                    let k = usize::from(*k);
                    let (Some(s0), Some(t0)) = (st.len().checked_sub(k + usize::from(*rest)), tr.len().checked_sub(k)) else { break };
                    st.truncate(s0);
                    st.push(tr[t0]);
                    tr.truncate(t0);
                }
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Power | Op::Min | Op::Max => drop(st.pop()),
                Op::Call(t, _) => {
                    let Some(&s) = st.last() else { break };
                    let u = Tape::new(self.ops[s..i].to_vec()).range(p);
                    if u.width() < 1e-6 && t.ends_at(u) {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// Where the last value starts that the last step works on: `b` in `a b ÷`
    pub fn operand(&self) -> Option<usize> {
        self.start(self.ops.len().checked_sub(1)?)
    }
    /// The same for the step `end`
    pub fn start(&self, end: usize) -> Option<usize> {
        self.starts(end)?.0.last().copied()
    }
    /// If the last step chooses between pieces: where the conditions and values start, in turns
    pub fn pieces(&self) -> Option<Vec<usize>> {
        let Some(Op::If(k, more)) = self.ops.last() else { return None };
        let k = usize::from(*k);
        let (st, tr) = self.starts(self.ops.len() - 1)?;
        let mut all = [&st[st.len().checked_sub(k + usize::from(*more))?..], &tr[tr.len().checked_sub(k)?..]].concat();
        all.sort_unstable();
        Some(all)
    }
    /// Where the values and the conditions start that are left after so many steps
    fn starts(&self, end: usize) -> Option<(Vec<usize>, Vec<usize>)> {
        let (mut st, mut tr): (Vec<usize>, Vec<usize>) = (vec![], vec![]);
        for (i, op) in self.ops[..end].iter().enumerate() {
            match op {
                Op::X | Op::Con(..) => st.push(i),
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Power | Op::Min | Op::Max => drop(st.pop()),
                Op::Less | Op::LessEq | Op::Equal => {
                    st.pop();
                    tr.push(st.pop()?);
                }
                Op::And | Op::Or => drop(tr.pop()),
                Op::If(k, more) => {
                    let k = usize::from(*k);
                    st.truncate(st.len().checked_sub(k + usize::from(*more))?);
                    let t = tr.len().checked_sub(k)?;
                    st.push(tr[t]);
                    tr.truncate(t);
                }
                _ => {}
            }
        }
        Some((st, tr))
    }

    /// The derivative as a formula. It can have values where the function has none: 1/x for ln x.
    pub fn derived(&self) -> Option<Tape> {
        // Each value with its derivative. None is 0.
        type Ops = Vec<Op>;
        let (mut st, mut tr): (Vec<(Ops, Option<Ops>)>, Vec<Ops>) = (vec![], vec![]);
        let con = |v: i32| Op::frac(Q::int(v.into()));
        let join = |list: &[&[Op]]| list.concat();
        let or0 = |d: Option<Ops>| d.unwrap_or(vec![con(0)]);
        for op in &self.ops {
            let one = std::slice::from_ref(op);
            let v = match op {
                Op::X => (vec![Op::X], Some(vec![con(1)])),
                Op::Con(..) => (vec![op.clone()], None),
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Power | Op::Min | Op::Max => {
                    let ((b, db), (a, da)) = (st.pop()?, st.pop()?);
                    let v = join(&[&a, &b, one]);
                    let d = match op {
                        Op::Add | Op::Sub => match (da, db) {
                            (Some(x), Some(y)) => Some(join(&[&x, &y, one])),
                            (None, Some(y)) if *op == Op::Sub => Some(join(&[&y, &[Op::Neg]])),
                            (x, y) => x.or(y),
                        },
                        Op::Mul => {
                            let (x, y) = (da.map(|d| join(&[&d, &b, &[Op::Mul]])), db.map(|d| join(&[&a, &d, &[Op::Mul]])));
                            match (x, y) {
                                (Some(x), Some(y)) => Some(join(&[&x, &y, &[Op::Add]])),
                                (x, y) => x.or(y),
                            }
                        }
                        // a'/b − a b'/b²
                        Op::Div => {
                            let x = da.map(|d| join(&[&d, &b, &[Op::Div]]));
                            let y = db.map(|d| join(&[&a, &d, &[Op::Mul], &b, &[Op::Pow(2), Op::Div]]));
                            match (x, y) {
                                (Some(x), Some(y)) => Some(join(&[&x, &y, &[Op::Sub]])),
                                (x, None) => x,
                                (_, Some(y)) => Some(join(&[&y, &[Op::Neg]])),
                            }
                        }
                        // aᵇ (b' ln a + b a'/a)
                        Op::Power => {
                            let x = db.map(|d| join(&[&d, &a, &[Op::Ln, Op::Mul]]));
                            let y = da.map(|d| join(&[&b, &d, &[Op::Mul], &a, &[Op::Div]]));
                            let s = match (x, y) {
                                (Some(x), Some(y)) => Some(join(&[&x, &y, &[Op::Add]])),
                                (x, y) => x.or(y),
                            };
                            s.map(|s| join(&[&v, &s, &[Op::Mul]]))
                        }
                        _ => {
                            let (x, y) = if *op == Op::Min { (&a, &b) } else { (&b, &a) };
                            if da.is_none() && db.is_none() {
                                None
                            } else {
                                Some(join(&[x, y, &[Op::Less], &or0(da), &or0(db), &[Op::If(1, true)]]))
                            }
                        }
                    };
                    (v, d)
                }
                Op::Less | Op::LessEq | Op::Equal => {
                    let ((b, _), (a, _)) = (st.pop()?, st.pop()?);
                    tr.push(join(&[&a, &b, one]));
                    continue;
                }
                Op::And | Op::Or => {
                    let (b, a) = (tr.pop()?, tr.pop()?);
                    tr.push(join(&[&a, &b, one]));
                    continue;
                }
                Op::Not => {
                    let a = tr.pop()?;
                    tr.push(join(&[&a, one]));
                    continue;
                }
                Op::If(k, rest) => {
                    let k = usize::from(*k);
                    let values = st.split_off(st.len().checked_sub(k + usize::from(*rest))?);
                    let tests = tr.split_off(tr.len().checked_sub(k)?);
                    let (mut v, mut d) = (vec![], vec![]);
                    for (i, (x, dx)) in values.into_iter().enumerate() {
                        if let Some(t) = tests.get(i) {
                            v.extend_from_slice(t);
                            d.extend_from_slice(t);
                        }
                        v.extend(x);
                        d.extend(or0(dx));
                    }
                    v.push(op.clone());
                    d.push(op.clone());
                    (v, Some(d))
                }
                _ => {
                    let (u, du) = st.pop()?;
                    let v = join(&[&u, one]);
                    // d/du, written after u'
                    let by = |list: &[&[Op]]| du.as_ref().map(|d| join(&[&[&d[..]], list].concat()));
                    let d = match op {
                        Op::Neg => by(&[&[Op::Neg]]),
                        Op::Pow(0) | Op::Floor | Op::Ceil | Op::Round | Op::Sign => None,
                        Op::Pow(n) => by(&[&[Op::frac(Q::int(i128::from(*n))), Op::Mul], &u, &[Op::Pow(n - 1), Op::Mul]]),
                        Op::Root(n) => by(&[&[Op::frac(Q::int(i128::from(*n)))], &v, &[Op::Pow(n - 1), Op::Mul, Op::Div]]),
                        Op::Real(e, q) => by(&[&[Op::Con(*e, *q), Op::Mul], &u, &[Op::Real(e.sub(ONE), q.sub(Q::ONE)), Op::Mul]]),
                        Op::Exp => by(&[&v, &[Op::Mul]]),
                        Op::Ln => by(&[&u, &[Op::Div]]),
                        Op::Log10 => by(&[&u, &[Op::Con(I::at(10.0).ln(), Q::NONE), Op::Mul, Op::Div]]),
                        Op::Sin => by(&[&u, &[Op::Cos, Op::Mul]]),
                        Op::Cos => by(&[&u, &[Op::Sin, Op::Mul, Op::Neg]]),
                        Op::Tan => by(&[&u, &[Op::Cos, Op::Pow(2), Op::Div]]),
                        Op::Asin => by(&[&[con(1)], &u, &[Op::Pow(2), Op::Sub, Op::Root(2), Op::Div]]),
                        Op::Acos => by(&[&[con(1)], &u, &[Op::Pow(2), Op::Sub, Op::Root(2), Op::Div, Op::Neg]]),
                        Op::Atan => by(&[&[con(1)], &u, &[Op::Pow(2), Op::Add, Op::Div]]),
                        Op::Sinh => by(&[&u, &[Op::Cosh, Op::Mul]]),
                        Op::Cosh => by(&[&u, &[Op::Sinh, Op::Mul]]),
                        Op::Tanh => by(&[&u, &[Op::Cosh, Op::Pow(2), Op::Div]]),
                        Op::Abs => by(&[&u, &[Op::Sign, Op::Mul]]),
                        Op::Call(t, k) if usize::from(*k) < MAX - 2 => by(&[&u, &[Op::Call(t.clone(), k + 1), Op::Mul]]),
                        _ => return None,
                    };
                    (v, d)
                }
            };
            if v.0.len() + v.1.as_ref().map_or(0, Vec::len) > 4000 {
                return None;
            }
            st.push(v);
        }
        let d = st.pop()?.1;
        Some(Tape::new(or0(d)))
    }

    /// The plain value, as every other program calculates it. Not a number where it has none.
    pub fn val(&self, x: f64) -> f64 {
        worked(self.ops.len() * 5);
        let mut st: Vec<f64> = Vec::with_capacity(8);
        let mut tr: Vec<Option<bool>> = vec![];
        for op in &self.ops {
            let v = match op {
                Op::X => x,
                Op::Con(v, _) => if v.is_empty() { f64::NAN } else { v.mid() },
                Op::Less | Op::LessEq | Op::Equal => {
                    let (Some(b), Some(a)) = (st.pop(), st.pop()) else { break };
                    let ok = match op { Op::Less => a < b, Op::LessEq => a <= b, _ => a == b };
                    tr.push((!a.is_nan() && !b.is_nan()).then_some(ok));
                    continue;
                }
                Op::And | Op::Or => {
                    let (Some(b), Some(a)) = (tr.pop(), tr.pop()) else { break };
                    let strong = *op == Op::Or;
                    tr.push(if a == Some(strong) || b == Some(strong) { Some(strong) } else { a.and(b).map(|_| !strong) });
                    continue;
                }
                Op::Not => {
                    let Some(a) = tr.pop() else { break };
                    tr.push(a.map(|a| !a));
                    continue;
                }
                Op::If(k, rest) => {
                    let k = usize::from(*k);
                    let (Some(s0), Some(t0)) = (st.len().checked_sub(k + usize::from(*rest)), tr.len().checked_sub(k)) else { break };
                    let v = match tr[t0..].iter().position(|t| *t != Some(false)) {
                        Some(i) if tr[t0 + i].is_some() => st[s0 + i],
                        None if *rest => st[s0 + k],
                        _ => f64::NAN,
                    };
                    st.truncate(s0);
                    tr.truncate(t0);
                    v
                }
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Power | Op::Min | Op::Max => {
                    let (Some(b), Some(a)) = (st.pop(), st.pop()) else { break };
                    match op {
                        Op::Add => a + b,
                        Op::Sub => a - b,
                        Op::Mul => a * b,
                        Op::Div => if b == 0.0 { f64::NAN } else { a / b },
                        // `min` would ignore what is not a number.
                        Op::Min | Op::Max if a.is_nan() || b.is_nan() => f64::NAN,
                        Op::Min => a.min(b),
                        Op::Max => a.max(b),
                        _ => if a > 0.0 || a == 0.0 && b > 0.0 { a.powf(b) } else { f64::NAN },
                    }
                }
                _ => {
                    let Some(a) = st.pop() else { break };
                    match op {
                        Op::Neg => -a,
                        Op::Pow(n) => a.powi(*n as i32),
                        Op::Root(2) => a.sqrt(),
                        Op::Root(3) => a.cbrt(),
                        Op::Root(n) => if a < 0.0 && n % 2 == 1 { -(-a).powf(1.0 / f64::from(*n)) } else { a.powf(1.0 / f64::from(*n)) },
                        Op::Real(e, _) => if a < 0.0 || a == 0.0 && e.lo <= 0.0 { f64::NAN } else { a.powf(e.mid()) },
                        Op::Exp => a.exp(),
                        Op::Ln => if a > 0.0 { a.ln() } else { f64::NAN },
                        Op::Log10 => if a > 0.0 { a.log10() } else { f64::NAN },
                        Op::Sin => a.sin(),
                        Op::Cos => a.cos(),
                        Op::Tan => a.tan(),
                        Op::Asin => a.asin(),
                        Op::Acos => a.acos(),
                        Op::Atan => a.atan(),
                        Op::Sinh => a.sinh(),
                        Op::Cosh => a.cosh(),
                        Op::Tanh => a.tanh(),
                        Op::Abs => a.abs(),
                        Op::Floor => a.floor(),
                        Op::Ceil => a.ceil(),
                        Op::Round => a.round(),
                        Op::Sign => sign(a),
                        Op::Call(t, 0) => t.val(a),
                        Op::Call(t, d) => {
                            let j = t.jet(I::at(a), (usize::from(*d) + 1).min(MAX));
                            if usize::from(*d) < MAX && j.def && usize::from(j.smooth) >= usize::from(*d) { j.der(usize::from(*d)).mid() } else { f64::NAN }
                        }
                        _ => f64::NAN,
                    }
                }
            };
            st.push(v);
        }
        st.pop().unwrap_or(f64::NAN)
    }
}

fn sign(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v.signum() }
}

impl Tri {
    fn not(self) -> Tri {
        Tri { t: self.f, f: self.t, ..self }
    }
}

fn compare<const C: usize>(op: &Op, a: &Jet<C>, b: &Jet<C>) -> Tri {
    let (x, y) = (a.c[0], b.c[0]);
    if a.is_none() || b.is_none() {
        return Tri { t: false, f: false, def: false, edge: true };
    }
    let edge = x.hi >= y.lo && x.lo <= y.hi;
    let (t, f) = match op {
        Op::Less => (x.lo < y.hi, x.hi >= y.lo),
        Op::LessEq => (x.lo <= y.hi, x.hi > y.lo),
        _ => (edge, !(x.lo == x.hi && x == y)),
    };
    // Where a side jumps, the condition can change without a common value, also right beside the interval:
    // `ceil(x) < 1.5` at 1.
    let jumps = |j: &Jet<C>| !j.cont || j.smooth == 0;
    Tri { t, f, def: a.def && b.def, edge: edge || jumps(a) || jumps(b) }
}

/// The value of the first pair whose condition is true
fn choose<const C: usize, const M: usize>(st: &[[Jet<C>; M]], tr: &[[Tri; M]], i: usize, k: usize) -> Jet<C> {
    let mut out: Option<Jet<C>> = None;
    let (mut def, mut edge, mut open) = (true, false, true);
    let take = |v: &Jet<C>, out: &mut Option<Jet<C>>| *out = Some(out.map_or(*v, |o| o.or(v)));
    for (t, v) in tr.iter().zip(st).map(|(t, v)| (t[i], &v[i])) {
        edge |= t.edge;
        def &= t.def;
        if t.t {
            take(v, &mut out);
        }
        // Without a value of the condition there is none at all.
        open = t.f;
        if !open {
            break;
        }
    }
    if open {
        match st.get(k) {
            Some(v) => take(&v[i], &mut out),
            None => def = false,
        }
    }
    let Some(mut r) = out else { return st[0][i].none() };
    if r.is_none() {
        return r.none();
    }
    r.def &= def;
    if edge {
        r.smooth = 0;
    }
    r
}

fn two<const C: usize>(op: &Op, a: &Jet<C>, b: &Jet<C>) -> Jet<C> {
    match op {
        Op::Add => a.add(b),
        Op::Sub => a.add(&b.neg()),
        Op::Mul => a.mul(b),
        Op::Div => a.div(b),
        Op::Max => a.max(b),
        Op::Min => a.neg().max(&b.neg()).neg(),
        _ => power(a, b),
    }
}
fn power<const C: usize>(a: &Jet<C>, b: &Jet<C>) -> Jet<C> {
    let x = a.c[0].and(I::new(0.0, f64::INFINITY));
    let e = b.c[0];
    if a.is_none() || b.is_none() || x.is_empty() || x.hi <= 0.0 && e.hi <= 0.0 {
        return a.none();
    }
    // 0 to the power of a positive number is 0. Like √x at 0, the power can have an end or a tip there.
    let at_0 = |r: Jet<C>| Jet { def: a.def && b.def && a.c[0].lo >= 0.0 && e.lo > 0.0, cont: a.cont && b.cont, smooth: 0, nz: false, con: false, ..r };
    if x.hi <= 0.0 {
        return at_0(Jet::num(ZERO, a.n).unknown(1));
    }
    let r = b.mul(&a.ln(false)).exp();
    // Whole powers are exact.
    let whole = e.lo == e.hi && e.lo.fract() == 0.0 && e.lo.abs() < 1024.0;
    let v = if whole { x.powi(e.lo.abs() as u32) } else { x.powf(e) };
    let r = r.first(if whole && e.lo < 0.0 { ONE.div(v) } else { v });
    if a.c[0].lo <= 0.0 { at_0(r) } else { r }
}

pub fn unary<const C: usize>(op: &Op, a: &Jet<C>) -> Jet<C> {
    let r = step(op, a);
    // A number stays a number, also where the function itself has a corner, an end or a jump.
    if a.con && a.def && a.cont && a.smooth == FREE && r.def { Jet { nz: r.nz, ..Jet::num(r.c[0], a.n) } } else { r }
}
fn step<const C: usize>(op: &Op, a: &Jet<C>) -> Jet<C> {
    let whole = |v: f64| v.fract() == 0.0;
    match op {
        Op::Neg => a.neg(),
        Op::Pow(n) => a.pow(*n),
        Op::Root(n) => a.root(*n),
        Op::Real(e, _) => a.real(*e),
        Op::Exp => a.exp(),
        Op::Ln => a.ln(false),
        Op::Log10 => a.ln(true),
        Op::Sin => a.waves(false).0,
        Op::Cos => a.waves(false).1,
        Op::Tan => a.tan(),
        Op::Asin => a.asin(),
        Op::Acos => a.acos(),
        Op::Atan => a.atan(),
        Op::Sinh => a.waves(true).0,
        Op::Cosh => a.waves(true).1,
        Op::Tanh => a.tanh(),
        Op::Abs => a.abs(),
        Op::Floor => a.step(f64::floor, whole),
        Op::Ceil => a.step(f64::ceil, whole),
        Op::Round => a.step(f64::round, |v| v.fract().abs() == 0.5),
        Op::Sign => a.step(sign, |v| v == 0.0),
        _ => a.none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: usize = 7;

    fn at(ops: &[Op], x: f64) -> Jet {
        Tape::new(ops.to_vec()).jet(I::at(x), N)
    }
    fn con(v: f64) -> Op {
        Op::num(v)
    }
    /// Functions of one step, with an interval in which they are smooth
    fn all() -> Vec<(Op, f64, f64)> {
        vec![
            (Op::Neg, -3.0, 3.0), (Op::Pow(2), -2.0, 3.0), (Op::Pow(3), -2.0, 3.0), (Op::Pow(9), -1.0, 1.2), (Op::Root(2), 0.1, 9.0),
            (Op::Root(3), 0.1, 9.0), (Op::Root(3), -9.0, -0.1), (Op::Root(4), 0.1, 3.0), (Op::Real(I::decimal(2.3), Q::decimal(2.3)), 0.1, 4.0),
            (Op::Real(I::decimal(-0.7), Q::decimal(-0.7)), 0.2, 4.0), (Op::Exp, -4.0, 4.0), (Op::Ln, 0.1, 9.0), (Op::Log10, 0.1, 200.0), (Op::Sin, -9.0, 9.0),
            (Op::Cos, -9.0, 9.0), (Op::Tan, -1.4, 1.4), (Op::Tan, 1.7, 4.6), (Op::Asin, -0.95, 0.95), (Op::Acos, -0.95, 0.95), (Op::Atan, -9.0, 9.0),
            (Op::Sinh, -4.0, 4.0), (Op::Cosh, -4.0, 4.0), (Op::Tanh, -4.0, 4.0), (Op::Abs, 0.1, 5.0), (Op::Abs, -5.0, -0.1),
        ]
    }

    /// For points `p` and `q` of an interval the Taylor polynomial at `p` with the rest from the
    /// whole interval has to contain the value at `q`. That checks every coefficient of every
    /// function, also when it follows another one.
    #[test]
    fn coefficients_fit_together() {
        type Inner<'a> = (&'a [Op], fn(f64) -> f64);
        let inner: [Inner; 3] = [
            (&[Op::X], |u| u),
            // 0.7 x + 0.1, x² + x − 1 for x > 0
            (&[Op::X, con(0.7), Op::Mul, con(0.1), Op::Add], |u| (u - 0.1) / 0.7),
            (&[Op::X, Op::Pow(2), Op::X, Op::Add, con(1.0), Op::Sub], |u| (-1.0 + (1.0 + 4.0 * (u + 1.0)).sqrt()) / 2.0),
        ];
        let mut tested = 0;
        for (op, lo, hi) in all() {
            for (ops, back) in &inner {
                let t = Tape::new([*ops, std::slice::from_ref(&op)].concat());
                for i in 0..24 {
                    let (a, b) = (lo + (hi - lo) * i as f64 / 24.0, lo + (hi - lo) * (i + 1) as f64 / 24.0);
                    let (a, b) = (back(a), back(b));
                    if a.is_nan() || b.is_nan() {
                        continue;
                    }
                    let whole = t.jet(I::new(a, b), N);
                    assert!(whole.def && whole.cont && whole.smooth as usize >= N, "{op:?} {a} {b}");
                    for (p, q) in [(a, b), (b, a), (a + (b - a) * 0.3, a + (b - a) * 0.8)] {
                        let (j, h) = (t.jet(I::at(p), N), I::at(q).sub(I::at(p)));
                        let s = (0..N).rev().fold(ZERO, |s, k| s.mul(h).add(if k == N - 1 { whole.c[k] } else { j.c[k] }));
                        let v = t.range(I::at(q));
                        assert!(s.lo <= v.hi && s.hi >= v.lo, "{op:?} on [{a}, {b}] from {p} to {q}: {s:?} {v:?}");
                        assert!(v.has(t.val(q)) || (t.val(q) - v.mid()).abs() < 1e-14 * v.mag(), "{op:?} {q}: {v:?} {}", t.val(q));
                        assert!(whole.c[0].lo <= v.lo && whole.c[0].hi >= v.hi);
                        // Narrow enough to be useful
                        assert!(j.c[..N].iter().all(|c| c.width() <= 1e-11 * (1.0 + c.mag())), "{op:?} {p} {:?}", j.c);
                        tested += 1;
                    }
                }
            }
        }
        assert!(tested > 4000);
    }

    /// Known coefficients
    #[test]
    fn coefficients_have_the_right_size() {
        let near = |ops: &[Op], x: f64, want: &[f64]| {
            let j = at(ops, x);
            for (k, w) in want.iter().enumerate() {
                assert!(j.c[k].widened(1e-12 * (1.0 + w.abs())).has(*w), "{ops:?} at {x}, {k}: {:?}, not {w}", j.c[k]);
            }
        };
        near(&[Op::X, Op::Exp], 0.0, &[1.0, 1.0, 0.5, 1.0 / 6.0, 1.0 / 24.0]);
        near(&[Op::X, Op::Ln], 1.0, &[0.0, 1.0, -0.5, 1.0 / 3.0, -0.25]);
        near(&[Op::X, Op::Log10], 100.0, &[2.0, 1.0 / 230.25850929940458]);
        near(&[Op::X, Op::Sin], 0.0, &[0.0, 1.0, 0.0, -1.0 / 6.0, 0.0, 1.0 / 120.0]);
        near(&[Op::X, Op::Tan], 0.0, &[0.0, 1.0, 0.0, 1.0 / 3.0, 0.0, 2.0 / 15.0]);
        near(&[Op::X, Op::Atan], 0.0, &[0.0, 1.0, 0.0, -1.0 / 3.0, 0.0, 0.2]);
        near(&[Op::X, Op::Asin], 0.0, &[0.0, 1.0, 0.0, 1.0 / 6.0, 0.0, 3.0 / 40.0]);
        near(&[Op::X, Op::Tanh], 0.0, &[0.0, 1.0, 0.0, -1.0 / 3.0, 0.0, 2.0 / 15.0]);
        near(&[Op::X, Op::Cosh], 0.0, &[1.0, 0.0, 0.5, 0.0, 1.0 / 24.0]);
        near(&[Op::X, Op::Root(2)], 4.0, &[2.0, 0.25, -1.0 / 64.0]);
        near(&[Op::X, Op::Root(3)], -8.0, &[-2.0, 1.0 / 12.0, 1.0 / 288.0]);
        near(&[Op::X, Op::Pow(5)], 2.0, &[32.0, 80.0, 80.0, 40.0, 10.0, 1.0, 0.0]);
        // xˣ, x / (1 + x)
        near(&[Op::X, Op::X, Op::Power], 1.0, &[1.0, 1.0, 1.0, 0.5]);
        near(&[Op::X, con(1.0), Op::X, Op::Add, Op::Div], 0.0, &[0.0, 1.0, -1.0, 1.0]);
        // 2ˣ at 10 is exact.
        assert_eq!(at(&[con(2.0), Op::X, Op::Power], 10.0).c[0], I::at(1024.0));
        assert_eq!(at(&[Op::X, Op::Root(3)], -27.0).c[0], I::at(-3.0));
        assert_eq!(at(&[Op::X, Op::Root(3)], 0.125).c[0], I::at(0.5));
    }

    #[test]
    fn gaps_and_jumps_are_noticed() {
        let on = |ops: &[Op], a: f64, b: f64| Tape::new(ops.to_vec()).jet(I::new(a, b), 3);
        let inv = [con(1.0), Op::X, Op::Div];
        assert!(!on(&inv, -1.0, 1.0).def && on(&inv, -1.0, 1.0).nonzero() && on(&inv, 0.5, 1.0).def);
        assert!(on(&inv, 0.0, 0.0).is_none());
        let j = on(&[Op::X, Op::Floor], 0.5, 1.0);
        assert!(!j.cont && j.def && j.c[0] == I::new(0.0, 1.0));
        assert!(on(&[Op::X, Op::Floor], 1.0, 1.9).cont && on(&[Op::X, Op::Floor], 1.0, 1.9).smooth == 0 && on(&[Op::X, Op::Floor], 1.1, 1.9).smooth == FREE);
        assert!(on(&[Op::X, Op::Root(2)], -2.0, -1.0).is_none());
        let j = on(&[Op::X, Op::Root(2)], -1.0, 4.0);
        assert!(!j.def && !j.is_none() && j.c[0] == I::new(0.0, 2.0) && j.c[1].lo > 0.0);
        let j = on(&[Op::X, Op::Abs], -1.0, 2.0);
        assert!(j.def && j.cont && j.smooth == 0 && j.c[0] == I::new(0.0, 2.0) && j.c[1] == I::new(-1.0, 1.0));
        assert_eq!(on(&[Op::X, Op::Abs], 0.0, 2.0).smooth, 0);
        let j = on(&[Op::X, Op::Root(3)], -1.0, 1.0);
        assert!(j.def && j.cont && j.c[1].lo > 0.0);
        assert!(!on(&[Op::X, Op::Tan], 1.0, 2.0).def && on(&[Op::X, Op::Tan], 1.6, 4.7).def);
        // asin at its end
        let j = on(&[Op::X, Op::Asin], 1.0, 1.0);
        assert!(j.def && j.c[1] == ALL);
    }

    /// `If(x < 1, x², x < 2, 5)`
    #[test]
    fn pieces() {
        let t = Tape::new(vec![
            Op::X, con(1.0), Op::Less, Op::X, Op::Pow(2), Op::X, con(2.0), Op::Less, con(5.0), Op::If(2, false),
        ]);
        let on = |a: f64, b: f64| t.jet(I::new(a, b), 3);
        assert_eq!((on(0.0, 0.5).c[0], on(0.0, 0.5).c[1], on(0.0, 0.5).def), (I::new(0.0, 0.25), I::new(0.0, 1.0), true));
        assert!(on(0.0, 1.0).def && !on(0.0, 1.0).cont && on(0.0, 1.0).c[0] == I::new(0.0, 5.0));
        assert!(on(0.0, 1f64.next_down()).cont && on(0.0, 1f64.next_down()).smooth == FREE);
        // The number 1 itself belongs to the second piece, but there is no derivative.
        assert!(on(1.0, 1.0).c[0] == I::at(5.0) && on(1.0, 1.0).smooth == 0 && on(1.0, 1.5).cont);
        assert!(!on(1.5, 2.0).def && on(1.5, 2.0).cont && on(2.0, 3.0).is_none());
        assert_eq!([0.5, 1.0, 1.9].map(|x| t.val(x)), [0.25, 5.0, 5.0]);
        assert!(t.val(2.0).is_nan());
        // x ≠ 1 && √x < 3: undefined left of 0
        let t = Tape::new(vec![
            Op::X, con(1.0), Op::Equal, Op::Not, Op::X, Op::Root(2), con(3.0), Op::Less, Op::And, Op::X, Op::If(1, false),
        ]);
        let on = |a: f64, b: f64| t.jet(I::new(a, b), 2);
        assert!(on(-2.0, -1.0).is_none() && on(1.0, 1.0).is_none() && on(9.0, 10.0).is_none());
        assert!(on(2.0, 3.0).def && !on(0.5, 1.5).def && on(0.5, 1.5).cont && !on(-1.0, 0.5).def);
        assert!(t.val(1.0).is_nan() && t.val(-1.0).is_nan() && t.val(4.0) == 4.0);
    }

    #[test]
    fn functions_that_use_functions() {
        // f = x³, g = f'(2x) + f(x) = 12x² + x³
        let f = Arc::new(Tape::new(vec![Op::X, Op::Pow(3)]));
        let g = Tape::new(vec![Op::X, con(2.0), Op::Mul, Op::Call(f.clone(), 1), Op::X, Op::Call(f.clone(), 0), Op::Add]);
        let j = g.jet(I::at(1.0), 5);
        assert_eq!(j.c[..5], [13.0, 27.0, 15.0, 1.0, 0.0].map(I::at));
        assert_eq!(g.val(1.0), 13.0);
        assert_eq!(g.jet(I::new(1.0, 2.0), 1).c[0], I::new(13.0, 56.0));
        // The derivative of |x| has a jump.
        let d = Tape::new(vec![Op::X, Op::Call(Arc::new(Tape::new(vec![Op::X, Op::Abs])), 1)]);
        assert!(d.torn && !d.jet(I::new(-1.0, 1.0), 2).cont && d.jet(I::new(0.1, 1.0), 2).c[0] == ONE && d.val(0.0).is_nan() && d.val(-3.0) == -1.0);
        // A chain of functions in which each one calls the last twice stops somewhere.
        let mut t = f;
        for _ in 0..60 {
            t = Arc::new(Tape::new(vec![Op::X, Op::Call(t.clone(), 0), Op::X, Op::Call(t, 0), Op::Add]));
        }
        assert!(t.jet(ONE, 1).is_none() && t.cost < COSTLY);
    }

    /// 0/0 near a point: `(x² − 4) / (x − 2)`, `sin x / x`, `(1 − cos x) / x²`
    #[test]
    fn quotients_of_zeros() {
        let x = |r: f64, p: f64| (I::new(p - r, p + r), I::at(p));
        let t = Tape::new(vec![Op::X, Op::Pow(2), con(4.0), Op::Sub, Op::X, con(2.0), Op::Sub, Op::Div]);
        assert!(!t.jet(x(0.1, 2.0).0, 4).def);
        let j = t.near(x(0.1, 2.0).0, x(0.1, 2.0).1, 6);
        assert!(j.def && j.cont && j.c[0].has(4.0) && j.c[0].width() < 0.5 && j.c[1] == ONE);
        let s = Tape::new(vec![Op::X, Op::Sin, Op::X, Op::Div]);
        let j = s.near(x(0.01, 0.0).0, x(0.01, 0.0).1, 6);
        assert!(j.def && j.c[0].has(1.0) && j.c[0].width() < 0.02);
        let c = Tape::new(vec![con(1.0), Op::X, Op::Cos, Op::Sub, Op::X, Op::Pow(2), Op::Div]);
        assert!(c.near(ZERO, ZERO, 6).c[0].has(0.5) && c.near(ZERO, ZERO, 6).c[0].width() < 1e-15);
        // 1/3 is not a number of the machine: (9x² − 1) / (3x − 1)
        let t = Tape::new(vec![con(9.0), Op::X, Op::Pow(2), Op::Mul, con(1.0), Op::Sub, con(3.0), Op::X, Op::Mul, con(1.0), Op::Sub, Op::Div]);
        let p = ONE.div(I::at(3.0));
        assert!(t.near(p.widened(0.001), p, 6).c[0].has(2.0) && t.near(p.widened(0.001), p, 6).def);
        // Poles stay poles, and |x| / x keeps its jump.
        let t = Tape::new(vec![Op::X, Op::Abs, Op::X, Op::Div]);
        assert!(!t.near(x(0.01, 0.0).0, ZERO, 6).def);
    }

    /// The derivative as a formula agrees with the coefficients.
    #[test]
    fn derivatives_as_formulas() {
        let inner = [Op::X, con(0.7), Op::Mul, con(0.1), Op::Add];
        for (op, lo, hi) in all() {
            let mut list = vec![[&inner[..], std::slice::from_ref(&op)].concat()];
            for two in [Op::Add, Op::Sub, Op::Mul, Op::Div, Op::Min, Op::Max] {
                list.push([&inner[..], std::slice::from_ref(&op), &[Op::X, con(0.3), Op::Mul, con(1.0), Op::Sub, two.clone()]].concat());
                list.push([&[Op::X, con(0.3), Op::Mul][..], &inner[..], std::slice::from_ref(&op), &[two]].concat());
            }
            list.push([&inner[..], std::slice::from_ref(&op), &[Op::Exp, Op::X, Op::Power]].concat());
            for ops in list {
                let t = Tape::new(ops);
                let d = t.derived().unwrap();
                let dd = d.derived().unwrap();
                let mut n = 0;
                for i in 0..12 {
                    let x = I::at(((lo + (hi - lo) * (i as f64 + 0.37) / 12.0) - 0.1) / 0.7);
                    let (j, d, dd) = (t.jet(x, 4), d.range(x), dd.range(x));
                    if j.def && j.smooth == FREE {
                        for (a, b) in [(j.der(1), d), (j.der(2), dd)] {
                            assert!(a.lo <= b.hi && a.hi >= b.lo && b.width() < 1e-9 * (1.0 + b.mag()), "{:?} at {x:?}: {a:?} {b:?}", t.ops);
                        }
                        n += 1;
                    }
                }
                assert!(n > 5, "{:?}", t.ops);
            }
        }
        // If(x < 1, x², 5 − |x|)
        let t = Tape::new(vec![Op::X, con(1.0), Op::Less, Op::X, Op::Pow(2), con(5.0), Op::X, Op::Abs, Op::Sub, Op::If(1, true)]);
        let d = t.derived().unwrap();
        assert_eq!([-1.0, 0.5, 3.0].map(|x| d.val(x)), [-2.0, 1.0, -1.0]);
        let f = Arc::new(t);
        let g = Tape::new(vec![Op::X, con(2.0), Op::Mul, Op::Call(f, 0)]).derived().unwrap();
        assert_eq!([0.25, 3.0].map(|x| g.val(x)), [2.0, -2.0]);
    }

    #[test]
    fn exact_values() {
        let q = Q::frac;
        // (9x² − 1) / (3x + 1) at 1/3 and −1/3
        let t = Tape::new(vec![con(9.0), Op::X, Op::Pow(2), Op::Mul, con(1.0), Op::Sub, con(3.0), Op::X, Op::Mul, con(1.0), Op::Add, Op::Div]);
        assert_eq!(t.exact(q(1, 3)), (Q::ZERO, false));
        assert_eq!(t.exact(q(-1, 3)), (Q::NONE, true));
        let one = |op: Op, x: Q| Tape::new(vec![Op::X, op]).exact(x);
        assert_eq!(one(Op::Root(2), q(4, 9)), (q(2, 3), false));
        assert_eq!(one(Op::Round, q(-5, 2)), (Q::int(-3), true));
        assert_eq!((one(Op::Floor, q(-5, 2)), one(Op::Ceil, q(-5, 2)), one(Op::Floor, q(3, 1))), ((q(-3, 1), false), (q(-2, 1), false), (q(3, 1), true)));
        assert_eq!([1, 1000, 20, 0].map(|v| one(Op::Log10, Q::int(v)).0), [Q::ZERO, Q::int(3), Q::NONE, Q::NONE]);
        assert_eq!(one(Op::Log10, q(1, 100)).0, Q::int(-2));
        let real = |e: Q, x: Q| one(Op::Real(e.interval(), e), x).0;
        assert_eq!([real(q(2, 3), q(8, 27)), real(q(-3, 2), q(4, 1)), real(q(1, 3), q(9, 1)), real(q(1, 3), q(-8, 1))], [q(4, 9), q(1, 8), Q::NONE, Q::NONE]);
        assert_eq!([Q::int(8).log(Q::int(2)), Q::int(8).log(Q::int(4)), q(1, 9).log(Q::int(3)), Q::int(5).log(Q::int(2)), Q::ONE.log(Q::int(2)), Q::ZERO.log(Q::int(2))], [Q::int(3), q(3, 2), Q::int(-2), Q::NONE, Q::ZERO, Q::NONE]);
        assert_eq!((one(Op::Exp, Q::ZERO).0, one(Op::Exp, Q::ONE).0, one(Op::Ln, Q::ONE).0, one(Op::Ln, Q::ZERO)), (Q::ONE, Q::NONE, Q::ZERO, (Q::NONE, true)));
        // x < 0.3 ? 1 : x
        let t = Tape::new(vec![Op::X, con(0.3), Op::Less, con(1.0), Op::X, Op::If(1, true)]);
        assert_eq!((t.exact(q(3, 10)), t.exact(q(1, 10))), ((q(3, 10), true), (Q::ONE, false)));
        // Everything agrees with the ordinary value.
        for (op, lo, hi) in all().into_iter().chain([(Op::Floor, -3.0, 3.0), (Op::Ceil, -3.0, 3.0), (Op::Round, -3.0, 3.0), (Op::Sign, -3.0, 3.0)]) {
            for i in 0..=12 {
                let x = Q::decimal(((lo + (hi - lo) * i as f64 / 12.0) * 4.0).round() / 4.0);
                let v = one(op.clone(), x).0;
                let w = Tape::new(vec![Op::X, op.clone()]).val(x.interval().mid());
                assert!(!v.known() || (v.interval().mid() - w).abs() < 1e-14 * (1.0 + w.abs()), "{op:?} {x:?} {v:?} {w}");
            }
        }
    }

    #[test]
    fn nothing_is_not_a_number() {
        let xs = [ALL, I::new(0.0, f64::INFINITY), I::new(-1.0, 1.0), ZERO, I::at(1e300), I::at(-1e300), I::new(f64::NEG_INFINITY, -1.0), I::new(-1e-300, 1e-300)];
        let two = [Op::Add, Op::Sub, Op::Mul, Op::Div, Op::Power, Op::Min, Op::Max];
        for x in xs {
            let mut list: Vec<Vec<Op>> = all().into_iter().map(|a| vec![Op::X, a.0]).collect();
            list.extend([Op::Floor, Op::Ceil, Op::Round, Op::Sign].map(|o| vec![Op::X, o]));
            list.extend(two.iter().flat_map(|o| [vec![Op::X, Op::X, Op::Exp, o.clone()], vec![Op::X, con(0.5), o.clone()], vec![con(-2.0), Op::X, o.clone()]]));
            for ops in list {
                let j = Tape::new(ops.clone()).jet(x, 5);
                assert!(j.c[..5].iter().all(|c| !c.lo.is_nan() && !c.hi.is_nan()), "{ops:?} {x:?} {:?}", &j.c[..5]);
                assert!(j.is_none() || j.c[..5].iter().all(|c| !c.is_empty()), "{ops:?} {x:?} {:?}", &j.c[..5]);
            }
        }
    }
}
