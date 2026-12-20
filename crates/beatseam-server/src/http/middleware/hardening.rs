use beatseam_api::{API_VERSION_HEADER, API_VERSION_UNSUPPORTED_CODE, SUPPORTED_API_VERSIONS};
use laravel::http::{Middleware, Next, Request, Response, StatusCode};
use laravel::prelude::*;
use serde_json::json;

/// The HTTP hardening `apps/server/src/http.ts` installs: response security headers, API version
/// negotiation, and refusing NUL characters everywhere (Postgres cannot store or compare them).
pub struct Hardening;

impl Hardening {
    fn json(status: StatusCode, body: serde_json::Value) -> Response {
        (status, Json(body)).into_response()
    }

    fn apply_headers(response: &mut Response, path: &str, secure: bool) {
        let headers = response.headers_mut();
        headers.insert("x-content-type-options", "nosniff".parse().expect("static header"));
        headers.insert("referrer-policy", "no-referrer".parse().expect("static header"));
        headers.insert("x-frame-options", "DENY".parse().expect("static header"));
        headers.remove("x-powered-by");
        if secure {
            headers.insert("strict-transport-security", "max-age=15552000".parse().expect("static header"));
        }
        if path.starts_with("/api/v1/auth") {
            headers.insert("cache-control", "no-store".parse().expect("static header"));
        }
        if path.starts_with("/api/v1") {
            headers.insert(
                laravel::http::header::HeaderName::from_static("x-beatseam-api-versions"),
                SUPPORTED_API_VERSIONS
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
                    .parse()
                    .expect("version list header"),
            );
        }
    }
}

fn has_nul_in_url(request: &Request) -> bool {
    let uri = request.uri();
    let raw = uri.path_and_query().map_or("", |part| part.as_str());
    let bytes = raw.as_bytes();
    bytes.windows(3).any(|window| window[0] == b'%' && window[1] == b'0' && window[2] == b'0')
        || bytes.contains(&0)
}

impl Middleware for Hardening {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        let path = request.path().to_owned();
        let secure = request.is_secure();

        if has_nul_in_url(&request) {
            let mut response = Self::json(
                StatusCode::BAD_REQUEST,
                json!({ "statusCode": 400, "message": "Null characters are not allowed" }),
            );
            Self::apply_headers(&mut response, &path, secure);
            return Ok(response);
        }

        if path.starts_with("/api/v1")
            && let Some(raw) = request.header(API_VERSION_HEADER).map(str::to_owned)
        {
            let version = raw.trim().parse::<u32>().ok();
            if !version.is_some_and(|version| SUPPORTED_API_VERSIONS.contains(&version)) {
                let newest = SUPPORTED_API_VERSIONS.iter().copied().max().unwrap_or(0);
                let app_is_older = raw.trim().parse::<f64>().is_ok_and(|version| version < newest as f64);
                let supported = SUPPORTED_API_VERSIONS
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                let message = if app_is_older {
                    format!(
                        "This server needs a newer version of the app (the app speaks API version {raw}; the server speaks {supported}). Update the app to keep using it."
                    )
                } else {
                    format!(
                        "This server is older than the app (the app speaks API version {raw}; the server speaks {supported}). Update the server, or use an older version of the app."
                    )
                };
                let mut response = Self::json(
                    StatusCode::UPGRADE_REQUIRED,
                    json!({
                        "statusCode": 426,
                        "code": API_VERSION_UNSUPPORTED_CODE,
                        "message": message,
                        "supportedVersions": SUPPORTED_API_VERSIONS,
                    }),
                );
                Self::apply_headers(&mut response, &path, secure);
                return Ok(response);
            }
        }

        // JSON spells a NUL as \u0000; read the body once so the four-character escape can be refused before
        // any handler sees it.
        request.load_input().await?;
        if request.content().is_some_and(|bytes| {
            bytes.windows(6).any(|window| window == b"\\u0000") || bytes.contains(&0)
        }) {
            let mut response = Self::json(
                StatusCode::BAD_REQUEST,
                json!({ "statusCode": 400, "message": "Null characters are not allowed" }),
            );
            Self::apply_headers(&mut response, &path, secure);
            return Ok(response);
        }

        let mut response = next.run(request).await;
        Self::apply_headers(&mut response, &path, secure);
        Ok(response)
    }
}
