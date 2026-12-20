use std::sync::Arc;

use beatseam_api::auth::{
    DeviceCodeResultDto, DeviceLookupDto, DeviceTokenSummaryDto, DeviceWaitResultDto,
};
use laravel::db;
use laravel::time::Timestamp;
use tokio::sync::broadcast;

use crate::api_error::ApiFailure;
use crate::auth::crypto::recovery_codes::{generate_user_code, normalize_recovery_code};
use crate::auth::crypto::tokens::{generate_token, hash_token, uuid_v4};
use crate::auth::principal::{Principal, PrincipalKind, dt, ms};
use crate::auth::service::AuthService;
use crate::clock;

const TOKEN_PREFIX: &str = "bpd_";

/// Same code however it's typed: case, dash and spaces don't matter.
fn normalize_user_code(input: &str) -> String {
    let compact = normalize_recovery_code(input);
    if compact.len() == 8 {
        format!("{}-{}", &compact[..4], &compact[4..])
    } else {
        compact
    }
}

pub struct DeviceService {
    auth: Arc<AuthService>,
    decisions: broadcast::Sender<String>,
}

struct GrantRow {
    id: String,
    status: String,
    user_id: Option<String>,
    device_name: String,
    expires_at: Timestamp,
}

impl laravel::db::FromRow for GrantRow {
    fn from_row(row: &db::Row) -> laravel::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            status: row.try_get("status")?,
            user_id: row.try_get("user_id")?,
            device_name: row.try_get("device_name")?,
            expires_at: row.try_get("expires_at")?,
        })
    }
}

#[derive(db::FromRow)]
struct DeviceTokenRow {
    id: String,
    name: String,
    created_at: Timestamp,
    last_used_at: Option<Timestamp>,
}

enum Resolved {
    Done(DeviceWaitResultDto),
    Pending { grant_id: String },
}

impl DeviceService {
    pub fn new(auth: Arc<AuthService>) -> Self {
        let (decisions, _) = broadcast::channel(64);
        Self { auth, decisions }
    }

    pub async fn request_code(
        &self,
        device_name: &str,
        request: &laravel::http::Request,
    ) -> laravel::Result<DeviceCodeResultDto> {
        let device_code = generate_token(32);
        let device_code_hash = hash_token(&device_code);
        let now = clock::now_ms();
        let expires_at_ms = now + self.auth.config().device_code_ttl_ms;
        let expires_at = dt(expires_at_ms);
        let created_at = dt(now);
        let device_name = device_name.to_owned();
        for _ in 0..5 {
            let user_code = generate_user_code();
            let id = uuid_v4();
            let inserted = db::query!(
                "INSERT INTO device_grants (id, device_code_hash, user_code, device_name, expires_at, created_at)
                 VALUES ({id}, {device_code_hash}, {user_code}, {device_name}, {expires_at}, {created_at})"
            )
            .insert()
            .await;
            match inserted {
                Ok(_) => {
                    let origin = self.auth.config().request_origin(request);
                    let expires_in_seconds =
                        (self.auth.config().device_code_ttl_ms as f64 / 1000.0).round();
                    return Ok(DeviceCodeResultDto {
                        verification_uri: format!("{origin}/device?code={user_code}"),
                        device_code,
                        user_code,
                        expires_in_seconds,
                    });
                }
                Err(error) if db::is_unique_violation(&error) => continue,
                Err(error) => return Err(error),
            }
        }
        Err(ApiFailure::conflict("Could not allocate a sign-in code; try again").into())
    }

    pub async fn lookup(&self, user_code: &str) -> laravel::Result<DeviceLookupDto> {
        let grant = self.find_pending(user_code).await?;
        Ok(DeviceLookupDto {
            device_name: grant.device_name,
            requested_at_ms: ms(grant.created_at) as f64,
        })
    }

    pub async fn decide(&self, user_code: &str, approve: bool, user_id: &str) -> laravel::Result<()> {
        let grant = self.find_pending(user_code).await?;
        let grant_id = grant.id.clone();
        let affected = if approve {
            db::query!(
                "UPDATE device_grants SET status = 'approved', user_id = {user_id}
                 WHERE id = {grant_id} AND status = 'pending'"
            )
            .update()
            .await?
        } else {
            db::query!(
                "UPDATE device_grants SET status = 'denied'
                 WHERE id = {grant_id} AND status = 'pending'"
            )
            .update()
            .await?
        };
        if affected != 1 {
            return Err(ApiFailure::not_found("That sign-in request is no longer open").into());
        }
        tracing::info!(
            "{} device sign-in \"{}\" for user {user_id}",
            if approve { "Approved" } else { "Denied" },
            grant.device_name
        );
        let _ = self.decisions.send(grant.id);
        Ok(())
    }

    async fn find_pending(&self, user_code: &str) -> laravel::Result<PendingGrant> {
        let user_code = normalize_user_code(user_code);
        let grant = db::query!(
            "SELECT id, status, expires_at, device_name, created_at FROM device_grants WHERE user_code = {user_code}"
        )
        .select_one_as::<PendingGrant>()
        .await?;
        let now = clock::now_ms();
        let Some(grant) = grant.filter(|grant| grant.status == "pending" && ms(grant.expires_at) > now) else {
            return Err(ApiFailure::not_found("That code is not valid or has expired").into());
        };
        Ok(grant)
    }

    /// Holds the request until the grant is decided or the wait elapses (`pending` - the app just asks again).
    pub async fn wait(&self, device_code: &str) -> laravel::Result<DeviceWaitResultDto> {
        let hash = hash_token(device_code);
        let mut receiver = self.decisions.subscribe();
        let grant_id = match self.resolve(&hash).await? {
            Resolved::Done(result) => return Ok(result),
            Resolved::Pending { grant_id } => grant_id,
        };
        let wait = std::time::Duration::from_millis(self.auth.config().device_wait_ms);
        let _ = tokio::time::timeout(wait, async {
            loop {
                match receiver.recv().await {
                    Ok(id) if id == grant_id => break,
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        })
        .await;
        match self.resolve(&hash).await? {
            Resolved::Done(result) => Ok(result),
            Resolved::Pending { .. } => Ok(DeviceWaitResultDto::Pending),
        }
    }

    async fn resolve(&self, hash: &str) -> laravel::Result<Resolved> {
        let grant = db::query!(
            "SELECT id, status, user_id, device_name, expires_at FROM device_grants WHERE device_code_hash = {hash}"
        )
        .select_one_as::<GrantRow>()
        .await?;
        let now = clock::now_ms();
        let Some(grant) = grant else {
            return Ok(Resolved::Done(DeviceWaitResultDto::Expired));
        };
        if grant.status == "claimed" || ms(grant.expires_at) <= now {
            let id = &grant.id;
            db::query!("DELETE FROM device_grants WHERE id = {id}").delete().await?;
            return Ok(Resolved::Done(DeviceWaitResultDto::Expired));
        }
        if grant.status == "denied" {
            let id = &grant.id;
            db::query!("DELETE FROM device_grants WHERE id = {id}").delete().await?;
            return Ok(Resolved::Done(DeviceWaitResultDto::Denied));
        }
        if grant.status == "pending" || grant.user_id.is_none() {
            return Ok(Resolved::Pending { grant_id: grant.id });
        }

        // Approved: hand the token over exactly once.
        let id = &grant.id;
        let affected = db::query!(
            "UPDATE device_grants SET status = 'claimed' WHERE id = {id} AND status = 'approved'"
        )
        .update()
        .await?;
        if affected != 1 {
            return Ok(Resolved::Done(DeviceWaitResultDto::Expired));
        }
        let token = format!("{TOKEN_PREFIX}{}", generate_token(32));
        let token_hash = hash_token(&token);
        let token_id = uuid_v4();
        let user_id = grant.user_id.clone().unwrap_or_default();
        let name = grant.device_name.clone();
        let created_at = dt(now);
        db::query!(
            "INSERT INTO device_tokens (id, user_id, name, token_hash, created_at)
             VALUES ({token_id}, {user_id}, {name}, {token_hash}, {created_at})"
        )
        .insert()
        .await?;
        db::query!("DELETE FROM device_grants WHERE id = {id}").delete().await?;
        let user = self.auth.principal_user(&user_id).await?;
        let me = self
            .auth
            .me(&Principal {
                kind: PrincipalKind::Device,
                user,
                session_id: None,
                authenticated_at_ms: None,
                device_token_id: None,
            })
            .await?;
        Ok(Resolved::Done(DeviceWaitResultDto::Approved { token, me }))
    }

    pub async fn list_tokens(&self, user_id: &str) -> laravel::Result<Vec<DeviceTokenSummaryDto>> {
        let rows = db::query!(
            "SELECT id, name, created_at, last_used_at FROM device_tokens
             WHERE user_id = {user_id} AND revoked_at IS NULL ORDER BY created_at ASC"
        )
        .select_as::<DeviceTokenRow>()
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| DeviceTokenSummaryDto {
                id: row.id,
                name: row.name,
                created_at_ms: ms(row.created_at) as f64,
                last_used_at_ms: row.last_used_at.map(|at| ms(at) as f64),
            })
            .collect())
    }

    pub async fn revoke_token(&self, user_id: &str, token_id: &str) -> laravel::Result<()> {
        let revoked_at = dt(clock::now_ms());
        let affected = db::query!(
            "UPDATE device_tokens SET revoked_at = {revoked_at}
             WHERE id = {token_id} AND user_id = {user_id} AND revoked_at IS NULL"
        )
        .update()
        .await?;
        if affected == 0 {
            return Err(ApiFailure::not_found("No such device").into());
        }
        Ok(())
    }
}

#[derive(db::FromRow)]
struct PendingGrant {
    id: String,
    status: String,
    expires_at: Timestamp,
    device_name: String,
    created_at: Timestamp,
}
