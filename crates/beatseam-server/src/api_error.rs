use laravel::http::{IntoResponse, Json, Request, Response, StatusCode};
use laravel::errors::Status;
use serde_json::{Value, json};
use thiserror::Error;

/// An expected API error, rendered in the NestJS shape the TS server sends (`statusCode`, `message`, and an optional
/// machine-readable `code`).
#[derive(Debug, Error, Status)]
pub enum ApiFailure {
    #[error("{message}")]
    #[status(400)]
    BadRequest { message: String },
    #[error("{message}")]
    #[status(401)]
    Unauthorized { message: String },
    #[error("{message}")]
    #[status(403)]
    Forbidden { message: String, code: Option<&'static str> },
    #[error("{message}")]
    #[status(404)]
    NotFound { message: String },
    #[error("{message}")]
    #[status(409)]
    Conflict { message: String, code: Option<&'static str> },
    #[error("{message}")]
    #[status(410)]
    Gone { message: String, code: Option<&'static str> },
    #[error("{message}")]
    #[status(429)]
    TooManyRequests { message: String },
}

impl ApiFailure {
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::BadRequest { message: message.into() }
    }

    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::Unauthorized { message: message.into() }
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::Forbidden { message: message.into(), code: None }
    }

    pub fn forbidden_code(code: &'static str, message: impl Into<String>) -> Self {
        Self::Forbidden { message: message.into(), code: Some(code) }
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound { message: message.into() }
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::Conflict { message: message.into(), code: None }
    }

    pub fn conflict_code(code: &'static str, message: impl Into<String>) -> Self {
        Self::Conflict { message: message.into(), code: Some(code) }
    }

    pub fn gone_code(code: &'static str, message: impl Into<String>) -> Self {
        Self::Gone { message: message.into(), code: Some(code) }
    }

    pub fn too_many_requests(message: impl Into<String>) -> Self {
        Self::TooManyRequests { message: message.into() }
    }

    fn body(&self, status: StatusCode) -> Value {
        let (message, code) = match self {
            Self::BadRequest { message }
            | Self::Unauthorized { message }
            | Self::NotFound { message }
            | Self::TooManyRequests { message } => (message, None),
            Self::Forbidden { message, code }
            | Self::Conflict { message, code }
            | Self::Gone { message, code } => (message, *code),
        };
        let mut body = json!({ "statusCode": status.as_u16(), "message": message });
        if let Some(code) = code {
            body["code"] = Value::from(code);
        }
        body
    }

    pub fn render(failure: &ApiFailure, status: StatusCode) -> Response {
        (status, Json(failure.body(status))).into_response()
    }

    pub fn renderer(failure: &ApiFailure, _request: &Request, status: StatusCode) -> Option<Response> {
        Some(Self::render(failure, status))
    }
}
