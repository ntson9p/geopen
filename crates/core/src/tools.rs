//! Construction tools. A tool is a list of forms: what has to be clicked and which
//! commands are run then. `$1` is the first click, `%1` the first object made.

use crate::ops::Ty;

pub struct Form {
    pub args: &'static [Ty],
    pub make: &'static [&'static str],
    /// Uses areas or solids and is offered in the spatial view only
    pub space: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Move, select, navigate
    Move,
    Point,
    /// Collects the picks of one of the forms
    Form,
    /// Corner after corner until the first one is clicked again
    Polygon,
    /// Corner after corner until the last one is clicked again
    Polyline,
    /// Collects objects to compare in the selection
    Relation,
    /// A polygon (or its corners) first, then the rest of the form
    OnPolygon,
    Text,
    Hide,
    Label,
    Delete,
    CopyStyle,
}

pub struct Tool {
    pub id: &'static str,
    pub mode: Mode,
    pub forms: &'static [Form],
    /// Suggested answer when a number is asked for
    pub default: &'static str,
    /// New points of this pick (from 0) are placed above the one before
    pub lift: Option<usize>,
    /// Picks existing objects only
    pub pick_only: bool,
}

macro_rules! tools {
    ($($id:literal $mode:ident $(= $def:literal)? $(^ $lift:literal)? $(! $only:ident)? {
        $($([$space:ident])? ($($t:ident),*) => $($make:literal)+;)*
    })*) => {
        &[$(Tool {
            id: $id,
            mode: Mode::$mode,
            forms: &[$(Form { args: &[$(Ty::$t),*], make: &[$($make),+], space: tools!(@b $($space)?) }),*],
            default: tools!(@s $($def)?),
            lift: tools!(@o $($lift)?),
            pick_only: tools!(@b $($only)?),
        }),*]
    };
    (@b) => { false };
    (@b $x:ident) => { true };
    (@s) => { "" };
    (@s $x:literal) => { $x };
    (@o) => { None };
    (@o $x:literal) => { Some($x) };
}

pub static TOOLS: &[Tool] = tools! {
    "move" Move {}
    "point" Point {}
    "intersect" Form !yes { (Path, Path) => "Intersect($1, $2)"; }
    "midpoint" Form {
        (P, P) => "Midpoint($1, $2)";
        (S) => "Midpoint($1)";
        (C) => "Center($1)";
        [space] (Sphere) => "Center($1)";
    }

    "segment" Form { (P, P) => "Segment($1, $2)"; }
    "segmentLength" Form = "3" { (P, N) => "Point(Circle($1, $2))" "Segment($1, %1)"; }
    "line" Form { (P, P) => "Line($1, $2)"; }
    "ray" Form { (P, P) => "Ray($1, $2)"; }
    "vector" Form { (P, P) => "Vector($1, $2)"; }
    "vectorFrom" Form { (P, V) => "Translate($1, $2)" "Vector($1, %1)"; }

    "perpendicular" Form {
        (P, L) => "PerpendicularLine($1, $2)";
        [space] (P, F) => "PerpendicularLine($1, $2)";
    }
    "parallel" Form { (P, L) => "ParallelLine($1, $2)"; }
    "perpBisector" Form { (P, P) => "PerpendicularBisector($1, $2)"; (S) => "PerpendicularBisector($1)"; }
    "angleBisector" Form { (P, P, P) => "AngleBisector($1, $2, $3)"; (L, L) => "AngleBisector($1, $2)"; }
    "tangent" Form { (P, C) => "Tangent($1, $2)"; (L, C) => "Tangent($1, $2)"; (C, C) => "Tangent($1, $2)"; (P, Fn) => "Tangent($1, $2)"; (L, Fn) => "Tangent($1, $2)"; }
    "polar" Form { (P, C) => "Polar($1, $2)"; }
    "commonPerp" Form !yes { (L, L) => "PerpendicularLine($1, $2)"; }
    "locus" Form !yes { (P, P) => "Locus($1, $2)"; }

    "polygon" Polygon {}
    "polyline" Polyline {}
    "attach" Form !yes { (P, Path) => "Point($2)"; }
    "relation" Relation {}
    "net" Form !yes { [space] (Solid) => "1" "Net($1, %1)"; }
    "regularPolygon" Form = "5" { (P, P, N) => "Polygon($1, $2, $3)"; }

    "circle" Form { (P, P) => "Circle($1, $2)"; }
    "circleRadius" Form = "2" { (P, N) => "Circle($1, $2)"; }
    "compass" Form {
        (S, P) => "Circle($2, $1)";
        (P, P, P) => "Circle($3, Distance($1, $2))";
        (C, P) => "Circle($2, Radius($1))";
    }
    "circle3" Form { (P, P, P) => "Circle($1, $2, $3)"; }
    "semicircle" Form { (P, P) => "Semicircle($1, $2)"; }
    "arc" Form { (P, P, P) => "Arc($1, $2, $3)"; }
    "arc3" Form { (P, P, P) => "CircumcircularArc($1, $2, $3)"; }
    "sector" Form { (P, P, P) => "Sector($1, $2, $3)"; }
    "sector3" Form { (P, P, P) => "CircumcircularSector($1, $2, $3)"; }
    "incircle" Form { (P, P, P) => "Incircle($1, $2, $3)"; }
    "excircle" Form { (P, P, P) => "Excircle($1, $2, $3)"; }
    "circleAxis" Form { (L, P) => "Circle($1, $2)"; }
    "circleDirection" Form = "2" { (P, L, N) => "Circle($1, $3, $2)"; [space] (P, F, N) => "Circle($1, $3, $2)"; }

    "ellipse" Form { (P, P, P) => "Ellipse($1, $2, $3)"; }
    "hyperbola" Form { (P, P, P) => "Hyperbola($1, $2, $3)"; }
    "parabola" Form { (P, L) => "Parabola($1, $2)"; }
    "conic5" Form { (P, P, P, P, P) => "Conic($1, $2, $3, $4, $5)"; }

    "angle" Form {
        (P, P, P) => "Angle($1, $2, $3)";
        (L, L) => "Angle($1, $2)";
        [space] (L, F) => "Angle($1, $2)";
        [space] (F, F) => "Angle($1, $2)";
    }
    "angleSize" Form = "45°" { (P, P, N) => "Rotate($1, $3, $2)" "Angle($1, $2, %1)"; }
    "distance" Form {
        (S) => "Length($1)";
        (C) => "Length($1)";
        (P, P) => "Distance($1, $2)";
        (P, L) => "Distance($1, $2)";
        (L, L) => "Distance($1, $2)";
        (P, Fn) => "Distance($1, $2)";
        // From a face the distance is measured at right angles, not from its nearest side.
        [space] (P, G) => "Distance($1, Plane($2))";
        [space] (P, F) => "Distance($1, $2)";
        [space] (L, Pl) => "Distance($1, $2)";
        [space] (L, F) => "Distance($1, Plane($2))";
        [space] (Pl, Pl) => "Distance($1, $2)";
        [space] (F, F) => "Distance(Plane($1), Plane($2))";
    }
    "area" Form !yes {
        (G) => "Area($1)";
        (C) => "Area($1)";
        [space] (Solid) => "Area($1)";
        [space] (Sphere) => "Area($1)";
    }
    "volume" Form !yes { [space] (Solid) => "Volume($1)"; [space] (Sphere) => "Volume($1)"; }
    "slope" Form !yes { (L) => "Slope($1)"; }

    "reflectLine" Form { (X, L) => "Reflect($1, $2)"; }
    "reflectPoint" Form { (X, P) => "Reflect($1, $2)"; }
    "reflectCircle" Form { (X, C) => "Reflect($1, $2)"; }
    "reflectPlane" Form { [space] (X, Pl) => "Reflect($1, $2)"; }
    "rotate" Form = "45°" { (X, P, N) => "Rotate($1, $3, $2)"; }
    "rotateAxis" Form = "45°" { (X, L, N) => "Rotate($1, $3, $2)"; }
    "translate" Form { (X, V) => "Translate($1, $2)"; (X, P, P) => "Translate($1, $2, $3)"; }
    "dilate" Form = "2" { (X, P, N) => "Dilate($1, $3, $2)"; }

    "plane" Form {
        (P, P, P) => "Plane($1, $2, $3)";
        [space] (P, L) => "Plane($1, $2)";
        [space] (L, L) => "Plane($1, $2)";
        [space] (F) => "Plane($1)";
    }
    "planePerpendicular" Form { (P, L) => "PerpendicularPlane($1, $2)"; (P, V) => "PerpendicularPlane($1, $2)"; }
    "planeParallel" Form { [space] (P, F) => "Plane($1, $2)"; }
    "planeBisector" Form { (P, P) => "PlaneBisector($1, $2)"; (S) => "PlaneBisector($1)"; }

    "pyramid" OnPolygon ^1 { [space] (G, P) => "Pyramid($1, $2)"; }
    "prism" OnPolygon ^1 { [space] (G, P) => "Prism($1, $2)"; }
    "pyramidHeight" Form = "4" { [space] (G, N) => "Pyramid($1, $2)"; [space] (C, N) => "Cone($1, $2)"; }
    "prismHeight" Form = "4" { [space] (G, N) => "Prism($1, $2)"; [space] (C, N) => "Cylinder($1, $2)"; }
    "cone" Form = "2" ^1 { (P, P, N) => "Cone($1, $2, $3)"; }
    "cylinder" Form = "2" ^1 { (P, P, N) => "Cylinder($1, $2, $3)"; }
    "tetrahedron" Form { (P, P) => "Tetrahedron($1, $2)"; }
    "cube" Form { (P, P) => "Cube($1, $2)"; }
    "octahedron" Form { (P, P) => "Octahedron($1, $2)"; }
    "dodecahedron" Form { (P, P) => "Dodecahedron($1, $2)"; }
    "icosahedron" Form { (P, P) => "Icosahedron($1, $2)"; }
    "frustum" Form = "0.5" ^1 { [space] (G, P, N) => "Frustum($1, $2, $3)"; [space] (C, P, N) => "Frustum($1, $2, $3)"; }
    "cut" Form !yes { [space] (Solid, F) => "Cut($1, $2)"; }
    "sphere" Form { (P, P) => "Sphere($1, $2)"; }
    "sphereRadius" Form = "2" { (P, N) => "Sphere($1, $2)"; }
    "circumsphere" Form !yes { [space] (Solid) => "Circumsphere($1)"; }
    "insphere" Form !yes { [space] (Solid) => "Insphere($1)"; }
    "section" Form !yes {
        [space] (F, Solid) => "Section($1, $2)";
        [space] (F, Sphere) => "Section($1, $2)";
        [space] (Pl, Pl) => "Intersect($1, $2)";
        [space] (Sphere, Sphere) => "Intersect($1, $2)";
    }

    "derivative" Form !yes { (Fx) => "$1'(x)"; }
    "root" Form !yes { (Fx) => "Root($1)"; }
    "extremum" Form !yes { (Fx) => "Extremum($1)"; }
    "inflection" Form !yes { (Fx) => "InflectionPoint($1)"; }
    "asymptote" Form !yes { (Fx) => "Asymptote($1)"; }
    "study" Form !yes { (Fx) => "Study($1)"; }
    // The points are the limits. New ones move on the x-axis.
    "integral" Form { (Fx, P, P) => "Integral($1, x($2), x($3))"; }
    "areaBetween" Form !yes { (Fx, Fx) => "Area($1, $2)"; }
    "lowerSum" Form = "8" { (Fx, P, P, N) => "LowerSum($1, x($2), x($3), $4)"; }
    "upperSum" Form = "8" { (Fx, P, P, N) => "UpperSum($1, x($2), x($3), $4)"; }

    "text" Text {}
    "hide" Hide {}
    "label" Label {}
    "delete" Delete {}
    "copyStyle" CopyStyle {}
};

/// Do the points of this tool stand for numbers on the x-axis?
pub fn is_on_axis(id: &str) -> bool {
    matches!(id, "integral" | "lowerSum" | "upperSum")
}

pub fn find_tool(id: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.id == id)
}
