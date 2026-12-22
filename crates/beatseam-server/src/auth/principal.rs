use beatseam_api::auth::RoleDto;
use laravel::db;
use laravel::time::Timestamp;

use crate::api_error::ApiFailure;

/// Who is making a request, once the auth middleware has authenticated it.
#[derive(Clone, Debug)]
pub struct Principal {
    pub kind: PrincipalKind,
    pub user: PrincipalUser,
    /// Session id (the stored hash), for `PrincipalKind::Session`.
    pub session_id: Option<String>,
    /// When the session last signed in (epoch ms).
    pub authenticated_at_ms: Option<i64>,
    pub device_token_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrincipalKind {
    Session,
    Device,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrincipalUser {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub role: RoleDto,
    /// Has a way to sign in again (a passkey, or password + TOTP).
    pub enrolled: bool,
}

impl Principal {
    pub fn has_fresh_auth(&self, fresh_auth_ms: i64, now_ms: i64) -> bool {
        self.kind == PrincipalKind::Session
            && self
                .authenticated_at_ms
                .is_some_and(|at| now_ms - at <= fresh_auth_ms)
    }
}

/// A database `users` row with whether the user has any passkeys.
#[derive(Clone, Debug, db::FromRow)]
pub struct UserRow {
    pub id: String,
    pub username: String,
    pub display_name: String,
    /// `Role` enum as text.
    pub role: String,
    pub password_hash: Option<String>,
    pub totp_secret_enc: Option<String>,
    pub totp_enabled_at: Option<Timestamp>,
    pub totp_last_step: Option<i32>,
    pub disabled_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub has_passkey: bool,
}

impl UserRow {
    pub fn is_enrolled(&self) -> bool {
        self.has_passkey || (self.password_hash.is_some() && self.totp_enabled_at.is_some())
    }

    pub fn role_dto(&self) -> RoleDto {
        parse_role(&self.role)
    }

    pub fn to_principal_user(&self) -> PrincipalUser {
        PrincipalUser {
            id: self.id.clone(),
            username: self.username.clone(),
            display_name: self.display_name.clone(),
            role: self.role_dto(),
            enrolled: self.is_enrolled(),
        }
    }
}

pub fn parse_role(role: &str) -> RoleDto {
    if role.eq_ignore_ascii_case("ADMIN") {
        RoleDto::Admin
    } else {
        RoleDto::User
    }
}

pub fn role_str(role: RoleDto) -> &'static str {
    match role {
        RoleDto::Admin => "ADMIN",
        RoleDto::User => "USER",
    }
}

pub fn ts(ms: i64) -> Timestamp {
    Timestamp::from_millisecond(ms).unwrap_or_else(|_| Timestamp::from_second(0).expect("unix epoch is a valid timestamp"))
}

/// A naive UTC timestamp for the schema's `TIMESTAMP(3)` columns, e.g. `2026-12-20 12:34:56.789`.
pub fn dt(ms: i64) -> String {
    ts(ms).to_string().trim_end_matches('Z').replace('T', " ")
}

pub fn ms(ts: Timestamp) -> i64 {
    ts.as_millisecond()
}

pub fn require_fresh_auth(principal: &Principal, fresh_auth_ms: i64, now_ms: i64) -> Result<(), ApiFailure> {
    if !principal.has_fresh_auth(fresh_auth_ms, now_ms) {
        return Err(ApiFailure::forbidden_code(
            "reauth_required",
            "Please sign in again to do this",
        ));
    }
    Ok(())
}
