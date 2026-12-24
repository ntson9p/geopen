//! Drawing commands. The views write them, a browser canvas, Core Graphics or the SVG
//! writer below executes them. One flat `f32` list keeps the bridge to the host cheap.

use std::fmt::Write;

/// Operation codes in [`DrawList::ops`], followed by their arguments.
pub mod code {
    pub const BEGIN: f32 = 0.0;
    /// x y
    pub const MOVE: f32 = 1.0;
    /// x y
    pub const LINE: f32 = 2.0;
    /// cx cy rx ry rotation start end; clockwise on screen when end > start
    pub const ARC: f32 = 3.0;
    pub const CLOSE: f32 = 4.0;
    /// rgb alpha
    pub const FILL: f32 = 5.0;
    /// rgb alpha width dash
    pub const STROKE: f32 = 6.0;
    /// x y size rgb alpha anchor halo index
    pub const TEXT: f32 = 7.0;
    /// rgb alpha cx cy r: fill that is lighter at the upper left, for spheres
    pub const BALL: f32 = 8.0;
}

/// Lengths of dashes and gaps for a line width of one pixel and up.
pub fn dash_pattern(dash: u8, width: f32) -> [f32; 2] {
    let w = width.max(1.0);
    match dash {
        1 => [3.0 + 2.0 * w, 2.5 + 1.5 * w],
        2 => [0.1, 2.0 * w + 1.0],
        _ => [0.0, 0.0],
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub paper: u32,
    pub ink: u32,
    pub grid: u32,
    pub axis: u32,
    pub accent: u32,
}

pub const LIGHT: Theme =
    Theme { dark: false, paper: 0xffffff, ink: 0x212529, grid: 0xe3e6ea, axis: 0x5c6670, accent: 0x1a73e8 };
pub const DARK: Theme =
    Theme { dark: true, paper: 0x14171b, ink: 0xe6e9ed, grid: 0x2a3037, axis: 0x8d97a3, accent: 0x7db4ff };

impl Theme {
    /// Object colours are chosen for white paper; dark ones become light on dark paper.
    pub fn color(&self, c: u32) -> u32 {
        if !self.dark {
            return c;
        }
        let ch = [(c >> 16) & 255, (c >> 8) & 255, c & 255].map(|v| v as f32 / 255.0);
        let l = 0.3 * ch[0] + 0.55 * ch[1] + 0.15 * ch[2];
        let k = ((0.62 - l) / (1.0 - l).max(0.05)).clamp(0.0, 1.0);
        ch.iter().fold(0, |a, v| a << 8 | ((v + (1.0 - v) * k) * 255.0).round() as u32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Debug, Default)]
pub struct DrawList {
    pub ops: Vec<f32>,
    pub texts: Vec<String>,
}

impl DrawList {
    pub fn clear(&mut self) {
        self.ops.clear();
        self.texts.clear();
    }
    pub fn begin(&mut self) {
        self.ops.push(code::BEGIN);
    }
    pub fn mv(&mut self, p: [f64; 2]) {
        self.ops.extend([code::MOVE, p[0] as f32, p[1] as f32]);
    }
    pub fn ln(&mut self, p: [f64; 2]) {
        self.ops.extend([code::LINE, p[0] as f32, p[1] as f32]);
    }
    pub fn arc(&mut self, c: [f64; 2], rx: f64, ry: f64, rot: f64, a: f64, b: f64) {
        self.ops.push(code::ARC);
        self.ops.extend([c[0], c[1], rx, ry, rot, a, b].map(|v| v as f32));
    }
    pub fn close(&mut self) {
        self.ops.push(code::CLOSE);
    }
    pub fn poly(&mut self, p: &[[f64; 2]], closed: bool) {
        for (i, &q) in p.iter().enumerate() {
            if i == 0 { self.mv(q) } else { self.ln(q) }
        }
        if closed {
            self.close();
        }
    }
    pub fn fill(&mut self, color: u32, alpha: f32) {
        self.ops.extend([code::FILL, color as f32, alpha]);
    }
    pub fn stroke(&mut self, color: u32, alpha: f32, width: f32, dash: u8) {
        self.ops.extend([code::STROKE, color as f32, alpha, width, dash as f32]);
    }
    pub fn ball(&mut self, color: u32, alpha: f32, c: [f64; 2], r: f64) {
        self.ops.extend([code::BALL, color as f32, alpha, c[0] as f32, c[1] as f32, r as f32]);
    }
    pub fn line(&mut self, a: [f64; 2], b: [f64; 2], color: u32, alpha: f32, width: f32, dash: u8) {
        self.begin();
        self.mv(a);
        self.ln(b);
        self.stroke(color, alpha, width, dash);
    }
    pub fn dot(&mut self, c: [f64; 2], r: f64) {
        self.begin();
        self.arc(c, r, r, 0.0, 0.0, std::f64::consts::TAU);
    }
    /// Text whose vertical middle is at `p`. `_{…}` is set as a subscript.
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, p: [f64; 2], size: f32, color: u32, alpha: f32, a: Anchor, halo: bool, s: &str) {
        self.ops.extend([
            code::TEXT, p[0] as f32, p[1] as f32, size, color as f32, alpha, a as u8 as f32,
            halo as u8 as f32, self.texts.len() as f32,
        ]);
        self.texts.push(s.into());
    }

    /// The same picture as a stand-alone SVG file.
    /// The drawing as a TikZ picture for LaTeX. 40 pixels are one centimetre.
    pub fn to_tikz(&self, w: f64, h: f64) -> String {
        let n = |v: f64| {
            let r = (v * 1000.0).round() / 1000.0;
            if r == 0.0 { 0.0 } else { r }
        };
        let pt = |x: f64, y: f64| format!("({},{})", n(x / 40.0), n((h - y) / 40.0));
        let mut body = String::new();
        let mut colors: Vec<u32> = vec![];
        let mut path = String::new();
        let mut open = false;
        let mut i = 0;
        let o = &self.ops;
        let f = |v: f32| v as f64;
        let mut color = |c: f32| {
            let c = c as u32;
            let k = colors.iter().position(|&x| x == c).unwrap_or_else(|| {
                colors.push(c);
                colors.len() - 1
            });
            format!("geo{}", (b'A' + (k % 26) as u8) as char).repeat(k / 26 + 1)
        };
        while i < o.len() {
            let a = &o[i + 1..];
            match o[i] {
                code::BEGIN => {
                    path.clear();
                    open = false;
                    i += 1;
                }
                code::MOVE => {
                    let _ = write!(path, " {}", pt(f(a[0]), f(a[1])));
                    open = true;
                    i += 3;
                }
                code::LINE => {
                    let _ = write!(path, "{} {}", if open { " --" } else { "" }, pt(f(a[0]), f(a[1])));
                    open = true;
                    i += 3;
                }
                code::ARC => {
                    let [cx, cy, rx, ry, rot, s0, s1] = [0, 1, 2, 3, 4, 5, 6].map(|k| f(a[k]));
                    let (sr, cr) = rot.sin_cos();
                    let at = |x: f64, y: f64| pt(cx + x * cr - y * sr, cy + x * sr + y * cr);
                    let _ = write!(path, "{} {}", if open { " --" } else { "" }, at(rx * s0.cos(), ry * s0.sin()));
                    // A quarter of an ellipse is one Bézier curve.
                    let k = ((s1 - s0).abs() / 1.6).ceil().max(1.0);
                    let d = (s1 - s0) / k;
                    let m = 4.0 / 3.0 * (d / 4.0).tan();
                    for j in 0..k as usize {
                        let (p, q) = (s0 + d * j as f64, s0 + d * (j + 1) as f64);
                        let _ = write!(
                            path, " .. controls {} and {} .. {}",
                            at(rx * (p.cos() - m * p.sin()), ry * (p.sin() + m * p.cos())),
                            at(rx * (q.cos() + m * q.sin()), ry * (q.sin() - m * q.cos())),
                            at(rx * q.cos(), ry * q.sin())
                        );
                    }
                    open = true;
                    i += 8;
                }
                code::CLOSE => {
                    path.push_str(" -- cycle");
                    i += 1;
                }
                code::FILL => {
                    let c = color(a[0]);
                    let _ = writeln!(body, "\\fill[{c}, opacity={}]{path};", n(f(a[1])));
                    i += 3;
                }
                code::BALL => {
                    let c = color(a[0]);
                    let _ = writeln!(body, "\\fill[{c}, opacity={}]{path};", n(f(a[1])));
                    i += 6;
                }
                code::STROKE => {
                    let c = color(a[0]);
                    let _ = write!(body, "\\draw[{c}, line width={}pt", n(f(a[2]) * 0.6));
                    if a[1] < 1.0 {
                        let _ = write!(body, ", opacity={}", n(f(a[1])));
                    }
                    let [on, off] = dash_pattern(a[3] as u8, a[2]);
                    if off > 0.0 {
                        let _ = write!(body, ", dash pattern=on {}pt off {}pt", n(f(on) * 0.6), n(f(off) * 0.6));
                    }
                    let _ = writeln!(body, "]{path};");
                    i += 5;
                }
                code::TEXT => {
                    let c = color(a[3]);
                    let side = ["right", "", "left"][(a[5] as usize).min(2)];
                    let at = match side {
                        "right" => "anchor=west, ",
                        "left" => "anchor=east, ",
                        _ => "",
                    };
                    let text = self.texts.get(a[7] as usize).map(|t| latex(t)).unwrap_or_default();
                    let size = n(f(a[2]) * 0.68);
                    let _ = writeln!(
                        body, "\\node[{at}{c}, inner sep=1pt, align=left, font=\\fontsize{{{size}}}{{{}}}\\selectfont] at {} {{{text}}};",
                        n(f(a[2]) * 0.8), pt(f(a[0]), f(a[1]))
                    );
                    i += 9;
                }
                _ => break,
            }
        }
        let mut s = String::from("% \\usepackage{tikz}\n\\begin{tikzpicture}[line cap=round, line join=round]\n");
        for (k, c) in colors.iter().enumerate() {
            let name = format!("geo{}", (b'A' + (k % 26) as u8) as char).repeat(k / 26 + 1);
            let _ = writeln!(s, "\\definecolor{{{name}}}{{HTML}}{{{c:06X}}}");
        }
        let _ = writeln!(s, "\\clip (0,0) rectangle ({},{});", n(w / 40.0), n(h / 40.0));
        s.push_str(&body);
        s.push_str("\\end{tikzpicture}\n");
        s
    }

    pub fn to_svg(&self, w: f64, h: f64, t: &Theme) -> String {
        let mut s = String::new();
        let _ = write!(
            s,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" \
             font-family=\"system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif\">\
             <rect width=\"100%\" height=\"100%\" fill=\"#{:06x}\"/>",
            t.paper
        );
        let n = |v: f32| {
            let r = (v * 100.0).round() / 100.0;
            if r == 0.0 { 0.0 } else { r }
        };
        let mut path = String::new();
        let mut open = false;
        let mut i = 0;
        let o = &self.ops;
        while i < o.len() {
            let a = &o[i + 1..];
            match o[i] {
                code::BEGIN => {
                    path.clear();
                    open = false;
                    i += 1;
                }
                code::MOVE => {
                    let _ = write!(path, "M{} {}", n(a[0]), n(a[1]));
                    open = true;
                    i += 3;
                }
                code::LINE => {
                    let _ = write!(path, "{}{} {}", if open { 'L' } else { 'M' }, n(a[0]), n(a[1]));
                    open = true;
                    i += 3;
                }
                code::ARC => {
                    let (cx, cy, rx, ry, rot, s0, s1) = (a[0], a[1], a[2], a[3], a[4], a[5], a[6]);
                    let at = |t: f32| {
                        let (x, y) = (rx * t.cos(), ry * t.sin());
                        (cx + x * rot.cos() - y * rot.sin(), cy + x * rot.sin() + y * rot.cos())
                    };
                    let (x, y) = at(s0);
                    let _ = write!(path, "{}{} {}", if open { 'L' } else { 'M' }, n(x), n(y));
                    let k = ((s1 - s0).abs() / 3.0).ceil().max(1.0);
                    for j in 1..=k as usize {
                        let (x, y) = at(s0 + (s1 - s0) * j as f32 / k);
                        let _ = write!(
                            path, "A{} {} {} 0 {} {} {}",
                            n(rx), n(ry), n(rot.to_degrees()), (s1 > s0) as u8, n(x), n(y)
                        );
                    }
                    open = true;
                    i += 8;
                }
                code::CLOSE => {
                    path.push('Z');
                    i += 1;
                }
                code::FILL => {
                    let _ = write!(s, "<path d=\"{path}\" fill=\"#{:06x}\"", a[0] as u32);
                    if a[1] < 1.0 {
                        let _ = write!(s, " fill-opacity=\"{}\"", n(a[1]));
                    }
                    s.push_str("/>");
                    i += 3;
                }
                code::BALL => {
                    let id = i;
                    let _ = write!(
                        s,
                        "<radialGradient id=\"b{id}\" gradientUnits=\"userSpaceOnUse\" cx=\"{}\" cy=\"{}\" r=\"{}\" \
                         fx=\"{}\" fy=\"{}\"><stop offset=\"0\" stop-color=\"#{c:06x}\" stop-opacity=\"{}\"/>\
                         <stop offset=\"1\" stop-color=\"#{c:06x}\" stop-opacity=\"{}\"/></radialGradient>\
                         <path d=\"{path}\" fill=\"url(#b{id})\"/>",
                        n(a[2]), n(a[3]), n(a[4]), n(a[2] - a[4] * 0.35), n(a[3] - a[4] * 0.35),
                        n(a[1] * 0.35), n(a[1] * 1.6).min(1.0), c = a[0] as u32
                    );
                    i += 6;
                }
                code::STROKE => {
                    let _ = write!(
                        s, "<path d=\"{path}\" fill=\"none\" stroke=\"#{:06x}\" stroke-width=\"{}\" \
                            stroke-linecap=\"round\" stroke-linejoin=\"round\"", a[0] as u32, n(a[2])
                    );
                    if a[1] < 1.0 {
                        let _ = write!(s, " stroke-opacity=\"{}\"", n(a[1]));
                    }
                    if a[3] > 0.0 {
                        let [x, y] = dash_pattern(a[3] as u8, a[2]);
                        let _ = write!(s, " stroke-dasharray=\"{} {}\"", n(x), n(y));
                    }
                    s.push_str("/>");
                    i += 5;
                }
                code::TEXT => {
                    let anchor = ["start", "middle", "end"][(a[5] as usize).min(2)];
                    let _ = write!(
                        s, "<text x=\"{}\" y=\"{}\" font-size=\"{}\" fill=\"#{:06x}\" text-anchor=\"{anchor}\"",
                        n(a[0]), n(a[1] + a[2] * 0.35), n(a[2]), a[3] as u32
                    );
                    if a[4] < 1.0 {
                        let _ = write!(s, " fill-opacity=\"{}\"", n(a[4]));
                    }
                    if a[6] > 0.0 {
                        let _ = write!(
                            s, " paint-order=\"stroke\" stroke=\"#{:06x}\" stroke-width=\"3\" stroke-linejoin=\"round\"",
                            t.paper
                        );
                    }
                    s.push('>');
                    let d = a[2] * 0.25;
                    for (i, line) in self.texts[a[7] as usize].split('\n').enumerate() {
                        if i > 0 {
                            let _ = write!(s, "<tspan x=\"{}\" dy=\"{}\">", n(a[0]), n(a[2] * 1.3));
                        }
                        for (sub, part) in subscripts(line) {
                            let mut e = String::new();
                            escape(&mut e, part);
                            if sub {
                                let _ = write!(
                                    s, "<tspan dy=\"{0}\" font-size=\"{1}\">{e}</tspan><tspan dy=\"-{0}\">\u{200b}</tspan>",
                                    n(d), n(a[2] * 0.7)
                                );
                            } else {
                                s.push_str(&e);
                            }
                        }
                        if i > 0 {
                            s.push_str("</tspan>");
                        }
                    }
                    s.push_str("</text>");
                    i += 9;
                }
                _ => break,
            }
        }
        s.push_str("</svg>");
        s
    }
}

fn escape(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
}

/// A name as text with a subscript: `A_12'` becomes `A_{12}'`.
pub fn marked(name: &str) -> String {
    let Some((a, b)) = name.split_once('_') else { return name.into() };
    let n = b.find('\'').unwrap_or(b.len());
    format!("{a}_{{{}}}{}", &b[..n], &b[n..])
}

/// Splits `A_{12}'` into `A`, subscript `12` and `'`.
pub fn subscripts(s: &str) -> Vec<(bool, &str)> {
    let mut out = vec![];
    let mut rest = s;
    while let Some(i) = rest.find("_{") {
        let Some(n) = rest[i..].find('}') else { break };
        if i > 0 {
            out.push((false, &rest[..i]));
        }
        out.push((true, &rest[i + 2..i + n]));
        rest = &rest[i + n + 1..];
    }
    if !rest.is_empty() {
        out.push((false, rest));
    }
    out
}

/// Rough width of a text, enough to find a label under the pointer.
/// A label for LaTeX: names and numbers as formulas, everything else as text.
fn latex(t: &str) -> String {
    let word = t.split(|c: char| !c.is_alphabetic()).any(|w| w.chars().count() > 2 && w.is_ascii() || w.chars().any(|c| c.is_alphabetic() && !c.is_ascii() && !('α'..='ω').contains(&c)));
    const GREEK: [&str; 25] = [
        "alpha", "beta", "gamma", "delta", "varepsilon", "zeta", "eta", "theta", "iota", "kappa", "lambda", "mu", "nu", "xi", "o", "pi",
        "rho", "varsigma", "sigma", "tau", "upsilon", "varphi", "chi", "psi", "omega",
    ];
    let one = |c: char, out: &mut String| match c {
        '−' => out.push(if word { '–' } else { '-' }),
        '°' if word => out.push_str("$^\\circ$"),
        '°' => out.push_str("^\\circ "),
        '²' if word => out.push_str("$^2$"),
        '²' => out.push_str("^2"),
        '³' if word => out.push_str("$^3$"),
        '³' => out.push_str("^3"),
        'α'..='ω' => {
            let g = GREEK[(c as usize - 'α' as usize).min(24)];
            out.push_str(&if word { format!("$\\{g}$") } else { format!("\\{g} ") });
        }
        '\\' => out.push_str(if word { "\\textbackslash{}" } else { "\\backslash " }),
        '#' | '$' | '%' | '&' => {
            out.push('\\');
            out.push(c);
        }
        '_' if word => out.push_str("\\_"),
        '~' | '^' => out.push_str(if word { "\\textasciitilde{}" } else { "\\sim " }),
        '{' | '}' if word => {
            out.push('\\');
            out.push(c);
        }
        '\n' => out.push_str(if word { "\\\\ " } else { "$\\\\ $" }),
        _ => out.push(c),
    };
    let mut s = String::new();
    if word {
        // Subscripts stay formulas.
        for (sub, p) in subscripts(t) {
            if sub {
                s.push_str(&format!("$_{{{p}}}$"));
            } else {
                p.chars().for_each(|c| one(c, &mut s));
            }
        }
        return s;
    }
    t.chars().for_each(|c| one(c, &mut s));
    format!("${s}$")
}

pub fn text_width(s: &str, size: f64) -> f64 {
    s.split('\n')
        .map(|l| subscripts(l).iter().map(|(sub, t)| t.chars().count() as f64 * if *sub { 0.42 } else { 0.58 }).sum::<f64>())
        .fold(0.0, f64::max)
        * size
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_of_every_command() {
        let mut d = DrawList::default();
        d.begin();
        d.mv([0.0, 0.0]);
        d.ln([5.0, 5.0]);
        d.arc([5.0, 5.0], 3.0, 2.0, 0.5, 0.0, 6.0);
        d.close();
        d.fill(0xff0000, 0.5);
        d.stroke(0x00ff00, 1.0, 2.0, 1);
        d.ball(0xff, 0.4, [1.0, 1.0], 4.0);
        d.text([1.0, 2.0], 14.0, 0, 1.0, Anchor::Middle, true, "A_{1} < B & \"c\"\nx");
        let s = d.to_svg(10.0, 10.0, &LIGHT);
        assert!(s.contains("A<tspan") && s.contains("&lt; B &amp;") && s.ends_with("</text></svg>"));
        assert!(!s.contains("NaN"));
    }

    #[test]
    fn dark_theme_keeps_colors_readable() {
        assert_eq!(LIGHT.color(0x123456), 0x123456);
        assert_eq!(DARK.color(0xffffff), 0xffffff);
        let c = DARK.color(0);
        assert!(c & 255 > 150);
    }
}
