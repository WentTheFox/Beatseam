//! The web app. The shared host holds all state and logic; this draws its view models and sends it actions.
#![cfg(target_arch = "wasm32")]

mod bridge;
mod library;
mod lyrics_picker;
mod lyrics_sync;
mod overlays;
mod player;
mod playlist;
mod playlist_dialog;
mod settings;
mod widgets;

use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    wasm_bindgen_futures::spawn_local(bridge::boot());
}
