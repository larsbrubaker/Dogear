//! Separate SIMD worker for AGG's keyboard, built with Dog Ear's pinned wasm-bindgen.
#![cfg(target_arch = "wasm32")]

#[wasm_bindgen::prelude::wasm_bindgen]
pub fn run(queued: js_sys::Array) {
    agg_gui_whistle::worker::run(queued);
}
