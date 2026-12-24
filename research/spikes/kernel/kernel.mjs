// Idiomatic JavaScript version of src/lib.rs: same graph, same formulas.
const U = null;
const EV = {
  line: (A, B) => A && B && { a: A.y - B.y, b: B.x - A.x, c: A.x * B.y - B.x * A.y },
  mid: (A, B) => A && B && { x: (A.x + B.x) / 2, y: (A.y + B.y) / 2 },
  perp: (P, l) => P && l && { a: -l.b, b: l.a, c: l.b * P.x - l.a * P.y },
  circle: (C, P) => C && P && { x: C.x, y: C.y, r: Math.hypot(P.x - C.x, P.y - C.y) },
  lc: (l, c) => {
    if (!l || !c) return U;
    const n2 = l.a * l.a + l.b * l.b, d = (l.a * c.x + l.b * c.y + l.c) / n2;
    const h2 = (c.r * c.r) / n2 - d * d;
    if (!(h2 >= 0)) return U;
    const h = Math.sqrt(h2);
    return { x: c.x - l.a * d - l.b * h, y: c.y - l.b * d + l.a * h };
  },
  ll: (p, q) => {
    if (!p || !q) return U;
    const w = p.a * q.b - q.a * p.b;
    return w === 0 ? U : { x: (p.b * q.c - q.b * p.c) / w, y: (p.c * q.a - q.c * p.a) / w };
  },
};
export class Construction {
  constructor(cells) {
    this.nodes = [];
    const free = (x, y) => this.add(null, null, null, { x, y });
    const A = free(0, 0);
    for (let i = 0; i < cells; i++) {
      const t = i * 0.7;
      const B = free(3 + Math.cos(t), 1 + Math.sin(t)), C = free(1 + Math.sin(t), 4 + Math.cos(t));
      const l = this.add('line', A, B), m = this.add('mid', B, C), p = this.add('perp', m, l);
      const o = this.add('circle', A, B);
      this.add('lc', l, o); this.add('ll', p, l);
    }
  }
  add(kind, a, b, val) {
    const n = { ev: EV[kind], a, b, val, children: [], dirty: false };
    if (a) { a.children.push(n); b.children.push(n); n.val = n.ev(a.val, b.val); }
    this.nodes.push(n);
    return n;
  }
  drag(x, y) {
    const root = this.nodes[0]; root.val = { x, y }; root.dirty = true;
    let n = 0;
    for (const o of this.nodes) {
      if (!o.dirty) continue;
      o.dirty = false;
      if (o.a) { o.val = o.ev(o.a.val, o.b.val); n++; }
      for (const c of o.children) c.dirty = true;
    }
    return n;
  }
  checksum() { let s = 0; for (const { val } of this.nodes) if (val && 'x' in val && !('r' in val)) s += val.x + val.y; return s; }
}
