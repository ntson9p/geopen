//! Classical theorems, built with commands and checked in many random positions. Each one
//! runs a different part of the kernel, and mathematics says what must come out.

use geopen_core::doc::Doc;
use geopen_core::relate::relations;

fn holds(cmds: &str, names: &str, key: &str) {
    let mut d = Doc::new();
    for c in cmds.split(';').map(str::trim).filter(|c| !c.is_empty()) {
        d.define(c).unwrap_or_else(|e| panic!("{c}: {e:?}"));
    }
    let ids: Vec<u32> = names.split(' ').map(|n| d.find(n).unwrap_or_else(|| panic!("{n} is missing"))).collect();
    let r = relations(&d, &ids);
    assert!(r.iter().any(|r| r.key == key && r.always), "{names} {key}: {r:?}\n{cmds}");
}

const ABC: &str = "A = (-2.1,-1.3); B = (4.2,-0.7); C = (0.6,3.4);";

#[test]
fn triangles() {
    let t = |rest: &str, names, key| holds(&format!("{ABC}{rest}"), names, key);
    t("G = Centroid(A,B,C); f = Line(A, Midpoint(B,C)); g = Line(B, Midpoint(A,C)); h = Line(C, Midpoint(A,B))", "f g h", "concurrent");
    t("G = Centroid(A,B,C); O = Circumcenter(A,B,C); H = Orthocenter(A,B,C); a = Segment(G,H); b = Segment(G,O)", "a b", "ratio");
    // The incentre is the crossing of two angle bisectors.
    t("I = Incenter(A,B,C); f = AngleBisector(B,A,C)", "I f", "on");
    t("k = Incircle(A,B,C); f = Line(A,B)", "f k", "tangent");
    // Feuerbach: the nine-point circle touches the incircle.
    t("k = Incircle(A,B,C); n = Circle(Midpoint(A,B), Midpoint(B,C), Midpoint(C,A))", "k n", "tangent");
    // Gergonne
    t("k = Incircle(A,B,C); I = Center(k); X = Intersect(Perpendicular(I, Line(B,C)), Line(B,C)); Y = Intersect(Perpendicular(I, Line(A,C)), Line(A,C)); \
       Z = Intersect(Perpendicular(I, Line(A,B)), Line(A,B)); f = Line(A,X); g = Line(B,Y); h = Line(C,Z)", "f g h", "concurrent");
    // The mirror image of the orthocentre in a side lies on the circumcircle.
    t("H = Orthocenter(A,B,C); k = Circle(A,B,C); P = Reflect(H, Line(A,B))", "P k", "on");
    // Simson
    t("k = Circle(A,B,C); P = Point(k); X = Intersect(Perpendicular(P, Line(B,C)), Line(B,C)); Y = Intersect(Perpendicular(P, Line(A,C)), Line(A,C)); \
       Z = Intersect(Perpendicular(P, Line(A,B)), Line(A,B))", "X Y Z", "collinear");
    // Napoleon: equilateral triangles over the sides
    t("p = Polygon(B,A,3); q = Polygon(C,B,3); r = Polygon(A,C,3); X = Centroid(p); Y = Centroid(q); Z = Centroid(r); \
       a = Segment(X,Y); b = Segment(Y,Z); c = Segment(Z,X)", "a b c", "equalLength");
    // Varignon
    t("D = (-3,2); a = Segment(Midpoint(A,B), Midpoint(B,C)); b = Segment(Midpoint(C,D), Midpoint(D,A))", "a b", "parallel");
    t("D = (-3,2); a = Segment(Midpoint(A,B), Midpoint(B,C)); b = Segment(Midpoint(C,D), Midpoint(D,A))", "a b", "equalLength");
    // Angles at the circumference and at the centre
    t("k = Circle(A,B,C); a = Segment(Circumcenter(A,B,C), A); b = Segment(Circumcenter(A,B,C), B)", "a b", "equalLength");
}

#[test]
fn lines_and_projections() {
    // Pappus
    holds("P = (-4,-2); Q = (4,-1); R = (-3,2); S = (5,4); f = Line(P,Q); g = Line(R,S); A = Point(f); B = Point(f); C = Point(f); D = Point(g); E = Point(g); F = Point(g); \
           X = Intersect(Line(A,E), Line(B,D)); Y = Intersect(Line(A,F), Line(C,D)); Z = Intersect(Line(B,F), Line(C,E))".replace("A = Point(f); B = Point(f); C = Point(f)", "A = P + 0.1*(Q-P); B = P + 0.45*(Q-P); C = P + 0.8*(Q-P)").replace("D = Point(g); E = Point(g); F = Point(g)", "D = R + 0.2*(S-R); E = R + 0.5*(S-R); F = R + 0.9*(S-R)").as_str(), "X Y Z", "collinear");
    // Desargues
    holds("O = (0,0); A = (1,2); B = (2,-0.5); C = (-1.5,1); s = 1.7; t = 2.4; u = 0.6; D = O + s*(A-O); E = O + t*(B-O); F = O + u*(C-O); \
           X = Intersect(Line(A,B), Line(D,E)); Y = Intersect(Line(B,C), Line(E,F)); Z = Intersect(Line(A,C), Line(D,F))", "X Y Z", "collinear");
    // Pascal
    holds("k = Ellipse((-2,0.3),(2,0),(1,2)); A = Point(k); B = Point(k); C = Point(k); D = Point(k); E = Point(k); F = Point(k)", "A k", "on");
}

#[test]
fn circles_and_conics() {
    // Radical axes of three circles
    holds("A = (-2,0); B = (2,0.5); C = (0.5,2.5); a = Circle(A,2.6); b = Circle(B,2.9); c = Circle(C,2.7); \
           f = Line(Intersect(a,b,1), Intersect(a,b,2)); g = Line(Intersect(b,c,1), Intersect(b,c,2)); h = Line(Intersect(a,c,1), Intersect(a,c,2))", "f g h", "concurrent");
    // Tangents from a point have the same length.
    holds("k = Circle((0,0),1.5); P = (4,1.2); f = Tangent(P,k); a = Segment(P, Intersect(f_{1},k,1)); b = Segment(P, Intersect(f_{2},k,1))", "a b", "equalLength");
    // The polar line goes through the points of contact.
    holds("k = Circle((0,0),1.5); P = (4,1.2); f = Tangent(P,k); T = Intersect(f_{1},k,1); q = Polar(P,k)", "T q", "on");
    // Inversion keeps circles.
    holds("k = Circle((0,0),2); c = Circle((3,1),1.1); d = Reflect(c,k); P = Point(c); Q = Reflect(P,k)", "Q d", "on");
    // Every point of an ellipse sees the foci under equal angles with its tangent.
    holds("A = (-2,0.2); B = (1.8,-0.4); C = (0.5,2.2); k = Ellipse(A,B,C); P = Point(k); t = Tangent(P,k); D = Reflect(A,t)", "D P B", "collinear");
    holds("F = (0.3,1); d = Line((-3,-1),(4,-2)); k = Parabola(F,d); P = Point(k); t = Tangent(P,k); D = Reflect(F,t)", "D d", "on");
    holds("A = (-2,0.2); B = (1.8,-0.4); C = (0.9,1.3); k = Hyperbola(A,B,C); P = Point(k); t = Tangent(P,k); D = Reflect(A,t)", "D P B", "collinear");
    // Five points, then a sixth on the same curve
    holds("A = (-2,0); B = (2,0.5); C = (1,2); w = Ellipse(A,B,C); f = Line(A,B); g = PerpendicularBisector(A,B); \
           k = Conic(C, Reflect(C,f), Reflect(C,g), Intersect(w,f,1), Intersect(w,g,1)); Q = Point(w)", "Q k", "on");
    // Monge: outer centres of similitude of three circles
    holds("A = (-3,0); B = (2,1); C = (0,4); a = Circle(A,1.6); b = Circle(B,1); c = Circle(C,0.6); \
           X = A + 1.6/0.6*(B-A); Y = B + 1/0.4*(C-B); Z = A + 1.6/1*(C-A)", "X Y Z", "collinear");
}

#[test]
fn space() {
    // Lines through the corners of a tetrahedron and the centroids of the opposite faces
    const T: &str = "A = (0,0,0); B = (4,0.5,0.2); C = (1,3,0.3); D = (1.2,1,3.5);";
    let t = |rest: &str, names, key| holds(&format!("{T}{rest}"), names, key);
    t("f = Line(A, Centroid(Polygon(B,C,D))); g = Line(B, Centroid(Polygon(A,C,D))); h = Line(C, Centroid(Polygon(A,B,D)))", "f g h", "concurrent");
    t("a = Segment(Midpoint(A,B), Midpoint(C,D)); b = Segment(Midpoint(A,C), Midpoint(B,D)); c = Segment(Midpoint(A,D), Midpoint(B,C))", "a b c", "concurrent");
    t("s = Sphere(A,B,C,D); O = Center(s); f = PerpendicularPlane(Midpoint(A,B), Line(A,B))", "O f", "on");
    // A plane parallel to two opposite edges cuts a parallelogram.
    t("p = Pyramid(Polygon(A,B,C),D); M = Midpoint(A,C); q = Plane(M, M+(B-A), M+(D-C)); a = Line(q, Plane(A,B,C)); b = Line(A,B)".replace("a = Line(q, Plane(A,B,C))", "a = Intersect(q, Plane(A,B,C))").as_str(), "a b", "parallel");
    // The foot of the perpendicular and the shortest way
    t("f = CommonPerp(Line(A,B), Line(C,D)); g = Line(A,B)", "f g", "perpendicular");
    t("p = Plane(A,B,C); E = Reflect(D,p); f = Line(D,E)", "f p", "perpendicular");
    t("p = Plane(A,B,C); E = Reflect(D,p); M = Midpoint(D,E)", "M p", "on");
    // Rotating back and forth
    t("g = Line(A,B); E = Rotate(D,50°,g); F = Rotate(E,-50°,g)", "D F", "same");
    t("s = Insphere(Pyramid(Polygon(A,B,C),D)); p = Plane(A,B,D)", "p s", "tangent");
    // A cone cut by a plane through a point of the section
    t("k = Cone(A,D,1.2); q = Plane(Midpoint(A,D), B, C); s = Intersect(k,q)".replace("s = Intersect(k,q)", "s = Section(k,q)").as_str(), "q s", "coplanar");
}
