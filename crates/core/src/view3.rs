//! The spatial view: an orbiting camera, hidden lines, translucent faces, picking.

use crate::doc::*;
use crate::draw::*;
use crate::function::Fun;
use crate::geo::*;
use crate::graph;
use crate::hidden::*;
use crate::math::*;
use crate::ops::{Kind, Op};
use crate::paint::*;
use crate::study;
use crate::value::*;
use crate::view::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View3 {
    /// Direction from the target to the viewer, in radians
    pub yaw: f64,
    pub pitch: f64,
    pub target: V3,
    /// Pixels per unit at the target
    pub scale: f64,
    pub w: f64,
    pub h: f64,
    pub perspective: bool,
    /// See [`View3::resize`]
    pub frame: Option<Frame>,
    // Derived from the angles
    e: V3,
    r: V3,
    u: V3,
}

impl Default for View3 {
    fn default() -> View3 {
        let mut v = View3 {
            yaw: 0.0, pitch: 0.0, target: ORIGIN, scale: 50.0, w: 800.0, h: 600.0, perspective: false, frame: None,
            e: X, r: Y, u: Z,
        };
        v.reset();
        v
    }
}

impl Proj for View3 {
    fn at(&self, p: V3) -> P2 {
        self.project(p)
    }
    fn sees(&self, p: V3) -> bool {
        self.in_front(p)
    }
    fn window(&self) -> P2 {
        [self.w, self.h]
    }
    /// A square in the drawing plane, a little larger than the grid
    fn frame(&self) -> Option<graph::Frame> {
        let r = 0.45 * self.w.min(self.h) / self.scale;
        let (x, y, s) = (self.target.x, self.target.y, self.scale);
        Some(graph::Frame { x0: x - r, x1: x + r, y0: y - r, y1: y + r, sx: s, sy: s })
    }
    fn px(&self, p: V3) -> f64 {
        self.scale * self.zoom_at(p)
    }
    fn clip(&self, l: &Line, m: f64) -> Option<(f64, f64)> {
        let q = l.p - self.target;
        let (x, dx) = (q.dot(self.r) * self.scale, l.d.dot(self.r) * self.scale);
        let (y, dy) = (q.dot(self.u) * self.scale, l.d.dot(self.u) * self.scale);
        let (z, dz) = (q.dot(self.e), l.d.dot(self.e));
        let (hw, hh) = (self.w / 2.0 + m, self.h / 2.0 + m);
        let d = self.dist();
        let far = 200.0 * d;
        // In perspective the window is a pyramid: |x| ≤ hw · (d − z) / d.
        let (k, dk) = if self.perspective { ((d - z) / d, -dz / d) } else { (1.0, 0.0) };
        let near = if self.perspective { (d * 0.95 - z, -dz) } else { (far - z, -dz) };
        clip_half(
            &[
                (hw * k + x, hw * dk + dx), (hw * k - x, hw * dk - dx),
                (hh * k + y, hh * dk + dy), (hh * k - y, hh * dk - dy),
                near, (far + z, dz),
            ],
            l.range(),
        )
    }
}

impl View3 {
    pub fn set(&mut self, yaw: f64, pitch: f64) {
        self.yaw = wrap(yaw);
        self.pitch = pitch.clamp(-PI / 2.0, PI / 2.0);
        let ((sy, cy), (sp, cp)) = (sin_cos(self.yaw), sin_cos(self.pitch));
        self.e = v3(cp * cy, cp * sy, sp);
        self.r = v3(-sy, cy, 0.0);
        self.u = self.e.cross(self.r);
        // What was fitted turns around its own middle.
        if self.frame.is_some_and(|f| f.cover != [0.0; 3]) {
            self.aim();
        }
    }
    pub fn orbit(&mut self, dx: f64, dy: f64) {
        self.set(self.yaw - dx * 0.008, self.pitch + dy * 0.008);
    }
    /// What was fitted or loaded stays in the window when its size changes, until somebody moves the view.
    pub fn resize(&mut self, w: f64, h: f64) {
        (self.w, self.h) = (w, h);
        self.aim();
    }
    fn aim(&mut self) {
        if let Some(f) = self.frame {
            let (k, off) = f.place(self.w, self.h);
            self.scale = k.clamp(1e-5, 1e7);
            self.target = f.mid - self.r * (off[0] / self.scale) - self.u * (off[1] / self.scale);
        }
    }
    pub fn pan(&mut self, dx: f64, dy: f64) {
        self.frame = None;
        let t = self.target - self.r * (dx / self.scale) + self.u * (dy / self.scale);
        if t.mag() < 1e9 {
            self.target = t;
        }
    }
    pub fn zoom(&mut self, at: P2, k: f64) {
        self.frame = None;
        let old = self.scale;
        self.scale = (self.scale * k).clamp(1e-5, 1e7);
        // Keep the point under the pointer at the depth of the target in place.
        let (x, y) = (at[0] - self.w / 2.0, at[1] - self.h / 2.0);
        let f = 1.0 / old - 1.0 / self.scale;
        self.target = self.target + self.r * (x * f) - self.u * (y * f);
    }
    pub fn reset(&mut self) {
        (self.target, self.scale, self.frame) = (ORIGIN, 50.0, None);
        self.set(PI / 6.0, PI / 9.0);
    }
    /// Shows everything beside the controls.
    pub fn fit(&mut self, doc: &Doc, cover: Cover) {
        let mut balls = extent(doc, |_, _| true);
        balls.extend(crate::view2::around_graphs(doc).into_iter().map(|p| (p, 0.0)));
        let Some((c, r)) = around(&balls) else {
            (self.target, self.scale, self.frame) = (ORIGIN, 50.0, None);
            return;
        };
        self.target = c;
        if r < 1e-9 {
            (self.scale, self.frame) = (50.0, None);
            return;
        }
        // What this direction shows of the objects, in the plane of the screen
        let span = |a: V3| {
            let lo = balls.iter().map(|b| (b.0 - c).dot(a) - b.1).fold(f64::MAX, f64::min);
            let hi = balls.iter().map(|b| (b.0 - c).dot(a) + b.1).fold(f64::MIN, f64::max);
            ((lo + hi) / 2.0, (hi - lo) / 2.0)
        };
        let ((x, hw), (y, hh)) = (span(self.r), span(self.u));
        self.target = c + self.r * x + self.u * y;
        // Turning must not push much of it out of the window.
        self.frame = Some(Frame { mid: self.target, half: [1.2 * hw.max(0.6 * r), 1.2 * hh.max(0.6 * r)], cover });
        self.resize(self.w, self.h);
    }

    /// Unit vector towards the viewer at the target.
    pub fn e(&self) -> V3 {
        self.e
    }
    pub fn up(&self) -> V3 {
        self.u
    }
    fn dist(&self) -> f64 {
        1400.0 / self.scale
    }
    pub fn eye(&self) -> Option<V3> {
        self.perspective.then(|| self.target + self.e * self.dist())
    }
    fn zoom_at(&self, p: V3) -> f64 {
        if !self.perspective {
            return 1.0;
        }
        let d = self.dist();
        d / (d - self.depth(p)).max(0.02 * d)
    }
    /// Grows towards the viewer.
    pub fn depth(&self, p: V3) -> f64 {
        (p - self.target).dot(self.e)
    }
    /// What is closer to the viewer than this is not drawn.
    pub fn depth_limit(&self) -> f64 {
        if self.perspective { 0.95 * self.dist() } else { f64::INFINITY }
    }
    pub fn in_front(&self, p: V3) -> bool {
        self.depth(p) < self.depth_limit()
    }
    /// How far a point is behind the place where the drawing begins. That is a little before
    /// the limit, so that new corners there pass the test as well.
    fn room(&self, p: V3) -> f64 {
        if self.perspective { 0.949 * self.dist() - self.depth(p) } else { f64::MAX }
    }
    /// The part of a polygon that is in front of the viewer.
    pub fn front_part(&self, pts: Vec<V3>) -> Vec<V3> {
        if pts.iter().all(|&p| self.in_front(p)) {
            return pts;
        }
        let d = |p: V3| self.room(p);
        let mut out = Vec::with_capacity(pts.len() + 2);
        for i in 0..pts.len() {
            let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
            let (a, b) = (d(p), d(q));
            if a >= 0.0 {
                out.push(p);
            }
            if (a >= 0.0) != (b >= 0.0) {
                out.push(p.lerp(q, a / (a - b)));
            }
        }
        out
    }
    pub fn project(&self, p: V3) -> P2 {
        let q = p - self.target;
        let k = self.scale * self.zoom_at(p);
        [self.w / 2.0 + q.dot(self.r) * k, self.h / 2.0 - q.dot(self.u) * k]
    }
    /// Unit vector from `p` to the viewer.
    pub fn toward(&self, p: V3) -> V3 {
        self.eye().and_then(|o| (o - p).unit()).unwrap_or(self.e)
    }
    pub fn distance_to_eye(&self, p: V3) -> f64 {
        self.eye().map_or(f64::INFINITY, |o| o.dist(p))
    }
    pub fn distance_or_one(&self, p: V3) -> f64 {
        self.eye().map_or(1.0, |o| o.dist(p))
    }
    /// Sight line through a screen point, away from the viewer.
    pub fn ray(&self, s: P2) -> Line {
        let q = self.target + self.r * ((s[0] - self.w / 2.0) / self.scale) - self.u * ((s[1] - self.h / 2.0) / self.scale);
        match self.eye() {
            Some(o) => Line { p: o, d: (q - o).unit().unwrap_or(-self.e), ext: Extent::Line },
            None => Line { p: q, d: -self.e, ext: Extent::Line },
        }
    }

    /// Circle on a sphere that forms its outline.
    pub fn ball_outline(&self, c: V3, r: f64) -> Option<Conic> {
        match self.eye() {
            None => Some(Conic::circle(c, r, self.e)),
            Some(o) => {
                let d = o.dist(c);
                let n = (o - c).unit()?;
                (d > r * 1.0001).then(|| Conic::circle(c + n * (r * r / d), r * (1.0 - r * r / (d * d)).sqrt(), n))
            }
        }
    }
    /// Parameters where a line crosses the outline of a sphere on the screen.
    pub fn ball_silhouette(&self, l: &Line, c: V3, r: f64) -> Option<(f64, f64)> {
        match self.eye() {
            None => {
                let flat = |v: V3| v - self.e * v.dot(self.e);
                let (q, d) = (flat(l.p - c), flat(l.d));
                quadratic(d.dot(d), 2.0 * q.dot(d), q.dot(q) - r * r)
            }
            Some(o) => {
                let (w, x) = (o - c, o - l.p);
                let k = w.dot(w) - r * r;
                let (a, b) = (x.dot(w), -l.d.dot(w));
                quadratic(b * b - k * l.d.dot(l.d), 2.0 * (a * b + k * x.dot(l.d)), a * a - k * x.dot(x))
            }
        }
    }
    /// Parameters where a line crosses an ellipse on the screen.
    pub fn rim_silhouette(&self, l: &Line, k: &Conic) -> Option<(f64, f64)> {
        let n = k.n();
        // Projected onto the ellipse's plane along the view, in homogeneous coordinates.
        type Lin = (f64, f64);
        let (w, f): (Lin, Box<dyn Fn(V3) -> Lin>) = match self.eye() {
            None => {
                let en = self.e.dot(n);
                let (q, e) = (l.p - k.c, self.e);
                ((en, 0.0), Box::new(move |a| (q.dot(a) * en - e.dot(a) * q.dot(n), l.d.dot(a) * en - e.dot(a) * l.d.dot(n))))
            }
            Some(o) => {
                let (q, g, c) = (l.p - o, (k.c - o).dot(n), o - k.c);
                let w = (q.dot(n), l.d.dot(n));
                (w, Box::new(move |a| (c.dot(a) * w.0 + q.dot(a) * g, c.dot(a) * w.1 + l.d.dot(a) * g)))
            }
        };
        let ((x0, x1), (y0, y1)) = (f(k.u), f(k.v));
        let q = k.implicit();
        quadratic(
            q[0] * x1 * x1 + q[2] * y1 * y1 + q[5] * w.1 * w.1,
            2.0 * (q[0] * x0 * x1 + q[2] * y0 * y1 + q[5] * w.0 * w.1),
            q[0] * x0 * x0 + q[2] * y0 * y0 + q[5] * w.0 * w.0,
        )
    }

    /// Visible part of a plane: a rectangle around the construction.
    fn plane_patch(&self, p: &Plane, (c, r): (V3, f64)) -> Vec<V3> {
        let o = p.foot(c);
        let (u, v) = basis(p.n);
        [(-r, -r), (r, -r), (r, r), (-r, r)].map(|(a, b)| o + u * a + v * b).into()
    }
    /// Size of the drawing that decides how far planes reach.
    fn reach(&self, doc: &Doc) -> (V3, f64) {
        let view = 0.3 * self.w.min(self.h) / self.scale;
        match bounds(doc, |n, _| !matches!(n.kind, Kind::Text)) {
            Some((c, r)) if r > 0.0 => (c, (r * 1.15).max(view * 0.2)),
            Some((c, _)) => (c, view),
            None => (self.target, view),
        }
    }

    fn segments_of(&self, l: &Line) -> Option<(f64, f64)> {
        self.clip(l, 40.0)
    }

    pub fn render(&self, sc: &Scene, out: &mut DrawList) {
        let shown: Vec<_> = sc.doc.iter().filter(|(n, v)| sc.doc.is_shown(n) && v.is_defined()).collect();
        let reach = self.reach(sc.doc);
        let eps = 1e-7 * (reach.1 + reach.0.mag() * 1e-3);

        let mut occ: Vec<Occluder> = vec![];
        let mut patches: Vec<Patch> = vec![];
        let mut inks: Vec<Ink> = vec![];
        for (n, v) in &shown {
            let from = occ.len();
            self.collect(sc, n, v, reach, &mut occ, &mut patches, &mut inks);
            occ[from..].iter_mut().for_each(|o| o.opaque = n.style.fill > 0.95);
        }
        self.crossing_rounds(sc, &shown, &mut patches);

        if sc.set.grid[1] {
            self.grid(sc, out);
        }
        if sc.set.axes[1] {
            let len = self.axis_length();
            for d in [X, Y, Z] {
                inks.insert(0, Ink {
                    id: None, path: Path::Seg(Line { p: d * -len, d: d * (2.0 * len), ext: Extent::Segment }),
                    color: sc.theme.axis, width: 1.2, dash: 0, glow: None, rank: 0,
                });
            }
        }
        merge(&mut inks, eps);

        // Hidden lines first: faces lie over them, visible lines over the faces.
        let mut front = DrawList::default();
        let mut glow = DrawList::default();
        for ink in &inks {
            for (pts, hidden) in self.pieces(ink, &occ, eps) {
                if let Some((c, a)) = ink.glow {
                    glow.begin();
                    glow.poly(&pts, false);
                    glow.stroke(c, a, ink.width + 6.0, 0);
                }
                let to = if hidden { &mut *out } else { &mut front };
                to.begin();
                to.poly(&pts, false);
                if hidden {
                    to.stroke(ink.color, 0.8, ink.width * 0.75, if ink.dash == 2 { 2 } else { 1 });
                } else {
                    to.stroke(ink.color, 1.0, ink.width, ink.dash);
                }
            }
        }
        for (n, v) in sc.traces.iter().filter_map(|(i, v)| Some((sc.doc.get(*i)?, v))) {
            self.trace(sc, out, n, v, reach, eps);
        }
        let points: Vec<_> = shown
            .iter()
            .filter_map(|(n, v)| if let Value::Point(p) = v { Some((n, *p)) } else { None })
            .filter(|(_, p)| self.in_front(*p))
            .map(|(n, p)| {
                let s = self.project(p);
                (n, s, occ.iter().any(|o| o.hides(self, p, s, eps)))
            })
            .collect();
        for (n, s, _) in points.iter().filter(|p| p.2) {
            draw_point(out, sc, n, *s, 0.75);
        }

        // Arrow heads: corners, colour, and is the tip behind something?
        let behind = |p: V3| {
            let s = self.project(p);
            occ.iter().any(|o| o.hides(self, p, s, eps))
        };
        let mut heads: Vec<([P2; 3], u32, bool)> = vec![];
        for (n, v) in &shown {
            if let Value::Vector { at, v } = v
                && self.in_front(*at)
                && self.in_front(*at + *v)
            {
                let tri = arrow(self.project(*at), self.project(*at + *v), n.style.width as f64).0;
                heads.push((tri, sc.theme.color(n.style.color), behind(*at + *v * 0.99)));
            }
        }
        if sc.set.axes[1] {
            let len = self.axis_length();
            for d in [X, Y, Z] {
                let (a, b) = (self.project(d * (len * 0.9)), self.project(d * len));
                if self.in_front(d * len) && hypot(a[0] - b[0], a[1] - b[1]) > 3.0 {
                    heads.push((arrow(a, b, 0.6).0, sc.theme.axis, behind(d * len)));
                }
            }
        }
        let head = |out: &mut DrawList, h: &([P2; 3], u32, bool), alpha: f32| {
            out.begin();
            out.poly(&h.0, true);
            out.fill(h.1, alpha);
        };
        heads.iter().filter(|h| h.2).for_each(|h| head(out, h, 0.75));

        let patches = cut(self, patches, eps * 10.0);
        order(self, patches, eps * 100.0).iter().for_each(|p| self.fill(out, p));
        out.ops.append(&mut glow.ops);
        out.ops.append(&mut front.ops);

        heads.iter().filter(|h| !h.2).for_each(|h| head(out, h, 1.0));
        if sc.set.axes[1] {
            let len = self.axis_length();
            for (d, name) in [(X, "x"), (Y, "y"), (Z, "z")] {
                let (tip, back) = (d * len, d * (len * 0.9));
                let s = self.project(tip);
                if !self.in_front(tip) || occ.iter().any(|o| o.opaque && o.hides(self, tip, s, eps)) {
                    continue;
                }
                let a = self.project(back);
                let k = 13.0 / hypot(a[0] - s[0], a[1] - s[1]).max(3.0);
                out.text([s[0] + (s[0] - a[0]) * k, s[1] + (s[1] - a[1]) * k], 14.0, sc.theme.axis, 1.0, Anchor::Middle, true, name);
            }
        }
        for (n, v) in &shown {
            let (Value::Function(f), Some(w)) = (v, self.frame()) else { continue };
            for m in f.plot(&w).marks.iter().filter(|m| m.y >= w.y0 && m.y <= w.y1) {
                let p = v3(m.x, m.y, 0.0);
                if self.in_front(p) && !behind(p) {
                    draw_mark(out, sc, n, self.project(p), m, 1.0);
                }
            }
        }
        for (n, s, _) in points.iter().filter(|p| !p.2) {
            draw_point(out, sc, n, *s, 1.0);
        }
        let strokes = Strokes::new(self, &self.axis_lines(sc.set), shown.iter().copied()).spread(self, sc.doc, sc.set, &shown);
        for (n, v) in &shown {
            let ok = match v {
                Value::Point(p) => {
                    let s = self.project(*p);
                    self.in_front(*p) && !occ.iter().any(|o| o.opaque && o.hides(self, *p, s, eps))
                }
                Value::Text { at: p, .. } => self.in_front(*p),
                _ => true,
            };
            if ok {
                draw_label(out, self, sc, n, v, &strokes);
            }
        }
    }

    /// Faint copy of an object in an earlier position, without hidden parts.
    /// A faint outline of where an object was
    fn trace(&self, sc: &Scene, out: &mut DrawList, n: &Node, v: &Value, reach: (V3, f64), eps: f64) {
        if let Value::Point(p) = v {
            if self.in_front(*p) {
                draw_trace_point(out, sc, n, self.project(*p));
            }
            return;
        }
        let mut inks = vec![];
        self.collect(&Scene { selected: &[], hover: None, ..*sc }, n, v, reach, &mut vec![], &mut vec![], &mut inks);
        out.begin();
        for (pts, _) in inks.iter().flat_map(|ink| self.pieces(ink, &[], eps)) {
            out.poly(&pts, false);
        }
        out.stroke(sc.theme.color(n.style.color), 0.35, n.style.width * 0.7, 0);
    }

    fn axis_lines(&self, set: &Settings) -> Vec<(V3, V3)> {
        let l = self.axis_length();
        if set.axes[1] { [X, Y, Z].map(|d| (d * -l, d * l)).into() } else { vec![] }
    }
    fn axis_length(&self) -> f64 {
        let l = 0.36 * self.w.min(self.h) / self.scale;
        let s = nice_step(l / 8.0);
        (l / s).round().max(1.0) * s
    }

    fn grid(&self, sc: &Scene, out: &mut DrawList) {
        let step = nice_step(34.0 / self.scale);
        let n = (0.36 * self.w.min(self.h) / self.scale / step).round().clamp(1.0, 40.0) as i32;
        let r = n as f64 * step;
        let line = |out: &mut DrawList, a: V3, b: V3| {
            let l = Line { p: a, d: b - a, ext: Extent::Segment };
            if let Some((s, t)) = self.clip(&l, 40.0) {
                out.mv(self.project(l.at(s)));
                out.ln(self.project(l.at(t)));
            }
        };
        out.begin();
        for i in -n..=n {
            let k = i as f64 * step;
            line(out, v3(k, -r, 0.0), v3(k, r, 0.0));
            line(out, v3(-r, k, 0.0), v3(r, k, 0.0));
        }
        out.stroke(sc.theme.grid, 1.0, 1.0, 0);
    }

    fn fill(&self, out: &mut DrawList, p: &Patch) {
        if p.pts.len() < 3 {
            return;
        }
        out.begin();
        out.poly(&p.scr, true);
        match &p.surface {
            Surface::Ball(c, r, true) => {
                // The light place in the middle must not let anything through when the sphere is opaque.
                let solid = 5.0 * p.alpha - 4.0;
                if solid > 0.0 {
                    let light = [16, 8, 0].iter().fold(0, |c, s| (c << 8) | ((((p.color >> s) & 255) * 35 + 255 * 65) / 100));
                    out.fill(light, solid.min(1.0));
                }
                out.ball(p.color, p.alpha, self.project(*c), r * self.px(*c));
            }
            Surface::Ball(c, r, _) => {
                // From outside the near side lies over it.
                let k = if self.ball_outline(*c, *r).is_some() { 0.4 } else { 1.0 };
                out.fill(p.color, p.alpha * k);
            }
            s => {
                // Faces that are turned away from the light are a little darker.
                let n = match s {
                    Surface::Flat(pl) => pl.n,
                    _ => self.e,
                };
                let light = (self.e * 0.75 + self.u * 0.6 - self.r * 0.28).unit().unwrap_or(self.e);
                let k = 1.0 - n.dot(light).abs() as f32;
                let color = [16, 8, 0].iter().fold(0, |c, s| {
                    c << 8 | (((p.color >> s) & 255) as f32 * (1.0 - 0.35 * k * p.alpha)).round() as u32
                });
                out.fill(color, (p.alpha * (0.8 + 0.5 * k)).max(5.0 * p.alpha - 4.0).min(1.0));
                if p.alpha > 0.98 {
                    // Closes hairline gaps between neighbours.
                    out.stroke(color, 1.0, 0.7, 0);
                }
            }
        }
    }

    fn pieces(&self, ink: &Ink, occ: &[Occluder], eps: f64) -> Vec<(Vec<P2>, bool)> {
        match &ink.path {
            Path::Seg(l) => {
                let Some(range) = self.segments_of(l) else { return vec![] };
                if l.d.len() <= eps {
                    return vec![];
                }
                split_line(self, occ, l, range, eps)
                    .into_iter()
                    .map(|(a, b, h)| (vec![self.project(l.at(a)), self.project(l.at(b))], h))
                    .collect()
            }
            Path::Conic(c, a, b) => {
                let px = c.a.max(c.b) * self.px(c.c);
                // Steps that stay within a quarter of a pixel of the curve
                let steps = |bend: f64| (((b - a) * (bend * self.scale).sqrt()) as usize).clamp(200, 4096);
                let n = ((6.0 * px.sqrt()) as usize).clamp(32, 1024);
                let sign = |t: f64| t;
                match c.kind {
                    ConicKind::Ellipse => split_curve(self, occ, &|t| c.at(sign(t)), (*a, *b), n, eps),
                    ConicKind::Parabola => split_curve(self, occ, &|t| c.at(t), (*a, *b), steps(c.a), eps),
                    ConicKind::Hyperbola => [1.0, -1.0]
                        .iter()
                        .flat_map(|k| split_curve(self, occ, &|t: f64| c.at(k * t.exp()), (*a, *b), steps(c.a.max(c.b)), eps))
                        .collect(),
                }
            }
            Path::Points(p) => {
                let n = p.len() - 1;
                let f = |t: f64| {
                    let i = (t as usize).min(n - 1);
                    p[i].lerp(p[i + 1], t - i as f64)
                };
                split_curve(self, occ, &f, (0.0, n as f64), n, eps)
            }
        }
    }

    /// The part of a graph that is drawn
    fn graph(&self, f: &Fun) -> Vec<Vec<V3>> {
        let Some(v) = self.frame() else { return vec![] };
        f.plot(&v).runs.iter().flat_map(|r| graph::clip(r, v.y0, v.y1)).map(|r| r.iter().map(|p| v3(p.0, p.1, 0.0)).collect()).collect()
    }
    /// The same for an area
    fn region(&self, k: &Area) -> Vec<Vec<V3>> {
        let Some(v) = self.frame() else { return vec![] };
        let cut = |p: Vec<(f64, f64)>, y: f64, s: f64| {
            let mut out = Vec::with_capacity(p.len() + 4);
            for i in 0..p.len() {
                let (a, b) = (p[i], p[(i + 1) % p.len()]);
                let (da, db) = ((a.1 - y) * s, (b.1 - y) * s);
                if da >= 0.0 {
                    out.push(a);
                }
                if (da >= 0.0) != (db >= 0.0) {
                    out.push((a.0 + (b.0 - a.0) * (da / (da - db)), y));
                }
            }
            out
        };
        let all = study::region(k, &v).into_iter().map(|p| cut(cut(p, v.y0, 1.0), v.y1, -1.0));
        all.filter(|p| p.len() > 2).map(|p| p.iter().map(|p| v3(p.0, p.1, 0.0)).collect()).collect()
    }

    /// Lines, faces and covering shapes of one object.
    #[allow(clippy::too_many_arguments)]
    fn collect(
        &self, sc: &Scene, n: &Node, v: &Value, reach: (V3, f64),
        occ: &mut Vec<Occluder>, patches: &mut Vec<Patch>, inks: &mut Vec<Ink>,
    ) {
        let color = sc.theme.color(n.style.color);
        let glow = sc.glow(n.id);
        let alpha = if n.style.fill > 0.0 && glow.is_some() { (n.style.fill + 0.1).min(1.0) } else { n.style.fill };
        let width = n.style.width;
        let mut ink = |path: Path, width: f32, rank: u8| {
            inks.push(Ink { id: Some(n.id), path, color, width, dash: n.style.dash, glow, rank });
        };
        let seg = |a: V3, b: V3| Path::Seg(Line { p: a, d: b - a, ext: Extent::Segment });
        let ring = |c: &Conic| -> Vec<V3> {
            let (s, w) = c.arc.unwrap_or((0.0, TAU));
            let k = 64;
            let last = if c.arc.is_some() { k + 1 } else { k };
            let mut p: Vec<V3> = (0..last).map(|i| c.at(s + w * i as f64 / k as f64)).collect();
            if c.sector {
                p.push(c.c);
            }
            p
        };
        // Flat areas cover what is behind them only when they are filled.
        let area = |pts: Vec<V3>, occ: &mut Vec<Occluder>, patches: &mut Vec<Patch>| {
            if alpha > 0.0 {
                occ.extend(Occluder::face(self, pts.clone()));
                patches.extend(Patch::flat(self, pts, color, alpha));
            }
        };
        match v {
            Value::Line(l) => {
                ink(Path::Seg(*l), width, 3);
                if l.ext == Extent::Segment && n.style.ticks > 0 {
                    for [a, b] in ticks(self.project(l.p), self.project(l.p + l.d), n.style.ticks) {
                        // Marks are flat on the screen at the depth of the middle.
                        let m = l.at(0.5);
                        let back = |s: P2| {
                            let r = self.ray(s);
                            r.p + r.d * line_plane(&r, &Plane { p: m, n: self.e }).unwrap_or(0.0)
                        };
                        ink(seg(back(a), back(b)), 1.6, 3);
                    }
                }
            }
            Value::Vector { at, v } => ink(seg(*at, *at + *v * 0.97), width, 3),
            Value::Conic(c) => {
                let (a, b) = match (c.kind, c.arc) {
                    (_, Some((s, w))) => (s, s + w),
                    (ConicKind::Ellipse, _) => (0.0, TAU),
                    _ => {
                        let k = (reach.1 + 2.0 * reach.0.dist(c.c)) * 2.0;
                        let t = match c.kind {
                            ConicKind::Parabola => (k / c.a).sqrt(),
                            _ => (2.0 * k / c.a.min(c.b) + 1.0).ln(),
                        };
                        (-t, t)
                    }
                };
                ink(Path::Conic(*c, a, b), width, 2);
                if c.sector && let Some((p, q)) = c.ends() {
                    ink(seg(c.c, p), width, 2);
                    ink(seg(c.c, q), width, 2);
                }
                if c.kind == ConicKind::Ellipse {
                    area(ring(c), occ, patches);
                }
            }
            Value::Polygon(p) => {
                (0..p.len()).for_each(|i| ink(seg(p[i], p[(i + 1) % p.len()]), width, 2));
                area(p.clone(), occ, patches);
            }
            Value::Function(f) => {
                for r in self.graph(f) {
                    split_long(&r, &mut |path| ink(path, width, 2));
                }
                let Some(v) = self.frame() else { return };
                for b in &f.plot(&v).bands {
                    let q = [(b.x0, b.y0), (b.x1, b.y0), (b.x1, b.y1), (b.x0, b.y1)].map(|(x, y)| v3(x, y, 0.0));
                    patches.extend(Patch::flat(self, q.into(), color, if b.sure { 0.6 } else { 0.25 }));
                }
            }
            Value::Area(k) if alpha > 0.0 => {
                for p in self.region(k) {
                    if !k.bars.is_empty() {
                        (0..p.len()).for_each(|i| ink(seg(p[i], p[(i + 1) % p.len()]), width * 0.5, 2));
                    }
                    area(p, occ, patches);
                }
            }
            Value::Curve { runs, closed } => {
                for r in runs {
                    let mut p = r.clone();
                    if *closed {
                        p.extend(r.first().copied());
                        area(r.clone(), occ, patches);
                    }
                    split_long(&p, &mut |path| ink(path, width, 2));
                }
            }
            Value::Angle(a) => {
                let r = ANGLE_R / self.px(a.at);
                let k = if is_right(a) { 0 } else { n.style.ticks };
                for i in 0..=k {
                    ink(Path::Points(angle_outline(a, r + 4.0 * i as f64 / self.px(a.at))), width * 0.7, 2);
                }
                if alpha > 0.0 {
                    let mut p = angle_outline(a, r);
                    p.push(a.at);
                    patches.extend(Patch::flat(self, p, color, alpha));
                }
            }
            Value::Plane(p) => {
                let q = self.plane_patch(p, reach);
                (0..4).for_each(|i| ink(seg(q[i], q[(i + 1) % 4]), width * 0.5, 1));
                area(q, occ, patches);
            }
            Value::Sphere { c, r } => {
                occ.push(Occluder::ball(self, *c, *r));
                if let Some(o) = self.ball_outline(*c, *r) {
                    if alpha > 0.0 {
                        for near in [false, true] {
                            patches.push(Patch::new(self, ring(&o), Surface::Ball(*c, *r, near), color, alpha));
                        }
                    }
                    ink(Path::Conic(o, 0.0, TAU), width, 1);
                } else if alpha > 0.0 {
                    // The viewer is inside and sees the far side everywhere.
                    let pl = Plane { p: self.target, n: self.e };
                    let window = [[0.0, 0.0], [self.w, 0.0], [self.w, self.h], [0.0, self.h]].into_iter().filter_map(|s| {
                        let l = self.ray(s);
                        line_plane(&l, &pl).map(|t| l.at(t))
                    });
                    patches.push(Patch::new(self, window.collect(), Surface::Ball(*c, *r, false), color, alpha));
                }
                // The horizontal great circle makes it look round.
                ink(Path::Conic(Conic::circle(*c, *r, Z), 0.0, TAU), width * 0.5, 1);
            }
            Value::Solid(s @ Solid::Poly { verts, faces }) => {
                for (a, b) in s.edges() {
                    ink(seg(verts[a as usize], verts[b as usize]), width, 1);
                }
                for i in 0..faces.len() {
                    let f = s.face(i).unwrap_or_default();
                    occ.extend(Occluder::face(self, f.clone()));
                    patches.extend(Patch::flat(self, f, color, alpha));
                }
            }
            Value::Solid(s) => {
                occ.push(Occluder::round(self, s));
                for k in s.rims() {
                    ink(Path::Conic(k, 0.0, TAU), width, 1);
                    patches.extend(Patch::flat(self, ring(&k), color, alpha));
                }
                for (p, q) in rulings(self, s) {
                    ink(seg(p, q), width, 1);
                }
                if alpha > 0.0 {
                    self.sides(s, color, alpha, patches);
                }
            }
            _ => {}
        }
    }

    /// Near and far part of the curved surface of a cone or cylinder.
    fn sides(&self, s: &Solid, color: u32, alpha: f32, patches: &mut Vec<Patch>) {
        const N: usize = 40;
        let limits = ruling_params(self, s);
        let parts = match limits {
            Some((a, b)) => vec![(a, b), (b, a + TAU)],
            None => vec![(0.0, TAU)],
        };
        // The part of a ruling that is in front of the viewer. The surface is curved, so that the
        // whole outline cannot be cut at once.
        let front = |l: Line| {
            let (p, q) = (l.p, l.p + l.d);
            let (x, y) = (self.room(p), self.room(q));
            match (x >= 0.0, y >= 0.0) {
                (true, true) => Some((p, q)),
                (true, false) => Some((p, l.at(x / (x - y)))),
                (false, true) => Some((l.at(x / (x - y)), q)),
                _ => None,
            }
        };
        for (a, b) in parts {
            let mut runs = vec![vec![]];
            for i in 0..=N {
                match s.ruling(a + (b - a) * i as f64 / N as f64).and_then(front) {
                    Some(x) => runs.last_mut().into_iter().for_each(|r| r.push(x)),
                    None => runs.push(vec![]),
                }
            }
            // All around, the last piece goes on with the first one.
            if limits.is_none() && runs.len() > 1 {
                let mut last = runs.pop().unwrap_or_default();
                last.append(&mut runs[0]);
                runs[0] = last;
            }
            let m = 0.5 * (a + b);
            let (rims, Some(l)) = (s.rims(), s.ruling(m)) else { return };
            // Outward normal at the middle of the part.
            let normal = (rims[0].at(m + 1e-3) - rims[0].at(m - 1e-3)).cross(l.d);
            let out = if normal.dot(l.p - rims[0].c) < 0.0 { -normal } else { normal };
            let near = out.dot(self.toward(l.at(0.5))) > 0.0;
            for r in runs.iter().filter(|r| r.len() > 1) {
                let mut pts: Vec<V3> = r.iter().map(|x| x.0).chain(r.iter().rev().map(|x| x.1)).collect();
                pts.dedup_by(|a, b| a.dist(*b) < 1e-9 * l.d.len());
                patches.push(Patch::new(self, pts, Surface::Round(s.clone(), near), color, alpha));
            }
        }
    }

    /// Nearly opaque round bodies that touch something else are replaced by flat facets,
    /// which can be cut and sorted exactly.
    fn crossing_rounds(&self, sc: &Scene, shown: &[(&Node, &Value)], patches: &mut Vec<Patch>) {
        let ball = |v: &Value| -> Option<(V3, f64)> {
            match v {
                Value::Sphere { c, r } => Some((*c, *r)),
                Value::Solid(s @ (Solid::Cone { .. } | Solid::Cylinder { .. })) => {
                    let c = s.center();
                    let rims = s.rims();
                    let far = rims.iter().flat_map(|k| (0..8).map(|i| k.at(i as f64 * 0.8)).collect::<Vec<_>>()).chain(s.tip());
                    Some((c, far.map(|p| p.dist(c)).fold(0.0, f64::max) * 1.02))
                }
                _ => None,
            }
        };
        let rounds: Vec<_> = shown.iter().filter(|(n, _)| n.style.fill >= 0.6).filter_map(|(n, v)| Some((n, v, ball(v)?))).collect();
        for (n, v, (c, r)) in rounds {
            let own = |p: &Patch| match (&p.surface, v) {
                (Surface::Ball(a, b, _), _) => *a == c && *b == r,
                (Surface::Round(s, _), Value::Solid(t)) => s == t,
                _ => false,
            };
            let touches = patches.iter().any(|p| {
                !own(p)
                    && match &p.surface {
                        Surface::Flat(pl) => {
                            // Bases belong to the body itself.
                            let base = matches!(v, Value::Solid(s) if s.rims().iter().any(|k| k.plane().contains(p.pts[0]) && pl.contains(k.c)));
                            !base && pl.dist(c).abs() < r && p.pts.iter().map(|q| q.dist(c)).fold(f64::MAX, f64::min) < r * 6.0
                        }
                        Surface::Ball(a, b, _) => a.dist(c) < b + r,
                        Surface::Round(s, _) => s.center().dist(c) < 2.0 * r,
                    }
            });
            if !touches {
                continue;
            }
            patches.retain(|p| !own(p));
            let (color, alpha) = (sc.theme.color(n.style.color), n.style.fill);
            // What is turned away is always behind the rest of an opaque body, unless the viewer looks into it.
            let closed = alpha >= 1.0 && self.depth(c) + r < self.depth_limit();
            let away = |q: &[V3]| polygon_plane(q).is_none_or(|pl| pl.dist(c) * pl.n.dot(self.toward(q[0])) >= 0.0);
            let mut quad = |q: Vec<V3>| {
                if !(closed && away(&q)) {
                    patches.extend(Patch::flat(self, q, color, alpha));
                }
            };
            match v {
                Value::Sphere { c, r } => {
                    const M: usize = 12;
                    let at = |i: usize, j: usize| {
                        let ((sa, ca), (sb, cb)) = (sin_cos(PI * i as f64 / M as f64), sin_cos(TAU * j as f64 / (2 * M) as f64));
                        *c + v3(sa * cb, sa * sb, ca) * *r
                    };
                    for i in 0..M {
                        for j in 0..2 * M {
                            let mut q = vec![at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                            q.dedup_by(|a, b| a.dist(*b) < 1e-9 * r);
                            quad(q);
                        }
                    }
                }
                Value::Solid(s) => {
                    for i in 0..48 {
                        let (Some(a), Some(b)) = (s.ruling(TAU * i as f64 / 48.0), s.ruling(TAU * (i + 1) as f64 / 48.0)) else { continue };
                        let mut q = vec![a.p, b.p, b.p + b.d];
                        if s.tip().is_none() {
                            q.push(a.p + a.d);
                        }
                        quad(q);
                    }
                }
                _ => {}
            }
        }
    }

    // -------------------------------------------------------------------- picking

    /// Point of a line closest to the sight line.
    pub fn near_ray(&self, l: &Line, s: P2) -> f64 {
        let r = self.ray(s);
        let n = l.d.cross(r.d);
        let nn = n.dot(n);
        if nn < 1e-18 * l.d.dot(l.d) {
            return l.param(self.target);
        }
        (r.p - l.p).cross(r.d).dot(n) / nn
    }

    /// The point of an object that the pointer means.
    pub fn pick_on(&self, v: &Value, s: P2) -> Option<V3> {
        let ray = self.ray(s);
        let on = |p: &Plane| line_plane(&ray, p).filter(|_| ray.d.dot(p.n).abs() > 0.02).map(|t| ray.at(t)).filter(|&q| self.in_front(q));
        match v {
            Value::Line(l) => Some(l.at(l.clamp(self.near_ray(l, s)))),
            Value::Plane(p) => on(p),
            Value::Conic(c) => {
                // How far away the visible part of an open curve can be
                let far = c.c.dist(self.target) + 4.0 * self.w.max(self.h) / self.scale;
                let (f, a, b): (Box<dyn Fn(f64) -> V3>, f64, f64) = match (c.kind, c.arc) {
                    (_, Some((a, w))) => (Box::new(|t| c.at(t)), a, a + w),
                    (ConicKind::Ellipse, _) => (Box::new(|t| c.at(t)), 0.0, TAU),
                    (ConicKind::Parabola, _) => (Box::new(|t| c.at(t)), -(far / c.a).sqrt(), (far / c.a).sqrt()),
                    // Both branches in one parameter
                    _ => {
                        let k = (2.0 * far / c.a.min(c.b) + 1.0).ln() / 5.0;
                        (Box::new(move |t: f64| c.at(if t < 10.0 { (k * (t - 5.0)).exp() } else { -(k * (t - 15.0)).exp() })), 0.0, 19.99)
                    }
                };
                let t = minimize(|t| self.screen_dist(f(t), s), a, b, 160);
                Some(f(t))
            }
            Value::Polygon(_) | Value::Curve { .. } | Value::Function(_) => {
                let runs = if let Value::Function(f) = v { self.graph(f) } else { outline(v) };
                let mut best = (f64::MAX, None);
                for w in runs.iter().flat_map(|r| r.windows(2)) {
                    let l = Line { p: w[0], d: w[1] - w[0], ext: Extent::Segment };
                    let p = if l.d.len() > 0.0 { l.at(l.clamp(self.near_ray(&l, s))) } else { l.p };
                    let d = self.screen_dist(p, s);
                    if d < best.0 {
                        best = (d, Some(p));
                    }
                }
                best.1
            }
            Value::Sphere { c, r } => Some(match self.on_ball(&ray, *c, *r) {
                Some(q) => q,
                None => *c + (ray.at(ray.param(*c)) - *c).unit()? * *r,
            }),
            Value::Solid(k) => Some(match line_solid(&ray, k).into_iter().map(|t| ray.at(t)).find(|&q| self.in_front(q)) {
                Some(q) => q,
                None => ray.at(ray.param(k.center())),
            }),
            _ => None,
        }
    }

    /// Where a sight line enters a sphere, or leaves it if the viewer is inside.
    fn on_ball(&self, ray: &Line, c: V3, r: f64) -> Option<V3> {
        let (a, b) = line_sphere(ray, c, r)?;
        [a, b].map(|t| ray.at(t)).into_iter().find(|&q| self.in_front(q))
    }

    fn screen_dist(&self, p: V3, s: P2) -> f64 {
        let q = self.project(p);
        hypot(q[0] - s[0], q[1] - s[1])
    }

    /// Objects at a screen position, best match first.
    pub fn hits(&self, doc: &Doc, set: &Settings, s: P2, tol: f64) -> Vec<Hit> {
        let reach = self.reach(doc);
        let ray = self.ray(s);
        let mut out: Vec<Hit> = vec![];
        let shown: Vec<_> = doc.iter().filter(|(n, v)| doc.is_shown(n) && v.is_defined()).collect();
        let areas = shown.iter().any(|(_, v)| matches!(v, Value::Area(_)));
        let places = if areas { Strokes::default().spread(self, doc, set, &shown) } else { Strokes::default() };
        for (n, v) in shown {
            let r = tol * 0.65 + n.style.width as f64 / 2.0;
            let hit = |rank: u8, d: f64, at: V3, part: Option<(Op, u32)>| Hit { id: n.id, rank, d, at, depth: self.depth(at), part };
            let curve = |p: Option<V3>, part: Option<(Op, u32)>| {
                p.map(|p| (self.screen_dist(p, s), p)).filter(|q| q.0 <= r).map(|(d, p)| hit(2, d, p, part))
            };
            let face = |p: &Plane, pts: &[V3], part: Option<(Op, u32)>| {
                let t = line_plane(&ray, p)?;
                let q = ray.at(t);
                (self.in_front(q) && in_polygon(pts, p.n, q)).then(|| hit(3, 0.0, q, part))
            };
            // Closest side of a closed outline
            let side = |sides: &[(V3, V3)]| {
                sides
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &(a, b))| curve(self.pick_on(&Value::Line(Line { p: a, d: b - a, ext: Extent::Segment }), s), Some((Op::Edge, i as u32 + 1))))
                    .min_by(|a, b| if (a.d - b.d).abs() > 1.5 { a.d.total_cmp(&b.d) } else { b.depth.total_cmp(&a.depth) })
            };
            let found = match v {
                Value::Point(p) => {
                    let d = self.screen_dist(*p, s);
                    (d <= tol + n.style.size as f64).then(|| hit(0, d, *p, None))
                }
                Value::Function(_) => curve(self.pick_on(v, s), None),
                Value::Text { .. } | Value::Num(_) | Value::Area(_) => label(self, doc, set, n, v, &places).and_then(|Tag { at: q, anchor: a, text: t, .. }| {
                    let b = label_box(q, a, &t, font_of(set, n));
                    let m = tol * 0.3;
                    let at = match v {
                        Value::Text { at, .. } => *at,
                        _ => self.target,
                    };
                    (s[0] >= b[0] - m && s[0] <= b[2] + m && s[1] >= b[1] - m && s[1] <= b[3] + m).then(|| hit(1, 0.0, at, None))
                }).or_else(|| {
                    let Value::Area(k) = v else { return None };
                    let q = ray.at(line_plane(&ray, &Plane { p: ORIGIN, n: Z })?);
                    let seen = self.frame().is_some_and(|f| (f.x0..=f.x1).contains(&q.x) && (f.y0..=f.y1).contains(&q.y));
                    (n.style.fill > 0.0 && seen && k.has(q)).then(|| hit(3, 0.0, q, None))
                }),
                Value::Angle(a) => {
                    let mut q: Vec<P2> = angle_outline(a, ANGLE_R / self.px(a.at)).iter().map(|&p| self.project(p)).collect();
                    q.push(self.project(a.at));
                    (self.screen_dist(a.at, s) > 5.0 && inside(&q, s)).then(|| hit(1, 1.0, a.at, None))
                }
                Value::Line(_) | Value::Conic(_) => curve(self.pick_on(v, s), None).or_else(|| match v {
                    Value::Conic(c) if n.style.fill > 0.0 => {
                        let q = ray.at(line_plane(&ray, &c.plane())?);
                        c.inside(q).then(|| hit(3, 0.0, q, None))
                    }
                    _ => None,
                }),
                Value::Vector { at, v } => curve(self.pick_on(&Value::Line(Line { p: *at, d: *v, ext: Extent::Segment }), s), None),
                Value::Polygon(p) => {
                    let sides: Vec<_> = (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).collect();
                    side(&sides).or_else(|| polygon_plane(p).filter(|_| n.style.fill > 0.0).and_then(|pl| face(&pl, p, None)))
                }
                Value::Curve { runs, closed } => curve(self.pick_on(v, s), None).or_else(|| {
                    (*closed && n.style.fill > 0.0).then(|| runs.iter().find_map(|r| face(&polygon_plane(r)?, r, None))).flatten()
                }),
                Value::Plane(p) => {
                    let q = self.plane_patch(p, reach);
                    let sides: Vec<_> = (0..4).map(|i| (q[i], q[(i + 1) % 4])).collect();
                    side(&sides).map(|h| Hit { part: None, ..h }).or_else(|| face(p, &q, None))
                }
                Value::Sphere { c, r: k } => match self.on_ball(&ray, *c, *k) {
                    Some(q) => Some(hit(3, 0.0, q, None)),
                    None => self.pick_on(v, s).filter(|&p| self.screen_dist(p, s) <= r).map(|p| hit(3, 1.0, p, None)),
                },
                Value::Solid(k @ Solid::Poly { verts, faces }) => {
                    let e: Vec<_> = k.edges().iter().map(|&(a, b)| (verts[a as usize], verts[b as usize])).collect();
                    out.extend(side(&e));
                    (0..faces.len())
                        .filter_map(|i| {
                            let f = k.face(i)?;
                            face(&polygon_plane(&f)?, &f, Some((Op::Face, i as u32 + 1)))
                        })
                        .max_by(|a, b| a.depth.total_cmp(&b.depth))
                }
                Value::Solid(k) => line_solid(&ray, k).into_iter().map(|t| ray.at(t)).find(|&q| self.in_front(q)).map(|q| hit(3, 0.0, q, None)),
                _ => None,
            };
            out.extend(found);
        }
        // What is behind the viewer is not drawn either.
        out.retain(|h| self.in_front(h.at));
        sort_hits(&mut out);
        out
    }

    /// Point or measurement whose label is under the pointer.
    pub fn label_at(&self, doc: &Doc, set: &Settings, s: P2) -> Option<(u32, [f32; 2])> {
        let mut all: Vec<_> = doc.iter().filter(|(n, v)| doc.is_shown(n) && n.kind != Kind::Text && v.is_defined()).collect();
        let strokes = Strokes::new(self, &self.axis_lines(set), all.iter().copied()).spread(self, doc, set, &all);
        all.reverse();
        all.iter().find_map(|(n, v)| {
            let tag = label(self, doc, set, n, v, &strokes)?;
            let b = label_box(tag.at, tag.anchor, &tag.text, font_of(set, n));
            (s[0] >= b[0] - 2.0 && s[0] <= b[2] + 2.0 && s[1] >= b[1] && s[1] <= b[3]).then_some((n.id, tag.off))
        })
    }
}

enum Path {
    Seg(Line),
    Conic(Conic, f64, f64),
    Points(Vec<V3>),
}

struct Ink {
    id: Option<u32>,
    path: Path,
    color: u32,
    width: f32,
    dash: u8,
    glow: Option<(u32, f32)>,
    /// Which of two identical segments is kept
    rank: u8,
}

/// Two dashed copies of one edge would look solid, so only the most specific one is drawn.
fn merge(inks: &mut Vec<Ink>, eps: f64) {
    let ends = |i: &Ink| match &i.path {
        Path::Seg(l) if l.ext == Extent::Segment => Some((l.p, l.p + l.d)),
        _ => None,
    };
    let tol = eps * 10.0;
    let mut segs: Vec<(usize, V3, V3)> = inks.iter().enumerate().filter_map(|(i, k)| ends(k).map(|(a, b)| (i, a, b))).collect();
    // Sorted by the middle, equal segments are neighbours.
    segs.sort_by(|a, b| (a.1.x + a.2.x).total_cmp(&(b.1.x + b.2.x)));
    let mut drop = vec![false; inks.len()];
    for i in 0..segs.len() {
        let (k, a, b) = segs[i];
        for &(m, c, d) in &segs[i + 1..] {
            if (c.x + d.x) - (a.x + b.x) > 2.0 * tol {
                break;
            }
            let same = a.dist(c) <= tol && b.dist(d) <= tol || a.dist(d) <= tol && b.dist(c) <= tol;
            if same && inks[k].id.is_some() && inks[m].id.is_some() {
                let (x, y) = ((inks[k].rank, k), (inks[m].rank, m));
                let (loser, winner) = if x < y { (k, m) } else { (m, k) };
                if !drop[loser] {
                    drop[loser] = true;
                    // A selected solid still shows its glow.
                    if inks[winner].glow.is_none() {
                        inks[winner].glow = inks[loser].glow;
                    }
                }
            }
        }
    }
    let mut i = 0;
    inks.retain(|_| {
        i += 1;
        !drop[i - 1]
    });
}

fn outline(v: &Value) -> Vec<Vec<V3>> {
    let closed = |p: &[V3]| p.iter().chain(p.first()).copied().collect::<Vec<_>>();
    match v {
        Value::Polygon(p) => vec![closed(p)],
        Value::Curve { runs, closed: c } => runs.iter().map(|r| if *c { closed(r) } else { r.clone() }).collect(),
        _ => vec![],
    }
}

/// Splits a sampled outline into smooth parts and long straight sides.
fn split_long(p: &[V3], out: &mut dyn FnMut(Path)) {
    if p.len() < 2 {
        return;
    }
    let mut len: Vec<f64> = p.windows(2).map(|w| w[0].dist(w[1])).collect();
    len.sort_by(f64::total_cmp);
    let long = if p.len() < 12 { 0.0 } else { 3.0 * len[len.len() / 2] };
    let mut run = vec![p[0]];
    for w in p.windows(2) {
        if w[0].dist(w[1]) >= long {
            if run.len() > 1 {
                out(Path::Points(std::mem::take(&mut run)));
            }
            out(Path::Seg(Line { p: w[0], d: w[1] - w[0], ext: Extent::Segment }));
            run = vec![w[1]];
        } else {
            run.push(w[1]);
        }
    }
    if run.len() > 1 {
        out(Path::Points(run));
    }
}
