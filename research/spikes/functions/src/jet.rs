//! Values with derivatives: Taylor coefficients `f, f', f''/2, …` as intervals, by the rules of
//! differentiation and without rounding surprises. `N` is how many coefficients are wanted.

use crate::interval::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    X,
    Num(f64),
    /// A decimal like 0.1, which the machine cannot hold: the numbers on both sides of it
    Dec(f64),
    /// A slider of the figure
    Par(usize),
    Add, Sub, Mul, Div, Neg, Pow(u32), Root(u32), Sqrt, Exp, Ln, Sin, Cos, Abs, Floor,
}

#[derive(Clone, Copy, Debug)]
pub struct Jet<const N: usize> {
    pub c: [I; N],
    /// Defined everywhere in the interval
    pub def: bool,
    /// Continuous wherever it is defined
    pub cont: bool,
    /// How many derivatives are continuous
    pub smooth: u8,
    /// Surely not 0, also where the enclosure is everything: 1/x
    pub nz: bool,
}

impl<const N: usize> Jet<N> {
    pub fn num(v: f64) -> Self {
        let mut c = [ZERO; N];
        c[0] = I::at(v);
        Jet { c, def: true, cont: true, smooth: 255, nz: false }
    }
    pub fn x(v: I) -> Self {
        let mut j = Self::num(0.0);
        j.c[0] = v;
        if N > 1 { j.c[1] = I::at(1.0) }
        j
    }
    fn with(&self, o: &Self, c: [I; N]) -> Self {
        Jet { c, def: self.def && o.def, cont: self.cont && o.cont, smooth: self.smooth.min(o.smooth), nz: false }
    }
    fn unknown(mut self, from: usize) -> Self {
        self.c[from..].iter_mut().for_each(|c| *c = ALL);
        self
    }
    fn add(&self, o: &Self, minus: bool) -> Self {
        let mut c = self.c;
        for k in 0..N { c[k] = if minus { c[k].sub(o.c[k]) } else { c[k].add(o.c[k]) } }
        self.with(o, c)
    }
    fn mul(&self, o: &Self) -> Self {
        let mut c = [ZERO; N];
        for k in 0..N {
            for j in 0..=k { c[k] = c[k].add(self.c[j].mul(o.c[k - j])) }
        }
        Jet { nz: self.nonzero() && o.nonzero(), ..self.with(o, c) }
    }
    pub fn nonzero(&self) -> bool { self.nz || !self.c[0].has(0.0) }
    fn div(&self, o: &Self) -> Self {
        let mut c = [ZERO; N];
        for k in 0..N {
            let mut s = self.c[k];
            for j in 1..=k { s = s.sub(o.c[j].mul(c[k - j])) }
            c[k] = s.div(o.c[0]);
        }
        let mut r = self.with(o, c);
        r.nz = self.nonzero();
        if o.c[0].has(0.0) {
            r.def = false;
            r.cont = false;
            r = r.unknown(1);
        }
        r
    }
    fn pow(&self, n: u32) -> Self {
        let mut c = [ZERO; N];
        c[0] = self.c[0].powi(n);
        if N > 1 && n > 0 { c[1] = self.c[0].powi(n - 1).scale(n as f64).mul(self.c[1]) }
        if N > 2 {
            let p = (1..n).fold(*self, |p, _| p.mul(self));
            c[2..].copy_from_slice(&p.c[2..]);
        }
        self.with(self, c)
    }
    /// `x^(1/n)`; for odd `n` also of negative numbers
    fn root(&self, n: u32) -> Self {
        let x = self.c[0];
        let r = |v: f64| if v < 0.0 { -(-v).powf(1.0 / n as f64) } else { v.powf(1.0 / n as f64) };
        let odd = n % 2 == 1;
        if odd && x.hi < 0.0 {
            let mut m = *self;
            m.c.iter_mut().for_each(|c| *c = c.neg());
            m = m.root(n);
            m.c.iter_mut().for_each(|c| *c = c.neg());
            return m;
        }
        let d = if odd { x } else { x.and(I::new(0.0, f64::INFINITY)) };
        let mut o = Jet { c: [ALL; N], def: self.def && (odd || x.lo >= 0.0), cont: self.cont, smooth: if x.lo > 0.0 { self.smooth } else { 0 }, nz: false };
        if d.is_empty() { o.c = [NONE; N]; return o }
        let far = |v: f64, up: bool| if v == 0.0 { 0.0 } else { let w = r(v); let e = w.abs() * 1e-15; if up { w + e } else { w - e } };
        o.c[0] = I::new(far(d.lo, false), far(d.hi, true));
        if n == 2 { o.c[0] = d.sqrt() }
        if N > 1 {
            // r^n = x, so r' = x' / (n r^(n-1))
            let low = o.c[0].powi(n - 1).scale(n as f64);
            o.c[1] = if low == ZERO { ALL } else { self.c[1].div(low) };
        }
        if N > 2 && d.lo > 0.0 { return self.ln().mul(&Self::num(0.0).with0(I::at(1.0).div(I::at(n as f64)))).exp().first(o.c[0]) }
        o
    }
    fn with0(mut self, v: I) -> Self { self.c[0] = v; self }
    fn first(mut self, v: I) -> Self { self.c[0] = self.c[0].and(v); self }
    fn exp(&self) -> Self {
        let mut c = [ZERO; N];
        c[0] = self.c[0].exp();
        for k in 1..N {
            for j in 1..=k { c[k] = c[k].add(self.c[j].mul(c[k - j]).scale(j as f64)) }
            c[k] = c[k].div(I::at(k as f64));
        }
        self.with(self, c)
    }
    fn ln(&self) -> Self {
        let x = self.c[0].and(I::new(0.0, f64::INFINITY));
        let mut c = [ZERO; N];
        c[0] = self.c[0].ln();
        for k in 1..N {
            let mut s = ZERO;
            for j in 1..k { s = s.add(c[j].mul(self.c[k - j]).scale(j as f64)) }
            c[k] = self.c[k].sub(s.div(I::at(k as f64))).div(x);
        }
        let mut r = self.with(self, c);
        if self.c[0].lo <= 0.0 { r.def = false }
        if c[0].is_empty() { r.c = [NONE; N] }
        r
    }
    fn waves(&self) -> (Self, Self) {
        let (mut s, mut c) = ([ZERO; N], [ZERO; N]);
        (s[0], c[0]) = (self.c[0].sin(), self.c[0].cos());
        for k in 1..N {
            for j in 1..=k {
                let w = self.c[j].scale(j as f64);
                s[k] = s[k].add(w.mul(c[k - j]));
                c[k] = c[k].sub(w.mul(s[k - j]));
            }
            (s[k], c[k]) = (s[k].div(I::at(k as f64)), c[k].div(I::at(k as f64)));
        }
        (self.with(self, s), self.with(self, c))
    }
    fn abs(&self) -> Self {
        let x = self.c[0];
        if x.lo > 0.0 { return *self }
        // At 0 itself it has a corner, also when only one side is asked for.
        if x.lo == 0.0 { return Jet { smooth: 0, ..*self } }
        let mut r = *self;
        r.c.iter_mut().for_each(|c| *c = c.neg());
        if x.hi < 0.0 { return r }
        r.smooth = 0;
        if x.hi == 0.0 { return r }
        r.c[0] = I::new(0.0, x.mag());
        r.smooth = 0;
        if N > 1 { r.c[1] = self.c[1].or(self.c[1].neg()) }
        r.unknown(2.min(N))
    }
    fn floor(&self) -> Self {
        let mut r = Self::num(0.0).with0(I::new(self.c[0].lo.floor(), self.c[0].hi.floor()));
        (r.def, r.cont) = (self.def, self.cont);
        if r.c[0].lo != r.c[0].hi { r.smooth = 0 }
        if r.c[0].lo != r.c[0].hi { r.cont = false; r = r.unknown(1) }
        r
    }
}

impl<const N: usize> Jet<N> {
    /// Quotient of functions that are both 0 at `p`, where `n` and `d` are their values there and
    /// `x` contains `p`: `N(x) = (x-p)^m n(x)`, and the coefficients of `n` are those of `N`,
    /// moved by `m` places.
    fn div_at(&self, o: &Self, n: &Self, d: &Self) -> Self {
        let zeros = |j: &Self| j.c.iter().take_while(|c| **c == ZERO).count();
        let m = zeros(d);
        if m == 0 || m == N || (self.smooth.min(o.smooth) as usize) < m || zeros(n) < m || !self.def || !self.cont || !o.def || !o.cont { return self.div(o) }
        let mv = |j: &Self| {
            let mut r = *j;
            for k in 0..N { r.c[k] = if k + m < N { j.c[k + m] } else { ALL } }
            r
        };
        // Not defined at `p` itself: one missing point, which no picture can show.
        mv(self).div(&mv(o))
    }
}

/// A formula as a list of steps for a stack.
#[derive(Clone, Debug)]
pub struct F(pub Vec<Op>);

impl F {
    pub fn jet<const N: usize>(&self, x: I, par: &[f64]) -> Jet<N> {
        self.run::<N, 1>([x], par)
    }
    /// The same near a point `p` where the formula can be 0/0
    pub fn jet_at<const N: usize>(&self, x: I, p: f64, par: &[f64]) -> Jet<N> {
        self.run::<N, 2>([x.or(I::at(p)), I::at(p)], par)
    }
    /// Is `p` a point where the formula is 0/0 but has a limit?
    pub fn is_hole(&self, p: f64, par: &[f64]) -> bool {
        self.jet::<1>(I::at(p), par).c[0].is_empty() && !self.jet_at::<6>(I::at(p), p, par).c[0].is_empty()
    }
    fn run<const N: usize, const M: usize>(&self, x: [I; M], par: &[f64]) -> Jet<N> {
        let mut st = [[Jet::<N>::num(0.0); M]; 16];
        let mut n = 0;
        for op in &self.0 {
            match *op {
                Op::X => { st[n] = x.map(Jet::x); n += 1 }
                Op::Num(v) => { st[n] = [Jet::num(v); M]; n += 1 }
                Op::Dec(v) => { st[n] = [Jet::num(0.0).with0(I::new(v.next_down(), v.next_up())); M]; n += 1 }
                Op::Par(i) => { st[n] = [Jet::num(par[i]); M]; n += 1 }
                Op::Add | Op::Sub | Op::Mul | Op::Div => {
                    n -= 1;
                    let (a, b) = (st[n - 1], st[n]);
                    for i in 0..M {
                        let (a, b, p, q) = (&a[i], &b[i], &a[M - 1], &b[M - 1]);
                        st[n - 1][i] = match op {
                            Op::Add => a.add(b, false),
                            Op::Sub => a.add(b, true),
                            Op::Mul => a.mul(b),
                            _ if M == 2 && b.c[0].has(0.0) => a.div_at(b, p, q),
                            _ => a.div(b),
                        };
                    }
                }
                _ => {
                    for a in &mut st[n - 1] {
                        *a = match *op {
                            Op::Neg => Jet::num(0.0).add(a, true),
                            Op::Pow(k) => a.pow(k),
                            Op::Root(k) => a.root(k),
                            Op::Sqrt => a.root(2),
                            Op::Exp => a.exp(),
                            Op::Ln => a.ln(),
                            Op::Sin => a.waves().0,
                            Op::Cos => a.waves().1,
                            Op::Abs => a.abs(),
                            _ => a.floor(),
                        };
                    }
                }
            }
            if st[n - 1][0].c[0].is_empty() {
                return Jet { c: [NONE; N], def: false, cont: false, smooth: 0, nz: true };
            }
        }
        st[0][0]
    }
    /// The plain value, as every sampling program calculates it
    pub fn val(&self, x: f64, par: &[f64]) -> f64 {
        let mut st = [0.0f64; 16];
        let mut n = 0;
        for op in &self.0 {
            match *op {
                Op::X => { st[n] = x; n += 1 }
                Op::Num(v) | Op::Dec(v) => { st[n] = v; n += 1 }
                Op::Par(i) => { st[n] = par[i]; n += 1 }
                Op::Add | Op::Sub | Op::Mul | Op::Div => {
                    n -= 1;
                    let (a, b) = (st[n - 1], st[n]);
                    st[n - 1] = match op { Op::Add => a + b, Op::Sub => a - b, Op::Mul => a * b, _ => a / b };
                }
                _ => {
                    let a = st[n - 1];
                    st[n - 1] = match *op {
                        Op::Neg => -a,
                        Op::Pow(k) => a.powi(k as i32),
                        Op::Root(k) if a < 0.0 && k % 2 == 1 => -(-a).powf(1.0 / k as f64),
                        Op::Root(k) => a.powf(1.0 / k as f64),
                        Op::Sqrt => a.sqrt(),
                        Op::Exp => a.exp(),
                        Op::Ln => a.ln(),
                        Op::Sin => a.sin(),
                        Op::Cos => a.cos(),
                        Op::Abs => a.abs(),
                        _ => a.floor(),
                    };
                }
            }
        }
        st[0]
    }
}

/// A formula in the usual spelling. Only what the tests need.
pub fn parse(s: &str) -> F {
    struct P<'a>(&'a [u8], usize, Vec<Op>);
    impl P<'_> {
        fn peek(&self) -> u8 { self.0.get(self.1).copied().unwrap_or(0) }
        fn sum(&mut self) {
            self.prod();
            while let c @ (b'+' | b'-') = self.peek() { self.1 += 1; self.prod(); self.2.push(if c == b'+' { Op::Add } else { Op::Sub }) }
        }
        fn prod(&mut self) {
            self.sign();
            while let c @ (b'*' | b'/') = self.peek() { self.1 += 1; self.sign(); self.2.push(if c == b'*' { Op::Mul } else { Op::Div }) }
        }
        fn sign(&mut self) {
            if self.peek() == b'-' { self.1 += 1; self.sign(); self.2.push(Op::Neg) } else { self.power() }
        }
        fn power(&mut self) {
            self.atom();
            if self.peek() == b'^' {
                self.1 += 1;
                let from = self.1;
                while self.peek().is_ascii_digit() { self.1 += 1 }
                self.2.push(Op::Pow(std::str::from_utf8(&self.0[from..self.1]).unwrap().parse().unwrap()));
            }
        }
        fn atom(&mut self) {
            let from = self.1;
            if self.peek() == b'(' { self.1 += 1; self.sum(); self.1 += 1; return }
            if self.peek().is_ascii_digit() {
                while self.peek().is_ascii_digit() || self.peek() == b'.' { self.1 += 1 }
                let t = std::str::from_utf8(&self.0[from..self.1]).unwrap();
                let v: f64 = t.parse().unwrap();
                // Whole numbers, halves, quarters … are exact.
                let exact = v < 1e15 && (v * 1024.0).fract() == 0.0 && t.len() < 16;
                return self.2.push(if exact { Op::Num(v) } else { Op::Dec(v) });
            }
            while self.peek().is_ascii_alphanumeric() { self.1 += 1 }
            let name = std::str::from_utf8(&self.0[from..self.1]).unwrap().to_string();
            if self.peek() == b'(' { self.1 += 1; self.sum(); self.1 += 1 }
            self.2.push(match name.as_str() {
                "x" => Op::X, "a" => Op::Par(0), "sqrt" => Op::Sqrt, "cbrt" => Op::Root(3), "exp" => Op::Exp, "ln" => Op::Ln, "sin" => Op::Sin, "cos" => Op::Cos, "abs" => Op::Abs, "floor" => Op::Floor,
                n => panic!("{n}"),
            });
        }
    }
    let t: Vec<u8> = s.bytes().filter(|b| *b != b' ').collect();
    let mut p = P(&t, 0, vec![]);
    p.sum();
    assert_eq!(p.1, t.len(), "{s}");
    F(p.2)
}
