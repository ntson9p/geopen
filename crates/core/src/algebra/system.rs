//! Several equations with several unknowns: one unknown after the other is replaced by a formula with the others, until
//! there is one equation with one unknown. Every solution is put into the original equations again.

use super::check::{Verdict, equal, letters, with};
use super::deep::vanishes;
use super::form::*;
use super::read::*;
use super::simplify::{all, bin, equals, neat};
use super::solve::{Solved, Why, unknown};
use super::spend;
use super::write::Writer;
use super::zeros::*;
use crate::expr::Expr;

/// What is known about the unknowns so far: x = …, with those that are not known yet
#[derive(Clone)]
struct State {
    eqs: Vec<Sum>,
    known: Vec<(K, Frac)>,
    conds: Vec<Cond>,
}

/// Solutions, and which formulas with other letters must not be 0, or there could be more
#[derive(Default)]
struct Found {
    list: Vec<State>,
    must: Vec<Cond>,
}
impl Found {
    fn needs(&mut self, u: &Frac) -> Option<()> {
        let mut rd = Reader { conds: std::mem::take(&mut self.must), nowhere: false };
        let ok = rd.nonzero(u);
        self.must = rd.conds;
        ok
    }
}

/// Solves all equations at once. In solutions with free unknowns, the others are formulas with them. Conditions like
/// x > 0 choose among the solutions.
pub fn system(typed: &[Expr], xs: &[Expr]) -> Result<Solved, Why> {
    type Test = (char, Expr, Expr);
    let (mut eqs, mut tests): (Vec<(Expr, Expr)>, Vec<Test>) = (vec![], vec![]);
    if typed.iter().any(|e| !super::solve::doubtful(e, xs).is_empty()) {
        return Err(Why::Hard);
    }
    for e in typed {
        match e {
            Expr::Bin('≡', l, r) => eqs.push(((**l).clone(), (**r).clone())),
            Expr::Bin(o @ ('<' | '>' | '≤' | '≥' | '≠'), l, r) => tests.push((*o, (**l).clone(), (**r).clone())),
            Expr::Bool(true) => {}
            Expr::Bool(false) => return Ok(Solved { e: Expr::Bool(false), k: None }),
            _ => return Err(Why::Hard),
        }
    }
    let eqs = &eqs[..];
    let vs: Vec<K> = xs.iter().map(unknown).collect::<Option<_>>().ok_or(Why::Hard)?;
    let mut rd = Reader::default();
    let mut list = vec![];
    for (l, r) in eqs {
        let mut read = || {
            let (a, b) = (rd.read(l)?, rd.read(r)?);
            a.sub(&b)
        };
        match read() {
            Some(u) => list.push(u.n),
            None if rd.nowhere => {
                let mut must = vec![];
                typed.iter().try_for_each(|e| super::solve::assumed(e, xs, &mut must)).ok_or(Why::Hard)?;
                return Ok(Solved { e: super::solve::together(vec![], must, vec![]), k: None });
            }
            None => return Err(Why::Hard),
        }
    }
    let mut out = match cramer(&list, &vs) {
        Some(f) => f,
        None => through(list, &vs).ok_or(Why::Hard)?,
    };
    typed.iter().try_for_each(|e| super::solve::assumed(e, xs, &mut out.must)).ok_or(Why::Hard)?;
    // Put into everything that was typed
    let mut good: Vec<State> = vec![];
    for s in out.list {
        match holds(&s, eqs, xs, &vs, &rd.conds).and_then(|s| match s {
            Some(s) => chosen(&s, &tests).map(|c| c.then_some(s)),
            None => Some(None),
        }) {
            Some(Some(s)) => {
                let same = |o: &State| o.known.len() == s.known.len() && o.conds == s.conds && s.known.iter().all(|(k, a)| o.known.iter().any(|(j, b)| k == j && a == b));
                if !good.iter().any(same) {
                    good.push(s);
                }
            }
            Some(None) => {}
            None => return Err(Why::Hard),
        }
    }
    // A solution that is a special case of another one with free unknowns
    let general: Vec<State> = good.iter().filter(|s| s.known.len() < vs.len()).cloned().collect();
    good.retain(|s| s.known.len() == vs.len() && !general.iter().any(|g| inside(s, g)) || s.known.len() < vs.len());
    let value = |s: &State, v: K| s.known.iter().find(|p| p.0 == v).map(|p| p.1.clone());
    good.sort_by(|a, b| {
        for v in &vs {
            if let (Some(a), Some(b)) = (value(a, *v), value(b, *v))
                && let Some(c) = if a.is_fixed() && b.is_fixed() { order(&a, &b) } else { None }
                && c != 0
            {
                return c.cmp(&0);
            }
        }
        std::cmp::Ordering::Equal
    });
    let mut parts = vec![];
    for s in &good {
        let mut e: Vec<Expr> = vec![];
        for (v, x) in vs.iter().zip(xs) {
            if let Some(p) = value(s, *v) {
                let r = if p.is_fixed() { neat(&p) } else { Writer(&s.conds).frac(&p) };
                e.push(bin(equals(&p), x.clone(), r));
            }
        }
        parts.push((all('∧', e).unwrap_or(Expr::Bool(true)), s.conds.clone()));
    }
    Ok(Solved { e: super::solve::together(parts, out.must, vec![]), k: None })
}
/// As many equations of the first degree as unknowns, with other letters in front of them: every unknown is a quotient of
/// two determinants.
fn cramer(list: &[Sum], vs: &[K]) -> Option<Found> {
    let n = vs.len();
    if list.len() != n || !(2..=4).contains(&n) {
        return None;
    }
    let mut rows: Vec<Vec<Frac>> = vec![];
    for p in list {
        let mut row = vec![];
        let mut left = p.clone();
        for v in vs {
            let mut a = Frac::int(0);
            let mut without = Sum::zero();
            for (e, c) in left.along(*v) {
                match e {
                    e if e.n == 0 => without = c,
                    Power::ONE => a = Frac::sum(c),
                    _ => return None,
                }
            }
            left = without;
            row.push(a);
        }
        row.push(Frac::sum(left.neg()));
        if row.iter().any(|a| vs.iter().any(|v| depends(a, *v))) {
            return None;
        }
        rows.push(row);
    }
    if rows.iter().all(|r| r[..n].iter().all(Frac::is_fixed)) {
        return None;
    }
    fn det(rows: &[Vec<Frac>], columns: &[usize]) -> Option<Frac> {
        let Some((first, rest)) = rows.split_first() else { return Some(Frac::int(1)) };
        let mut out = Frac::int(0);
        for (i, c) in columns.iter().enumerate() {
            if first[*c].is_zero() {
                continue;
            }
            let others: Vec<usize> = columns.iter().copied().filter(|d| d != c).collect();
            let part = first[*c].mul(&det(rest, &others)?)?;
            out = if i % 2 == 0 { out.add(&part)? } else { out.sub(&part)? };
        }
        Some(out)
    }
    let columns: Vec<usize> = (0..n).collect();
    let d = det(&rows, &columns)?;
    if vanishes(&d) {
        return None;
    }
    let mut out = Found::default();
    out.needs(&d)?;
    let mut known = vec![];
    for (i, v) in vs.iter().enumerate() {
        let mut c = columns.clone();
        c[i] = n;
        known.push((*v, det(&rows, &c)?.div(&d)?));
    }
    out.list.push(State { eqs: vec![], known, conds: out.must.clone() });
    Some(out)
}
/// All solutions. An unknown that is only in 2ˣ becomes another one, u = 2ˣ, and x comes from u afterwards.
fn through(mut list: Vec<Sum>, vs: &[K]) -> Option<Found> {
    let mut new = vs.to_vec();
    let mut back: Vec<(K, K, K)> = vec![];
    for (i, v) in vs.iter().enumerate() {
        let mut ks: Vec<K> = vec![];
        for k in list.iter().flat_map(Sum::kernels).filter(|k| has(*k, *v)) {
            if !ks.contains(&k) {
                ks.push(k);
            }
        }
        if let [k] = ks[..]
            && k != *v
            && !vs.iter().any(|w| w != v && has(k, *w))
        {
            let w = number_of(Kernel::Letter(format!("\u{1}{i}").into()));
            list = list.iter().map(|s| Some(Frac::sum(s.clone()).map(&mut |j, e| if j == k { Frac::power_of(w, e) } else { Frac::power_of(j, e) })?.n)).collect::<Option<_>>()?;
            new[i] = w;
            back.push((*v, k, w));
        }
    }
    let mut out = Found::default();
    go(State { eqs: list, known: vec![], conds: vec![] }, &new, &mut out, 0)?;
    for (v, k, w) in back {
        let mut next = vec![];
        for s in std::mem::take(&mut out.list) {
            let Some(i) = s.known.iter().position(|p| p.0 == w) else {
                // It is free, and so is v.
                let known = s.known.iter().map(|(j, f)| Some((*j, f.map(&mut |j, e| Frac::power_of(if j == w { k } else { j }, e))?))).collect::<Option<_>>()?;
                next.push(State { known, ..s });
                continue;
            };
            // x to the power of π is 0 for x = 0, but a formula with ln(x) has no value there.
            if s.known[i].1.is_zero() && base_of(&Sum::kernel(k)).is_some() {
                return None;
            }
            let f = Frac::of(kernel(k).as_ref().clone()).sub(&s.known[i].1)?.n;
            let found: Vec<(Frac, Vec<Cond>)> = if s.known[i].1.is_fixed() {
                let (list, true) = some(&f, v, 0)? else { return None };
                list.into_iter().map(|z| z.step.is_none().then_some((z.at, vec![]))).collect::<Option<_>>()?
            } else {
                let list = super::solve::formulas(&f, v, None, 0)?;
                if list.iter().flat_map(|w| &w.conds).any(|c| matches!(c, Cond::NonZero(q) if vs.iter().any(|v| depends(&Frac::sum(q.clone()), *v)))) {
                    return None;
                }
                list.iter().try_for_each(|w| generic(&w.conds, vs, &mut out))?;
                list.into_iter().map(|w| (w.at, w.conds)).collect()
            };
            for (at, more) in found {
                let mut t = s.clone();
                t.known[i] = (v, at);
                t.conds.extend(more);
                next.push(t);
            }
        }
        out.list = next;
    }
    Some(out)
}
/// Conditions that say when a formula was allowed to divide, if there are no unknowns in them
fn generic(conds: &[Cond], vs: &[K], out: &mut Found) -> Option<()> {
    conds.iter().try_for_each(|c| match c {
        Cond::NonZero(s) if !vs.iter().any(|v| depends(&Frac::sum(s.clone()), *v)) => out.needs(&Frac::sum(s.clone())),
        _ => Some(()),
    })
}
/// Do the conditions like x > 0 hold for this solution?
fn chosen(s: &State, tests: &[(char, Expr, Expr)]) -> Option<bool> {
    for (o, l, r) in tests {
        let mut rd = Reader::default();
        let mut fill = |e: &Expr| -> Option<Frac> {
            let u = rd.read(e)?;
            s.known.iter().try_fold(u, |u, (v, by)| into(&u, *v, by, &mut rd))
        };
        let (Some(a), Some(b)) = (fill(l), fill(r)) else { return if rd.nowhere { Some(false) } else { None } };
        let d = a.sub(&b)?;
        if !d.is_fixed() || !super::solve::test_of(*o)?.of(sign_of(&d)?) {
            return if d.is_fixed() { Some(false) } else { None };
        }
    }
    Some(true)
}
/// Is s one of the solutions that g stands for?
fn inside(s: &State, g: &State) -> bool {
    g.conds.is_empty() && g.known.iter().all(|(v, f)| {
        let mut f = f.clone();
        for (w, by) in &s.known {
            match put(&f, *w, by) {
                Ok(p) => f = p,
                Err(_) => return false,
            }
        }
        s.known.iter().find(|p| p.0 == *v).is_some_and(|p| super::deep::same(&p.1, &f))
    })
}

/// Do all equations hold, and all conditions? `None` if this is not known, `Some(None)` if they surely do not.
fn holds(s: &State, eqs: &[(Expr, Expr)], xs: &[Expr], vs: &[K], conds: &[Cond]) -> Option<Option<State>> {
    let mut rd = Reader { conds: s.conds.clone(), nowhere: false };
    let fill = |u: &Frac, rd: &mut Reader| -> Option<Frac> { s.known.iter().try_fold(u.clone(), |u, (v, by)| into(&u, *v, by, rd)) };
    let sum = |s: &Sum| Frac::sum(s.clone());
    for c in conds {
        let ok = match c {
            Cond::NonZero(p) => fill(&sum(p), &mut rd).and_then(|u| rd.nonzero(&u)),
            Cond::NonNeg(p) => fill(&sum(p), &mut rd).and_then(|u| rd.not_negative(&u)),
            Cond::Pos(p) => fill(&sum(p), &mut rd).and_then(|u| rd.positive(&u)),
            Cond::Power(a, b) => match (fill(a, &mut rd), fill(b, &mut rd)) {
                (Some(a), Some(b)) if a.is_fixed() && b.is_fixed() => {
                    let (a, b) = (sign_of(&a)?, sign_of(&b)?);
                    if a < 0 || a == 0 && b <= 0 {
                        return Some(None);
                    }
                    Some(())
                }
                (Some(a), _) => rd.positive(&a),
                _ => None,
            },
        };
        if ok.is_none() {
            return if rd.nowhere { Some(None) } else { None };
        }
    }
    for (l, r) in eqs {
        let mut r2 = Reader { conds: rd.conds.clone(), nowhere: false };
        let (a, b) = (r2.read(l), r2.read(r));
        let (Some(a), Some(b)) = (a, b) else { return if r2.nowhere { Some(None) } else { None } };
        let mut r3 = Reader { conds: rd.conds.clone(), nowhere: false };
        let (a, b) = (fill(&a, &mut r3), fill(&b, &mut r3));
        let (Some(a), Some(b)) = (a, b) else { return if r3.nowhere { Some(None) } else { None } };
        let d = a.sub(&b)?;
        if !vanishes(&d) {
            return if d.is_fixed() && sign_of(&d)? != 0 { Some(None) } else { None };
        }
        // And the engine
        if s.known.len() == vs.len() && s.known.iter().all(|k| k.1.is_fixed()) && [l, r].iter().all(|e| letters(e).iter().all(|l| xs.contains(l))) {
            let fill = |e: &Expr| xs.iter().zip(vs).fold(e.clone(), |e, (x, v)| {
                let p = s.known.iter().find(|p| p.0 == *v).map_or(Expr::Num(0.0), |p| neat(&p.1));
                with(&e, x, &p)
            });
            if !s.known.iter().any(|p| is_rough(&p.1)) && equal(&fill(l), &fill(r)) == Verdict::Other {
                return None;
            }
        }
    }
    Some(Some(State { conds: rd.conds, ..s.clone() }))
}

fn go(mut s: State, vs: &[K], out: &mut Found, depth: u32) -> Option<()> {
    if depth > 24 || out.list.len() > 64 {
        return None;
    }
    spend(500)?;
    let free: Vec<K> = vs.iter().copied().filter(|v| !s.known.iter().any(|p| p.0 == *v)).collect();
    let among = |p: &Sum| -> Vec<K> { free.iter().copied().filter(|v| p.kernels().iter().any(|k| has(*k, *v))).collect() };
    // What says nothing, and what can never be true
    let mut eqs: Vec<Sum> = vec![];
    for p in std::mem::take(&mut s.eqs) {
        let u = Frac::sum(p.clone());
        if vanishes(&u) {
            continue;
        }
        if among(&p).is_empty() {
            // With other letters, this could hold for some of them. Only what always holds is a solution.
            if !u.is_fixed() {
                return out.needs(&u);
            }
            if sign_of(&u)? == 0 {
                continue;
            }
            return Some(());
        }
        let p = p.primitive();
        if !eqs.contains(&p) {
            eqs.push(p);
        }
    }
    if eqs.is_empty() {
        out.list.push(s);
        return Some(());
    }
    // A product is 0 if one of its factors is.
    for i in 0..eqs.len() {
        let fs = factors(&eqs[i])?.1;
        let (fs, others): (Vec<Sum>, Vec<Sum>) = fs.into_iter().map(|f| f.0).partition(|f| !among(f).is_empty());
        others.into_iter().try_for_each(|f| out.needs(&Frac::sum(f)))?;
        match &fs[..] {
            [] => return Some(()),
            [f] => eqs[i] = f.clone(),
            _ => {
                for f in fs {
                    let mut t = State { eqs: eqs.clone(), ..s.clone() };
                    t.eqs[i] = f;
                    go(t, vs, out, depth + 1)?;
                }
                return Some(());
            }
        }
    }
    for i in 0..eqs.len() {
        // A sum of squares is 0 only if all of them are.
        let each: Vec<Sum> = eqs[i].0.iter().map(|t| Sum(vec![t.clone()])).collect();
        let signs: Vec<Sign> = each.iter().map(|t| surely(t, &s.conds)).collect();
        if signs.iter().all(|s| s.at_least_0()) || signs.iter().all(|s| s.at_most_0()) {
            if signs.iter().any(|s| matches!(s, Sign::Pos | Sign::Neg)) {
                return Some(());
            }
            if each.len() > 1 {
                eqs.remove(i);
                eqs.extend(each);
                return go(State { eqs, ..s }, vs, out, depth + 1);
            }
        }
        // 2ˣ · 3ʸ = 12: x ln 2 + y ln 3 = ln 12
        if let [a, b] = &each[..]
            && among(&eqs[i]).iter().all(|v| !eqs[i].kernels().contains(v))
        {
            let r = Frac::sum(b.neg()).div(&Frac::sum(a.clone()))?;
            let positive = |u: &Sum| surely(u, &[]) == Sign::Pos;
            if (positive(&r.n) && positive(&r.d) || positive(&r.n.neg()) && positive(&r.d.neg()))
                && let Some(l) = ln(&r)
                && l.n.kernels().iter().all(|k| free.contains(k) || !free.iter().any(|v| has(*k, *v)))
            {
                eqs[i] = l.n;
                return go(State { eqs, ..s }, vs, out, depth + 1);
            }
        }
    }
    let line = |p: &Sum, v: K| -> Option<(Frac, Frac)> {
        let ks: Vec<K> = p.kernels().into_iter().filter(|k| has(*k, v)).collect();
        if ks != [v] {
            return None;
        }
        match &p.along(v)[..] {
            [(z, b), (o, a)] if z.n == 0 && *o == Power::ONE => Some((Frac::sum(a.clone()), Frac::sum(b.clone()))),
            [(o, a)] if *o == Power::ONE => Some((Frac::sum(a.clone()), Frac::int(0))),
            _ => None,
        }
    };
    let next = |s: &State, eqs: &[Sum], v: K, by: Frac, conds: Vec<Cond>, out: &mut Found| -> Option<()> {
        let mut t = State { eqs: vec![], known: vec![], conds };
        for p in eqs {
            match put(&Frac::sum(p.clone()), v, &by) {
                Ok(u) => t.eqs.push(u.n),
                Err(true) => return Some(()),
                Err(false) => return None,
            }
        }
        for (k, f) in &s.known {
            match put(f, v, &by) {
                Ok(f) => t.known.push((*k, f)),
                Err(true) => return Some(()),
                Err(false) => return None,
            }
        }
        t.known.push((v, by));
        go(t, vs, out, depth + 1)
    };
    // One unknown alone in an equation, that is decided first; then one that stands there only as a multiple.
    let mut best: Option<(usize, usize, K)> = None;
    for (i, p) in eqs.iter().enumerate() {
        for &v in free.iter().rev() {
            let Some((a, _)) = line(p, v) else { continue };
            let size = p.0.len() + if a.is_fixed() { 0 } else if among(&a.n).is_empty() { 20 } else { 1000 };
            if best.is_none_or(|b| size < b.0) {
                best = Some((size, i, v));
            }
        }
    }
    if let Some((size, i, v)) = best.filter(|b| b.0 < 1000) {
        let (a, b) = line(&eqs[i], v)?;
        let mut conds = s.conds.clone();
        if size >= 20 && !a.is_fixed() {
            // a x = b with a letter a
            let mut rd = Reader { conds, nowhere: false };
            rd.nonzero(&a)?;
            conds = rd.conds;
            out.needs(&a)?;
        }
        let by = b.neg().div(&a)?;
        eqs.remove(i);
        return next(&s, &eqs, v, by, conds, out);
    }
    for i in 0..eqs.len() {
        let [v] = among(&eqs[i])[..] else { continue };
        let Some((list, true)) = some(&eqs[i], v, 0) else { continue };
        if list.iter().any(|z| z.step.is_some()) {
            continue;
        }
        let rest: Vec<Sum> = eqs.iter().enumerate().filter(|p| p.0 != i).map(|p| p.1.clone()).collect();
        for z in list {
            next(&s, &rest, v, z.at, s.conds.clone(), out)?;
        }
        return Some(());
    }
    if let Some((_, i, v)) = best {
        // a x + b = 0 where a contains other unknowns: x = −b/a, or both are 0.
        let (a, b) = line(&eqs[i], v)?;
        let rest: Vec<Sum> = eqs.iter().enumerate().filter(|p| p.0 != i).map(|p| p.1.clone()).collect();
        let mut t = State { eqs: rest.clone(), ..s.clone() };
        t.eqs.extend([a.n.clone(), b.n.clone()]);
        go(t, vs, out, depth + 1)?;
        let mut rd = Reader { conds: s.conds.clone(), nowhere: false };
        rd.nonzero(&a)?;
        let mut some = Found { list: vec![], must: std::mem::take(&mut out.must) };
        next(&s, &rest, v, b.neg().div(&a)?, s.conds.clone(), &mut some)?;
        out.must = some.must;
        for mut t in some.list {
            // Where a is not 0
            let mut a = a.clone();
            for (k, f) in &t.known {
                a = put(&a, *k, f).ok()?;
            }
            let mut rd = Reader { conds: t.conds.clone(), nowhere: false };
            match rd.nonzero(&a) {
                Some(()) => {
                    t.conds = rd.conds;
                    generic(&t.conds, vs, out)?;
                    out.list.push(t);
                }
                None if rd.nowhere => {}
                None => return None,
            }
        }
        return Some(());
    }
    // y² = 25 − x², or x² = a beside other equations
    if let Some(i) = (0..eqs.len()).find(|&i| eqs.len() == 1 || among(&eqs[i]).len() == 1) {
        let p = &eqs[i];
        let others: Vec<Sum> = eqs.iter().enumerate().filter(|e| e.0 != i).map(|e| e.1.clone()).collect();
        for v in among(p).into_iter().rev() {
            let Some(list) = super::solve::formulas(p, v, None, 0) else { continue };
            // |x y| = −x is y = ±1 only where x is not 0. This is for x = 0:
            let mut zero: Vec<&Sum> = vec![];
            for c in list.iter().flat_map(|w| &w.conds) {
                if let Cond::NonZero(q) = c && !among(q).is_empty() && !zero.contains(&q) {
                    zero.push(q);
                }
            }
            for q in zero {
                let mut eqs = others.clone();
                eqs.extend([p.clone(), q.clone()]);
                go(State { eqs, ..s.clone() }, vs, out, depth + 1)?;
            }
            for super::solve::Way { at: by, conds: more, .. } in list {
                let mut conds = s.conds.clone();
                generic(&more, vs, out)?;
                if super::solve::never(&more) {
                    continue;
                }
                conds.extend(more);
                next(&s, &others, v, by, conds, out)?;
            }
            return Some(());
        }
    }
    // Two equations with powers of the same unknown: the rest of their division is another one, with a smaller power.
    let mut pair: Option<(i64, usize, usize, K)> = None;
    for &v in &free {
        for i in 0..eqs.len() {
            for j in 0..eqs.len() {
                let power = |p: &Sum| -> Option<i64> {
                    let ks: Vec<K> = p.kernels().into_iter().filter(|k| has(*k, v)).collect();
                    if ks == [v] { Some(p.degree(v).n) } else { None }
                };
                if i == j {
                    continue;
                }
                let (Some(m), Some(n)) = (power(&eqs[i]), power(&eqs[j])) else { continue };
                let lead = eqs[j].along(v).pop().map(|p| p.1);
                let size = m + n + if lead.is_some_and(|l| l.is_fixed()) { 0 } else { 100 };
                if m >= n && pair.is_none_or(|p| size < p.0) {
                    pair = Some((size, i, j, v));
                }
            }
        }
    }
    let (_, i, j, v) = pair?;
    let r = rest(&eqs[i], &eqs[j], v)?;
    eqs[i] = r;
    go(State { eqs, ..s }, vs, out, depth + 1)
}
/// What is left of p after dividing by q, times a power of the first number of q
fn rest(p: &Sum, q: &Sum, v: K) -> Option<Sum> {
    let n = q.degree(v);
    let lead = q.along(v).pop()?.1;
    let mut r = p.clone();
    while !r.is_zero() && r.degree(v).n >= n.n {
        spend(100)?;
        let m = r.degree(v);
        let top = r.along(v).pop()?.1;
        let up = Sum::kernel(v).pow((m.n - n.n) as u32)?;
        r = r.mul(&lead)?.sub(&q.mul(&top)?.mul(&up)?);
    }
    Some(r)
}
