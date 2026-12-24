/** Toolbars. Every entry is a tool of the kernel except `slider`, which opens a form. */
export type Group = { id: string; tools: string[] };

export const FLAT: Group[] = [
  { id: "move", tools: ["move"] },
  { id: "point", tools: ["point", "intersect", "midpoint"] },
  { id: "line", tools: ["segment", "line", "ray", "vector", "segmentLength", "vectorFrom"] },
  { id: "construct", tools: ["perpendicular", "parallel", "perpBisector", "angleBisector", "tangent", "polar", "locus"] },
  { id: "polygon", tools: ["polygon", "regularPolygon"] },
  { id: "circle", tools: ["circle", "circleRadius", "circle3", "compass", "incircle", "semicircle", "arc", "arc3", "sector", "sector3"] },
  { id: "conic", tools: ["ellipse", "hyperbola", "parabola", "conic5"] },
  { id: "measure", tools: ["angle", "angleSize", "distance", "area", "slope"] },
  { id: "transform", tools: ["reflectLine", "reflectPoint", "rotate", "translate", "dilate", "reflectCircle"] },
  { id: "more", tools: ["slider", "text", "label", "hide", "copyStyle", "delete"] },
];

export const SPACE: Group[] = [
  { id: "move", tools: ["move"] },
  { id: "point", tools: ["point", "intersect", "midpoint"] },
  { id: "line", tools: ["segment", "line", "ray", "vector", "vectorFrom"] },
  { id: "construct", tools: ["perpendicular", "parallel", "commonPerp", "angleBisector", "tangent", "locus"] },
  { id: "polygon", tools: ["polygon", "regularPolygon"] },
  { id: "solid", tools: ["pyramid", "prism", "cube", "tetrahedron", "octahedron", "pyramidHeight", "prismHeight"] },
  { id: "round", tools: ["cone", "cylinder", "sphere", "sphereRadius", "circumsphere", "insphere"] },
  { id: "plane", tools: ["plane", "planePerpendicular", "planeParallel", "planeBisector", "section"] },
  { id: "circle", tools: ["circle", "circle3", "circleAxis", "circleDirection", "arc3", "sector3", "ellipse", "hyperbola", "parabola"] },
  { id: "measure", tools: ["angle", "distance", "area", "volume"] },
  { id: "transform", tools: ["reflectPlane", "reflectLine", "reflectPoint", "rotateAxis", "translate", "dilate"] },
  { id: "more", tools: ["slider", "text", "label", "hide", "copyStyle", "delete"] },
];
