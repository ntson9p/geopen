//! The table of variation as it stands in a schoolbook: x, the signs of the derivative, and arrows from height to height.
//!
//! [`crate::algebra::variation`] knows what is in it. Here it becomes a picture (SVG), LaTeX for the package tkz-tab, one line of
//! text, and JSON for the page, which writes the words around it in the language of the reader.

use crate::algebra::check::Nobody;
use crate::algebra::command::{Answer, Fail, LONGEST, closed};
use crate::algebra::variation::*;
use crate::expr::{Expr, Scope, Within};
use crate::json::{ObjW, quote};
use crate::ops::Kind;
use crate::show;
use crate::typeset::{self, FONT};
use crate::value::Value;
use std::cell::RefCell;
use std::fmt::Write;
use std::sync::Arc;

/// The study of a function in a drawing
#[derive(Clone, Debug, PartialEq)]
pub struct Studied {
    pub s: Study,
    /// The name of the function. Without one, it is y.
    pub name: String,
    pub var: String,
}

/// Function, range, and whether there was little time
type Question = (Expr, Option<(Expr, Expr)>, bool);
thread_local! {
    /// The last answers: the same question comes again when a file is loaded or a step is undone.
    static LAST: RefCell<Vec<(Question, Result<Study, Fail>)>> = const { RefCell::new(vec![]) };
}

/// `Study(f)` or `Study(f, a, b)`
pub fn study(args: &[Expr], s: &dyn Scope) -> Result<Value, Fail> {
    let mut left = LONGEST;
    let (f, name, var) = match args.first() {
        Some(Expr::Ref(i)) if s.kind(*i) == Kind::Function => (s.exact(*i, s, &mut left)?, s.name(*i), s.var_of(*i)),
        Some(Expr::Ref(i)) => (s.exact(*i, s, &mut left)?, "", "x"),
        Some(Expr::Lambda(e)) => (closed(e, s, &mut left)?, "", s.var()),
        _ => return Err(Fail::Hard),
    };
    let range = match args {
        [_, a, b] => {
            let (a, b) = (closed(a, s, &mut left)?, closed(b, s, &mut left)?);
            let v = |e: &Expr| e.eval(s).number().ok_or(Fail::Undefined);
            Some(if v(&a)? > v(&b)? { (b, a) } else { (a, b) })
        }
        _ => None,
    };
    let q = (f, range, crate::algebra::is_brief() || crate::calculus::is_brief());
    let known = LAST.with_borrow(|l| l.iter().find(|a| a.0 == q).map(|a| a.1.clone()));
    let r = known.unwrap_or_else(|| {
        let r = crate::algebra::variation::study(&q.0, &Expr::Var(0), q.1.clone());
        LAST.with_borrow_mut(|l| {
            if l.len() > 15 {
                drop(l.remove(0));
            }
            l.push((q, r.clone()));
        });
        r
    });
    Ok(Value::Study(Arc::new(Studied { s: r?, name: name.into(), var: var.into() })))
}

/// The size of the letters in pixels
const SIZE: f64 = 16.0;
/// A height that is wider than this is shown as a decimal number.
const WIDEST: f64 = 7.0 * SIZE;
/// The length of the shortest arrow, from left to right
const ARROW: f64 = 46.0;

/// A number as it stands in the table
#[derive(Clone, Debug)]
struct Shown {
    t: String,
    /// The formula, if there is only a rounded number in the table
    full: Option<String>,
}

/// The heights in one column: left of the line, on it, and right of it, each with its level from 0 (low) to 1 (high)
#[derive(Clone, Debug, Default)]
struct Heights {
    left: Option<(f64, Shown)>,
    on: Option<(f64, Shown)>,
    right: Option<(f64, Shown)>,
}
struct Column {
    x: Shown,
    slope: Slope,
    y: Heights,
}
pub struct Table<'a> {
    of: &'a Studied,
    columns: Vec<Column>,
    /// Where each arrow starts and ends
    levels: Vec<[f64; 2]>,
}

/// So many decimals that a number does not look like its neighbours
fn digits(v: f64, others: &[f64], d: usize) -> usize {
    let t = |v: f64, d: usize| show::about(v, d);
    (d..=12).find(|&d| others.iter().all(|&o| o == v || !o.is_finite() || t(o, d) != t(v, d))).unwrap_or(d)
}

impl Studied {
    fn text(&self, e: &Expr) -> String {
        show::formula(e, &Within(&Nobody, &self.var))
    }
    fn shown(&self, n: &Num, others: &[f64], d: usize) -> Shown {
        if let Some(s) = n.infinite() {
            return Shown { t: if s < 0 { "−∞" } else { "+∞" }.into(), full: None };
        }
        let v = n.about();
        let near = || format!("≈ {}", show::about(v, digits(v, others, d)));
        if n.rough {
            return Shown { t: near(), full: None };
        }
        let t = self.text(&n.e);
        if typeset::set(&t, SIZE).width > WIDEST { Shown { t: near(), full: Some(t) } } else { Shown { t, full: None } }
    }
    /// As it stands in a sentence: in full
    fn number(&self, n: &Num, d: usize) -> String {
        let s = self.shown(n, &[], d);
        s.full.unwrap_or(s.t)
    }
    /// The table in one line: −∞ ↗ 4 ↘ 0 ↗ +∞
    pub fn line(&self, d: usize) -> String {
        Table::new(self, d).line()
    }
    pub fn svg(&self, d: usize, ink: &str, paper: Option<&str>) -> String {
        Table::new(self, d).svg(ink, paper)
    }
    pub fn tikz(&self, d: usize) -> String {
        Table::new(self, d).tikz()
    }
    pub fn json(&self, d: usize) -> String {
        Table::new(self, d).json(d)
    }
    /// f(x), or y
    fn label(&self, primes: &str) -> String {
        if self.name.is_empty() { format!("y{primes}") } else { format!("{}{primes}({})", self.name, self.var) }
    }
}

/// 1 where it rises, −1 where it falls
fn way(s: Span) -> i32 {
    match s {
        Span::Rising => 1,
        Span::Falling => -1,
        Span::Constant | Span::Nothing => 0,
    }
}

impl<'a> Table<'a> {
    pub fn new(of: &'a Studied, d: usize) -> Table<'a> {
        let s = &of.s;
        let (marks, spans) = (&s.marks, &s.spans);
        // Arrows without a turn or a gap between them share the way from the bottom to the top.
        let mut levels = vec![[0.5; 2]; spans.len()];
        let mut i = 0;
        while i < spans.len() {
            if spans[i] == Span::Nothing {
                i += 1;
                continue;
            }
            let (from, mut dir) = (i, 0);
            while i < spans.len() && spans[i] != Span::Nothing && (i == from || marks[i].joined) && (dir == 0 || way(spans[i]) == 0 || way(spans[i]) == dir) {
                dir = if dir == 0 { way(spans[i]) } else { dir };
                i += 1;
            }
            let steps = spans[from..i].iter().filter(|s| way(**s) != 0).count() as f64;
            let mut done = 0.0;
            for k in from..i {
                let level = |done: f64| match dir {
                    0 => 0.5,
                    1 => done / steps,
                    _ => 1.0 - done / steps,
                };
                let start = level(done);
                done += f64::from(way(spans[k]).abs());
                levels[k] = [start, level(done)];
            }
        }
        let xs: Vec<f64> = marks.iter().map(|m| m.x.about()).collect();
        // All heights in their order, for the comparison with their neighbours
        let columns = marks.iter().enumerate().map(|(i, m)| {
            let x = of.shown(&m.x, &[i.checked_sub(1), Some(i + 1)].into_iter().flatten().filter_map(|i| xs.get(i).copied()).collect::<Vec<_>>(), d);
            let mut near: Vec<f64> = m.sides.iter().flatten().chain(&m.y).map(|n| n.about()).collect();
            near.extend(i.checked_sub(1).and_then(|i| marks[i].sides[1].as_ref()).map(|n| n.about()));
            near.extend(marks.get(i + 1).and_then(|m| m.sides[0].as_ref()).map(|n| n.about()));
            let show = |n: &Num| of.shown(n, &near, d);
            let level = [i.checked_sub(1).map_or(0.5, |i| levels[i][1]), levels.get(i).map_or(0.5, |l| l[0])];
            let [l, r] = &m.sides;
            let y = match &m.y {
                Some(y) if m.joined => {
                    // Beside a part without values, the height stands on the other side of the line.
                    let empty = |i: Option<usize>| i.and_then(|i| spans.get(i)) == Some(&Span::Nothing);
                    match (l, r) {
                        (Some(_), None) if empty(Some(i)) => Heights { left: Some((level[0], show(y))), ..Heights::default() },
                        (None, Some(_)) if empty(i.checked_sub(1)) => Heights { right: Some((level[1], show(y))), ..Heights::default() },
                        (None, _) => Heights { on: Some((level[1], show(y))), ..Heights::default() },
                        _ => Heights { on: Some((level[0], show(y))), ..Heights::default() },
                    }
                }
                y => Heights {
                    left: l.as_ref().map(|n| (level[0], show(n))),
                    on: y.as_ref().map(|n| (0.5, show(n))),
                    right: r.as_ref().map(|n| (level[1], show(n))),
                },
            };
            Column { x, slope: m.slope, y }
        }).collect();
        Table { of, columns, levels }
    }

    pub fn line(&self) -> String {
        let mut s = String::new();
        for (i, c) in self.columns.iter().enumerate() {
            let y = &c.y;
            let t = |h: &Option<(f64, Shown)>| h.as_ref().map(|h| h.1.t.clone());
            let gap = match (&y.on, c.slope) {
                _ if self.of.s.marks[i].joined => t(&y.on).or(t(&y.left)).or(t(&y.right)).unwrap_or_default(),
                (None, Slope::Gap) => [t(&y.left), Some("‖".into()), t(&y.right)].into_iter().flatten().collect::<Vec<_>>().join(" "),
                (None, _) => t(&y.left).or(t(&y.right)).unwrap_or_default(),
                _ => [t(&y.left), t(&y.on), t(&y.right)].into_iter().flatten().collect::<Vec<_>>().join(" | "),
            };
            s.push_str(&gap);
            s.push_str(match self.of.s.spans.get(i) {
                Some(Span::Rising) => " ↗ ",
                Some(Span::Falling) => " ↘ ",
                Some(Span::Constant) => " → ",
                Some(Span::Nothing) => " ▨ ",
                None => "",
            });
        }
        s
    }

    /// The table as a picture in one color. Without paper, it is transparent.
    pub fn svg(&self, ink: &str, paper: Option<&str>) -> String {
        let set = |t: &str| typeset::set(t, SIZE);
        // What a formula stands on is lower than its middle.
        const AXIS: f64 = 0.28 * SIZE;
        let (spans, n) = (&self.of.s.spans, self.columns.len());
        let label = [self.of.var.clone(), self.of.label("′"), self.of.label("")].map(|t| set(&t));
        // How far each column reaches to the left and to the right of its line, and the heights beside it
        const SIDE: f64 = 7.0;
        let mut reach = vec![[8.0f64; 2]; n];
        let mut heights: Vec<Vec<(usize, f64, typeset::Set)>> = vec![];
        for (c, r) in self.columns.iter().zip(&mut reach) {
            let w = set(&c.x.t).width / 2.0;
            *r = r.map(|v| v.max(w));
            let on = c.y.on.as_ref().map(|h| (h.0, set(&h.1.t)));
            let middle = on.as_ref().map_or(0.0, |h| h.1.width / 2.0);
            *r = r.map(|v| v.max(middle));
            let mut v = vec![];
            for (k, h) in [&c.y.left, &c.y.right].into_iter().enumerate() {
                if let Some(h) = h {
                    let t = set(&h.1.t);
                    r[k] = r[k].max(middle + SIDE + t.width);
                    v.push((2 * k, h.0, t));
                }
            }
            v.extend(on.map(|h| (1, h.0, h.1)));
            heights.push(v);
        }
        let first = label.iter().map(|l| l.width).fold(0.0, f64::max) + 24.0;
        let mut at = vec![];
        for (i, r) in reach.iter().enumerate() {
            at.push(match i {
                0 => first + 10.0 + r[0],
                _ => at[i - 1] + reach[i - 1][1] + r[0] + ARROW,
            });
        }
        let width = at.last().map_or(first, |x| x + reach[n - 1][1] + 10.0);
        // The rows
        let tall = |s: &typeset::Set| (s.up - AXIS).max(s.down + AXIS);
        let xs: Vec<_> = self.columns.iter().map(|c| set(&c.x.t)).collect();
        let row = |v: &mut dyn Iterator<Item = &typeset::Set>| 2.0 * v.map(tall).fold(0.0, f64::max) + 14.0;
        let one = row(&mut xs.iter().chain([&label[0]]));
        let two = row(&mut [&label[1]].into_iter());
        let part = heights.iter().flatten().map(|h| tall(&h.2)).fold(0.0, f64::max);
        let steps = self.levels.iter().filter(|l| l[0] != l[1]).map(|l| 1.0 / (l[1] - l[0]).abs()).fold(1.0, f64::max);
        let way = if spans.iter().all(|s| self::way(*s) == 0) { 12.0 } else { 46.0 + 30.0 * (steps - 1.0).min(4.0) };
        let three = 2.0 * (part + 8.0) + way + part;
        let height = one + two + three;
        let level = |l: f64| height - 8.0 - part - l * (three - 16.0 - 2.0 * part);

        let mut o = String::new();
        let _ = write!(o, "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{0:.0}\" height=\"{1:.0}\" viewBox=\"-1 -1 {0:.0} {1:.0}\" font-family=\"{FONT}\">", width + 2.0, height + 2.0);
        if let Some(p) = paper {
            let _ = write!(o, "<rect x=\"-1\" y=\"-1\" width=\"100%\" height=\"100%\" fill=\"{p}\"/>");
        }
        let line = |o: &mut String, d: String, w: f64| {
            let _ = write!(o, "<path d=\"{d}\" fill=\"none\" stroke=\"{ink}\" stroke-width=\"{w}\"/>");
        };
        // Parts without values
        for (i, _) in spans.iter().enumerate().filter(|s| *s.1 == Span::Nothing) {
            // A point alone keeps its height readable.
            let free = |i: usize, k: usize| if self.columns[i].y.on.is_some() { reach[i][k] + 3.0 } else { 0.0 };
            let (a, b) = (at[i] + free(i, 1), at[i + 1] - free(i + 1, 0));
            line(&mut o, hatch(a, b, one, height), 0.6);
        }
        line(&mut o, format!("M0 0H{width:.2}V{height:.2}H0ZM0 {one:.2}H{width:.2}M0 {:.2}H{width:.2}M{first:.2} 0V{height:.2}", one + two), 1.0);
        let put = |o: &mut String, s: &typeset::Set, x: f64, y: f64| s.svg(o, x, y + AXIS, ink);
        for (l, y) in label.iter().zip([one / 2.0, one + two / 2.0, one + two + three / 2.0]) {
            put(&mut o, l, (first - l.width) / 2.0, y);
        }
        for (i, c) in self.columns.iter().enumerate() {
            let x = at[i];
            put(&mut o, &xs[i], x - xs[i].width / 2.0, one / 2.0);
            let double = |a: f64, b: f64| format!("M{0:.2} {a:.2}V{b:.2}M{1:.2} {a:.2}V{b:.2}", x - 1.5, x + 1.5);
            match c.slope {
                Slope::Zero => {
                    let z = set("0");
                    put(&mut o, &z, x - z.width / 2.0, one + two / 2.0);
                }
                Slope::Gap => line(&mut o, double(one, height), 1.0),
                Slope::None => line(&mut o, double(one, one + two), 1.0),
                Slope::Any | Slope::Far => {}
            }
            let edge = |i: Option<usize>| i.and_then(|i| spans.get(i)) == Some(&Span::Nothing);
            if c.y.on.is_none() && c.slope != Slope::Gap && (edge(Some(i)) || edge(i.checked_sub(1))) {
                line(&mut o, format!("M{x:.2} {:.2}V{height:.2}", one + two), 0.8);
            }
            // A jump: the value stands on a line of its own.
            if let (Some(h), true) = (heights[i].iter().find(|h| h.0 == 1), heights[i].len() > 1) {
                let (a, b) = (level(h.1) - tall(&h.2) - 2.0, level(h.1) + tall(&h.2) + 2.0);
                line(&mut o, format!("M{x:.2} {:.2}V{a:.2}M{x:.2} {b:.2}V{height:.2}", one + two), 0.8);
            }
            let middle = heights[i].iter().find(|h| h.0 == 1).map_or(0.0, |h| h.2.width / 2.0);
            for (k, l, s) in &heights[i] {
                let left = match k {
                    0 => x - middle - SIDE - s.width,
                    1 => x - s.width / 2.0,
                    _ => x + middle + SIDE,
                };
                put(&mut o, s, left, level(*l));
            }
            let Some(span) = spans.get(i).filter(|s| **s != Span::Nothing) else { continue };
            let sign = set(match span {
                Span::Rising => "+",
                Span::Falling => "−",
                _ => "0",
            });
            put(&mut o, &sign, (at[i] + reach[i][1] + at[i + 1] - reach[i + 1][0] - sign.width) / 2.0, one + two / 2.0);
            // The arrow, from what stands on the right side of this column to what stands on the left side of the next one
            let end = |i: usize, k: usize| {
                let h = heights[i].iter().find(|h| h.0 == 2 * k).map(|h| middle_of(&heights[i]) + SIDE + h.2.width);
                h.unwrap_or_else(|| middle_of(&heights[i])) + 6.0
            };
            let [from, to] = self.levels[i].map(level);
            arrow(&mut o, [at[i] + end(i, 1), from], [at[i + 1] - end(i + 1, 0), to], ink);
        }
        o.push_str("</svg>");
        o
    }

    /// For LaTeX with the package tkz-tab
    pub fn tikz(&self) -> String {
        let spans = &self.of.s.spans;
        let math = |t: &str| format!("{{${}$}}", typeset::latex(t));
        let n = self.columns.len();
        // Here, every arrow goes from the top to the bottom or back.
        let mut levels: Vec<[i32; 2]> = spans.iter().map(|s| if way(*s) < 0 { [1, 0] } else { [0, 1] }).collect();
        for i in 0..spans.len() {
            if spans[i] == Span::Constant {
                let before = i.checked_sub(1).filter(|&k| spans[k] != Span::Nothing && self.of.s.marks[i].joined).map(|k| levels[k][1]);
                let after = spans.get(i + 1).filter(|s| way(**s) != 0 && self.of.s.marks[i + 1].joined).map(|s| i32::from(way(*s) < 0));
                levels[i] = [before.or(after).unwrap_or(0); 2];
            }
        }
        let widest = |f: &dyn Fn(&Column) -> f64| self.columns.iter().map(f).fold(0.0, f64::max);
        let set = |h: &Option<(f64, Shown)>| h.as_ref().map_or((0.0, 0.0), |h| { let s = typeset::set(&h.1.t, SIZE); (s.width, s.up + s.down) });
        let wide = widest(&|c| 2.0 * set(&c.y.left).0.max(set(&c.y.right).0) + set(&c.y.on).0).max(widest(&|c| typeset::set(&c.x.t, SIZE).width));
        let tall = |v: f64| v > 1.4 * SIZE;
        let row = [
            if tall(widest(&|c| { let s = typeset::set(&c.x.t, SIZE); s.up + s.down })) { "1.3" } else { "0.8" },
            if tall(widest(&|c| set(&c.y.left).1.max(set(&c.y.on).1).max(set(&c.y.right).1))) { "3" } else { "2" },
        ];
        let mut o = String::from("% \\usepackage{tkz-tab}\n\\begin{tikzpicture}\n");
        let _ = writeln!(
            o, "\\tkzTabInit[lgt={:.1},espcl={:.1}]{{{}/{},{}/0.8,{}/{}}}{{{}}}",
            1.0 + 0.022 * (typeset::set(&self.of.label("′"), SIZE).width - 16.0).max(0.0), 1.3 + 0.022 * wide,
            math(&self.of.var), row[0], math(&self.of.label("′")), math(&self.of.label("")), row[1],
            self.columns.iter().map(|c| math(&c.x.t)).collect::<Vec<_>>().join(","),
        );
        let mut signs = vec![];
        for (i, c) in self.columns.iter().enumerate() {
            signs.push(match c.slope {
                Slope::Zero => "0",
                Slope::Gap | Slope::None => "d",
                Slope::Any | Slope::Far => "",
            });
            signs.extend(spans.get(i).map(|s| match s {
                Span::Rising => "+",
                Span::Falling => "-",
                Span::Constant => "0",
                Span::Nothing => "h",
            }));
        }
        let _ = writeln!(o, "\\tkzTabLine{{{}}}", signs.join(","));
        let (mut cells, mut more, mut long) = (vec![], vec![], None);
        for (i, c) in self.columns.iter().enumerate() {
            let m = &self.of.s.marks[i];
            let t = |h: &Option<(f64, Shown)>| h.as_ref().map(|h| math(&h.1.t));
            let [l, r] = [i.checked_sub(1).filter(|&k| spans[k] != Span::Nothing).map(|k| levels[k][1]), spans.get(i).filter(|s| **s != Span::Nothing).map(|_| levels[i][0])];
            let sign = |l: Option<i32>| match l {
                Some(1) => "+",
                Some(_) => "-",
                None => "",
            };
            let empty = |i: Option<usize>| i.and_then(|i| spans.get(i)) == Some(&Span::Nothing);
            let hatched = if empty(Some(i)) { "H" } else { "" };
            let blank = || "{}".to_string();
            if m.joined || m.y.is_some() && l.is_none() && r.is_none() {
                let y = t(&c.y.on).or(t(&c.y.left)).or(t(&c.y.right)).unwrap_or_default();
                match (l, r) {
                    (Some(a), Some(b)) if a != b => {
                        if way(spans[i - 1]) != 0 && way(spans[i - 1]) == way(spans[i]) {
                            // One arrow with a height on it
                            let from = long.unwrap_or(i);
                            long = Some(from);
                            more.push((i, y));
                            cells.push("R/".into());
                            continue;
                        }
                        cells.push(format!("{}V{}/{y}/{y}", sign(l), sign(r)));
                    }
                    _ => cells.push(format!("{}{hatched}/{y}", sign(l.or(r).or(Some(0))))),
                }
            } else if c.slope == Slope::Gap {
                let (a, b) = (t(&c.y.left).unwrap_or_else(blank), t(&c.y.right).unwrap_or_else(blank));
                cells.push(match (l, r) {
                    (None, None) => format!("-D{hatched}/{{}}"),
                    (None, _) => format!("D{}/{b}", sign(r)),
                    (_, None) => format!("{}D{hatched}/{a}", sign(l)),
                    _ => format!("{}D{}/{a}/{b}", sign(l), sign(r)),
                });
            } else {
                let (a, b) = (t(&c.y.left).unwrap_or_else(blank), t(&c.y.right).unwrap_or_else(blank));
                cells.push(match (l, r) {
                    (Some(_), Some(_)) => format!("{}V{}/{a}/{b}", sign(l), sign(r)),
                    (None, _) => format!("{}/{b}", sign(r)),
                    _ => format!("{}{hatched}/{a}", sign(l)),
                });
                if let Some(y) = t(&c.y.on) {
                    more.push((n + i, y));
                }
            }
        }
        let _ = writeln!(o, "\\tkzTabVar{{{}}}", cells.join(","));
        let through = |i: usize| cells[i] == "R/";
        for (i, y) in more {
            if i >= n {
                // The value at a jump
                let i = i - n + 1;
                let _ = writeln!(o, "\\path (N{i}2) -- (N{i}3) node[midway,fill=white]{y};");
                continue;
            }
            let (mut a, mut b) = (i, i);
            while through(a) {
                a -= 1;
            }
            while through(b) {
                b += 1;
            }
            let _ = writeln!(o, "\\tkzTabIma{{{}}}{{{}}}{{{}}}{y}", a + 1, b + 1, i + 1);
        }
        o.push_str("\\end{tikzpicture}\n");
        o
    }

    /// Everything that is known, as texts
    pub fn json(&self, d: usize) -> String {
        let (of, s) = (self.of, &self.of.s);
        let text = |n: &Num| of.number(n, d);
        fn list<T>(v: impl IntoIterator<Item = T>, mut one: impl FnMut(&mut String, T)) -> String {
            let mut o = String::from("[");
            for (i, t) in v.into_iter().enumerate() {
                if i > 0 {
                    o.push(',');
                }
                one(&mut o, t);
            }
            o.push(']');
            o
        }
        let texts = |o: &mut String, v: &[String]| o.push_str(&list(v, |o, t| quote(o, t)));
        let mut out = String::new();
        let mut o = ObjW::new(&mut out);
        o.str("label", &of.label("")).str("slope", &of.label("′")).str("var", &of.var).str("derivative", &of.text(&s.slope)).bool("ranged", s.ranged);
        if let Some(e) = &s.domain {
            let a = Answer { e: e.clone(), k: s.k.clone(), sure: true };
            o.str("domain", &a.text(&Within(&Nobody, &of.var)));
        }
        let columns = list(self.columns.iter().zip(&s.marks), |out, (c, m)| {
            let mut o = ObjW::new(out);
            o.str("x", &c.x.t).str("slope", match c.slope {
                Slope::Zero => "0",
                Slope::Any => "any",
                Slope::None => "none",
                Slope::Gap => "gap",
                Slope::Far => "far",
            });
            let [l, r] = &m.sides;
            if let Some(y) = &m.y {
                o.str("y", &text(y));
            }
            if !m.joined {
                for (k, n) in [("left", l), ("right", r)] {
                    if let Some(n) = n {
                        o.str(k, &text(n));
                    }
                }
            }
            o.end();
        });
        o.raw("columns", &columns);
        o.raw("spans", &list(&s.spans, |o, s| quote(o, match s {
            Span::Rising => "up",
            Span::Falling => "down",
            Span::Constant => "flat",
            Span::Nothing => "none",
        })));
        // The longest parts of the axis on which it only rises, falls or stays the same
        for (key, span) in [("rising", Span::Rising), ("falling", Span::Falling), ("constant", Span::Constant)] {
            let mut parts: Vec<[usize; 2]> = vec![];
            for i in (0..s.spans.len()).filter(|&i| s.spans[i] == span) {
                match parts.last_mut() {
                    Some(p) if p[1] == i && s.marks[i].joined => p[1] = i + 1,
                    _ => parts.push([i, i + 1]),
                }
            }
            o.raw(key, &list(parts, |o, p| texts(o, &p.map(|i| self.columns[i].x.t.clone()))));
        }
        for (key, dir) in [("max", 1), ("min", -1)] {
            let at = (0..s.marks.len()).filter(|&i| s.extremum(i) == Some(dir));
            o.raw(key, &list(at, |o, i| texts(o, &[text(&s.marks[i].x), s.marks[i].y.as_ref().map_or(String::new(), text)])));
        }
        for (key, dir) in [("largest", 1), ("smallest", -1)] {
            match s.most(dir) {
                Most::Nothing => {}
                Most::Unknown => drop(o.str(key, "?")),
                Most::At(y, at) => {
                    let mut v = vec![text(&y)];
                    v.extend(at.iter().map(|&i| text(&s.marks[i].x)));
                    let mut t = String::new();
                    texts(&mut t, &v);
                    o.raw(key, &t);
                }
            }
        }
        // Where x goes, and where the function goes
        let mut limits: Vec<[String; 2]> = vec![];
        for m in &s.marks {
            let x = text(&m.x);
            match &m.sides {
                _ if m.joined => {}
                [Some(l), Some(r)] if text(l) == text(r) => limits.push([x, text(l)]),
                [l, r] => {
                    let side = |s: &str| if m.slope == Slope::Far { x.clone() } else { format!("{}{s}", if x.contains([' ', '/', '−', '^']) { format!("({x})") } else { x.clone() }) };
                    limits.extend(l.as_ref().map(|l| [side("⁻"), text(l)]));
                    limits.extend(r.as_ref().map(|r| [side("⁺"), text(r)]));
                }
            }
        }
        o.raw("limits", &list(&limits, |o, l| texts(o, l)));
        let equation = |x: &str, n: &Num| format!("{x} {}", if n.rough { text(n) } else { format!("= {}", text(n)) });
        o.raw("lines", &list(&s.lines, |out, l| {
            let mut o = ObjW::new(out);
            match l {
                Line::Vertical(x) => o.str("kind", "vertical").str("text", &equation(&of.var, x)),
                Line::Unknown(dir) => o.str("kind", "unknown").str("side", if *dir < 0 { "left" } else { "right" }),
                Line::Other { m, b, left, right } => {
                    let flat = m.e == Expr::Num(0.0);
                    let sum = |a: Expr, b: Expr| Expr::Bin('+', Box::new(a), Box::new(b));
                    let e = if flat { b.e.clone() } else { sum(Expr::Bin('*', Box::new(m.e.clone()), Box::new(Expr::Var(0))), b.e.clone()) };
                    let t = if flat { equation("y", b) } else { format!("y {} {}", if m.rough || b.rough { "≈" } else { "=" }, of.text(&e)) };
                    o.str("kind", if flat { "horizontal" } else { "oblique" }).str("text", &t).str("side", match (left, right) {
                        (true, true) => "both",
                        (true, _) => "left",
                        _ => "right",
                    })
                }
            };
            o.end();
        }));
        match &s.symmetry {
            Some(Symmetry::Axis(a)) => drop(o.str("axis", &equation(&of.var, a))),
            Some(Symmetry::Center(a, b)) => drop(o.str("center", &format!("({}, {})", text(a), text(b)))),
            None => {}
        }
        if let Some(t) = &s.period {
            o.str("period", &of.text(t));
        }
        if let Some(a) = &s.zeros {
            o.str("zeros", &a.text(&Within(&Nobody, &of.var)));
        }
        if let Some(y) = &s.start {
            o.str("start", &text(y));
        }
        o.end();
        out
    }
}

/// Half of the width of what stands on the line of a column
fn middle_of(h: &[(usize, f64, typeset::Set)]) -> f64 {
    h.iter().find(|h| h.0 == 1).map_or(0.0, |h| h.2.width / 2.0)
}

/// Slanted lines in a box
fn hatch(a: f64, b: f64, top: f64, bottom: f64) -> String {
    let (mut s, h) = (String::new(), bottom - top);
    let mut x = a - h + 4.0;
    while x < b {
        // From the lower left to the upper right
        let (from, to) = (x.max(a), (x + h).min(b));
        let _ = write!(s, "M{from:.1} {:.1}L{to:.1} {:.1}", bottom - (from - x), bottom - (to - x));
        x += 7.0;
    }
    s
}

fn arrow(o: &mut String, a: [f64; 2], b: [f64; 2], ink: &str) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx.hypot(dy).max(1e-9);
    let (u, v) = (dx / l, dy / l);
    let back = |along: f64, side: f64| [b[0] - along * u - side * v, b[1] - along * v + side * u];
    let ([p, q], [r, s], [t, w]) = (back(9.0, 3.4), back(9.0, -3.4), back(7.0, 0.0));
    let _ = write!(o, "<path d=\"M{:.2} {:.2}L{t:.2} {w:.2}\" fill=\"none\" stroke=\"{ink}\" stroke-width=\"1.1\"/>", a[0], a[1]);
    let _ = write!(o, "<path d=\"M{:.2} {:.2}L{p:.2} {q:.2}L{t:.2} {w:.2}L{r:.2} {s:.2}Z\" fill=\"{ink}\"/>", b[0], b[1]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Doc;

    /// The table of the last object
    fn last(d: &Doc) -> String {
        d.iter().last().map_or(String::new(), |(_, v)| show::value(v, 2))
    }
    fn studied(src: &str) -> Arc<Studied> {
        let mut d = Doc::new();
        let ids = d.define(src).unwrap_or_else(|e| panic!("{src}: {e:?}"));
        let Value::Study(s) = d.value(*ids.last().unwrap()).clone() else { panic!("{src}") };
        s
    }

    #[test]
    fn the_command() {
        let mut d = Doc::new();
        // A formula gets a name and a graph.
        assert_eq!(d.define("Study(x^3 - 3x)").unwrap().len(), 2);
        let names = |d: &Doc| d.iter().map(|(n, _)| format!("{} = {}", n.name, d.show_def(n))).collect::<Vec<_>>().join("; ");
        assert_eq!(names(&d), "f = x^3 - 3 * x; study1 = Study(f)");
        assert_eq!(last(&d), "−∞ ↗ 2 ↘ −2 ↗ +∞");
        assert_eq!(d.define("Study(f)").unwrap().len(), 1);
        assert_eq!(d.define_new("Study(f)").unwrap_err().key, "copy");
        assert_eq!(d.define("Study(f(x), 2, 0)").unwrap().len(), 1);
        assert_eq!((last(&d), names(&d).ends_with("study3 = Study(f, 2, 0)")), ("0 ↘ −2 ↗ 2".into(), true));
        // The same name for the table and for what would be the name of the function
        d.define("g = Study(x^2)").unwrap();
        assert!(names(&d).ends_with("g_1 = x^2; g = Study(g_1)"), "{}", names(&d));
        // It follows a slider and a new formula.
        let mut d = Doc::new();
        d.define_with_sliders("h(t) = a t^2 - 2t", None).unwrap();
        d.define("Study(h)").unwrap();
        assert_eq!(last(&d), "+∞ ↘ −1 ↗ +∞");
        let a = d.find("a").unwrap();
        for (v, t) in [(-2.0, "−∞ ↗ 1/2 ↘ −∞"), (0.0, "+∞ ↘ −∞")] {
            d.set_state(a, [v, 0.0, 0.0]);
            d.update(&[a]);
            assert_eq!(last(&d), t);
        }
        d.define("h(t) = 1/t").unwrap();
        assert_eq!(last(&d), "0 ↘ −∞ ‖ +∞ ↘ 0");
        let Value::Study(s) = d.value(d.find("study1").unwrap()) else { panic!() };
        assert!(s.json(2).starts_with(r#"{"label":"h(t)","slope":"h′(t)","var":"t","derivative":"−1/t²""#), "{}", s.json(2));
        // A line is a function, too.
        d.define("l: y = 2x + 1").unwrap();
        d.define("Study(l)").unwrap();
        assert_eq!(last(&d), "−∞ ↗ +∞");
        for (src, key) in [
            ("Study(sqrt(-1 - x^2))", "novalues"), ("Study(x + sin(x))", "range"), ("Study(ln(x), -3, -1)", "novalues"), ("Study(x^2, 1, 1)", "novalues"),
            ("Study(3)", "arguments"), ("Study((1, 2))", "arguments"),
        ] {
            assert_eq!(d.define(src).map_err(|e| e.key), Err(key), "{src}");
        }
        assert_eq!(d.define("Study(x + sin(x))").unwrap_err().detail, "Study(x + sin(x))\u{1f}Study(x + sin(x), -5, 5)");
        assert_eq!(studied("VariationTable(x + sin(x), -5, 5)").line(2).matches('↗').count(), 3);
    }

    #[test]
    fn rounded_numbers() {
        for (src, t) in [
            // A limit that is only seen
            ("exp(exp(-x)*exp(sqrt(abs(ln(x)))))", "‖ +∞ ↘ e^(e⁻¹) ↗ ≈ 1.59 ↘ ≈ 1"),
            // No digit of this height is known, only that it is very close to 0.
            ("exp(-2x^2) - (x/2 + 5)^2", "−∞ ↗ ≈ 0 ↘ −∞"),
        ] {
            assert_eq!(studied(&format!("Study({src})")).line(2), t);
        }
    }

    /// Whatever is in a table: its picture is well formed, and tkz-tab knows all that is written for it.
    #[test]
    fn every_table_can_be_drawn() {
        const KNOWN: [&str; 29] = [
            "+", "-", "R", "D-", "D+", "-D", "+D", "-D-", "-D+", "+D-", "+D+", "-V-", "-V+", "+V-", "+V+", "-H", "+H", "-DH", "+DH", "-C", "+C", "-CH", "+CH", "-CD-",
            "-CD+", "+CD-", "+CD+", "-DC-", "+DC+",
        ];
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/studies.txt");
        let mut n = 0;
        for l in std::fs::read_to_string(path).unwrap().lines().filter(|l| !l.is_empty() && !l.starts_with(' ')) {
            let mut d = Doc::new();
            let Ok(ids) = d.define(&format!("Study({})", l.replace(';', ","))) else { continue };
            let Value::Study(s) = d.value(*ids.last().unwrap()) else { panic!("{l}") };
            n += 1;
            let columns = s.s.marks.len();
            for ink in ["#000", "currentColor"] {
                let t = s.svg(2, ink, Some("#fff"));
                assert!(!t.contains("NaN") && !t.contains("inf") && t.matches("<text").count() == t.matches("</text>").count() && t.ends_with("</svg>"), "{l}: {t}");
            }
            let t = s.tikz(2);
            // Between braces of the outermost level
            let part = |head: &str| {
                let t = t.lines().find(|t| t.starts_with(head)).unwrap()[head.len()..].strip_suffix('}').unwrap();
                let (mut v, mut depth) = (vec![String::new()], 0);
                for c in t.chars() {
                    depth += i32::from(c == '{') - i32::from(c == '}');
                    if c == ',' && depth == 0 { v.push(String::new()) } else { v.last_mut().unwrap().push(c) }
                }
                assert_eq!(depth, 0, "{l}: {t}");
                v
            };
            let (signs, cells) = (part("\\tkzTabLine{"), part("\\tkzTabVar{"));
            assert_eq!((signs.len(), cells.len()), (2 * columns - 1, columns), "{l}");
            for c in &cells {
                assert!(KNOWN.contains(&c.split('/').next().unwrap()), "{l}: {c}");
            }
            assert_eq!(cells.iter().filter(|c| c.starts_with('R')).count(), t.matches("\\tkzTabIma").count(), "{l}");
            let j = crate::json::Json::parse(&s.json(2)).unwrap_or_else(|| panic!("{l}: {}", s.json(2)));
            assert_eq!((j.arr("columns").unwrap().len(), j.arr("spans").unwrap().len()), (columns, columns - 1), "{l}");
        }
        assert!(n > 100, "{n}");
    }

    /// Two places that are close together do not look the same.
    #[test]
    fn enough_decimals() {
        assert_eq!(digits(1.23456, &[1.23461, f64::INFINITY], 2), 5);
        assert_eq!(digits(1.23456, &[2.0], 2), 2);
        let s = studied("Study(x^5 - 3.001x^3 - x)");
        assert!(!s.json(0).contains("\"≈ 0\""), "{}", s.json(0));
        let t = studied("Study((x^2 - 2.0001x + 1)^2 (x - 7) + x/1000)").json(2);
        let j = crate::json::Json::parse(&t).unwrap();
        let x: Vec<&str> = j.arr("columns").unwrap().iter().map(|c| c.str("x").unwrap()).collect();
        assert!((1..x.len()).all(|i| x[i] != x[i - 1]), "{x:?}");
    }

    /// Not a test: draws the tables of the formulas in a file, as a page and for LaTeX.
    #[test]
    #[ignore]
    fn pictures() {
        let (mut html, mut tex) = (String::from("<!DOCTYPE html><meta charset=utf-8><body style='background:#fff'>"), String::new());
        for l in std::fs::read_to_string(std::env::var("FILE").unwrap()).unwrap().lines().filter(|l| !l.is_empty()) {
            let mut d = Doc::new();
            let id = match d.define(&format!("Study({})", l.replace(';', ","))) {
                Ok(v) => *v.last().unwrap(),
                Err(e) => {
                    println!("{l}: {e:?}");
                    continue;
                }
            };
            let Value::Study(s) = d.value(id) else { panic!("{l}") };
            println!("{l}\n   {}\n   {}", s.line(2), s.json(2));
            let _ = write!(html, "<p style='font:12px monospace'>{l}</p>{}", s.svg(2, "#000", None));
            let _ = write!(tex, "\\noindent\\verb|{l}|\n\n{}\n\n\\bigskip\n", s.tikz(2));
        }
        let out = std::env::var("OUT").unwrap();
        std::fs::write(format!("{out}/tables.html"), html).unwrap();
        std::fs::write(format!("{out}/tables.tex"), format!("\\documentclass[a3paper,landscape]{{article}}\n\\usepackage[margin=1cm]{{geometry}}\n\\usepackage{{amsmath,amssymb,tkz-tab}}\n\\begin{{document}}\n{tex}\\end{{document}}\n")).unwrap();
    }
}
