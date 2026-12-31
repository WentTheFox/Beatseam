//! The browser's side of the platform seams. Only built for wasm.
#![cfg(target_arch = "wasm32")]

mod audio;
mod media;
mod offline;
mod store;
mod transport;

pub use audio::{WebAudio, decode_audio};
pub use media::SystemMediaControls;
pub use offline::{NoFiles, NoOfflineBackend};
pub use store::WebStore;
pub use transport::FetchTransport;

/// Cryptographically random bytes, for ids.
pub fn random_bytes(out: &mut [u8]) {
    if let Some(crypto) = web_sys::window().and_then(|w| w.crypto().ok()) {
        let _ = crypto.get_random_values_with_u8_array(out);
    }
}

fn js_message(error: wasm_bindgen::JsValue) -> String {
    use wasm_bindgen::JsCast;
    match error.dyn_into::<js_sys::Error>() {
        Ok(error) => error.message().into(),
        Err(other) => other.as_string().unwrap_or_else(|| "unknown browser error".into()),
    }
}
