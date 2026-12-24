/**
 * Icons as drawings in a 24 × 24 box, drawn for this project.
 * Parts are separated by `|`: `s` line, `d` dashed line, `f` tinted area, `a` accent line,
 * `p` dots `x,y`, `t` text at `x,y,text`.
 */
const I: Record<string, string> = {
  move: "f6 3 6 19 10 15 13 21 16 20 13 14 19 14z|s6 3 6 19 10 15 13 21 16 20 13 14 19 14z",
  point: "p10,15|t15,11,A",
  intersect: "s4 19 20 5|s4 6 20 18|p12.2,12",
  midpoint: "s4 18 20 6|p12,12|s3 17 5 19|s19 5 21 7",
  segment: "s5 18 19 6|p5,18 19,6",
  segmentLength: "s4 16 20 16|p4,16 20,16|t12,9,a",
  line: "s2 20 22 4|p7,16 17,8",
  ray: "s5 17 22 5|p5,17 14,10.6",
  vector: "s5 18 18 7|s12 7 18 7 17 13|p5,18",
  vectorFrom: "d4 12 13 4|s8 20 19 10|s13 10 19 10 18 16|p8,20",
  perpendicular: "s3 17 21 17|a12 4 12 21|p12,8|s12 13 16 13 16 17",
  parallel: "s3 19 19 7|a6 21 22 9|p13,15.7",
  perpBisector: "s4 17 20 17|a12 3 12 21|p4,17 20,17|s7 15 7 19|s17 15 17 19",
  angleBisector: "s4 19 20 19|s4 19 16 5|a4 19 21 11",
  tangent: "s M14 13a5 5 0 1 0 .1 0z|a3 6 21 12.4|p3,6",
  polar: "s M13 7a6 6 0 1 0 .1 0z|a10 3 10 21|p3,12",
  commonPerp: "s3 5 21 8|s3 19 21 16|a12 6.5 12 17.5|p12,6.5 12,17.5",
  locus: "a M4 15C5 5 10 5 12 12s7 7 8-3|p12,12",
  polygon: "f5 19 3 9 12 4 21 10 18 19z|s5 19 3 9 12 4 21 10 18 19z|p5,19 3,9 12,4 21,10 18,19",
  polyline: "s4 18 8 7 14 15 20 5|p4,18 8,7 14,15 20,5",
  attach: "s3 19 21 13|p12,5|a12 8 12 13|a9.500 11 12 13.500 14.500 11",
  relation: "s3 17 9 5|s15 19 21 7|a9 11 15 11|a9 14.500 15 14.500",
  net: "f9 2 15 2 15 8 21 8 21 14 15 14 15 22 9 22 9 14 3 14 3 8 9 8z|s9 2 15 2 15 8 21 8 21 14 15 14 15 22 9 22 9 14 3 14 3 8 9 8z|d9 8 15 8 15 14 9 14z",
  regularPolygon: "f8 20 4 12 8 4 16 4 20 12 16 20z|s8 20 4 12 8 4 16 4 20 12 16 20z|p8,20 16,20",
  circle: "s M12 4a8 8 0 1 0 .1 0z|p12,12 17.7,6.3",
  circleRadius: "s M12 4a8 8 0 1 0 .1 0z|p12,12|a12 12 20 12|t15,10,r",
  compass: "s12 3 6 20|s12 3 17 17|p6,20 12,3|a M12 21q5 0 8-5",
  circle3: "s M12 4a8 8 0 1 0 .1 0z|p5,8 19,8 12,20",
  incircle: "s3 20 21 20 9 3z|a M10.6 10.2a4.9 4.9 0 1 0 .1 0z",
  semicircle: "a M4 16a8 8 0 0 1 16 0|p4,16 20,16",
  arc: "a M20 15A14 14 0 0 0 9 4|p5,18 20,15 9,4",
  arc3: "a M4 17A9 9 0 1 1 20 17|p4,17 12,4.2 20,17",
  sector: "f M5 19 20 15A14 14 0 0 0 9 5z|s M5 19 20 15A14 14 0 0 0 9 5z|p5,19",
  sector3: "f M12 13 4 17A9 9 0 1 1 20 17z|s M12 13 4 17A9 9 0 1 1 20 17z|p4,17 12,4.2 20,17",
  ellipse: "s M12 6c5.5 0 10 2.7 10 6s-4.5 6-10 6S2 15.3 2 12s4.500-6 10-6z|p7,12 17,12",
  hyperbola: "s M3 4q8 8 0 16|s M21 4q-8 8 0 16|p3.5,12 20.5,12",
  parabola: "s M4 4q8 24 16 0|d3 20 21 20|p12,10",
  conic5: "s M12 6c5.500 0 10 2.700 10 6s-4.500 6-10 6S2 15.300 2 12s4.500-6 10-6z|p4,8.8 12,6 20,8.800 18,16.800 6,16.800",
  angle: "s20 19 4 19 15 5|a M12 19a8 8 0 0 0-3-6.300",
  angleSize: "s20 19 4 19 15 5|a M12 19a8 8 0 0 0-3-6.300|t18,13,α",
  distance: "s4 14 20 14|s4 10 4 18|s20 10 20 18|t12,8,cm",
  area: "f4 19 8 6 21 9 18 19z|s4 19 8 6 21 9 18 19z|a7 17 13 8|a12 18 18 9",
  volume: "f7 8 14 5 21 8 21 17 14 21 7 17z|s7 8 14 5 21 8 21 17 14 21 7 17z|s7 8 14 11 21 8|s14 11 14 21|a3 8 3 17|a1.500 8 4.500 8|a1.500 17 4.500 17",
  slope: "s3 19 18 6|a18 6 18 19 3 19|s15 19 15 16 18 16",
  reflectLine: "a12 3 12 21|f3 17 9 6 9 17z|s3 17 9 6 9 17z|d21 17 15 6 15 17z",
  reflectPoint: "f3 11 3 4 10 4z|s3 11 3 4 10 4z|d21 13 21 20 14 20z|p12,12",
  reflectCircle: "a M12 4a8 8 0 1 0 .1 0z|p15,12 21,5|d12 14 21 5",
  reflectPlane: "f2 15 8 10 22 10 16 15z|a2 15 8 10 22 10 16 15z|p12,4 12,21|d12 4 12 21",
  rotate: "p6,18|s6 18 20 18|d6 18 16 8|a M18 15A12 12 0 0 0 15 9|a18 10 14.500 8.500 13.500 12",
  rotateAxis: "a12 2 12 22|s M5 13c0 5 14 5 14 0s-4-4-5-4|s17 6 14 9 17 11",
  translate: "p5,18 15,18|a6 11 16 11|a13 8 16 11 13 14|d5 18 15 18",
  dilate: "p3,20|s7 17 7 13 11 13z|s13 11 13 4 20 4z|d3 20 20 4",
  plane: "f2 17 8 7 22 7 16 17z|s2 17 8 7 22 7 16 17z|p7,14 11,9 16,12",
  planePerpendicular: "f2 17 8 9 22 9 16 17z|s2 17 8 9 22 9 16 17z|a12 2 12 13|d12 13 12 22|p12,13",
  planeParallel: "f2 11 8 5 22 5 16 11z|s2 11 8 5 22 5 16 11z|d2 20 8 14 22 14 16 20z|p12,8",
  planeBisector: "f2 15 8 9 22 9 16 15z|s2 15 8 9 22 9 16 15z|p12,4 12,20|d12 4 12 20",
  pyramid: "f3 17 12 3 21 15 12 21z|s3 17 12 3 21 15 12 21z|s12 3 12 21|d3 17 21 15",
  prism: "f4 7 4 18 13 21 20 16 20 5 12 3z|s4 7 13 10 20 5 12 3z|s4 7 4 18 13 21 20 16 20 5|s13 10 13 21",
  pyramidHeight: "f3 18 11 8 19 16 11 21z|s3 18 11 8 19 16 11 21z|s11 8 11 21|a21 12 21 3|a19 5.500 21 3 23 5.500",
  prismHeight: "f3 12 3 19 10 21 17 18 17 11z|s3 12 10 14 17 11|s3 12 3 19 10 21 17 18 17 11 10 9z|a21 13 21 3|a19 5.500 21 3 23 5.500",
  cone: "f3 17 12 3 21 17q-9 7-18 0z|s M3 17 12 3 21 17|s M3 17c0 5 18 5 18 0|d M3 17c0-4 18-4 18 0",
  cylinder: "f5 6v12c0 4 14 4 14 0V6z|s M5 6c0-4 14-4 14 0s-14 4-14 0v12c0 4 14 4 14 0V6",
  tetrahedron: "f3 18 11 3 21 15 13 21z|s3 18 11 3 21 15 13 21z|s11 3 13 21|d3 18 21 15",
  cube: "f4 8 12 5 20 8 20 17 12 21 4 17z|s4 8 12 5 20 8 20 17 12 21 4 17z|s4 8 12 11 20 8|s12 11 12 21",
  octahedron: "f12 2 21 12 12 22 3 12z|s12 2 21 12 12 22 3 12z|s3 12 14 15 21 12|s12 2 14 15 12 22",
  sphere: "f M12 3a9 9 0 1 0 .1 0z|s M12 3a9 9 0 1 0 .1 0z|s M3 12c0 4 18 4 18 0|p12,12 18.300,5.700",
  sphereRadius: "f M12 3a9 9 0 1 0 .1 0z|s M12 3a9 9 0 1 0 .1 0z|a12 12 21 12|p12,12|t15.5,10,r",
  circumsphere: "s M12 3a9 9 0 1 0 .1 0z|a5 17 12 3 19 17z|d5 17 12 14 19 17",
  insphere: "s2 20 12 3 22 20z|a M12 9.500a5 5 0 1 0 .1 0z",
  circleAxis: "a12 2 12 22|s M4 12c0-5 16-5 16 0s-16 5-16 0z|p19,14.200",
  circleDirection: "s M4 15c0-5 16-5 16 0s-16 5-16 0z|p12,15|a12 15 12 3|a9.500 6 12 3 14.500 6",
  section: "s4 18 12 3 20 18z|f2 14 9 10 22 11 15 16z|a2 14 9 10 22 11 15 16z",
  slider: "s3 9 21 9|p8,9|s3 16 21 16|p16,16",
  checkbox: "f4 4 20 4 20 20 4 20z|s4 4 20 4 20 20 4 20z|a7 12 11 16 17 8",
  text: "t12,13,ABC",
  label: "p6,17|t14,10,A",
  hide: "s M2 12q10-13 20 0q-10 13-20 0z|p12,12|a4 20 20 4",
  copyStyle: "f13 3 21 11 17 15 9 7z|s13 3 21 11 17 15 9 7z|s M11 9 4 16q-2 4 0 4t4 0l7-7",
  delete: "s4 7 20 7|s9 7 9 4 15 4 15 7|s6 7 7 20 17 20 18 7|s10 11 10 16|s14 11 14 16",
  // Interface
  undo: "s9 5 4 10 9 15|s M4 10h10a5 5 0 0 1 0 10h-3",
  redo: "s15 5 20 10 15 15|s M20 10H10a5 5 0 0 0 0 10h3",
  menu: "s4 7 20 7|s4 12 20 12|s4 17 20 17",
  list: "p5,6 5,12 5,18|s10 6 20 6|s10 12 20 12|s10 18 20 18",
  style: "s M12 3a9 9 0 1 0 0 18c2 0 2-2 1-3s0-3 2-3h3a3 3 0 0 0 3-3c0-5-4-9-9-9z|p7.500,12 9.500,7.500 14.500,7.500",
  plus: "s12 5 12 19|s5 12 19 12",
  minus: "s5 12 19 12",
  home: "s4 11 12 4 20 11|s6 10 6 20 18 20 18 10",
  fit: "s4 9 4 4 9 4|s15 4 20 4 20 9|s20 15 20 20 15 20|s9 20 4 20 4 15|p12,12",
  axes: "s4 20 21 20|s4 20 4 3|s18 17 21 20 18 23|s1 6 4 3 7 6",
  grid: "s4 4 20 4 20 20 4 20z|s4 12 20 12|s12 4 12 20",
  flat: "s4 20 21 20|s4 20 4 3|f8 16 12 8 18 16z|s8 16 12 8 18 16z",
  space: "f4 8 12 5 20 8 20 17 12 21 4 17z|s4 8 12 5 20 8 20 17 12 21 4 17z|s4 8 12 11 20 8|s12 11 12 21",
  split: "s3 5 21 5 21 19 3 19z|s12 5 12 19",
  perspective: "s3 7 9 9 9 16 3 20z|s9 9 21 9 21 16 9 16|s3 7 17 6 21 9",
  views: "s12 3 12 12|s12 12 4 17|s12 12 20 17|p12,3 4,17 20,17",
  close: "s6 6 18 18|s18 6 6 18",
  play: "f8 5 19 12 8 19z|s8 5 19 12 8 19z",
  pause: "s8 5 8 19|s16 5 16 19",
  stepFirst: "s6 5 6 19|s18 5 10 12 18 19",
  stepBack: "s15 5 8 12 15 19",
  stepOn: "s9 5 16 12 9 19",
  stepLast: "s18 5 18 19|s6 5 14 12 6 19",
  more: "p12,5 12,12 12,19",
  check: "s5 13 10 18 19 7",
};

const NS = "http://www.w3.org/2000/svg";

export function icon(name: string): SVGSVGElement {
  const svg = document.createElementNS(NS, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const add = (tag: string, cls: string, attrs: Record<string, string>) => {
    const e = document.createElementNS(NS, tag);
    e.setAttribute("class", cls);
    for (const k in attrs) e.setAttribute(k, attrs[k]!);
    svg.append(e);
    return e;
  };
  for (const part of (I[name] ?? "").split("|")) {
    const body = part.slice(1).trim();
    switch (part[0]) {
      case "p":
        for (const q of body.split(" ")) {
          const [x, y] = q.split(",") as [string, string];
          add("circle", "p", { cx: x, cy: y, r: "2.1" });
        }
        break;
      case "t": {
        const [x, y, t] = body.split(",") as [string, string, string];
        add("text", "t", { x, y, "text-anchor": "middle", "font-size": t === "r" ? "9" : t.length > 2 ? "8.5" : "11" }).textContent = t;
        break;
      }
      case undefined:
        break;
      default:
        add("path", part[0]!, { d: /^M/.test(body) ? body : "M" + body });
    }
  }
  return svg;
}

export const ICONS = Object.keys(I);
