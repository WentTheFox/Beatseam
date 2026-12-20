use laravel::http::{IntoResponse, Request, Response, StatusCode};
use laravel::prelude::*;

const ACCOUNT_HTML: &str = include_str!("../../../../../apps/server/public/account.html");
const ACCOUNT_CSS: &str = include_str!("../../../../../apps/server/public/account.css");
const ACCOUNT_JS: &str = include_str!("../../../../../apps/server/public/account.js");
const WEBAUTHN_JS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/webauthn.js"));
const QRCODE_JS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/qrcode.js"));

const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

fn bytes_response(body: &'static [u8], content_type: &'static str, cache: &'static str) -> Response {
    (
        StatusCode::OK,
        [
            ("content-type", content_type),
            ("cache-control", cache),
            ("content-security-policy", CSP),
            ("referrer-policy", "no-referrer"),
            ("x-content-type-options", "nosniff"),
        ],
        body,
    )
        .into_response()
}

pub fn routes(route: &mut Router) {
    for path in ["/login", "/setup", "/enroll", "/device", "/account"] {
        route.get(path, account_page);
    }
    route.get("/account-assets/webauthn.js", webauthn);
    route.get("/account-assets/qrcode.js", qrcode);
    route.get("/account-assets/account.css", account_css);
    route.get("/account-assets/account.js", account_js);
}

async fn account_page() -> Response {
    bytes_response(ACCOUNT_HTML.as_bytes(), "text/html; charset=utf-8", "no-store")
}

async fn webauthn() -> Response {
    bytes_response(WEBAUTHN_JS, "text/javascript; charset=utf-8", "public, max-age=3600")
}

async fn qrcode() -> Response {
    bytes_response(QRCODE_JS, "text/javascript; charset=utf-8", "public, max-age=3600")
}

async fn account_css() -> Response {
    bytes_response(ACCOUNT_CSS.as_bytes(), "text/css; charset=utf-8", "no-cache")
}

async fn account_js() -> Response {
    bytes_response(ACCOUNT_JS.as_bytes(), "text/javascript; charset=utf-8", "no-cache")
}

fn is_account_path(path: &str) -> bool {
    let trimmed = path.trim_end_matches('/');
    matches!(trimmed, "/login" | "/setup" | "/enroll" | "/device" | "/account")
        || path.starts_with("/account-assets/")
}

/// Serves the built web app from `BEATSEAM_WEB_DIST`, falling back to `index.html` for client-side routes.
pub async fn serve_web_app(
    config: laravel::config::Section<crate::config::BeatseamConfig>,
    request: Request,
) -> Response {
    let path = request.path().to_owned();
    if path.starts_with("/api/") || path.starts_with("/library/") || is_account_path(&path) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(web_dist) = config.web_dist.clone() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let web_dist = std::path::PathBuf::from(web_dist);
    let relative = path.trim_start_matches('/');
    let safe = !relative.is_empty()
        && std::path::Path::new(relative)
            .components()
            .all(|component| matches!(component, std::path::Component::Normal(_)))
        && !relative.contains('\\');
    if safe {
        let file = web_dist.join(relative);
        if let Ok(bytes) = tokio::fs::read(&file).await {
            let content_type = match file.extension().and_then(|ext| ext.to_str()).unwrap_or_default() {
                "html" => "text/html; charset=utf-8",
                "js" | "mjs" => "text/javascript; charset=utf-8",
                "css" => "text/css; charset=utf-8",
                "json" | "map" => "application/json",
                "svg" => "image/svg+xml",
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpeg",
                "ico" => "image/x-icon",
                "wasm" => "application/wasm",
                "woff2" => "font/woff2",
                "woff" => "font/woff",
                "ttf" => "font/ttf",
                _ => "application/octet-stream",
            };
            return (StatusCode::OK, [("content-type", content_type)], bytes).into_response();
        }
    }
    match tokio::fs::read(web_dist.join("index.html")).await {
        Ok(bytes) => (StatusCode::OK, [("content-type", "text/html; charset=utf-8")], bytes).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}
