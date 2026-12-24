//! The flat view: everything that lies in the plane `z = 0`.

use crate::doc::*;
use crate::draw::*;
use crate::math::*;
use crate::ops::{Kind, Op};
use crate::show;
use crate::value::*;
use crate::view::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View2 {
    /// Centre of the window in construction coordinates
    pub x: f64,
    pub y: f64,
    /// Pixels per unit
    pub scale: f64,
    pub w: f64,
    pub h: f64,
    /// See [`View2::resize`]
    pub frame: Option<P2>,
}

impl Default for View2 {
    fn default() -> View2 {
        View2 { x: 0.0, y: 0.0, scale: 50.0, w: 800.0, h: 600.0, frame: None }
    }
}

impl Proj for View2 {
    fn at(&self, p: V3) -> [f64; 2] {
        [self.w / 2.0 + (p.x - self.x) * self.scale, self.h / 2.0 - (p.y - self.y) * self.scale]
    }
    fn window(&self) -> P2 {
        [self.w, self.h]
    }
    fn px(&self, _: V3) -> f64 {
        self.scale
    }
    fn clip(&self, l: &Line, m: f64) -> Option<(f64, f64)> {
        let p = self.at(l.p);
        let d = [l.d.x * self.scale, -l.d.y * self.scale];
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
        Value::Undef | Value::Bool(_) | Value::Plane(_) | Value::Sphere { .. } | Value::Solid(_) => false,
        Value::Num(n) => n.at.is_none_or(z),
        Value::Text { at, .. } => z(*at),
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
    pub fn world(&self, s: P2) -> V3 {
        v3(self.x + (s[0] - self.w / 2.0) / self.scale, self.y - (s[1] - self.h / 2.0) / self.scale, 0.0)
    }
    /// What was fitted or loaded stays in the window when its size changes, until somebody moves the view.
    pub fn resize(&mut self, w: f64, h: f64) {
        (self.w, self.h) = (w, h);
        if let Some(f) = self.frame {
            self.scale = framed(f, w, h).clamp(1e-6, 1e10);
        }
    }
    pub fn pan(&mut self, dx: f64, dy: f64) {
        self.frame = None;
        self.x = (self.x - dx / self.scale).clamp(-1e12, 1e12);
        self.y = (self.y + dy / self.scale).clamp(-1e12, 1e12);
    }
    /// Scales around a screen point.
    pub fn zoom(&mut self, at: P2, k: f64) {
        self.frame = None;
        let p = self.world(at);
        self.scale = (self.scale * k).clamp(1e-6, 1e10);
        let q = self.world(at);
        self.x = (self.x + p.x - q.x).clamp(-1e12, 1e12);
        self.y = (self.y + p.y - q.y).clamp(-1e12, 1e12);
    }
    pub fn fit(&mut self, doc: &Doc) {
        let Some((c, _)) = bounds(doc, |_, v| is_flat(v)) else { return self.reset() };
        // The box, not the ball, decides in a flat view.
        let (mut rx, mut ry) = (0.0f64, 0.0f64);
        for i in 0..2 {
            let mut lo = f64::MAX;
            let mut hi = f64::MIN;
            for (_, v) in doc.iter().filter(|(n, v)| n.style.visible && is_flat(v)) {
                for p in extent(v) {
                    let k = if i == 0 { p.x } else { p.y };
                    lo = lo.min(k);
                    hi = hi.max(k);
                }
            }
            if lo <= hi {
                *(if i == 0 { &mut rx } else { &mut ry }) = (hi - lo) / 2.0;
            }
        }
        (self.x, self.y) = (c.x, c.y);
        if rx.max(ry) < 1e-9 {
            (self.scale, self.frame) = (50.0, None);
            return;
        }
        // A tenth of the window stays free on every side.
        self.frame = Some([1.25 * rx, 1.25 * ry]);
        self.resize(self.w, self.h);
    }
    pub fn reset(&mut self) {
        (self.x, self.y, self.scale, self.frame) = (0.0, 0.0, 50.0, None);
    }
    /// Distance between grid lines that carry a number.
    pub fn step(&self) -> f64 {
        nice_step(80.0 / self.scale)
    }
    /// Nearest crossing of the fine grid if it is close.
    pub fn snap(&self, p: V3) -> V3 {
        let s = self.fine_step();
        let q = v3((p.x / s).round() * s, (p.y / s).round() * s, 0.0);
        if q.dist(p) * self.scale <= 6.0 { q } else { p }
    }
    pub fn fine_step(&self) -> f64 {
        self.step() / if nice_lead(self.step()) == 2 { 4.0 } else { 5.0 }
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
            + 40.0 / self.scale;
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
        let native = c.kind == ConicKind::Ellipse && c.a.max(c.b) * self.scale < 4000.0;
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
        let shown: Vec<_> = sc.doc.iter().filter(|(n, v)| n.style.visible && is_flat(v)).collect();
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
        let strokes = Strokes::new(self, &self.axis_lines(sc.set), shown.iter().copied());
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
            _ => return,
        }
        out.fill(c, a);
    }

    fn stroke_object(&self, sc: &Scene, out: &mut DrawList, n: &Node, v: &Value, alpha: f32) {
        let start = out.ops.len();
        let mut head = None;
        let mut width = n.style.width;
        out.begin();
        match v {
            Value::Line(l) => self.line(out, l),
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

    fn grid(&self, sc: &Scene, out: &mut DrawList) {
        for (step, k) in [(self.fine_step(), 0.45), (self.step(), 1.0)] {
            out.begin();
            let (a, b) = (self.world([0.0, self.h]), self.world([self.w, 0.0]));
            for (lo, hi, vertical) in [(a.x, b.x, true), (a.y, b.y, false)] {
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
        let step = self.step();
        let digits = (-step.log10().floor()).clamp(0.0, 10.0) as usize;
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
        let y = o[1].clamp(-12.0, self.h - 24.0);
        let x = o[0].clamp(26.0, self.w + 2.0);
        for i in (a.x / step).ceil() as i64..=(b.x / step).floor() as i64 {
            let v = i as f64 * step;
            let px = self.at(v3(v, 0.0, 0.0))[0];
            if i != 0 && px < self.w - 16.0 {
                if (0.0..=self.h).contains(&o[1]) {
                    out.line([px, o[1] - 3.0], [px, o[1] + 3.0], c, 1.0, 1.0, 0);
                }
                out.text([px, y + 13.0], 11.5, c, 1.0, Anchor::Middle, true, &show::number(v, digits));
            }
        }
        for i in (a.y / step).ceil() as i64..=(b.y / step).floor() as i64 {
            let v = i as f64 * step;
            let py = self.at(v3(0.0, v, 0.0))[1];
            if i != 0 && py > 16.0 {
                if (0.0..=self.w).contains(&o[0]) {
                    out.line([o[0] - 3.0, py], [o[0] + 3.0, py], c, 1.0, 1.0, 0);
                }
                out.text([x - 7.0, py], 11.5, c, 1.0, Anchor::Right, true, &show::number(v, digits));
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
        for (n, v) in doc.iter().filter(|(n, v)| n.style.visible && is_flat(v)) {
            let d = |q: V3| q.dist(p) * self.scale;
            let hit = |rank: u8, d: f64, at: V3| Hit { id: n.id, rank, d, at, depth: n.id as f64, part: None };
            let reach = tol * 0.65 + n.style.width as f64 / 2.0;
            let curve = |q: V3| (d(q) <= reach).then(|| hit(2, d(q), q));
            let found = match v {
                Value::Point(q) => (d(*q) <= tol + n.style.size as f64).then(|| hit(0, d(*q), *q)),
                Value::Text { .. } | Value::Num(_) => label(self, set, n, v, &Strokes::default()).and_then(|Tag { at: q, anchor: a, text: t, .. }| {
                    let b = label_box(q, a, &t, font_of(set, n));
                    let m = tol * 0.3;
                    (s[0] >= b[0] - m && s[0] <= b[2] + m && s[1] >= b[1] - m && s[1] <= b[3] + m).then(|| hit(1, 0.0, p))
                }),
                Value::Angle(a) => {
                    let r = d(a.at);
                    let k = (p - a.at).dot(a.u.rotated(a.n, a.v / 2.0)) * self.scale;
                    // The corner itself belongs to the point there.
                    (r > 5.0 && r <= ANGLE_R + tol * 0.4 && k >= r * (a.v / 2.0).cos().min(0.98) - 1e-9).then(|| hit(1, 1.0, p))
                }
                Value::Line(l) => curve(l.at(l.clamp(l.param(p)))),
                Value::Vector { at, v } => {
                    let l = Line { p: *at, d: *v, ext: Extent::Segment };
                    curve(l.at(if v.len() > 0.0 { l.clamp(l.param(p)) } else { 0.0 }))
                }
                Value::Conic(c) => {
                    curve(c.at(c.nearest(p))).or_else(|| (n.style.fill > 0.0 && c.inside(p)).then(|| hit(3, 0.0, p)))
                }
                Value::Polygon(_) | Value::Curve { .. } => {
                    let pos = crate::ops::project(v, false, p);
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
        let mut all: Vec<_> = doc.iter().filter(|(n, v)| n.style.visible && n.kind != Kind::Text && is_flat(v)).collect();
        let strokes = Strokes::new(self, &self.axis_lines(set), all.iter().copied());
        all.reverse();
        all.iter().find_map(|(n, v)| {
            let tag = label(self, set, n, v, &strokes)?;
            let b = label_box(tag.at, tag.anchor, &tag.text, font_of(set, n));
            (s[0] >= b[0] - 2.0 && s[0] <= b[2] + 2.0 && s[1] >= b[1] && s[1] <= b[3]).then_some((n.id, tag.off))
        })
    }
}

/// Points that must be inside of the window when the view is fitted.
fn extent(v: &Value) -> Vec<V3> {
    match v {
        Value::Point(p) => vec![*p],
        Value::Text { at, .. } => vec![*at],
        Value::Vector { at, v } => vec![*at, *at + *v],
        Value::Line(l) if l.ext == Extent::Segment => vec![l.p, l.p + l.d],
        Value::Conic(c) if c.kind == ConicKind::Ellipse => (0..24).map(|i| c.at(TAU * i as f64 / 24.0)).collect(),
        Value::Conic(c) => vec![c.c, c.at(1.5)],
        Value::Polygon(p) => p.clone(),
        _ => vec![],
    }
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
        assert_eq!(View2 { scale: 50.0, ..Default::default() }.fine_step(), 0.5);
    }
}
