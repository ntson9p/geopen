/** Toolbars. Every entry is a tool of the kernel except these, which open a form. */
export const FORMS = ["function", "table", "slider", "checkbox"];
export type Group = { id: string; tools: string[] };

export const FLAT: Group[] = [
  { id: "move", tools: ["move"] },
  { id: "point", tools: ["point", "intersect", "midpoint", "attach"] },
  { id: "line", tools: ["segment", "line", "ray", "vector", "segmentLength", "vectorFrom"] },
  { id: "construct", tools: ["perpendicular", "parallel", "perpBisector", "angleBisector", "tangent", "polar", "locus"] },
  { id: "polygon", tools: ["polygon", "regularPolygon", "polyline"] },
  { id: "circle", tools: ["circle", "circleRadius", "circle3", "compass", "incircle", "excircle", "semicircle", "arc", "arc3", "sector", "sector3"] },
  { id: "conic", tools: ["ellipse", "hyperbola", "parabola", "conic5"] },
  { id: "function", tools: ["function", "derivative", "root", "extremum", "inflection", "asymptote", "study", "integral", "areaBetween", "lowerSum", "upperSum", "table"] },
  { id: "measure", tools: ["angle", "angleSize", "distance", "area", "slope", "relation"] },
  { id: "transform", tools: ["reflectLine", "reflectPoint", "rotate", "translate", "dilate", "reflectCircle"] },
  { id: "more", tools: ["slider", "checkbox", "text", "label", "hide", "copyStyle", "delete"] },
];

export const SPACE: Group[] = [
  { id: "move", tools: ["move"] },
  { id: "point", tools: ["point", "intersect", "midpoint", "attach"] },
  { id: "line", tools: ["segment", "line", "ray", "vector", "vectorFrom"] },
  { id: "construct", tools: ["perpendicular", "parallel", "commonPerp", "angleBisector", "tangent", "locus"] },
  { id: "polygon", tools: ["polygon", "regularPolygon", "polyline"] },
  { id: "solid", tools: ["pyramid", "prism", "cube", "tetrahedron", "octahedron", "dodecahedron", "icosahedron", "pyramidHeight", "prismHeight", "frustum", "net"] },
  { id: "round", tools: ["cone", "cylinder", "sphere", "sphereRadius", "circumsphere", "insphere"] },
  { id: "plane", tools: ["plane", "planePerpendicular", "planeParallel", "planeBisector", "section", "cut"] },
  { id: "circle", tools: ["circle", "circle3", "circleAxis", "circleDirection", "arc3", "sector3", "ellipse", "hyperbola", "parabola"] },
  { id: "measure", tools: ["angle", "distance", "area", "volume", "relation"] },
  { id: "transform", tools: ["reflectPlane", "reflectLine", "reflectPoint", "rotateAxis", "translate", "dilate"] },
  { id: "more", tools: ["slider", "checkbox", "text", "label", "hide", "copyStyle", "delete"] },
];

export const TOOLBARS = { "2d": FLAT, "3d": SPACE };

/** Toolbar of a page: tools separated by blanks, groups by `|`. */
export function parseTools(s: string): Group[] {
  const known = new Set([...FLAT, ...SPACE].flatMap((g) => g.tools));
  return s.split("|").flatMap((part) => {
    const tools = part.split(/[\s,]+/).filter((t) => known.has(t));
    const home = [...FLAT, ...SPACE].find((g) => g.tools.includes(tools[0]!));
    return tools.length ? [{ id: home!.id, tools }] : [];
  }).map((g, i) => ({ ...g, id: `${g.id}-${i}` }));
}
