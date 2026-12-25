//! Random intervals through every operation, for the check with exact fractions: op a b c d lo hi
use functions::interval::*;
fn main() {
    let mut s = 88172645463325252u64;
    let mut r = move || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; s };
    let mut num = move || -> f64 {
        let k = r();
        let v = match k % 7 { 0 => (r() % 9) as f64, 1 => 0.1 * (r() % 30) as f64, 2 => 1.0 + f64::EPSILON * (r() % 5) as f64, 3 => (r() % 1000) as f64 / 7.0, 4 => f64::from_bits((r() % (1 << 52)) | (1023 - 30 + r() % 60) << 52), _ => (r() >> 11) as f64 / 2f64.powi(52) };
        if r() % 3 == 0 { -v } else { v }
    };
    for i in 0..400_000 {
        let mut iv = |same: bool| { let (a, b) = (num(), num()); if same { I::at(a) } else { I::new(a.min(b), a.max(b)) } };
        let (x, y) = (iv(i % 3 == 0), iv(i % 5 == 0));
        let (n, z) = match i % 8 { 0 => ("+", x.add(y)), 1 => ("-", x.sub(y)), 2 | 3 => ("*", x.mul(y)), 4 => ("/", x.div(y)), 5 => ("^2", x.powi(2)), 6 => ("^3", x.powi(3)), _ => ("r", x.sqrt()) };
        println!("{n} {:?} {:?} {:?} {:?} {:?} {:?}", x.lo, x.hi, y.lo, y.hi, z.lo, z.hi);
    }
}
