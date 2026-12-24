//! Drag benchmark: the same construction is built here, in `kernel.mjs`, in JSXGraph
//! and in GeoGebra. One free point A is shared by every cell, so dragging A recomputes
//! 5 objects per cell (the midpoint does not depend on A and must be skipped).
use wasm_bindgen::prelude::*;

type Id = u32;

#[derive(Clone, Copy)]
enum Def {
    Free,
    Line(Id, Id),
    Midpoint(Id, Id),
    Perpendicular(Id, Id),
    CircleThrough(Id, Id),
    LineCircle(Id, Id, f64),
    LineLine(Id, Id),
}

#[derive(Clone, Copy)]
enum Val {
    Undefined,
    Point(f64, f64),
    Line(f64, f64, f64), // ax + by + c = 0
    Circle(f64, f64, f64),
}
use Val::*;

struct Node {
    def: Def,
    val: Val,
}

/// Nodes are stored in creation order, which is already a topological order.
#[wasm_bindgen]
pub struct Construction {
    nodes: Vec<Node>,
    children: Vec<Vec<Id>>,
    dirty: Vec<bool>,
}

fn line_circle(l: Val, c: Val, sign: f64) -> Val {
    let (Line(a, b, c0), Circle(x, y, r)) = (l, c) else { return Undefined };
    let n2 = a * a + b * b;
    let d = (a * x + b * y + c0) / n2;
    let h2 = r * r / n2 - d * d;
    if h2.is_nan() || h2 < 0.0 {
        return Undefined;
    }
    let h = sign * h2.sqrt();
    Point(x - a * d - b * h, y - b * d + a * h)
}

impl Construction {
    fn add(&mut self, def: Def, val: Val) -> Id {
        let id = self.nodes.len() as Id;
        match def {
            Def::Free => {}
            Def::Line(a, b)
            | Def::Midpoint(a, b)
            | Def::Perpendicular(a, b)
            | Def::CircleThrough(a, b)
            | Def::LineCircle(a, b, _)
            | Def::LineLine(a, b) => {
                self.children[a as usize].push(id);
                self.children[b as usize].push(id);
            }
        }
        self.nodes.push(Node { def, val });
        self.children.push(vec![]);
        self.dirty.push(false);
        self.eval(id as usize);
        id
    }

    fn eval(&mut self, i: usize) {
        let v = |id: Id| self.nodes[id as usize].val;
        let out = match self.nodes[i].def {
            Def::Free => return,
            Def::Line(a, b) => match (v(a), v(b)) {
                (Point(x1, y1), Point(x2, y2)) => Line(y1 - y2, x2 - x1, x1 * y2 - x2 * y1),
                _ => Undefined,
            },
            Def::Midpoint(a, b) => match (v(a), v(b)) {
                (Point(x1, y1), Point(x2, y2)) => Point((x1 + x2) / 2.0, (y1 + y2) / 2.0),
                _ => Undefined,
            },
            Def::Perpendicular(p, l) => match (v(p), v(l)) {
                (Point(x, y), Line(a, b, _)) => Line(-b, a, b * x - a * y),
                _ => Undefined,
            },
            Def::CircleThrough(c, p) => match (v(c), v(p)) {
                (Point(x, y), Point(px, py)) => Circle(x, y, (px - x).hypot(py - y)),
                _ => Undefined,
            },
            Def::LineCircle(l, c, s) => line_circle(v(l), v(c), s),
            Def::LineLine(p, q) => match (v(p), v(q)) {
                (Line(a1, b1, c1), Line(a2, b2, c2)) => {
                    let w = a1 * b2 - a2 * b1;
                    if w == 0.0 {
                        Undefined
                    } else {
                        Point((b1 * c2 - b2 * c1) / w, (c1 * a2 - c2 * a1) / w)
                    }
                }
                _ => Undefined,
            },
        };
        self.nodes[i].val = out;
    }
}

#[wasm_bindgen]
impl Construction {
    #[wasm_bindgen(constructor)]
    pub fn new(cells: u32) -> Construction {
        let mut k = Construction { nodes: vec![], children: vec![], dirty: vec![] };
        let a = k.add(Def::Free, Point(0.0, 0.0));
        for i in 0..cells {
            let t = i as f64 * 0.7;
            let b = k.add(Def::Free, Point(3.0 + t.cos(), 1.0 + t.sin()));
            let c = k.add(Def::Free, Point(1.0 + t.sin(), 4.0 + t.cos()));
            let l = k.add(Def::Line(a, b), Undefined);
            let m = k.add(Def::Midpoint(b, c), Undefined);
            let p = k.add(Def::Perpendicular(m, l), Undefined);
            let o = k.add(Def::CircleThrough(a, b), Undefined);
            k.add(Def::LineCircle(l, o, 1.0), Undefined);
            k.add(Def::LineLine(p, l), Undefined);
        }
        k
    }

    /// Moves A and recomputes only what depends on it. Returns the number of recomputed nodes.
    pub fn drag(&mut self, x: f64, y: f64) -> u32 {
        self.nodes[0].val = Point(x, y);
        self.dirty[0] = true;
        let mut n = 0;
        for i in 0..self.nodes.len() {
            if !std::mem::take(&mut self.dirty[i]) {
                continue;
            }
            if i > 0 {
                self.eval(i);
                n += 1;
            }
            for j in 0..self.children[i].len() {
                let c = self.children[i][j] as usize;
                self.dirty[c] = true;
            }
        }
        n
    }

    /// Checksum over all points, to prove that all implementations agree.
    pub fn checksum(&self) -> f64 {
        self.nodes.iter().map(|n| if let Point(x, y) = n.val { x + y } else { 0.0 }).sum()
    }
}
