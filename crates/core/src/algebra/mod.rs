//! Exact algebra: fractions, roots and multiples of π instead of decimals, and formulas instead of numbers.
//!
//! Every step here is an identity, not an approximation. A result is shown only if the engine of
//! [`crate::interval`] finds the same values for it as for what was asked.

pub mod check;
pub mod command;
pub mod deep;
pub mod derive;
pub mod form;
pub mod int;
pub mod integrate;
pub mod letters;
pub mod limit;
pub mod poly;
pub mod read;
pub mod simplify;
pub mod solve;
pub mod system;
pub mod variation;
pub mod write;
pub mod zeros;

use std::cell::Cell;

use int::Rat;
use poly::Poly;

/// Steps after which a calculation is given up. This is about a second on a slow phone.
const STEPS: usize = 2_000_000;

/// About how much work (see [`crate::formula::work`]) one step is
const STEP: usize = 33;

/// The work after which it is given up in any case, together with everything that the engine of graphs has done for it
pub(crate) const ALL: u64 = 180_000_000;

thread_local! {
    static LEFT: Cell<usize> = const { Cell::new(0) };
    static MOST: Cell<usize> = const { Cell::new(STEPS) };
}

/// Runs something that nobody has asked for, with far fewer steps.
pub(crate) fn brief<T>(f: impl FnOnce() -> T) -> T {
    let before = MOST.replace(STEPS / 30);
    let r = f();
    MOST.set(before);
    r
}
pub(crate) fn is_brief() -> bool {
    MOST.get() < STEPS
}

/// Counts the steps of a calculation. None if there were too many.
pub(crate) fn spend(n: usize) -> Option<()> {
    // What is too much is not done, so it counts as nothing.
    let left = LEFT.get().checked_sub(n.max(1)).filter(|_| crate::formula::may(n.max(1) * STEP))?;
    LEFT.set(left);
    crate::formula::worked(n.max(1) * STEP);
    Some(())
}

/// How many steps can still be done
pub(crate) fn left() -> usize {
    LEFT.get()
}
/// The result of a calculation and how many steps it took
pub(crate) fn measured<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let left = LEFT.get();
    let r = f();
    (r, left - LEFT.get())
}

/// Work with long numbers, where nothing can be given up on the way. The next [`spend`] sees it.
pub(crate) fn burn(n: usize) {
    crate::formula::worked(n * STEP);
    LEFT.set(LEFT.get().saturating_sub(n));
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
    within(1, f)
}
/// The same with several times as many steps
pub(crate) fn within<T>(times: usize, f: impl FnOnce() -> T) -> T {
    let before = LEFT.replace(times * MOST.get());
    let r = crate::formula::up_to(ALL, || form::with_table(f));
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

    /// What a command gives, as a text
    fn answer(way: &str, src: &str) -> String {
        let d = Doc::new();
        let name = match way {
            "integral" => "Integral",
            "system" => "Solve",
            w => w,
        };
        let line = if way == "command" { src.into() } else { format!("{name}({})", src.replace(" & ", ", ")) };
        match parse(&line, &d) {
            Ok((_, Stmt::Expr(e) | Stmt::Function(_, e))) => {
                let Expr::Cmd(op, _, v) = &e else { panic!("{e:?}") };
                match command::answer(*op, v, &d) {
                    Ok(a) => format!("{}{}", if a.sure { "" } else { "≈ " }, a.text(&d)),
                    Err(command::Fail::Undefined) => "?".into(),
                    Err(e) => format!("{e:?}"),
                }
            }
            e => format!("{e:?}"),
        }
    }
    /// Answers that somebody has looked at. With WRITE, the file is written again, to look at what has changed.
    #[test]
    fn known() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/algebra/known.txt");
        let mut way = String::new();
        let (mut out, mut bad) = (String::new(), vec![]);
        for l in std::fs::read_to_string(path).unwrap().lines() {
            if let Some(w) = l.strip_prefix("## ") {
                way = w.into();
                out += &format!("{l}\n");
                continue;
            }
            let (src, old) = l.split_once("  →").unwrap_or((l, ""));
            if src.trim().is_empty() {
                out += "\n";
                continue;
            }
            let t = std::time::Instant::now();
            let new = answer(&way, src.trim());
            if t.elapsed().as_millis() > 300 {
                println!("{way} {src}: {:?}", t.elapsed());
            }
            if new != old.trim() {
                bad.push(format!("{way} {}  →  {new}   and not   {}", src.trim(), old.trim()));
            }
            out += &format!("{:30}  →  {new}\n", src.trim());
        }
        if std::env::var("WRITE").is_ok() {
            std::fs::write(path, out).unwrap();
        }
        assert!(bad.is_empty(), "{} are different:\n{}", bad.len(), bad.join("\n"));
    }

    /// A formula made by chance, like those of a school book
    pub(super) fn formula(c: &mut check::Chance, depth: u32, letters: bool) -> Expr {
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
    pub(super) fn seeds(n: u64) -> std::ops::Range<u64> {
        let env = |k: &str| std::env::var(k).ok().and_then(|s| s.parse().ok());
        let first = env("FIRST").unwrap_or(1);
        first..first + env("SEEDS").unwrap_or(n)
    }

    /// Everything the engine says about a side of a place is compared with proven values there: the sign, all values,
    /// above or below the limit, and that there is no value. It uses these claims to say that nothing was missed.
    #[test]
    fn random_sides() {
        use crate::formula::Tape;
        use crate::function::Fun;
        use crate::interval::I;
        use crate::limits::{Lim, Place, Point, Side, look_in};
        use crate::rational::Q;
        let d = Doc::new();
        let (mut bad, mut all, mut points) = (vec![], 0, 0);
        for i in seeds(400) {
            let mut c = check::Chance(i.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let depth = 1 + c.next(3) as u32;
            let mut e = formula(&mut c, depth, false);
            if i % 2 == 0 {
                // Like 6^(x − 5) − 1/3: far out, one part wins against all others, but not yet close to 0
                let bx = Box::new;
                let base = [Expr::Num(2.0 + c.next(9) as f64), Expr::E, Expr::Var(0)][c.next(3) as usize].clone();
                let k = Expr::Bin('-', bx(Expr::Bin('*', bx(Expr::Num(c.next(7) as f64 - 3.0)), bx(Expr::Var(0)))), bx(Expr::Num(c.next(10) as f64)));
                e = Expr::Bin(['-', '+', '*', '/'][c.next(4) as usize], bx(Expr::Bin('^', bx(base), bx(k))), bx(e));
            }
            let f = Fun::new(&e, &check::Nobody);
            let t: &Tape = &f.tape;
            let mut look = |at: Place, size: f64, tol: f64, to: &dyn Fn(f64) -> I| {
                let s: Side = look_in(t, at, size, tol);
                all += 1;
                if !s.sure || !(s.reach > 0.0 && s.reach.is_finite()) {
                    return;
                }
                for j in 0..24 {
                    // Close to the end of what is proven, and then closer and closer to the place
                    let step: f64 = if matches!(at, Place::Far(_)) { 1.7 } else { 0.6 };
                    let p = to(s.reach * step.powi(j) * if j == 0 { 1.0 } else { 0.9 + 0.05 * c.next(5) as f64 });
                    let j = t.jet(p, 1);
                    points += 1;
                    let mut wrong = |why: &str| bad.push(format!("{i} {}: {why} at {}, {:?}, {at:?}, {s:?}", crate::show::formula(&e, &d), p.mid(), j.c[0]));
                    if j.is_none() {
                        if s.sign != 0 || s.whole {
                            wrong("no value");
                            return;
                        }
                        continue;
                    }
                    if !j.def {
                        continue;
                    }
                    let v = j.c[0];
                    if s.lim == Lim::Undefined {
                        wrong("a value");
                    } else if s.sign != 0 && (v.sign() == -s.sign || v.lo == 0.0 && v.hi == 0.0) {
                        wrong("sign");
                    } else if s.whole && v.and(s.all).is_empty() {
                        wrong("not in the range");
                    } else if let Lim::At(l) = s.lim && s.whole && (s.rise != 0 && v.sub(l).sign() == -s.rise || s.flat && v.and(l).is_empty()) {
                        wrong("the other side of the limit");
                    } else {
                        continue;
                    }
                    return;
                }
            };
            for k in 0..4 {
                for tol in [f64::INFINITY, 1e-3] {
                    for dir in [-1, 1] {
                        let size = 0.5 * 0.0625f64.powi(k);
                        look(Place::Far(dir), size, tol, &|r| I::at(r * f64::from(dir)));
                        let q = Q::int(i128::from(k) - 1);
                        look(Place::Beside(Point::frac(q), dir), size, tol, &|r| q.interval().add(I::at(r * f64::from(dir))));
                    }
                }
            }
        }
        println!("{all} sides, {points} points");
        assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
    }
    /// Limits of formulas with letters are those of the same formulas with numbers. The answers for numbers are compared with
    /// the engine for graphs before they are given; it must never have another opinion.
    #[test]
    fn random_limits() {
        use crate::ops::Op;
        use check::{Verdict, with};
        use command::{Fail, answer};
        let d = Doc::new();
        let show = |e: &Expr| crate::show::formula(e, &d);
        let bx = Box::new;
        let (mut bad, mut count) = (vec![], [0; 6]);
        for i in seeds(400) {
            let mut c = check::Chance(i.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let letters = i % 3 == 0;
            let depth = 1 + c.next(3) as u32;
            let mut f = formula(&mut c, depth, letters);
            if c.next(2) == 0 {
                let depth = 1 + c.next(2) as u32;
                let g = formula(&mut c, depth, letters);
                f = Expr::Bin(['-', '/', '*', '/'][c.next(4) as usize], bx(f), bx(g));
            }
            let place = [Expr::Num(0.0), Expr::Num(1.0), Expr::Num(-1.0), Expr::Num(2.0), Expr::Num(f64::INFINITY), Expr::Num(f64::NEG_INFINITY), Expr::Pi,
                Expr::Bin('/', bx(Expr::Num(1.0)), bx(Expr::Num(2.0)))][c.next(8) as usize].clone();
            let op = if place.infinite().is_some() { Op::Limit } else { [Op::LimitAbove, Op::LimitBelow, Op::Limit][c.next(3) as usize] };
            let to: Vec<limit::To> = match place.infinite() {
                Some(s) => vec![limit::To::Far(s)],
                None => [-1, 1].into_iter().filter(|s| op == Op::Limit || (op == Op::LimitAbove) == (*s > 0)).map(|s| limit::To::Beside(place.clone(), s)).collect(),
            };
            let find = |f: &Expr| answer(op, &[f.clone(), Expr::Var(0), place.clone()], &d);
            let r = find(&f);
            let text = |r: &Result<command::Answer, Fail>| r.as_ref().map_or_else(|e| format!("{e:?}"), |a| format!("{}{}", if a.sure { "" } else { "≈ " }, show(&a.e)));
            if std::env::var("LIST").is_ok() {
                println!("{i} {op:?} {} at {}: {}", show(&f), show(&place), text(&r));
            }
            count[match &r {
                Ok(a) if a.sure => 0,
                Ok(_) => 1,
                Err(Fail::Undefined) => 2,
                Err(Fail::Hard) => 3,
                Err(_) => 4,
            }] += 1;
            if matches!(r, Err(Fail::Mistake)) {
                bad.push(format!("{i} {op:?} {} at {}", show(&f), show(&place)));
            }
            let names = check::letters(&f).into_iter().filter(|l| matches!(l, Expr::Letter(_))).collect::<Vec<_>>();
            for _ in 0..if names.is_empty() { 0 } else { 3 } {
                let put = names.iter().map(|_| Expr::Num(1.0 + c.next(9) as f64)).collect::<Vec<_>>();
                let put_in = |e: &Expr| names.iter().zip(&put).fold(e.clone(), |e, (n, v)| with(&e, n, v));
                let one = find(&put_in(&f));
                // −b/(b − 1) says nothing about b = 1.
                let nothing = |e: &Expr| e.infinite().is_none() && limit::number(&put_in(e)).is_none();
                let same = match (&r, &one) {
                    (Ok(a), _) if nothing(&a.e) => true,
                    // arcsin(a)·x says nothing about a = 2.
                    (Ok(_), Err(Fail::Undefined)) if to.iter().any(|to| limit::seen(&put_in(&f), to).is_some_and(|s| s.sure && s.lim == crate::limits::Lim::Undefined)) => true,
                    (Ok(a), Ok(b)) => match (a.e.infinite(), b.e.infinite()) {
                        // A number that was only measured has no exact value to compare.
                        (None, None) if matches!(b.e, Expr::Num(_) | Expr::Near(_)) => limit::number(&put_in(&a.e)).zip(limit::number(&b.e)).is_some_and(|(a, b)| (a.mid() - b.mid()).abs() <= 1e-9 * (1.0 + b.mag())),
                        (None, None) => command::alike(&put_in(&a.e), &b.e) != Verdict::Other,
                        (a, b) => a == b,
                    },
                    (Ok(_), Err(Fail::Undefined)) | (Err(Fail::Undefined), Ok(_)) => false,
                    _ => true,
                };
                count[5] += 1;
                if !same {
                    bad.push(format!("{i} {op:?} {} at {}: {}, but {} for {}", show(&f), show(&place), text(&r), text(&one), put.iter().map(show).collect::<Vec<_>>().join(", ")));
                }
            }
        }
        println!("{} proven, {} not, {} without a limit, {} not found, {} other; {} compared", count[0], count[1], count[2], count[3], count[4], count[5]);
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// 0⁰ is 1 as a number, but (x − x)^(x − x) has no value for the engine. The commands refuse such a formula.
    pub(super) fn is_empty(e: &Expr) -> bool {
        let mut empty = false;
        check::change(e, &mut |e| {
            empty |= matches!(e, Expr::Bin('^', a, b) if !check::letters(b).is_empty() && alone(|| read::Reader::default().read(a).is_some_and(|u| u.is_zero())));
            None
        });
        empty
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
            if is_empty(&e) {
                continue;
            }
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
                match if way == 3 { compare(&e, 1, &r, &x, &[]) } else { command::alike(&e, &r) } {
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

    /// Roots of waves: quadratic formulas of sin and cos, many of them squares
    #[test]
    fn random_waves() {
        rewritten(120, |c| {
            let x = ["x", "x", "2x", "x/2", "3x", "(x+1)"][c.next(6) as usize];
            let n = |c: &mut check::Chance| [0, 1, 1, -1, 2, -1, 3, 4, -2][c.next(9) as usize];
            let (a, b, k) = (n(c), n(c), 1 + c.next(4));
            let inside = match c.next(8) {
                0 => format!("{a} sin({x})^2 + {b} cos({x})^2 + {k}"),
                1 => format!("({a} sin({x}) + {b} cos({x}))^2 + {} + {} sin({x})^2 + {} cos({x})^2", -b, b, b),
                2 => format!("{k} + {a} cos({x})"),
                3 => format!("{k} + {a} sin(2{x})"),
                4 => format!("{k} + {b} tan({x})^2"),
                5 => format!("{} + {} sin({x}) cos({x})", a * a + b * b, 2 * a * b),
                6 => format!("(1 + {a} sin({x}))^2 - {b} cos({x})^2"),
                _ => format!("{k} cosh({x})^2 + {a} sinh({x})^2 + {b}"),
            };
            let part = |c: &mut check::Chance| ["sin(x)", "1+cos(x)", "1-cos(x)", "sin(2x)", "1+cos(2x)", "1-cos(2x)", "sin(x)+sin(2x)", "1+cos(x)+cos(2x)", "sin(x)^2", "cos(x)-sin(x)", "1+sin(2x)", "tan(x)+1",
                "1+tan(x)^2", "cos(2x)", "1-sin(2x)", "1-2sin(x)^2", "sin(3x)", "cos(x)+cos(3x)", "1-cos(2x)+sin(2x)", "sin(x)-cos(x)+1", "e^(sin(x)^2)", "sin(x/2)"][c.next(22) as usize];
            match c.next(9) {
                0 => format!("sqrt({inside})"),
                1 => format!("cos({x})/sqrt({inside})"),
                2 => format!("cbrt({inside}) + sin(x)"),
                3 => format!("sqrt({inside}) - cos(x/2)"),
                4 => format!("ln(({})/({}))", part(c), part(c)),
                5 => format!("({})/({}) + ({})/({})", part(c), part(c), part(c), part(c)),
                6 => format!("({}) ({})/({})", part(c), part(c), part(c)),
                _ => format!("({})/({})", part(c), part(c)),
            }
        });
    }
    /// Roots of the same letter: √x·∛x/x, (√x − 1)/(⁴√x − 1)
    #[test]
    fn random_roots() {
        rewritten(120, |c| {
            let x = [("x", "x+1"), ("x", "a"), ("x", "x"), ("(2x-1)", "x"), ("(1-x)", "(1-x)"), ("(1/x)", "x")][c.next(6) as usize];
            let root = |c: &mut check::Chance| {
                let x = if c.next(3) == 0 { x.1 } else { x.0 };
                match c.next(7) {
                    0 | 1 => format!("sqrt({x})"),
                    2 => format!("cbrt({x})"),
                    3 => format!("root({}, {x})", 3 + c.next(4)),
                    4 => format!("root({}, ({x})^{})", 2 + c.next(5), 2 + c.next(3)),
                    5 => format!("({x})^({}/{})", 1 + c.next(5), 2 + c.next(5)),
                    _ => format!("sqrt({}({x}))", ["", "sqrt", "cbrt", "2"][c.next(4) as usize]),
                }
            };
            let sum = |c: &mut check::Chance| match c.next(5) {
                0 => format!("({} + {})", root(c), root(c)),
                1 => format!("({} - {})", root(c), 1 + c.next(3)),
                2 => format!("({} + {})", x.0, 1 + c.next(3)),
                3 => format!("({} - 1)", x.0),
                _ => format!("({} - {} + 1)", root(c), root(c)),
            };
            match c.next(8) {
                0 => format!("{} {}/{}", root(c), root(c), x.0),
                1 => format!("{} {}/({} {})", root(c), root(c), root(c), root(c)),
                2 => format!("{} {} {}", root(c), root(c), root(c)),
                3 => format!("({}/{})^({}/{})", root(c), root(c), 1 + c.next(3), 2 + c.next(3)),
                4 => format!("{}/{}", sum(c), root(c)),
                5 => format!("{} {}", sum(c), root(c)),
                _ => format!("{}/{}", sum(c), sum(c)),
            }
        });
    }
    /// Functions with pieces inside of others, and in their conditions
    #[test]
    fn random_pieces() {
        fn body(c: &mut check::Chance, x: &str) -> String {
            let n = c.next(4);
            match c.next(9) {
                0 => format!("({x})"),
                1 => format!("abs({x} - {n})"),
                2 => format!("({x})^2 - {n}"),
                3 => format!("sqrt({x} + {n})"),
                4 => format!("1/({x} - {n})"),
                5 => format!("ln({x} + {n})"),
                6 => format!("abs({x})/({x})"),
                7 => format!("(({x})^2 - {n}^2)/({x} - {n})"),
                _ => format!("{n}"),
            }
        }
        fn range(c: &mut check::Chance, x: &str) -> String {
            let n = c.next(7) as i64 - 3;
            match c.next(8) {
                0 => format!("{x} > {n}"),
                1 => format!("{x} < {n}"),
                2 => format!("{x} >= {n}"),
                3 => format!("{n} <= {x} < {}", n + 1 + c.next(3) as i64),
                4 => format!("({x})^2 > {}", n + 3),
                5 => format!("{x} != {n}"),
                6 => format!("({x})^3 <= {n}"),
                _ => format!("abs({x}) > {}", n + 3),
            }
        }
        fn pieces(c: &mut check::Chance, x: &str, depth: u32) -> String {
            let part = |c: &mut check::Chance| if depth > 0 && c.next(3) == 0 { pieces(c, x, depth - 1) } else { body(c, x) };
            let a = format!("{}, {}", range(c, x), part(c));
            match c.next(4) {
                0 => format!("If({a})"),
                1 => format!("If({a}, {}, {})", range(c, x), part(c)),
                2 => format!("If({a}, {}, {}, {})", range(c, x), part(c), part(c)),
                _ => format!("If({a}, {})", part(c)),
            }
        }
        rewritten(150, |c| match c.next(3) {
            0 => pieces(c, "x", 2),
            // One in the place of the letter of another
            1 => {
                let inner = pieces(c, "x", 0);
                pieces(c, &inner, 0)
            }
            _ => format!("{} {} {}", pieces(c, "x", 1), ["+", "-", "*"][c.next(3) as usize], pieces(c, "x", 0)),
        });
    }
    /// All four ways to write something, compared with the original
    fn rewritten(n: u64, make: impl Fn(&mut check::Chance) -> String) {
        use check::{Verdict, compare};
        use simplify::{Way, rewrite};
        let d = Doc::new();
        let show = |e: &Expr| crate::show::formula(e, &d);
        let (mut bad, mut open, mut all, mut without) = (vec![], 0, 0, 0);
        for i in seeds(n) {
            let s = make(&mut check::Chance(i.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1));
            let Ok((_, Stmt::Expr(Expr::Cmd(_, _, v)) | Stmt::Function(_, Expr::Cmd(_, _, v)))) = parse(&format!("Simplify({s})"), &d) else { panic!("{s}") };
            let e = &v[0];
            for way in 0..4 {
                all += 1;
                let r = alone(|| {
                    let kind = [Way::Simple, Way::Expand, Way::Factor, Way::Simple][way];
                    let r = if way == 3 { derive::derivative(e, &Expr::Var(0), 1) } else { rewrite(e, kind) };
                    // Without any place where it has a value, there is nothing to compare.
                    simplify::flat(&r?, &|e| rewrite(e, kind)).or(Some(Expr::Num(f64::NAN)))
                });
                let Some(r) = r else { continue };
                without += u32::from(way == 0 && !show(&r).contains(['√', '∛']));
                if std::env::var("NONE").is_ok() {
                    println!("{i} {way}: {}   →   {}", show(e), show(&r));
                }
                match compare(e, u8::from(way == 3), &r, &Expr::Var(0), &[]) {
                    Verdict::Same => {}
                    Verdict::Unknown => open += 1,
                    Verdict::Gap if way == 3 => {}
                    v => bad.push(format!("{i} {way} {v:?}: {}   →   {}", show(e), show(&r))),
                }
            }
        }
        println!("{all} answers, {open} not compared, {without} simplified without a root");
        assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
    }

    fn some(e: &Expr, is: impl Fn(&Expr) -> bool) -> bool {
        let mut found = false;
        check::change(e, &mut |e| {
            found |= is(e);
            None
        });
        found
    }
    /// 0⁰ is 1 only for whole numbers in the exponent, not for letters.
    fn power_of_zero(e: &Expr) -> bool {
        some(e, |e| matches!(e, Expr::Bin('^', b, _) if b.eval(&check::Nobody).number() == Some(0.0)))
    }

    /// Antiderivatives of formulas, and of derivatives, which surely have one
    #[test]
    fn random_integrals() {
        use check::Verdict;
        let d = Doc::new();
        let show = |e: &Expr| crate::show::formula(e, &d);
        let (mut bad, mut none, mut open) = (vec![], [0; 2], 0);
        let x = Expr::Var(0);
        let mut all = [0; 2];
        for i in seeds(300) {
            let mut c = check::Chance(i.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let depth = 1 + c.next(3) as u32;
            let e = formula(&mut c, depth, i % 6 == 0);
            // With letters in the exponent, the base must not be negative, even in x^(a/a). But 3/3 is 1 for the engine.
            let number = |n: &Expr| alone(|| read::Reader::default().read(n)?.as_rat()).is_some();
            if some(&e, |e| matches!(e, Expr::Bin('^', _, n) if !check::letters(n).is_empty() && number(n))) {
                continue;
            }
            for way in 0..2 {
                let e = if way == 0 { Some(e.clone()) } else { alone(|| derive::derivative(&e, &x, 1)) };
                // Without conditions behind it
                let Some(e) = e.filter(|e| !matches!(e, Expr::Cmd(..))) else { continue };
                let t = std::time::Instant::now();
                let r = alone(|| integrate::antiderivative(&e, &x));
                let ms = t.elapsed().as_millis();
                if ms > 400 && std::env::var("SLOW").is_ok() {
                    println!("{i} {way}: {} {ms} ms {}", show(&e), r.is_some());
                }
                all[way] += 1;
                if std::env::var("NONE").is_ok() {
                    println!("{i} {way}: {}   →   {}", show(&e), r.as_ref().map_or("?".into(), show));
                }
                let Some(r) = r else {
                    none[way] += 1;
                    continue;
                };
                match check::primitive(&r, &e, &x) {
                    Verdict::Same => {}
                    Verdict::Unknown => open += 1,
                    _ => bad.push(format!("{i} {way}: {}   →   {}", show(&e), show(&r))),
                }
            }
        }
        println!("{all:?} integrals, {none:?} not found, {open} not compared");
        assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
    }

    #[test]
    fn random_equations() {
        let d = Doc::new();
        let show = |e: &Expr| crate::show::formula(e, &d);
        let (mut bad, mut hard, mut range, mut within, mut all) = (vec![], 0, 0, 0, 0);
        for i in seeds(300) {
            let mut c = check::Chance(i.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let depth = 1 + c.next(3) as u32;
            let l = formula(&mut c, depth, false);
            let right = [0, 0, 1, 2][c.next(4) as usize];
            let r = formula(&mut c, right, false);
            let op = ['≡', '≡', '≡', '<', '≥', '≤', '>', '≠'][c.next(8) as usize];
            let e = Expr::Bin(op, Box::new(l), Box::new(r));
            if !e.has_vars() || is_empty(&e) {
                continue;
            }
            if std::env::var("TRACE").is_ok() {
                println!("{i}: {}", show(&e));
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
                Ok(s) => {
                    if let Some(why) = differs(&e, &s, -9.0, 9.0) {
                        bad.push(format!("{i}: {}   →   {}   {why}", show(&e), show(&s.e)));
                    }
                }
                Err(solve::Why::Hard) => hard += 1,
                Err(solve::Why::Range) => range += 1,
                Err(solve::Why::Mistake) => bad.push(format!("{i}: {}", show(&e))),
            }
            // The same in a range
            let (a, b) = (c.next(9) as f64 - 6.0, c.next(9) as f64);
            let v = vec![e.clone(), Expr::Tuple(vec![Expr::Num(a), Expr::Num(b)])];
            match command::recall(crate::ops::Op::Solve, v) {
                Ok(s) => {
                    let e = Expr::Bin('∧', Box::new(e), Box::new(Expr::Bin('∧', Box::new(Expr::Bin('≤', Box::new(Expr::Num(a.min(b))), Box::new(Expr::Var(0)))), Box::new(Expr::Bin('≤', Box::new(Expr::Var(0)), Box::new(Expr::Num(a.max(b))))))));
                    if let Some(why) = differs(&e, &solve::Solved { e: s.e.clone(), k: s.k }, a.min(b) - 1.0, a.max(b) + 1.0) {
                        bad.push(format!("{i}: {}   →   {}   {why}", show(&e), show(&s.e)));
                    }
                }
                Err(command::Fail::Mistake) => bad.push(format!("{i}: {} from {a} to {b}", show(&e))),
                Err(_) => within += 1,
            }
        }
        println!("{all} equations, {hard} too hard, {range} without end, {within} too hard in a range");
        assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
    }

    /// Graphs and their tangents at special places: eˣ ≥ e x, sin(x) = 1/2 + √3/2 (x − π/6). They touch there, and numbers
    /// alone cannot tell whether they do.
    #[test]
    fn tangents() {
        let d = Doc::new();
        let read = |s: &str| match parse(s, &d) {
            Ok((_, Stmt::Expr(e) | Stmt::Function(_, e))) => e,
            e => panic!("{s}: {e:?}"),
        };
        let (mut bad, mut hard, mut all) = (vec![], 0, 0);
        for (f, places) in [
            ("e^x", ["0", "1", "-1", "ln(2)", "1/2"]),
            ("ln(x)", ["1", "e", "2", "e^2", "1/2"]),
            ("sin(x)", ["0", "pi", "pi/2", "pi/6", "-pi/4"]),
            ("cos(x)", ["0", "pi", "pi/2", "pi/3", "2pi/3"]),
            ("sqrt(x)", ["1", "4", "2", "1/4", "3"]),
            ("x e^x", ["-1", "0", "-2", "1", "1/2"]),
            ("ln(x)/x", ["1", "e", "e^2", "sqrt(e)", "2"]),
            ("arctan(x)", ["0", "1", "sqrt(3)", "-1", "2"]),
            ("2^x", ["0", "1", "3", "-1", "1/2"]),
            ("x^4 - x", ["0", "1", "sqrt(2)", "-1/2", "3"]),
            ("1/x", ["1", "-3", "sqrt(2)", "1/2", "e"]),
            ("x ln(x)", ["1", "e", "1/e", "2", "1/2"]),
        ] {
            let (f, x) = (read(f), Expr::Var(0));
            let slope = alone(|| derive::derivative(&f, &x, 1)).unwrap();
            for p in places {
                let p = read(p);
                let at = |e: &Expr| Box::new(check::with(e, &x, &p));
                let line = Expr::Bin('+', at(&f), Box::new(Expr::Bin('*', at(&slope), Box::new(Expr::Bin('-', Box::new(x.clone()), Box::new(p.clone()))))));
                for op in ['≡', '<', '≥', '≠'] {
                    all += 1;
                    let e = Expr::Bin(op, Box::new(f.clone()), Box::new(line.clone()));
                    let show = |e: &Expr| crate::show::formula(e, &d);
                    match command::recall(crate::ops::Op::Solve, vec![e.clone(), Expr::Tuple(vec![Expr::Num(-5.0), Expr::Num(9.0)])]) {
                        Ok(s) => {
                            let range = Expr::Bin('∧', Box::new(Expr::Bin('≤', Box::new(Expr::Num(-5.0)), Box::new(x.clone()))), Box::new(Expr::Bin('≤', Box::new(x.clone()), Box::new(Expr::Num(9.0)))));
                            let e = Expr::Bin('∧', Box::new(e), Box::new(range));
                            if let Some(why) = differs(&e, &solve::Solved { e: s.e.clone(), k: s.k }, -6.0, 10.0) {
                                bad.push(format!("{}   →   {}   {why}", show(&e), show(&s.e)));
                            }
                        }
                        Err(command::Fail::Mistake) => bad.push(show(&e)),
                        Err(_) => {
                            hard += 1;
                            if std::env::var("NONE").is_ok() {
                                println!("{}", show(&e));
                            }
                        }
                    }
                }
            }
        }
        println!("{all} equations and inequalities, {hard} too hard");
        assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
        assert!(hard <= 8, "{hard} not solved");
    }
    /// Truth of a condition at a place as plain numbers say it. None if it is too close to tell, or if there is no value,
    /// but x is not `small`, because numbers can become too large.
    fn plainly(e: &Expr, small: bool) -> Option<bool> {
        let v = |e: &Expr| e.eval(&check::Nobody).number();
        match e {
            Expr::Bin('∧', a, b) => match (plainly(a, small), plainly(b, small)) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            },
            Expr::Bin('∨', a, b) => match (plainly(a, small), plainly(b, small)) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            },
            Expr::Bool(b) => Some(*b),
            Expr::Bin(o, a, b) => {
                let (Some(a), Some(b)) = (v(a), v(b)) else { return small.then_some(false) };
                if (a - b).abs() <= 1e-6 * (1.0 + a.abs() + b.abs()) {
                    return None;
                }
                Some(match o {
                    '<' | '≤' => a < b,
                    '>' | '≥' => a > b,
                    '≠' => true,
                    _ => false,
                })
            }
            _ => None,
        }
    }
    /// Compares solutions with what plain numbers say, without any part of the program that has found them.
    fn differs(e: &Expr, s: &solve::Solved, from: f64, to: f64) -> Option<String> {
        let x = Expr::Var(0);
        let at = |e: &Expr, v: f64| check::with(e, &x, &Expr::Near(v));
        let k = s.k.clone();
        let among = |v: f64, most: i32| {
            let e = at(&s.e, v);
            let Some(k) = &k else { return plainly(&e, v.abs() < 1.5) };
            let all: Vec<_> = (-most..=most).map(|n| plainly(&check::with(&e, k, &Expr::Num(f64::from(n))), true)).collect();
            if all.contains(&Some(true)) { Some(true) } else if all.contains(&None) { None } else { Some(false) }
        };
        let said = |v| among(v, 60);
        // tan(2e^π x) = 1/4 has more solutions than those.
        let surely = |v, b| k.is_none() || among(v, 1000) == Some(b);
        let (mut leaves, mut zeros) = (vec![], vec![]);
        // −4.0000000015 is close to −4, but not in −4 ≤ x.
        let (mut least, mut most) = (from, to);
        check::change(e, &mut |e| {
            match e {
                Expr::Bin('≤', a, b) if **b == x => least = a.eval(&check::Nobody).number().map_or(least, |a| least.max(a)),
                Expr::Bin('≤', a, b) if **a == x => most = b.eval(&check::Nobody).number().map_or(most, |b| most.min(b)),
                _ => {}
            }
            if let Expr::Bin(o @ ('≡' | '≠' | '<' | '>' | '≤' | '≥'), l, r) = e {
                let f = Expr::Bin('-', l.clone(), r.clone());
                if *o == '≡' {
                    zeros.push(f.clone());
                }
                leaves.push(f);
            }
            None
        });
        let value = |f: &Expr, v: f64| at(f, v).eval(&check::Nobody).number();
        // Has everything a value here for sure, and one that plain numbers can hold?
        let seen = |leaves: &[Expr], v: f64| leaves.iter().all(|f| {
            use crate::function::with_doubt;
            let (y, doubt) = with_doubt(|| crate::function::Fun::new(f, &check::Nobody).on(crate::limits::Point::at(v), 0));
            // sinh(5/x) · 0 is 0 for x = 0.001, but not for plain numbers.
            y.is_some_and(|y| y.1 && y.0.mag() < 1e300) && !doubt && value(f, v).is_some() || y.is_none() && !doubt && value(f, v).is_none()
        });
        let n = 700;
        let place = |i: usize| from + (to - from) * (i as f64 + 0.37) / n as f64;
        for i in 0..n {
            let v = place(i);
            if let (Some(a), Some(b)) = (plainly(&at(e, v), v.abs() < 1.5), said(v))
                && a != b
                // Plain numbers can become too large, and 1/(1/0) is no 0. So this one is asked, too.
                && seen(&leaves, v)
                && surely(v, b)
            {
                return Some(format!("{b} at {v}"));
            }
            for f in &zeros {
                let (mut a, mut b) = (v, place(i + 1));
                let (Some(p), Some(q)) = (value(f, a), value(f, b)) else { continue };
                if p * q >= 0.0 {
                    continue;
                }
                for _ in 0..60 {
                    let m = 0.5 * (a + b);
                    match value(f, m) {
                        Some(w) if w * p > 0.0 => a = m,
                        Some(_) => b = m,
                        None => break,
                    }
                }
                // A zero and not a jump
                let near = |v| value(f, v).is_some_and(|w| w.abs() < 1e-8 * (1.0 + p.abs().min(q.abs())));
                // x/x · x has no value at 0.
                let there = (a * 720.0).round() / 720.0;
                let empty = |v: f64| crate::function::with_doubt(|| crate::function::Fun::new(f, &check::Nobody).on(crate::limits::Point::at(v), 0)) == (None, false);
                let hole = (there - a).abs() < 1e-3 && empty(there) || empty(a);
                // cosh(x³)^(x² + 2x) = 1: plain numbers do not see the difference between 0 and −0.0048.
                let step = std::f64::consts::PI / 24.0;
                let flat = |there: f64| (there - a).abs() < 0.02 && said(there) == Some(true) && value(f, there).is_some_and(|w| w.abs() < 1e-15);
                // And x − sin(x) is 0 for them up to 10⁻⁵, so that a solution right beside it is the one.
                let mut beside = false;
                check::change(&s.e, &mut |e| {
                    if let Expr::Bin('≡', x, n) = e && **x == Expr::Var(0) && value(f, a).is_some_and(|w| w.abs() < 1e-15) {
                        // The same for 3/5 + x⁵ = 3/5: no number of the machine between both is a value other than 0.
                        let level = |n: f64| (0..=20).all(|k| value(f, n + (a - n) * f64::from(k) / 20.0).is_some_and(|w| w.abs() < 1e-15));
                        beside |= n.eval(&check::Nobody).number().is_some_and(|n| (n - a).abs() < if level(n) { 0.01 } else { 2e-5 });
                    }
                    None
                });
                // cot(x) (x − x) has no value at π, but at the number of the machine beside it, like (x + 2/3)/(x + 2/3)⁻¹ at −2/3. 1/cot(x) − x has none at 0, and
                // is far too small beside it.
                let tiny = value(f, a).is_some_and(|w| w.abs() < 1e-15);
                let hole = hole || [(Expr::Pi, step), (Expr::E, std::f64::consts::E / 24.0), (Expr::Num(1.0), 1.0 / 24.0)].into_iter().any(|(unit, step)| {
                    let n = (a / step).round();
                    let c = Expr::Bin('/', Box::new(Expr::Bin('*', Box::new(Expr::Num(n)), Box::new(unit))), Box::new(Expr::Num(24.0)));
                    (n * step - a).abs() < if tiny { 0.02 } else { 1e-9 } && matches!(command::recall(crate::ops::Op::Simplify, vec![check::with(f, &Expr::Var(0), &c)]), Err(command::Fail::Undefined))
                });
                // e^(e/x) arcsin(x³) has no value at 0, and just before that it is −10⁻²⁴⁵.
                let twelfth = (a * 12.0).round() / 12.0;
                let hole = hole || (twelfth - a).abs() < 0.02 && empty(twelfth) && value(f, a).is_some_and(|w| w.abs() < 1e-200);
                let hole = hole || beside || flat(there) || flat((a / step).round() * step);
                let outside = a < least - 1e-13 * (1.0 + least.abs()) || a > most + 1e-13 * (1.0 + most.abs());
                if !hole && !outside && near(a) && near(b) && plainly(&at(e, a), true) != Some(false) && said(a) == Some(false) && surely(a, false) {
                    return Some(format!("{a} is missing"));
                }
            }
        }
        None
    }

    /// Equations with letters: where the conditions hold, no solution may be missing.
    #[test]
    fn random_letters() {
        let d = Doc::new();
        let show = |e: &Expr| crate::show::formula(e, &d);
        let x = Expr::Var(0);
        let names = [x.clone(), Expr::Letter("a".into()), Expr::Letter("b".into())];
        let (mut bad, mut hard, mut all, mut open) = (vec![], 0, 0, 0);
        for i in seeds(400) {
            let mut c = check::Chance(i.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let depth = 2 + c.next(2) as u32;
            let roots = i % 4 == 0;
            let e = if roots { with_roots(&mut c) } else { formula(&mut c, depth, false) };
            // Some of the numbers and of the x become letters.
            let e = check::change(&e, &mut |e| match e {
                _ if roots => None,
                Expr::Var(0) | Expr::Num(_) => match c.next(5) {
                    0 => Some(names[1].clone()),
                    1 => Some(names[2].clone()),
                    _ => None,
                },
                _ => None,
            });
            let l = check::letters(&e);
            if !l.contains(&x) || l.len() < 2 {
                continue;
            }
            let at: Vec<Expr> = names.iter().map(|_| {
                let v = Expr::Num(if i % 2 == 1 && c.next(4) == 0 { 0.0 } else { c.next(9) as f64 - 4.0 });
                if c.next(3) == 0 { Expr::Bin('/', Box::new(v), Box::new(Expr::Num(2.0 + c.next(2) as f64))) } else { v }
            }).collect();
            let put = |e: &Expr| names.iter().zip(&at).fold(e.clone(), |e, (n, v)| check::with(&e, n, v));
            let Some(r) = alone(|| simplify::rewrite(&put(&e), simplify::Way::Simple)).filter(|_| !power_of_zero(&put(&e))) else { continue };
            // √(b x² + a x) = a: letters on the right side as well, if one of these has the value there
            let r = if i % 2 == 1 {
                let sides = ["a", "b", "2a", "-b", "a b", "a^2", "a + b", "abs(a)", "b/a", "a - b", "sqrt(a)", "b^2 + 1"];
                let first = c.next(sides.len() as u64) as usize;
                let fits = |s: &Expr| alone(|| simplify::rewrite(&put(s), simplify::Way::Simple)).is_some_and(|v| v == r);
                (0..sides.len()).filter_map(|j| match parse(sides[(first + j) % sides.len()], &d) { Ok((_, Stmt::Expr(e))) => Some(e), _ => None }).find(fits).unwrap_or(r)
            } else {
                r
            };
            let e = Expr::Bin('≡', Box::new(e), Box::new(r));
            // aˣ is looked at only for a > 0.
            let mut powers = false;
            check::change(&e, &mut |e| {
                powers |= matches!(e, Expr::Bin('^', _, n) if !check::letters(n).is_empty());
                None
            });
            all += 1;
            let line = format!("{i}: {} at {}", show(&e), at.iter().map(&show).collect::<Vec<_>>().join(", "));
            if std::env::var("TRACE").is_ok() {
                println!("{line}");
            }
            let t = std::time::Instant::now();
            let s = alone(|| solve::solve(&e, &x));
            let ms = t.elapsed().as_millis();
            if ms > 400 && std::env::var("SLOW").is_ok() {
                println!("{line} {ms} ms {}", s.is_ok());
            }
            if std::env::var("NONE").is_ok() {
                println!("{line}   →   {}", match &s { Ok(s) => show(&s.e), Err(w) => format!("{w:?}") });
            }
            match s {
                Ok(s) => {
                    let (conds, e) = match &s.e {
                        Expr::Cmd(_, _, v) => (Some(put(&v[0])), &v[1]),
                        e => (None, e),
                    };
                    if let Some(c) = conds.filter(|c| !is_met(c)) {
                        open += 1;
                        // For a = 0, nothing has to be said. But if a ≥ 0 is said, there must be no solution for a < 0.
                        if !powers && !is_open(&c) {
                            bad.push(format!("{line}   →   {}, but there is a solution", show(&s.e)));
                        }
                        continue;
                    }
                    let k = s.k.unwrap_or(Expr::Letter("none".into()));
                    if !(-300..=300).any(|n| is_met(&check::with(&put(e), &k, &Expr::Num(f64::from(n))))) && !is_open(&put(e)) {
                        bad.push(format!("{line}   →   {}", show(&s.e)));
                    }
                }
                Err(solve::Why::Mistake) => bad.push(line),
                Err(_) => hard += 1,
            }
        }
        println!("{all} equations with letters, {hard} too hard, {open} not covered by the conditions");
        assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
    }

    /// Two equations with a solution that is known before
    #[test]
    fn random_systems() {
        let d = Doc::new();
        let show = |e: &Expr| crate::show::formula(e, &d);
        let (x, y) = (Expr::Var(0), Expr::Var(1));
        let a = Expr::Letter("a".into());
        let (mut bad, mut hard, mut all, mut open) = (vec![], 0, 0, 0);
        for i in seeds(300) {
            let mut c = check::Chance(i.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let number = |c: &mut check::Chance| {
                let v = Expr::Num(c.next(9) as f64 - 4.0);
                if c.next(4) == 0 { Expr::Bin('/', Box::new(v), Box::new(Expr::Num(2.0 + c.next(2) as f64))) } else { v }
            };
            let at = [number(&mut c), number(&mut c), number(&mut c)];
            let lettered = c.next(2) == 0;
            let put = |e: &Expr| check::with(&check::with(&check::with(e, &x, &at[0]), &y, &at[1]), &a, &at[2]);
            let one = |c: &mut check::Chance| {
                let depth = 1 + c.next(2) as u32;
                let e = formula(c, depth, false);
                // Some of the x become y.
                let e = check::change(&e, &mut |e| (*e == x).then(|| if c.next(2) == 0 { x.clone() } else { y.clone() }));
                let e = match c.next(3) {
                    0 => Expr::Bin('+', Box::new(e), Box::new(if c.next(2) == 0 { x.clone() } else { y.clone() })),
                    _ => e,
                };
                let e = check::change(&e, &mut |e| (lettered && matches!(e, Expr::Num(_)) && c.next(4) == 0).then(|| a.clone()));
                let r = alone(|| simplify::rewrite(&put(&e), simplify::Way::Simple)).filter(|_| !power_of_zero(&put(&e)))?;
                Some(Expr::Bin('≡', Box::new(e), Box::new(r)))
            };
            let (Some(l), Some(r)) = (one(&mut c), one(&mut c)) else { continue };
            let (la, lb) = (check::letters(&l), check::letters(&r));
            if ![&x, &y].iter().all(|v| la.contains(v) || lb.contains(v)) {
                continue;
            }
            all += 1;
            let line = format!("{i}: {} & {} at {}, {}, {}", show(&l), show(&r), show(&at[0]), show(&at[1]), show(&at[2]));
            if std::env::var("TRACE").is_ok() {
                println!("{line}");
            }
            let t = std::time::Instant::now();
            let s = alone(|| system::system(&[l, r], &[x.clone(), y.clone()]));
            let ms = t.elapsed().as_millis();
            if ms > 400 && std::env::var("SLOW").is_ok() {
                println!("{line} {ms} ms {}", s.is_ok());
            }
            if std::env::var("NONE").is_ok() {
                println!("{line}   →   {}", match &s { Ok(s) => show(&s.e), Err(w) => format!("{w:?}") });
            }
            match s {
                Ok(s) => {
                    // Is the known solution one of them?
                    fn covered(c: &Expr, x: &[Expr], put: &dyn Fn(&Expr) -> Expr) -> bool {
                        match c {
                            Expr::Bin('∧', a, b) => covered(a, x, put) && covered(b, x, put),
                            c => check::letters(c).iter().any(|l| x.contains(l)) || is_met(&put(c)),
                        }
                    }
                    if let Expr::Cmd(_, _, v) = &s.e && !covered(&v[0], &[x.clone(), y.clone()], &put) {
                        open += 1;
                    } else if !is_met(&put(&s.e)) {
                        bad.push(format!("{line}   →   {}", show(&s.e)));
                    }
                }
                Err(solve::Why::Mistake) => bad.push(line),
                Err(_) => hard += 1,
            }
        }
        println!("{all} systems, {hard} too hard, {open} not covered by the conditions");
        assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
    }
    /// Does one of the conditions leave this place out, like a ≠ 0 for a = 0, or −1 ≤ a < 0 ∨ a > 0?
    fn is_open(e: &Expr) -> bool {
        match e {
            Expr::Bin('∧' | '∨', a, b) => is_open(a) || is_open(b),
            Expr::Bin('≠' | '<' | '>', a, b) => match (a.eval(&check::Nobody).number(), b.eval(&check::Nobody).number()) {
                (Some(a), Some(b)) => (a - b).abs() < 1e-9 * (1.0 + a.abs()),
                _ => true,
            },
            _ => false,
        }
    }
    /// The unknown inside and outside of a root
    fn with_roots(c: &mut check::Chance) -> Expr {
        let p = |c: &mut check::Chance| ["a", "b", "1", "2", "3", "(a+1)", "(a-b)", "a b", "a^2", "(-a)", "1", "b/2"][c.next(12) as usize];
        let line = |c: &mut check::Chance| match c.next(5) {
            0 => "x".to_string(),
            1 => format!("{} x", p(c)),
            2 => format!("(x + {})", p(c)),
            3 => format!("{} abs(x)", p(c)),
            _ => format!("({} x - {})", p(c), p(c)),
        };
        let inside = |c: &mut check::Chance| match c.next(6) {
            0 => format!("x^2 + {}", p(c)),
            1 => format!("{} - x^2", p(c)),
            2 => format!("{} x^2 + {} x + {}", p(c), p(c), p(c)),
            3 => format!("1 - {}/x^2", p(c)),
            4 => format!("{} x - {}", p(c), p(c)),
            _ => format!("1 - x^2/{}", p(c)),
        };
        let s = match c.next(8) {
            0 => format!("sqrt({}) - {}", inside(c), line(c)),
            1 => format!("{} sqrt({}) + {}", p(c), inside(c), line(c)),
            2 => format!("({})/sqrt({})", line(c), inside(c)),
            3 => format!("{} sqrt({})", line(c), inside(c)),
            4 => format!("sqrt({}) - sqrt({})", line(c), line(c)),
            5 => format!("({})/sqrt({})", p(c), inside(c)),
            6 => format!("{} sqrt({}) + {}", line(c), inside(c), p(c)),
            _ => format!("({})/({} + sqrt({}))", p(c), line(c), inside(c)),
        };
        match parse(&format!("Simplify({s})"), &Doc::new()) {
            Ok((_, Stmt::Expr(Expr::Cmd(_, _, v)) | Stmt::Function(_, Expr::Cmd(_, _, v)))) => v[0].clone(),
            e => panic!("{s}: {e:?}"),
        }
    }
    fn is_met(e: &Expr) -> bool {
        use check::{Verdict, equal};
        match e {
            Expr::Bin('∨', a, b) => is_met(a) || is_met(b),
            Expr::Bin('∧', a, b) => is_met(a) && is_met(b),
            Expr::Bin('≡', a, b) => equal(a, b) != Verdict::Other,
            Expr::Bin('≈', a, b) => matches!((a.eval(&check::Nobody).number(), b.eval(&check::Nobody).number()), (Some(a), Some(b)) if (a - b).abs() < 1e-9 * (1.0 + a.abs())),
            Expr::Cmd(_, _, v) => is_met(&v[0]) && is_met(&v[1]),
            // Numbers that are almost the same can be on either side.
            Expr::Bin('<' | '>', a, b)
                if matches!((a.eval(&check::Nobody).number(), b.eval(&check::Nobody).number()), (Some(a), Some(b)) if a != b && (a - b).abs() < 1e-9 * (1.0 + a.abs())) => true,
            e => e.eval(&check::Nobody) != crate::value::Value::Bool(false),
        }
    }
}
