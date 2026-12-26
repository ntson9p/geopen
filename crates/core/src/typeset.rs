//! Formulas as they stand in a book: fractions one above the other, raised exponents, and roots with a line on top.
//!
//! What [`crate::show`] writes in one line, such as `−2√3/9` or `e^(−1/2)`, is read again and set in two dimensions, for an
//! SVG drawing or for LaTeX. Every text can be set. What is no formula stays as it is.

use crate::draw::{escape, latex_signs, raised};
use std::fmt::Write;

/// A part of a formula
#[derive(Clone, Debug, PartialEq)]
enum Part {
    /// Digits, brackets, names of functions
    Plain(String),
    /// Letters for numbers
    Letters(String),
    /// A sign between two parts, with some space around it
    Sign(char),
    /// Upper and lower part
    Fraction(Box<Part>, Box<Part>),
    /// Something with an exponent
    Power(Box<Part>, Box<Part>),
    Root(Option<String>, Box<Part>),
    /// In brackets
    Inside(char, Box<Part>, char),
    Row(Vec<Part>),
}

/// More brackets inside of each other than this are written in one line.
const DEEPEST: usize = 40;

struct Read {
    t: Vec<char>,
    i: usize,
    depth: usize,
    /// How many | are open
    bars: usize,
}

impl Read {
    fn next(&self) -> Option<char> {
        self.t.get(self.i).copied()
    }
    fn take(&mut self, f: impl Fn(char) -> bool) -> String {
        let from = self.i;
        while self.next().is_some_and(&f) {
            self.i += 1;
        }
        self.t[from..self.i].iter().collect()
    }
    /// Everything up to a closing bracket
    fn row(&mut self) -> Part {
        let mut out: Vec<Part> = vec![];
        // Where the product begins that a fraction bar takes as its upper part
        let mut from = 0;
        while let Some(c) = self.next() {
            match c {
                ')' | '}' => break,
                '|' if self.bars > 0 && out.len() > from => break,
                ' ' => {
                    self.i += 1;
                }
                '−' | '+' if out.len() == from => {
                    self.i += 1;
                    out.push(Part::Plain(c.into()));
                    from = out.len();
                }
                '+' | '−' | '=' | '<' | '>' | '≤' | '≥' | '≠' | '≈' | '∨' | '∧' | '→' | '∈' | '∖' | '∪' | ',' | ';' | ':' => {
                    self.i += 1;
                    out.push(Part::Sign(c));
                    from = out.len();
                }
                '·' => {
                    self.i += 1;
                    out.push(Part::Plain("·".into()));
                }
                '/' if out.len() > from => {
                    self.i += 1;
                    let up = one(out.split_off(from));
                    let low = self.factor();
                    out.push(Part::Fraction(Box::new(bare(up)), Box::new(bare(low))));
                }
                _ => {
                    let f = self.factor();
                    out.push(f);
                }
            }
        }
        one(out)
    }
    /// A number, a letter, a function or something in brackets, with its exponents
    fn factor(&mut self) -> Part {
        let mut p = self.first();
        while let Some(c) = self.next() {
            let up = match c {
                '^' => {
                    self.i += 1;
                    bare(self.first())
                }
                c if raised(c).is_some() => Part::Plain(self.take(|c| raised(c).is_some()).chars().filter_map(raised).map(|c| if c == '-' { '−' } else { c }).collect()),
                '°' | '′' => {
                    self.i += 1;
                    p = Part::Row(vec![p, Part::Plain(c.into())]);
                    continue;
                }
                _ => break,
            };
            // sin²(x)
            let name = matches!(&p, Part::Plain(s) if s.chars().next().is_some_and(char::is_alphabetic));
            p = Part::Power(Box::new(p), Box::new(up));
            if name && self.next() == Some('(') {
                p = Part::Row(vec![p, self.first()]);
            }
        }
        p
    }
    fn first(&mut self) -> Part {
        let Some(c) = self.next() else { return Part::Row(vec![]) };
        match c {
            '(' | '{' | '|' if self.depth < DEEPEST => {
                self.i += 1;
                self.depth += 1;
                let before = self.bars;
                self.bars = if c == '|' { 1 } else { 0 };
                let r = self.row();
                (self.bars, self.depth) = (before, self.depth - 1);
                let end = match c {
                    '(' => ')',
                    '{' => '}',
                    c => c,
                };
                if self.next() == Some(end) {
                    self.i += 1;
                    Part::Inside(c, Box::new(r), end)
                } else {
                    Part::Row(vec![Part::Plain(c.into()), r])
                }
            }
            '√' | '∛' if self.depth < DEEPEST => {
                self.i += 1;
                self.depth += 1;
                let p = bare(self.first());
                self.depth -= 1;
                Part::Root((c == '∛').then(|| "3".into()), Box::new(p))
            }
            // ⁴√5
            c if raised(c).is_some() => {
                let n: String = self.take(|c| raised(c).is_some()).chars().filter_map(raised).collect();
                if self.next() == Some('√') && self.depth < DEEPEST {
                    self.i += 1;
                    self.depth += 1;
                    let p = bare(self.first());
                    self.depth -= 1;
                    return Part::Root(Some(n), Box::new(p));
                }
                Part::Power(Box::new(Part::Row(vec![])), Box::new(Part::Plain(n)))
            }
            c if c.is_ascii_digit() || c == '.' => Part::Plain(self.take(|c| c.is_ascii_digit() || matches!(c, '.' | '…'))),
            c if c.is_alphabetic() && !matches!(c, 'ℝ' | 'ℤ') => {
                let mut name = self.take(|c| c.is_alphabetic());
                // f_1, f_{max}
                if self.next() == Some('_') {
                    self.i += 1;
                    let braces = self.next() == Some('{');
                    let low = if braces { self.take(|c| c != '}') } else { self.take(char::is_alphanumeric) };
                    self.i += usize::from(braces);
                    let _ = write!(name, "_{}", low.trim_start_matches('{'));
                }
                // The name of a function and what it is taken of
                let of = self.next() == Some('(') || self.next().is_some_and(|c| raised(c).is_some());
                if name.chars().count() > 1 && of && crate::expr::func_name(&name).is_some() {
                    let p = Part::Plain(name);
                    return if self.next() == Some('(') { Part::Row(vec![p, self.first()]) } else { p };
                }
                // The exponent belongs to the last letter only.
                let n = name.chars().count();
                if n > 1 && !name.contains('_') {
                    self.i -= n - 1;
                    return Part::Letters(name.chars().take(1).collect());
                }
                Part::Letters(name)
            }
            c => {
                self.i += 1;
                Part::Plain(c.into())
            }
        }
    }
}

/// Without the brackets around all of it
fn bare(p: Part) -> Part {
    if let Part::Inside('(', p, ')') = p { *p } else { p }
}
fn one(mut v: Vec<Part>) -> Part {
    if v.len() == 1 && let Some(p) = v.pop() { p } else { Part::Row(v) }
}

fn read(t: &str) -> Part {
    let mut r = Read { t: t.chars().collect(), i: 0, depth: 0, bars: 0 };
    let mut out = vec![];
    loop {
        out.push(r.row());
        // A bracket that was never opened
        let Some(c) = r.next() else { break };
        r.i += 1;
        out.push(Part::Plain(c.into()));
    }
    one(out)
}

/// The inside of a formula for LaTeX
pub fn latex(t: &str) -> String {
    let mut s = String::new();
    write_latex(&read(t), &mut s);
    // Only a letter behind a command needs a blank: \pi x
    let mut out = String::new();
    let mut parts = s.split(' ').filter(|p| !p.is_empty()).peekable();
    while let Some(p) = parts.next() {
        out.push_str(p);
        let command = p.rfind('\\').is_some_and(|i| i + 1 < p.len() && p[i + 1..].chars().all(|c| c.is_ascii_alphabetic()));
        if command && parts.peek().is_some_and(|n| n.starts_with(|c: char| c.is_ascii_alphabetic())) {
            out.push(' ');
        }
    }
    out
}

fn is_tall(p: &Part) -> bool {
    match p {
        Part::Fraction(..) => true,
        Part::Power(a, _) => is_tall(a),
        Part::Root(_, a) | Part::Inside(_, a, _) => is_tall(a),
        Part::Row(v) => v.iter().any(is_tall),
        _ => false,
    }
}

fn write_latex(p: &Part, s: &mut String) {
    let braces = |p: &Part, s: &mut String| {
        s.push('{');
        write_latex(p, s);
        while s.ends_with(' ') {
            s.pop();
        }
        s.push('}');
    };
    match p {
        Part::Plain(t) if t.chars().count() > 1 && t.chars().all(char::is_alphabetic) => {
            const KNOWN: [&str; 12] = ["sin", "cos", "tan", "cot", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh", "ln", "log"];
            if KNOWN.contains(&&t[..]) { let _ = write!(s, "\\{t} "); } else { let _ = write!(s, "\\mathrm{{{t}}}"); }
        }
        Part::Plain(t) | Part::Letters(t) => {
            if let Some((a, b)) = t.split_once('_') {
                let _ = write!(s, "{}_{{{}}}", latex_signs(a), latex_signs(b));
            } else {
                s.push_str(&latex_signs(t));
            }
        }
        Part::Sign(c) => {
            s.push_str(&match c {
                '∖' => "\\setminus ".to_string(),
                c => latex_signs(&c.to_string()),
            });
        }
        Part::Fraction(a, b) => {
            s.push_str("\\frac");
            braces(a, s);
            braces(b, s);
        }
        Part::Power(a, b) => {
            // TeX refuses a second exponent.
            if matches!(**a, Part::Power(..) | Part::Row(_)) { braces(a, s) } else { write_latex(a, s) }
            s.push('^');
            braces(b, s);
        }
        Part::Root(n, a) => {
            s.push_str("\\sqrt");
            if let Some(n) = n {
                let _ = write!(s, "[{n}]");
            }
            braces(a, s);
        }
        Part::Inside(a, p, b) => {
            let sign = |c: char| if matches!(c, '{' | '}') { format!("\\{c}") } else { c.to_string() };
            let tall = is_tall(p);
            let _ = write!(s, "{}{}", if tall { "\\left" } else { "" }, sign(*a));
            write_latex(p, s);
            let _ = write!(s, "{}{}", if tall { "\\right" } else { "" }, sign(*b));
        }
        Part::Row(v) => v.iter().for_each(|p| write_latex(p, s)),
    }
}

/// A formula with its size: how wide it is, and how far it reaches above and below the line it stands on
#[derive(Clone, Debug, Default)]
pub struct Set {
    pub width: f64,
    pub up: f64,
    pub down: f64,
    /// Texts and lines, seen from the left end of that line
    items: Vec<Item>,
}
#[derive(Clone, Debug)]
enum Item {
    Text { at: [f64; 2], size: f64, slanted: bool, width: f64, t: String },
    Line { points: Vec<[f64; 2]>, width: f64 },
}

/// The font of formulas. The widths below are those of the first ones; others are made as wide.
pub const FONT: &str = "'Times New Roman', Times, 'Liberation Serif', 'Noto Serif', serif";

/// The width of a sign in thousandths of its size
fn wide(c: char, slanted: bool) -> f64 {
    const SMALL: [[u16; 26]; 2] = [
        [444, 500, 444, 500, 444, 333, 500, 500, 278, 278, 500, 278, 778, 500, 500, 500, 500, 333, 389, 278, 500, 500, 722, 500, 500, 444],
        [500, 500, 444, 500, 444, 278, 500, 500, 278, 278, 444, 278, 722, 500, 500, 500, 500, 389, 389, 278, 500, 444, 667, 444, 444, 389],
    ];
    const LARGE: [[u16; 26]; 2] = [
        [722, 667, 667, 722, 611, 556, 722, 722, 333, 389, 722, 611, 889, 722, 722, 556, 722, 667, 556, 611, 722, 722, 944, 722, 722, 611],
        [611, 611, 667, 722, 611, 611, 722, 722, 333, 444, 667, 556, 833, 667, 722, 611, 722, 611, 500, 556, 722, 611, 833, 611, 556, 556],
    ];
    let k = usize::from(slanted);
    f64::from(match c {
        'a'..='z' => SMALL[k][c as usize - 'a' as usize],
        'A'..='Z' => LARGE[k][c as usize - 'A' as usize],
        '(' | ')' => 333,
        '{' | '}' => 480,
        '|' => 200,
        '·' | '.' | ',' | '′' => 250,
        ';' | ':' => 278,
        '°' => 400,
        '…' => 1000,
        '∞' => 713,
        '+' | '−' | '=' | '<' | '>' | '≈' | '≤' | '≥' | '≠' => 564,
        '→' => 1000,
        'ℝ' | 'ℤ' | '∈' | '∨' | '∧' | '∪' | '∖' | '∅' => 680,
        _ => 500,
    })
}

impl Set {
    fn text(t: &str, size: f64, slanted: bool) -> Set {
        let width = t.chars().map(|c| wide(c, slanted)).sum::<f64>() * size / 1000.0;
        Set { width, up: 0.7 * size, down: 0.22 * size, items: vec![Item::Text { at: [0.0, 0.0], size, slanted, width, t: t.into() }] }
    }
    fn space(width: f64) -> Set {
        Set { width, ..Set::default() }
    }
    /// Puts another one into it, with its left end at a place.
    fn put(&mut self, s: Set, x: f64, y: f64) {
        self.width = self.width.max(x + s.width);
        self.up = self.up.max(s.up - y);
        self.down = self.down.max(s.down + y);
        self.items.extend(s.items.into_iter().map(|i| match i {
            Item::Text { at, size, slanted, width, t } => Item::Text { at: [at[0] + x, at[1] + y], size, slanted, width, t },
            Item::Line { points, width } => Item::Line { points: points.into_iter().map(|p| [p[0] + x, p[1] + y]).collect(), width },
        }));
    }
    /// Puts another one on its right side.
    fn add(&mut self, s: Set) {
        let x = self.width;
        self.put(s, x, 0.0);
    }

    fn of(p: &Part, size: f64) -> Set {
        match p {
            Part::Plain(t) if t == "·" => {
                let mut s = Set::space(0.08 * size);
                s.add(Set::text(t, size, false));
                s.width += 0.08 * size;
                s
            }
            Part::Plain(t) => {
                let mut s = Set::text(t, size, false);
                // sin x, but nothing after a digit
                if t.chars().count() > 1 && t.chars().all(char::is_alphabetic) {
                    s.width += 0.04 * size;
                }
                s
            }
            Part::Letters(t) => match t.split_once('_') {
                Some((a, b)) => {
                    let mut s = Set::text(a, size, true);
                    let x = s.width;
                    s.put(Set::text(b, 0.7 * size, false), x, 0.2 * size);
                    s
                }
                None => Set::text(t, size, !matches!(t.chars().next(), Some('Α'..='Ω'))),
            },
            Part::Sign(c) => {
                let (before, after) = if matches!(c, ',' | ';' | ':') { (0.0, 0.3) } else { (0.25, 0.25) };
                let mut s = Set::space(before * size);
                s.add(Set::text(&c.to_string(), size, false));
                s.width += after * size;
                s
            }
            Part::Fraction(a, b) => {
                let (a, b) = (Set::of(a, 0.86 * size), Set::of(b, 0.86 * size));
                // The bar is as high as a minus.
                let (bar, line, gap) = (-0.26 * size, 0.055 * size, 0.14 * size);
                let side = 0.08 * size;
                let w = a.width.max(b.width) + 0.24 * size;
                let mut s = Set::space(w + 2.0 * side);
                let (x, y) = (side + 0.5 * (w - a.width), bar - gap - a.down.min(0.2 * size));
                s.put(a, x, y);
                let (x, y) = (side + 0.5 * (w - b.width), bar + gap + b.up);
                s.put(b, x, y);
                s.items.push(Item::Line { points: vec![[side, bar], [side + w, bar]], width: line });
                s
            }
            Part::Power(a, b) => {
                let (mut s, b) = (Set::of(a, size), Set::of(b, 0.7 * size));
                let (x, y) = (s.width + 0.03 * size, -(s.up - 0.3 * size).max(0.36 * size) - b.down.max(0.0) + 0.16 * size);
                s.put(b, x, y);
                s
            }
            Part::Root(n, a) => {
                let a = Set::of(a, size);
                let (up, down) = (a.up.max(0.7 * size) + 0.12 * size, a.down.max(0.05 * size));
                let line = 0.05 * size;
                let (hook, mut x) = (0.5 * size, 0.0);
                let mut s = Set::default();
                if let Some(n) = n {
                    let n = Set::text(n, 0.6 * size, false);
                    x = (n.width - 0.22 * size).max(0.0);
                    s.put(n, 0.0, down - 0.5 * (up + down) - 0.06 * size);
                }
                let (w, low) = (a.width, down - 0.5 * (up + down));
                s.items.push(Item::Line { points: vec![[x + 0.06 * size, low + 0.04 * size], [x + 0.16 * size, low], [x + 0.3 * size, down], [x + hook, -up], [x + hook + w + 0.08 * size, -up]], width: line });
                s.put(a, x + hook + 0.04 * size, 0.0);
                (s.width, s.up, s.down) = (x + hook + w + 0.12 * size, up + line, down);
                s
            }
            Part::Inside(a, p, b) => {
                let p = Set::of(p, size);
                let (up, down) = (p.up, p.down);
                // Around a fraction, the brackets are drawn.
                let tall = up + down > 1.25 * size;
                let bracket = |c: char| {
                    if !tall {
                        return Set::text(&c.to_string(), size, false);
                    }
                    let (w, top, low) = (if c == '|' { 0.2 } else { 0.32 } * size, -up, down);
                    let mut s = Set { width: w, up, down, items: vec![] };
                    // Half of an ellipse with a few corners
                    let points = match c {
                        '|' => vec![[0.5 * w, top], [0.5 * w, low]],
                        c => (0..=12).map(|i| {
                            let t = std::f64::consts::PI * (f64::from(i) / 12.0 - 0.5);
                            let x = if matches!(c, '(' | '{') { 0.85 - 0.6 * t.cos() } else { 0.15 + 0.6 * t.cos() };
                            [x * w, 0.5 * (top + low) + 0.5 * (low - top) * t.sin()]
                        }).collect(),
                    };
                    s.items.push(Item::Line { points, width: 0.055 * size });
                    s
                };
                let (l, r) = (bracket(*a), bracket(*b));
                let mut s = Set::default();
                s.add(l);
                s.add(p);
                s.add(r);
                s
            }
            Part::Row(v) => {
                let mut s = Set::default();
                v.iter().for_each(|p| s.add(Set::of(p, size)));
                s
            }
        }
    }

    /// Writes it as SVG with its left end at (x, y).
    pub fn svg(&self, out: &mut String, x: f64, y: f64, color: &str) {
        for i in &self.items {
            match i {
                Item::Text { at, size, slanted, width, t } => {
                    let _ = write!(out, "<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{size:.2}\" fill=\"{color}\"{}", x + at[0], y + at[1], if *slanted { " font-style=\"italic\"" } else { "" });
                    // A font with other widths is made to fit. A single sign has no spaces that could change.
                    let _ = write!(out, " textLength=\"{width:.2}\" lengthAdjust=\"spacingAndGlyphs\">");
                    escape(out, t);
                    out.push_str("</text>");
                }
                Item::Line { points, width } => {
                    let _ = write!(out, "<path d=\"");
                    for (i, p) in points.iter().enumerate() {
                        let _ = write!(out, "{}{:.2} {:.2}", if i == 0 { "M" } else { "L" }, x + p[0], y + p[1]);
                    }
                    let _ = write!(out, "\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{width:.2}\" stroke-linejoin=\"round\" stroke-linecap=\"round\"/>");
                }
            }
        }
    }
}

/// Sets a formula in a size.
pub fn set(t: &str, size: f64) -> Set {
    Set::of(&read(t), size)
}

/// A formula alone as an SVG picture. Its baseline is `down` above the lower edge: the first number is that part of the height
/// in thousandths of the size, so that a page can put it into a line of text.
pub fn svg(t: &str, size: f64, color: &str) -> (f64, String) {
    let s = set(t, size);
    let (w, up, down) = (s.width + 2.0, s.up + 1.0, s.down + 1.0);
    let mut o = String::new();
    let _ = write!(o, "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.1}\" height=\"{:.1}\" viewBox=\"0 0 {w:.1} {:.1}\" font-family=\"{FONT}\">", up + down, up + down);
    s.svg(&mut o, 1.0, up, color);
    o.push_str("</svg>");
    (down / size, o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_latex() {
        for (t, l) in [
            ("−2√3/9", "-\\frac{2\\sqrt{3}}{9}"),
            ("e^(−1/2)", "e^{-\\frac{1}{2}}"),
            ("x² + 2x − 1", "x^{2}+2x-1"),
            ("(x + 1)/(x − 1)²", "\\frac{x+1}{(x-1)^{2}}"),
            ("−3∛4", "-3\\sqrt[3]{4}"),
            ("2·⁴√5", "2\\cdot\\sqrt[4]{5}"),
            ("√(x² − 1)/2 + 3π/4", "\\frac{\\sqrt{x^{2}-1}}{2}+\\frac{3\\pi}{4}"),
            ("sin²(x) + ln(2)/x", "\\sin^{2}(x)+\\frac{\\ln(2)}{x}"),
            ("π^(−1/(π − 1))", "\\pi^{-\\frac{1}{\\pi-1}}"),
            ("|x| − ||x| − 1|", "|x|-||x|-1|"),
            ("ax²", "ax^{2}"),
            ("(1/2)^x", "\\left(\\frac{1}{2}\\right)^{x}"),
            ("−∞", "-\\infty"),
            ("1/2·x", "\\frac{1}{2}\\cdot x"),
            ("ℝ ∖ {−1; 1}", "\\mathbb{R}\\setminus\\{-1;1\\}"),
        ] {
            assert_eq!(latex(t), l, "{t}");
        }
    }

    /// No text makes it stop or lose a sign, and all sizes are numbers.
    #[test]
    fn everything_can_be_set() {
        let mut c = crate::algebra::check::Chance(77);
        let signs: Vec<char> = "x1a2π()|/√∛²³⁴^+−·= ,;{}sinl_°′∞.…e⁻≤∨".chars().collect();
        for _ in 0..4000 {
            let t: String = (0..c.next(24)).map(|_| signs[c.next(signs.len() as u64) as usize]).collect();
            let s = set(&t, 16.0);
            assert!(s.width.is_finite() && s.up.is_finite() && s.down.is_finite(), "{t}");
            let _ = latex(&t);
        }
        let _ = (latex(&"(".repeat(100_000)), set(&"√".repeat(3000), 16.0));
    }
}
