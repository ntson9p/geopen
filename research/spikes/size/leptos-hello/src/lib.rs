//! Floor cost of: Rust DOM framework for the UI chrome (no renderer included).
use leptos::prelude::*;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn start() {
    leptos::mount::mount_to_body(|| {
        let (n, set) = signal(0);
        view! { <button on:click=move |_| set.update(|v| *v += 1)>"Tool " {n}</button> }
    });
}
