//! Floor cost of: all-Rust immediate-mode UI (egui/eframe) in the browser.
use eframe::egui;
use wasm_bindgen::prelude::*;

struct App { x: f32 }

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        ui.add(egui::Slider::new(&mut self.x, 0.0..=300.0).text("x"));
        let p = ui.painter();
        let at = egui::pos2(self.x, 120.0);
        p.circle_stroke(at, 40.0, (1.0, egui::Color32::BLUE));
        p.line_segment([egui::pos2(0.0, 0.0), at], (1.0, egui::Color32::RED));
    }
}

#[wasm_bindgen]
pub async fn start(canvas: web_sys::HtmlCanvasElement) -> Result<(), JsValue> {
    eframe::WebRunner::new()
        .start(canvas, Default::default(), Box::new(|_| Ok(Box::new(App { x: 60.0 }))))
        .await
}
