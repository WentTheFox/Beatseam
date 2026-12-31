#!/bin/sh
# Builds the web app into apps/web-shell/dist, for the server to serve (BEATSEAM_WEB_DIST).
set -eu
shell="$(cd "$(dirname "$0")" && pwd)"
root="$shell/../.."
# The download is what matters here, so optimise for size.
CARGO_PROFILE_RELEASE_OPT_LEVEL=z CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
CARGO_PROFILE_RELEASE_STRIP=debuginfo CARGO_PROFILE_RELEASE_PANIC=abort \
  cargo build --manifest-path "$root/Cargo.toml" -p beatseam-web-ui --target wasm32-unknown-unknown --release
rm -rf "$shell/dist"
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-name beatseam --out-dir "$shell/dist" \
  "${CARGO_TARGET_DIR:-$root/target}/wasm32-unknown-unknown/release/beatseam_web_ui.wasm"
cp "$shell/index.html" "$shell/style.css" "$shell/store-worker.js" "$shell/dist/"
# The library database's SQLite (run `pnpm install` first).
sqlite="$shell/node_modules/@sqlite.org/sqlite-wasm/dist"
mkdir "$shell/dist/sqlite"
cp "$sqlite/index.mjs" "$sqlite/sqlite3.wasm" "$sqlite/sqlite3-opfs-async-proxy.js" "$shell/dist/sqlite/"
