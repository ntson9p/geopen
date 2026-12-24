//! Floor cost of: off-the-shelf 2D vector renderer (Vello GPU, native WebGL2 backend).
use vello_gpu::kurbo::{Affine, BezPath, Circle, Shape};
use vello_gpu::peniko::color::palette::css;
use vello_gpu::{Scene, WebGlRenderer};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn draw(canvas: &web_sys::HtmlCanvasElement) -> Result<(), JsValue> {
    let e = |m: String| JsValue::from_str(&m);
    let (mut r, mut res) = WebGlRenderer::new(canvas).map_err(|x| e(format!("{x:?}")))?;
    let mut s = Scene::new(canvas.width() as u16, canvas.height() as u16);
    s.set_transform(Affine::IDENTITY);
    s.set_paint(css::BLUE);
    s.fill_path(&Circle::new((80.0, 80.0), 40.0).to_path(0.1));
    let mut p = BezPath::new();
    p.move_to((0.0, 0.0));
    p.line_to((200.0, 150.0));
    s.set_paint(css::RED);
    s.stroke_path(&p);
    r.render(&s, &mut res, Default::default(), &Default::default(), Default::default())
        .map_err(|x| e(format!("{x:?}")))
}
