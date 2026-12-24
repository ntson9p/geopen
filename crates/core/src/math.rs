//! Vectors, tolerances and polynomial roots.
//!
//! There is one tolerance policy for the whole kernel: quantities are compared relative
//! to the size of the operands using [`EPS`].

use std::ops::{Add, Mul, Neg, Sub};

pub const EPS: f64 = 1e-10;
pub const TAU: f64 = std::f64::consts::TAU;
pub const PI: f64 = std::f64::consts::PI;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub const fn v3(x: f64, y: f64, z: f64) -> V3 {
    V3 { x, y, z }
}

pub const ORIGIN: V3 = v3(0.0, 0.0, 0.0);
pub const X: V3 = v3(1.0, 0.0, 0.0);
pub const Y: V3 = v3(0.0, 1.0, 0.0);
pub const Z: V3 = v3(0.0, 0.0, 1.0);

impl Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f64> for V3 {
    type Output = V3;
    fn mul(self, k: f64) -> V3 {
        v3(self.x * k, self.y * k, self.z * k)
    }
}
impl Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        v3(-self.x, -self.y, -self.z)
    }
}

/// Length of a vector. The method `hypot` of numbers is slow in WebAssembly.
pub fn norm(x: f64, y: f64, z: f64) -> f64 {
    let s = x * x + y * y + z * z;
    if s > 1e-280 && s < 1e280 {
        return s.sqrt();
    }
    // The squares do not fit into a number, or the vector is zero or not finite.
    let m = x.abs().max(y.abs()).max(z.abs());
    if m == 0.0 || m.is_infinite() || s.is_nan() {
        return if s.is_nan() { f64::NAN } else { m };
    }
    let (x, y, z) = (x / m, y / m, z / m);
    m * (x * x + y * y + z * z).sqrt()
}
pub fn hypot(x: f64, y: f64) -> f64 {
    norm(x, y, 0.0)
}

impl V3 {
    pub fn dot(self, o: V3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: V3) -> V3 {
        v3(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    pub fn len(self) -> f64 {
        norm(self.x, self.y, self.z)
    }
    pub fn dist(self, o: V3) -> f64 {
        (self - o).len()
    }
    pub fn lerp(self, o: V3, t: f64) -> V3 {
        self + (o - self) * t
    }
    /// `None` for vectors that are zero or not finite.
    pub fn unit(self) -> Option<V3> {
        let l = self.len();
        (l > 1e-200 && l.is_finite()).then(|| self * (1.0 / l))
    }
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
    /// Largest absolute coordinate, used to scale tolerances.
    pub fn mag(self) -> f64 {
        self.x.abs().max(self.y.abs()).max(self.z.abs())
    }
    /// Rotation by `a` radians around the unit axis `n` (Rodrigues).
    pub fn rotated(self, n: V3, a: f64) -> V3 {
        let (s, c) = sin_cos(a);
        self * c + n.cross(self) * s + n * (n.dot(self) * (1.0 - c))
    }
}

/// Sine and cosine that are exact at multiples of 90 degrees, so that rotating by 90° or
/// 180° does not leave tiny errors behind.
pub fn sin_cos(a: f64) -> (f64, f64) {
    let q = a / (PI / 2.0);
    let r = q.round();
    if (q - r).abs() < 1e-14 && r.abs() < 1e9 {
        return match (r as i64).rem_euclid(4) {
            0 => (0.0, 1.0),
            1 => (1.0, 0.0),
            2 => (0.0, -1.0),
            _ => (-1.0, 0.0),
        };
    }
    a.sin_cos()
}

/// Angle wrapped into `[0, 2π)`.
pub fn wrap(a: f64) -> f64 {
    let r = a.rem_euclid(TAU);
    if r >= TAU { 0.0 } else { r }
}

/// Picks one of `n` and `-n`, so that a normal does not flip while points move.
/// Everything in the drawing plane gets the normal `+z`.
pub fn canonical(n: V3) -> V3 {
    let flip = if n.z.abs() > 1e-12 {
        n.z < 0.0
    } else if n.y.abs() > 1e-12 {
        n.y < 0.0
    } else {
        n.x < 0.0
    };
    if flip { -n } else { n }
}

/// Right-handed frame `(u, v)` with `u × v = n` for a unit normal. For `n = ±z`, `u = x`.
pub fn basis(n: V3) -> (V3, V3) {
    let h = v3(-n.y, n.x, 0.0);
    let u = if h.len() < 1e-9 { X } else { h.unit().unwrap_or(X) };
    (u, n.cross(u))
}

/// Cross product test relative to the lengths of both vectors.
pub fn parallel(a: V3, b: V3) -> bool {
    a.cross(b).len() <= EPS * a.len() * b.len()
}

/// Real roots of `a t² + b t + c`, ascending. A slightly negative discriminant counts as a
/// double root, so that tangent constructions survive rounding.
pub fn quadratic(a: f64, b: f64, c: f64) -> Option<(f64, f64)> {
    let size = (b * b).max((4.0 * a * c).abs());
    if a.abs() <= 1e-14 * (b.abs() + c.abs()) || a == 0.0 {
        if b == 0.0 {
            return None;
        }
        let t = -c / b;
        return t.is_finite().then_some((t, t));
    }
    // A line that touches a circle must give one point, not two or none by rounding.
    let mut d = b * b - 4.0 * a * c;
    if d.abs() <= 1e-12 * size {
        d = 0.0;
    } else if d < 0.0 {
        return None;
    }
    let q = -0.5 * (b + d.sqrt().copysign(b));
    let (r, s) = if q == 0.0 { (0.0, 0.0) } else { (q / a, c / q) };
    Some(if r <= s { (r, s) } else { (s, r) })
}

#[derive(Clone, Copy, Debug)]
pub struct Cx {
    pub re: f64,
    pub im: f64,
}

pub const fn cx(re: f64, im: f64) -> Cx {
    Cx { re, im }
}

impl Cx {
    fn add(self, o: Cx) -> Cx {
        cx(self.re + o.re, self.im + o.im)
    }
    fn sub(self, o: Cx) -> Cx {
        cx(self.re - o.re, self.im - o.im)
    }
    fn mul(self, o: Cx) -> Cx {
        cx(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
    }
    fn div(self, o: Cx) -> Cx {
        let d = o.re * o.re + o.im * o.im;
        cx((self.re * o.re + self.im * o.im) / d, (self.im * o.re - self.re * o.im) / d)
    }
    pub fn abs(self) -> f64 {
        hypot(self.re, self.im)
    }
}

/// All complex roots of a polynomial, coefficients from the highest power down
/// (Durand–Kerner iteration). Leading coefficients that vanish lower the degree.
pub fn poly_roots(coef: &[Cx]) -> Vec<Cx> {
    let max = coef.iter().fold(0.0f64, |m, c| m.max(c.abs()));
    if max == 0.0 || !max.is_finite() {
        return vec![];
    }
    let lead = coef.iter().position(|c| c.abs() > 1e-13 * max).unwrap_or(coef.len());
    let c: Vec<Cx> = coef[lead..].iter().map(|x| x.div(coef[lead])).collect();
    let n = c.len().saturating_sub(1);
    let bound = 1.0 + c.iter().skip(1).fold(0.0f64, |m, x| m.max(x.abs()));
    let r = bound.min(10.0) * 0.5 + 0.3;
    let mut z: Vec<Cx> = (0..n)
        .map(|k| {
            let a = TAU * k as f64 / n as f64 + 0.4;
            cx(r * a.cos(), r * a.sin())
        })
        .collect();
    for _ in 0..200 {
        let mut change = 0.0f64;
        for i in 0..n {
            let p = c.iter().fold(cx(0.0, 0.0), |acc, &k| acc.mul(z[i]).add(k));
            let q = (0..n).filter(|&j| j != i).fold(cx(1.0, 0.0), |acc, j| acc.mul(z[i].sub(z[j])));
            if q.abs() < 1e-290 {
                z[i] = z[i].add(cx(1e-8, 1e-8));
                change = 1.0;
                continue;
            }
            let d = p.div(q);
            z[i] = z[i].sub(d);
            change = change.max(d.abs() / (1.0 + z[i].abs()));
        }
        if change < 1e-15 {
            break;
        }
    }
    z.retain(|r| r.re.is_finite() && r.im.is_finite());
    z
}

/// Minimum of `f` on `[a, b]`: dense sampling followed by golden-section refinement.
pub fn minimize(f: impl Fn(f64) -> f64, a: f64, b: f64, n: usize) -> f64 {
    let h = (b - a) / n as f64;
    let mut best = (f64::INFINITY, a);
    for i in 0..=n {
        let t = a + h * i as f64;
        let y = f(t);
        if y < best.0 {
            best = (y, t);
        }
    }
    let (mut lo, mut hi) = ((best.1 - h).max(a), (best.1 + h).min(b));
    const G: f64 = 0.618_033_988_749_894_9;
    for _ in 0..60 {
        let (p, q) = (hi - G * (hi - lo), lo + G * (hi - lo));
        if f(p) <= f(q) {
            hi = q;
        } else {
            lo = p;
        }
    }
    let t = 0.5 * (lo + hi);
    // The ends themselves may be the minimum (arcs, segments).
    [t, best.1].into_iter().min_by(|p, q| f(*p).total_cmp(&f(*q))).unwrap_or(t)
}

/// Null vector of a 5×6 system (Gaussian elimination with full pivoting).
pub fn null_vector(mut m: [[f64; 6]; 5]) -> Option<[f64; 6]> {
    let mut col: [usize; 6] = [0, 1, 2, 3, 4, 5];
    for r in &mut m {
        let s = r.iter().fold(0.0f64, |a, b| a.max(b.abs()));
        if s == 0.0 || !s.is_finite() {
            return None;
        }
        r.iter_mut().for_each(|x| *x /= s);
    }
    for i in 0..5 {
        let (mut pr, mut pc, mut pv) = (i, i, 0.0);
        for (r, row) in m.iter().enumerate().skip(i) {
            for (c, &x) in row.iter().enumerate().skip(i) {
                if x.abs() > pv {
                    (pr, pc, pv) = (r, c, x.abs());
                }
            }
        }
        if pv < 1e-11 {
            return None;
        }
        m.swap(i, pr);
        for row in &mut m {
            row.swap(i, pc);
        }
        col.swap(i, pc);
        for r in 0..5 {
            if r != i {
                let k = m[r][i] / m[i][i];
                for c in i..6 {
                    m[r][c] -= k * m[i][c];
                }
            }
        }
    }
    let mut out = [0.0; 6];
    out[col[5]] = 1.0;
    for i in 0..5 {
        out[col[i]] = -m[i][5] / m[i][i];
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quartic_roots() {
        // (z-1)(z-2)(z+3)(z²...) with a double root at 2
        let r = poly_roots(&[cx(1.0, 0.0), cx(-2.0, 0.0), cx(-7.0, 0.0), cx(20.0, 0.0), cx(-12.0, 0.0)]);
        let mut re: Vec<f64> = r.iter().map(|z| z.re).collect();
        re.sort_by(f64::total_cmp);
        for (a, b) in re.iter().zip([-3.0, 1.0, 2.0, 2.0]) {
            assert!((a - b).abs() < 1e-6, "{re:?}");
        }
    }

    #[test]
    fn exact_quarter_turns() {
        let p = v3(3.0, 4.0, 0.0);
        assert_eq!(p.rotated(Z, PI / 2.0), v3(-4.0, 3.0, 0.0));
        assert_eq!(p.rotated(Z, PI), v3(-3.0, -4.0, 0.0));
    }

    #[test]
    fn basis_is_right_handed() {
        for n in [Z, -Z, X, Y, v3(1.0, 2.0, -3.0).unit().unwrap()] {
            let (u, v) = basis(n);
            assert!((u.cross(v) - n).len() < 1e-12);
        }
    }
}
