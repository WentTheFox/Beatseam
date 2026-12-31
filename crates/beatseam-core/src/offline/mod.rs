//! Port of `packages/core/src/offline`: tracks kept on the device for offline play.

mod local_matches;
mod offline_library;
mod types;

pub use local_matches::LocalMatches;
pub use offline_library::{OfflineLibrary, OfflineOptions, decode_offline_index, encode_offline_index};
pub use types::*;

#[cfg(test)]
mod tests;
