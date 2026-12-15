//! Separate WebAssembly entry point for diagnostics.html.
#![cfg_attr(target_arch = "wasm32", no_main)]

#[cfg(not(target_arch = "wasm32"))]
fn main() {}

#[cfg(target_arch = "wasm32")]
mod lab;
#[cfg(target_arch = "wasm32")]
mod numeric;
#[cfg(target_arch = "wasm32")]
mod replay;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn replay_hash(scenario: &str, ticks: u32) -> Result<String, wasm_bindgen::JsValue> {
    replay::replay_hash(scenario, ticks)
}
