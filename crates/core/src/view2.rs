//! The flat view: everything that lies in the plane `z = 0`.

use crate::doc::*;
use crate::draw::*;
use crate::function::Fun;
use crate::graph;
use crate::math::*;
use crate::ops::{Kind, Op};
use crate::show;
use crate::study;
use crate::value::*;
use crate::view::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View2 {
    /// Centre of the window in construction coordinates
    pub x: f64,
    pub y: f64,
    /// Pixels per unit on the x-axis
    pub scale: f64,
    /// How much larger a unit is on the y-axis
    pub ratio: f64,
    pub w: f64,
    pub h: f64,
    /// See [`View2::resize`]
    pub frame: Option<Frame>,
}

impl Default for View2 {
    fn default() -> View2 {
        View2 { x: 0.0, y: 0.0, scale: 50.0, ratio: 1.0, w: 800.0, h: 600.0, frame: None }
    }
}

impl Proj for View2 {
    fn at(&self, p: V3) -> [f64; 2] {
        [self.w / 2.0 + (p.x - self.x) * self.scale, self.h / 2.0 - (p.y - self.y) * self.sy()]
    }
    fn window(&self) -> P2 {
        [self.w, self.h]
    }
    fn px(&self, _: V3) -> f64 {
        self.scale.max(self.sy())
    }
    fn frame(&self) -> Option<graph::Frame> {
        let (a, b) = (self.world([0.0, self.h]), self.world([self.w, 0.0]));
        Some(graph::Frame { x0: a.x, x1: b.x, y0: a.y, y1: b.y, sx: self.scale, sy: self.sy() })
    }
    fn clip(&self, l: &Line, m: f64) -> Option<(f64, f64)> {
        let p = self.at(l.p);
        let d = [l.d.x * self.scale, -l.d.y * self.sy()];
        clip_half(
            &[(p[0] + m, d[0]), (self.w + m - p[0], -d[0]), (p[1] + m, d[1]), (self.h + m - p[1], -d[1])],
            l.range(),
        )
    }
}

/// Does the object lie in the drawing plane?
pub fn is_flat(v: &Value) -> bool {
    let z = |p: V3| p.z.abs() <= 1e-9 * (1.0 + p.mag());
    match v {
        Value::Undef | Value::Bool(_) | Value::Formula(_) | Value::Study(_) | Value::Plane(_) | Value::Sphere { .. } | Value::Solid(_) => false,
        Value::Num(n) => n.at.is_none_or(z),
        Value::Text { at, .. } => z(*at),
        Value::Function(_) | Value::Area(_) => true,
        Value::Point(p) => z(*p),
        Value::Vector { at, v } => z(*at) && z(*at + *v),
        Value::Line(l) => z(l.p) && l.d.z.abs() <= 1e-9 * l.d.len(),
        Value::Conic(c) => z(c.c) && c.n().z.abs() > 1.0 - 1e-12,
        Value::Polygon(p) => p.iter().all(|&p| z(p)),
        Value::Angle(a) => z(a.at) && a.n.z.abs() > 1.0 - 1e-12,
        Value::Curve { runs, .. } => runs.iter().flatten().all(|&p| z(p)),
    }
}

type P2 = [f64; 2];

impl View2 {
    /// Pixels per unit on the y-axis
    pub fn sy(&self) -> f64 {
        self.scale * self.ratio
    }
    pub fn world(&self, s: P2) -> V3 {
        v3(self.x + (s[0] - self.w / 2.0) / self.scale, self.y - (s[1] - self.h / 2.0) / self.sy(), 0.0)
    }
    /// What was fitted or loaded stays in the window when its size changes, until somebody moves the view.
    pub fn resize(&mut self, w: f64, h: f64) {
        (self.w, self.h) = (w, h);
        if let Some(f) = self.frame {
            let (k, off) = Frame { half: [f.half[0], f.half[1] * self.ratio], ..f }.place(w, h);
            self.scale = k.clamp(1e-6, 1e10);
            (self.x, self.y) = (f.mid.x - off[0] / self.scale, f.mid.y - off[1] / self.sy());
        }
    }
    pub fn pan(&mut self, dx: f64, dy: f64) {
        self.frame = None;
        self.x = (self.x - dx / self.scale).clamp(-1e12, 1e12);
        self.y = (self.y + dy / self.sy()).clamp(-1e12, 1e12);
    }
    /// Scales around a screen point.
    pub fn zoom(&mut self, at: P2, k: f64) {
        self.stretch(at, k, k);
    }
    /// The same with a factor for each axis
    pub fn stretch(&mut self, at: P2, kx: f64, ky: f64) {
        if !(kx > 0.0 && ky > 0.0) {
            return;
        }
        self.frame = None;
        let p = self.world(at);
        let ratio = if kx == ky { self.ratio } else { (self.ratio * ky / kx).clamp(1e-9, 1e9) };
        // Almost the same is the same.
        self.ratio = if (ratio - 1.0).abs() < 1e-3 { 1.0 } else { ratio };
        self.scale = (self.scale * kx).clamp(1e-6, 1e10);
        let q = self.world(at);
        self.x = (self.x + p.x - q.x).clamp(-1e12, 1e12);
        self.y = (self.y + p.y - q.y).clamp(-1e12, 1e12);
    }
    /// Shows everything beside the controls.
    pub fn fit(&mut self, doc: &Doc, cover: Cover) {
        let all = extent(doc, |_, v| is_flat(v));
        let graphs: Vec<&Fun> = doc.iter().filter(|(n, _)| doc.is_shown(n)).filter_map(|(_, v)| if let Value::Function(f) = v { Some(&**f) } else { None }).collect();
        if !graphs.is_empty() {
            // Circles and angles should look like some.
            let round = doc.iter().any(|(n, _)| doc.is_shown(n) && matches!(n.kind, Kind::Circle | Kind::Arc | Kind::Angle | Kind::Polygon));
            let (mid, half, ratio) = room(&graphs, &all, round, self.w / self.h);
            self.ratio = ratio;
            self.frame = Some(Frame { mid, half, cover });
            return self.resize(self.w, self.h);
        }
        let range = |k: fn(V3) -> f64| all.iter().map(|p| k(p.0)).fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v)));
        let ((x0, x1), (y0, y1)) = (range(|p| p.x), range(|p| p.y));
        if x0 > x1 {
            return self.reset();
        }
        (self.x, self.y) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (rx, ry) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
        if rx.max(ry) < 1e-9 {
            (self.scale, self.frame) = (50.0, None);
            return;
        }
        // A tenth of the window stays free on every side.
        self.frame = Some(Frame { mid: v3(self.x, self.y, 0.0), half: [1.25 * rx, 1.25 * ry], cover });
        self.resize(self.w, self.h);
    }
    pub fn reset(&mut self) {
        (self.x, self.y, self.scale, self.ratio, self.frame) = (0.0, 0.0, 50.0, 1.0, None);
    }
    /// Distance between grid lines that carry a number, on each axis
    pub fn steps(&self) -> [f64; 2] {
        [nice_step(80.0 / self.scale), nice_step(80.0 / self.sy())]
    }
    /// Nearest crossing of the fine grid if it is close.
    pub fn snap(&self, p: V3) -> V3 {
        let [s, t] = self.fine_steps();
        let q = v3((p.x / s).round() * s, (p.y / t).round() * t, 0.0);
        if self.apart(p, q) <= 6.0 { q } else { p }
    }
    pub fn fine_steps(&self) -> [f64; 2] {
        self.steps().map(|s| s / if nice_lead(s) == 2 { 4.0 } else { 5.0 })
    }
    /// Distance in pixels
    pub fn apart(&self, p: V3, q: V3) -> f64 {
        if self.ratio == 1.0 { p.dist(q) * self.scale } else { hypot((p.x - q.x) * self.scale, (p.y - q.y) * self.sy()) }
    }
    /// The object as it is on the screen, for finding what is nearest there. Positions on it are the same.
    fn on_screen(&self, v: &Value) -> Option<Value> {
        let at = |p: &V3| {
            let [x, y] = self.at(*p);
            v3(x, y, 0.0)
        };
        Some(match v {
            Value::Line(l) => Value::Line(Line { p: at(&l.p), d: v3(l.d.x * self.scale, -l.d.y * self.sy(), 0.0), ext: l.ext }),
            Value::Polygon(p) => Value::Polygon(p.iter().map(at).collect()),
            Value::Curve { runs, closed } => Value::Curve { runs: runs.iter().map(|r| r.iter().map(at).collect()).collect(), closed: *closed },
            _ => return None,
        })
    }
    /// Position on an object nearest to a point of the screen, in the form [`crate::ops::place`] understands
    pub fn project(&self, v: &Value, inside: bool, p: V3) -> Option<[f64; 3]> {
        if let Value::Function(f) = v {
            return Some([study::near(f, p, &self.frame()?)?, 0.0, 0.0]);
        }
        if self.ratio == 1.0 {
            return crate::ops::project(v, inside, p);
        }
        if let Value::Conic(c) = v
            && !inside
        {
            // The nearest one of many points
            let s = self.at(p);
            let runs = self.conic_points(c);
            let (_, q) = runs.iter().flat_map(|r| r.windows(2)).map(|w| {
                let (d, t) = segment_dist(s, w[0], w[1]);
                (d, [w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t])
            }).min_by(|a, b| a.0.total_cmp(&b.0))?;
            return crate::ops::project(v, inside, self.world(q));
        }
        match self.on_screen(v) {
            Some(w) => {
                let [x, y] = self.at(p);
                crate::ops::project(&w, inside, v3(x, y, 0.0))
            }
            None => crate::ops::project(v, inside, p),
        }
    }

    /// Points of a curve, dense where it is visible and coarse elsewhere.
    fn flatten(&self, f: &dyn Fn(f64) -> V3, a: f64, b: f64, n: usize) -> Vec<P2> {
        let mut out = vec![self.at(f(a))];
        for i in 0..n {
            let (s, t) = (a + (b - a) * i as f64 / n as f64, a + (b - a) * (i + 1) as f64 / n as f64);
            let (p, q) = (self.at(f(s)), self.at(f(t)));
            self.split(f, s, t, p, q, 0, &mut out);
        }
        out
    }
    #[allow(clippy::too_many_arguments)]
    fn split(&self, f: &dyn Fn(f64) -> V3, s: f64, t: f64, p: P2, q: P2, depth: u32, out: &mut Vec<P2>) {
        let m = 0.5 * (s + t);
        let r = self.at(f(m));
        let bulge = hypot(r[0] - 0.5 * (p[0] + q[0]), r[1] - 0.5 * (p[1] + q[1]));
        let far = |i: usize, max: f64| {
            let (lo, hi) = (p[i].min(q[i]) - 1.5 * bulge - 9.0, p[i].max(q[i]) + 1.5 * bulge + 9.0);
            hi < 0.0 || lo > max
        };
        if bulge < 0.12 || depth > 40 || far(0, self.w) || far(1, self.h) {
            out.push(q);
        } else {
            self.split(f, s, m, p, r, depth + 1, out);
            self.split(f, m, t, r, q, depth + 1, out);
        }
    }

    /// Clipped polyline.
    fn trace(&self, out: &mut DrawList, p: &[P2]) {
        let m = 30.0;
        let mut open = false;
        for w in p.windows(2) {
            let (a, b) = (w[0], w[1]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let c = clip_half(
                &[(a[0] + m, d[0]), (self.w + m - a[0], -d[0]), (a[1] + m, d[1]), (self.h + m - a[1], -d[1])],
                (0.0, 1.0),
            );
            let Some((s, t)) = c else {
                open = false;
                continue;
            };
            let at = |t: f64| [a[0] + d[0] * t, a[1] + d[1] * t];
            if !open || s > 0.0 {
                out.mv(at(s));
            }
            out.ln(if t == 1.0 { b } else { at(t) });
            open = t == 1.0;
        }
    }
    /// Clipped area.
    fn area(&self, out: &mut DrawList, p: &[P2]) {
        let m = 30.0;
        let mut v = p.to_vec();
        for (i, k, sign) in [(0, -m, 1.0), (0, self.w + m, -1.0), (1, -m, 1.0), (1, self.h + m, -1.0)] {
            let mut r = Vec::with_capacity(v.len() + 4);
            for j in 0..v.len() {
                let (a, b) = (v[j], v[(j + 1) % v.len()]);
                let (da, db) = ((a[i] - k) * sign, (b[i] - k) * sign);
                if da >= 0.0 {
                    r.push(a);
                }
                if (da >= 0.0) != (db >= 0.0) {
                    let t = da / (da - db);
                    r.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
                }
            }
            v = r;
        }
        out.poly(&v, true);
    }

    fn conic_points(&self, c: &Conic) -> Vec<Vec<P2>> {
        // Distance to the farthest corner bounds the open curves.
        let r = [[0.0, 0.0], [self.w, 0.0], [0.0, self.h], [self.w, self.h]]
            .map(|q| self.world(q).dist(c.c))
            .into_iter()
            .fold(0.0, f64::max)
            + 40.0 / self.scale.min(self.sy());
        match c.kind {
            ConicKind::Ellipse => {
                let (s, w) = c.arc.unwrap_or((0.0, TAU));
                vec![self.flatten(&|t| c.at(t), s, s + w, 24)]
            }
            ConicKind::Parabola => {
                let t = (r / c.a).sqrt().min(r / (2.0 * c.a));
                vec![self.flatten(&|t| c.at(t), -t, t, 24)]
            }
            ConicKind::Hyperbola => {
                let e = (2.0 * r / c.a).min(2.0 * r / c.b + 1.0).max(1.01).ln();
                [1.0, -1.0].map(|k| self.flatten(&|t| c.at(k * t.exp()), -e, e, 24)).into()
            }
        }
    }

    /// Adds the outline of a conic. Small ellipses use the native curve.
    fn conic(&self, out: &mut DrawList, c: &Conic, fill: bool) {
        let native = self.ratio == 1.0 && c.kind == ConicKind::Ellipse && c.a.max(c.b) * self.scale < 4000.0;
        if native {
            let o = self.at(c.c);
            let flip = if c.n().z > 0.0 { -1.0 } else { 1.0 };
            let (s, w) = c.arc.unwrap_or((0.0, TAU));
            if c.sector {
                out.mv(o);
            }
            out.arc(o, c.a * self.scale, c.b * self.scale, (-c.u.y).atan2(c.u.x), flip * s, flip * (s + w));
            if c.sector {
                out.close();
            }
            return;
        }
        for mut run in self.conic_points(c) {
            if c.sector {
                let o = self.at(c.c);
                run.insert(0, o);
                run.push(o);
            }
            if fill { self.area(out, &run) } else { self.trace(out, &run) }
        }
    }

    fn line(&self, out: &mut DrawList, l: &Line) {
        if let Some((a, b)) = self.clip(l, 30.0) {
            out.mv(self.at(l.at(a)));
            out.ln(self.at(l.at(b)));
        }
    }

    pub fn render(&self, sc: &Scene, out: &mut DrawList) {
        if sc.set.grid[0] {
            self.grid(sc, out);
        }
        if sc.set.axes[0] {
            self.axes(sc, out);
        }
        let shown: Vec<_> = sc.doc.iter().filter(|(n, v)| sc.doc.is_shown(n) && is_flat(v)).collect();
        for (n, v) in sc.traces.iter().filter_map(|(i, v)| Some((sc.doc.get(*i)?, v))).filter(|(_, v)| is_flat(v)) {
            match v {
                Value::Point(p) => draw_trace_point(out, sc, n, self.at(*p)),
                _ => self.stroke_object(&Scene { selected: &[], hover: None, ..*sc }, out, n, v, 0.35),
            }
        }
        // Areas, then curves, then points and texts, so that nothing small is covered.
        for (n, v) in &shown {
            self.fill_object(sc, out, n, v);
        }
        for (n, v) in &shown {
            self.stroke_object(sc, out, n, v, 1.0);
        }
        for (n, v) in &shown {
            if let Value::Point(p) = v {
                draw_point(out, sc, n, self.at(*p), 1.0);
            }
        }
        let strokes = Strokes::new(self, &self.axis_lines(sc.set), shown.iter().copied()).spread(self, sc.doc, sc.set, &shown);
        for (n, v) in &shown {
            draw_label(out, self, sc, n, v, &strokes);
        }
    }

    fn axis_lines(&self, set: &Settings) -> Vec<(V3, V3)> {
        let (a, b) = (self.world([0.0, self.h]), self.world([self.w, 0.0]));
        if set.axes[0] { vec![(v3(a.x, 0.0, 0.0), v3(b.x, 0.0, 0.0)), (v3(0.0, a.y, 0.0), v3(0.0, b.y, 0.0))] } else { vec![] }
    }

    fn fill_object(&self, sc: &Scene, out: &mut DrawList, n: &Node, v: &Value) {
        let glow = if sc.glow(n.id).is_some() && n.style.fill > 0.0 { 0.08 } else { 0.0 };
        let (c, a) = (sc.theme.color(n.style.color), (n.style.fill + glow).min(1.0));
        if a <= 0.0 {
            return;
        }
        out.begin();
        match v {
            Value::Polygon(p) => self.area(out, &p.iter().map(|&p| self.at(p)).collect::<Vec<_>>()),
            Value::Conic(k) => self.conic(out, k, true),
            Value::Curve { runs, .. } => {
                runs.iter().for_each(|r| self.area(out, &r.iter().map(|&p| self.at(p)).collect::<Vec<_>>()));
            }
            Value::Angle(k) => {
                let mut p: Vec<P2> = angle_outline(k, ANGLE_R / self.scale).iter().map(|&p| self.at(p)).collect();
                p.push(self.at(k.at));
                out.poly(&p, true);
            }
            Value::Area(k) => {
                let Some(f) = self.frame() else { return };
                for p in study::region(k, &f) {
                    self.area(out, &p.iter().map(|q| self.at(v3(q.0, q.1, 0.0))).collect::<Vec<_>>());
                }
            }
            _ => return,
        }
        out.fill(c, a);
    }

    fn stroke_object(&self, sc: &Scene, out: &mut DrawList, n: &Node, v: &Value, alpha: f32) {
        let start = out.ops.len();
        let mut head = None;
        let mut width = n.style.width;
        if let Value::Function(f) = v {
            return self.graph(sc, out, n, f, alpha);
        }
        out.begin();
        match v {
            Value::Line(l) => self.line(out, l),
            Value::Area(k) if n.style.fill > 0.0 => {
                width *= 0.5;
                for b in &k.bars {
                    let q = self.bar(b);
                    // Only the steps, if the bars are too narrow
                    let narrow = (q[2][0] - q[1][0]).abs() < 3.0;
                    self.trace(out, if narrow { &q[1..3] } else { &q });
                }
                if k.bars.is_empty() {
                    for x in [k.from, k.to] {
                        let y = |f: &Fun| {
                            let y = f.tape.val(x);
                            y.is_finite().then_some(y)
                        };
                        if let (Some(p), Some(q)) = (y(&k.f), k.g.as_ref().map_or(Some(0.0), |g| y(g))) {
                            self.trace(out, &[self.at(v3(x, p, 0.0)), self.at(v3(x, q, 0.0))]);
                        }
                    }
                }
            }
            Value::Vector { at, v } => {
                let (a, b) = (self.at(*at), self.at(*at + *v));
                if hypot(a[0] - b[0], a[1] - b[1]) > 0.5 {
                    let (tri, end) = arrow(a, b, width as f64);
                    self.trace(out, &[a, end]);
                    head = Some(tri);
                }
            }
            Value::Conic(c) => self.conic(out, c, false),
            Value::Polygon(p) => {
                let mut q: Vec<P2> = p.iter().map(|&p| self.at(p)).collect();
                if q.iter().all(|p| p[0].abs() < 1e4 && p[1].abs() < 1e4) {
                    out.poly(&q, true);
                } else if let Some(&f) = q.first() {
                    q.push(f);
                    self.trace(out, &q);
                }
            }
            Value::Curve { runs, closed } => {
                for r in runs {
                    let mut q: Vec<P2> = r.iter().map(|&p| self.at(p)).collect();
                    if let (true, Some(&f)) = (*closed, q.first()) {
                        q.push(f);
                    }
                    self.trace(out, &q);
                }
            }
            Value::Angle(k) => {
                width *= 0.7;
                let r = if is_right(k) { 0 } else { n.style.ticks };
                for i in 0..=r {
                    let q = angle_outline(k, (ANGLE_R + 4.0 * i as f64) / self.scale);
                    self.trace(out, &q.iter().map(|&p| self.at(p)).collect::<Vec<_>>());
                }
            }
            _ => {
                out.ops.truncate(start);
                return;
            }
        }
        if let Some((c, a)) = sc.glow(n.id) {
            out.stroke(c, a, width + 6.0, 0);
        }
        let color = sc.theme.color(n.style.color);
        out.stroke(color, alpha, width, n.style.dash);
        if let Some(t) = head {
            out.begin();
            out.poly(&t, true);
            out.fill(color, alpha);
        }
        if let Value::Line(l) = v
            && l.ext == Extent::Segment
            && n.style.ticks > 0
        {
            out.begin();
            for [a, b] in ticks(self.at(l.p), self.at(l.p + l.d), n.style.ticks) {
                out.mv(a);
                out.ln(b);
            }
            out.stroke(color, alpha, 1.6, 0);
        }
    }

    /// The graph of a function with its ends and missing points
    fn graph(&self, sc: &Scene, out: &mut DrawList, n: &Node, f: &Fun, alpha: f32) {
        let Some(v) = self.frame() else { return };
        let plot = f.plot(&v);
        let color = sc.theme.color(n.style.color);
        let width = n.style.width;
        let at = |x: f64, y: f64| self.at(v3(x, y, 0.0));
        // Parts that are too dense to see single waves; lighter if it is not proven that the graph is everywhere there
        for (sure, k) in [(true, 0.6), (false, 0.25)] {
            let start = out.ops.len();
            out.begin();
            let empty = out.ops.len();
            for b in plot.bands.iter().filter(|b| b.sure == sure) {
                let (p, q) = (at(b.x0, b.y1), at(b.x1, b.y0));
                let h = 0.5 * (f64::from(width) - (q[1] - p[1])).max(0.0);
                out.poly(&[[p[0], p[1] - h], [q[0], p[1] - h], [q[0], q[1] + h], [p[0], q[1] + h]], true);
            }
            if out.ops.len() == empty {
                out.ops.truncate(start);
            } else {
                out.fill(color, alpha * k);
            }
        }
        out.begin();
        for r in &plot.runs {
            self.trace(out, &r.iter().map(|p| at(p.0, p.1)).collect::<Vec<_>>());
        }
        if let Some((c, a)) = sc.glow(n.id) {
            out.stroke(c, a, width + 6.0, 0);
        }
        out.stroke(color, alpha, width, n.style.dash);
        plot.marks.iter().for_each(|m| draw_mark(out, sc, n, at(m.x, m.y), m, alpha));
    }

    /// Corners of a bar, first the one on the left at the bottom
    fn bar(&self, b: &[f64; 4]) -> [P2; 5] {
        let c = |x: f64, y: f64| self.at(v3(x, y, 0.0));
        [c(b[0], 0.0), c(b[0], b[2]), c(b[1], b[3]), c(b[1], 0.0), c(b[0], 0.0)]
    }

    fn grid(&self, sc: &Scene, out: &mut DrawList) {
        for (steps, k) in [(self.fine_steps(), 0.45), (self.steps(), 1.0)] {
            out.begin();
            let (a, b) = (self.world([0.0, self.h]), self.world([self.w, 0.0]));
            for (lo, hi, step, vertical) in [(a.x, b.x, steps[0], true), (a.y, b.y, steps[1], false)] {
                for i in (lo / step).ceil() as i64..=(hi / step).floor() as i64 {
                    let v = i as f64 * step;
                    if vertical {
                        let x = self.at(v3(v, 0.0, 0.0))[0];
                        out.mv([x, 0.0]);
                        out.ln([x, self.h]);
                    } else {
                        let y = self.at(v3(0.0, v, 0.0))[1];
                        out.mv([0.0, y]);
                        out.ln([self.w, y]);
                    }
                }
            }
            out.stroke(sc.theme.grid, k, 1.0, 0);
        }
    }

    fn axes(&self, sc: &Scene, out: &mut DrawList) {
        let c = sc.theme.axis;
        let o = self.at(ORIGIN);
        let digits = |step: f64| (-step.log10().floor()).clamp(0.0, 10.0) as usize;
        let [step, tall] = self.steps();
        let (a, b) = (self.world([0.0, self.h]), self.world([self.w, 0.0]));
        let mut arm = |p: P2, q: P2| {
            let (tri, end) = arrow(p, q, 0.6);
            out.line(p, end, c, 1.0, 1.2, 0);
            out.begin();
            out.poly(&tri, true);
            out.fill(c, 1.0);
        };
        if (0.0..=self.h).contains(&o[1]) {
            arm([0.0, o[1]], [self.w - 1.0, o[1]]);
        }
        if (0.0..=self.w).contains(&o[0]) {
            arm([o[0], self.h], [o[0], 1.0]);
        }
        // Numbers stay at the border when the axis is outside.
        let y = o[1].min(self.h - 24.0).max(-12.0);
        let x = o[0].min(self.w + 2.0).max(26.0);
        for i in (a.x / step).ceil() as i64..=(b.x / step).floor() as i64 {
            let v = i as f64 * step;
            let px = self.at(v3(v, 0.0, 0.0))[0];
            let t = show::number(v, digits(step));
            if i != 0 && px < self.w - 16.0 && px > text_width(&t, 11.5) / 2.0 + 1.0 {
                if (0.0..=self.h).contains(&o[1]) {
                    out.line([px, o[1] - 3.0], [px, o[1] + 3.0], c, 1.0, 1.0, 0);
                }
                out.text([px, y + 13.0], 11.5, c, 1.0, Anchor::Middle, true, &t);
            }
        }
        for i in (a.y / tall).ceil() as i64..=(b.y / tall).floor() as i64 {
            let v = i as f64 * tall;
            let py = self.at(v3(0.0, v, 0.0))[1];
            if i != 0 && py > 16.0 {
                if (0.0..=self.w).contains(&o[0]) {
                    out.line([o[0] - 3.0, py], [o[0] + 3.0, py], c, 1.0, 1.0, 0);
                }
                out.text([x - 7.0, py], 11.5, c, 1.0, Anchor::Right, true, &show::number(v, digits(tall)));
            }
        }
        if (0.0..=self.w).contains(&o[0]) && (0.0..=self.h).contains(&o[1]) {
            out.text([o[0] - 7.0, o[1] + 13.0], 11.5, c, 1.0, Anchor::Right, true, "0");
        }
    }

    /// Objects at a screen position, best match first.
    pub fn hits(&self, doc: &Doc, set: &Settings, s: P2, tol: f64) -> Vec<Hit> {
        let p = self.world(s);
        let mut out = vec![];
        let shown: Vec<_> = doc.iter().filter(|(n, v)| doc.is_shown(n) && is_flat(v)).collect();
        let areas = shown.iter().any(|(_, v)| matches!(v, Value::Area(_)));
        let places = if areas { Strokes::default().spread(self, doc, set, &shown) } else { Strokes::default() };
        for (n, v) in shown {
            let d = |q: V3| self.apart(q, p);
            let hit = |rank: u8, d: f64, at: V3| Hit { id: n.id, rank, d, at, depth: n.id as f64, part: None };
            let reach = tol * 0.65 + n.style.width as f64 / 2.0;
            let curve = |q: V3| (d(q) <= reach).then(|| hit(2, d(q), q));
            let found = match v {
                Value::Point(q) => (d(*q) <= tol + n.style.size as f64).then(|| hit(0, d(*q), *q)),
                Value::Text { .. } | Value::Num(_) | Value::Area(_) => label(self, doc, set, n, v, &places).and_then(|Tag { at: q, anchor: a, text: t, .. }| {
                    let b = label_box(q, a, &t, font_of(set, n));
                    let m = tol * 0.3;
                    (s[0] >= b[0] - m && s[0] <= b[2] + m && s[1] >= b[1] - m && s[1] <= b[3] + m).then(|| hit(1, 0.0, p))
                }).or_else(|| matches!(v, Value::Area(k) if n.style.fill > 0.0 && k.has(p)).then(|| hit(3, 0.0, p))),
                Value::Function(f) => self.frame().and_then(|v| study::nearest(f, p, &v)).filter(|h| h.0 <= reach).map(|(r, x, y)| hit(2, r, v3(x, y, 0.0))),
                Value::Angle(a) => {
                    let r = a.at.dist(p) * self.px(p);
                    let k = (p - a.at).dot(a.u.rotated(a.n, a.v / 2.0)) * self.px(p);
                    // The corner itself belongs to the point there.
                    (r > 5.0 && r <= ANGLE_R + tol * 0.4 && k >= r * (a.v / 2.0).cos().min(0.98) - 1e-9).then(|| hit(1, 1.0, p))
                }
                Value::Line(l) => self.project(v, false, p).and_then(|s| curve(l.at(s[0]))),
                Value::Vector { at, v } => {
                    let l = Line { p: *at, d: *v, ext: Extent::Segment };
                    let t = if v.len() > 0.0 { self.project(&Value::Line(l), false, p) } else { None };
                    curve(l.at(t.map_or(0.0, |t| t[0])))
                }
                Value::Conic(c) => {
                    self.project(v, false, p).and_then(|s| crate::ops::place(v, false, s)).and_then(curve).or_else(|| (n.style.fill > 0.0 && c.inside(p)).then(|| hit(3, 0.0, p)))
                }
                Value::Polygon(_) | Value::Curve { .. } => {
                    let pos = self.project(v, false, p);
                    let near = pos.and_then(|s| crate::ops::place(v, false, s));
                    let part = match (v, pos) {
                        (Value::Polygon(q), Some(s)) => Some((Op::Edge, s[0] as u32 % q.len() as u32 + 1)),
                        _ => None,
                    };
                    let filled = n.style.fill > 0.0 && match v {
                        Value::Polygon(q) => in_polygon(q, Z, p),
                        Value::Curve { runs, .. } => runs.iter().any(|q| in_polygon(q, Z, p)),
                        _ => false,
                    };
                    near.and_then(curve).map(|h| Hit { part, ..h }).or_else(|| filled.then(|| hit(3, 0.0, p)))
                }
                _ => None,
            };
            out.extend(found);
        }
        sort_hits(&mut out);
        out
    }

    /// Point or measurement whose label is under the pointer.
    pub fn label_at(&self, doc: &Doc, set: &Settings, s: P2) -> Option<(u32, [f32; 2])> {
        let mut all: Vec<_> = doc.iter().filter(|(n, v)| doc.is_shown(n) && n.kind != Kind::Text && is_flat(v)).collect();
        let strokes = Strokes::new(self, &self.axis_lines(set), all.iter().copied()).spread(self, doc, set, &all);
        all.reverse();
        all.iter().find_map(|(n, v)| {
            let tag = label(self, doc, set, n, v, &strokes)?;
            let b = label_box(tag.at, tag.anchor, &tag.text, font_of(set, n));
            (s[0] >= b[0] - 2.0 && s[0] <= b[2] + 2.0 && s[1] >= b[1] && s[1] <= b[3]).then_some((n.id, tag.off))
        })
    }
}

/// The corners of the part of the drawing plane in space that shows the graphs
pub fn around_graphs(doc: &Doc) -> Vec<V3> {
    let graphs: Vec<&Fun> = doc.iter().filter(|(n, _)| doc.is_shown(n)).filter_map(|(_, v)| if let Value::Function(f) = v { Some(&**f) } else { None }).collect();
    if graphs.is_empty() {
        return vec![];
    }
    let (m, [w, h], _) = room(&graphs, &extent(doc, |_, v| is_flat(v)), false, 1.0);
    // Half as wide again as what matters would be too much here, and there is one scale only.
    let (w, h) = (0.7 * w, (0.7 * h).min(1.5 * w));
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(a, b)| m + v3(a * w, b * h, 0.0)).into()
}

/// What to look at so that graphs show what matters: zeros, extrema, asymptotes, and the
/// objects beside them. Gives the middle, half of the width and height, and the ratio of the axes.
fn room(graphs: &[&Fun], other: &[(V3, f64)], round: bool, shape: f64) -> (V3, [f64; 2], f64) {
    use crate::calculus::{asymptotes, bound, spots};
    use crate::graph::tears;
    use crate::limits::Lim;
    let mut p: Vec<(f64, f64)> = other.iter().map(|q| (q.0.x, q.0.y)).collect();
    let mut x: Vec<f64> = p.iter().map(|p| p.0).collect();
    for f in graphs {
        for d in 0..3 {
            let Some(b) = bound(&f.tape, d).filter(|_| f.tape.cost < 200) else { continue };
            let s = spots(&f.tape, d, -b, b);
            for s in s.list.iter().take(20) {
                let y = f.tape.val(s.x());
                x.push(s.x());
                p.extend(y.is_finite().then_some((s.x(), y)));
            }
        }
        if let Some(a) = asymptotes(&f.tape, None) {
            x.extend(a.vertical.iter().take(20).map(|s| s.x()));
        }
        // The ends of the graph, like for x² with 6 ≤ x ≤ 8
        let ends = tears(&f.tape, -1e4, 1e4, 1e-3);
        if ends.crowds.is_empty() && f.tape.cost < 200 {
            let ends: Vec<_> = ends.list.iter().filter(|s| s.sides.iter().filter(|s| s.lim == Lim::Undefined).count() == 1).collect();
            for s in ends.iter().filter(|_| ends.len() <= 20) {
                x.push(s.p.i.mid());
                p.extend(s.sides.iter().chain([&s.here]).filter_map(|v| if let Lim::At(y) = v.lim { Some((s.p.i.mid(), y.mid())) } else { None }));
            }
        }
    }
    let range = |v: &mut dyn Iterator<Item = f64>| v.fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v)));
    // With the origin, if it is not far away
    let with_0 = |(a, b): (f64, f64)| if a - 3.0 * (b - a) <= 0.0 && b + 3.0 * (b - a) >= 0.0 { (a.min(0.0), b.max(0.0)) } else { (a, b) };
    let (a, b) = if x.is_empty() { (0.0, 0.0) } else { with_0(range(&mut x.iter().copied())) };
    // Twice as wide, and not only the smallest part of a graph
    let (mx, hx) = if b - a > 1e-9 * (a.abs() + b.abs()) { ((a + b) / 2.0, (b - a).max(3f64.min(4.0 * (b - a)))) } else { (0.0, a.abs().mul_add(1.5, 5.0)) };
    let high = hx / shape;
    let middle = |r: (f64, f64)| ((r.0 + r.1) / 2.0, (r.1 - r.0) / 2.0);
    // What has to be seen in any case
    let need = if p.is_empty() { (0.0, 0.0) } else { with_0(range(&mut p.iter().map(|p| p.1))) };
    let need = if need.0 > 0.0 && need.0 < 3.0 * high || need.1 < 0.0 && need.1 > -3.0 * high { (need.0.min(0.0), need.1.max(0.0)) } else { need };
    // Up to this, equal scales with more room on the sides are better than different ones.
    let loose = if round { 20.0 } else { 3.5 };
    let look = |r: (f64, f64)| {
        let (m, h) = middle(r);
        let ratio = if h * 1.25 <= loose * high { 1.0 } else { nice_ratio(high / (h * 1.25)) };
        (v3(mx, m, 0.0), [hx, if ratio == 1.0 { (h * 1.25).max(high * 0.5) } else { h * 1.25 }], ratio)
    };
    let best = look(need);
    let (my, wide) = (best.0.y, hx.max(best.1[1] * shape));
    if round || best.2 != 1.0 {
        return best;
    }
    // Is this enough of the graphs? Of 1000 x², it would be nothing but an upright line.
    let values = |f: &&Fun| (0..=200).map(|i| f.tape.val(mx + wide * (f64::from(i) / 100.0 - 1.0))).filter(|y| y.is_finite()).collect::<Vec<_>>();
    let mut y: Vec<Vec<f64>> = graphs.iter().map(values).filter(|y| !y.is_empty()).collect();
    let seen: Vec<usize> = y.iter().map(|y| y.iter().filter(|y| (*y - my).abs() <= wide / shape).count()).collect();
    y.iter_mut().for_each(|y| y.sort_by(f64::total_cmp));
    // Most of the values of each
    let most = y.iter().map(|y| (y[y.len() / 10], y[y.len() * 9 / 10])).fold(need, |m, r| (m.0.min(r.0), m.1.max(r.1)));
    let half = middle(most).1 * 1.25;
    let flat = half > 0.0 && half < high / 40.0;
    if flat {
        return (v3(mx, middle(most).0, 0.0), [hx, half], nice_ratio(high / half));
    }
    if seen.iter().all(|&n| n > 0) && seen.iter().any(|&n| n > 12) || y.is_empty() { best } else { look(with_0(most)) }
}

/// 1, 2 or 5 times a power of ten that is not larger, or one divided by such a number
fn nice_ratio(r: f64) -> f64 {
    if r < 1.0 { 1.0 / nice_step(1.0 / r) } else { nice_step(r) }
}

fn nice_lead(s: f64) -> u32 {
    (s / 10f64.powf(s.log10().floor() + 1e-9).max(1e-300)).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(lines: &[&str]) -> Doc {
        let mut d = Doc::new();
        lines.iter().for_each(|l| {
            d.define(l).unwrap();
        });
        d
    }
    fn draw(d: &Doc, v: &View2) -> DrawList {
        let set = Settings::default();
        let mut out = DrawList::default();
        v.render(&Scene { doc: d, set: &set, theme: LIGHT, selected: &[], hover: None, traces: &[] }, &mut out);
        out
    }

    #[test]
    fn screen_and_back() {
        let mut v = View2::default();
        v.zoom([100.0, 50.0], 3.0);
        v.pan(12.0, -7.0);
        let q = v.at(v.world([31.0, 77.0]));
        assert!((q[0] - 31.0).abs() < 1e-9 && (q[1] - 77.0).abs() < 1e-9);
    }

    #[test]
    fn coordinates_stay_small_at_extreme_zoom() {
        let d = scene(&[
            "A = (0, 0)", "B = (4, 0)", "C = (1, 3)", "f = Line(A, C)", "s = Segment(B, C)", "P1 = Polygon(A, B, C)",
            "c = Circle(A, B)", "el = Ellipse(A, B, C)", "h = Hyperbola(A, B, C)", "par = Parabola(C, f)",
            "k: x y = 1", "v = Vector(A, C)", "S1 = Sector(A, B, C)", "a = Angle(B, A, C)",
        ]);
        for scale in [1e-6, 1e-3, 1.0, 50.0, 1e4, 1e7, 1e10] {
            // Look at a point of the circle.
            let v = View2 { x: 4.0, scale, ..Default::default() };
            let o = draw(&d, &v);
            let svg = o.to_svg(800.0, 600.0, &LIGHT);
            assert!(!svg.contains("NaN") && !svg.contains("inf"), "{scale}");
            assert!(o.ops.len() < 60_000, "{scale}: {}", o.ops.len());
        }
    }

    #[test]
    fn hits_prefer_points_then_curves_then_areas() {
        let d = scene(&["A = (0, 0)", "B = (4, 0)", "C = (0, 4)", "P1 = Polygon(A, B, C)", "s = Segment(A, B)"]);
        let v = View2::default();
        let set = Settings::default();
        let names = |x: f64, y: f64| -> Vec<String> {
            v.hits(&d, &set, v.at(v3(x, y, 0.0)), 8.0).iter().map(|h| d.get(h.id).unwrap().name.clone()).collect()
        };
        assert_eq!(names(0.0, 0.0), ["A", "s", "P1"]);
        assert_eq!(names(2.0, 0.0), ["s", "P1"]);
        assert_eq!(names(1.0, 1.0), ["P1"]);
        assert!(names(5.0, 5.0).is_empty());
    }

    #[test]
    fn steps_are_nice() {
        assert_eq!([0.7, 1.0, 1.5, 3.0, 6.0, 0.02].map(nice_step), [1.0, 1.0, 2.0, 5.0, 10.0, 0.02]);
        assert_eq!(View2 { scale: 50.0, ..Default::default() }.fine_steps(), [0.5, 0.5]);
    }
}
