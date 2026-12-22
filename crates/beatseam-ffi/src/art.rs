//! Cover art travels as `data:` URIs inside the view models, which is far too heavy to copy across the boundary with
//! every snapshot. The snapshot carries a short key instead and the UI asks for the bytes once per key.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use platform_desktop::covers::shrink;

/// Big enough for the record's label and the media notification.
const MAX_DIMENSION_PX: u32 = 300;

#[derive(Default)]
pub(crate) struct ArtStore {
    images: HashMap<String, Vec<u8>>,
}

impl ArtStore {
    /// Keeps the image of a `data:` URI and returns its key. Anything else is returned as it was.
    pub fn intern(&mut self, uri: String) -> String {
        let Some(bytes) = uri.split_once(";base64,").filter(|(head, _)| head.starts_with("data:")).and_then(|(_, payload)| decode_base64(payload))
        else {
            return uri;
        };
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        let key = format!("art:{:016x}", hasher.finish());
        // Albums share their art, so most calls find it already shrunk.
        self.images.entry(key.clone()).or_insert_with(|| shrink(&bytes, MAX_DIMENSION_PX).map_or(bytes, |(_, small)| small));
        key
    }

    pub fn bytes(&self, key: &str) -> Option<Vec<u8>> {
        self.images.get(key).cloned()
    }
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in input.bytes().take_while(|&c| c != b'=') {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_data_uri_becomes_a_stable_key_that_yields_its_bytes() {
        let mut store = ArtStore::default();
        let uri = "data:image/png;base64,Zm9vYmE=".to_owned();
        let key = store.intern(uri.clone());
        assert!(key.starts_with("art:"));
        assert_eq!(store.intern(uri), key);
        assert_eq!(store.bytes(&key).unwrap(), b"fooba");
    }

    #[test]
    fn other_values_are_left_alone() {
        let mut store = ArtStore::default();
        assert_eq!(store.intern("https://example/cover".to_owned()), "https://example/cover");
        assert_eq!(store.bytes("art:0"), None);
    }
}
