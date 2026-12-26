//! Every operation of the kernel, one row per command form. The parser, the tools, the
//! file format and the help text all read [`CMDS`].

use crate::geo::*;
use crate::math::*;
use crate::study;
use crate::value::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Num,
    Bool,
    Text,
    Point,
    Vector,
    Line,
    Ray,
    Segment,
    Plane,
    Circle,
    Arc,
    Conic,
    Polygon,
    Sphere,
    Solid,
    Angle,
    Curve,
    Function,
    /// The result of algebra with letters: a formula, or the solutions of an equation
    Formula,
    /// What is known about a function: its table of variation
    Study,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Num => "number",
            Kind::Bool => "boolean",
            Kind::Text => "text",
            Kind::Point => "point",
            Kind::Vector => "vector",
            Kind::Line => "line",
            Kind::Ray => "ray",
            Kind::Segment => "segment",
            Kind::Plane => "plane",
            Kind::Circle => "circle",
            Kind::Arc => "arc",
            Kind::Conic => "conic",
            Kind::Polygon => "polygon",
            Kind::Sphere => "sphere",
            Kind::Solid => "solid",
            Kind::Angle => "angle",
            Kind::Curve => "curve",
            Kind::Function => "function",
            Kind::Formula => "formula",
            Kind::Study => "study",
        }
    }
}

/// Argument classes used in command and tool signatures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty {
    /// Point
    P,
    /// Line, ray or segment
    L,
    /// Segment
    S,
    /// Vector
    V,
    /// Plane object
    Pl,
    /// Anything flat that defines a plane
    F,
    /// Any conic, including circles and arcs
    C,
    /// Polygon or polygonal section
    G,
    Sphere,
    Solid,
    /// Number or angle
    N,
    /// Condition
    B,
    /// Something a point can move on
    Path,
    /// The graph of a function, or a line or parabola that is one
    Fx,
    /// A function that is written as one
    Fn,
    /// Anything that can be moved by a transformation
    X,
}

impl Ty {
    pub fn accepts(self, k: Kind) -> bool {
        use Kind as K;
        match self {
            Ty::P => k == K::Point,
            Ty::L => matches!(k, K::Line | K::Ray | K::Segment),
            Ty::S => k == K::Segment,
            Ty::V => k == K::Vector,
            Ty::Pl => k == K::Plane,
            Ty::F => matches!(k, K::Plane | K::Polygon | K::Circle | K::Arc | K::Conic | K::Curve),
            Ty::C => matches!(k, K::Circle | K::Arc | K::Conic),
            Ty::G => matches!(k, K::Polygon | K::Curve),
            Ty::Sphere => k == K::Sphere,
            Ty::Solid => k == K::Solid,
            Ty::N => matches!(k, K::Num | K::Angle),
            Ty::B => k == K::Bool,
            Ty::Path => {
                Ty::L.accepts(k) || Ty::F.accepts(k) || matches!(k, K::Sphere | K::Solid | K::Function)
            }
            Ty::Fx => matches!(k, K::Function | K::Line | K::Conic),
            Ty::Fn => k == K::Function,
            Ty::X => !matches!(k, K::Num | K::Angle | K::Bool | K::Function | K::Formula | K::Study),
        }
    }
}

macro_rules! ops {
    ($($op:ident),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Op { $($op),* }
        #[cfg(test)]
        pub const ALL_OPS: &[Op] = &[$(Op::$op),*];
    };
}

ops! {
    Free, Expr, AxisX, AxisY, AxisZ, PlaneXY,
    PointOn, PointIn, Midpoint, MidpointS, Center, Centroid, Centroid3, Intersect, Vertex, VertexC, Focus, Closest,
    Circumcenter, Incenter, Orthocenter,
    Segment, Line, Ray, Vector, VectorOf, Parallel, LineDir, Perp, PerpToPlane, PerpBisector, PerpBisectorS,
    Bisector, Bisector2, Tangent, TangentPar, TangentCC, Polar, Edge, CommonPerp, ConicAxis, Asymptote, Directrix,
    Plane3, PlanePL, PlaneLL, PlaneParallel, PlaneOf, PlanePerp, PlaneMid, PlaneMidS,
    CircleP, CircleR, CircleS, Circle3, CircleAxis, CircleDir, Semicircle, Arc, Arc3, Sector, Sector3, Incircle, Excircle,
    Ellipse, Hyperbola, Parabola, Conic5,
    Polygon, RegPoly, RegPolyIn, Face,
    CutPP, CutPS, CutSS, Section, SectionSphere,
    Prism, PrismH, Pyramid, PyramidH, Frustum, Half, Cube, Tetra, Octa, Dodeca, Icosa, Cone, ConeH, ConeR, Cylinder, CylinderH, CylinderR,
    SphereP, SphereR, Sphere4, Circumsphere, Insphere,
    If, Dot, Cross, Distance, Length, Perimeter, Area, Volume, Slope, Radius, Angle3, Reflex3, AngleLL, AngleVV, AngleLF, AngleFF,
    MirrorL, MirrorP, MirrorPl, Invert, Rotate, RotateAxis, Translate, Translate2, Dilate,
    Locus, Polyline, Net,
    Root, Extremum, Inflection, AsymptoteF, Meet, TangentF, TangentAt, TangentParF,
    Integral, AreaF, Study, LowerSum, UpperSum, RectangleSum, TrapezoidalSum,
    Simplify, Expand, Factor, Derivative, Antiderivative, Solve, Limit, LimitBelow, LimitAbove,
}

/// Commands that get formulas instead of values. The parser reads what is in their brackets in another way.
pub const ALGEBRA: &[(&str, Op)] = &[
    ("Simplify", Op::Simplify), ("Expand", Op::Expand), ("Factor", Op::Factor), ("Derivative", Op::Derivative), ("Integral", Op::Antiderivative),
    ("Solve", Op::Solve), ("Limit", Op::Limit), ("LimitBelow", Op::LimitBelow), ("LimitAbove", Op::LimitAbove),
];
impl Op {
    pub fn is_limit(self) -> bool {
        matches!(self, Op::Limit | Op::LimitBelow | Op::LimitAbove)
    }
    pub fn is_algebra(self) -> bool {
        ALGEBRA.iter().any(|a| a.1 == self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    K(Kind),
    /// Same kind as the first argument
    Same,
}

pub struct Cmd {
    pub name: &'static str,
    pub op: Op,
    pub args: &'static [Ty],
    pub out: Out,
    /// The last number is a solution index. Without it, all solutions are created.
    pub multi: bool,
}

macro_rules! cmds {
    ($($name:literal $op:ident ($($t:ident),*) $out:tt $($m:ident)?;)*) => {
        &[$(Cmd { name: $name, op: Op::$op, args: &[$(Ty::$t),*], out: cmds!(@o $out), multi: cmds!(@m $($m)?) }),*]
    };
    (@o Same) => { Out::Same };
    (@o $k:ident) => { Out::K(Kind::$k) };
    (@m multi) => { true };
    (@m) => { false };
}

/// First match wins, so more specific forms come first.
pub static CMDS: &[Cmd] = cmds! {
    "Point" PointOn(Path) Point;
    "PointIn" PointIn(Path) Point;
    "Midpoint" Midpoint(P, P) Point;
    "Midpoint" MidpointS(S) Point;
    "Center" Center(C) Point;
    "Center" Center(Sphere) Point;
    "Center" Center(Solid) Point;
    "Centroid" Centroid(G) Point;
    "Centroid" Centroid3(P, P, P) Point;
    "Circumcenter" Circumcenter(P, P, P) Point;
    "Incenter" Incenter(P, P, P) Point;
    "Orthocenter" Orthocenter(P, P, P) Point;
    "Intersect" CutPP(Pl, Pl) Line;
    "Intersect" CutPS(Pl, Sphere) Circle;
    "Intersect" CutPS(Sphere, Pl) Circle;
    "Intersect" CutSS(Sphere, Sphere) Circle;
    "Intersect" Section(Pl, Solid) Curve;
    "Intersect" Section(Solid, Pl) Curve;
    "Intersect" Intersect(Path, Path, N) Point multi;
    "Intersect" Meet(Fx, Path, N, N, N) Point multi;
    "Intersect" Meet(Path, Fx, N, N, N) Point multi;
    "Section" Section(F, Solid) Curve;
    "Section" Section(Solid, F) Curve;
    "Section" SectionSphere(F, Sphere) Circle;
    "Net" Net(Solid, N) Curve;
    "Vertex" Vertex(G, N) Point multi;
    "Vertex" Vertex(Solid, N) Point multi;
    "Vertex" VertexC(C, N) Point multi;
    "Focus" Focus(C, N) Point multi;
    "ClosestPoint" Closest(Path, P) Point;
    "Projection" Closest(P, Path) Point;
    "ClosestPoint" Closest(P, Path) Point;
    "Segment" Segment(P, P) Segment;
    "Line" Line(P, P) Line;
    "Line" Parallel(P, L) Line;
    "Line" LineDir(P, V) Line;
    "ParallelLine" Parallel(P, L) Line;
    "Ray" Ray(P, P) Ray;
    "Vector" Vector(P, P) Vector;
    "Vector" VectorOf(P) Vector;
    "PerpendicularLine" Perp(P, L) Line;
    "PerpendicularLine" PerpToPlane(P, F) Line;
    "PerpendicularLine" CommonPerp(L, L) Segment;
    "PerpendicularBisector" PerpBisector(P, P) Line;
    "PerpendicularBisector" PerpBisectorS(S) Line;
    "AngleBisector" Bisector(P, P, P) Line;
    "AngleBisector" Bisector2(L, L, N) Line multi;
    "Tangent" Tangent(P, C, N) Line multi;
    "Tangent" TangentPar(L, C, N) Line multi;
    "Tangent" TangentCC(C, C, N) Line multi;
    "Tangent" TangentF(P, Fx, N) Line multi;
    "Tangent" TangentF(P, Fx, N, N, N) Line multi;
    "Tangent" TangentAt(N, Fx) Line;
    "Tangent" TangentParF(L, Fx, N) Line multi;
    "Tangent" TangentParF(L, Fx, N, N, N) Line multi;
    "Polar" Polar(P, C) Line;
    "Axis" ConicAxis(C, N) Line multi;
    "Asymptote" Asymptote(C, N) Line multi;
    "Asymptote" AsymptoteF(Fx, N) Line multi;
    "Asymptote" AsymptoteF(Fx, N, N, N) Line multi;
    "Directrix" Directrix(C, N) Line multi;
    "Edge" Edge(Solid, N) Segment multi;
    "Side" Edge(G, N) Segment multi;
    "Edge" Edge(G, N) Segment multi;
    "Plane" Plane3(P, P, P) Plane;
    "Plane" PlanePL(P, L) Plane;
    "Plane" PlaneLL(L, L) Plane;
    "Plane" PlaneParallel(P, F) Plane;
    "Plane" PlaneOf(F) Plane;
    "PerpendicularPlane" PlanePerp(P, L) Plane;
    "PerpendicularPlane" PlanePerp(P, V) Plane;
    "PlaneBisector" PlaneMid(P, P) Plane;
    "PlaneBisector" PlaneMidS(S) Plane;
    "Circle" CircleP(P, P) Circle;
    "Circle" CircleR(P, N) Circle;
    "Circle" CircleS(P, S) Circle;
    "Circle" Circle3(P, P, P) Circle;
    "Circle" CircleAxis(L, P) Circle;
    "Circle" CircleDir(P, N, F) Circle;
    "Circle" CircleDir(P, N, L) Circle;
    "Circle" CircleDir(P, N, V) Circle;
    "Semicircle" Semicircle(P, P) Arc;
    "Arc" Arc(P, P, P) Arc;
    "CircumcircularArc" Arc3(P, P, P) Arc;
    "Sector" Sector(P, P, P) Arc;
    "CircumcircularSector" Sector3(P, P, P) Arc;
    "Incircle" Incircle(P, P, P) Circle;
    "Excircle" Excircle(P, P, P) Circle;
    "Ellipse" Ellipse(P, P, P) Conic;
    "Hyperbola" Hyperbola(P, P, P) Conic;
    "Parabola" Parabola(P, L) Conic;
    "Conic" Conic5(P, P, P, P, P) Conic;
    "Polygon" RegPoly(P, P, N) Polygon;
    "Polygon" RegPolyIn(P, P, N, F) Polygon;
    "Face" Face(Solid, N) Polygon multi;
    "Prism" Prism(G, P) Solid;
    "Prism" PrismH(G, N) Solid;
    "Pyramid" Pyramid(G, P) Solid;
    "Pyramid" PyramidH(G, N) Solid;
    "Frustum" Frustum(G, P, N) Solid;
    "Frustum" Frustum(C, P, N) Solid;
    "Frustum" Frustum(P, P, N, N) Solid;
    "Cut" Half(Solid, F, N) Solid multi;
    "Cut" Half(F, Solid, N) Solid multi;
    "Cube" Cube(P, P) Solid;
    "Tetrahedron" Tetra(P, P) Solid;
    "Octahedron" Octa(P, P) Solid;
    "Dodecahedron" Dodeca(P, P) Solid;
    "Icosahedron" Icosa(P, P) Solid;
    "Cone" Cone(C, P) Solid;
    "Cone" ConeH(C, N) Solid;
    "Cone" ConeR(P, P, N) Solid;
    "Cylinder" Cylinder(C, P) Solid;
    "Cylinder" CylinderH(C, N) Solid;
    "Cylinder" CylinderR(P, P, N) Solid;
    "Sphere" SphereP(P, P) Sphere;
    "Sphere" SphereR(P, N) Sphere;
    "Sphere" Sphere4(P, P, P, P) Sphere;
    "Circumsphere" Circumsphere(Solid) Sphere;
    "Insphere" Insphere(Solid) Sphere;
    "Distance" Distance(X, X) Num;
    "Distance" Distance(P, Fx) Num;
    "Distance" Distance(Fx, P) Num;
    "Length" Length(S) Num;
    "Length" Length(V) Num;
    "Length" Length(C) Num;
    "Length" Length(F) Num;
    "Perimeter" Perimeter(G) Num;
    "Perimeter" Perimeter(C) Num;
    "Root" Root(Fx, N) Point multi;
    "Root" Root(Fx, N, N, N) Point multi;
    "Extremum" Extremum(Fx, N) Point multi;
    "Extremum" Extremum(Fx, N, N, N) Point multi;
    "InflectionPoint" Inflection(Fx, N) Point multi;
    "InflectionPoint" Inflection(Fx, N, N, N) Point multi;
    "Integral" Integral(Fx, N, N) Num;
    "Study" Study(Fx) Study;
    "Study" Study(Fx, N, N) Study;
    "LowerSum" LowerSum(Fx, N, N, N) Num;
    "UpperSum" UpperSum(Fx, N, N, N) Num;
    "RectangleSum" RectangleSum(Fx, N, N, N) Num;
    "RectangleSum" RectangleSum(Fx, N, N, N, N) Num;
    "TrapezoidalSum" TrapezoidalSum(Fx, N, N, N) Num;
    "Area" AreaF(Fx, N, N) Num;
    "Area" AreaF(Fx, Fx, N, N) Num;
    "Area" AreaF(Fx, Fx) Num;
    "Area" Area(F) Num;
    "Area" Area(Sphere) Num;
    "Area" Area(Solid) Num;
    "Dot" Dot(V, V) Num;
    "Cross" Cross(V, V) Vector;
    "If" If(B, N, N) Num;
    "If" If(B, P, P) Point;
    "Volume" Volume(Solid) Num;
    "Volume" Volume(Sphere) Num;
    "Slope" Slope(L) Num;
    "Radius" Radius(C) Num;
    "Radius" Radius(Sphere) Num;
    "Angle" Angle3(P, P, P) Angle;
    "ReflexAngle" Reflex3(P, P, P) Angle;
    "Angle" AngleLL(L, L) Angle;
    "Angle" AngleVV(V, V) Angle;
    "Angle" AngleLF(L, F) Angle;
    "Angle" AngleLF(F, L) Angle;
    "Angle" AngleFF(F, F) Angle;
    "Reflect" MirrorL(X, L) Same;
    "Reflect" MirrorP(X, P) Same;
    "Reflect" MirrorPl(X, Pl) Same;
    "Reflect" Invert(X, C) Same;
    "Rotate" Rotate(X, N, P) Same;
    "Rotate" RotateAxis(X, N, L) Same;
    "Rotate" RotateAxis(X, N, V) Same;
    "Translate" Translate(X, V) Same;
    "Translate" Translate2(X, P, P) Same;
    "Dilate" Dilate(X, N, P) Same;
    "Locus" Locus(P, P) Curve;
    "Locus" Locus(P, N) Curve;
};

/// Finds the command form for a name (any case) and argument kinds. `Polygon` takes any
/// number of points and is handled here as well.
/// Other names that are understood.
const ALIASES: &[(&str, &str)] = &[
    ("Perpendicular", "PerpendicularLine"), ("Parallel", "ParallelLine"), ("Centre", "Center"), ("Mirror", "Reflect"),
    ("Bisector", "AngleBisector"), ("Circumcircle", "Circle"), ("Circumcentre", "Circumcenter"), ("Incentre", "Incenter"),
    ("Orthocentre", "Orthocenter"), ("Enlarge", "Dilate"), ("Intersection", "Intersect"), ("CrossSection", "Section"),
    ("RegularPolygon", "Polygon"), ("CommonPerp", "PerpendicularLine"), ("CommonPerpendicular", "PerpendicularLine"), ("Foot", "Projection"),
    ("Factorise", "Factor"), ("Factorize", "Factor"), ("Antiderivative", "Integral"), ("Solutions", "Solve"),
    ("VariationTable", "Study"), ("TableOfVariation", "Study"),
];

/// The command for algebra with this name
pub fn algebra(name: &str) -> Option<Op> {
    let name = ALIASES.iter().find(|a| a.0.eq_ignore_ascii_case(name)).map_or(name, |a| a.1);
    ALGEBRA.iter().find(|a| a.0.eq_ignore_ascii_case(name)).map(|a| a.1)
}

/// Is this the name of a command that came later than the first files? There, objects can have such a name.
pub fn is_later(name: &str) -> bool {
    is_same(name, "Study") || algebra(name).is_some() && !CMDS.iter().any(|c| c.name.eq_ignore_ascii_case(name))
}

/// Is it another spelling of this command?
pub fn is_same(name: &str, cmd: &str) -> bool {
    ALIASES.iter().find(|a| a.0.eq_ignore_ascii_case(name)).map_or(name, |a| a.1).eq_ignore_ascii_case(cmd)
}

pub fn is_cmd(name: &str) -> bool {
    name.eq_ignore_ascii_case("polygon")
        || algebra(name).is_some()
        || name.eq_ignore_ascii_case("polyline")
        || CMDS.iter().any(|c| c.name.eq_ignore_ascii_case(name))
        || ALIASES.iter().any(|a| a.0.eq_ignore_ascii_case(name))
}

pub fn find_cmd(name: &str, kinds: &[Kind]) -> Option<(Op, Out, bool)> {
    let name = ALIASES.iter().find(|a| a.0.eq_ignore_ascii_case(name)).map_or(name, |a| a.1);
    let fits = |c: &&Cmd| {
        c.name.eq_ignore_ascii_case(name)
            && (c.args.len() == kinds.len() || c.multi && c.args.len() == kinds.len() + 1)
            && c.args.iter().zip(kinds).all(|(t, &k)| t.accepts(k))
    };
    if name.eq_ignore_ascii_case("polyline") && kinds.len() >= 2 && kinds.iter().all(|&k| k == Kind::Point) {
        return Some((Op::Polyline, Out::K(Kind::Curve), false));
    }
    if name.eq_ignore_ascii_case("polygon") && kinds.len() >= 3 && kinds.iter().all(|&k| k == Kind::Point) {
        return Some((Op::Polygon, Out::K(Kind::Polygon), false));
    }
    if name.eq_ignore_ascii_case("if") && kinds.len() != 3
        && let Some(k) = pieces(kinds)
    {
        return Some((Op::If, Out::K(k), false));
    }
    let c = CMDS.iter().find(fits)?;
    Some((c.op, c.out, c.multi && c.args.len() > kinds.len()))
}

/// `If(condition, value, condition, value, …, value otherwise)`
fn pieces(kinds: &[Kind]) -> Option<Kind> {
    let n = kinds.len();
    let mut out = None;
    for (i, &k) in kinds.iter().enumerate() {
        if i % 2 == 0 && i + 1 < n {
            if k != Kind::Bool {
                return None;
            }
            continue;
        }
        let k = if k == Kind::Angle { Kind::Num } else { k };
        if !matches!(k, Kind::Num | Kind::Point) || out.is_some_and(|o| o != k) {
            return None;
        }
        out = Some(k);
    }
    out
}

/// Would this command have several results because the number of the result is missing?
pub fn wants_index(op: Op, kinds: &[Kind]) -> bool {
    CMDS.iter().any(|c| c.op == op && c.multi && c.args.len() == kinds.len() + 1 && c.args.iter().zip(kinds).all(|(t, &k)| t.accepts(k)))
}

/// The name under which [`find_cmd`] finds this operation for these arguments.
pub fn cmd_name(op: Op, kinds: &[Kind]) -> &'static str {
    match op {
        Op::Polygon => "Polygon",
        Op::Polyline => "Polyline",
        Op::AxisX => "xAxis",
        Op::AxisY => "yAxis",
        Op::AxisZ => "zAxis",
        Op::PlaneXY => "xOyPlane",
        op if op.is_algebra() => ALGEBRA.iter().find(|a| a.1 == op).map_or("", |a| a.0),
        Op::Section => "Section",
        _ => {
            let fits = |c: &&Cmd| c.op == op && c.args.len() == kinds.len() && c.args.iter().zip(kinds).all(|(t, &k)| t.accepts(k));
            CMDS.iter().find(fits).or_else(|| CMDS.iter().find(|c| c.op == op)).map_or("", |c| c.name)
        }
    }
}

/// The image of a line in a circle is declared as a circle, although it is a line when it
/// goes through the centre.
pub fn out_kind(op: Op, out: Out, first: Option<Kind>) -> Kind {
    match (op, out, first) {
        (Op::Invert, _, Some(Kind::Line)) => Kind::Circle,
        (_, Out::K(k), _) => k,
        (_, Out::Same, k) => k.unwrap_or(Kind::Point),
    }
}

// ---------------------------------------------------------------------------------------
// Points on objects

/// Affine frame that moves along with a flat shape.
fn frame(x: &Value) -> Option<(V3, V3, V3)> {
    match x {
        Value::Polygon(p) => {
            polygon_plane(p)?;
            let u = p[1] - p[0];
            let k = (2..p.len()).find(|&k| u.cross(p[k] - p[0]).len() > 1e-6 * u.len() * p[k].dist(p[0]))?;
            Some((p[0], u, p[k] - p[0]))
        }
        Value::Conic(c) => Some((c.c, c.u * c.a, c.v * c.b)),
        Value::Curve { runs, closed: true } => frame(&Value::Polygon(runs.first()?.clone())),
        Value::Plane(p) => {
            let (u, v) = basis(p.n);
            Some((p.foot(ORIGIN), u, v))
        }
        _ => None,
    }
}

fn region_has(x: &Value, p: V3) -> bool {
    match x {
        Value::Polygon(q) => polygon_plane(q).is_some_and(|pl| in_polygon(q, pl.n, p)),
        Value::Conic(c) => c.inside(p),
        Value::Curve { runs, closed: true } => {
            runs.iter().any(|q| polygon_plane(q).is_some_and(|pl| in_polygon(q, pl.n, p)))
        }
        _ => true,
    }
}

fn face_of(verts: &[V3], f: &[u32]) -> Value {
    Value::Polygon(f.iter().map(|&k| verts[k as usize]).collect())
}

/// The point at a stored position on an object.
pub fn place(x: &Value, inside: bool, s: [f64; 3]) -> Option<V3> {
    if inside && let Some((o, u, v)) = frame(x) {
        let p = o + u * s[0] + v * s[1];
        return if region_has(x, p) { Some(p) } else { nearest(x, p) };
    }
    match x {
        Value::Line(l) => Some(l.at(l.clamp(s[0]))),
        Value::Function(f) => Some(v3(s[0], f.at(s[0], 0)?, 0.0)),
        Value::Conic(c) => {
            let t = match c.arc {
                // Stored relative to the arc: a fraction of its sweep.
                Some((a, w)) => a + w * s[0].clamp(0.0, 1.0),
                None if c.kind == ConicKind::Hyperbola && s[0] == 0.0 => 1.0,
                None => s[0],
            };
            Some(c.at(t))
        }
        Value::Plane(_) => place(x, true, s),
        Value::Sphere { c, r } => Some(*c + v3(s[0], s[1], s[2]).unit()? * *r),
        Value::Polygon(p) => along(p, true, s[0]),
        Value::Curve { runs, closed } => {
            let run = runs.get(s[1] as usize).or(runs.last())?;
            along(run, *closed, s[0] * run.len() as f64)
        }
        // The third number leads from the rim to the middle of a flat end.
        Value::Solid(Solid::Cone { base, apex, cut }) => {
            let k = s[1].clamp(0.0, *cut);
            Some(base.at(s[0]).lerp(*apex, k).lerp(base.c.lerp(*apex, k), s[2].clamp(0.0, 1.0)))
        }
        Value::Solid(Solid::Cylinder { base, h }) => Some(base.at(s[0]).lerp(base.c, s[2].clamp(0.0, 1.0)) + *h * s[1].clamp(0.0, 1.0)),
        // The number of the face and the place in it
        Value::Solid(Solid::Poly { verts, faces }) => place(&face_of(verts, faces.get(s[0] as usize).or(faces.last())?), true, [s[1], s[2], 0.0]),
        _ => None,
    }
}

fn along(p: &[V3], closed: bool, t: f64) -> Option<V3> {
    let n = if closed { p.len() } else { p.len().checked_sub(1)? };
    if n == 0 {
        return None;
    }
    let t = if closed { t.rem_euclid(n as f64) } else { t.clamp(0.0, n as f64) };
    let i = (t as usize).min(n - 1);
    Some(p[i].lerp(p[(i + 1) % p.len()], t - i as f64))
}

/// Position on an object nearest to `p`, in the form [`place`] understands.
pub fn project(x: &Value, inside: bool, p: V3) -> Option<[f64; 3]> {
    position(x, inside, p).filter(|s| s.iter().all(|v| v.is_finite()))
}

fn position(x: &Value, inside: bool, p: V3) -> Option<[f64; 3]> {
    if inside && let Some((o, u, v)) = frame(x) {
        let n = u.cross(v);
        let q = p - n * ((p - o).dot(n) / n.dot(n));
        let q = if region_has(x, q) { q } else { nearest(x, q)? };
        let w = q - o;
        return Some([w.cross(v).dot(n) / n.dot(n), u.cross(w).dot(n) / n.dot(n), 0.0]);
    }
    Some(match x {
        Value::Line(l) => [l.clamp(l.param(p)), 0.0, 0.0],
        Value::Function(f) => [study::near(f, p, &study::around(p))?, 0.0, 0.0],
        Value::Conic(c) => {
            let t = c.nearest(p);
            match c.arc {
                Some((_, 0.0)) => [0.0; 3],
                Some((a, w)) => {
                    let k = wrap(t - a);
                    [if k > w && k > TAU - 1e-9 { 0.0 } else { (k / w).min(1.0) }, 0.0, 0.0]
                }
                None => [t, 0.0, 0.0],
            }
        }
        Value::Plane(_) => return project(x, true, p),
        Value::Sphere { c, .. } => {
            let d = (p - *c).unit().unwrap_or(Z);
            [d.x, d.y, d.z]
        }
        Value::Polygon(q) => [on_sides(q, true, p)?.1, 0.0, 0.0],
        Value::Curve { runs, closed } => {
            let (i, best) = runs
                .iter()
                .enumerate()
                .filter_map(|(i, r)| Some((i, on_sides(r, *closed, p)?)))
                .min_by(|a, b| a.1.0.total_cmp(&b.1.0))?;
            [best.1 / runs[i].len() as f64, i as f64, 0.0]
        }
        Value::Solid(k @ Solid::Cone { base, apex, cut }) => {
            // Move along the ruling through p.
            let n = base.n();
            let h = (*apex - base.c).dot(n);
            let up = ((p - base.c).dot(n) / h).clamp(0.0, cut.min(0.999));
            let q = *apex + (p - *apex) * (1.0 / (1.0 - up));
            let t = near_ruling(k, base.nearest(q), p);
            let l = Line { p: base.at(t), d: *apex - base.at(t), ext: Extent::Segment };
            let end = match &k.rims()[..] {
                [_, top] if up > 0.5 * cut => on_end(top, *cut, p),
                _ => on_end(base, 0.0, p),
            };
            nearer(x, p, [t, l.param(p).clamp(0.0, *cut), 0.0], end)
        }
        Value::Solid(s @ Solid::Cylinder { base, h }) => {
            let n = base.n();
            let k = ((p - base.c).dot(n) / h.dot(n)).clamp(0.0, 1.0);
            let end = if k < 0.5 { on_end(base, 0.0, p) } else { on_end(&Conic { c: base.c + *h, ..*base }, 1.0, p) };
            let t = near_ruling(s, base.nearest(p - *h * k), p);
            let l = s.ruling(t)?;
            nearer(x, p, [t, l.clamp(l.param(p)), 0.0], end)
        }
        Value::Solid(Solid::Poly { verts, faces }) => {
            let near = |(i, f): (usize, &Vec<u32>)| {
                let f = face_of(verts, f);
                let s = position(&f, true, p)?;
                Some((place(&f, true, s)?.dist(p), [i as f64, s[0], s[1]]))
            };
            faces.iter().enumerate().filter_map(near).min_by(|a, b| a.0.total_cmp(&b.0))?.1
        }
        _ => return None,
    })
}

/// Position on the flat end `k` of a cone or cylinder, if the foot of `p` lies on it.
fn on_end(c: &Conic, k: f64, p: V3) -> Option<[f64; 3]> {
    let (x, y) = c.local(p);
    let (x, y) = (x / c.a, y / c.b);
    let r = hypot(x, y);
    (r < 1.0).then(|| [y.atan2(x), k, 1.0 - r])
}
/// Parameter of the ruling nearest to `p`. The one at `t`, on which `p` lies or which it is
/// closest to at its height, is right for upright circular bodies.
fn near_ruling(s: &Solid, t: f64, p: V3) -> f64 {
    let far = |t: f64| s.ruling(t).map_or(f64::MAX, |l| l.at(l.clamp(l.param(p))).dist(p));
    let (base, axis) = match s {
        Solid::Cone { base, apex, .. } => (base, *apex - base.c),
        Solid::Cylinder { base, h } => (base, *h),
        Solid::Poly { .. } => return t,
    };
    if base.is_circle() && parallel(axis, base.n()) {
        return t;
    }
    let step = TAU / 72.0;
    let start = (0..72).map(|i| t + i as f64 * step).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(t);
    let (mut a, mut b) = (start - step, start + step);
    for _ in 0..60 {
        let (x, y) = (a + (b - a) * 0.382, b - (b - a) * 0.382);
        if far(x) < far(y) { b = y } else { a = x }
    }
    let best = 0.5 * (a + b);
    if far(best) < far(t) { best } else { t }
}
fn nearer(x: &Value, p: V3, side: [f64; 3], end: Option<[f64; 3]>) -> [f64; 3] {
    let far = |s: [f64; 3]| place(x, false, s).map_or(f64::MAX, |q| q.dist(p));
    match end {
        Some(e) if far(e) < far(side) => e,
        _ => side,
    }
}

fn on_sides(p: &[V3], closed: bool, q: V3) -> Option<(f64, f64)> {
    let n = if closed { p.len() } else { p.len().checked_sub(1)? };
    (0..n)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            if a == b {
                return (a.dist(q), i as f64);
            }
            let l = Line { p: a, d: b - a, ext: Extent::Segment };
            let t = l.clamp(l.param(q));
            (l.at(t).dist(q), i as f64 + t)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

// ---------------------------------------------------------------------------------------
// Evaluation

/// Point of an object that is closest to `p`; for solids and regions on the boundary.
fn closest(x: &Value, p: V3) -> Option<V3> {
    if let Value::Function(f) = x {
        return study::closest(f, p);
    }
    let Value::Solid(s @ Solid::Poly { faces, .. }) = x else { return place(x, false, project(x, false, p)?) };
    let near = (0..faces.len()).filter_map(|i| {
        let f = Value::Polygon(s.face(i)?);
        place(&f, true, project(&f, true, p)?)
    });
    near.min_by(|a, b| a.dist(p).total_cmp(&b.dist(p)))
}

fn point(v: &Value) -> Option<V3> {
    if let Value::Point(p) = v { Some(*p) } else { None }
}
fn number(v: &Value) -> Option<f64> {
    v.number()
}
fn line(v: &Value) -> Option<&Line> {
    if let Value::Line(l) = v { Some(l) } else { None }
}
fn conic(v: &Value) -> Option<&Conic> {
    if let Value::Conic(c) = v { Some(c) } else { None }
}
fn polygon(v: &Value) -> Option<&[V3]> {
    if let Value::Polygon(p) = v { Some(p) } else { None }
}
fn solid(v: &Value) -> Option<&Solid> {
    if let Value::Solid(s) = v { Some(s) } else { None }
}
fn direction(v: &Value) -> Option<V3> {
    match v {
        Value::Line(l) => l.d.unit(),
        Value::Vector { v, .. } => v.unit(),
        _ => v.plane().map(|p| p.n),
    }
}
fn full(p: V3, d: V3) -> Option<Value> {
    (d.len() > 0.0).then_some(Value::Line(Line { p, d, ext: Extent::Line }))
}
fn pt(p: V3) -> Option<Value> {
    Some(Value::Point(p))
}
fn measure(v: f64, unit: Unit, at: Option<V3>) -> Option<Value> {
    Some(Value::Num(Num { v, unit, at }))
}
fn distinct(a: V3, b: V3) -> Option<V3> {
    let d = b - a;
    (d.len() > 1e-12 * (1.0 + a.mag())).then_some(d)
}

/// Normal of the plane through three points; for collinear points the most horizontal
/// plane that contains them.
fn normal3(a: V3, b: V3, c: V3) -> V3 {
    let (u, v) = (b - a, c - a);
    let n = u.cross(v);
    if n.len() > 1e-9 * u.len() * v.len()
        && let Some(n) = n.unit()
    {
        return canonical(n);
    }
    up_from(if u.len() > v.len() { u } else { v })
}

/// Unit vector orthogonal to `d` and as vertical as possible.
fn up_from(d: V3) -> V3 {
    let Some(e) = d.unit() else { return Z };
    (Z - e * e.z).unit().filter(|_| e.z.abs() < 1.0 - 1e-12).unwrap_or(X)
}

fn reg_poly(a: V3, b: V3, n: f64, up: V3) -> Option<Value> {
    let k = n.round();
    if !(3.0..=360.0).contains(&k) || (n - k).abs() > 1e-9 {
        return None;
    }
    distinct(a, b)?;
    let turn = TAU / k;
    let mut out = vec![a, b];
    let mut d = b - a;
    for _ in 2..k as usize {
        d = d.rotated(up, turn);
        out.push(out[out.len() - 1] + d);
    }
    Some(Value::Polygon(out))
}

fn prism(base: &[V3], h: V3) -> Option<Value> {
    tower(base, base.iter().map(|&p| p + h).collect(), h)
}

/// Joins a polygon with a similar one that lies in the direction `h`.
fn tower(base: &[V3], top: Vec<V3>, h: V3) -> Option<Value> {
    let n = base.len() as u32;
    let up = polygon_plane(base)?.n;
    if h.dot(up).abs() <= 1e-10 * h.len() || h.len() == 0.0 {
        return None;
    }
    let verts = base.iter().copied().chain(top).collect();
    let mut faces: Vec<Vec<u32>> = vec![(0..n).rev().collect(), (n..2 * n).collect()];
    faces.extend((0..n).map(|i| {
        let j = (i + 1) % n;
        vec![i, j, j + n, i + n]
    }));
    if newell(base).dot(h) < 0.0 {
        faces.iter_mut().for_each(|f| f.reverse());
    }
    Some(Value::Solid(Solid::Poly { verts, faces }))
}

fn pyramid(base: &[V3], apex: V3) -> Option<Value> {
    let n = base.len() as u32;
    let pl = polygon_plane(base)?;
    if pl.contains(apex) {
        return None;
    }
    let verts = base.iter().copied().chain([apex]).collect();
    let mut faces: Vec<Vec<u32>> = vec![(0..n).rev().collect()];
    faces.extend((0..n).map(|i| vec![i, (i + 1) % n, n]));
    if newell(base).dot(apex - base[0]) < 0.0 {
        faces.iter_mut().for_each(|f| f.reverse());
    }
    Some(Value::Solid(Solid::Poly { verts, faces }))
}

/// Corners over the edge from (0, 0, 0) to (1, 0, 0) with the first face on the ground, and faces.
type Regular = (&'static [[f64; 3]], &'static [&'static [u32]]);

/// 20 triangles
const ICOSA: Regular = (&[
    [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.5, 0.8660254037844386, 0.0], [0.5, -0.6454972243679028, 0.5773502691896257],
    [1.3090169943749475, 0.7557613140761708, 0.5773502691896257], [-0.30901699437494745, 0.7557613140761708, 0.5773502691896257],
    [-0.30901699437494745, -0.17841104488654497, 0.9341723589627157], [1.3090169943749475, -0.17841104488654497, 0.9341723589627157],
    [0.5, 1.2228474935575286, 0.9341723589627157], [0.5, -0.28867513459481287, 1.5115226281523415], [1.0, 0.5773502691896257, 1.5115226281523415],
    [0.0, 0.5773502691896257, 1.5115226281523415],
], &[
    &[0, 2, 1], &[0, 1, 3], &[0, 3, 6], &[0, 5, 2], &[0, 6, 5], &[1, 2, 4], &[1, 4, 7], &[1, 7, 3], &[2, 5, 8], &[2, 8, 4], &[3, 7, 9], &[3, 9, 6],
    &[4, 8, 10], &[4, 10, 7], &[5, 6, 11], &[5, 11, 8], &[6, 9, 11], &[7, 10, 9], &[8, 11, 10], &[9, 10, 11],
]);

/// 12 pentagons
const DODECA: Regular = (&[
    [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.3090169943749475, 0.9510565162951535, 0.0], [0.5, 1.5388417685876268, 0.0],
    [-0.30901699437494745, 0.9510565162951535, 0.0], [-0.30901699437494745, -0.42532540417601994, 0.8506508083520399],
    [1.3090169943749475, -0.42532540417601994, 0.8506508083520399], [1.8090169943749475, 1.1135163644116068, 0.8506508083520399],
    [0.5, 2.0645728807067605, 0.8506508083520399], [-0.8090169943749475, 1.1135163644116068, 0.8506508083520399],
    [0.5, -0.6881909602355868, 1.3763819204711736], [1.8090169943749475, 0.2628655560595668, 1.3763819204711736],
    [1.3090169943749475, 1.8017073246471935, 1.3763819204711736], [-0.30901699437494745, 1.8017073246471935, 1.3763819204711736],
    [-0.8090169943749475, 0.2628655560595668, 1.3763819204711736], [0.5, -0.16245984811645317, 2.2270327288232137],
    [1.3090169943749475, 0.42532540417601994, 2.2270327288232137], [1.0, 1.3763819204711736, 2.2270327288232137],
    [0.0, 1.3763819204711736, 2.2270327288232137], [-0.30901699437494745, 0.42532540417601994, 2.2270327288232137],
], &[
    &[0, 4, 3, 2, 1], &[0, 1, 6, 10, 5], &[0, 5, 14, 9, 4], &[1, 2, 7, 11, 6], &[2, 3, 8, 12, 7], &[3, 4, 9, 13, 8], &[5, 10, 15, 19, 14],
    &[6, 11, 16, 15, 10], &[7, 12, 17, 16, 11], &[8, 13, 18, 17, 12], &[9, 14, 19, 18, 13], &[15, 16, 17, 18, 19],
]);

fn regular((verts, faces): Regular, a: V3, b: V3) -> Option<Value> {
    let d = distinct(a, b)?;
    let up = up_from(d);
    let (w, h) = (up.cross(d), up * d.len());
    let verts = verts.iter().map(|p| a + d * p[0] + w * p[1] + h * p[2]).collect();
    Some(Value::Solid(Solid::Poly { verts, faces: faces.iter().map(|f| f.to_vec()).collect() }))
}

/// Part of a cone or cylinder on one side of a plane parallel to its base.
fn slice(s: &Solid, pl: &Plane, side: f64) -> Option<Value> {
    let (base, axis) = match s {
        Solid::Cone { base, apex, .. } => (base, *apex - base.c),
        Solid::Cylinder { base, h } => (base, *h),
        Solid::Poly { .. } => return None,
    };
    let up = pl.n.dot(axis);
    if !parallel(pl.n, base.n()) {
        return None;
    }
    let end = if let Solid::Cone { cut, .. } = s { *cut } else { 1.0 };
    // Where the plane crosses the axis, as a part of its length
    let k = -pl.dist(base.c) / up;
    let upper = up * side > 0.0;
    if k <= 1e-9 || k >= end - 1e-9 {
        // All of it, or nothing
        return ((k < 0.5 * end) == upper).then(|| Value::Solid(s.clone()));
    }
    let c = base.c + axis * k;
    Some(Value::Solid(match s {
        Solid::Cone { apex, cut, .. } if upper => {
            let left = 1.0 - k;
            // A whole cone has a tip above the plane, too.
            let cut = if *cut == 1.0 { 1.0 } else { (cut - k) / left };
            Solid::Cone { base: Conic { c, a: base.a * left, b: base.b * left, ..*base }, apex: *apex, cut }
        }
        Solid::Cone { apex, .. } => Solid::Cone { base: *base, apex: *apex, cut: k },
        _ if upper => Solid::Cylinder { base: Conic { c, ..*base }, h: axis * (1.0 - k) },
        _ => Solid::Cylinder { base: *base, h: axis * k },
    }))
}

fn cone(base: Conic, apex: V3, cut: f64) -> Option<Value> {
    let ok = base.kind == ConicKind::Ellipse && base.arc.is_none() && !base.plane().contains(apex);
    ok.then_some(Value::Solid(Solid::Cone { base, apex, cut }))
}

/// The part of a body on the side of a plane that `side` tells. It may be in several pieces.
fn half(s: &Solid, pl: &Plane, side: f64) -> Option<Value> {
    let Solid::Poly { verts, faces } = s else { return slice(s, pl, side) };
    let d: Vec<f64> = heights(verts, pl).iter().map(|d| d * side).collect();
    if d.iter().all(|&d| d >= 0.0) {
        return d.iter().any(|&d| d > 0.0).then(|| Value::Solid(s.clone()));
    }
    let (mut parts, rim) = above(verts, faces, &d)?;
    if parts.is_empty() {
        return None;
    }
    parts.extend(rings(rim)?);
    // Old corners first, then the new ones
    let mut keys: Vec<Spot> = parts.iter().flatten().copied().collect();
    keys.sort_unstable_by_key(|k| (k.0 != k.1, *k));
    keys.dedup();
    let faces = parts.iter().map(|f| f.iter().filter_map(|k| Some(keys.iter().position(|q| q == k)? as u32)).collect()).collect();
    Some(Value::Solid(Solid::Poly { verts: keys.iter().map(|&k| spot(verts, &d, k)).collect(), faces }))
}

fn centroid(p: &[V3]) -> Option<V3> {
    let n = newell(p);
    let nn = n.dot(n);
    if nn <= 0.0 {
        return None;
    }
    let o = p[0];
    let s = (1..p.len() - 1).fold(ORIGIN, |s, i| {
        let (a, b) = (p[i] - o, p[i + 1] - o);
        s + (a + b) * (a.cross(b).dot(n) / nn / 3.0)
    });
    Some(o + s)
}

fn incenter(a: V3, b: V3, c: V3) -> Option<(V3, f64)> {
    let (x, y, z) = (b.dist(c), c.dist(a), a.dist(b));
    let area = 0.5 * (b - a).cross(c - a).len();
    let s = x + y + z;
    if area <= 1e-10 * s * s {
        return None;
    }
    Some(((a * x + b * y + c * z) * (1.0 / s), 2.0 * area / s))
}

/// Circle that touches the side opposite of `a` and the other two sides extended
fn excircle(a: V3, b: V3, c: V3) -> Option<(V3, f64)> {
    let (x, y, z) = (b.dist(c), c.dist(a), a.dist(b));
    let (area, s) = (0.5 * (b - a).cross(c - a).len(), y + z - x);
    if area <= 1e-10 * (x + y + z).powi(2) {
        return None;
    }
    Some(((b * y + c * z - a * x) * (1.0 / s), 2.0 * area / s))
}

/// Direction and length of the longer half axis of an ellipse, or of the one through the foci, then of the other one.
fn half_axes(c: &Conic) -> [(V3, f64); 2] {
    let (p, q) = ((c.u, c.a), (c.v, c.b));
    if c.kind == ConicKind::Ellipse && c.b > c.a { [q, p] } else { [p, q] }
}

fn arc(center: V3, a: V3, b: V3, n: V3, sector: bool) -> Option<Value> {
    let mut c = Conic::circle(center, center.dist(a), n);
    if c.a <= 0.0 || center.dist(b) <= 1e-9 * c.a {
        return None;
    }
    let ang = |p: V3| {
        let (x, y) = c.local(p);
        y.atan2(x)
    };
    let (s, e) = (ang(a), ang(b));
    c.arc = Some((wrap(s), wrap(e - s)));
    c.sector = sector;
    Some(Value::Conic(c))
}

fn arc3(a: V3, b: V3, c: V3, sector: bool) -> Option<Value> {
    let k = circle3(a, b, c)?;
    let ang = |p: V3| {
        let (x, y) = k.local(p);
        y.atan2(x)
    };
    let (s, m, e) = (ang(a), ang(b), ang(c));
    let arc = if wrap(m - s) <= wrap(e - s) { (wrap(s), wrap(e - s)) } else { (wrap(e), wrap(s - e)) };
    Some(Value::Conic(Conic { arc: Some(arc), sector, ..k }))
}

fn angle(at: V3, u: V3, w: V3) -> Option<Value> {
    let (u, w) = (u.unit()?, w.unit()?);
    let n = u.cross(w);
    let v = n.len().atan2(u.dot(w));
    let n = if n.len() > 1e-9 { n.unit()? } else { up_from(u) };
    Some(Value::Angle(Angle { v, at, u, n }))
}

fn slot<T: Copy>(v: &[T], k: f64) -> Option<T> {
    let i = k.round();
    (i >= 1.0 && (k - i).abs() < 1e-9).then(|| v.get(i as usize - 1).copied()).flatten()
}

/// Side or edge number `i` (from 1).
fn edge(v: &Value, i: f64) -> Option<Value> {
    let (a, b) = match v {
        Value::Polygon(p) => {
            let ix: Vec<usize> = (0..p.len()).collect();
            let i = slot(&ix, i)?;
            (p[i], p[(i + 1) % p.len()])
        }
        Value::Solid(s @ Solid::Poly { verts, .. }) => {
            let (a, b) = slot(&s.edges(), i)?;
            (verts[a as usize], verts[b as usize])
        }
        _ => return None,
    };
    Some(Value::Line(Line { p: a, d: b - a, ext: Extent::Segment }))
}

/// Number of solutions, vertices, edges … that currently exist for a multi command.
/// Unfolds a polyhedron around its first face. `t` runs from 0 (closed) to 1 (flat).
fn net(s: &Solid, t: f64) -> Option<Value> {
    let Solid::Poly { verts, faces } = s else { return None };
    let pt = |i: u32| verts[i as usize];
    let normal = |f: &[u32]| newell(&f.iter().map(|&i| pt(i)).collect::<Vec<_>>()).unit();
    let mut place: Vec<Option<Xf>> = vec![None; faces.len()];
    place[0] = Some(Xf::translate(ORIGIN));
    let mut order = vec![0];
    let mut i = 0;
    while i < order.len() {
        let (f, x) = (&faces[order[i]], place[order[i]]?);
        for k in 0..f.len() {
            let (a, b) = (f[k], f[(k + 1) % f.len()]);
            // The neighbour runs along the same edge the other way round.
            let next = (0..faces.len()).find(|&j| {
                let g = &faces[j];
                place[j].is_none() && (0..g.len()).any(|m| g[m] == b && g[(m + 1) % g.len()] == a)
            });
            let Some(j) = next else { continue };
            let (d, n, m) = ((pt(b) - pt(a)).unit()?, normal(f)?, normal(&faces[j])?);
            let turn = m.cross(n).dot(d).atan2(m.dot(n));
            place[j] = Some(Xf::rotate(pt(a), d, turn * t).then(&x));
            order.push(j);
        }
        i += 1;
    }
    let runs = faces.iter().zip(&place).filter_map(|(f, x)| x.map(|x| f.iter().map(|&i| x.pt(pt(i))).collect())).collect();
    Some(Value::Curve { runs, closed: true })
}

/// Why this command with functions cannot be answered at all, if it cannot
pub fn trouble(op: Op, a: &[Value]) -> Option<&'static str> {
    let graph = |v: &Value| matches!(v, Value::Function(_));
    let op = match op {
        Op::Intersect if a.iter().any(graph) => Op::Meet,
        Op::AreaF if a.len() == 2 => Op::Meet,
        op if study::is_for(op) => op,
        _ => return None,
    };
    if a.iter().any(|v| !v.is_defined()) {
        return None;
    }
    // Nothing found is no answer if something could be missing.
    let lost = |r: &study::Found| if r.list.len() > MAX_SLOTS { Some("many") } else { (r.list.is_empty() && !r.all).then_some("unproven") };
    study::find(op, a).map_or(Some("graph"), |r| r.why.or(lost(&r)))
}

/// Common points of two objects as [`Op::Intersect`] numbers them, and the range of x that has to
/// be given with graphs that could meet too often
pub fn crossings(a: &Value, b: &Value, range: (f64, f64)) -> (Vec<Option<V3>>, bool) {
    if ![a, b].iter().any(|v| matches!(v, Value::Function(_))) {
        return (crate::geo::intersect(a, b), false);
    }
    let mut args = vec![a.clone(), b.clone()];
    let mut found = study::find(Op::Meet, &args);
    let ranged = found.as_ref().is_some_and(|f| f.why == Some("range"));
    if ranged {
        args.extend([Value::num(range.0), Value::num(range.1)]);
        found = study::find(Op::Meet, &args);
    }
    let point = |v: &(Value, bool)| if let Value::Point(p) = v.0 { Some(p) } else { None };
    (found.map_or(vec![], |f| f.list.iter().map(point).collect()), ranged)
}

/// Number of results that a command can have when the numbers it depends on change
pub fn slots(op: Op, a: &[Value], changing: bool) -> usize {
    let most = match op {
        _ if !changing => 0,
        Op::Asymptote => 2,
        Op::Intersect if a.iter().any(|v| matches!(v, Value::Function(_))) => study::most(Op::Meet, a),
        op => study::most(op, a),
    };
    count(op, a).max(most).min(MAX_SLOTS)
}

pub fn count(op: Op, a: &[Value]) -> usize {
    match op {
        Op::Intersect if a.iter().any(|v| matches!(v, Value::Function(_))) => count(Op::Meet, a),
        op if study::is_for(op) => study::find(op, a).map_or(0, |r| r.list.len()),
        Op::Intersect => a.get(1).map_or(0, |b| intersect(&a[0], b).len()),
        Op::Vertex => match &a[0] {
            Value::Polygon(p) => p.len(),
            Value::Solid(Solid::Poly { verts, .. }) => verts.len(),
            _ => 0,
        },
        Op::Edge => match &a[0] {
            Value::Polygon(p) => p.len(),
            Value::Solid(s) => s.edges().len(),
            _ => 0,
        },
        Op::Face => match &a[0] {
            Value::Solid(Solid::Poly { faces, .. }) => faces.len(),
            _ => 0,
        },
        Op::Focus => conic(&a[0]).map_or(0, |c| if c.kind == ConicKind::Parabola || c.is_circle() { 1 } else { 2 }),
        Op::VertexC => conic(&a[0]).map_or(0, |c| match c.kind {
            _ if c.is_circle() => 0,
            ConicKind::Ellipse => 4,
            ConicKind::Hyperbola => 2,
            ConicKind::Parabola => 1,
        }),
        Op::ConicAxis | Op::Directrix => conic(&a[0]).map_or(0, |c| if c.kind == ConicKind::Parabola { 1 } else { 2 }),
        Op::TangentCC => 4,
        Op::Asymptote => conic(&a[0]).map_or(0, |c| if c.kind == ConicKind::Hyperbola { 2 } else { 0 }),
        _ => 2,
    }
}

/// Computes one operation. Anything impossible is `Undef`, never a panic or a NaN.
pub fn eval(op: Op, a: &[Value], st: [f64; 3]) -> Value {
    match compute(op, a, st) {
        Some(v) if v.is_finite() => v,
        _ => Value::Undef,
    }
}

fn compute(op: Op, a: &[Value], st: [f64; 3]) -> Option<Value> {
    let v = |i: usize| a.get(i).filter(|v| v.is_defined());
    let p = |i: usize| point(v(i)?);
    let n = |i: usize| number(v(i)?);
    let l = |i: usize| line(v(i)?);
    let c = |i: usize| conic(v(i)?);
    let g = |i: usize| polygon(v(i)?);
    let s = |i: usize| solid(v(i)?);
    let f = |i: usize| v(i)?.plane();
    match op {
        Op::Free | Op::Expr | Op::Locus => None,
        // They need formulas, not values.
        Op::Simplify | Op::Expand | Op::Factor | Op::Derivative | Op::Antiderivative | Op::Solve | Op::Limit | Op::LimitBelow | Op::LimitAbove => None,
        Op::Dot | Op::Cross => {
            let (Value::Vector { at, v: a }, Value::Vector { v: b, .. }) = (v(0)?, v(1)?) else { return None };
            if op == Op::Dot { Some(Value::num(a.dot(*b))) } else { Some(Value::Vector { at: *at, v: a.cross(*b) }) }
        }
        // Only the chosen side has to exist.
        Op::If => {
            let mut i = 0;
            while i + 1 < a.len() {
                match v(i)? {
                    Value::Bool(true) => {
                        i += 1;
                        break;
                    }
                    Value::Bool(false) => i += 2,
                    _ => return None,
                }
            }
            v(i).map(|x| match x {
                // The number of a measured angle, not its arc
                Value::Angle(a) => Value::Num(Num { v: a.v, unit: Unit::Angle, at: None }),
                x => x.clone(),
            })
        }
        Op::AxisX => full(ORIGIN, X),
        Op::AxisY => full(ORIGIN, Y),
        Op::AxisZ => full(ORIGIN, Z),
        Op::PlaneXY => Some(Value::Plane(Plane { p: ORIGIN, n: Z })),

        // Points
        Op::PointOn => pt(place(v(0)?, false, st)?),
        Op::PointIn => pt(place(v(0)?, true, st)?),
        Op::Midpoint => pt(p(0)?.lerp(p(1)?, 0.5)),
        Op::MidpointS => pt(l(0)?.at(0.5)),
        Op::Center => match v(0)? {
            Value::Conic(c) => pt(c.c),
            Value::Sphere { c, .. } => pt(*c),
            Value::Solid(s) => pt(s.center()),
            _ => None,
        },
        Op::Centroid => pt(centroid(g(0)?)?),
        Op::Centroid3 => pt((p(0)? + p(1)? + p(2)?) * (1.0 / 3.0)),
        Op::Circumcenter => pt(circle3(p(0)?, p(1)?, p(2)?)?.c),
        Op::Incenter => pt(incenter(p(0)?, p(1)?, p(2)?)?.0),
        Op::Orthocenter => {
            let (a, b, c) = (p(0)?, p(1)?, p(2)?);
            pt(a + b + c - circle3(a, b, c)?.c * 2.0)
        }
        Op::Intersect if a.iter().any(|v| matches!(v, Value::Function(_))) => study::pick(Op::Meet, a.get(..2)?, n(2)?),
        Op::Root | Op::Extremum | Op::Inflection | Op::AsymptoteF | Op::Meet | Op::TangentF | Op::TangentParF => {
            let (k, a) = a.split_last()?;
            study::pick(op, a, number(k)?)
        }
        Op::TangentAt => study::tangent(&*study::function(v(1)?)?, n(0)?),
        Op::Integral | Op::AreaF => study::area(op, a),
        Op::LowerSum | Op::UpperSum | Op::RectangleSum | Op::TrapezoidalSum => study::sum(op, a),
        Op::Intersect => pt(slot(&intersect(v(0)?, v(1)?), n(2)?)??),
        Op::Vertex => match v(0)? {
            Value::Polygon(q) => pt(slot(q, n(1)?)?),
            Value::Solid(Solid::Poly { verts, .. }) => pt(slot(verts, n(1)?)?),
            _ => None,
        },
        Op::Focus => {
            let (x, y) = c(0)?.foci();
            pt(slot(&[x, y], n(1)?)?)
        }
        Op::VertexC => {
            let c = c(0)?;
            let [(u, a), (v, b)] = half_axes(c);
            let all = match c.kind {
                _ if c.is_circle() => vec![],
                ConicKind::Ellipse => vec![c.c - u * a, c.c + u * a, c.c - v * b, c.c + v * b],
                ConicKind::Hyperbola => vec![c.c - u * a, c.c + u * a],
                ConicKind::Parabola => vec![c.c],
            };
            pt(slot(&all, n(1)?)?)
        }
        Op::ConicAxis => {
            let c = c(0)?;
            let k = if c.kind == ConicKind::Parabola { 1 } else { 2 };
            if c.is_circle() {
                return None;
            }
            full(c.c, slot(&half_axes(c)[..k], n(1)?)?.0)
        }
        Op::Asymptote => {
            let c = c(0)?;
            let d = slot(&[c.u * c.a - c.v * c.b, c.u * c.a + c.v * c.b], n(1)?)?;
            if c.kind == ConicKind::Hyperbola { full(c.c, d) } else { None }
        }
        Op::Directrix => {
            let c = c(0)?;
            let [(u, a), (v, b)] = half_axes(c);
            let all = match c.kind {
                ConicKind::Parabola => vec![-a],
                _ if c.is_circle() => vec![],
                ConicKind::Ellipse => vec![-a * a / ((a - b) * (a + b)).sqrt(), a * a / ((a - b) * (a + b)).sqrt()],
                ConicKind::Hyperbola => vec![-a * a / hypot(a, b), a * a / hypot(a, b)],
            };
            full(c.c + u * slot(&all, n(1)?)?, v)
        }
        Op::Closest => {
            let (x, q) = match (v(0)?, v(1)?) {
                (Value::Point(q), x) | (x, Value::Point(q)) => (x, *q),
                _ => return None,
            };
            match x {
                // The foot of the perpendicular, also outside of a segment, is what
                // "projection" means in a geometry class.
                Value::Line(l) => pt(l.p + l.d * l.param(q)),
                _ => pt(closest(x, q)?),
            }
        }

        // Lines
        Op::Segment => {
            let d = p(1)? - p(0)?;
            Some(Value::Line(Line { p: p(0)?, d, ext: Extent::Segment }))
        }
        Op::Line => full(p(0)?, distinct(p(0)?, p(1)?)?),
        Op::Ray => {
            Some(Value::Line(Line { p: p(0)?, d: distinct(p(0)?, p(1)?)?, ext: Extent::Ray }))
        }
        Op::Vector => Some(Value::Vector { at: p(0)?, v: p(1)? - p(0)? }),
        Op::VectorOf => Some(Value::Vector { at: ORIGIN, v: p(0)? }),
        Op::Parallel => full(p(0)?, l(1)?.d),
        Op::LineDir => match v(1)? {
            Value::Vector { v, .. } => full(p(0)?, *v),
            _ => None,
        },
        Op::Perp => {
            let (q, m) = (p(0)?, l(1)?);
            let foot = m.p + m.d * m.param(q);
            let flat = m.d.z.abs() <= 1e-12 * m.d.len() && (q.z - m.p.z).abs() <= 1e-9 * (1.0 + q.mag());
            if flat || foot.dist(q) <= 1e-9 * (1.0 + q.mag()) {
                // Horizontal stays horizontal, so nothing jumps when the point crosses the line.
                full(q, up_from(m.d).cross(m.d))
            } else {
                full(q, foot - q)
            }
        }
        Op::PerpToPlane => full(p(0)?, f(1)?.n),
        Op::CommonPerp => {
            let (x, y) = (Line { ext: Extent::Line, ..*l(0)? }, Line { ext: Extent::Line, ..*l(1)? });
            if parallel(x.d, y.d) {
                return None;
            }
            let (_, p, q) = distance(&Value::Line(x), &Value::Line(y))?;
            Some(Value::Line(Line { p, d: q - p, ext: Extent::Segment }))
        }
        Op::PerpBisector => {
            let d = distinct(p(0)?, p(1)?)?;
            full(p(0)?.lerp(p(1)?, 0.5), up_from(d).cross(d))
        }
        Op::PerpBisectorS => {
            let l = l(0)?;
            distinct(l.p, l.p + l.d)?;
            full(l.at(0.5), up_from(l.d).cross(l.d))
        }
        Op::Bisector => {
            let (a, b, c) = (p(0)?, p(1)?, p(2)?);
            let (u, w) = ((a - b).unit()?, (c - b).unit()?);
            let k = normal3(b, a, c);
            let d = (u + w).unit().filter(|_| (u + w).len() > 1e-9).unwrap_or(k.cross(u));
            full(b, d)
        }
        Op::Bisector2 => {
            let (x, y) = (l(0)?, l(1)?);
            let (u, w) = (x.d.unit()?, y.d.unit()?);
            let long = |l: &Line| Line { ext: Extent::Line, ..*l };
            let at = line_line(&long(x), &long(y)).map(|(t, _)| x.p + x.d * t);
            match at {
                Some(q) => full(q, slot(&[u + w, u - w], n(2)?)?.unit()?),
                None if parallel(u, w) && n(2)? == 1.0 => {
                    full(x.p.lerp(y.p + y.d * y.param(x.p), 0.5), u)
                }
                None => None,
            }
        }
        Op::Tangent => Some(Value::Line(slot(&tangents(p(0)?, c(1)?)?, n(2)?)?)),
        Op::TangentPar => Some(Value::Line(slot(&tangents_along(l(0)?.d, c(1)?)?, n(2)?)?)),
        Op::TangentCC => Some(Value::Line(slot(&common_tangents(c(0)?, c(1)?), n(2)?)??)),
        Op::Polar => Some(Value::Line(polar(p(0)?, c(1)?)?)),
        Op::Edge => edge(v(0)?, n(1)?),

        // Planes
        Op::Plane3 => Some(Value::Plane(polygon_plane(&[p(0)?, p(1)?, p(2)?])?)),
        Op::PlanePL => {
            let l = l(1)?;
            Some(Value::Plane(polygon_plane(&[p(0)?, l.p, l.p + l.d])?))
        }
        Op::PlaneLL => {
            let (x, y) = (l(0)?, l(1)?);
            let pts = if parallel(x.d, y.d) { [x.p, x.p + x.d, y.p] } else { [x.p, x.p + x.d, x.p + y.d] };
            let pl = polygon_plane(&pts)?;
            // Skew lines have no common plane.
            (pl.contains(y.p) && pl.contains(y.p + y.d)).then_some(Value::Plane(pl))
        }
        Op::PlaneParallel => Some(Value::Plane(Plane { p: p(0)?, n: f(1)?.n })),
        Op::PlaneOf => Some(Value::Plane(f(0)?)),
        Op::PlanePerp => Some(Value::Plane(Plane { p: p(0)?, n: canonical(direction(v(1)?)?) })),
        Op::PlaneMid => {
            let d = distinct(p(0)?, p(1)?)?;
            Some(Value::Plane(Plane { p: p(0)?.lerp(p(1)?, 0.5), n: canonical(d.unit()?) }))
        }
        Op::PlaneMidS => Some(Value::Plane(Plane { p: l(0)?.at(0.5), n: canonical(l(0)?.d.unit()?) })),

        // Circles and conics
        Op::CircleP => {
            let (o, q) = (p(0)?, p(1)?);
            let r = distinct(o, q)?;
            Some(Value::Conic(Conic::circle(o, r.len(), up_from(r))))
        }
        Op::CircleR => (n(1)? > 0.0).then(|| Some(Value::Conic(Conic::circle(p(0)?, n(1)?, Z))))?,
        Op::CircleS => {
            let r = l(1)?.d.len();
            (r > 0.0).then(|| Some(Value::Conic(Conic::circle(p(0)?, r, Z))))?
        }
        Op::Circle3 => Some(Value::Conic(circle3(p(0)?, p(1)?, p(2)?)?)),
        Op::CircleAxis => {
            let (m, q) = (l(0)?, p(1)?);
            let o = m.p + m.d * m.param(q);
            distinct(o, q)?;
            Some(Value::Conic(Conic::circle(o, o.dist(q), canonical(m.d.unit()?))))
        }
        Op::CircleDir => {
            (n(1)? > 0.0).then(|| Some(Value::Conic(Conic::circle(p(0)?, n(1)?, canonical(direction(v(2)?)?)))))?
        }
        Op::Semicircle => {
            let (a, b) = (p(0)?, p(1)?);
            let d = distinct(a, b)?;
            arc(a.lerp(b, 0.5), b, a, up_from(d), false)
        }
        Op::Arc => arc(p(0)?, p(1)?, p(2)?, normal3(p(0)?, p(1)?, p(2)?), false),
        Op::Sector => arc(p(0)?, p(1)?, p(2)?, normal3(p(0)?, p(1)?, p(2)?), true),
        Op::Arc3 => arc3(p(0)?, p(1)?, p(2)?, false),
        Op::Sector3 => arc3(p(0)?, p(1)?, p(2)?, true),
        Op::Incircle => {
            let (o, r) = incenter(p(0)?, p(1)?, p(2)?)?;
            Some(Value::Conic(Conic::circle(o, r, normal3(p(0)?, p(1)?, p(2)?))))
        }
        Op::Excircle => {
            let (o, r) = excircle(p(0)?, p(1)?, p(2)?)?;
            Some(Value::Conic(Conic::circle(o, r, normal3(p(0)?, p(1)?, p(2)?))))
        }
        Op::Ellipse | Op::Hyperbola => {
            let (x, y, q) = (p(0)?, p(1)?, p(2)?);
            let (r, s, e) = (q.dist(x), q.dist(y), x.dist(y) / 2.0);
            let k = normal3(x, y, q);
            let u = match (y - x).unit().filter(|_| e > 1e-12 * (r + s)) {
                Some(u) => u,
                None if op == Op::Ellipse && r > 0.0 => return Some(Value::Conic(Conic::circle(x, r, k))),
                None => return None,
            };
            let hyp = op == Op::Hyperbola;
            let a = if hyp { (r - s).abs() / 2.0 } else { (r + s) / 2.0 };
            let b2 = if hyp { e * e - a * a } else { a * a - e * e };
            if a <= 1e-10 * e || b2 <= 1e-14 * a * a {
                return None;
            }
            let kind = if hyp { ConicKind::Hyperbola } else { ConicKind::Ellipse };
            Some(Value::Conic(Conic { kind, c: x.lerp(y, 0.5), u, v: k.cross(u), a, b: b2.sqrt(), arc: None, sector: false }))
        }
        Op::Parabola => {
            let (x, m) = (p(0)?, l(1)?);
            let q = m.p + m.d * m.param(x);
            let u = distinct(q, x)?;
            let e = u.unit()?;
            let k = canonical(e.cross(m.d).unit()?);
            let a = u.len() / 2.0;
            Some(Value::Conic(Conic { kind: ConicKind::Parabola, c: q.lerp(x, 0.5), u: e, v: k.cross(e), a, b: a, arc: None, sector: false }))
        }
        Op::Conic5 => Some(Value::Conic(conic5(&[p(0)?, p(1)?, p(2)?, p(3)?, p(4)?])?)),

        // Polygons
        Op::Polygon => {
            let q: Vec<V3> = (0..a.len()).map(p).collect::<Option<_>>()?;
            // Collinear corners give a flat but still valid polygon; twisted ones do not.
            let size = q.iter().map(|x| x.dist(q[0])).fold(0.0, f64::max);
            let nw = newell(&q);
            if nw.len() > 1e-9 * size * size {
                polygon_plane(&q)?;
            }
            Some(Value::Polygon(q))
        }
        Op::Polyline => {
            let q: Vec<V3> = (0..a.len()).map(p).collect::<Option<_>>()?;
            Some(Value::Curve { runs: vec![q], closed: false })
        }
        Op::Net => net(s(0)?, n(1)?.clamp(0.0, 1.0)),
        Op::RegPoly => reg_poly(p(0)?, p(1)?, n(2)?, up_from(p(1)? - p(0)?)),
        Op::RegPolyIn => {
            let (pl, d) = (f(3)?, p(1)? - p(0)?);
            (d.dot(pl.n).abs() <= 1e-9 * d.len()).then(|| reg_poly(p(0)?, p(1)?, n(2)?, pl.n))?
        }
        Op::Face => {
            let k = n(1)?;
            (k >= 1.0 && k.fract() == 0.0).then(|| s(0)?.face(k as usize - 1).map(Value::Polygon))?
        }

        // Cuts
        Op::CutPP => Some(Value::Line(plane_plane(&f(0)?, &f(1)?)?)),
        Op::CutPS | Op::SectionSphere => match (v(0)?, v(1)?) {
            (Value::Sphere { c, r }, x) | (x, Value::Sphere { c, r }) => {
                Some(Value::Conic(plane_sphere(&x.plane()?, *c, *r)?))
            }
            _ => None,
        },
        Op::CutSS => match (v(0)?, v(1)?) {
            (Value::Sphere { c, r }, Value::Sphere { c: d, r: q }) => {
                Some(Value::Conic(sphere_sphere(*c, *r, *d, *q)?))
            }
            _ => None,
        },
        Op::Section => match (v(0)?, v(1)?) {
            (Value::Solid(s), x) | (x, Value::Solid(s)) => section(&x.plane()?, s),
            _ => None,
        },

        // Solids
        Op::Prism => prism(g(0)?, p(1)? - g(0)?[0]),
        Op::PrismH => prism(g(0)?, polygon_plane(g(0)?)?.n * n(1)?),
        Op::Pyramid => pyramid(g(0)?, p(1)?),
        Op::PyramidH => pyramid(g(0)?, centroid(g(0)?)? + polygon_plane(g(0)?)?.n * n(1)?),
        Op::Frustum => {
            let inside = |k: f64| (k > 1e-9 && k < 1.0 - 1e-9).then_some(k);
            match v(0)? {
                Value::Point(a) => {
                    // The larger end is the base.
                    let (d, r, q) = (distinct(*a, p(1)?)?, n(2)?, n(3)?);
                    let ((a, d), (r, q)) = if r < q { ((*a + d, -d), (q, r)) } else { ((*a, d), (r, q)) };
                    let base = Conic::circle(a, (q > 0.0).then_some(r)?, canonical(d.unit()?));
                    let cut = 1.0 - q / r;
                    Some(Value::Solid(if cut < 1e-9 { Solid::Cylinder { base, h: d } } else { Solid::Cone { base, apex: a + d * (1.0 / cut), cut: inside(cut)? } }))
                }
                Value::Conic(_) => cone(*c(0)?, p(1)?, inside(n(2)?)?),
                _ => {
                    let (base, apex, k) = (g(0)?, p(1)?, inside(n(2)?)?);
                    tower(base, base.iter().map(|q| q.lerp(apex, k)).collect(), apex - base[0])
                }
            }
        }
        Op::Half => {
            let (k, pl) = if let Value::Solid(k) = v(0)? { (k, f(1)?) } else { (s(1)?, f(0)?) };
            half(k, &pl, slot(&[1.0, -1.0], n(2)?)?)
        }
        Op::Dodeca => regular(DODECA, p(0)?, p(1)?),
        Op::Icosa => regular(ICOSA, p(0)?, p(1)?),
        Op::Cube => {
            let d = distinct(p(0)?, p(1)?)?;
            let up = up_from(d);
            let w = up.cross(d);
            prism(&[p(0)?, p(1)?, p(1)? + w, p(0)? + w], up * d.len())
        }
        Op::Tetra => {
            let d = distinct(p(0)?, p(1)?)?;
            let up = up_from(d);
            let q = p(0)? + d.rotated(up, PI / 3.0);
            let m = (p(0)? + p(1)? + q) * (1.0 / 3.0);
            pyramid(&[p(0)?, p(1)?, q], m + up * (d.len() * (2.0f64 / 3.0).sqrt()))
        }
        Op::Octa => {
            let d = distinct(p(0)?, p(1)?)?;
            let up = up_from(d);
            let w = up.cross(d);
            let q = [p(0)?, p(1)?, p(1)? + w, p(0)? + w];
            let (m, h) = (q[0].lerp(q[2], 0.5), up * (d.len() / 2.0f64.sqrt()));
            let verts = q.into_iter().chain([m + h, m - h]).collect();
            let faces = (0..4u32).flat_map(|i| [vec![i, (i + 1) % 4, 4], vec![(i + 1) % 4, i, 5]]).collect();
            Some(Value::Solid(Solid::Poly { verts, faces }))
        }
        Op::Cone | Op::ConeH | Op::ConeR => {
            let (base, apex) = match op {
                Op::Cone => (*c(0)?, p(1)?),
                Op::ConeH => (*c(0)?, c(0)?.c + canonical(c(0)?.n()) * n(1)?),
                _ => {
                    let d = distinct(p(0)?, p(1)?)?.unit()?;
                    (Conic::circle(p(0)?, (n(2)? > 0.0).then_some(n(2)?)?, canonical(d)), p(1)?)
                }
            };
            cone(base, apex, 1.0)
        }
        Op::Cylinder | Op::CylinderH | Op::CylinderR => {
            let (base, h) = match op {
                Op::Cylinder => (*c(0)?, p(1)? - c(0)?.c),
                Op::CylinderH => (*c(0)?, canonical(c(0)?.n()) * n(1)?),
                _ => {
                    let d = distinct(p(0)?, p(1)?)?;
                    (Conic::circle(p(0)?, (n(2)? > 0.0).then_some(n(2)?)?, canonical(d.unit()?)), d)
                }
            };
            let ok = base.kind == ConicKind::Ellipse && base.arc.is_none() && h.dot(base.n()).abs() > 1e-10 * h.len();
            ok.then_some(Value::Solid(Solid::Cylinder { base, h }))
        }
        Op::SphereP => {
            Some(Value::Sphere { c: p(0)?, r: distinct(p(0)?, p(1)?)?.len() })
        }
        Op::SphereR => (n(1)? > 0.0).then(|| Some(Value::Sphere { c: p(0)?, r: n(1)? }))?,
        Op::Sphere4 => sphere4(p(0)?, p(1)?, p(2)?, p(3)?).map(|(c, r)| Value::Sphere { c, r }),
        Op::Circumsphere => {
            let ring;
            let pts: &[V3] = match s(0)? {
                Solid::Poly { verts, .. } => verts,
                k => {
                    ring = k.rims().iter().flat_map(|c| [0.0, 1.0, 2.0, 3.0, 4.0].map(|t| c.at(t))).chain(k.tip()).collect::<Vec<_>>();
                    &ring
                }
            };
            // Four independent points fix the sphere; the rest must agree.
            let a = pts[0];
            let b = *pts.iter().max_by(|x, y| x.dist(a).total_cmp(&y.dist(a)))?;
            let area = |x: &V3| (b - a).cross(*x - a).len();
            let c = *pts.iter().max_by(|x, y| area(x).total_cmp(&area(y)))?;
            let k = (b - a).cross(c - a);
            let d = *pts.iter().max_by(|x, y| k.dot(**x - a).abs().total_cmp(&k.dot(**y - a).abs()))?;
            let (o, r) = sphere4(a, b, c, d)?;
            pts.iter().all(|q| (q.dist(o) - r).abs() <= 1e-7 * r).then_some(Value::Sphere { c: o, r })
        }
        Op::Insphere => insphere(s(0)?),

        // Measurements
        Op::Distance => {
            let (d, x, y) = match (v(0)?, v(1)?) {
                (Value::Point(p), k @ (Value::Solid(_) | Value::Function(_))) | (k @ (Value::Solid(_) | Value::Function(_)), Value::Point(p)) => {
                    let q = closest(k, *p)?;
                    (p.dist(q), *p, q)
                }
                (a, b) => distance(a, b)?,
            };
            measure(d, Unit::Length, Some(x.lerp(y, 0.5)))
        }
        Op::Length | Op::Perimeter => match v(0)? {
            Value::Line(l) if l.ext == Extent::Segment => measure(l.d.len(), Unit::Length, Some(l.at(0.5))),
            Value::Vector { at, v } => measure(v.len(), Unit::Length, Some(*at + *v * 0.5)),
            Value::Conic(k) => {
                let at = k.arc.map_or(PI / 4.0, |(s, w)| s + w / 2.0);
                measure(k.length()?, Unit::Length, Some(k.at(at)))
            }
            Value::Polygon(q) => {
                let len = (0..q.len()).map(|i| q[i].dist(q[(i + 1) % q.len()])).sum();
                measure(len, Unit::Length, centroid(q).or(q.first().copied()))
            }
            Value::Curve { runs, closed } => {
                let len = runs
                    .iter()
                    .map(|r| {
                        let open: f64 = r.windows(2).map(|w| w[0].dist(w[1])).sum();
                        open + if *closed && r.len() > 1 { r[0].dist(r[r.len() - 1]) } else { 0.0 }
                    })
                    .sum();
                measure(len, Unit::Length, runs.first().and_then(|r| r.get(r.len() / 2)).copied())
            }
            _ => None,
        },
        Op::Area => match v(0)? {
            Value::Polygon(q) => measure(polygon_area(q), Unit::Area, centroid(q).or(q.first().copied())),
            Value::Conic(k) => measure(k.area()?, Unit::Area, Some(k.c)),
            Value::Curve { runs, closed: true } => {
                measure(runs.iter().map(|r| polygon_area(r)).sum(), Unit::Area, centroid(runs.first()?))
            }
            Value::Sphere { c, r } => measure(4.0 * PI * r * r, Unit::Area, Some(*c)),
            Value::Solid(s) => measure(s.area(), Unit::Area, Some(s.center())),
            _ => None,
        },
        Op::Volume => match v(0)? {
            Value::Sphere { c, r } => measure(4.0 / 3.0 * PI * r.powi(3), Unit::Volume, Some(*c)),
            Value::Solid(s) => measure(s.volume(), Unit::Volume, Some(s.center())),
            _ => None,
        },
        Op::Slope => {
            let m = l(0)?;
            let at = if m.ext == Extent::Segment { m.at(0.5) } else { m.p };
            (m.d.x.abs() > 1e-12 * m.d.len() && m.d.z.abs() <= 1e-9 * m.d.len())
                .then(|| measure(m.d.y / m.d.x, Unit::None, Some(at)))?
        }
        Op::Radius => match v(0)? {
            Value::Conic(k) if k.is_circle() => measure(k.a, Unit::Length, Some(k.at(PI / 4.0).lerp(k.c, 0.5))),
            Value::Sphere { c, r } => measure(*r, Unit::Length, Some(*c)),
            _ => None,
        },
        Op::Angle3 => angle(p(1)?, p(0)? - p(1)?, p(2)? - p(1)?),
        Op::Reflex3 => match angle(p(1)?, p(0)? - p(1)?, p(2)? - p(1)?)? {
            Value::Angle(a) => Some(Value::Angle(Angle { v: TAU - a.v, n: -a.n, ..a })),
            _ => None,
        },
        Op::AngleLL => {
            let (x, y) = (l(0)?, l(1)?);
            let tol = 1e-9 * (1.0 + x.p.mag() + x.d.mag());
            if x.ext != Extent::Line && y.ext != Extent::Line {
                // Two sides that share an end point: the angle of the corner.
                for (a, u) in [(x.p, x.d), (x.p + x.d, -x.d)] {
                    for (b, w) in [(y.p, y.d), (y.p + y.d, -y.d)] {
                        if a.dist(b) <= tol {
                            return angle(a, u, w);
                        }
                    }
                }
            }
            let w = if x.d.dot(y.d) < 0.0 { -y.d } else { y.d };
            let (gx, gy) = (Line { ext: Extent::Line, ..*x }, Line { ext: Extent::Line, ..*y });
            let at = distance(&Value::Line(gx), &Value::Line(gy)).map_or(x.p, |(_, p, _)| p);
            angle(at, x.d, w)
        }
        // Vectors have a direction, so this angle can be obtuse. It is drawn at the start of the first.
        Op::AngleVV => match (v(0)?, v(1)?) {
            (Value::Vector { at, v: a }, Value::Vector { v: b, .. }) => angle(*at, *a, *b),
            _ => None,
        },
        Op::AngleLF => {
            let (m, pl) = match (v(0)?, v(1)?) {
                (Value::Line(m), x) | (x, Value::Line(m)) => (*m, x.plane()?),
                _ => return None,
            };
            let at = line_plane(&m, &pl).map_or(pl.foot(m.p), |t| m.p + m.d * t);
            let up = if m.d.dot(pl.n) < 0.0 { -m.d } else { m.d };
            let flat = up - pl.n * up.dot(pl.n);
            let flat = if flat.len() > 1e-9 * up.len() { flat } else { basis(pl.n).0 };
            angle(at, flat, up)
        }
        Op::AngleFF => {
            let (x, y) = (f(0)?, f(1)?);
            match plane_plane(&x, &y) {
                Some(m) => {
                    let near = m.p + m.d * m.param(v(0)?.plane()?.p);
                    let (u, mut w) = (x.n.cross(m.d), y.n.cross(m.d));
                    if u.dot(w) < 0.0 {
                        w = -w;
                    }
                    angle(near, u, w)
                }
                None => angle(x.p, basis(x.n).0, basis(x.n).0),
            }
        }

        // Transformations
        Op::MirrorL => Some(Xf::mirror_line(l(1)?.p, l(1)?.d)?.apply(v(0)?)),
        Op::MirrorP => Some(Xf::mirror_point(p(1)?).apply(v(0)?)),
        Op::MirrorPl => Some(Xf::mirror_plane(&f(1)?).apply(v(0)?)),
        Op::Invert => invert(v(0)?, c(1)?),
        Op::Rotate => Some(Xf::rotate(p(2)?, Z, n(1)?).apply(v(0)?)),
        Op::RotateAxis => {
            let at = match v(2)? {
                Value::Line(l) => l.p,
                Value::Vector { at, .. } => *at,
                _ => return None,
            };
            Some(Xf::rotate(at, direction(v(2)?)?, n(1)?).apply(v(0)?))
        }
        Op::Translate => match v(1)? {
            Value::Vector { v: w, .. } => Some(Xf::translate(*w).apply(v(0)?)),
            _ => None,
        },
        Op::Translate2 => Some(Xf::translate(p(2)? - p(1)?).apply(v(0)?)),
        // It needs the formula, see `table::study`.
        Op::Study => None,
        Op::Dilate => (n(1)? != 0.0).then(|| Some(Xf::dilate(p(2)?, n(1)?).apply(v(0)?)))?,
    }
}

/// Inscribed sphere, if one touches every face.
fn insphere(s: &Solid) -> Option<Value> {
    match s {
        Solid::Poly { faces, .. } => {
            let pl: Vec<Plane> = (0..faces.len())
                .map(|i| {
                    let f = s.face(i)?;
                    Some(Plane { p: f[0], n: newell(&f).unit()? })
                })
                .collect::<Option<_>>()?;
            // Solve n·x + r = n·p for four faces with independent equations.
            for i in 1..pl.len() {
                for j in i + 1..pl.len() {
                    for k in j + 1..pl.len() {
                        let e = |q: &Plane| (q.n - pl[0].n, q.n.dot(q.p) - pl[0].n.dot(pl[0].p));
                        let ((a, x), (b, y), (c, z)) = (e(&pl[i]), e(&pl[j]), e(&pl[k]));
                        let det = a.dot(b.cross(c));
                        if det.abs() < 1e-6 {
                            continue;
                        }
                        let o = (b.cross(c) * x + c.cross(a) * y + a.cross(b) * z) * (1.0 / det);
                        let r = -pl[0].dist(o);
                        let ok = r > 0.0 && pl.iter().all(|q| (q.dist(o) + r).abs() <= 1e-7 * (r + o.mag()));
                        return ok.then_some(Value::Sphere { c: o, r });
                    }
                }
            }
            None
        }
        Solid::Cone { base, apex, cut } => {
            let h = (*apex - base.c).len();
            if !base.is_circle() || !parallel(*apex - base.c, base.n()) {
                return None;
            }
            if *cut < 1.0 {
                // It has to be just as high as the sphere: h² = 4 r q.
                let (r, q, h) = (base.a, base.a * (1.0 - cut), h * cut);
                return ((h * h - 4.0 * r * q).abs() <= 1e-9 * r * r).then(|| Value::Sphere { c: base.c.lerp(*apex, 0.5 * cut), r: 0.5 * h });
            }
            let r = base.a * h / (base.a + hypot(base.a, h));
            Some(Value::Sphere { c: base.c + (*apex - base.c) * (r / h), r })
        }
        Solid::Cylinder { base, h } => (base.is_circle()
            && parallel(*h, base.n())
            && (h.len() - 2.0 * base.a).abs() <= 1e-9 * base.a)
            .then(|| Value::Sphere { c: base.c + *h * 0.5, r: base.a }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_op_has_a_command() {
        for &op in ALL_OPS {
            if !matches!(op, Op::Free | Op::Expr) {
                assert!(!cmd_name(op, &[]).is_empty(), "{op:?}");
            }
        }
    }

    #[test]
    fn garbage_never_panics() {
        let vals = [
            Value::Undef,
            Value::num(0.0),
            Value::num(-3.5),
            Value::num(f64::MAX),
            Value::Point(ORIGIN),
            Value::Point(v3(1.0, 2.0, 3.0)),
            Value::Line(Line { p: ORIGIN, d: ORIGIN, ext: Extent::Segment }),
            Value::Line(Line { p: ORIGIN, d: Z, ext: Extent::Line }),
            Value::Polygon(vec![ORIGIN; 3]),
            Value::Polygon(vec![ORIGIN, X, Y]),
            Value::Conic(Conic::circle(ORIGIN, 1.0, Z)),
            Value::Sphere { c: X, r: 1.0 },
            Value::Plane(Plane { p: X, n: X }),
            prism(&[ORIGIN, X, Y], Z).unwrap(),
            Value::Curve { runs: vec![], closed: true },
        ];
        for &op in ALL_OPS {
            for a in &vals {
                for b in &vals {
                    for c in &vals {
                        assert!(eval(op, &[a.clone(), b.clone(), c.clone()], [0.3, 0.2, 0.1]).is_finite());
                    }
                }
                eval(op, std::slice::from_ref(a), [0.0; 3]);
            }
            eval(op, &[], [0.0; 3]);
        }
    }
}
