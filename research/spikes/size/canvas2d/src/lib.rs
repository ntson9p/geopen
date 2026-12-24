//! Floor cost of: Rust core drawing straight into a browser Canvas 2D context.
use wasm_bindgen::prelude::*;
use web_sys::CanvasRenderingContext2d as Ctx;

#[wasm_bindgen]
pub fn draw(c: &Ctx, x: f64, y: f64) -> Result<(), JsValue> {
    c.clear_rect(0.0, 0.0, 400.0, 300.0);
    c.begin_path();
    c.move_to(0.0, 0.0);
    c.line_to(x, y);
    c.stroke();
    c.begin_path();
    c.arc(x, y, 40.0, 0.0, std::f64::consts::TAU)?;
    c.stroke();
    c.fill_text("A", x + 6.0, y - 6.0)
}
