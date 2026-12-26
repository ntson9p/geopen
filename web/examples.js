// Drawings of gallery.html: [view, commands, looks and places, English title and text, Vietnamese title and text].
// A caption is given in both languages.
const quiet = { label: "none" };
const helper = { color: "#8a94a6", width: 1.5, dash: 1, label: "none" };
const red = "#d33a2c", blue = "#2563c9", green = "#1f8a4c", orange = "#d97706", violet = "#7c3aed";

// All corners of the drawing of the regular solids
const corners = [..."ABCDEFGHIJKLMNOPQRSTUVWXYZ", ..."ABCDEFGHIJKLMN"].map((c, i) => (i < 26 ? c : c + "_1")).join();

export default [
  ["2d", `
A = (-3, -1.5)
B = (4, -1.5)
C = (2, 3.5)
t = Polygon(A, B, C)
O = Circumcenter(A, B, C)
H = Orthocenter(A, B, C)
G = Centroid(A, B, C)
c = Circle(O, A)
g = Line(O, H)
"HG : GO = {Distance(H, G) / Distance(G, O)}"
circle = true
medians = false
altitudes = false
m1 = Segment(A, Midpoint(B, C))
m2 = Segment(B, Midpoint(C, A))
m3 = Segment(C, Midpoint(A, B))
h1 = Line(A, H)
h2 = Line(B, H)
h3 = Line(C, H)`,
    {
      t: { color: blue, fill: 0.08 }, c: { ...helper, when: "circle" }, g: { color: red, width: 3, label: "none" }, "O,H,G": { color: red }, text1: { at: [-4.6, 3.6] },
      "m1,m2,m3": { ...helper, color: green, when: "medians" }, "h1,h2,h3": { ...helper, color: violet, when: "altitudes" },
      circle: { caption: ["Circumcircle", "Đường tròn ngoại tiếp"] }, medians: { caption: ["Medians", "Trung tuyến"] }, altitudes: { caption: ["Altitudes", "Đường cao"] },
    },
    "The Euler line", "The centre of the circumcircle, the centre of gravity and the common point of the altitudes lie on one line, whatever the triangle. Drag a corner.",
    "Đường thẳng Euler", "Tâm đường tròn ngoại tiếp, trọng tâm và trực tâm luôn thẳng hàng. Hãy kéo một đỉnh của tam giác."],

  ["2d", `
A = (-3, -2)
B = (4, -2)
C = (-1, 3.5)
t = Polygon(A, B, C)
D = Midpoint(B, C)
E = Midpoint(C, A)
F = Midpoint(A, B)
H = Orthocenter(A, B, C)
P = Projection(A, Line(B, C))
Q = Projection(B, Line(C, A))
R = Projection(C, Line(A, B))
U = Midpoint(A, H)
V = Midpoint(B, H)
W = Midpoint(C, H)
a = Segment(A, P)
b = Segment(B, Q)
h = Segment(C, R)
c = Circle(D, E, F)`,
    { t: { color: blue, fill: 0.08 }, "a,b,h": helper, c: { color: red, width: 3, label: "none" }, "D,E,F": { color: green }, "P,Q,R": { color: orange }, "U,V,W": { color: violet } },
    "Nine points, one circle", "Midpoints of the sides, feet of the altitudes and midpoints between the corners and H: all nine lie on one circle.",
    "Đường tròn chín điểm", "Trung điểm các cạnh, chân các đường cao và trung điểm các đoạn nối trực tâm với đỉnh cùng nằm trên một đường tròn."],

  ["2d", `
A = (-1.5, 0)
B = (2.5, 0)
k = Semicircle(A, B)
C = Point(k)
t = Polygon(A, B, C)
c = Polygon(B, A, 4)
a = Polygon(C, B, 4)
b = Polygon(A, C, 4)
w = Angle(B, C, A)
"{Area(a)} + {Area(b)} = {Area(c)}"`,
    { k: helper, t: { color: "#444444", fill: 0.15, label: "none" }, a: { color: green, label: "value" }, b: { color: blue, label: "value" }, c: { color: red, label: "value" }, w: quiet, text1: { at: [-5.2, 4.6] } },
    "Pythagoras", "The squares over the short sides together are as large as the square over the long one. Drag C along the half circle.",
    "Định lý Pythagoras", "Tổng diện tích hai hình vuông trên hai cạnh góc vuông bằng diện tích hình vuông trên cạnh huyền. Hãy kéo điểm C."],

  ["2d", `
O = (0, 0)
A = (-2.4, -1.8)
c = Circle(O, A)
B = (2.4, -1.8)
P = Point(c)
s = Segment(P, A)
u = Segment(P, B)
r = Segment(O, A)
v = Segment(O, B)
w = Angle(A, P, B)
z1 = Angle(A, O, B)`,
    { c: quiet, "s,u": { color: red, label: "none" }, "r,v": { color: blue, label: "none" }, w: { color: red, label: "value" }, z1: { color: blue, label: "value" }, B: { fixed: true } },
    "Angles over a chord", "The angle at the centre is twice the angle on the circle. Drag P: its angle stays the same.",
    "Góc nội tiếp và góc ở tâm", "Góc ở tâm gấp đôi góc nội tiếp cùng chắn một cung. Kéo điểm P: số đo góc không đổi."],

  ["2d", `
F = (-1.5, 0)
c = Circle(F, 4)
G = (1.2, 0.6)
P = Point(c)
s = Segment(P, G)
r = Segment(F, P)
m = PerpendicularBisector(P, G)
M = Intersect(m, Line(F, P))
e1 = Locus(M, P)`,
    { c: { color: "#8a94a6", label: "none" }, "s,r": helper, m: { color: orange, label: "none", trace: true }, e1: { color: red, width: 4, label: "none" }, M: { color: red } },
    "Folding an ellipse", "Fold a paper circle so that P meets G. The folds touch an ellipse. Drag P around the circle and watch the traces.",
    "Gấp giấy thành elip", "Gấp hình tròn sao cho P trùng với G: các nếp gấp luôn tiếp xúc với một elip. Hãy kéo P quanh đường tròn."],

  ["2d", `
r = 2
g = Segment((0, 0), (4 pi, 0))
M = (r, 1)
c = Circle(M, 1)
P = (r - sin(r), 1 - cos(r))
s = Segment(M, P)
k = Locus(P, r)`,
    { r: { range: [0, 12.56, 0.02] }, g: { color: "#444444", label: "none" }, c: { color: blue, fill: 0.08, label: "none" }, s: { color: blue, label: "none" }, k: { color: red, width: 3, label: "none" }, M: quiet },
    "A point on a rolling wheel", "Move or play the slider r: the point P draws a cycloid.",
    "Đường xicloit", "Kéo hoặc chạy thanh trượt r: điểm P vẽ nên đường xicloit."],

  ["2d", `
m = 1
f(x) = (x^2 + m x + 1) / (x - 1)
Asymptote(f)
Extremum(f)`,
    { "A,B": { color: red }, "g,h": helper, m: { range: [-5, 5, 0.1] } },
    "A rational function", "Its asymptotes and extrema follow the slider. At m = −2 the pole is gone, and a single point is missing.",
    "Hàm số phân thức", "Tiệm cận và cực trị thay đổi theo thanh trượt. Khi m = −2, tiệm cận đứng biến mất và đồ thị chỉ khuyết một điểm."],

  ["2d", `
m = 1
f(x) = x^3/3 - m x
Extremum(f)
Study(f)`,
    { "A,B": { color: red }, m: { range: [-3, 4, 0.5] } },
    "Table of variation", "The whole study of a function in one command. In the editor, the table stands in the list and follows the slider: for m ≤ 0 there are no extrema.",
    "Bảng biến thiên", "Khảo sát hàm số chỉ bằng một lệnh. Trong trình soạn thảo, bảng biến thiên nằm trong danh sách và thay đổi theo thanh trượt: khi m ≤ 0, hàm số không có cực trị."],

  ["2d", `
f(x) = x^3/6 - 1.5x
P = Point(f)
t = Tangent(P, f)
g(x) = f'(x)
Q = (x(P), g(x(P)))
s = Segment(P, Q)
"slope {Slope(t)}"`,
    { P: { at: [-2.4, 0], color: red }, t: { color: orange, label: "none" }, Q: { color: green }, g: { color: green }, s: helper, text1: { at: [-9.8, 4] } },
    "Tangent and derivative", "The slope of the tangent at P is the height of Q. Drag P, and Q runs along the graph of the derivative.",
    "Tiếp tuyến và đạo hàm", "Hệ số góc của tiếp tuyến tại P chính là tung độ của Q. Hãy kéo P, điểm Q sẽ chạy trên đồ thị của đạo hàm."],

  ["2d", `
n = 6
f(x) = 2 + sin(x)
u = UpperSum(f, 0, 6, n)
l = LowerSum(f, 0, 6, n)
i = Integral(f, 0, 6)
"{l} ≤ {i} ≤ {u}"`,
    { n: { range: [1, 60, 1] }, u: { color: red, fill: 0.12, label: "none" }, l: { color: green, fill: 0.25, label: "none" }, i: { fill: 0, width: 0.5, label: "none" }, text1: { at: [1, 3.8] } },
    "From bars to the integral", "The bars below the graph are too small, those above it too large. With more bars, both come closer to the integral.",
    "Từ hình chữ nhật đến tích phân", "Các hình chữ nhật nằm dưới đồ thị cho tổng nhỏ hơn, nằm trên cho tổng lớn hơn. Càng nhiều hình, hai tổng càng gần tích phân."],

  ["2d", `
a = 1
f(x) = 4 - x^2
g(x) = a x
Intersect(f, g)
s = Area(f, g)`,
    { a: { range: [-3, 3, 0.1] }, "A,B": { color: red, label: "none" } },
    "Area between two graphs", "Turn the line with the slider. For which slope is the area smallest?",
    "Diện tích giữa hai đồ thị", "Hãy xoay đường thẳng bằng thanh trượt. Với hệ số góc nào thì diện tích nhỏ nhất?"],

  ["3d", `
A = (-2, -2, 0)
B = (2, -2, 0)
q = Cube(A, B)
P = Point(Edge(q, 2))
Q = Point(Edge(q, 5))
R = Point(Edge(q, 11))
p = Plane(P, Q, R)
s = Section(p, q)`,
    { q: { fill: 0.06 }, p: { fill: 0.06, label: "none" }, s: { color: red, fill: 0.35, label: "none" }, "P,Q,R": { color: red } },
    "Cutting a cube", "Three points on the edges decide the cut. It can have three, four, five or six corners.",
    "Thiết diện của hình lập phương", "Ba điểm trên các cạnh xác định thiết diện. Thiết diện có thể là tam giác, tứ giác, ngũ giác hoặc lục giác."],

  ["3d", `
A = (-2, -2, 0)
B = (2, -2, 0)
b = Polygon(A, B, 4, xOyPlane)
O = Centroid(b)
S = O + (0, 0, 4.5)
k = Pyramid(b, S)
h = Segment(S, O)
M = Midpoint(A, B)
d = Segment(S, M)
r = Segment(O, M)
w = Angle(S, M, O)`,
    { b: { visible: false }, k: { fill: 0.08 }, "h,r": { ...helper, color: red }, d: { color: orange, label: "none" }, w: { color: orange, label: "value" } },
    "Square pyramid", "Hidden edges are dashed, exactly where they are hidden. Turn the body. The angle lies between a side face and the base.",
    "Hình chóp tứ giác đều", "Nét khuất được vẽ đứt chính xác tại chỗ bị che. Hãy xoay hình. Góc đánh dấu là góc giữa mặt bên và mặt đáy."],

  ["3d", `
A = (-1.5, -1.5, 0)
B = (1.5, -1.5, 0)
q = Cube(A, B)
r = 0.6
n = Net(q, r)`,
    { q: { ...helper, fill: 0 }, n: { color: green, fill: 0.25, label: "none" }, r: { range: [0, 1, 0.01] } },
    "Unfolding a cube", "Move the slider r to open the cube until its net lies flat.",
    "Trải hình lập phương", "Kéo thanh trượt r để mở hình lập phương thành hình trải phẳng."],

  ["3d", `
A = (-2, -1.5, 0)
B = (2.5, -1, 0)
C = (0, 2.5, 0)
D = (0.3, 0, 3.4)
k = Pyramid(Polygon(A, B, C), D)
b = Circumsphere(k)
i = Insphere(k)
M = Center(b)`,
    { k: { fill: 0.08 }, b: { color: blue, fill: 0.08, label: "none" }, i: { color: red, fill: 0.35, label: "none" }, M: { color: blue, label: "none" } },
    "Two spheres of a tetrahedron", "One goes through all corners, the other touches all faces. Drag the corners.",
    "Hai mặt cầu của tứ diện", "Một mặt cầu đi qua bốn đỉnh, một mặt cầu tiếp xúc với bốn mặt. Hãy kéo các đỉnh."],

  ["3d", `
r = 35°
S = (0, 0, 4)
k = Cone((0, 0, 0), S, 2.4)
p = Plane((0, 0, 1.6), (0, 1, 1.6), (cos(r), 0, 1.6 + sin(r)))
s = Section(p, k)`,
    { r: { range: [0, Math.PI / 2 * 0.98, Math.PI / 180] }, k: { fill: 0.08 }, p: { fill: 0.06, label: "none" }, s: { color: red, width: 4, label: "none" }, S: quiet },
    "Cutting a cone", "Tilt the plane with the slider: circle, ellipse, parabola, hyperbola.",
    "Các đường cônic", "Nghiêng mặt phẳng bằng thanh trượt: đường tròn, elip, parabol rồi hypebol."],

  ["3d", `
A = (-2, -2, 0)
B = (2, -2, 0)
q = Cube(A, B)
a = Edge(q, 1)
g = Line(D, F)
s = PerpendicularLine(Line(A, B), g)
"d = {Length(s)}"`,
    { q: { fill: 0.05 }, text1: { at: [2, -2.4, 5] }, a: { color: blue, width: 4, label: "none" }, g: { color: blue, label: "none" }, s: { color: red, width: 4, label: "none" } },
    "Distance of two lines in space", "The common perpendicular is the shortest way from one line to the other.",
    "Khoảng cách giữa hai đường thẳng chéo nhau", "Đoạn vuông góc chung là đường ngắn nhất nối hai đường thẳng chéo nhau."],

  ["3d", `
A = (1.6, -2.6, 0)
B = (2.6, 2.4, 0)
C = (-2.8, 1.2, 0)
S = (0.2, 0, 4.6)
t = Polygon(A, B, C)
k = Pyramid(t, S)
a = Segment(S, A)
b = Segment(S, B)
c = Segment(S, C)
M = Point(a)
N = Point(b)
P = Point(c)
d = Cut(k, Plane(M, N, P))
"SM/SA · SN/SB · SP/SC = {Distance(S, M) / Distance(S, A) * Distance(S, N) / Distance(S, B) * Distance(S, P) / Distance(S, C)}"
"V(SMNP) : V(SABC) = {Volume(d_1) / Volume(k)}"`,
    { t: { fill: 0, label: "none" }, "a,b,c": quiet, M: { at: [0.9, -1.3, 2.3] }, N: { at: [1.64, 1.44, 1.84] }, P: { at: [-1, 0.48, 2.76] }, text1: { at: [1.6, -2.6, -2] }, text2: { at: [1.6, -2.6, -2.8] }, "d_1,d_2": { fill: 0.35, label: "none" }, "M,N,P": { color: red } },
    "A plane divides a pyramid", "The ratio of the volumes is the product of the three ratios on the edges. Drag M, N and P.",
    "Tỉ số thể tích", "Tỉ số thể tích hai khối chóp bằng tích ba tỉ số trên các cạnh bên. Hãy kéo M, N và P."],

  ["3d", `
a = Tetrahedron((3, -4.6, 0), (3, -1.8, 0))
b = Cube((4, -0.6, 0), (4, 1.4, 0))
c = Octahedron((4, 3, 0), (4, 4.9, 0))
d = Dodecahedron((-4, -3, 0), (-4, -1.8, 0))
f = Icosahedron((-4, 2, 0), (-4, 3.8, 0))`,
    { a: { color: red }, b: { color: blue }, c: { color: green }, d: { color: orange }, f: { color: violet }, "a,b,c,d,f": { fill: 1, label: "none" }, [corners]: { visible: false } },
    "The five regular solids", "Corners plus faces is always two more than edges. There are no other regular solids. Turn them around.",
    "Năm khối đa diện đều", "Số đỉnh trừ số cạnh cộng số mặt luôn bằng hai. Chỉ có đúng năm loại khối đa diện đều. Hãy xoay hình."],
];
