//! Android drops a native library's stderr, so panics are written to logcat.

#[cfg(target_os = "android")]
pub(crate) fn install() {
    use std::ffi::{CString, c_char, c_int};

    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }
    const ERROR: c_int = 6;

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            let text = CString::new(info.to_string().replace('\0', "")).unwrap_or_default();
            // SAFETY: both pointers are NUL-terminated strings that outlive the call.
            unsafe { __android_log_write(ERROR, c"beatseam".as_ptr(), text.as_ptr()) };
        }));
    });
}

#[cfg(not(target_os = "android"))]
pub(crate) fn install() {}
