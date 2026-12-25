pub mod interval;
pub mod jet;
pub mod plot;
pub mod solve;

/// For the measurements in WebAssembly: a formula is handed over byte by byte.
#[cfg(target_arch = "wasm32")]
mod wasm {
    use crate::{jet::*, plot::*};
    use std::cell::RefCell;
    thread_local!(static T: RefCell<(String, Option<F>)> = const { RefCell::new((String::new(), None)) });
    #[unsafe(no_mangle)]
    pub extern "C" fn byte(b: u32) { T.with_borrow_mut(|t| t.0.push(b as u8 as char)) }
    #[unsafe(no_mangle)]
    pub extern "C" fn ready() { T.with_borrow_mut(|t| { t.1 = Some(parse(&t.0)); t.0.clear() }) }
    #[unsafe(no_mangle)]
    pub extern "C" fn draw(x0: f64, x1: f64, y0: f64, y1: f64) -> usize {
        T.with_borrow(|t| plot(t.1.as_ref().unwrap(), &[], View { x0, x1, y0, y1, w: 1000.0, h: 800.0 }).runs.iter().map(Vec::len).sum())
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn fun(k: u32, x: f64) -> f64 {
        match k { 0 => x.sin(), 1 => x.cos(), 2 => x.tan(), 3 => x.exp(), 4 => x.ln(), 5 => x.log10(), 6 => x.asin(), 7 => x.acos(), 8 => x.atan(), 9 => x.sinh(), 10 => x.cosh(), 11 => x.tanh(), 12 => x.cbrt(), _ => x.powf(1.0 / 3.0) }
    }
}
