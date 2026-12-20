use beatseam_api::auth::RoleDto;
use laravel::http::middleware::Throttle;
use laravel::http::{Middleware, Next, Request, Response, StatusCode};
use serde_json::Value;

use crate::api_error::ApiFailure;
use crate::auth::config::SESSION_COOKIE;
use crate::auth::principal::{Principal, PrincipalKind};
use crate::auth::service::{AuthService, RequestMeta};

/// Route-level auth policy, mirroring `@Public`, `@AllowUnenrolled`, `@DeviceAccessible` and `@Roles`.
#[derive(Clone, Copy, Debug)]
pub struct AuthGuard {
    pub public: bool,
    pub allow_unenrolled: bool,
    pub device_accessible: bool,
    pub admin_only: bool,
}

impl AuthGuard {
    pub const fn public() -> Self {
        Self {
            public: true,
            allow_unenrolled: false,
            device_accessible: false,
            admin_only: false,
        }
    }

    pub const fn session() -> Self {
        Self {
            public: false,
            allow_unenrolled: false,
            device_accessible: false,
            admin_only: false,
        }
    }

    pub const fn allow_unenrolled() -> Self {
        Self {
            public: false,
            allow_unenrolled: true,
            device_accessible: false,
            admin_only: false,
        }
    }

    pub const fn device() -> Self {
        Self {
            public: false,
            allow_unenrolled: false,
            device_accessible: true,
            admin_only: false,
        }
    }

    pub const fn device_allow_unenrolled() -> Self {
        Self {
            public: false,
            allow_unenrolled: true,
            device_accessible: true,
            admin_only: false,
        }
    }

    pub const fn admin() -> Self {
        Self {
            public: false,
            allow_unenrolled: false,
            device_accessible: false,
            admin_only: true,
        }
    }
}

fn is_safe_method(method: &laravel::http::Method) -> bool {
    matches!(
        *method,
        laravel::http::Method::GET | laravel::http::Method::HEAD | laravel::http::Method::OPTIONS
    )
}

fn bearer_token(request: &Request) -> Option<String> {
    let header = request.header("authorization")?;
    if header.len() <= 6 {
        return None;
    }
    let (scheme, rest) = header.split_at(6);
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let first = rest.chars().next()?;
    if !first.is_whitespace() {
        return None;
    }
    let token = rest.trim_start();
    if token.is_empty() || token.chars().any(char::is_whitespace) {
        return None;
    }
    Some(token.to_owned())
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return None;
            }
            let high = char::from(bytes[index + 1]).to_digit(16)?;
            let low = char::from(bytes[index + 2]).to_digit(16)?;
            out.push(((high << 4) | low) as u8);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn read_cookie(header: Option<&str>, name: &str) -> Option<String> {
    let header = header?;
    for part in header.split(';') {
        if let Some(eq) = part.find('=')
            && part[..eq].trim() == name
        {
            return percent_decode(part[eq + 1..].trim());
        }
    }
    None
}

impl Middleware for AuthGuard {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        let auth = laravel::resolve::<AuthService>().await?;
        let config = auth.config().clone();
        let unsafe_method = !is_safe_method(request.method());

        if unsafe_method
            && let Some(origin) = request.header("origin").map(str::to_owned)
            && !config.allowed_origins(&request).iter().any(|candidate| candidate == &origin)
        {
            return Err(ApiFailure::forbidden("Cross-origin request refused").into());
        }

        let bearer = bearer_token(&request);
        let session_token = if bearer.is_some() {
            None
        } else {
            read_cookie(request.header("cookie"), SESSION_COOKIE)
        };
        let principal = auth
            .authenticate(session_token.as_deref(), bearer.as_deref())
            .await?;
        if let Some(principal) = &principal {
            request.extensions_mut().insert(principal.clone());
        }
        if self.public {
            return Ok(next.run(request).await);
        }
        let Some(principal) = principal else {
            return Err(ApiFailure::unauthorized("Sign in required").into());
        };
        if principal.kind == PrincipalKind::Device && !self.device_accessible {
            return Err(ApiFailure::forbidden("This device token cannot be used for that").into());
        }
        if principal.kind == PrincipalKind::Session
            && unsafe_method
            && request
                .header(beatseam_api::API_VERSION_HEADER)
                .is_none_or(|value| value.is_empty())
        {
            return Err(ApiFailure::forbidden(format!(
                "Missing {} header",
                beatseam_api::API_VERSION_HEADER
            ))
            .into());
        }
        if !principal.user.enrolled && !self.allow_unenrolled {
            return Err(ApiFailure::forbidden_code(
                "enrollment_required",
                "Finish setting up how you sign in first",
            )
            .into());
        }
        if self.admin_only && principal.user.role != RoleDto::Admin {
            return Err(ApiFailure::forbidden("Not allowed").into());
        }
        Ok(next.run(request).await)
    }
}

/// Per-route sign-in throttle, keyed by address and the username in the body (same as TS AuthThrottlerGuard).
#[derive(Clone, Copy, Debug)]
pub struct AuthThrottle {
    pub route: &'static str,
    pub multiplier: u32,
}

impl AuthThrottle {
    pub const fn new(route: &'static str) -> Self {
        Self { route, multiplier: 1 }
    }

    pub const fn with_multiplier(route: &'static str, multiplier: u32) -> Self {
        Self { route, multiplier }
    }
}

fn body_username(request: &Request) -> String {
    request
        .content()
        .and_then(|bytes| serde_json::from_slice::<Value>(bytes).ok())
        .and_then(|value| {
            value
                .get("username")
                .and_then(Value::as_str)
                .map(|username| username.trim().to_lowercase())
        })
        .unwrap_or_default()
}

impl Middleware for AuthThrottle {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let auth = laravel::resolve::<AuthService>().await?;
        let limit = auth
            .config()
            .auth_rate_limit
            .saturating_mul(self.multiplier)
            .max(1);
        let tracker = format!("{}|{}", request.ip(), body_username(&request));
        let throttle = Throttle::per_minute(limit)
            .by(tracker)
            .bucket(format!("auth:{}", self.route));
        throttle.handle(request, next).await
    }
}

pub fn principal(request: &Request) -> laravel::Result<Principal> {
    request
        .extension::<Principal>()
        .cloned()
        .ok_or_else(|| ApiFailure::unauthorized("Sign in required").into())
}

pub fn request_meta(request: &Request) -> RequestMeta {
    RequestMeta {
        user_agent: request.header("user-agent").map(str::to_owned),
        ip: request.ip().to_string(),
    }
}

pub fn json_response(status: StatusCode, body: impl serde::Serialize) -> Response {
    (status, laravel::http::Json(body)).into_response()
}

use laravel::http::IntoResponse as _;
