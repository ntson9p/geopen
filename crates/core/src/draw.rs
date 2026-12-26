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
        // The same path as polylines: TeX knows no length beyond 5.75 m, so parts far
        // outside the picture have to be cut off, and what is all outside is left out.
        let mut flat: Vec<Vec<[f64; 2]>> = vec![];
        let mut i = 0;
        let o = &self.ops;
        let f = |v: f32| v as f64;
        let cut = |path: &str, flat: &[Vec<[f64; 2]>], closed: bool| -> Option<String> {
            const M: f64 = 60.0;
            let all = || flat.iter().flatten();
            let out = |k: usize, max: f64| all().all(|p| p[k] < -M) || all().all(|p| p[k] > max + M);
            if out(0, w) || out(1, h) {
                return None; // also if there is nothing at all
            }
            if all().all(|p| p[0].abs() < 8000.0 && p[1].abs() < 8000.0) {
                return Some(path.into());
            }
            let mut s = String::new();
            for l in flat {
                for part in clip(l, [-M, -M, w + M, h + M], closed) {
                    for (k, p) in part.iter().enumerate() {
                        let _ = write!(s, "{} {}", if k > 0 { " --" } else { "" }, pt(p[0], p[1]));
                    }
                    if closed {
                        s.push_str(" -- cycle");
                    }
                }
            }
            (!s.is_empty()).then_some(s)
        };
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
                    flat.clear();
                    open = false;
                    i += 1;
                }
                code::MOVE => {
                    let _ = write!(path, " {}", pt(f(a[0]), f(a[1])));
                    flat.push(vec![[f(a[0]), f(a[1])]]);
                    open = true;
                    i += 3;
                }
                code::LINE => {
                    let _ = write!(path, "{} {}", if open { " --" } else { "" }, pt(f(a[0]), f(a[1])));
                    if !open {
                        flat.push(vec![]);
                    }
                    flat.last_mut().unwrap().push([f(a[0]), f(a[1])]);
                    open = true;
                    i += 3;
                }
                code::ARC => {
                    let [cx, cy, rx, ry, rot, s0, s1] = [0, 1, 2, 3, 4, 5, 6].map(|k| f(a[k]));
                    let (sr, cr) = rot.sin_cos();
                    let at = |x: f64, y: f64| pt(cx + x * cr - y * sr, cy + x * sr + y * cr);
                    let _ = write!(path, "{} {}", if open { " --" } else { "" }, at(rx * s0.cos(), ry * s0.sin()));
                    if !open {
                        flat.push(vec![]);
                    }
                    flat.last_mut().unwrap().extend((0..=256).map(|j| {
                        let (y, x) = (s0 + (s1 - s0) * j as f64 / 256.0).sin_cos();
                        [cx + rx * x * cr - ry * y * sr, cy + rx * x * sr + ry * y * cr]
                    }));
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
                    if let Some(l) = flat.last_mut()
                        && let Some(&p) = l.first()
                    {
                        l.push(p);
                    }
                    i += 1;
                }
                code::FILL => {
                    if let Some(path) = cut(&path, &flat, true) {
                        let c = color(a[0]);
                        let _ = writeln!(body, "\\fill[{c}, opacity={}]{path};", n(f(a[1])));
                    }
                    i += 3;
                }
                code::BALL => {
                    if let Some(path) = cut(&path, &flat, true) {
                        let c = color(a[0]);
                        let _ = writeln!(body, "\\fill[{c}, opacity={}]{path};", n(f(a[1])));
                    }
                    i += 6;
                }
                code::STROKE => {
                    let Some(path) = cut(&path, &flat, false) else {
                        i += 5;
                        continue;
                    };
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
                    let text = self.texts.get(a[7] as usize).map_or("", |t| t);
                    let far = 60.0 + text_width(text, f(a[2]));
                    if text.trim().is_empty() || f(a[0]) < -far || f(a[0]) > w + far || f(a[1]) < -far || f(a[1]) > h + far {
                        i += 9;
                        continue;
                    }
                    let c = color(a[3]);
                    let side = ["right", "", "left"][(a[5] as usize).min(2)];
                    let at = match side {
                        "right" => "anchor=west, ",
                        "left" => "anchor=east, ",
                        _ => "",
                    };
                    let text = latex(text);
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
        let mut s = String::from("% \\usepackage{tikz}\n");
        if self.texts.iter().flat_map(|t| t.chars()).any(|c| matches!(c, 'ă' | 'Ă' | 'đ' | 'Đ' | 'ơ' | 'Ơ' | 'ư' | 'Ư' | '\u{1ea0}'..='\u{1ef9}')) {
            s.push_str("% \\usepackage[T5]{fontenc} % Vietnamese letters\n");
        }
        if body.contains("\\mathbb") {
            s.push_str("% \\usepackage{amssymb}\n");
        }
        s.push_str("\\begin{tikzpicture}[line cap=round, line join=round]\n");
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

pub(crate) fn escape(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            // XML knows no such characters.
            c if (c as u32) < 0x20 || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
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

/// The parts of a polyline inside a box; a closed one stays one closed polygon.
fn clip(l: &[[f64; 2]], b: [f64; 4], closed: bool) -> Vec<Vec<[f64; 2]>> {
    // How far a point is inside each of the four sides
    let d = |p: [f64; 2], k: usize| if k < 2 { p[k] - b[k] } else { b[k] - p[k - 2] };
    let mix = |p: [f64; 2], q: [f64; 2], t: f64| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
    if closed {
        let mut l = l.to_vec();
        for k in 0..4 {
            let old = std::mem::take(&mut l);
            for i in 0..old.len() {
                let (p, q) = (old[i], old[(i + 1) % old.len()]);
                let (x, y) = (d(p, k), d(q, k));
                if x >= 0.0 {
                    l.push(p);
                }
                if (x >= 0.0) != (y >= 0.0) {
                    l.push(mix(p, q, x / (x - y)));
                }
            }
        }
        return if l.len() > 2 { vec![l] } else { vec![] };
    }
    let mut out: Vec<Vec<[f64; 2]>> = vec![];
    for w in l.windows(2) {
        let (mut t0, mut t1) = (0.0f64, 1.0f64);
        for k in 0..4 {
            let (x, y) = (d(w[0], k), d(w[1], k));
            match (x >= 0.0, y >= 0.0) {
                (true, true) => {}
                (false, false) => t1 = -1.0,
                (false, true) => t0 = t0.max(x / (x - y)),
                (true, false) => t1 = t1.min(x / (x - y)),
            }
        }
        if t0 > t1 {
            continue;
        }
        let q = mix(w[0], w[1], t1);
        match out.last_mut() {
            Some(l) if t0 == 0.0 && l.last() == Some(&w[0]) => l.push(q),
            _ => out.push(vec![mix(w[0], w[1], t0), q]),
        }
    }
    out
}

/// Signs that TeX's old fonts lack, as formulas.
fn sign(c: char) -> Option<&'static str> {
    const GREEK: [&str; 25] = [
        "\\alpha", "\\beta", "\\gamma", "\\delta", "\\varepsilon", "\\zeta", "\\eta", "\\theta", "\\iota", "\\kappa", "\\lambda", "\\mu",
        "\\nu", "\\xi", "o", "\\pi", "\\rho", "\\varsigma", "\\sigma", "\\tau", "\\upsilon", "\\varphi", "\\chi", "\\psi", "\\omega",
    ];
    const CAPITAL: [&str; 25] = [
        "A", "B", "\\Gamma", "\\Delta", "E", "Z", "H", "\\Theta", "I", "K", "\\Lambda", "M", "N", "\\Xi", "O", "\\Pi", "P", "", "\\Sigma", "T",
        "\\Upsilon", "\\Phi", "X", "\\Psi", "\\Omega",
    ];
    Some(match c {
        'α'..='ω' => GREEK[c as usize - 'α' as usize],
        'Α'..='Ω' => CAPITAL[c as usize - 'Α' as usize],
        '−' => "-", '<' => "<", '>' => ">", '|' => "|", '·' | '⋅' => "\\cdot", '×' => "\\times", '÷' => "\\div", '±' => "\\pm",
        '≤' => "\\leq", '≥' => "\\geq", '≠' => "\\neq", '≈' => "\\approx", '≡' => "\\equiv", '≅' => "\\cong", '∼' => "\\sim",
        '′' => "'", '∨' => "\\vee", '∧' => "\\wedge", '¬' => "\\neg", '∛' => "\\sqrt[3]{\\ }",
        '√' => "\\surd", '∞' => "\\infty", '∠' => "\\angle", '⊥' => "\\perp", '∥' => "\\parallel", '△' | '∆' => "\\triangle",
        '∈' => "\\in", '∩' => "\\cap", '∪' => "\\cup", '⊂' => "\\subset", '→' => "\\rightarrow", '←' => "\\leftarrow", '↔' => "\\leftrightarrow",
        '⇒' => "\\Rightarrow", '⇔' => "\\Leftrightarrow", 'ϕ' => "\\phi", 'ϑ' => "\\vartheta", 'ϵ' => "\\epsilon",
        '∅' => "\\emptyset", 'ℝ' => "\\mathbb{R}", 'ℤ' => "\\mathbb{Z}", 'ℚ' => "\\mathbb{Q}", 'ℕ' => "\\mathbb{N}",
        _ => return None,
    })
}

/// A label for LaTeX: names and numbers as formulas, everything else as text.
fn latex(t: &str) -> String {
    let word = t.split(|c: char| !c.is_alphabetic()).any(|w| w.chars().count() > 2 && w.is_ascii() || w.chars().any(|c| !c.is_ascii() && sign(c).is_none()));
    let lines: Vec<String> = t.split('\n').map(|l| if word { latex_text(l) } else { latex_math(l) }).collect();
    // The braces keep a following `[` or `*` from being read as part of the command.
    lines.join("\\\\{}")
}

/// The digit or sign that stands in an exponent
pub(crate) fn raised(c: char) -> Option<char> {
    "⁰¹²³⁴⁵⁶⁷⁸⁹⁻⁺".chars().position(|d| d == c).and_then(|i| "0123456789-+".chars().nth(i))
}

fn latex_text(t: &str) -> String {
    let mut s = String::new();
    let mut was = false;
    for (sub, p) in subscripts(t) {
        if sub {
            s.push_str(&format!("$_{{{}}}$", latex_signs(p)));
            continue;
        }
        for c in p.chars() {
            match raised(c) {
                Some(r) if s.ends_with("}$") && was => {
                    s.truncate(s.len() - 2);
                    s.push_str(&format!("{r}}}$"));
                    continue;
                }
                Some(r) => {
                    s.push_str(&format!("$^{{{r}}}$"));
                    was = true;
                    continue;
                }
                None => was = false,
            }
            match c {
                '−' => s.push('–'),
                '°' => s.push_str("$^\\circ$"),
                '\\' => s.push_str("\\textbackslash{}"),
                '~' => s.push_str("\\textasciitilde{}"),
                '^' => s.push_str("\\textasciicircum{}"),
                '#' | '$' | '%' | '&' | '_' | '{' | '}' => s.extend(['\\', c]),
                c if c.is_control() || matches!(c, '\u{200b}' | '\u{fffe}' | '\u{ffff}') => {}
                c => match sign(c) {
                    Some(m) => s.push_str(&format!("${m}$")),
                    None => s.push(c),
                },
            }
        }
    }
    s
}

fn latex_math(t: &str) -> String {
    let mut s = String::new();
    for (sub, p) in subscripts(t) {
        if sub {
            s.push_str(&format!("{}_{{{}}}", if s.is_empty() || s.ends_with('}') { "{}" } else { "" }, latex_signs(p)));
        } else {
            s.push_str(&latex_signs(p));
        }
    }
    if s.is_empty() { s } else { format!("${s}$") }
}

/// The inside of a formula
pub(crate) fn latex_signs(p: &str) -> String {
    let mut s = String::new();
    let mut up = false; // TeX refuses a second exponent
    let chars: Vec<char> = p.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if let Some(r) = raised(c) {
            let on = i > 0 && raised(chars[i - 1]).is_some();
            if on {
                s.pop();
            } else {
                s.push_str(if up { "{}^{" } else { "^{" });
            }
            s.extend([r, '}']);
            up = true;
            continue;
        }
        if up && matches!(c, '°' | '\'' | '′') {
            s.push_str("{}");
        }
        up = c == '°';
        match c {
            '°' => s.push_str("^\\circ "),
            '\\' => s.push_str("\\backslash "),
            '~' => s.push_str("\\mbox{\\textasciitilde}"),
            '^' => s.push_str("\\mbox{\\textasciicircum}"),
            '#' | '$' | '%' | '&' | '_' | '{' | '}' => s.extend(['\\', c]),
            // TeX leaves blanks in formulas out; around signs it sets its own.
            ' ' if i > 0 && chars[i - 1].is_alphanumeric() && chars.get(i + 1).is_some_and(|c| c.is_alphanumeric()) => s.push_str("\\ "),
            '–' | '—' | '“' | '”' | '’' | '‘' | '…' | '"' => s.push_str(&format!("\\mbox{{{c}}}")),
            c if c.is_control() || matches!(c, '\u{200b}' | '\u{fffe}' | '\u{ffff}') => {}
            c => match sign(c) {
                Some(m) => {
                    s.push_str(m);
                    s.push(' ');
                }
                None => s.push(c),
            },
        }
    }
    s
}

/// Rough width of a text, enough to find a label under the pointer.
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
    fn signs_of_algebra_in_latex() {
        assert_eq!(latex("x = π/6 + 2kπ, k ∈ ℤ"), "$x = \\pi /6 + 2k\\pi , k \\in  \\mathbb{Z} $");
        assert_eq!(latex("∅"), "$\\emptyset $");
        assert_eq!(latex("The solution is ℝ"), "The solution is $\\mathbb{R}$");
    }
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
