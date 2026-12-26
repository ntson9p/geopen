//! The construction: a dependency graph of objects in topological order.

use std::sync::Arc;

use crate::algebra::check::change;
use crate::algebra::simplify::bin;
use crate::algebra::command::{Fail, LONGEST, SHOWN, answer, by_equation, closed, exact, exact_number, number};
use crate::expr::*;
use crate::function::{Fun, with_doubt};
use crate::json::{Json, ObjW};
use crate::math::*;
use crate::ops::*;
use crate::value::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    None,
    Name,
    Value,
    NameValue,
    Caption,
}

impl Label {
    const ALL: [(Label, &'static str); 5] = [
        (Label::None, "none"),
        (Label::Name, "name"),
        (Label::Value, "value"),
        (Label::NameValue, "both"),
        (Label::Caption, "caption"),
    ];
    pub fn key(self) -> &'static str {
        Label::ALL.iter().find(|x| x.0 == self).map_or("none", |x| x.1)
    }
    pub fn from_key(s: &str) -> Option<Label> {
        Label::ALL.iter().find(|x| x.1 == s).map(|x| x.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub color: u32,
    /// Opacity of filled areas, 0 to 1
    pub fill: f32,
    pub width: f32,
    pub size: f32,
    /// 0 solid, 1 dashed, 2 dotted
    pub dash: u8,
    pub visible: bool,
    pub label: Label,
    pub off: [f32; 2],
    pub caption: String,
    /// Not movable with the pointer
    pub fixed: bool,
    /// Equal-length or equal-angle marks
    pub ticks: u8,
    pub trace: bool,
    /// Slider range and step for free numbers
    pub range: [f64; 3],
    /// The object is drawn only while this is true. It is looked up when drawing and is no
    /// dependency, so it may use any object and cannot make a circle.
    pub when: Option<Arc<Expr>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: Id,
    pub name: String,
    pub op: Op,
    pub kind: Kind,
    pub args: Vec<Expr>,
    /// Coordinates of free objects, or the position on a path
    pub st: [f64; 3],
    /// Literal parts of a text; the arguments go in between
    pub lits: Vec<String>,
    pub style: Style,
    /// Solid or polygon this vertex, edge or face was created with
    pub owner: Option<Id>,
    deps: Vec<Id>,
}

impl Node {
    pub fn deps(&self) -> &[Id] {
        &self.deps
    }
    pub fn is_free(&self) -> bool {
        self.op == Op::Free
    }
    /// The letter of the variable of a function
    pub fn var(&self) -> &str {
        self.lits.first().filter(|_| self.kind == Kind::Function).map_or("x", |v| v)
    }
    /// Can the pointer move it directly?
    pub fn is_movable(&self) -> bool {
        matches!(self.op, Op::Free | Op::PointOn | Op::PointIn) && !self.style.fixed
    }
}

/// The built-in axes and the drawing plane. They cannot be changed or deleted.
pub const AXIS_X: Id = 0;
pub const AXIS_Y: Id = 1;
pub const AXIS_Z: Id = 2;
pub const PLANE_XY: Id = 3;
pub const FIRST_ID: Id = 4;

const NONE: u32 = u32::MAX;

#[derive(Clone, Default)]
pub struct Doc {
    nodes: Vec<Arc<Node>>,
    vals: Vec<Value>,
    /// Values that are only as good as the numbers of the machine and not proven
    doubts: Vec<bool>,
    /// Position of each id in `nodes`
    pos: Vec<u32>,
    /// Decimals of values inside of texts
    digits: usize,
}

pub type Snapshot = Vec<Arc<Node>>;

impl Scope for Doc {
    fn lookup(&self, name: &str) -> Option<Id> {
        let plain;
        let name = if name.contains('{') {
            plain = plain_name(name);
            &plain
        } else {
            name
        };
        self.nodes.iter().find(|n| n.name == name).map(|n| n.id)
    }
    fn kind(&self, id: Id) -> Kind {
        self.get(id).map_or(Kind::Num, |n| n.kind)
    }
    fn value(&self, id: Id) -> &Value {
        self.pos.get(id as usize).and_then(|&i| self.vals.get(i as usize)).unwrap_or(&Value::Undef)
    }
    fn name(&self, id: Id) -> &str {
        self.get(id).map_or("?", |n| &n.name)
    }
    fn digits(&self) -> usize {
        self.digits
    }
    fn var_of(&self, id: Id) -> &str {
        self.get(id).map_or("x", Node::var)
    }
    fn is_typed(&self, id: Id) -> bool {
        self.get(id).is_some_and(|n| n.op == Op::Free)
    }
    fn uses(&self, id: Id, other: Id) -> bool {
        let (mut todo, mut next) = (vec![id], 0);
        while let Some(&i) = todo.get(next) {
            if i == other {
                return true;
            }
            for &d in self.get(i).map_or(&[][..], |n| &n.deps) {
                if !todo.contains(&d) {
                    todo.push(d);
                }
            }
            next += 1;
        }
        false
    }
    fn exact(&self, id: Id, top: &dyn Scope, left: &mut usize) -> Result<Expr, Fail> {
        let n = self.get(id).ok_or(Fail::Undefined)?;
        match (n.op, n.kind, n.args.first()) {
            (Op::Free, Kind::Num, _) => Ok(Expr::Num(n.st[0])),
            (Op::Free, Kind::Angle, _) => Ok(Expr::Deg(Box::new(Expr::Num(in_degrees(n.st[0]))))),
            (Op::Expr, Kind::Function, Some(e)) => closed(e, &Within(top, n.var()), left),
            (Op::Expr, Kind::Num | Kind::Angle | Kind::Bool, Some(e)) => closed(e, top, left),
            (op, _, _) if op.is_algebra() => Ok(answer(op, &n.args, top)?.finite()?.e),
            (Op::Expr, Kind::Line | Kind::Conic, Some(e)) if let Some(f) = closed(e, top, left).ok().and_then(|e| by_equation(&e)) => Ok(f),
            // How it depends on an unknown is not known.
            _ if top.is_open(id) => Err(Fail::Hard),
            (_, Kind::Line | Kind::Conic, _) => {
                let [a, b, c] = crate::study::numbers(self.value(id)).ok_or(Fail::Undefined)?.map(|v| Box::new(Expr::Near(v)));
                let x = || Box::new(Expr::Var(0));
                let square = Expr::Bin('*', a, Box::new(Expr::Bin('^', x(), Box::new(Expr::Num(2.0)))));
                let line = Expr::Bin('+', Box::new(Expr::Bin('*', b, x())), c);
                Ok(Expr::Bin('+', Box::new(square), Box::new(line)))
            }
            _ => number(self.value(id)),
        }
    }
    fn equation(&self, id: Id, top: &dyn Scope, left: &mut usize) -> Result<Expr, Fail> {
        let near = |v: f64| Expr::Near(v);
        let (x, y) = (Expr::Var(0), Expr::Var(1));
        let square = |a: Expr| bin('^', a, Expr::Num(2.0));
        let n = self.get(id).ok_or(Fail::Undefined)?;
        if let (Op::Expr, Some(e)) = (n.op, n.args.first()) {
            let e = closed(e, top, left)?;
            return Ok(match e {
                Expr::Bin('-', l, r) => bin('≡', *l, *r),
                e => bin('≡', e, Expr::Num(0.0)),
            });
        }
        if top.is_open(id) {
            return Err(Fail::Hard);
        }
        match self.value(id) {
            Value::Line(l) if l.ext == Extent::Line && l.p.z == 0.0 && l.d.z == 0.0 => Ok(match crate::study::numbers(self.value(id)) {
                Some([_, m, b]) => bin('≡', y, bin('+', bin('*', near(m), x), near(b))),
                None => bin('≡', x, near(l.p.x)),
            }),
            Value::Conic(c) if c.arc.is_none() && c.c.z == 0.0 && c.n().z.abs() >= 1.0 - 1e-12 => {
                if c.is_circle() {
                    return Ok(bin('≡', bin('+', square(bin('-', x, near(c.c.x))), square(bin('-', y, near(c.c.y)))), near(c.a * c.a)));
                }
                let k = crate::show::equation(c);
                let parts = [square(x.clone()), bin('*', x.clone(), y.clone()), square(y.clone()), x, y];
                let sum = parts.into_iter().zip(k).map(|(p, k)| bin('*', near(k), p)).reduce(|a, b| bin('+', a, b)).ok_or(Fail::Hard)?;
                Ok(bin('≡', sum, near(k[5])))
            }
            _ => Err(Fail::Hard),
        }
    }
}

/// An angle in degrees: a short number, if it means the same angle
fn in_degrees(v: f64) -> f64 {
    let d = v * 180.0 / PI;
    let r = (d * 1e9).round() / 1e9;
    if r * PI / 180.0 == v || (r - d).abs() < 1e-12 * d.abs() { r } else { d }
}

/// Everything needed to create an object except its name.
pub struct Def {
    pub op: Op,
    pub kind: Kind,
    pub args: Vec<Expr>,
    pub st: [f64; 3],
    pub lits: Vec<String>,
}

impl Def {
    pub fn new(op: Op, kind: Kind, args: Vec<Expr>) -> Def {
        Def { op, kind, args, st: [0.0; 3], lits: vec![] }
    }
    pub fn free(kind: Kind, st: [f64; 3]) -> Def {
        Def { op: Op::Free, kind, args: vec![], st, lits: vec![] }
    }
    pub fn point(p: V3) -> Def {
        Def::free(Kind::Point, [p.x, p.y, p.z])
    }
}

/// Command call on objects with the right kinds; `None` if no command form fits.
pub fn call(doc: &Doc, name: &str, args: Vec<Expr>) -> Option<Def> {
    let kinds: Vec<Kind> = args.iter().map(|a| a.kind(doc).ok()).collect::<Option<_>>()?;
    let (op, out, _) = find_cmd(name, &kinds)?;
    Some(Def::new(op, resolve_kind(op, out, &kinds), args))
}

const BLUE: u32 = 0x1565c0;
/// Colours of graphs, in this order. Neighbours can be told apart with every kind of colour vision.
pub const GRAPHS: [u32; 5] = [BLUE, RED, 0x00897b, 0x8e24aa, ORANGE];
const DARK: u32 = 0x37474f;
const GREEN: u32 = 0x2e7d32;
const RED: u32 = 0xc62828;
const PURPLE: u32 = 0x6a1b9a;
pub const ORANGE: u32 = 0xb35c00;

/// Numbers that are drawn as an area
pub const AREAS: &[Op] = &[Op::Integral, Op::AreaF, Op::LowerSum, Op::UpperSum, Op::RectangleSum, Op::TrapezoidalSum];

pub fn default_style(op: Op, kind: Kind) -> Style {
    let movable = matches!(op, Op::Free | Op::PointOn | Op::PointIn);
    let color = match kind {
        Kind::Point if op == Op::Free => BLUE,
        Kind::Point if movable => 0x0288a8,
        Kind::Point => DARK,
        Kind::Angle => GREEN,
        Kind::Function => BLUE,
        Kind::Num if AREAS.contains(&op) => ORANGE,
        Kind::Curve if op == Op::Polyline => DARK,
        Kind::Polygon | Kind::Curve => ORANGE,
        Kind::Plane => 0x00838f,
        Kind::Sphere | Kind::Solid => PURPLE,
        Kind::Vector => RED,
        _ => DARK,
    };
    let fill = match kind {
        Kind::Num if AREAS.contains(&op) => 0.25,
        Kind::Polygon | Kind::Angle | Kind::Solid => 0.15,
        Kind::Sphere | Kind::Plane => 0.12,
        Kind::Curve if !matches!(op, Op::Locus | Op::Polyline) => 0.3,
        Kind::Arc if matches!(op, Op::Sector | Op::Sector3) => 0.15,
        _ => 0.0,
    };
    Style {
        color,
        fill,
        width: 2.0,
        size: if movable { 5.0 } else { 4.0 },
        dash: if op == Op::AsymptoteF { 1 } else { 0 },
        visible: true,
        label: match kind {
            Kind::Point => Label::Name,
            Kind::Num => Label::NameValue,
            Kind::Angle => Label::Value,
            Kind::Text => Label::Value,
            Kind::Function => Label::Name,
            _ => Label::None,
        },
        off: [0.0, 0.0],
        caption: String::new(),
        fixed: false,
        ticks: 0,
        trace: false,
        range: if kind == Kind::Angle { [0.0, TAU, PI / 180.0] } else { [-5.0, 5.0, 0.1] },
        when: None,
    }
}

/// `Solve(x = a, x)`: the name and what stands between the commas
fn arguments(src: &str) -> Option<(&str, Vec<&str>)> {
    let (name, rest) = src.trim().split_once('(')?;
    let rest = rest.strip_suffix(')')?;
    let (mut depth, mut from, mut out) = (0, 0, vec![]);
    for (i, c) in rest.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                out.push(rest[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
        if depth < 0 {
            return None;
        }
    }
    out.push(rest[from..].trim());
    name.chars().all(char::is_alphabetic).then_some((name, out))
}

impl Doc {
    pub fn new() -> Doc {
        let mut d = Doc { digits: 2, ..Doc::default() };
        for (id, name, op, kind) in [
            (AXIS_X, "xAxis", Op::AxisX, Kind::Line),
            (AXIS_Y, "yAxis", Op::AxisY, Kind::Line),
            (AXIS_Z, "zAxis", Op::AxisZ, Kind::Line),
            (PLANE_XY, "xOyPlane", Op::PlaneXY, Kind::Plane),
        ] {
            let node = d.node(id, name.into(), Def::new(op, kind, vec![]));
            d.nodes.push(Arc::new(node));
        }
        d.rebuild();
        d
    }

    fn node(&self, id: Id, name: String, def: Def) -> Node {
        let mut deps = vec![];
        def.args.iter().for_each(|a| a.deps(&mut deps));
        Node {
            id,
            name,
            op: def.op,
            kind: def.kind,
            style: default_style(def.op, def.kind),
            args: def.args,
            st: def.st,
            lits: def.lits,
            owner: None,
            deps,
        }
    }

    /// Restores positions and values after the node list changed.
    fn rebuild(&mut self) {
        self.pos.clear();
        for (i, n) in self.nodes.iter().enumerate() {
            let id = n.id as usize;
            if self.pos.len() <= id {
                self.pos.resize(id + 1, NONE);
            }
            self.pos[id] = i as u32;
        }
        self.vals = vec![Value::Undef; self.nodes.len()];
        self.doubts = vec![false; self.nodes.len()];
        for i in 0..self.nodes.len() {
            self.set(i);
        }
    }
    fn set(&mut self, i: usize) {
        crate::function::set_digits(self.digits);
        let (v, doubt) = with_doubt(|| self.compute(i));
        self.vals[i] = v;
        self.doubts[i] = doubt || self.nodes[i].deps.iter().any(|&d| self.index(d).is_some_and(|i| self.doubts[i]));
    }
    /// Is the value perhaps not exact, because no proof was found?
    pub fn in_doubt(&self, id: Id) -> bool {
        self.index(id).is_some_and(|i| self.doubts[i])
    }

    fn index(&self, id: Id) -> Option<usize> {
        self.pos.get(id as usize).filter(|&&i| i != NONE).map(|&i| i as usize)
    }
    pub fn get(&self, id: Id) -> Option<&Node> {
        self.index(id).map(|i| &*self.nodes[i])
    }
    fn get_mut(&mut self, id: Id) -> Option<&mut Node> {
        let i = self.index(id)?;
        Some(Arc::make_mut(&mut self.nodes[i]))
    }
    pub fn value(&self, id: Id) -> &Value {
        Scope::value(self, id)
    }
    pub fn find(&self, name: &str) -> Option<Id> {
        self.lookup(name)
    }
    /// User objects with their values, in creation order.
    pub fn iter(&self) -> impl Iterator<Item = (&Node, &Value)> {
        self.nodes.iter().map(|n| &**n).zip(&self.vals).filter(|(n, _)| n.id >= FIRST_ID)
    }
    /// Is the object drawn at the moment?
    pub fn is_shown(&self, n: &Node) -> bool {
        n.style.visible && self.is_met(n)
    }
    /// Is its condition true? An undefined condition is not.
    pub fn is_met(&self, n: &Node) -> bool {
        n.style.when.as_ref().is_none_or(|e| e.eval(self) == Value::Bool(true))
    }
    /// Sets the condition for drawing an object; an empty text removes it.
    pub fn set_when(&mut self, id: Id, src: &str) -> Result<(), Error> {
        let e = if src.trim().is_empty() { None } else { Some(Arc::new(parse_condition(src, self)?)) };
        self.set_style(id, |s| s.when = e);
        Ok(())
    }
    pub fn len(&self) -> usize {
        self.nodes.len() - FIRST_ID as usize
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn set_digits(&mut self, n: usize) {
        if self.digits != n {
            self.digits = n;
            self.rebuild();
        }
    }
    pub fn snapshot(&self) -> Snapshot {
        self.nodes.clone()
    }
    pub fn restore(&mut self, s: &Snapshot) {
        self.nodes.clone_from(s);
        self.rebuild();
    }

    // -------------------------------------------------------------------- evaluation

    fn compute(&self, i: usize) -> Value {
        let n = &self.nodes[i];
        match n.op {
            Op::Free => match n.kind {
                Kind::Num => Value::num(n.st[0]),
                Kind::Angle => Value::Num(Num { v: n.st[0], unit: Unit::Angle, at: None }),
                Kind::Bool => Value::Bool(n.st[0] != 0.0),
                Kind::Text => Value::Text { s: self.text(n), at: v3(n.st[0], n.st[1], n.st[2]) },
                _ => Value::Point(v3(n.st[0], n.st[1], n.st[2])),
            },
            Op::Expr => match n.args.first() {
                Some(e) if n.kind == Kind::Function => Value::Function(Arc::new(Fun::new(e, &Within(self, n.var())))),
                Some(e) if e.has_vars() => match e.solve(self) {
                    // `x + a*z = 1` with a = 0 is still a plane.
                    Value::Line(l) if n.kind == Kind::Plane => l.d.cross(Z).unit().map_or(Value::Undef, |n| Value::Plane(Plane { p: l.p, n: canonical(n) })),
                    v => same_kind(v, n.kind),
                },
                Some(e) => e.eval(self),
                None => Value::Undef,
            },
            Op::Locus => self.locus(n).unwrap_or(Value::Undef),
            op if op.is_algebra() || op == Op::Study => same_kind(Expr::Cmd(op, n.kind, n.args.clone()).eval(self), n.kind),
            op => {
                let a: Vec<Value> = n.args.iter().map(|e| e.eval(self)).collect();
                match eval(op, &a, n.st) {
                    // Circles through the centre of an inversion become lines and lines circles.
                    v @ (Value::Line(_) | Value::Conic(_)) if op == Op::Invert => v,
                    v => same_kind(v, n.kind),
                }
            }
        }
    }

    /// The variable of the first function in a formula
    fn var_in(&self, e: &Expr) -> &str {
        let mut id = None;
        change(e, &mut |e| {
            if let Expr::Call(i, _, a) = e && id.is_none() && **a == Expr::Var(0) {
                id = Some(*i);
            }
            None
        });
        id.map_or("x", |i| self.var_of(i))
    }
    /// What is shown for a limit that is no number: ∞, or what the function does on both sides if that is not the same
    pub fn limit_text(&self, op: Op, args: &[Expr]) -> Option<String> {
        let far = |s: i32| if s > 0 { "∞" } else { "−∞" };
        if !op.is_limit() {
            return None;
        }
        match answer(op, args, self) {
            Ok(a) => a.e.infinite().map(|s| far(s).into()),
            Err(Fail::Undefined) if op == Op::Limit && args.last().is_some_and(|a| a.infinite().is_none()) => {
                let side = |op: Op| match answer(op, args, self) {
                    Ok(a) => Some(match (a.e.infinite(), a.e.eval(self)) {
                        (Some(s), _) => far(s).into(),
                        (_, v @ Value::Num(_)) => format!("{}{}", if a.sure { "" } else { "≈ " }, exact_number(&a.e, v.number()?, self.digits, SHOWN, self).flatten().unwrap_or_else(|| crate::show::value(&v, self.digits))),
                        _ => a.text(self),
                    }),
                    Err(Fail::Undefined) => Some("?".into()),
                    Err(_) => None,
                };
                let (l, r) = (side(Op::LimitBelow)?, side(Op::LimitAbove)?);
                let place = match args.last()? {
                    e @ (Expr::Num(0.0..) | Expr::Pi | Expr::E | Expr::Letter(_)) => crate::show::formula(e, self),
                    Expr::Ref(i) => self.name(*i).into(),
                    e => format!("({})", crate::show::formula(e, self)),
                };
                (l != "?" || r != "?").then(|| format!("? ({place}⁻: {l}; {place}⁺: {r})"))
            }
            Err(_) => None,
        }
    }
    fn text(&self, n: &Node) -> String {
        let mut s = String::new();
        crate::function::set_digits(self.digits);
        for (i, l) in n.lits.iter().enumerate() {
            s.push_str(l);
            if let Some(e) = n.args.get(i) {
                let (v, doubt) = with_doubt(|| match e {
                    // `{E + 1}` for a formula E with letters
                    Expr::Bin(..) | Expr::Neg(_) | Expr::Fn(..) if e.kind(self) == Ok(Kind::Formula) => Expr::Cmd(Op::Simplify, Kind::Formula, vec![e.clone()]).eval(self),
                    // `{Derivative(s)}` for a function s of t
                    Expr::Lambda(a) => e.eval(&Within(self, self.var_in(a))),
                    e => e.eval(self),
                });
                s.push_str(if doubt && v.is_defined() { "≈" } else { "" });
                // `{L}` for a limit L that is ∞
                let limit = match e {
                    Expr::Ref(i) => self.get(*i).and_then(|n| self.limit_text(n.op, &n.args)),
                    Expr::Cmd(op, _, args) => self.limit_text(*op, args),
                    _ => None,
                }.filter(|_| !v.is_defined());
                s.push_str(&limit.unwrap_or_else(|| crate::show::value(&v, self.digits)));
            }
        }
        s
    }

    /// Recomputes the objects that depend on `ids`, each once.
    pub fn update(&mut self, ids: &[Id]) {
        let mut dirty = vec![false; self.pos.len()];
        let mut from = usize::MAX;
        for &id in ids {
            if let Some(i) = self.index(id) {
                dirty[id as usize] = true;
                from = from.min(i);
            }
        }
        for i in from.min(self.nodes.len())..self.nodes.len() {
            let n = &self.nodes[i];
            if dirty[n.id as usize] || n.deps.iter().any(|&d| dirty[d as usize]) {
                dirty[n.id as usize] = true;
                self.set(i);
            }
        }
    }

    /// Every position of `args[0]` while the point `args[1]` runs along its path.
    fn locus(&self, n: &Node) -> Option<Value> {
        let (q, Expr::Ref(p)) = (n.args.first()?, n.args.get(1)?) else { return None };
        let mover = self.get(*p)?;
        // A number runs through its slider range, a point along its path.
        let slider = mover.op == Op::Free && matches!(mover.kind, Kind::Num | Kind::Angle);
        if mover.op != Op::PointOn && !slider {
            return None;
        }
        let path = if slider { self.value(*p).clone() } else { mover.args.first()?.eval(self) };
        let (a, b): (f64, f64) = match &path {
            Value::Num(_) => (mover.style.range[0], mover.style.range[1]),
            Value::Line(l) => match l.ext {
                Extent::Segment => (0.0, 1.0),
                Extent::Ray => (0.0, 0.5),
                Extent::Line => (-0.5, 0.5),
            },
            Value::Conic(c) => match (c.kind, c.arc) {
                (_, Some(_)) => (0.0, 1.0),
                (ConicKind::Ellipse, _) => (0.0, TAU),
                (ConicKind::Parabola, _) => (-0.5, 0.5),
                (ConicKind::Hyperbola, _) => (-0.5, 1.5),
            },
            Value::Polygon(v) => (0.0, v.len() as f64),
            Value::Curve { .. } => (0.0, 1.0),
            Value::Function(_) => (-0.5, 0.5),
            _ => return None,
        };
        // Unbounded paths are walked through a tangent map that covers the whole line.
        let unbounded = |s: f64| {
            let scale = match &path {
                Value::Line(l) => 10.0 / l.d.len().max(1e-9),
                Value::Conic(c) => 2.0 + (10.0 / c.a).sqrt(),
                _ => 1.0,
            };
            scale * (PI * s.clamp(-0.4999, 0.4999)).tan()
        };
        let pos = |s: f64| match &path {
            Value::Line(l) if l.ext != Extent::Segment => unbounded(s),
            Value::Function(_) => 5.0 * unbounded(s),
            Value::Conic(c) if c.kind == ConicKind::Parabola => unbounded(s),
            Value::Conic(c) if c.kind == ConicKind::Hyperbola => {
                let (k, sign) = if s < 0.5 { (s, 1.0) } else { (s - 1.0, -1.0) };
                sign * (8.0 * k).exp()
            }
            _ => s,
        };

        // Objects between the moving point and the traced one.
        let ip = self.index(*p)?;
        let mut from_p = vec![false; self.pos.len()];
        from_p[*p as usize] = true;
        let mut chain: Vec<usize> = vec![];
        for (i, m) in self.nodes.iter().enumerate().skip(ip + 1) {
            if m.deps.iter().any(|&d| from_p[d as usize]) {
                from_p[m.id as usize] = true;
                chain.push(i);
            }
        }
        let mut need = vec![false; self.pos.len()];
        let mut ends = vec![];
        q.deps(&mut ends);
        ends.iter().for_each(|&d| need[d as usize] = true);
        for &i in chain.iter().rev() {
            let m = &self.nodes[i];
            if need[m.id as usize] {
                m.deps.iter().for_each(|&d| need[d as usize] = true);
            }
        }
        chain.retain(|&i| need[self.nodes[i].id as usize]);
        if !ends.iter().any(|&d| from_p[d as usize]) || chain.iter().any(|&i| self.nodes[i].op == Op::Locus) {
            return None;
        }

        // The same graph with other values.
        let mut work = self.clone();
        let mut spot = |part: usize, s: f64| -> Option<V3> {
            work.vals[ip] = match &path {
                Value::Num(n) => Value::Num(Num { v: s, ..*n }),
                _ => place(&path, false, [pos(s), part as f64, 0.0]).map_or(Value::Undef, Value::Point),
            };
            for &i in &chain {
                work.vals[i] = work.compute(i);
            }
            if let Value::Point(p) = q.eval(&work) { Some(p) } else { None }
        };

        // A section or a net may have several parts.
        let parts = if let Value::Curve { runs, .. } = &path { runs.len() } else { 1 };
        let mut runs: Vec<Vec<V3>> = vec![];
        for part in 0..parts {
            let mut at = |s: f64| spot(part, s);
            // Every corner of the path is among the samples.
            let sides = match &path {
                Value::Polygon(v) => v.len(),
                Value::Curve { runs, closed } => runs[part].len().saturating_sub(usize::from(!closed)),
                _ => 1,
            };
            let count = (240 / parts).max(60).div_ceil(sides.max(1)) * sides.max(1);
            let samples: Vec<(f64, Option<V3>)> = (0..=count)
                .map(|i| {
                    let s = a + (b - a) * i as f64 / count as f64;
                    (s, at(s))
                })
                .collect();
            let mut steps: Vec<f64> =
                samples.windows(2).filter_map(|w| Some(w[0].1?.dist(w[1].1?))).collect();
            steps.sort_by(f64::total_cmp);
            let typical = steps.get(steps.len() / 2).copied().unwrap_or(0.0).max(1e-9);
            let mut run: Vec<V3> = vec![];
            for w in samples.windows(2) {
                if let Some(p) = w[0].1
                    && run.is_empty()
                {
                    run.push(p);
                }
                let broken = refine(&mut at, w[0], w[1], typical, 0, &mut run, &mut runs);
                if broken && !run.is_empty() {
                    runs.push(std::mem::take(&mut run));
                }
            }
            if !run.is_empty() {
                runs.push(run);
            }
        }
        runs.retain(|r| r.len() > 1);
        (!runs.is_empty()).then_some(Value::Curve { runs, closed: false })
    }

    // -------------------------------------------------------------------- editing

    pub fn next_id(&self) -> Id {
        self.pos.len() as Id
    }

    /// Adds an object. A missing or taken name is replaced by a free one.
    pub fn add(&mut self, name: Option<String>, def: Def) -> Id {
        let id = self.next_id();
        let name = name
            .filter(|n| valid_name(n))
            .map(|n| plain_name(&n))
            .filter(|n| !self.is_taken(n, def.kind))
            .unwrap_or_else(|| self.auto_name(&def));
        let node = self.node(id, name, def);
        debug_assert!(node.deps.iter().all(|&d| self.index(d).is_some()));
        self.pos.push(self.nodes.len() as u32);
        self.nodes.push(Arc::new(node));
        self.vals.push(Value::Undef);
        self.doubts.push(false);
        self.set(self.nodes.len() - 1);
        id
    }

    /// Would a new object with this name be mixed up with another one? `f'` belongs to `f`.
    fn is_taken(&self, name: &str, kind: Kind) -> bool {
        self.check_name(name, kind, None).is_err()
    }
    /// Can an object have this name? `f'` belongs to `f`, and `sqrt(x)` is no function of the user.
    fn check_name(&self, name: &str, kind: Kind, own: Option<Id>) -> Result<(), Error> {
        if kind == Kind::Function && callable(name) {
            return err("name", name);
        }
        self.check_free(name, kind, own)
    }
    /// Has nothing else this name?
    fn check_free(&self, name: &str, kind: Kind, own: Option<Id>) -> Result<(), Error> {
        let (base, primes) = without_primes(name);
        let other = |i: &Id| Some(*i) != own;
        let by = self.lookup(name).filter(other).or_else(|| self.lookup(base).filter(other).filter(|&i| primes > 0 && self.kind(i) == Kind::Function));
        if by.is_some() {
            return err("taken", name);
        }
        // With a parabola c, `c'(x)` stands for its derivative as long as no object is called c'.
        if primes > 0 || own.is_some() {
            let mut used = false;
            let mut look = |i: Id, d: u8| {
                let of = |n: &str| format!("{n}{}", "'".repeat(d.into()));
                used |= if own == Some(i) { self.lookup(&of(name)).is_some_and(|j| j != i) } else { of(self.name(i)) == name };
            };
            for n in &self.nodes {
                n.args.iter().for_each(|a| a.derivatives(&mut look));
                n.style.when.iter().for_each(|a| a.derivatives(&mut look));
            }
            if used {
                return err("taken", name);
            }
        }
        match self.nodes.iter().find(|n| kind == Kind::Function && Some(n.id) != own && without_primes(&n.name).0 == name) {
            Some(n) => err("taken", n.name.clone()),
            None => Ok(()),
        }
    }
    /// Is this a letter in something that uses the object? In `s(t) = v t`, v cannot be called t, and in
    /// `Expand((a + b)^2)` with a number a, that cannot be called b.
    fn is_variable(&self, name: &str, id: Id) -> bool {
        let letter = Expr::Letter(name.into());
        self.nodes.iter().any(|n| n.deps.contains(&id) && (n.kind == Kind::Function && n.var() == name || letters_of(n).contains(&letter)))
    }

    /// Is the number a letter in this object, like a in `Solve(f(3) = 18, a)` with f(x) = a x²?
    fn is_unknown(&self, n: &Node, id: Id) -> bool {
        let letter = Expr::Letter(self.name(id).into());
        let mut asked = n.op.is_algebra() && n.args.iter().skip(1).any(|e| *e == letter);
        n.args.iter().for_each(|e| e.commands(&mut |op, args| asked |= op.is_algebra() && args.iter().skip(1).any(|e| *e == letter)));
        asked && self.uses(n.id, id)
    }
    /// Writes other letters into an object: pairs of the old and the new name.
    fn respell(&mut self, id: Id, names: &[(String, String)]) {
        let letter = |n: &str| Expr::Letter(n.into());
        let Some(n) = self.get_mut(id).filter(|_| !names.is_empty()) else { return };
        for e in &mut n.args {
            *e = change(e, &mut |e| names.iter().find(|n| *e == letter(&n.0)).map(|n| letter(&n.1)));
        }
    }

    pub fn auto_name(&self, def: &Def) -> String {
        // Images are called A', A'' …
        if let (Op::MirrorL | Op::MirrorP | Op::MirrorPl | Op::Invert | Op::Rotate | Op::RotateAxis | Op::Translate
            | Op::Translate2 | Op::Dilate, Some(Expr::Ref(i))) = (def.op, def.args.first())
        {
            let mut n = self.name(*i).to_string();
            for _ in 0..4 {
                n.push('\'');
                if !self.is_taken(&n, def.kind) && valid_name(&n) {
                    return n;
                }
            }
        }
        let letters: &[&str] = match def.kind {
            Kind::Point => &[
                "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T",
                "U", "V", "W", "X", "Y", "Z",
            ],
            Kind::Circle | Kind::Arc | Kind::Conic => &["c", "d", "k", "p", "q", "r", "s", "t"],
            Kind::Vector => &["u", "v", "w"],
            Kind::Plane => &["p", "q", "r", "s"],
            Kind::Angle => &["α", "β", "γ", "δ", "ε", "ζ", "η", "θ", "ι", "κ", "λ", "μ", "ν", "ρ", "σ", "τ", "φ", "χ", "ψ", "ω"],
            // A letter would have a meaning in the next formula.
            Kind::Num if def.op.is_algebra() => &["result"],
            Kind::Num | Kind::Bool => &["a", "b", "c", "d", "k", "m", "n"],
            Kind::Polygon if def.op == Op::Face => &["face"],
            Kind::Polygon => &["poly"],
            Kind::Segment if def.op == Op::Edge => &["edge"],
            Kind::Sphere => &["sphere"],
            Kind::Solid => match def.op {
                Op::Prism | Op::PrismH => &["prism"],
                Op::Pyramid | Op::PyramidH => &["pyramid"],
                Op::Cube => &["cube"],
                Op::Tetra => &["tetra"],
                Op::Octa => &["octa"],
                Op::Dodeca => &["dodeca"],
                Op::Icosa => &["icosa"],
                Op::Frustum => &["frustum"],
                Op::Half => &["part"],
                Op::Cone | Op::ConeH | Op::ConeR => &["cone"],
                Op::Cylinder | Op::CylinderH | Op::CylinderR => &["cylinder"],
                _ => &["solid"],
            },
            Kind::Curve => {
                match def.op {
                    Op::Locus => &["loc"],
                    Op::Polyline => &["path"],
                    Op::Net => &["net"],
                    _ => &["section"],
                }
            }
            Kind::Text => &["text"],
            // The h in (f(x + h) − f(x))/h must not be the last result.
            Kind::Function if matches!(def.args.first(), Some(Expr::Cmd(op, ..)) if op.is_algebra()) => &["f_"],
            Kind::Function => &["f", "g", "h", "p", "q", "r", "s"],
            Kind::Formula => &["result"],
            Kind::Study => &["study"],
            _ => &["f", "g", "h", "i", "j", "l", "m", "n"],
        };
        let long = letters.len() == 1;
        for i in 0u32.. {
            for l in letters {
                let n = match i {
                    0 if long => continue,
                    0 => l.to_string(),
                    _ if long => format!("{l}{i}"),
                    _ => format!("{l}_{i}"),
                };
                if !self.is_taken(&n, def.kind) && self.lookup(&format!("{n}'")).is_none() {
                    return n;
                }
            }
        }
        unreachable!("there are more numbers than objects")
    }

    /// Reads a definition such as `Circle(A, 3)`. A missing solution index gives all of them.
    pub fn read(&self, src: &str) -> Result<(Option<String>, Vec<Def>), Error> {
        self.read_as(src, None, None, &[])
    }
    /// The same for something new. A command for algebra must have an answer, or it is said why there is none.
    fn read_new(&self, src: &str, var: Option<&str>) -> Result<(Option<String>, Vec<Def>), Error> {
        let r = self.read_as(src, None, var, &[])?;
        for d in &r.1 {
            let mut bad = Ok(());
            let mut look = |op: Op, args: &[Expr]| {
                if bad.is_err() {
                    return;
                }
                if op.is_algebra() {
                    bad = answer(op, args, self).map(|_| ()).or_else(|f| f.key(op).map_or(Ok(()), |k| err(k, self.with_example(k, op, args, src))));
                } else if op == Op::Study {
                    bad = crate::table::study(args, self).map(|_| ()).or_else(|f| {
                        let k = match f {
                            Fail::Undefined => "novalues",
                            Fail::Range => "range",
                            _ => "nostudy",
                        };
                        err(k, self.with_example(k, op, args, src))
                    });
                }
            };
            d.args.iter().for_each(|e| e.commands(&mut look));
            look(d.op, &d.args);
            bad?;
        }
        Ok(r)
    }

    /// What was typed and, behind the character U+001F, a similar command that has an answer. It was tried.
    fn with_example(&self, key: &str, op: Op, args: &[Expr], src: &str) -> String {
        let ends = |a: f64, b: f64| vec![Expr::Num(a), Expr::Num(b)];
        // The command and what is put in at which place
        let tries: Vec<(Op, usize, Vec<Expr>)> = match key {
            // The unknown of an equation is most likely the last letter.
            "which" => crate::algebra::check::names(args).into_iter().rev().map(|l| (op, 1, vec![l])).collect(),
            "nointegral" if args.len() == 1 => [(0.0, 1.0), (1.0, 2.0), (2.0, 3.0)].map(|(a, b)| (Op::Integral, 1, ends(a, b))).into(),
            "unsolved" | "range" | "nostudy" if args.len() < 3 => vec![(op, args.len(), ends(-5.0, 5.0))],
            _ => vec![],
        };
        let works = |t: String| crate::calculus::brief(|| {
            let (_, defs) = self.read_as(&t, None, None, &[]).ok()?;
            let d = defs.first()?;
            let fine = if d.op.is_algebra() {
                answer(d.op, &d.args, self).is_ok_and(|a| a.e != Expr::Bool(false))
            } else {
                defs.len() > 1 || Expr::Cmd(d.op, d.kind, d.args.clone()).eval(self).is_defined()
            };
            fine.then_some(t)
        });
        let typed = arguments(src).filter(|t| t.1.len() == args.len());
        // It is only a suggestion, so all tries together get half of the work of a command.
        let example = crate::formula::up_to(crate::algebra::ALL / 2, || tries.into_iter().find_map(|(op, i, new)| {
            // As it was typed, if there is nothing else around it
            let own = typed.as_ref().and_then(|(name, a)| {
                let mut a: Vec<String> = a.iter().map(|s| s.to_string()).collect();
                a.splice(i..i, new.iter().map(|e| e.show(self)));
                works(format!("{name}({})", a.join(", ")))
            });
            own.or_else(|| works(crate::expr::show_cmd(op, &[&args[..i], &new[..], &args[i..]].concat(), self)))
        }));
        example.map_or_else(|| src.into(), |t| format!("{src}\u{1f}{t}"))
    }

    /// The same with the known kind of an equation, which may have no solution at the moment, or
    /// with the variable of a function. `letters` are names that stand for nothing in formulas with letters.
    fn read_as(&self, src: &str, known: Option<Kind>, var: Option<&str>, letters: &[String]) -> Result<(Option<String>, Vec<Def>), Error> {
        self.read_once(src, known, var, letters).or_else(|e| {
            let mut first = None;
            for which in COMMAS {
                let Some(other) = with_points(src, self, which) else { continue };
                match self.read_once(&other, known, var, letters) {
                    Ok(r) if which != Commas::Pairs || r.1.iter().any(|d| d.args.iter().any(Expr::has_vars)) => return Ok(r),
                    Ok(_) => {}
                    Err(o) => drop(first.get_or_insert(o)),
                }
            }
            Err(first.filter(|o| o.key == "unknown").unwrap_or(e))
        })
    }
    fn read_once(&self, src: &str, known: Option<Kind>, var: Option<&str>, letters: &[String]) -> Result<(Option<String>, Vec<Def>), Error> {
        let (name, mut stmt) = parse_as(src, &Without(self, letters), var)?;
        // Inside of other commands `Intersect(f, c)` means the first solution.
        match &mut stmt {
            Stmt::Expr(Expr::Cmd(_, _, v)) => v.iter_mut().for_each(|e| e.first_solution(self)),
            Stmt::Expr(e) | Stmt::Function(_, e) => e.first_solution(self),
            Stmt::Equation(l, r) => [l, r].into_iter().for_each(|e| e.first_solution(self)),
            Stmt::Text(_) => {}
        }
        let function = |var: String, e: Expr| Def { lits: if var == "x" { vec![] } else { vec![var] }, ..Def::new(Op::Expr, Kind::Function, vec![e]) };
        let def = match stmt {
            Stmt::Function(var, e) => function(var, e),
            // `y = sin(x)`: not a line or a conic, whatever the values of the sliders are
            Stmt::Equation(Expr::Var(1), e) | Stmt::Equation(e, Expr::Var(1)) if known.is_none() && e.only_x() && e.degree().is_none_or(|d| d > 2) && !crate::function::quadratic(&e, self) => {
                match e.kind(self)? {
                    Kind::Num | Kind::Angle => crate::function::check(&e, self)?,
                    k => return err("type", k.name()),
                }
                function("x".into(), e)
            }
            Stmt::Text(t) => {
                let (lits, args) = parse_text(&t, &Without(self, letters));
                Def { op: Op::Free, kind: Kind::Text, args, st: [0.0; 3], lits }
            }
            Stmt::Equation(l, r) => {
                let e = Expr::Bin('-', Box::new(l), Box::new(r));
                e.kind(self)?;
                let kind = match e.solve(self) {
                    Value::Line(_) => Kind::Line,
                    Value::Plane(_) => Kind::Plane,
                    Value::Conic(c) if c.is_circle() => Kind::Circle,
                    Value::Conic(_) => Kind::Conic,
                    Value::Sphere { .. } => Kind::Sphere,
                    _ if known.is_some() => Kind::Num,
                    _ => return err("equation", src),
                };
                Def::new(Op::Expr, known.unwrap_or(kind), vec![e])
            }
            Stmt::Expr(e) => {
                let kind = e.kind(self)?;
                match e {
                    Expr::Num(v) => Def::free(Kind::Num, [v, 0.0, 0.0]),
                    Expr::Bool(b) => Def::free(Kind::Bool, [b as u8 as f64, 0.0, 0.0]),
                    Expr::Deg(v) if matches!(*v, Expr::Num(_)) => {
                        let Expr::Num(v) = *v else { return err("syntax", src) };
                        Def::free(Kind::Angle, [v * PI / 180.0, 0.0, 0.0])
                    }
                    // A point can be moved, so that its coordinates are numbers of the machine.
                    Expr::Tuple(v) if v.iter().all(|x| matches!(x, Expr::Num(_) | Expr::Big(_))) => {
                        let g = |i: usize| v.get(i).and_then(|x| x.eval(self).number()).unwrap_or(0.0);
                        Def::free(Kind::Point, [g(0), g(1), g(2)])
                    }
                    Expr::Cmd(op, _, args) => {
                        let kinds: Vec<Kind> = args.iter().map(|a| a.kind(self)).collect::<Result<_, _>>()?;
                        let many = wants_index(op, &kinds);
                        if many || op == Op::AreaF {
                            let a: Vec<Value> = args.iter().map(|e| e.eval(self)).collect();
                            if let Some(key) = trouble(op, &a) {
                                let key = if key != "flat?" { key } else if self.is_flat(&args) { "flat" } else { "unproven" };
                                return err(key, self.with_example(key, op, &args, src));
                            }
                            if !many {
                                return Ok((name, vec![Def::new(op, kind, args)]));
                            }
                            // A point that always lies on the curve has one tangent.
                            let k = if matches!(op, Op::Tangent | Op::TangentF) && self.lies_on(&args[0], &args[1]) { 1 } else { slots(op, &a, self.can_change(&args)) };
                            if k == 0 {
                                return err(if op == Op::Asymptote || crate::study::is_for(op) { "none" } else { "empty" }, src);
                            }
                            let defs = (1..=k)
                                .map(|i| {
                                    let mut args = args.clone();
                                    args.push(Expr::Num(i as f64));
                                    Def::new(op, kind, args)
                                })
                                .collect();
                            return Ok((name, defs));
                        }
                        if matches!(op, Op::LowerSum | Op::UpperSum | Op::TrapezoidalSum | Op::RectangleSum)
                            && let Some(n) = args.get(3).filter(|n| !self.can_change(std::slice::from_ref(n))).and_then(|n| n.eval(self).number())
                            && !(n.fract() == 0.0 && (1.0..=crate::study::BARS).contains(&n))
                        {
                            return err("bars", show_num(n));
                        }
                        let mut d = Def::new(op, kind, args);
                        if matches!(op, Op::PointOn | Op::PointIn) {
                            // Start somewhere sensible instead of at parameter zero of nothing.
                            let x = d.args[0].eval(self);
                            d.st = project(&x, op == Op::PointIn, middle(&x)).unwrap_or([0.0; 3]);
                        }
                        d
                    }
                    // F + 1 for a formula F with letters
                    Expr::Bin('+' | '-' | '*' | '/' | '^', ..) | Expr::Neg(_) | Expr::Fn(..) | Expr::Call(..) if kind == Kind::Formula => Def::new(Op::Simplify, kind, vec![e]),
                    // Conditions with letters have a meaning for `Solve` only.
                    Expr::Bin(..) | Expr::Not(_) if kind == Kind::Formula => return err("type", kind.name()),
                    Expr::Ref(_) if kind != Kind::Bool && kind != Kind::Num && kind != Kind::Point && kind != Kind::Angle => {
                        return err("copy", src);
                    }
                    e => Def::new(Op::Expr, kind, vec![e]),
                }
            }
        };
        Ok((name, vec![def]))
    }

    /// Runs one line of input and returns the new objects.
    pub fn define(&mut self, src: &str) -> Result<Vec<Id>, Error> {
        let (name, defs) = self.read_new(src, None)?;
        if let Some(n) = &name {
            if !valid_name(n) {
                return err("name", n.clone());
            }
            if let Some(id) = self.lookup(n) {
                self.replace(id, defs, src)?;
                return Ok(vec![id]);
            }
            if let Some(d) = defs.first() {
                self.check_name(&plain_name(n), d.kind, None)?;
            }
        }
        let many = defs.len() > 1;
        let mut out = vec![];
        for (i, d) in defs.into_iter().enumerate() {
            let n = name.as_ref().map(|n| if many { format!("{n}_{}", i + 1) } else { n.clone() });
            let d = self.with_graph(d, n.as_deref(), &mut out);
            out.push(self.add(n, d));
        }
        Ok(out)
    }
    /// `Study(x^2 - 1)` makes the function first, so that it has a name and a graph.
    fn with_graph(&mut self, mut d: Def, name: Option<&str>, made: &mut Vec<Id>) -> Def {
        if d.op == Op::Study
            && let Some(Expr::Lambda(e)) = d.args.first()
        {
            let known = match &**e {
                Expr::Call(i, 0, a) if **a == Expr::Var(0) && self.kind(*i) == Kind::Function => Some(*i),
                _ => None,
            };
            let id = known.unwrap_or_else(|| {
                let f = Def::new(Op::Expr, Kind::Function, vec![(**e).clone()]);
                // `f = Study(x^2)`: that name is for the table.
                let own = self.auto_name(&f);
                let own = if Some(&own[..]) == name { (1..).map(|i| format!("{own}_{i}")).find(|n| !self.is_taken(n, Kind::Function)) } else { Some(own) };
                let id = self.add(own, f);
                made.push(id);
                id
            });
            d.args[0] = Expr::Ref(id);
        }
        d
    }

    /// Does anything in it depend on something that can be moved?
    fn can_change(&self, e: &[Expr]) -> bool {
        let mut todo = vec![];
        e.iter().for_each(|e| e.deps(&mut todo));
        let mut seen = vec![];
        while let Some(i) = todo.pop() {
            if let Some(n) = self.get(i).filter(|_| i >= FIRST_ID && !seen.contains(&i)) {
                if matches!(n.op, Op::Free | Op::PointOn | Op::PointIn) {
                    return true;
                }
                seen.push(i);
                todo.extend(&n.deps);
            }
        }
        false
    }

    /// Is the point on the curve because of the way they were made?
    fn lies_on(&self, p: &Expr, c: &Expr) -> bool {
        let (Expr::Ref(p), Expr::Ref(c)) = (p, c) else { return false };
        let (Some(pn), Some(cn)) = (self.get(*p), self.get(*c)) else { return false };
        let through: &[usize] = match cn.op {
            Op::CircleP | Op::CircleAxis | Op::Arc | Op::Sector => &[1],
            Op::Semicircle => &[0, 1],
            Op::Circle3 | Op::Arc3 | Op::Sector3 => &[0, 1, 2],
            Op::Ellipse | Op::Hyperbola => &[2],
            Op::Conic5 => &[0, 1, 2, 3, 4],
            _ => &[],
        };
        through.iter().any(|&i| cn.args.get(i) == Some(&Expr::Ref(*p)))
            || matches!(pn.op, Op::PointOn | Op::Intersect | Op::Meet | Op::Root | Op::Extremum | Op::Inflection) && pn.args.iter().take(2).any(|a| *a == Expr::Ref(*c))
    }

    /// Like [`Doc::define`], but skips crossings and what a graph has if they exist already. If nothing is new,
    /// this is the error `copy`.
    pub fn define_new(&mut self, src: &str) -> Result<Vec<Id>, Error> {
        let (name, defs) = self.read_new(src, None)?;
        let (mut out, mut known) = (vec![], None);
        for mut d in defs {
            if let (Op::Intersect, [Expr::Ref(a), Expr::Ref(b), ..]) = (d.op, &d.args[..])
                && a > b
            {
                d.args.swap(0, 1);
            }
            let once = crate::study::is_for(d.op) || matches!(d.op, Op::Intersect | Op::Integral | Op::AreaF | Op::Study) || d.kind == Kind::Function;
            let twin = |n: &Node| once && n.op == d.op && n.kind == d.kind && n.args == d.args && n.lits == d.lits;
            if let Some((n, _)) = self.iter().find(|(n, _)| twin(n)) {
                known = Some(n.name.clone());
                continue;
            }
            let d = self.with_graph(d, name.as_deref(), &mut out);
            let (op, first) = (d.op, d.args.first().cloned());
            let id = self.add(name.clone(), d);
            // The same zero, found in another part of the axis
            let same = |a: &Value, b: &Value| matches!((a, b), (Value::Point(p), Value::Point(q)) if p.dist(*q) <= 1e-9 * (1.0 + p.len()));
            let twin = self.iter().find(|(n, v)| crate::study::is_for(op) && n.id != id && n.op == op && n.args.first() == first.as_ref() && same(v, self.value(id)));
            if let Some((n, _)) = twin {
                known = Some(n.name.clone());
                self.delete(&[id]);
                continue;
            }
            out.push(id);
        }
        match known {
            Some(n) if out.is_empty() => err("copy", n),
            _ => Ok(out),
        }
    }

    /// Changes the definition of an object and keeps its name, look and dependents.
    pub fn redefine(&mut self, id: Id, src: &str) -> Result<(), Error> {
        let var = self.get(id).filter(|n| n.kind == Kind::Function).map(|n| n.var().to_string());
        // The same text as before: its letters stay what they are.
        if self.get(id).is_some_and(|n| !letters_of(n).is_empty() && self.show_def(n) == src.trim()) {
            return Ok(());
        }
        let (_, defs) = self.read_new(src, var.as_deref()).or_else(|e| match &var {
            // x is always understood.
            Some(v) if v != "x" => self.read_new(src, None).ok().filter(|d| d.1.iter().all(|d| d.kind == Kind::Function)).ok_or(e),
            _ => Err(e),
        })?;
        self.replace(id, defs, src)
    }

    /// Runs [`Doc::define`], or [`Doc::redefine`] with an object, and makes sliders for letters
    /// without a meaning first: `f(x) = a x^2`.
    pub fn define_with_sliders(&mut self, src: &str, id: Option<Id>) -> Result<(Vec<Id>, Vec<Id>), Error> {
        let var = id.and_then(|i| self.get(i)).filter(|n| n.kind == Kind::Function).map(|n| n.var().to_string());
        let mut sliders = vec![];
        let mut first = None;
        loop {
            let done = match id {
                Some(i) => self.redefine(i, src).map(|()| vec![i]),
                None => self.define(src),
            };
            let e = match done {
                Ok(v) => return Ok((v, sliders)),
                Err(e) => e,
            };
            if let Some(t) = Some(&e).filter(|e| e.key == "unknown").and_then(|_| crate::expr::trap(src, self)) {
                self.delete(&sliders);
                return Err(t);
            }
            let mut others = COMMAS.into_iter().filter_map(|which| with_points(src, self, which));
            let other = others.find(|s| self.read_once(src, None, var.as_deref(), &[]).is_err() && missing(s, self, var.as_deref()).is_some());
            match missing(other.as_deref().unwrap_or(src), self, var.as_deref()).filter(|_| e.key == "unknown" && sliders.len() < 8) {
                Some(n) => sliders.push(self.add(Some(n), Def::free(Kind::Num, [1.0, 0.0, 0.0]))),
                None => {
                    self.delete(&sliders);
                    // Of a formula that ends too early, the letters are not what is wrong.
                    return Err(first.filter(|_| e.key != "syntax").unwrap_or(e));
                }
            }
            first.get_or_insert(e);
        }
    }

    fn replace(&mut self, id: Id, mut defs: Vec<Def>, src: &str) -> Result<(), Error> {
        let Some(old) = self.get(id).filter(|_| id >= FIRST_ID).cloned() else {
            return err("unknown", src);
        };
        if defs.is_empty() {
            return err("empty", src);
        }
        let def = defs.swap_remove(0);
        let mut node = self.node(id, old.name.clone(), def);
        let below = self.dependents(id);
        if node.deps.iter().any(|d| *d == id || below.contains(d)) {
            return err("circular", old.name);
        }
        if node.kind == Kind::Function && old.kind != Kind::Function {
            self.check_name(&old.name, Kind::Function, Some(id))?;
        }
        let asked = || self.nodes.iter().filter_map(|n| n.style.when.as_ref()).any(|e| uses(e, &[id]));
        if node.kind != old.kind && (!below.is_empty() || asked()) {
            return err("kind", old.name);
        }
        let std = (default_style(old.op, old.kind), default_style(node.op, node.kind));
        let keep = |a: u32, b: u32, n: u32| if a == b { n } else { a };
        let color = keep(old.style.color, std.0.color, std.1.color);
        node.style = if node.kind == old.kind {
            Style { color, size: if old.style.size == std.0.size { std.1.size } else { old.style.size }, ..old.style.clone() }
        } else {
            Style { color, ..std.1 }
        };
        if node.kind == Kind::Text {
            node.st = old.st;
        }
        let i = self.index(id).unwrap_or(0);
        self.nodes[i] = Arc::new(node);
        self.sort();
        self.rebuild();
        Ok(())
    }

    /// Stable topological order: objects come after everything they use.
    fn sort(&mut self) {
        let nodes = std::mem::take(&mut self.nodes);
        let mut done = vec![false; self.pos.len()];
        let mut rest: Vec<Arc<Node>> = nodes;
        while !rest.is_empty() {
            let before = rest.len();
            let mut later = vec![];
            for n in rest {
                if n.deps.iter().all(|&d| done.get(d as usize) == Some(&true)) {
                    done[n.id as usize] = true;
                    self.nodes.push(n);
                } else {
                    later.push(n);
                }
            }
            rest = later;
            if rest.len() == before {
                break; // cannot happen: cycles are refused before
            }
        }
    }

    /// Everything that depends on `id`, directly or not.
    pub fn dependents(&self, id: Id) -> Vec<Id> {
        let mut out = vec![id];
        for n in &self.nodes {
            if n.id != id && n.deps.iter().any(|d| out.contains(d)) {
                out.push(n.id);
            }
        }
        out.remove(0);
        out
    }

    /// Deletes objects together with everything that depends on them.
    pub fn delete(&mut self, ids: &[Id]) {
        let mut gone = vec![false; self.pos.len()];
        for &id in ids {
            if id >= FIRST_ID
                && let Some(g) = gone.get_mut(id as usize)
            {
                *g = true;
            }
        }
        for n in &self.nodes {
            if n.deps.iter().any(|&d| gone[d as usize]) {
                gone[n.id as usize] = true;
            }
        }
        self.nodes.retain(|n| !gone[n.id as usize]);
        // Without its slider or point a condition has no meaning any more.
        for n in &mut self.nodes {
            let mut d = vec![];
            n.style.when.iter().for_each(|e| e.deps(&mut d));
            if d.iter().any(|&d| gone[d as usize]) {
                Arc::make_mut(n).style.when = None;
            }
        }
        self.rebuild();
        self.pos.resize(gone.len(), NONE); // ids are never used twice
    }

    pub fn rename(&mut self, id: Id, name: &str) -> Result<(), Error> {
        let name = name.trim();
        if !valid_name(name) {
            return err("name", name);
        }
        if self.lookup(name) == Some(id) {
            return Ok(());
        }
        self.check_name(&plain_name(name), self.kind(id), Some(id)).map_err(|e| if e.detail == plain_name(name) { Error { detail: name.into(), ..e } } else { e })?;
        let asked: Vec<Id> = self.nodes.iter().filter(|n| self.is_unknown(n, id)).map(|n| n.id).collect();
        let letter = Expr::Letter(plain_name(name).into());
        if self.is_variable(&plain_name(name), id) || asked.iter().any(|&i| self.get(i).is_some_and(|n| letters_of(n).contains(&letter))) {
            return err("taken", name);
        }
        let old = self.name(id).to_string();
        match self.get_mut(id) {
            Some(n) if id >= FIRST_ID => n.name = plain_name(name),
            _ => return err("unknown", name),
        }
        asked.iter().for_each(|&i| self.respell(i, &[(old.clone(), plain_name(name))]));
        // The formulas of others show it.
        self.rebuild();
        Ok(())
    }

    pub fn set_style(&mut self, id: Id, f: impl FnOnce(&mut Style)) {
        if id >= FIRST_ID
            && let Some(n) = self.get_mut(id)
        {
            f(&mut n.style);
        }
    }
    pub fn set_owner(&mut self, id: Id, owner: Id) {
        if let Some(n) = self.get_mut(id) {
            n.owner = Some(owner);
        }
    }
    pub fn set_state(&mut self, id: Id, st: [f64; 3]) {
        if st.iter().all(|v| v.is_finite())
            && let Some(n) = self.get_mut(id)
        {
            n.st = st;
        }
    }

    /// Moves a free point or a point on an object as close to `p` as it can get.
    /// The caller runs [`Doc::update`] afterwards.
    pub fn move_point(&mut self, id: Id, p: V3) -> bool {
        self.move_as(id, p, project)
    }
    /// The same with the position on the path from `to`, which gets the path, whether the inside
    /// belongs to it, and the point.
    pub fn move_as(&mut self, id: Id, p: V3, to: impl Fn(&Value, bool, V3) -> Option<[f64; 3]>) -> bool {
        let Some(n) = self.get(id).filter(|n| n.is_movable()) else { return false };
        let st = match n.op {
            Op::Free => Some([p.x, p.y, p.z]),
            _ => to(&n.args[0].eval(self), n.op == Op::PointIn, p),
        };
        let Some(st) = st.filter(|s| s.iter().all(|v| v.is_finite())) else { return false };
        self.set_state(id, st);
        true
    }

    /// The exact value of a number or a point, if there is a short formula for it: √2 for 1.41. This takes its time,
    /// so it is not for every picture of a movement.
    pub fn exact_text(&self, id: Id) -> Option<String> {
        let n = self.get(id)?;
        if self.in_doubt(id) {
            return None;
        }
        if let (true, Value::Num(w)) = (n.op.is_algebra(), self.value(id)) {
            // A limit that was only measured has no other text than its digits.
            let a = answer(n.op, &n.args, self).ok().filter(|a| a.sure && !matches!(a.e, Expr::Near(_)))?;
            return exact_number(&a.e, w.v, self.digits, usize::MAX, self)?;
        }
        crate::algebra::brief(|| if n.kind == Kind::Function { self.exact_formula(n) } else { self.exact_value(n) })
    }
    /// 2x + 1 for a function that is given as f′(x) + 1
    fn exact_formula(&self, n: &Node) -> Option<String> {
        let mut any = false;
        let e = n.args.first()?;
        e.derivatives(&mut |_, _| any = true);
        let a = answer(Op::Simplify, &n.args, self).ok().filter(|a| any && a.sure)?;
        Some(crate::show::formula(&a.e, self)).filter(|t| t.chars().count() <= 3 * SHOWN)
    }
    /// Changes whenever [`Doc::exact_text`] could change.
    pub fn exact_key(&self, id: Id) -> String {
        let Some(n) = self.get(id) else { return String::new() };
        match self.value(id) {
            Value::Function(_) => format!("{:?}", n.args.iter().map(|e| closed(e, self, &mut { LONGEST })).collect::<Vec<_>>()),
            Value::Point(p) => format!("{} {} {} {}", self.digits, p.x, p.y, self.show_def(n)),
            v => format!("{} {:?} {}", self.digits, v.number(), self.show_def(n)),
        }
    }
    fn exact_value(&self, n: &Node) -> Option<String> {
        let id = n.id;
        let v = self.value(id);
        let e = |e: &Expr| closed(e, self, &mut { LONGEST }).ok();
        let f = |i: usize| self.formula_of(n.args.get(i)?);
        let digits = self.digits;
        let text = |x: &Expr, v: f64| exact_number(x, v, digits, SHOWN, self);
        match (n.op, n.kind, v) {
            (Op::Free, ..) => None,
            (Op::Expr, Kind::Point, Value::Point(p)) if let Some(Expr::Tuple(v)) = n.args.first() && let [x, y] = &v[..] => {
                let named = |e: &Expr| crate::show::formula_with_names(e, self);
                self.exact_point(&e(x)?, &e(y)?, *p).filter(|t| *t != format!("({}, {})", named(x), named(y)))
            }
            (Op::Expr | Op::If, Kind::Num, Value::Num(w)) => {
                let x = if n.op == Op::If { e(&Expr::Cmd(Op::If, n.kind, n.args.clone()))? } else { e(n.args.first()?)? };
                // Not what the definition says already
                text(&x, w.v)?.filter(|t| *t != self.formula(n))
            }
            (Op::Integral, _, v) if let (Some(v), Some(f)) = (v.number(), f(0)) => text(&exact::integral(&f, &e(n.args.get(1)?)?, &e(n.args.get(2)?)?)?, v)?,
            (Op::AreaF, _, v) if let (Some(v), Some(h)) = (v.number(), f(0)) => {
                // `Area(f, g)`, `Area(f, g, a, b)` or `Area(f, a, b)`
                let two = n.args.len() != 3;
                let g = if two { Some(f(1)?) } else { None };
                let ends = match &n.args[if two { 2 } else { 1 }..] {
                    [a, b] => Some((e(a)?, e(b)?)),
                    _ => None,
                };
                text(&exact::area(&h, g.as_ref(), ends)?, v)?
            }
            (Op::Root | Op::Extremum | Op::Inflection, _, Value::Point(p)) => {
                let f = f(0)?;
                let d = match n.op {
                    Op::Root => 0,
                    Op::Extremum => 1,
                    _ => 2,
                };
                exact::point(&f, &exact::derivative(&f, d)?, p.x).and_then(|(x, y)| self.exact_point(&x, &y, *p))
            }
            (Op::Intersect, _, Value::Point(p)) if let (Some(f), Some(g)) = (f(0), f(1)) => {
                exact::point(&f, &Expr::Bin('-', Box::new(f.clone()), Box::new(g)), p.x).and_then(|(x, y)| self.exact_point(&x, &y, *p))
            }
            _ => None,
        }
    }
    /// The formula of an argument that is a function
    fn formula_of(&self, e: &Expr) -> Option<Expr> {
        match e {
            Expr::Lambda(f) => closed(f, self, &mut { LONGEST }).ok(),
            Expr::Ref(i) => self.exact(*i, self, &mut { LONGEST }).ok(),
            _ => None,
        }
    }
    /// Is this function, or the difference of two, 0 on a part of the axis, like sin²(x) + cos²(x) − 1?
    fn is_flat(&self, args: &[Expr]) -> bool {
        let f = args.first().and_then(|a| self.formula_of(a));
        exact::is_flat(match (f, args.get(1).and_then(|a| self.formula_of(a))) {
            (Some(f), Some(g)) => Expr::Bin('-', Box::new(f), Box::new(g)),
            (Some(f), None) => f,
            _ => return false,
        })
    }
    fn exact_point(&self, x: &Expr, y: &Expr, p: V3) -> Option<String> {
        let text = |e: &Expr, v: f64| exact_number(e, v, self.digits, SHOWN, self);
        let (x, y) = (text(x, p.x)?, text(y, p.y)?);
        (x.is_some() || y.is_some()).then(|| {
            let one = |t: Option<String>, v: f64| t.unwrap_or_else(|| crate::show::number(v, self.digits));
            format!("({}, {})", one(x, p.x), one(y, p.y))
        })
    }

    /// The formula of a function as it is written by hand, with the names of its sliders
    pub fn formula(&self, n: &Node) -> String {
        n.args.first().map_or(String::new(), |e| crate::show::formula_with_names(e, &Within(self, n.var())))
    }
    /// Definition text that [`Doc::read`] understands.
    pub fn show_def(&self, n: &Node) -> String {
        match (n.op, n.kind) {
            (Op::Free, Kind::Num) => show_num(n.st[0]),
            (Op::Free, Kind::Bool) => (n.st[0] != 0.0).to_string(),
            (Op::Free, Kind::Angle) => {
                format!("{}°", show_num(in_degrees(n.st[0])))
            }
            (Op::Free, Kind::Text) => {
                let mut s = String::from("\"");
                for (i, l) in n.lits.iter().enumerate() {
                    s.push_str(&l.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"));
                    if let Some(e) = n.args.get(i) {
                        s.push_str(&format!("{{{}}}", e.show(self)));
                    }
                }
                s + "\""
            }
            (Op::Free, _) => {
                let [x, y, z] = n.st.map(show_num);
                if n.st[2] == 0.0 { format!("({x}, {y})") } else { format!("({x}, {y}, {z})") }
            }
            (Op::Expr, Kind::Function) => n.args.first().map_or(String::new(), |e| e.show(&Within(self, n.var()))),
            (Op::Expr, _) => match n.args.first() {
                // Equations were stored as left − right.
                Some(Expr::Bin('-', l, r)) if n.args[0].has_vars() => format!("{} = {}", l.show(self), r.show(self)),
                Some(e) => e.show(self),
                None => String::new(),
            },
            _ => show_cmd(n.op, &n.args, self),
        }
    }

    // -------------------------------------------------------------------- files

    pub fn write_objects(&self, out: &mut String) {
        self.write_some(out, |_| true);
    }
    /// Objects with everything they are made of.
    pub fn closure(&self, ids: &[Id]) -> Vec<Id> {
        let mut out: Vec<Id> = vec![];
        let mut todo = ids.to_vec();
        while let Some(i) = todo.pop() {
            if i >= FIRST_ID && !out.contains(&i) && let Some(n) = self.get(i) {
                out.push(i);
                todo.extend(n.deps());
                n.style.when.iter().for_each(|e| e.deps(&mut todo));
            }
        }
        out
    }
    pub fn write_some(&self, out: &mut String, keep: impl Fn(Id) -> bool) {
        out.push('[');
        let mut first = true;
        for (n, _) in self.iter().filter(|(n, _)| keep(n.id)) {
            if !std::mem::take(&mut first) {
                out.push(',');
            }
            let mut o = ObjW::new(out);
            o.str("name", &n.name).str("def", &self.show_def(n));
            if matches!(n.op, Op::PointOn | Op::PointIn) || n.kind == Kind::Text && n.st != [0.0; 3] {
                o.raw("at", &format!("[{},{},{}]", n.st[0], n.st[1], n.st[2]));
            } else if n.op == Op::Free && n.kind == Kind::Angle {
                // Radians, so that the file keeps every bit.
                o.raw("at", &format!("[{},0,0]", n.st[0]));
            }
            if n.op == Op::Expr {
                // The kind of an equation cannot change while it is loaded.
                o.str("kind", n.kind.name());
            }
            if n.var() != "x" {
                o.str("var", n.var());
            }
            // Letters that have the same names as objects, if they would become these objects when they are read again
            let letters: Vec<String> = letters_of(n).iter().map(|l| l.show(self)).filter(|l| self.lookup(l).is_some()).collect();
            if !letters.is_empty() {
                let var = (n.kind == Kind::Function).then_some(n.var());
                let same = self.read_as(&format!("{}: {}", n.name, self.show_def(n)), None, var, &[]).is_ok_and(|r| r.1.len() == 1 && r.1[0].args == n.args);
                if !same {
                    o.str("letters", &letters.join(" "));
                }
            }
            if let Some(p) = n.owner.filter(|&p| keep(p)).and_then(|p| self.get(p)) {
                o.str("owner", &p.name);
            }
            write_style(&mut o, &n.style, &default_style(n.op, n.kind));
            if let Some(e) = &n.style.when {
                o.str("when", &e.show(self));
            }
            o.end();
        }
        out.push(']');
    }

    /// Adds copies of all objects of another construction. Names that are taken change.
    /// Returns the new ids in the order of the other construction.
    pub fn insert(&mut self, other: &Doc, by: V3) -> Vec<Id> {
        let mut map: Vec<(Id, Id)> = vec![];
        for (n, _) in other.iter() {
            let to = |i: Id| map.iter().find(|m| m.0 == i).map_or(i, |m| m.1);
            let mut def = Def { op: n.op, kind: n.kind, args: n.args.clone(), st: n.st, lits: n.lits.clone() };
            def.args.iter_mut().for_each(|a| a.rename(&to));
            if n.op == Op::Free && matches!(n.kind, Kind::Point | Kind::Text) {
                def.st = [n.st[0] + by.x, n.st[1] + by.y, n.st[2] + by.z];
            }
            let owner = n.owner.map(to);
            let id = self.add(Some(n.name.clone()), def);
            // A copy of a slider can have got the letter of the variable, or another one.
            for d in self.get(id).map_or(vec![], |n| n.deps.clone()) {
                if self.is_variable(self.name(d), d) {
                    let free = (1..).map(|i| format!("{}_{i}", self.name(d))).find(|n| !self.is_taken(n, self.kind(d)) && !self.is_variable(n, d));
                    if let (Some(m), Some(free)) = (self.get_mut(d), free) {
                        m.name = free;
                    }
                }
            }
            if let Some(m) = self.get_mut(id) {
                (m.style, m.owner) = (n.style.clone(), owner);
            }
            map.push((n.id, id));
        }
        // Conditions may use objects that come later.
        let to = |i: Id| map.iter().find(|m| m.0 == i).map_or(i, |m| m.1);
        for &(_, id) in &map {
            if let Some(e) = self.get(id).and_then(|n| n.style.when.clone()) {
                let mut e = (*e).clone();
                e.rename(&to);
                self.set_style(id, |s| s.when = Some(Arc::new(e)));
            }
        }
        // `Solve(f(3) = 18, a)`: the copy of f has another a.
        for (n, _) in other.iter() {
            let names: Vec<_> = other.iter().filter(|(m, _)| other.is_unknown(n, m.id)).map(|(m, _)| (m.name.clone(), self.name(to(m.id)).to_string())).collect();
            self.respell(to(n.id), &names);
        }
        if !map.is_empty() {
            self.rebuild();
        }
        map.into_iter().map(|m| m.1).collect()
    }

    /// Loads objects. On any error nothing is returned, so a damaged file cannot
    /// half-replace a construction.
    pub fn read_objects(list: &[Json]) -> Result<Doc, Error> {
        let mut d = Doc::new();
        for o in list {
            let (Some(name), Some(def)) = (o.str("name"), o.str("def")) else { return err("file", "name") };
            if !valid_name(name) || d.lookup(name).is_some() {
                return err("file", name);
            }
            // With the name in front `k = y` stays an equation.
            let known = [Kind::Line, Kind::Plane, Kind::Circle, Kind::Conic, Kind::Sphere].into_iter().find(|k| o.str("kind") == Some(k.name()));
            let var = (o.str("kind") == Some(Kind::Function.name())).then(|| o.str("var").unwrap_or("x"));
            let letters: Vec<String> = o.str("letters").map_or(vec![], |l| l.split(' ').map(String::from).collect());
            let (_, mut defs) = d.read_as(&format!("{name}: {def}"), known, var, &letters)?;
            // Files are older than some commands.
            let taken = |k: Kind| d.check_free(name, k, None).is_err() || k == Kind::Function && callable(name) && !crate::ops::is_later(without_primes(name).0);
            if defs.len() != 1 || var.is_some() && defs[0].kind != Kind::Function || taken(defs[0].kind) {
                return err("file", name);
            }
            let mut def = defs.remove(0);
            if let Some(a) = o.arr("at") {
                let g = |i: usize| a.get(i).and_then(Json::as_f64).unwrap_or(0.0);
                def.st = [g(0), g(1), g(2)];
            }
            let id = d.add(Some(name.into()), def);
            let owner = o.str("owner").and_then(|n| d.lookup(n));
            if let Some(n) = d.get_mut(id) {
                (n.name, n.owner) = (plain_name(name), owner);
                read_style(o, &mut n.style);
            }
        }
        for o in list {
            if let (Some(id), Some(w)) = (o.str("name").and_then(|n| d.lookup(n)), o.str("when")) {
                d.set_when(id, w)?;
            }
        }
        Ok(d)
    }
}

/// Letters without a value in the definition of an object
fn letters_of(n: &Node) -> Vec<Expr> {
    n.args.iter().flat_map(crate::algebra::check::letters).filter(|l| matches!(l, Expr::Letter(_))).collect()
}

fn write_style(o: &mut ObjW, s: &Style, d: &Style) {
    if s.color != d.color {
        o.str("color", &format!("#{:06x}", s.color));
    }
    for (k, v, w) in [("fill", s.fill, d.fill), ("width", s.width, d.width), ("size", s.size, d.size)] {
        if v != w {
            o.num(k, v as f64);
        }
    }
    if s.dash != d.dash {
        o.num("dash", s.dash as f64);
    }
    if !s.visible {
        o.bool("visible", false);
    }
    if s.label != d.label {
        o.str("label", s.label.key());
    }
    if s.off != d.off {
        o.raw("offset", &format!("[{},{}]", s.off[0], s.off[1]));
    }
    if !s.caption.is_empty() {
        o.str("caption", &s.caption);
    }
    if s.fixed {
        o.bool("fixed", true);
    }
    if s.ticks != 0 {
        o.num("ticks", s.ticks as f64);
    }
    if s.trace {
        o.bool("trace", true);
    }
    if s.range != d.range {
        o.raw("range", &format!("[{},{},{}]", s.range[0], s.range[1], s.range[2]));
    }
}

/// Applies the style fields that are present and valid.
pub fn read_style(o: &Json, s: &mut Style) {
    if let Some(c) = o.str("color").and_then(|c| u32::from_str_radix(c.strip_prefix('#')?, 16).ok()) {
        s.color = c & 0xffffff;
    }
    if let Some(v) = o.num("fill") {
        s.fill = v.clamp(0.0, 1.0) as f32;
    }
    if let Some(v) = o.num("width") {
        s.width = v.clamp(0.5, 20.0) as f32;
    }
    if let Some(v) = o.num("size") {
        s.size = v.clamp(1.0, 30.0) as f32;
    }
    if let Some(v) = o.num("dash") {
        s.dash = v.clamp(0.0, 2.0) as u8;
    }
    if let Some(v) = o.bool("visible") {
        s.visible = v;
    }
    if let Some(v) = o.str("label").and_then(Label::from_key) {
        s.label = v;
    }
    if let Some([x, y]) = o.arr("offset").map(|a| [0, 1].map(|i| a.get(i).and_then(Json::as_f64).unwrap_or(0.0))) {
        s.off = [x.clamp(-2000.0, 2000.0) as f32, y.clamp(-2000.0, 2000.0) as f32];
    }
    if let Some(v) = o.str("caption") {
        s.caption = v.chars().take(500).collect();
    }
    if let Some(v) = o.bool("fixed") {
        s.fixed = v;
    }
    if let Some(v) = o.num("ticks") {
        s.ticks = v.clamp(0.0, 3.0) as u8;
    }
    if let Some(v) = o.bool("trace") {
        s.trace = v;
    }
    if let Some(a) = o.arr("range") {
        let g = |i: usize| a.get(i).and_then(Json::as_f64).unwrap_or(f64::NAN);
        let r = [g(0), g(1), g(2)];
        if r[0] < r[1] && r[2] > 0.0 {
            s.range = r;
        }
    }
}

fn uses(e: &Expr, ids: &[Id]) -> bool {
    let mut d = vec![];
    e.deps(&mut d);
    d.iter().any(|i| ids.contains(i))
}

/// A value that does not have the declared kind counts as undefined.
fn same_kind(v: Value, k: Kind) -> Value {
    let ok = match &v {
        Value::Undef => true,
        Value::Num(_) | Value::Area(_) => matches!(k, Kind::Num | Kind::Angle),
        Value::Angle(_) => k == Kind::Angle,
        Value::Point(_) => k == Kind::Point,
        Value::Vector { .. } => k == Kind::Vector,
        Value::Line(l) => match l.ext {
            Extent::Line => k == Kind::Line,
            Extent::Ray => k == Kind::Ray,
            Extent::Segment => k == Kind::Segment,
        },
        Value::Plane(_) => k == Kind::Plane,
        // A section can be a circle or an ellipse as well as a polygon.
        Value::Conic(_) => matches!(k, Kind::Circle | Kind::Arc | Kind::Conic | Kind::Curve),
        Value::Polygon(_) => matches!(k, Kind::Polygon | Kind::Curve),
        Value::Curve { .. } => k == Kind::Curve,
        Value::Function(_) => k == Kind::Function,
        Value::Formula(_) => k == Kind::Formula,
        Value::Study(_) => k == Kind::Study,
        Value::Sphere { .. } => k == Kind::Sphere,
        Value::Solid(_) => k == Kind::Solid,
        Value::Text { .. } => k == Kind::Text,
        Value::Bool(_) => k == Kind::Bool,
    };
    if ok { v } else { Value::Undef }
}

/// A representative point for placing new points on an object.
fn middle(x: &Value) -> V3 {
    match x {
        Value::Line(l) => l.at(0.5),
        Value::Conic(c) => c.arc.map_or(c.at(1.0), |(s, w)| c.at(s + w / 2.0)),
        Value::Sphere { c, r } => *c + v3(1.0, 1.0, 1.0) * *r,
        Value::Polygon(p) => p.iter().fold(ORIGIN, |s, &q| s + q) * (1.0 / p.len().max(1) as f64),
        Value::Solid(s) => s.center() + X,
        Value::Plane(p) => p.foot(ORIGIN),
        // A place where it has a value
        Value::Function(f) => [1.0, 0.0, -1.0, 2.0, -2.0, 3.0, 5.0, 0.5, -0.5, 10.0].into_iter().find(|&x| with_doubt(|| f.at(x, 0)).0.is_some()).map_or(ORIGIN, |x| v3(x, f.tape.val(x), 0.0)),
        _ => ORIGIN,
    }
}

/// Adds points between two samples until the curve is smooth. Returns `true` at a jump.
fn refine(
    at: &mut dyn FnMut(f64) -> Option<V3>,
    a: (f64, Option<V3>),
    b: (f64, Option<V3>),
    typical: f64,
    depth: u32,
    run: &mut Vec<V3>,
    runs: &mut Vec<Vec<V3>>,
) -> bool {
    match (a.1, b.1) {
        (Some(p), Some(q)) if p.dist(q) <= 1.5 * typical || depth >= 14 => {
            // Still far apart after 14 halvings: the branch really jumps.
            if p.dist(q) > 1.5 * typical {
                return true;
            }
            run.push(q);
            false
        }
        (None, None) => true,
        _ if depth >= 14 => true,
        _ => {
            let m = 0.5 * (a.0 + b.0);
            let mid = (m, at(m));
            if refine(at, a, mid, typical, depth + 1, run, runs) && !run.is_empty() {
                runs.push(std::mem::take(run));
            }
            if let Some(p) = mid.1
                && run.is_empty()
            {
                run.push(p);
            }
            refine(at, mid, b, typical, depth + 1, run, runs)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(lines: &[&str]) -> Doc {
        let mut d = Doc::new();
        for l in lines {
            d.define(l).unwrap_or_else(|e| panic!("{l}: {e:?}"));
        }
        d
    }
    fn at(d: &Doc, n: &str) -> V3 {
        match d.value(d.find(n).unwrap()) {
            Value::Point(p) => *p,
            v => panic!("{n} is {v:?}"),
        }
    }
    fn num(d: &Doc, n: &str) -> f64 {
        match d.value(d.find(n).unwrap()) {
            Value::Num(p) => p.v,
            Value::Angle(p) => p.v,
            v => panic!("{n} is {v:?}"),
        }
    }
    fn save(d: &Doc) -> String {
        let mut s = String::new();
        d.write_objects(&mut s);
        s
    }
    fn load(s: &str) -> Doc {
        let Some(Json::Arr(v)) = Json::parse(s) else { panic!("{s}") };
        Doc::read_objects(&v).unwrap_or_else(|e| panic!("{e:?}\n{s}"))
    }

    const RICH: &[&str] = &[
        "A = (0, 0)", "B = (4, 0)", "C = (1, 3)", "S = (1, 1, 4)", "r = 2", "φ = 30°",
        "s = Segment(A, B)", "f = Line(B, C)", "t = Ray(A, C)", "u = Vector(A, C)", "c = Circle(A, B)",
        "k = Circle(C, r + 1)", "I = Intersect(f, c)", "J = Intersect(c, k)", "M = Midpoint(A, B)",
        "P = Point(c)", "Q = Point(f)", "poly = Polygon(A, B, C)", "a1 = Angle(B, A, C)", "R = Rotate(C, φ, A)",
        "m = PerpendicularLine(C, s)", "el = Ellipse(A, B, C)", "h = Hyperbola(A, B, S)", "p = Plane(A, B, S)",
        "py = Pyramid(poly, S)", "q = Plane(M, p)", "cut = Section(q, py)", "sp = Sphere(A, 3)", "cs = Section(q, sp)",
        "cone = Cone(c, S)", "cyl = Cylinder(c, 3)", "V = Vertex(py)", "E1 = Edge(py, 2)", "F = Face(py)",
        "loc = Locus(M, A)", "line2: y = 2x + 1", "cc: x^2 + y^2 - 4x = r", "pl: x + y + z = 3", "N = A + 2(B - A)",
        "d = Distance(A, C) / 2", "txt = \"AB = {Distance(A, B)} cm\"", "T = Tangent(S, c)", "Z = (x(A), 1, 2)",
        "K = Point(sp)", "L = PointIn(poly)", "par = Parabola(C, s)", "neg = -r", "w = (-2)^2 + sqrt(r)",
        "bi = AngleBisector(f, s)", "cn = Conic(A, B, C, M, (5, 5))", "rp = Polygon(A, B, 6)",
        "G = Reflect(poly, f)", "sec = CircumcircularSector(A, B, C)",
    ];

    #[test]
    fn names_with_subscripts() {
        let mut d = Doc::new();
        for c in ["A_{1} = (1, 2)", "P_10 = (3, 4)", "s = Segment(A_1, P_{10})", "M' = Midpoint(s)", "my_point' = (0, 1)"] {
            d.define(c).unwrap();
        }
        assert_eq!(d.find("A_1"), d.find("A_{1}"));
        let s = d.find("s").unwrap();
        assert_eq!(d.show_def(d.get(s).unwrap()), "Segment(A_1, P_10)");
        d.rename(s, "s_{12}").unwrap();
        assert_eq!(d.get(s).unwrap().name, "s_12");
        assert_eq!(d.rename(s, "A_{1}"), err("taken", "A_{1}"));
        // Defining it again changes the object instead of adding another one.
        let n = d.len();
        d.define("A_{1} = (5, 5)").unwrap();
        assert_eq!(d.len(), n);
        assert_eq!(crate::draw::marked("my_point'"), "my_{point}'");
        assert_eq!(crate::draw::marked("AB"), "AB");
    }

    #[test]
    fn files_round_trip() {
        let d = doc(RICH);
        let s = save(&d);
        let e = load(&s);
        assert_eq!(s, save(&e));
        assert_eq!(d.len(), e.len());
        for ((n, v), (m, w)) in d.iter().zip(e.iter()) {
            assert_eq!((&n.name, n.op, n.kind, &n.style), (&m.name, m.op, m.kind, &m.style));
            assert_eq!(v, w, "{} = {}", n.name, d.show_def(n));
        }
    }

    #[test]
    fn commands_do_what_they_say() {
        let d = doc(RICH);
        assert_eq!(num(&d, "d"), 10f64.sqrt() / 2.0);
        assert_eq!(at(&d, "N"), v3(8.0, 0.0, 0.0));
        assert!(at(&d, "I_{1}").dist(at(&d, "I_{2}")) > 1.0);
        assert!((num(&d, "a1") - 3f64.atan()).abs() < 1e-15);
        assert!(matches!(d.value(d.find("txt").unwrap()), Value::Text { s, .. } if s == "AB = 4 cm"));
        assert!(matches!(d.value(d.find("cs").unwrap()), Value::Conic(_)));
        assert_eq!(d.iter().filter(|(n, _)| n.op == Op::Vertex).count(), 4);
        assert_eq!(d.iter().filter(|(n, _)| n.op == Op::Face).count(), 4);
    }

    #[test]
    fn moving_updates_dependents_only_through_the_graph() {
        let mut d = doc(RICH);
        let mut seed = 7u32;
        let mut rnd = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f64 / (1u32 << 24) as f64 * 12.0 - 6.0
        };
        let movable: Vec<Id> = d.iter().filter(|(n, _)| n.is_movable()).map(|(n, _)| n.id).collect();
        for i in 0..400 {
            let id = movable[i % movable.len()];
            // Snapping to whole numbers provokes degenerate positions.
            let p = if i % 3 == 0 { v3(rnd().round(), rnd().round(), 0.0) } else { v3(rnd(), rnd(), rnd()) };
            d.move_point(id, p);
            d.update(&[id]);
            let mut full = d.clone();
            full.rebuild();
            for ((n, v), (_, w)) in d.iter().zip(full.iter()) {
                assert_eq!(v, w, "{} after moving {}", n.name, d.name(id));
                assert!(v.is_finite());
            }
        }
    }

    #[test]
    fn redefining_keeps_the_graph_sound() {
        let mut d = doc(&["A = (0, 0)", "B = (2, 0)", "M = Midpoint(A, B)", "c = Circle(M, A)"]);
        assert_eq!(d.define("A = M + (1, 1)").unwrap_err().key, "circular");
        assert_eq!(d.define("A = 3").unwrap_err().key, "kind");
        // B can depend on an object that was created later.
        d.define("D = (4, 6)").unwrap();
        d.define("B = Midpoint(A, D)").unwrap();
        assert_eq!(at(&d, "M"), v3(1.0, 1.5, 0.0));
        let id = d.find("D").unwrap();
        d.move_point(id, v3(8.0, 0.0, 0.0));
        d.update(&[id]);
        assert_eq!(at(&d, "M"), v3(2.0, 0.0, 0.0));
        d.delete(&[d.find("B").unwrap()]);
        assert!(d.find("M").is_none() && d.find("c").is_none() && d.find("D").is_some());
        assert_eq!(load(&save(&d)).len(), 2);
    }

    #[test]
    fn locus_of_a_midpoint_is_a_circle() {
        let d = doc(&["O = (0, 0)", "c = Circle(O, 2)", "P = Point(c)", "A = (6, 0)", "M = Midpoint(A, P)", "l = Locus(M, P)"]);
        let Value::Curve { runs, .. } = d.value(d.find("l").unwrap()) else { panic!() };
        assert_eq!(runs.len(), 1);
        assert!(runs[0].iter().all(|p| (p.dist(v3(3.0, 0.0, 0.0)) - 1.0).abs() < 1e-12));
    }

    #[test]
    fn locus_breaks_where_the_point_is_undefined() {
        // Intersection of a rotating line with a circle exists for part of the turn only.
        let d = doc(&[
            "O = (0, 0)", "c = Circle(O, 1)", "P = Point(c)", "g = Line(O, P)", "k = Circle((3, 0), 1)",
            "X = Intersect(g, k, 1)", "l = Locus(X, P)",
        ]);
        let Value::Curve { runs, .. } = d.value(d.find("l").unwrap()) else { panic!() };
        assert!(!runs.is_empty());
        for p in runs.iter().flatten() {
            assert!((p.dist(v3(3.0, 0.0, 0.0)) - 1.0).abs() < 1e-9);
        }
        for r in runs {
            assert!(r.windows(2).all(|w| w[0].dist(w[1]) < 0.3), "no line across a gap");
        }
    }

    #[test]
    fn locus_follows_a_slider() {
        let d = doc(&["a = 1", "P = (a, a^2)", "l = Locus(P, a)"]);
        let Value::Curve { runs, .. } = d.value(d.find("l").unwrap()) else { panic!() };
        assert!(runs[0].iter().all(|p| (p.y - p.x * p.x).abs() < 1e-12));
    }

    #[test]
    fn bad_input_is_refused_with_a_reason() {
        let mut d = doc(&["A = (0, 0)", "c = Circle(A, 1)"]);
        for (src, key) in [
            ("Circle(A", "syntax"), ("Circle(A)", "arguments"), ("Q + 1", "unknown"), ("A * A", "type"), ("", "syntax"),
            ("x^3 = 2", "equation"), ("x = x", "equation"), ("B = c", "copy"), ("sin = 3", "name"), ("Circle(A, B)", "unknown"),
        ] {
            assert_eq!(d.define(src).map_err(|e| e.key), Err(key), "{src}");
        }
        assert_eq!(d.len(), 2);
    }

    #[test]
    fn functions_are_read() {
        let mut d = doc(&["a = 2", "b = -3", "A = (1, 5)", "f(x) = x^2 - a", "s(t) = 5t^2 + b t"]);
        // What is typed, how it is written again, and how it reads with the values of the sliders
        for (src, def, text) in [
            ("g(x) = 2x + 1", "2 * x + 1", "2x + 1"),
            ("g(x) = f(x) + f'(x)", "f(x) + f'(x)", "f(x) + f′(x)"),
            ("g(x) = f'' - f", "f''(x) - f(x)", "f′′(x) − f(x)"),
            ("g(t) = s'(2t)", "s'(2 * t)", "s′(2t)"),
            ("g(x) = a x^2 + b x + 1", "a * x^2 + b * x + 1", "2x² − 3x + 1"),
            ("g(x) = ax^2+bx+1", "a * x^2 + b * x + 1", "2x² − 3x + 1"),
            ("g(x) = |x| - |x - 1|", "abs(x) - abs(x - 1)", "|x| − |x − 1|"),
            ("g(x) = ||x| - 1|", "abs(abs(x) - 1)", "||x| − 1|"),
            ("g(x) = |1 - |x||", "abs(1 - abs(x))", "|1 − |x||"),
            ("g(x) = 2|x||x+1|", "2 * abs(x) * abs(x + 1)", "2|x|·|x + 1|"),
            ("g(x) = |x(1-|x|)|", "abs(x * (1 - abs(x)))", "|x(1 − |x|)|"),
            ("g(x) = √x + √(x+1) + 2√3", "sqrt(x) + sqrt(x + 1) + 2 * sqrt(3)", "√x + √(x + 1) + 2√3"),
            ("g(x) = ⁴√x + 2⁵√(x+1) + x^2 root(12, x)", "root(4, x) + 2^5 * sqrt(x + 1) + x^2 * root(12, x)", "⁴√x + 2⁵·√(x + 1) + x²·¹²√x"),
            ("g(x) = 3 root(4, 5) x⁴√x (⁴√x)^2", "3 * root(4, 5) * x^4 * sqrt(x) * root(4, x)^2", "3·⁴√5·x⁴·√x·(⁴√x)²"),
            ("g(x) = x³ − 3x² + x⁻¹", "x^3 - 3 * x^2 + x^(-1)", "x³ − 3x² + x⁻¹"),
            ("g(x) = sin x", "sin(x)", "sin(x)"),
            ("g(x) = sin 2x cos x + 1", "sin(2 * x) * cos(x) + 1", "sin(2x)·cos(x) + 1"),
            ("g(x) = sin^2 x + cos²(x)", "sin(x)^2 + cos(x)^2", "sin²(x) + cos²(x)"),
            ("g(x) = sin⁻¹(x) + tan^-1(x)", "asin(x) + atan(x)", "arcsin(x) + arctan(x)"),
            ("g(x) = xsin(x) + xe^x", "x * sin(x) + x * e^x", "x·sin(x) + x·e^x"),
            ("g(x) = xf(x)", "x * f(x)", "x·f(x)"),
            ("g(x) = log_2(x) + log(3, x) + lg x + ln x", "log(2, x) + log(3, x) + log(x) + ln(x)", "log(2, x) + log(3, x) + log(x) + ln(x)"),
            ("g(x) = x^2, 0 <= x < 3", "If(0 <= x < 3, x^2)", "x², 0 ≤ x < 3"),
            ("g(x) = If(x < 0, -x, x)", "If(x < 0, -x, x)", "{−x, x < 0; x}"),
            ("g(x) = If(x < 0, 1, x > 2, x)", "If(x < 0, 1, x > 2, x)", "{1, x < 0; x, x > 2}"),
            ("g(x) = 3", "3", "3"),
            ("g(x) = a", "a", "2"),
            ("g = x^2", "x^2", "x²"),
            ("y = x^3 - x", "x^3 - x", "x³ − x"),
            ("y = 1/x", "1 / x", "1/x"),
            ("sin(x)/x", "sin(x) / x", "sin(x)/x"),
            ("f'(x)", "f'(x)", "f′(x)"),
            ("f'", "f'(x)", "f′(x)"),
            ("g(x) = x(x - 2)", "x * (x - 2)", "x(x − 2)"),
            ("g(x) = (x+1)/(x-1)", "(x + 1) / (x - 1)", "(x + 1)/(x − 1)"),
            ("g(x) = x(A) x", "x(A) * x", "x"),
            ("g(x) = 2^x + x^(1/3)", "2^x + x^(1 / 3)", "2^x + x^(1/3)"),
            ("g(x) = -x^2 - (-3)", "-x^2 - (-3)", "−x² + 3"),
            ("g(x) = 1/2 x + 0.125x^2", "1 / 2 * x + 0.125 * x^2", "1/2·x + 0.125x²"),
        ] {
            let id = d.define(src).unwrap_or_else(|e| panic!("{src}: {e:?}"))[0];
            let n = d.get(id).unwrap();
            assert_eq!((n.kind, &*d.show_def(n)), (Kind::Function, def), "{src}");
            assert_eq!(crate::show::value(d.value(id), 2), text, "{src}");
            // The file says the same.
            let e = load(&save(&d));
            assert_eq!(save(&e), save(&d), "{src}");
            assert_eq!(e.value(e.find(d.name(id)).unwrap()), d.value(id), "{src}");
            d.delete(&[id]);
        }
        assert_eq!(d.get(d.find("s").unwrap()).unwrap().var(), "t");
        for (src, key) in [
            ("g(x) = x + y", "unknown"), ("g(t) = x", "unknown"), ("f(x) = f(x) + 1", "circular"), ("f'(x) = x", "name"), ("sin(x) = x", "equation"),
            ("g(x) = x + A", "type"), ("g(x) = (x, 1)", "type"), ("x + y", "equation"), ("g(x) = h(x)", "unknown"), ("f(A)", "type"), ("f^2(x)", "syntax"),
            ("g(x) = x, 3", "condition"), ("area(x) = x", "name"), ("f' = 3", "taken"), ("f(1, 2)", "arguments"), ("g(x) = x + foo", "unknown"), ("g(x) = |x", "syntax"),
            ("g(x) = Distance(A, (x, 1))", "infunction"),
        ] {
            assert_eq!(d.define(src).map_err(|e| e.key), Err(key), "{src}");
        }
        assert_eq!(d.rename(d.find("a").unwrap(), "f'").unwrap_err().key, "taken");
    }

    #[test]
    fn functions_have_values() {
        let mut d = doc(&["a = 2", "f(x) = x^2 - a", "b = f(3)", "c = f'(3) + f''(0)", "g(x) = If(x < 1, 2x, x <= 3, x^2)", "u = g(1)", "v = g(5)", "h(x) = sin(x)/x", "w = h(0)", "P = (a, f(a))"]);
        let v = |d: &Doc, n: &str| d.value(d.find(n).unwrap()).number();
        assert_eq!((v(&d, "b"), v(&d, "c"), v(&d, "u"), v(&d, "v"), v(&d, "w")), (Some(7.0), Some(8.0), Some(1.0), None, None));
        let a = d.find("a").unwrap();
        d.set_state(a, [0.1, 0.0, 0.0]);
        d.update(&[a]);
        assert_eq!(v(&d, "b"), Some(8.9));
        assert!(!d.in_doubt(d.find("b").unwrap()));
        d.define("t = \"f(x) = {f}, f(1) = {f(1)}\"").unwrap();
        assert!(matches!(d.value(d.find("t").unwrap()), Value::Text { s, .. } if s == "f(x) = x² − 0.1, f(1) = 0.9"), "{:?}", d.value(d.find("t").unwrap()));
        // The letter of the variable stays when only the formula is changed.
        d.define("s(t) = t^2").unwrap();
        let s = d.find("s").unwrap();
        d.redefine(s, "5").unwrap();
        d.redefine(s, "3t + 1").unwrap();
        assert_eq!((d.get(s).unwrap().var(), v(&d, "s")), ("t", None));
        d.redefine(s, "s(u) = u^3").unwrap();
        assert_eq!(d.get(s).unwrap().var(), "u");
    }

    #[test]
    fn letters_become_sliders() {
        let mut d = Doc::new();
        let (new, sliders) = d.define_with_sliders("f(x) = a x^2 + b x + c", None).unwrap();
        assert_eq!((new.len(), sliders.len()), (1, 3));
        assert_eq!(d.define_with_sliders("g(x) = kx + m(x - 1)", None).unwrap().1.len(), 2);
        assert_eq!(d.define_with_sliders("y = n x + 1", None).unwrap().1.len(), 1);
        let n = d.len();
        for (src, key) in [("p(x) = q x + r x + foo", "unknown"), ("u(x) = F(x)", "unknown"), ("Circle(Q, 2)", "unknown"), ("r + 1", "unknown")] {
            assert_eq!(d.define_with_sliders(src, None).map_err(|e| e.key), Err(key), "{src}");
        }
        assert_eq!(d.len(), n);
    }

    #[test]
    fn names_never_collide() {
        let mut d = Doc::new();
        for _ in 0..60 {
            d.define("(1, 2)").unwrap();
        }
        assert!(d.find("Z").is_some() && d.find("A_{1}").is_some() && d.find("H_{2}").is_some());
        assert_eq!(d.rename(d.find("A").unwrap(), "B").unwrap_err().key, "taken");
        assert_eq!(d.rename(d.find("A").unwrap(), "2x").unwrap_err().key, "name");
        d.rename(d.find("A").unwrap(), "Đỉnh").unwrap();
        assert_eq!(load(&save(&d)).len(), 60);
    }

    /// Names that would change the meaning of a formula, or make a file unreadable
    #[test]
    fn names_that_functions_need() {
        let mut d = Doc::new();
        for f in ["Area = x^2", "root(x) = x^2", "tg: sin(x)", "If(x) = x"] {
            assert_eq!(d.define(f).map_err(|e| e.key), Err("name"), "{f}");
        }
        d.define("v = 2").unwrap();
        d.define("s(t) = v t + 1").unwrap();
        d.define("g(x) = 2s(x)").unwrap();
        let id = |d: &Doc, n: &str| d.find(n).unwrap();
        for (n, to, key) in [("s", "Area", "name"), ("s", "lg", "name"), ("v", "t", "taken"), ("g", "v", "taken")] {
            let i = id(&d, n);
            assert_eq!(d.rename(i, to).map_err(|e| e.key), Err(key), "{n} {to}");
        }
        // The formulas of others show the new name.
        let i = id(&d, "s");
        d.rename(i, "h").unwrap();
        let Value::Function(f) = d.value(id(&d, "g")) else { panic!() };
        assert_eq!(f.text, "2h(x)");
        // A copy of a gets the name b, which is the variable here.
        let mut d = Doc::new();
        d.define("a = 3").unwrap();
        let mut o = Doc::new();
        o.define("a = 2").unwrap();
        o.define("f(b) = a b^2").unwrap();
        d.insert(&o, ORIGIN);
        let mut s = String::new();
        d.write_objects(&mut s);
        let Some(Json::Arr(list)) = Json::parse(&s) else { panic!("{s}") };
        let back = Doc::read_objects(&list).unwrap();
        for d in [&d, &back] {
            let Value::Function(f) = d.value(id(d, "f")) else { panic!("{s}") };
            assert_eq!(f.at(3.0, 0), Some(18.0), "{s}");
        }
        let mut d = Doc::new();
        d.define("f' = 3").unwrap();
        assert_eq!(d.define("f(x) = x"), err("taken", "f'"));
    }

    /// What people type
    #[test]
    fn other_ways_to_write_it() {
        let value = |src: &str| {
            let mut d = Doc::new();
            let mut last = None;
            for l in src.split(";; ") {
                match d.define(l) {
                    Ok(ids) => last = ids.last().copied(),
                    Err(e) => return format!("{} {}", e.key, e.detail),
                }
            }
            crate::show::value(d.value(last.unwrap()), 5)
        };
        for (src, want) in [
            ("f(x) = 0,5x + 1;; f(2,5)", "2.25"),
            ("y = 0,5x", "x − 2y = 0"),
            ("x^2 + y^2 = 2,25", "x² + y² = 2.25"),
            ("A = (1,5)", "(1, 5)"),
            ("f(x) = 0,5x, 0 < x < 2,5;; f(2,4)", "1.2"),
            ("f(x) = sqrt(0,25) + (0,5x + 1);; f(2)", "2.5"),
            // A comma between the arguments of a command is a decimal one only if there is no other way to read it.
            ("Integral(x, 0,1)", "0.5"),
            ("Area(x, 1,5, 2,5)", "2"),
            ("Circle((0,0), 1,5)", "x² + y² = 2.25"),
            ("Integral(0,5x, 0, 2)", "1"),
            ("Integral(0,5x,0,2)", "arguments Integral(number, function, number, number)"),
            ("If(1 < 2, 1,5, 2,5, 7, 8)", "arguments If(boolean, number, number, number, number, number, number)"),
            ("max(1,2,3)", "arguments max"),
            ("max(1,2,3,4)", "arguments max"),
            ("max(1, 2,3)", "arguments max"),
            // Beside a semicolon it always is.
            ("A = (1,5; 2)", "(1.5, 2)"),
            ("A = (1; 2,5)", "(1, 2.5)"),
            ("A = (1; 2)", "(1, 2)"),
            ("A = (1,5; -2; 3,25)", "(1.5, −2, 3.25)"),
            ("Circle((0;0); 2,5)", "x² + y² = 6.25"),
            ("Circle((1,5; 0), 2)", "(x − 1.5)² + y² = 4"),
            ("Distance((0,5; 1); (3,5; 5))", "5"),
            ("max(1,5; 2)", "2"),
            ("Solve(0,5x + y = 2; x - y = 1)", "x = 2 ∧ y = 1"),
            ("A = (1, 5; 2)", "unclear 1, 5"),
            ("A = (1.5,2; 3)", "unclear 1.5,2"),
            ("A = (1,5,2; 3)", "unclear 1.5,2"),
            ("\"1, 5; {(1,5; 2)} (1, 5; 2)\"", "1, 5; (1.5, 2) (1, 5; 2)"),
            // A pair of numbers is a point and no number.
            ("(1,2) + 1", "type point + number"),
            ("(1,2)*(3,4)", "type point * point"),
            ("f(x) = (1,2)", "type point"),
            ("a = (0,5)^2", "0.25"),
            ("f(x) = (0,5)^x", "0.5^x"),
            ("y = (1,5)x + 2", "3x − 2y = −4"),
            // A distance and a direction
            ("(4; 60°)", "(2, 3.4641)"),
            ("α = 90°;; r = 2;; (r; α)", "(0, 2)"),
            ("(4, 60°)", "(4, 1.0472)"),
            ("α = 60°;; (α; sin(α))", "(1.0472, 0.86603)"),
            ("(4; 60°; 30°)", "type angle"),
            ("A(1; 2)", "(1, 2)"),
            ("A'(1,5; 2)", "(1.5, 2)"),
            ("B_1(1, 2, 3)", "(1, 2, 3)"),
            ("A = (3, 1);; A(1, 2);; A", "(1, 2)"),
            ("A = (3, 1);; B = A(1, 2)", "type point * point"),
            ("a = 3;; a(1, 2)", "(3, 6)"),
            ("P(2)", "unknown P"),
            // 2·e + 1 or 20?
            ("2e+1", "unclear 2e+1\u{1f}2e + 1  /  2E+1"),
            ("f(x) = x - 1.5e-3", "unclear 1.5e-3\u{1f}1.5e - 3  /  1.5E-3"),
            ("2e + 1", "6.43656"),
            ("2E+1", "20"),
            ("a = 1e3 + 2e-7 + 1e+21 + 1.5E-3", "1.000e21"),
            ("a = 2e", "5.43656"),
            // What cannot be drawn yet is not something else.
            ("z = 2 + 3i", "complex i"),
            ("i = 1;; z = 2 + 3i", "z = 5"),
            ("Rotate((1, 0), 90°)", "(0, 1)"),
            ("Dilate((1, 2), 3)", "(3, 6)"),
            ("Translate((1, 0), (1,5; 2))", "(2.5, 2)"),
            ("Pyramid((0,0,0), (3,0,0), (3,3,0), (0,3,0), (0,0,4))", "12"),
            ("Prism((0,0,0), (3,0,0), (0,3,0), 2)", "9"),
            ("Pyramid((0,0,0), (3,0,0), (3,3,0))", "arguments Pyramid(point, point, point)"),
            ("Area((0,0), (3,0), (3,3))", "4.5"),
            ("f(x) = x^3;; f’(2)", "12"),
            ("f(x) = x^3;; f″(2)", "12"),
            ("“5′ long”", "5′ long"),
            ("\"a “b” c\"", "a “b” c"),
            ("y = x^2, 0 <= x < 2", "x², 0 ≤ x < 2"),
            ("y(x) = x^2 - 1", "x² − 1"),
            ("f(x) = If(x = 1, 5, x);; f(1)", "5"),
            ("f(x) = sinx + cos2x;; f(0)", "1"),
            ("f(x) = xlnx", "x·ln(x)"),
            ("f(x) = log2(x);; f(8)", "3"),
            ("f(x) = log2x", "unknown log2x"),
            ("f(x) = log_2 x + 1;; f(8)", "4"),
            ("f(x) = log₂(x)²;; f(8)", "9"),
            ("f(x) = log_2^3(x);; f(4)", "8"),
            ("f(x) = log₂x;; f(8)", "3"),
            ("log_2(3, 4)", "arguments log_2"),
            ("log_2(4,0)", "2"),
            ("A₁₂ = (1, 2);; A_12", "(1, 2)"),
            ("f(x) = asinx", "unclear asinx\u{1f}a sin(x)  /  arcsin(x)"),
            ("f(x) = asin(x)", "arcsin(x)"),
            ("f(x) = a cosx + acos2x", "unknown a"),
            ("f(x) = x², x > 0 and x < 3", "x², x > 0 ∧ x < 3"),
            ("f(x) = x², x < 0 hoặc x > 3;; f(-2)", "4"),
            ("f(x) = sin2(x)", "command sin2"),
            ("f(x) = x**2", "x²"),
            ("f(x) = x^2;; UpperSum(f, 0, 1, 0)", "bars 0"),
            ("y = x^2;; Asymptote(c)", "none Asymptote(c)"),
        ] {
            assert_eq!(value(src), want, "{src}");
        }
        // Some letters do not become sliders.
        for (src, want) in [
            ("r = 2sin(3θ)", "polar"), ("ρ = 1 + cos(φ)", "polar"), ("(cos(t), sin(t))", "parameter"), ("C = (t; t^2)", "parameter"), ("(2cos(t), t), 0 <= t <= 2pi", "parameter"),
            ("z = 2 + 3i", "complex"), ("f(x) = i x", "complex"), ("r = 2sin(3a)", ""), ("a = 2sin(3θ)", ""), ("(cos(α), sin(α))", ""), ("r(θ) = 2sin(3θ)", ""),
        ] {
            let mut d = Doc::new();
            let made = d.define_with_sliders(src, None).map_or_else(|e| e.key, |_| "");
            assert_eq!((made, d.is_empty()), (want, !want.is_empty()), "{src}");
        }
        let mut d = Doc::new();
        d.define("t = 1").unwrap();
        assert!(d.define("(cos(t), sin(t))").is_ok());
        // A new formula for a function, written as an equation or with x
        let mut d = Doc::new();
        let i = d.define("s(t) = t + 1").unwrap()[0];
        for (src, want) in [("y = 2t", "2t"), ("x^2", "x²"), ("y = x + 1", "x + 1")] {
            d.redefine(i, src).unwrap();
            assert_eq!(crate::show::value(d.value(i), 5), want, "{src}");
        }
    }

    #[test]
    fn nothing_twice() {
        let mut d = Doc::new();
        d.define("f(x) = x^2 - 4").unwrap();
        for c in ["Root(f)", "Extremum(f)", "f'(x)", "Integral(f, 0, 1)"] {
            d.define_new(c).unwrap();
            let n = d.len();
            assert_eq!(d.define_new(c).map_err(|e| e.key), Err("copy"), "{c}");
            assert_eq!(d.len(), n, "{c}");
        }
        // Found in another part of the axis: only the new ones
        d.define("g(x) = sin(x)").unwrap();
        assert_eq!(d.define_new("Root(g, -1, 4)").unwrap().len(), 2);
        assert_eq!(d.define_new("Root(g, -1.5, 7)").unwrap().len(), 1);
        assert!(d.define_new("Root(g, -1.2, 5)").is_err());
    }
}
