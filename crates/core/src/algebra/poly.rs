//! Polynomials in one letter with whole coefficients: greatest common divisors, complete
//! factoring and exact limits for every real zero.

use super::int::{Int, Rat};
use super::{measured, spend};
use std::cell::RefCell;
use std::collections::HashMap;

/// Coefficients, the one of the lowest power first. The last one is not 0.
pub type Poly = Vec<Int>;

pub fn poly(c: &[i64]) -> Poly {
    trim(c.iter().map(|&v| Int::of(v)).collect())
}
fn trim(mut p: Poly) -> Poly {
    while p.last().is_some_and(Int::is_zero) {
        p.pop();
    }
    p
}
pub fn degree(p: &Poly) -> usize {
    p.len().saturating_sub(1)
}
pub fn add(a: &Poly, b: &Poly) -> Poly {
    let at = |p: &Poly, i: usize| p.get(i).cloned().unwrap_or(Int::ZERO);
    trim((0..a.len().max(b.len())).map(|i| at(a, i).add(&at(b, i))).collect())
}
pub fn scale(a: &Poly, k: &Int) -> Poly {
    trim(a.iter().map(|v| v.mul(k)).collect())
}
pub fn sub(a: &Poly, b: &Poly) -> Poly {
    add(a, &scale(b, &Int::of(-1)))
}
pub fn mul(a: &Poly, b: &Poly) -> Option<Poly> {
    if a.is_empty() || b.is_empty() {
        return Some(vec![]);
    }
    spend(a.len() * b.len())?;
    let mut out = vec![Int::ZERO; a.len() + b.len() - 1];
    for (i, x) in a.iter().enumerate().filter(|(_, x)| !x.is_zero()) {
        for (j, y) in b.iter().enumerate() {
            out[i + j] = out[i + j].add(&x.mul(y));
        }
    }
    Some(trim(out))
}
pub fn pow(a: &Poly, n: u32) -> Option<Poly> {
    (0..n).try_fold(vec![Int::ONE], |p, _| mul(&p, a))
}
pub fn derivative(p: &Poly) -> Poly {
    p.iter().enumerate().skip(1).map(|(i, v)| v.mul(&Int::of(i as i64))).collect()
}
/// The greatest number that divides all coefficients, with the sign of the last one
pub fn content(p: &Poly) -> Int {
    let g = p.iter().fold(Int::ZERO, |g, v| if g.is_one() { g } else { g.gcd(v) });
    if p.last().is_some_and(|v| v.sign() < 0) { g.neg() } else { g }
}
pub fn primitive(p: &Poly) -> Poly {
    let c = content(p);
    if c.is_zero() || c.is_one() { p.clone() } else { p.iter().map(|v| v.div_rem(&c).0).collect() }
}
/// The quotient if there is no remainder and all of its coefficients are whole
pub fn div_exact(a: &Poly, b: &Poly) -> Option<Poly> {
    let last = b.last()?;
    let mut r = a.clone();
    let mut q = vec![Int::ZERO; (a.len() + 1).saturating_sub(b.len())];
    spend(q.len() * b.len())?;
    for i in (0..q.len()).rev() {
        let k = r[i + b.len() - 1].div_exact(last)?;
        if !k.is_zero() {
            for (j, v) in b.iter().enumerate() {
                r[i + j] = r[i + j].sub(&k.mul(v));
            }
        }
        q[i] = k;
    }
    r.iter().all(Int::is_zero).then(|| trim(q))
}
/// A multiple of the remainder of `a : b`, without a common factor
fn remainder(a: &Poly, b: &Poly) -> Option<Poly> {
    let mut r = a.clone();
    let last = b.last()?;
    while r.len() >= b.len() {
        spend(b.len())?;
        let Some(top) = r.last().cloned() else { break };
        let g = top.gcd(last);
        let (k, m) = (top.div_rem(&g).0, last.div_rem(&g).0);
        let from = r.len() - b.len();
        r.iter_mut().for_each(|v| *v = v.mul(&m));
        for (j, v) in b.iter().enumerate() {
            r[from + j] = r[from + j].sub(&k.mul(v));
        }
        r = trim(r);
    }
    Some(primitive(&r))
}
pub fn gcd(a: &Poly, b: &Poly) -> Option<Poly> {
    if a.is_empty() || b.is_empty() {
        return Some(if a.is_empty() { b.clone() } else { a.clone() });
    }
    let c = content(a).gcd(&content(b));
    let (mut a, mut b) = (primitive(a), primitive(b));
    while !b.is_empty() {
        if b.len() == 1 {
            return Some(vec![c]);
        }
        let r = remainder(&a, &b)?;
        (a, b) = (b, r);
    }
    Some(scale(&primitive(&a), &c))
}

/// Value at a fraction, times a positive number
fn at(p: &Poly, x: &Rat) -> Int {
    let (mut s, mut d) = (Int::ZERO, Int::ONE);
    for c in p.iter().rev() {
        s = s.mul(&x.n).add(&c.mul(&d));
        d = d.mul(&x.d);
    }
    s
}
pub fn sign_at(p: &Poly, x: &Rat) -> i32 {
    at(p, x).sign()
}

/// The parts of a polynomial without a common factor, each with the number of times it is contained (Yun)
fn squarefree(p: &Poly) -> Option<Vec<(Poly, u32)>> {
    let mut out = vec![];
    let d = derivative(p);
    let g = gcd(p, &d)?;
    let (mut b, mut c) = (div_exact(p, &g)?, div_exact(&d, &g)?);
    let mut k = 1;
    while degree(&b) > 0 {
        let e = sub(&c, &derivative(&b));
        let a = gcd(&b, &e)?;
        b = div_exact(&b, &a)?;
        c = div_exact(&e, &a)?;
        if degree(&a) > 0 {
            out.push((a, k));
        }
        k += 1;
    }
    Some(out)
}

// ---- Polynomials with coefficients modulo a prime number ----

type Mod = Vec<u64>;

fn cut(mut a: Mod) -> Mod {
    while a.last() == Some(&0) {
        a.pop();
    }
    a
}
fn power(mut b: u64, mut n: u64, p: u64) -> u64 {
    let mut r = 1;
    while n > 0 {
        if n & 1 == 1 {
            r = r * b % p;
        }
        b = b * b % p;
        n >>= 1;
    }
    r
}
fn mod_mul(a: &Mod, b: &Mod, p: u64) -> Mod {
    if a.is_empty() || b.is_empty() {
        return vec![];
    }
    let mut out = vec![0; a.len() + b.len() - 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            out[i + j] = (out[i + j] + x * y) % p;
        }
    }
    cut(out)
}
fn mod_sub(a: &Mod, b: &Mod, p: u64) -> Mod {
    let at = |v: &Mod, i: usize| v.get(i).copied().unwrap_or(0);
    cut((0..a.len().max(b.len())).map(|i| (at(a, i) + p - at(b, i)) % p).collect())
}
/// Quotient and remainder; `b` is not 0.
fn mod_div(a: &Mod, b: &Mod, p: u64) -> (Mod, Mod) {
    let mut r = a.clone();
    let mut q = vec![0; (a.len() + 1).saturating_sub(b.len())];
    let inv = power(b[b.len() - 1], p - 2, p);
    for i in (0..q.len()).rev() {
        let k = r[i + b.len() - 1] * inv % p;
        q[i] = k;
        if k > 0 {
            for (j, v) in b.iter().enumerate() {
                r[i + j] = (r[i + j] + (p - k) * v) % p;
            }
        }
    }
    (cut(q), cut(r))
}
fn monic(a: &Mod, p: u64) -> Mod {
    let Some(&l) = a.last() else { return vec![] };
    let k = power(l, p - 2, p);
    a.iter().map(|v| v * k % p).collect()
}
fn mod_gcd(a: &Mod, b: &Mod, p: u64) -> Mod {
    let (mut a, mut b) = (a.clone(), b.clone());
    while !b.is_empty() {
        let r = mod_div(&a, &b, p).1;
        (a, b) = (b, r);
    }
    monic(&a, p)
}
/// `s` and `t` with `s·a + t·b = 1`, for `a` and `b` without a common factor
fn bezout(a: &Mod, b: &Mod, p: u64) -> (Mod, Mod) {
    let (mut r, mut s, mut t) = ((a.clone(), b.clone()), (vec![1], vec![]), (vec![], vec![1]));
    while !r.1.is_empty() {
        let (q, m) = mod_div(&r.0, &r.1, p);
        r = (r.1, m);
        let next = |v: (Mod, Mod)| {
            let w = mod_sub(&v.0, &mod_mul(&q, &v.1, p), p);
            (v.1, w)
        };
        (s, t) = (next(s), next(t));
    }
    let k = power(r.0[0], p - 2, p);
    let fit = |v: Mod| v.iter().map(|x| x * k % p).collect();
    (fit(s.0), fit(t.0))
}
fn power_in(b: &Mod, mut n: u64, f: &Mod, p: u64) -> Option<Mod> {
    let (mut r, mut b) = (vec![1], mod_div(b, f, p).1);
    while n > 0 {
        spend(f.len() * f.len() / 8)?;
        if n & 1 == 1 {
            r = mod_div(&mod_mul(&r, &b, p), f, p).1;
        }
        b = mod_div(&mod_mul(&b, &b, p), f, p).1;
        n >>= 1;
    }
    Some(r)
}
/// The factors modulo `p` of a polynomial that contains none of them twice (Cantor and Zassenhaus)
fn mod_factor(f: &Mod, p: u64) -> Option<Vec<Mod>> {
    let mut out = vec![];
    let mut f = monic(f, p);
    let x = vec![0, 1];
    let mut h = x.clone();
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut d = 1;
    while f.len() > 1 {
        if 2 * d > f.len() - 1 {
            out.push(f);
            break;
        }
        h = power_in(&h, p, &f, p)?;
        // All factors of the degree d
        let g = mod_gcd(&mod_sub(&h, &x, p), &f, p);
        if g.len() > 1 {
            f = mod_div(&f, &g, p).0;
            h = mod_div(&h, &f, p).1;
            let mut todo = vec![g];
            while let Some(g) = todo.pop() {
                if g.len() - 1 == d {
                    out.push(g);
                    continue;
                }
                let a = cut((0..g.len() - 1).map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    (seed >> 8) % p
                }).collect());
                // a to the power of (pᵈ − 1)/2 is 1 for about half of the factors.
                let (mut b, mut n) = (a.clone(), a);
                for _ in 1..d {
                    b = power_in(&b, p, &g, p)?;
                    n = mod_div(&mod_mul(&n, &b, p), &g, p).1;
                }
                let c = mod_gcd(&mod_sub(&power_in(&n, (p - 1) / 2, &g, p)?, &vec![1], p), &g, p);
                if c.len() > 1 && c.len() < g.len() {
                    todo.push(mod_div(&g, &c, p).0);
                    todo.push(c);
                } else {
                    todo.push(g);
                }
            }
        }
        d += 1;
    }
    Some(out)
}

// ---- Factors with whole coefficients ----

/// The remainder modulo `m` that is closest to 0
fn near(v: &Int, m: &Int) -> Int {
    let r = v.modulo(m);
    if r.add(&r) > *m { r.sub(m) } else { r }
}
fn reduce(p: &Poly, m: &Int) -> Poly {
    trim(p.iter().map(|v| v.modulo(m)).collect())
}
fn from_mod(p: &Mod) -> Poly {
    p.iter().map(|&v| Int::of(v as i64)).collect()
}
/// Quotient and remainder modulo `m` for a divisor with the last coefficient 1
fn div_monic(a: &Poly, b: &Poly, m: &Int) -> Option<(Poly, Poly)> {
    let mut r = a.clone();
    let mut q = vec![Int::ZERO; (a.len() + 1).saturating_sub(b.len())];
    spend(q.len() * b.len())?;
    for i in (0..q.len()).rev() {
        let k = r[i + b.len() - 1].modulo(m);
        for (j, v) in b.iter().enumerate() {
            r[i + j] = r[i + j].sub(&k.mul(v));
        }
        q[i] = k;
    }
    Some((trim(q), reduce(&trim(r), m)))
}
/// Lifts `f = g₁ g₂ …` from modulo `p` to modulo `p` to the power of 2ⁿ, where all factors but the first of a
/// pair have the last coefficient 1 (Hensel).
fn lift(f: &Poly, parts: &[Mod], p: u64, n: u32) -> Option<Vec<Poly>> {
    let last = f.last()?;
    let top = Int::of(p as i64).pow(1 << n);
    if parts.len() == 1 {
        // Without the last coefficient
        let k = inverse(last, p, n);
        return Some(vec![reduce(&scale(f, &k), &top)]);
    }
    let half = parts.len() / 2;
    let all = |v: &[Mod]| v.iter().fold(vec![1], |a, b| mod_mul(&a, b, p));
    let l = u64::from(last.mod_small(p as u32));
    let (a, b): (Mod, Mod) = (all(&parts[..half]).iter().map(|v| v * l % p).collect(), all(&parts[half..]));
    let (s, t) = bezout(&a, &b, p);
    let (mut g, mut h, mut s, mut t) = (from_mod(&a), from_mod(&b), from_mod(&s), from_mod(&t));
    let mut m = Int::of(p as i64);
    for _ in 0..n {
        m = m.mul(&m);
        let e = reduce(&sub(f, &mul(&g, &h)?), &m);
        let (q, r) = div_monic(&mul(&s, &e)?, &h, &m)?;
        g = reduce(&add(&g, &add(&mul(&t, &e)?, &mul(&q, &g)?)), &m);
        h = reduce(&add(&h, &r), &m);
        let e = reduce(&sub(&add(&mul(&s, &g)?, &mul(&t, &h)?), &vec![Int::ONE]), &m);
        let (q, r) = div_monic(&mul(&s, &e)?, &h, &m)?;
        s = reduce(&sub(&s, &r), &m);
        t = reduce(&sub(&t, &add(&mul(&t, &e)?, &mul(&q, &g)?)), &m);
    }
    let mut out = lift(&g, &parts[..half], p, n)?;
    out.extend(lift(&h, &parts[half..], p, n)?);
    Some(out)
}
/// `1 / v` modulo `p` to the power of 2ⁿ
fn inverse(v: &Int, p: u64, n: u32) -> Int {
    let mut m = Int::of(p as i64);
    let mut k = Int::of(power(u64::from(v.mod_small(p as u32)), p - 2, p) as i64);
    for _ in 0..n {
        m = m.mul(&m);
        k = k.mul(&Int::of(2).sub(&v.mul(&k))).modulo(&m);
    }
    k
}

/// The factors of a polynomial that has no common factor and none of its factors twice (Zassenhaus)
fn split(f: &Poly) -> Option<Vec<Poly>> {
    let n = degree(f);
    if n <= 1 {
        return Some(vec![f.clone()]);
    }
    if n == 2 {
        let d = f[1].mul(&f[1]).sub(&Int::of(4).mul(&f[0]).mul(&f[2]));
        let Some(r) = d.root(2) else { return Some(vec![f.clone()]) };
        // x = (−b ± r) / 2a
        let two = f[2].add(&f[2]);
        let one = |r: Int| primitive(&vec![f[1].sub(&r), two.clone()]);
        return Some(vec![one(r.clone()), one(r.neg())]);
    }
    let last = f.last()?;
    // The prime number with the fewest factors out of some that keep the degree and the factors apart
    let mut best: Option<(u64, Vec<Mod>)> = None;
    let mut tried = 0;
    for p in (3u64..5000).step_by(2).filter(|p| (3..).step_by(2).take_while(|d| d * d <= *p).all(|d| p % d > 0)) {
        if last.mod_small(p as u32) == 0 {
            continue;
        }
        let g: Mod = f.iter().map(|v| u64::from(v.mod_small(p as u32))).collect();
        let d = cut(g.iter().enumerate().skip(1).map(|(i, v)| v * (i as u64 % p) % p).collect());
        if d.is_empty() || mod_gcd(&g, &d, p).len() > 1 {
            continue;
        }
        let v = mod_factor(&g, p)?;
        if v.len() == 1 {
            return Some(vec![f.clone()]);
        }
        if best.as_ref().is_none_or(|b| v.len() < b.1.len()) {
            best = Some((p, v));
        }
        tried += 1;
        if tried == 6 {
            break;
        }
    }
    let (p, mut parts) = best?;
    parts.sort_by_key(Vec::len);
    // No coefficient of a factor is larger than this (Mignotte).
    let size = f.iter().fold(Int::ZERO, |s, v| s.add(&v.mul(v))).root_floor(2).add(&Int::ONE);
    let bound = size.mul(&last.abs()).shl(n + 2);
    let mut k = 0;
    while Int::of(p as i64).pow(1 << k) <= bound {
        k += 1;
    }
    let m = Int::of(p as i64).pow(1 << k);
    let mut parts = lift(f, &parts, p, k)?;
    let (mut f, mut out) = (f.clone(), vec![]);
    let mut size = 1;
    'next: while 2 * size <= parts.len() {
        // Every choice of so many parts
        let mut pick: Vec<usize> = (0..size).collect();
        loop {
            spend(20)?;
            let last = f.last()?;
            // The first coefficient has to divide the one of f.
            let c = near(&pick.iter().fold(last.clone(), |c, &i| c.mul(parts[i].first().unwrap_or(&Int::ZERO)).modulo(&m)), &m);
            if !c.is_zero() && last.mul(&f[0]).div_exact(&c).is_some() || f[0].is_zero() {
                let g = pick.iter().try_fold(vec![last.clone()], |g, &i| Some(reduce(&mul(&g, &parts[i])?, &m)))?;
                let g = primitive(&trim(g.iter().map(|v| near(v, &m)).collect()));
                if let Some(q) = div_exact(&f, &g) {
                    f = q;
                    out.push(g);
                    for &i in pick.iter().rev() {
                        parts.remove(i);
                    }
                    continue 'next;
                }
            }
            let Some(i) = (0..size).rev().find(|&i| pick[i] < parts.len() - size + i) else { break };
            pick[i] += 1;
            (i + 1..size).for_each(|j| pick[j] = pick[j - 1] + 1);
        }
        size += 1;
    }
    if degree(&f) > 0 {
        out.push(f);
    }
    Some(out)
}

/// All factors that cannot be divided any further, with the number of times they are contained, and the number in
/// front. `p` is not 0.
pub fn factor(p: &Poly) -> Option<(Int, Vec<(Poly, u32)>)> {
    if p.len() < 3 {
        return factor_new(p);
    }
    // The same polynomial comes many times. It costs the same number of steps every time, or an answer could depend on
    // what was asked before.
    if let Some((r, n)) = FACTORS.with_borrow(|m| m.get(p).cloned()) {
        spend(n)?;
        return Some(r);
    }
    let (r, n) = measured(|| factor_new(p));
    let r = r?;
    FACTORS.with_borrow_mut(|m| {
        if m.len() >= 500 {
            m.clear();
        }
        m.insert(p.clone(), (r.clone(), n));
    });
    Some(r)
}
type Factors = (Int, Vec<(Poly, u32)>);
thread_local! {
    static FACTORS: RefCell<HashMap<Poly, (Factors, usize)>> = RefCell::default();
}
/// Is it a xⁿ + b without factors? By a theorem of Capelli, xⁿ − r has none if r is no p-th power for a prime number p that
/// divides n, and not −4s⁴ if 4 divides n.
fn is_single(p: &Poly) -> bool {
    let n = degree(p) as u32;
    if n < 2 || p[1..n as usize].iter().any(|v| !v.is_zero()) {
        return false;
    }
    let r = Rat::new(p[0].neg(), p[n as usize].clone());
    let power = |r: &Rat, k: u32| r.n.root(k).is_some() && r.d.root(k).is_some();
    (2..=n).all(|k| !n.is_multiple_of(k) || (2..k).any(|i| k % i == 0) || !power(&r, k)) && (n % 4 != 0 || !power(&r.div(&Rat::int(-4)), 4))
}
fn factor_new(p: &Poly) -> Option<Factors> {
    let c = content(p);
    let p = primitive(p);
    let x = p.iter().position(|v| !v.is_zero())?;
    let mut out = if x > 0 { vec![(poly(&[0, 1]), x as u32)] } else { vec![] };
    let rest = p[x..].to_vec();
    if is_single(&rest) {
        out.push((rest, 1));
        return Some((c, out));
    }
    for (q, k) in squarefree(&rest)? {
        out.extend(split(&q)?.into_iter().map(|q| (q, k)));
    }
    out.sort_by(|a, b| a.0.len().cmp(&b.0.len()).then_with(|| a.0.cmp(&b.0)));
    Some((c, out))
}

// ---- Real zeros ----

/// Disjoint ranges of fractions with exactly one zero in each, from left to right, for a polynomial that has no factor
/// twice. A range is one number if this is the zero; otherwise the zero is inside.
pub fn zeros(p: &Poly) -> Option<Vec<(Rat, Rat)>> {
    if degree(p) == 0 {
        return Some(vec![]);
    }
    // Sturm's chain: the changes of sign count the zeros.
    let mut chain = vec![primitive(p), primitive(&derivative(p))];
    if p.last()?.sign() < 0 {
        chain[1] = scale(&chain[1], &Int::of(-1));
        chain[0] = scale(&chain[0], &Int::of(-1));
    }
    // primitive() makes the last coefficient positive, but signs matter here.
    chain[1] = {
        let d = derivative(&chain[0]);
        let c = content(&d).abs();
        d.iter().map(|v| v.div_rem(&c).0).collect()
    };
    while degree(&chain[chain.len() - 1]) > 0 {
        let [.., a, b] = &chain[..] else { return None };
        chain.push(minus_remainder(a, b)?);
    }
    let changes = |x: &Rat| -> Option<usize> {
        spend(p.len() * chain.len())?;
        let s: Vec<i32> = chain.iter().map(|q| sign_at(q, x)).filter(|&s| s != 0).collect();
        Some(s.windows(2).filter(|w| w[0] != w[1]).count())
    };
    // All zeros are closer to 0 than this (Cauchy).
    let last = p.last()?.abs();
    let most = p.iter().map(Int::abs).max()?;
    let b = Rat::whole(Int::ONE.shl(most.div_rem(&last).0.add(&Int::of(2)).bits()));
    let mut out = vec![];
    let mut todo = vec![(b.neg(), b.clone(), changes(&b.neg())?, changes(&b)?)];
    let two = Rat::int(2);
    while let Some((a, b, i, j)) = todo.pop() {
        // Zeros with a < x ≤ b
        match i - j {
            0 => {}
            1 => {
                if sign_at(p, &b) == 0 {
                    out.push((b.clone(), b));
                } else {
                    out.push((a, b));
                }
            }
            _ => {
                let m = a.add(&b).div(&two);
                let k = changes(&m)?;
                todo.push((m.clone(), b, k, j));
                todo.push((a, m, i, k));
            }
        }
    }
    // A range must not begin with a zero, because its end is what belongs to it.
    for r in out.iter_mut().filter(|r| r.0 != r.1) {
        while sign_at(p, &r.0) == 0 {
            let m = r.0.add(&r.1).div(&two);
            if sign_at(p, &m) == 0 {
                *r = (m.clone(), m);
                break;
            }
            if changes(&m)? > changes(&r.1)? { r.0 = m } else { r.1 = m }
        }
    }
    Some(out)
}
fn minus_remainder(a: &Poly, b: &Poly) -> Option<Poly> {
    let mut r = a.clone();
    let last = b.last()?;
    while r.len() >= b.len() && !r.is_empty() {
        spend(b.len())?;
        let top = r.last()?.clone();
        let g = top.gcd(last);
        let g = if last.sign() < 0 { g.neg() } else { g };
        // Only multiplied by a positive number
        let (k, m) = (top.div_rem(&g).0, last.div_rem(&g).0);
        let from = r.len() - b.len();
        r.iter_mut().for_each(|v| *v = v.mul(&m));
        for (j, v) in b.iter().enumerate() {
            r[from + j] = r[from + j].sub(&k.mul(v));
        }
        r = trim(r);
    }
    let c = content(&r).abs().neg();
    Some(if c.is_zero() { r } else { r.iter().map(|v| v.div_rem(&c).0).collect() })
}
/// Halves the range of a zero until it is at most `w` wide.
pub fn closer(p: &Poly, r: &(Rat, Rat), w: &Rat) -> Option<(Rat, Rat)> {
    let (mut a, mut b) = r.clone();
    if a == b {
        return Some((a, b));
    }
    let s = sign_at(p, &b);
    let two = Rat::int(2);
    while b.sub(&a) > *w {
        spend(p.len())?;
        let m = a.add(&b).div(&two);
        match sign_at(p, &m) {
            0 => return Some((m.clone(), m)),
            t if t == s => b = m,
            _ => a = m,
        }
    }
    Some((a, b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::algebra::alone;

    fn text(p: &Poly) -> String {
        format!("{p:?}")
    }
    fn product(c: &Int, f: &[(Poly, u32)]) -> Poly {
        f.iter().fold(vec![c.clone()], |s, (q, k)| mul(&s, &pow(q, *k).unwrap()).unwrap())
    }

    /// The theorem says the same as the long way.
    #[test]
    fn two_terms() {
        alone(|| {
            let mut single = 0;
            for n in [2usize, 3, 4, 5, 6, 8, 9, 12] {
                for a in [1i64, 2, 3, 4, 8, 9, 16, 27] {
                    for b in (-70..=70).filter(|b| *b != 0) {
                        if Int::of(a).gcd(&Int::of(b)).is_one() {
                            super::super::LEFT.set(3_000_000);
                            let mut p = vec![Int::ZERO; n + 1];
                            (p[0], p[n]) = (Int::of(b), Int::of(a));
                            let long = split(&p).unwrap().len() == 1;
                            assert_eq!(is_single(&p), long, "{a} x^{n} + {b}");
                            single += usize::from(long);
                        }
                    }
                }
            }
            assert!(single > 2000, "{single}");
        });
    }
    #[test]
    fn known_factors() {
        alone(|| {
            let all = |c: &[i64]| {
                let p = poly(c);
                let (k, f) = factor(&p).unwrap();
                assert_eq!(product(&k, &f), p);
                format!("{k} {}", f.iter().map(|(q, n)| format!("{}^{n}", text(q))).collect::<Vec<_>>().join(" "))
            };
            assert_eq!(all(&[-1, 0, 1]), "1 [-1, 1]^1 [1, 1]^1");
            assert_eq!(all(&[4, 0, 0, 0, 1]), "1 [2, -2, 1]^1 [2, 2, 1]^1");
            assert_eq!(all(&[1, 0, 1]), "1 [1, 0, 1]^1");
            assert_eq!(all(&[0, 0, -12, 0, 3]), "3 [-2, 1]^1 [0, 1]^2 [2, 1]^1");
            assert_eq!(all(&[-1, 0, 0, 0, 0, 0, 0, 0, 1]), "1 [-1, 1]^1 [1, 1]^1 [1, 0, 1]^1 [1, 0, 0, 0, 1]^1");
            assert_eq!(all(&[1, 3, 3, 1]), "1 [1, 1]^3");
            assert_eq!(all(&[6, -5, 1]), "1 [-3, 1]^1 [-2, 1]^1");
            assert_eq!(all(&[-7]), "-7 ");
            // Factors modulo every prime number, but none with whole coefficients
            assert_eq!(all(&[1, 0, -10, 0, 1]), "1 [1, 0, -10, 0, 1]^1");
            // (6x + 1)(10x² − 3)²
            assert_eq!(all(&[9, 54, -60, -360, 100, 600]), "1 [1, 6]^1 [-3, 0, 10]^2");
        });
        let count = |n: usize| alone(|| {
            let mut c = vec![0; n + 1];
            (c[0], c[n]) = (-1, 1);
            factor(&poly(&c)).unwrap().1.len()
        });
        // One factor for each divisor
        assert_eq!((count(12), count(30), count(60)), (6, 8, 12));
    }

    #[test]
    fn random_products_come_apart() {
        let mut x = 88172645463325252u64;
        let mut rnd = |n: i64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 11) as i64 % n
        };
        for i in 0..600 {
            let parts: Vec<Poly> = (0..1 + rnd(4)).map(|_| {
                let (n, size) = (1 + rnd(4), if rnd(4) == 0 { 1_000_000_007 } else { 9 });
                let mut c: Vec<i64> = (0..n).map(|_| rnd(2 * size + 1) - size).collect();
                c.push(1 + rnd(size));
                poly(&c)
            }).collect();
            alone(|| {
                let p = parts.iter().fold(vec![Int::ONE], |a, b| mul(&a, b).unwrap());
                let (k, f) = factor(&p).unwrap();
                assert_eq!(product(&k, &f), p, "{i}");
                // At least as many factors as were multiplied, and none can be divided once more.
                assert!(f.iter().map(|f| f.1 as usize * degree(&f.0)).sum::<usize>() == degree(&p));
                assert!(f.iter().map(|f| f.1).sum::<u32>() as usize >= parts.len(), "{parts:?} {f:?}");
                for (q, _) in &f {
                    assert_eq!(factor(q).unwrap(), (Int::ONE, vec![(q.clone(), 1)]));
                }
                let (a, b) = (&parts[0], &parts[parts.len() - 1]);
                let g = gcd(&mul(a, &p).unwrap(), &mul(b, &p).unwrap()).unwrap();
                assert!(div_exact(&g, &primitive(&p)).is_some());
            });
        }
    }

    #[test]
    fn every_real_zero() {
        alone(|| {
            let ends = |c: &[i64]| zeros(&poly(c)).unwrap();
            assert!(ends(&[1, 0, 1]).is_empty());
            assert_eq!(ends(&[-2, 0, 1]).len(), 2);
            assert_eq!(ends(&[0, -1, 0, 1]).len(), 3);
            for (a, b) in ends(&[0, -1, 0, 1]) {
                assert!(a <= b);
            }
            // Two zeros that are close together: (1000x − 1)(1000x − 2)(x² − 2)
            let p = mul(&mul(&poly(&[-1, 1000]), &poly(&[-2, 1000])).unwrap(), &poly(&[-2, 0, 1])).unwrap();
            for q in [p.clone(), scale(&p, &Int::of(-3))] {
                let z = zeros(&q).unwrap();
                assert_eq!(z.len(), 4);
                assert!(z.windows(2).all(|w| w[0].1 <= w[1].0));
                let w = Rat::new(Int::ONE, Int::of(10).pow(30));
                let r = closer(&q, &z[3], &w).unwrap();
                let two = Rat::int(2);
                assert!(r.0.mul(&r.0) < two && r.1.mul(&r.1) > two && r.1.sub(&r.0) <= w);
            }
            // Wilkinson's polynomial: 1, 2, …, 15
            let p = (1..=15).fold(vec![Int::ONE], |p, k| mul(&p, &poly(&[-k, 1])).unwrap());
            let z = zeros(&p).unwrap();
            assert_eq!(z.len(), 15);
            for (k, r) in z.iter().enumerate() {
                let k = Rat::int(k as i64 + 1);
                assert!(r.0 <= k && k <= r.1);
            }
        });
    }
}
