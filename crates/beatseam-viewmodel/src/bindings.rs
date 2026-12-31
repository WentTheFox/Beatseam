//! UniFFI has no `usize` or `&'static str`; the view models use both, so they cross as `u64` and `String`.
//! Models only ever travel out of Rust, so the leaking lift of a static string is never reached.

pub type StaticStr = &'static str;

uniffi::custom_type!(usize, u64, {
    remote,
    lower: |v| v as u64,
    try_lift: |v| Ok(usize::try_from(v)?),
});

uniffi::custom_type!(StaticStr, String, {
    remote,
    lower: |v| v.to_owned(),
    try_lift: |v| Ok(&*Box::leak(v.into_boxed_str())),
});
