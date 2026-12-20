use std::path::{Path, PathBuf};

fn find_pnpm_file(node_modules: &Path, dir_prefix: &str, relative_path: &str) -> Option<Vec<u8>> {
    let entries = std::fs::read_dir(node_modules.join(".pnpm")).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with(dir_prefix) {
            continue;
        }
        let path = entry.path().join("node_modules").join(relative_path);
        if path.is_file() {
            return std::fs::read(&path).ok();
        }
    }
    None
}

fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
    println!("cargo::rerun-if-changed=database/schema");

    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("out dir"));
    let node_modules = manifest_dir.join("../../node_modules");

    let webauthn = find_pnpm_file(
        &node_modules,
        "@simplewebauthn+browser@",
        "@simplewebauthn/browser/dist/bundle/index.umd.min.js",
    )
    .unwrap_or_else(|| b"/* webauthn bundle unavailable at build time */".to_vec());
    let qrcode = find_pnpm_file(&node_modules, "qrcode-generator@", "qrcode-generator/qrcode.js")
        .unwrap_or_else(|| b"/* qrcode bundle unavailable at build time */".to_vec());
    std::fs::write(out_dir.join("webauthn.js"), webauthn).expect("write webauthn asset");
    std::fs::write(out_dir.join("qrcode.js"), qrcode).expect("write qrcode asset");
}
