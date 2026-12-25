//! Exact algebra: fractions, roots and multiples of π instead of decimals, and formulas instead of numbers.
//!
//! Every step here is an identity, not an approximation. A result is shown only if the engine of
//! [`crate::interval`] finds the same values for it as for what was asked.

pub mod check;
pub mod deep;
pub mod derive;
pub mod form;
pub mod int;
pub mod poly;
pub mod read;
pub mod simplify;
pub mod solve;
pub mod write;
pub mod zeros;

use std::cell::Cell;

use int::Rat;
use poly::Poly;

/// Steps after which a calculation is given up. This is about a second on a slow phone.
const STEPS: usize = 3_000_000;

thread_local! {
    static LEFT: Cell<usize> = const { Cell::new(0) };
}

/// Counts the steps of a calculation. None if there were too many.
pub(crate) fn spend(n: usize) -> Option<()> {
    LEFT.set(LEFT.get().checked_sub(n.max(1))?);
    Some(())
}

/// Something that would be nice to have, but must not take all the steps that are left
pub(crate) fn attempt<T>(most: usize, f: impl FnOnce() -> Option<T>) -> Option<T> {
    let left = LEFT.get();
    let most = most.min(left / 2);
    LEFT.set(most);
    let r = f();
    LEFT.set(left - (most - LEFT.get()));
    r
}

/// Runs a calculation with its own number of steps and its own list of kernels.
pub(crate) fn alone<T>(f: impl FnOnce() -> T) -> T {
    let before = LEFT.replace(STEPS);
    let r = form::with_table(f);
    LEFT.set(before);
    r
}

/// The real zeros of a polynomial that can have factors several times
pub(crate) fn poly_zeros(p: &Poly) -> Option<Vec<(Rat, Rat)>> {
    let d = poly::gcd(p, &poly::derivative(p))?;
    poly::zeros(&poly::div_exact(&poly::primitive(p), &poly::primitive(&d))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Doc;
    use crate::expr::{Expr, Stmt, parse};

    /// Reads a formula in x and writes it again: in a plain form, as a product, and in the deep form.
    fn forms(src: &str) -> String {
        alone(|| {
            let d = Doc::new();
            let e: Expr = match parse(src, &d).unwrap_or_else(|e| panic!("{src}: {e:?}")).1 {
                Stmt::Expr(e) | Stmt::Function(_, e) => e,
                s => panic!("{src}: {s:?}"),
            };
            use simplify::{Way, rewrite};
            let show = |e: Option<Expr>| e.map_or("?".into(), |e| crate::show::formula(&e, &d));
            format!("{} | {} | {} | {}", show(rewrite(&e, Way::Simple)), show(rewrite(&e, Way::Expand)), show(rewrite(&e, Way::Factor)), show(derive::derivative(&e, &Expr::Var(0), 1)))
        })
    }

    fn solved(src: &str) -> String {
        alone(|| {
            let d = Doc::new();
            // For now, `==` is an equation.
            let e: Expr = match parse(&format!("If({src}, 1, 0)"), &d).unwrap_or_else(|e| panic!("{src}: {e:?}")).1 {
                Stmt::Expr(Expr::Cmd(_, _, v)) | Stmt::Function(_, Expr::Cmd(_, _, v)) => v[0].clone(),
                s => panic!("{src}: {s:?}"),
            };
            match solve::solve(&e, &Expr::Var(0)) {
                Ok(s) => format!("{}{}", crate::show::formula(&s.e, &d), if s.all { "" } else { " ?" }),
                Err(e) => format!("{e:?}"),
            }
        })
    }

    /// A formula made by chance, like those of a school book
    fn formula(c: &mut check::Chance, depth: u32, letters: bool) -> Expr {
        use crate::expr::Func::*;
        let bx = Box::new;
        if depth == 0 || c.next(7) == 0 {
            return match c.next(12) {
                0..=6 => Expr::Var(0),
                7 if letters => Expr::Letter("a".into()),
                7 => Expr::Pi,
                8 if letters => Expr::Letter("b".into()),
                8 => Expr::E,
                9 => Expr::Bin('/', bx(Expr::Num(1.0 + c.next(3) as f64)), bx(Expr::Num(2.0 + c.next(4) as f64))),
                _ => Expr::Num(1.0 + c.next(6) as f64),
            };
        }
        let sub = |c: &mut check::Chance| formula(c, depth - 1, letters);
        match c.next(20) {
            0..=4 => Expr::Bin('+', bx(sub(c)), bx(sub(c))),
            5..=7 => Expr::Bin('-', bx(sub(c)), bx(sub(c))),
            8..=10 => Expr::Bin('*', bx(sub(c)), bx(sub(c))),
            11..=12 => Expr::Bin('/', bx(sub(c)), bx(sub(c))),
            13..=14 => Expr::Bin('^', bx(sub(c)), bx(Expr::Num([2.0, 3.0, 2.0, -1.0, -2.0][c.next(5) as usize]))),
            15 => Expr::Bin('^', bx([Expr::E, Expr::Num(2.0), sub(c)][c.next(3) as usize].clone()), bx(sub(c))),
            16 => Expr::Neg(bx(sub(c))),
            _ => {
                let f = [Sqrt, Sin, Cos, Tan, Ln, Abs, Exp, Cbrt, Atan, Asin, Acos, Sinh, Cosh, Tanh, Cot, Log, Sqrt, Sin, Cos, Ln][c.next(20) as usize];
                Expr::Fn(f, vec![sub(c)])
            }
        }
    }
    fn seeds(n: u64) -> std::ops::Range<u64> {
        let env = |k: &str| std::env::var(k).ok().and_then(|s| s.parse().ok());
        let first = env("FIRST").unwrap_or(1);
        first..first + env("SEEDS").unwrap_or(n)
    }

    #[test]
    fn random_formulas() {
        use check::{Verdict, compare};
        use simplify::{Way, rewrite};
        let d = Doc::new();
        let show = |e: &Expr| crate::show::formula(e, &d);
        let (mut bad, mut none, mut open, mut all, mut gaps) = (vec![], 0, 0, 0, 0);
        for i in seeds(300) {
            let mut c = check::Chance(i.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let depth = 1 + c.next(4) as u32;
            let e = formula(&mut c, depth, i % 4 == 0);
            let x = Expr::Var(0);
            for way in 0..4 {
                let t = std::time::Instant::now();
                let r = alone(|| match way {
                    0 => rewrite(&e, Way::Simple),
                    1 => rewrite(&e, Way::Expand),
                    2 => rewrite(&e, Way::Factor),
                    _ => derive::derivative(&e, &x, 1),
                });
                let ms = t.elapsed().as_millis();
                if ms > 400 && std::env::var("SLOW").is_ok() {
                    println!("{i} {way}: {} {ms} ms {}", show(&e), r.is_some());
                }
                all += 1;
                let Some(r) = r else {
                    none += 1;
                    if std::env::var("NONE").is_ok() {
                        println!("{i} {way}: {}", show(&e));
                    }
                    continue;
                };
                match compare(&e, u8::from(way == 3), &r, &x, &[]) {
                    Verdict::Same => {}
                    Verdict::Unknown => open += 1,
                    // |x|³ is flat at 0, but 3x³/|x| has no value there.
                    Verdict::Gap if way == 3 => {
                        gaps += 1;
                        if std::env::var("GAPS").is_ok() {
                            println!("{i} {way}: {}   →   {}", show(&e), show(&r));
                        }
                    }
                    _ => bad.push(format!("{i} {way}: {}   →   {}", show(&e), show(&r))),
                }
            }
        }
        println!("{all} answers, {none} given up, {open} not compared, {gaps} with gaps");
        assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
    }

    #[test]
    fn random_equations() {
        let d = Doc::new();
        let show = |e: &Expr| crate::show::formula(e, &d);
        let (mut bad, mut hard, mut range, mut all) = (vec![], 0, 0, 0);
        for i in seeds(300) {
            let mut c = check::Chance(i.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let depth = 1 + c.next(3) as u32;
            let l = formula(&mut c, depth, false);
            let right = [0, 0, 1, 2][c.next(4) as usize];
            let r = formula(&mut c, right, false);
            let op = ['≡', '≡', '≡', '<', '≥', '≤', '>', '≠'][c.next(8) as usize];
            let e = Expr::Bin(op, Box::new(l), Box::new(r));
            if !e.has_vars() {
                continue;
            }
            let t = std::time::Instant::now();
            let s = alone(|| solve::solve(&e, &Expr::Var(0)));
            let ms = t.elapsed().as_millis();
            all += 1;
            if ms > 400 && std::env::var("SLOW").is_ok() {
                println!("{i}: {} {ms} ms {}", show(&e), s.is_ok());
            }
            if std::env::var("NONE").is_ok() {
                println!("{i}: {}   →   {}", show(&e), match &s { Ok(s) => show(&s.e), Err(w) => format!("{w:?}") });
            }
            match s {
                Ok(_) => {}
                Err(solve::Why::Hard) => hard += 1,
                Err(solve::Why::Range) => range += 1,
                Err(solve::Why::Mistake) => bad.push(format!("{i}: {}", show(&e))),
            }
        }
        println!("{all} equations, {hard} too hard, {range} without end");
        assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
    }

    #[test]
    fn look2() {
        for l in std::fs::read_to_string("/tmp/claude-0/s/609365966718/scratchpad/solve.txt").unwrap().lines() {
            let t = std::time::Instant::now();
            println!("{l:36} {}  [{} ms]", solved(l), t.elapsed().as_millis());
        }
    }

    #[test]
    fn look() {
        for l in std::fs::read_to_string("/tmp/claude-0/s/609365966718/scratchpad/forms.txt").unwrap().lines() {
            println!("{l:36} {}", forms(l));
        }
    }
}
