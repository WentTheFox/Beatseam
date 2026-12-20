use std::sync::Mutex;

use beatseam_api::auth::{
    AuthStatusDto, CreateUserRequestDto, CreateUserResultDto, InviteResultDto, LoginResultDto, MeDto, PasskeySummaryDto,
    RecoveryCodesDto, RoleDto, SessionSummaryDto, SessionVia, SetupRequestDto, TotpSetupDto, UpdateUserRequestDto,
    UserSummaryDto,
};
use laravel::db;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::api_error::ApiFailure;
use crate::auth::config::AuthConfig;
use crate::auth::crypto::password::{burn_password_time, hash_password, verify_password};
use crate::auth::crypto::recovery_codes::{RECOVERY_CODE_COUNT, generate_recovery_codes, hash_recovery_code};
use crate::auth::crypto::secret_box::SecretBox;
use crate::auth::crypto::tokens::{constant_time_equals, generate_token, hash_token, uuid_v4};
use crate::auth::crypto::totp::{generate_totp_secret, totp_uri, verify_totp};
use crate::auth::failure_limiter::FailureLimiter;
use crate::auth::principal::{Principal, PrincipalKind, PrincipalUser, UserRow, dt, ms, parse_role, role_str};
use crate::clock;

const INVALID_CREDENTIALS: &str = "Invalid credentials";

pub struct RequestMeta {
    pub user_agent: Option<String>,
    pub ip: String,
}

pub struct IssuedSession {
    pub token: String,
    pub expires_at_ms: i64,
}

pub struct AuthService {
    pub config: AuthConfig,
    secret_box: SecretBox,
    failures: FailureLimiter,
    generated_setup_token: Mutex<Option<String>>,
}

#[derive(db::FromRow)]
struct PasskeyRow {
    id: String,
    name: String,
    device_type: String,
    backed_up: bool,
    created_at: Timestamp,
    last_used_at: Option<Timestamp>,
}

#[derive(db::FromRow)]
struct SessionRow {
    id: String,
    created_at: Timestamp,
    last_seen_at: Timestamp,
    user_agent: Option<String>,
    ip: Option<String>,
}

#[derive(db::FromRow)]
struct SessionAuthRow {
    id: String,
    expires_at: Timestamp,
    last_seen_at: Timestamp,
    authenticated_at: Timestamp,
    created_at: Timestamp,
    disabled_at: Option<Timestamp>,
    user_id: String,
    username: String,
    display_name: String,
    role: String,
    password_hash: Option<String>,
    totp_enabled_at: Option<Timestamp>,
    has_passkey: bool,
}

impl SessionAuthRow {
    fn to_user(&self) -> UserRow {
        UserRow {
            id: self.user_id.clone(),
            username: self.username.clone(),
            display_name: self.display_name.clone(),
            role: self.role.clone(),
            password_hash: self.password_hash.clone(),
            totp_secret_enc: None,
            totp_enabled_at: self.totp_enabled_at,
            totp_last_step: None,
            disabled_at: self.disabled_at,
            created_at: self.created_at,
            has_passkey: self.has_passkey,
        }
    }
}

#[derive(db::FromRow)]
struct DeviceAuthRow {
    id: String,
    last_used_at: Option<Timestamp>,
    created_at: Timestamp,
    revoked_at: Option<Timestamp>,
    user_id: String,
    username: String,
    display_name: String,
    role: String,
    password_hash: Option<String>,
    totp_enabled_at: Option<Timestamp>,
    disabled_at: Option<Timestamp>,
    user_created_at: Timestamp,
    has_passkey: bool,
}

impl DeviceAuthRow {
    fn to_user(&self) -> UserRow {
        UserRow {
            id: self.user_id.clone(),
            username: self.username.clone(),
            display_name: self.display_name.clone(),
            role: self.role.clone(),
            password_hash: self.password_hash.clone(),
            totp_secret_enc: None,
            totp_enabled_at: self.totp_enabled_at,
            totp_last_step: None,
            disabled_at: self.disabled_at,
            created_at: self.user_created_at,
            has_passkey: self.has_passkey,
        }
    }
}

#[derive(db::FromRow)]
struct InviteAuthRow {
    invite_id: String,
    used_at: Option<Timestamp>,
    expires_at: Timestamp,
    user_id: String,
    username: String,
    display_name: String,
    role: String,
    password_hash: Option<String>,
    totp_enabled_at: Option<Timestamp>,
    disabled_at: Option<Timestamp>,
    user_created_at: Timestamp,
    has_passkey: bool,
}

impl InviteAuthRow {
    fn to_user(&self) -> UserRow {
        UserRow {
            id: self.user_id.clone(),
            username: self.username.clone(),
            display_name: self.display_name.clone(),
            role: self.role.clone(),
            password_hash: self.password_hash.clone(),
            totp_secret_enc: None,
            totp_enabled_at: self.totp_enabled_at,
            totp_last_step: None,
            disabled_at: self.disabled_at,
            created_at: self.user_created_at,
            has_passkey: self.has_passkey,
        }
    }
}

impl AuthService {
    pub fn new(config: AuthConfig) -> Self {
        let secret_box = SecretBox::new(&config.secret_key_material);
        let failures = FailureLimiter::new(config.failure_window_ms);
        Self {
            config,
            secret_box,
            failures,
            generated_setup_token: Mutex::new(None),
        }
    }

    pub fn config(&self) -> &AuthConfig {
        &self.config
    }

    pub fn generated_setup_token(&self) -> Option<String> {
        self.generated_setup_token
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub async fn bootstrap(&self) {
        let enrolled = self.enrolled_user_count().await.unwrap_or(0);
        if enrolled > 0 {
            return;
        }
        if self.config.setup_token.is_some() {
            tracing::warn!("No accounts exist yet: the first person to sign up becomes the admin, and needs BEATSEAM_SETUP_TOKEN for it.");
        } else if self.config.open_setup {
            tracing::warn!("No accounts exist yet, and BEATSEAM_SETUP_TOKEN=none: the first person to open the app and sign up becomes the admin.");
        } else {
            let token = generate_token(32);
            *self
                .generated_setup_token
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(token.clone());
            tracing::warn!(
                "No accounts exist yet. To create the first (admin) account, open the app and enter this setup token: {token}\n  (It is only valid until that account exists, and changes on every restart. Set BEATSEAM_SETUP_TOKEN to choose your own, or BEATSEAM_SETUP_TOKEN=none to skip it on a private network.)"
            );
        }
    }

    // ---------------------------------------------------------------- users

    pub(crate) async fn fetch_user_by_id(&self, id: &str) -> laravel::Result<Option<UserRow>> {
        let row = db::query!(
            "SELECT u.id, u.username, u.display_name, u.role::text AS role, u.password_hash, u.totp_secret_enc,
                    u.totp_enabled_at, u.totp_last_step, u.disabled_at, u.created_at,
                    EXISTS (SELECT 1 FROM credentials c WHERE c.user_id = u.id) AS has_passkey
             FROM users u WHERE u.id = {id}"
        )
        .select_one_as::<UserRow>()
        .await?;
        Ok(row)
    }

    async fn fetch_user_by_id_or_fail(&self, id: &str) -> laravel::Result<UserRow> {
        self.fetch_user_by_id(id)
            .await?
            .ok_or_else(|| ApiFailure::not_found("No such user").into())
    }

    pub async fn principal_user(&self, id: &str) -> laravel::Result<PrincipalUser> {
        Ok(self.fetch_user_by_id_or_fail(id).await?.to_principal_user())
    }

    async fn fetch_user_by_username(&self, username: &str) -> laravel::Result<Option<UserRow>> {
        let row = db::query!(
            "SELECT u.id, u.username, u.display_name, u.role::text AS role, u.password_hash, u.totp_secret_enc,
                    u.totp_enabled_at, u.totp_last_step, u.disabled_at, u.created_at,
                    EXISTS (SELECT 1 FROM credentials c WHERE c.user_id = u.id) AS has_passkey
             FROM users u WHERE u.username = {username}"
        )
        .select_one_as::<UserRow>()
        .await?;
        Ok(row)
    }

    async fn enrolled_user_count(&self) -> laravel::Result<i64> {
        let count: i64 = db::query!(
            "SELECT count(*) FROM users u
             WHERE EXISTS (SELECT 1 FROM credentials c WHERE c.user_id = u.id)
                OR (u.password_hash IS NOT NULL AND u.totp_enabled_at IS NOT NULL)"
        )
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
        Ok(count)
    }

    pub async fn status(&self) -> laravel::Result<AuthStatusDto> {
        let setup_required = self.enrolled_user_count().await? == 0;
        let setup_token_required =
            self.config.setup_token.is_some() || (setup_required && self.generated_setup_token().is_some());
        Ok(AuthStatusDto {
            setup_required,
            setup_token_required,
        })
    }

    pub async fn setup_first_admin(
        &self,
        input: SetupRequestDto,
        meta: RequestMeta,
    ) -> laravel::Result<(PrincipalUser, IssuedSession)> {
        let required = self.config.setup_token.clone().or_else(|| self.generated_setup_token());
        if let Some(required) = required {
            let presented = input.setup_token.as_deref().unwrap_or_default().trim();
            if presented.is_empty() || !constant_time_equals(presented, &required) {
                return Err(ApiFailure::forbidden("A valid setup token is required").into());
            }
        }
        let username = input.username;
        let display_name = input.display_name;
        let now = clock::now_ms();
        let grace_ends = dt(now - self.config.setup_grace_ms);
        let created_at = dt(now);

        let result = db::transaction(async |_tx| {
            db::query!("SELECT pg_advisory_xact_lock(hashtext('beatseam-first-signup'))")
                .statement()
                .await?;
            let enrolled: i64 = db::query!(
                "SELECT count(*) FROM users u
                 WHERE EXISTS (SELECT 1 FROM credentials c WHERE c.user_id = u.id)
                    OR (u.password_hash IS NOT NULL AND u.totp_enabled_at IS NOT NULL)"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
            if enrolled > 0 {
                return Err(ApiFailure::forbidden("Sign-up is closed; ask an admin to create an account for you").into());
            }
            db::query!(
                "DELETE FROM users u
                 WHERE NOT (EXISTS (SELECT 1 FROM credentials c WHERE c.user_id = u.id)
                            OR (u.password_hash IS NOT NULL AND u.totp_enabled_at IS NOT NULL))
                   AND u.created_at < {grace_ends}"
            )
            .delete()
            .await?;
            let any: i64 = db::query!("SELECT count(*) FROM users")
                .scalar::<i64>()
                .await?
                .unwrap_or(0);
            if any > 0 {
                return Err(ApiFailure::forbidden("Another sign-up is in progress; try again in a few minutes").into());
            }
            let id = uuid_v4();
            let role = "ADMIN";
            db::query!(
                "INSERT INTO users (id, username, display_name, role, created_at)
                 VALUES ({id}, {username}, {display_name}, {role}::\"Role\", {created_at})"
            )
            .insert()
            .await?;
            let session = self.create_session(&id, &meta).await?;
            let user = self.fetch_user_by_id_or_fail(&id).await?;
            Ok((user.to_principal_user(), session))
        })
        .await?;

        tracing::info!("First admin account \"{}\" created", result.0.username);
        Ok(result)
    }

    // ---------------------------------------------------------------- sessions

    pub async fn create_session(&self, user_id: &str, meta: &RequestMeta) -> laravel::Result<IssuedSession> {
        let token = generate_token(32);
        let id = hash_token(&token);
        let now = clock::now_ms();
        let expires_at = now + self.config.session_ttl_ms;
        let created_at = dt(now);
        let expires_at_dt = dt(expires_at);
        let user_agent = meta.user_agent.as_deref().map(|agent| agent.chars().take(300).collect::<String>());
        let ip = Some(meta.ip.clone());
        db::query!(
            "INSERT INTO sessions (id, user_id, created_at, expires_at, last_seen_at, authenticated_at, user_agent, ip)
             VALUES ({id}, {user_id}, {created_at}, {expires_at_dt}, {created_at}, {created_at}, {user_agent}, {ip})"
        )
        .insert()
        .await?;
        Ok(IssuedSession {
            token,
            expires_at_ms: expires_at,
        })
    }

    pub async fn revoke_session(&self, user_id: &str, session_id: &str) -> laravel::Result<()> {
        let affected = db::query!("DELETE FROM sessions WHERE id = {session_id} AND user_id = {user_id}")
            .delete()
            .await?;
        if affected == 0 {
            return Err(ApiFailure::not_found("No such session").into());
        }
        Ok(())
    }

    pub async fn revoke_session_by_token(&self, token: &str) -> laravel::Result<()> {
        let id = hash_token(token);
        db::query!("DELETE FROM sessions WHERE id = {id}").delete().await?;
        Ok(())
    }

    pub async fn list_sessions(&self, user_id: &str, current_session_id: Option<&str>) -> laravel::Result<Vec<SessionSummaryDto>> {
        let now = dt(clock::now_ms());
        let rows = db::query!(
            "SELECT id, created_at, last_seen_at, user_agent, ip FROM sessions
             WHERE user_id = {user_id} AND expires_at > {now}
             ORDER BY last_seen_at DESC"
        )
        .select_as::<SessionRow>()
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| SessionSummaryDto {
                current: current_session_id == Some(row.id.as_str()),
                id: row.id,
                created_at_ms: ms(row.created_at) as f64,
                last_seen_at_ms: ms(row.last_seen_at) as f64,
                user_agent: row.user_agent,
                ip: row.ip,
            })
            .collect())
    }

    pub async fn purge_expired(&self) -> laravel::Result<()> {
        let now = clock::now_ms();
        let now_dt = dt(now);
        let week_ago = dt(now - 7 * 24 * 60 * 60_000);
        let quarter_ago = dt(now - 90 * 24 * 60 * 60_000);
        db::query!("DELETE FROM sessions WHERE expires_at < {now_dt}")
            .delete()
            .await?;
        db::query!("DELETE FROM auth_challenges WHERE expires_at < {now_dt}")
            .delete()
            .await?;
        db::query!("DELETE FROM device_grants WHERE expires_at < {now_dt}")
            .delete()
            .await?;
        db::query!("DELETE FROM invites WHERE used_at < {week_ago} OR expires_at < {week_ago}")
            .delete()
            .await?;
        db::query!("DELETE FROM device_tokens WHERE revoked_at < {quarter_ago}")
            .delete()
            .await?;
        Ok(())
    }

    pub async fn authenticate(&self, session_token: Option<&str>, bearer_token: Option<&str>) -> laravel::Result<Option<Principal>> {
        if let Some(bearer) = bearer_token {
            return self.authenticate_device_token(bearer).await;
        }
        if let Some(token) = session_token {
            return self.authenticate_session(token).await;
        }
        Ok(None)
    }

    async fn authenticate_session(&self, token: &str) -> laravel::Result<Option<Principal>> {
        let id = hash_token(token);
        let Some(row) = db::query!(
            "SELECT s.id, s.expires_at, s.last_seen_at, s.authenticated_at, s.created_at,
                    u.id AS user_id, u.username, u.display_name, u.role::text AS role, u.password_hash,
                    u.totp_enabled_at, u.disabled_at,
                    EXISTS (SELECT 1 FROM credentials c WHERE c.user_id = u.id) AS has_passkey
             FROM sessions s JOIN users u ON u.id = s.user_id
             WHERE s.id = {id}"
        )
        .select_one_as::<SessionAuthRow>()
        .await?
        else {
            return Ok(None);
        };
        let now = clock::now_ms();
        if ms(row.expires_at) <= now || row.disabled_at.is_some() {
            return Ok(None);
        }
        let hard_limit = ms(row.created_at) + self.config.session_max_age_ms;
        if now >= hard_limit {
            return Ok(None);
        }
        if now - ms(row.last_seen_at) > 60_000 {
            let extend = ms(row.expires_at) - now < self.config.session_ttl_ms / 2;
            let last_seen = dt(now);
            if extend {
                let expires = dt((now + self.config.session_ttl_ms).min(hard_limit));
                db::query!("UPDATE sessions SET last_seen_at = {last_seen}, expires_at = {expires} WHERE id = {id}")
                    .update()
                    .await?;
            } else {
                db::query!("UPDATE sessions SET last_seen_at = {last_seen} WHERE id = {id}")
                    .update()
                    .await?;
            }
        }
        let user = row.to_user();
        Ok(Some(Principal {
            kind: PrincipalKind::Session,
            user: user.to_principal_user(),
            session_id: Some(row.id),
            authenticated_at_ms: Some(ms(row.authenticated_at)),
            device_token_id: None,
        }))
    }

    async fn authenticate_device_token(&self, token: &str) -> laravel::Result<Option<Principal>> {
        let token_hash = hash_token(token);
        let Some(row) = db::query!(
            "SELECT d.id, d.last_used_at, d.created_at, d.revoked_at,
                    u.id AS user_id, u.username, u.display_name, u.role::text AS role, u.password_hash,
                    u.totp_enabled_at, u.disabled_at, u.created_at AS user_created_at,
                    EXISTS (SELECT 1 FROM credentials c WHERE c.user_id = u.id) AS has_passkey
             FROM device_tokens d JOIN users u ON u.id = d.user_id
             WHERE d.token_hash = {token_hash}"
        )
        .select_one_as::<DeviceAuthRow>()
        .await?
        else {
            return Ok(None);
        };
        let now = clock::now_ms();
        if row.revoked_at.is_some() || row.disabled_at.is_some() {
            return Ok(None);
        }
        let last_used = row.last_used_at.map(ms);
        let idle_reference = last_used.unwrap_or_else(|| ms(row.created_at));
        if now - idle_reference > self.config.device_token_idle_ms {
            return Ok(None);
        }
        if last_used.is_none_or(|last| now - last > 60_000) {
            let last_used_at = dt(now);
            let id = &row.id;
            db::query!("UPDATE device_tokens SET last_used_at = {last_used_at} WHERE id = {id}")
                .update()
                .await?;
        }
        let user = row.to_user();
        Ok(Some(Principal {
            kind: PrincipalKind::Device,
            user: user.to_principal_user(),
            session_id: None,
            authenticated_at_ms: None,
            device_token_id: Some(row.id),
        }))
    }

    pub fn require_fresh_auth(&self, principal: &Principal) -> Result<(), ApiFailure> {
        crate::auth::principal::require_fresh_auth(principal, self.config.fresh_auth_ms, clock::now_ms())
    }

    // ---------------------------------------------------------------- password + TOTP login

    pub async fn login_with_password(
        &self,
        username: &str,
        password: &str,
        meta: &RequestMeta,
    ) -> laravel::Result<LoginResultDto> {
        self.assert_not_locked_out(username, meta)?;
        let user = self.fetch_user_by_username(username).await?;
        let Some(user) = user.filter(|user| {
            user.password_hash.is_some() && user.totp_enabled_at.is_some() && user.disabled_at.is_none()
        }) else {
            burn_password_time(password).await;
            self.record_failure(username, meta);
            tracing::warn!("Failed password sign-in for {} from {}", log_safe(username), meta.ip);
            return Err(ApiFailure::unauthorized(INVALID_CREDENTIALS).into());
        };
        let password_hash = user.password_hash.clone().unwrap_or_default();
        let password_owned = password.to_owned();
        let verified = tokio::task::spawn_blocking(move || verify_password(&password_hash, &password_owned))
            .await
            .unwrap_or(false);
        if !verified {
            self.record_failure(username, meta);
            tracing::warn!("Failed password sign-in for {} from {}", log_safe(username), meta.ip);
            return Err(ApiFailure::unauthorized(INVALID_CREDENTIALS).into());
        }
        let mfa_token = generate_token(32);
        let id = hash_token(&mfa_token);
        let user_id = user.id;
        let data = json!({ "attempts": 0 });
        let expires_at = dt(clock::now_ms() + self.config.mfa_ttl_ms);
        db::query!(
            "INSERT INTO auth_challenges (id, purpose, user_id, data, expires_at)
             VALUES ({id}, 'mfa', {user_id}, {data}, {expires_at})"
        )
        .insert()
        .await?;
        Ok(LoginResultDto::MfaRequired { mfa_token })
    }

    fn assert_not_locked_out(&self, username: &str, meta: &RequestMeta) -> Result<(), ApiFailure> {
        let now = clock::totp_now_ms();
        let blocked = self
            .failures
            .is_blocked(&format!("user:{}", username.to_lowercase()), self.config.max_failures_per_account, now)
            || self
                .failures
                .is_blocked(&format!("ip:{}", meta.ip), self.config.max_failures_per_address, now);
        if blocked {
            return Err(ApiFailure::too_many_requests(
                "Too many failed attempts; wait a few minutes and try again",
            ));
        }
        Ok(())
    }

    fn record_failure(&self, username: &str, meta: &RequestMeta) {
        let now = clock::totp_now_ms();
        self.failures.record_failure(&format!("user:{}", username.to_lowercase()), now);
        self.failures.record_failure(&format!("ip:{}", meta.ip), now);
    }

    pub async fn complete_mfa(
        &self,
        mfa_token: &str,
        code: Option<&str>,
        recovery_code: Option<&str>,
        meta: &RequestMeta,
    ) -> laravel::Result<(PrincipalUser, IssuedSession)> {
        let id = hash_token(mfa_token);
        let challenge = db::query!(
            "SELECT purpose, user_id, data, expires_at FROM auth_challenges WHERE id = {id}"
        )
        .select_one_as::<ChallengeRow>()
        .await?;
        let now = clock::now_ms();
        let Some(challenge) = challenge.filter(|challenge| {
            challenge.purpose == "mfa"
                && challenge.user_id.is_some()
                && ms(challenge.expires_at) > now
        }) else {
            return Err(ApiFailure::unauthorized(INVALID_CREDENTIALS).into());
        };
        let attempts = challenge
            .data
            .as_ref()
            .and_then(|data| data.get("attempts"))
            .and_then(Value::as_i64)
            .unwrap_or(0);
        if attempts >= i64::from(self.config.max_mfa_attempts) {
            db::query!("DELETE FROM auth_challenges WHERE id = {id}").delete().await?;
            return Err(ApiFailure::unauthorized("Too many attempts; sign in again").into());
        }
        let user_id = challenge.user_id.clone().unwrap_or_default();
        let user = self.fetch_user_by_id(&user_id).await?;
        if let Some(user) = &user {
            self.assert_not_locked_out(&user.username, meta)?;
        }
        let ok = match (&user, code, recovery_code) {
            (Some(user), Some(code), _) if user.disabled_at.is_none() => self.accept_totp(&user.id, code).await?,
            (Some(user), _, Some(recovery)) if user.disabled_at.is_none() => {
                self.accept_recovery_code(&user.id, recovery).await?
            }
            _ => false,
        };
        if user.is_none() || !ok {
            if let Some(user) = &user {
                self.record_failure(&user.username, meta);
            }
            let data = json!({ "attempts": attempts + 1 });
            db::query!("UPDATE auth_challenges SET data = {data} WHERE id = {id}")
                .update()
                .await?;
            tracing::warn!("Failed second factor for user {user_id} from {}", meta.ip);
            return Err(ApiFailure::unauthorized(INVALID_CREDENTIALS).into());
        }
        let user = user.expect("checked above");
        db::query!("DELETE FROM auth_challenges WHERE id = {id}").delete().await?;
        self.failures.clear(&format!("user:{}", user.username.to_lowercase()));
        let method = if code.is_some() { "TOTP" } else { "a recovery code" };
        tracing::info!("\"{}\" signed in with password + {method}", user.username);
        let session = self.create_session(&user.id, meta).await?;
        Ok((user.to_principal_user(), session))
    }

    async fn accept_totp(&self, user_id: &str, code: &str) -> laravel::Result<bool> {
        let row = db::query!(
            "SELECT totp_secret_enc, totp_enabled_at, totp_last_step FROM users WHERE id = {user_id}"
        )
        .select_one_as::<TotpUserRow>()
        .await?;
        let Some(row) = row else {
            return Ok(false);
        };
        let (Some(encrypted), Some(_)) = (row.totp_secret_enc, row.totp_enabled_at) else {
            return Ok(false);
        };
        let Ok(secret) = self.secret_box.open(&encrypted) else {
            return Ok(false);
        };
        let last_step = row.totp_last_step.map(i64::from);
        let Some(step) = verify_totp(&secret, code, clock::totp_now_ms(), last_step) else {
            return Ok(false);
        };
        let step = i32::try_from(step).unwrap_or(i32::MAX);
        let affected = db::query!(
            "UPDATE users SET totp_last_step = {step}
             WHERE id = {user_id} AND (totp_last_step IS NULL OR totp_last_step < {step})"
        )
        .update()
        .await?;
        Ok(affected == 1)
    }

    async fn accept_recovery_code(&self, user_id: &str, code: &str) -> laravel::Result<bool> {
        let code_hash = hash_recovery_code(code);
        let used_at = dt(clock::now_ms());
        let affected = db::query!(
            "UPDATE recovery_codes SET used_at = {used_at}
             WHERE user_id = {user_id} AND code_hash = {code_hash} AND used_at IS NULL"
        )
        .update()
        .await?;
        Ok(affected == 1)
    }

    // ---------------------------------------------------------------- the signed-in user's own account

    pub async fn me(&self, principal: &Principal) -> laravel::Result<MeDto> {
        let user_id = &principal.user.id;
        let user = self.fetch_user_by_id_or_fail(user_id).await?;
        let passkeys = db::query!(
            "SELECT id, name, device_type, backed_up, created_at, last_used_at
             FROM credentials WHERE user_id = {user_id} ORDER BY created_at ASC"
        )
        .select_as::<PasskeyRow>()
        .await?;
        let recovery_codes_remaining: i64 = db::query!(
            "SELECT count(*) FROM recovery_codes WHERE user_id = {user_id} AND used_at IS NULL"
        )
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
        let now = clock::now_ms();
        let fresh_until_ms = if principal.kind == PrincipalKind::Session {
            principal
                .authenticated_at_ms
                .map(|at| (at + self.config.fresh_auth_ms) as f64)
        } else {
            None
        };
        let role = user.role_dto();
        let enrolled = user.is_enrolled();
        let has_password = user.password_hash.is_some();
        let totp_enabled = user.totp_enabled_at.is_some();
        Ok(MeDto {
            id: user.id,
            username: user.username,
            display_name: user.display_name,
            role,
            enrolled,
            has_password,
            totp_enabled,
            passkeys: passkeys
                .into_iter()
                .map(|passkey| PasskeySummaryDto {
                    id: passkey.id,
                    name: passkey.name,
                    device_type: passkey.device_type,
                    backed_up: passkey.backed_up,
                    created_at_ms: ms(passkey.created_at) as f64,
                    last_used_at_ms: passkey.last_used_at.map(|at| ms(at) as f64),
                })
                .collect(),
            recovery_codes_remaining: u64::try_from(recovery_codes_remaining).unwrap_or(0),
            authenticated_at_ms: principal.authenticated_at_ms.map(|at| at as f64),
            fresh_until_ms,
            server_time_ms: now as f64,
            via: match principal.kind {
                PrincipalKind::Session => SessionVia::Session,
                PrincipalKind::Device => SessionVia::Device,
            },
        })
    }

    pub async fn revoke_other_sessions(&self, user_id: &str, keep_session_id: Option<&str>) -> laravel::Result<()> {
        if let Some(keep) = keep_session_id {
            db::query!("DELETE FROM sessions WHERE user_id = {user_id} AND id <> {keep}")
                .delete()
                .await?;
        } else {
            db::query!("DELETE FROM sessions WHERE user_id = {user_id}")
                .delete()
                .await?;
        }
        Ok(())
    }

    pub async fn set_password(&self, user_id: &str, password: &str) -> laravel::Result<()> {
        let password_owned = password.to_owned();
        let password_hash = tokio::task::spawn_blocking(move || hash_password(&password_owned))
            .await
            .map_err(|error| ApiFailure::bad_request(format!("password: {error}")))?
            .map_err(|error| ApiFailure::bad_request(format!("password: {error}")))?;
        db::query!("UPDATE users SET password_hash = {password_hash} WHERE id = {user_id}")
            .update()
            .await?;
        Ok(())
    }

    pub async fn begin_totp(&self, user_id: &str) -> laravel::Result<TotpSetupDto> {
        let user = self.fetch_user_by_id_or_fail(user_id).await?;
        if user.totp_enabled_at.is_some() {
            return Err(ApiFailure::conflict(
                "Two-factor authentication is already on; turn it off first to set it up again",
            )
            .into());
        }
        let secret = generate_totp_secret();
        let sealed = self.secret_box.seal(&secret);
        db::query!("UPDATE users SET totp_secret_enc = {sealed}, totp_last_step = NULL WHERE id = {user_id}")
            .update()
            .await?;
        Ok(TotpSetupDto {
            otpauth_uri: totp_uri(&secret, &user.username, self.config.rp_name),
            secret,
        })
    }

    pub async fn enable_totp(&self, user_id: &str, code: &str) -> laravel::Result<RecoveryCodesDto> {
        let user = self.fetch_user_by_id_or_fail(user_id).await?;
        if user.totp_enabled_at.is_some() {
            return Err(ApiFailure::conflict("Two-factor authentication is already on").into());
        }
        let Some(encrypted) = user.totp_secret_enc else {
            return Err(ApiFailure::bad_request("Start setup first").into());
        };
        let Ok(secret) = self.secret_box.open(&encrypted) else {
            return Err(ApiFailure::bad_request("Start setup first").into());
        };
        let Some(step) = verify_totp(&secret, code, clock::totp_now_ms(), None) else {
            return Err(ApiFailure::bad_request(
                "That code is not right; check the clock on your device and try again",
            )
            .into());
        };
        let step = i32::try_from(step).unwrap_or(i32::MAX);
        let now = dt(clock::now_ms());
        db::query!(
            "UPDATE users SET totp_enabled_at = {now}, totp_last_step = {step} WHERE id = {user_id}"
        )
        .update()
        .await?;
        let unused: i64 = db::query!(
            "SELECT count(*) FROM recovery_codes WHERE user_id = {user_id} AND used_at IS NULL"
        )
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
        let recovery_codes = if unused > 0 {
            Vec::new()
        } else {
            self.replace_recovery_codes(user_id).await?
        };
        Ok(RecoveryCodesDto { recovery_codes })
    }

    pub async fn disable_totp(&self, user_id: &str, code: &str) -> laravel::Result<()> {
        let user = self.fetch_user_by_id_or_fail(user_id).await?;
        if user.totp_enabled_at.is_none() {
            return Err(ApiFailure::conflict("Two-factor authentication is not on").into());
        }
        if !user.has_passkey {
            return Err(ApiFailure::conflict("Add a passkey first; otherwise you could no longer sign in").into());
        }
        if !self.accept_totp(user_id, code).await? {
            return Err(ApiFailure::bad_request("That code is not right").into());
        }
        db::query!(
            "UPDATE users SET totp_enabled_at = NULL, totp_secret_enc = NULL, totp_last_step = NULL WHERE id = {user_id}"
        )
        .update()
        .await?;
        Ok(())
    }

    pub async fn replace_recovery_codes(&self, user_id: &str) -> laravel::Result<Vec<String>> {
        let codes = generate_recovery_codes(RECOVERY_CODE_COUNT);
        let hashes: Vec<String> = codes.iter().map(|code| hash_recovery_code(code)).collect();
        let user_id_owned = user_id.to_owned();
        db::transaction(async |_tx| {
            db::query!("DELETE FROM recovery_codes WHERE user_id = {user_id_owned}")
                .delete()
                .await?;
            for code_hash in &hashes {
                let id = uuid_v4();
                db::query!(
                    "INSERT INTO recovery_codes (id, user_id, code_hash) VALUES ({id}, {user_id_owned}, {code_hash})"
                )
                .insert()
                .await?;
            }
            Ok(())
        })
        .await?;
        Ok(codes)
    }

    // ---------------------------------------------------------------- passkey helpers

    pub async fn fetch_credentials_for_user(&self, user_id: &str) -> laravel::Result<Vec<(String, Vec<String>)>> {
        #[derive(db::FromRow)]
        struct CredRow {
            id: String,
            #[db(json)]
            transports: Option<Vec<String>>,
        }
        let rows = db::query!(
            "SELECT id, array_to_json(transports) AS transports FROM credentials WHERE user_id = {user_id} ORDER BY created_at ASC"
        )
        .select_as::<CredRow>()
        .await?;
        Ok(rows.into_iter().map(|row| (row.id, row.transports.unwrap_or_default())).collect())
    }

    // ---------------------------------------------------------------- admin: users and invites

    pub async fn list_users(&self) -> laravel::Result<Vec<UserSummaryDto>> {
        let users = db::query!(
            "SELECT u.id, u.username, u.display_name, u.role::text AS role, u.password_hash, u.totp_secret_enc,
                    u.totp_enabled_at, u.totp_last_step, u.disabled_at, u.created_at,
                    EXISTS (SELECT 1 FROM credentials c WHERE c.user_id = u.id) AS has_passkey
             FROM users u ORDER BY u.created_at ASC"
        )
        .select_as::<UserRow>()
        .await?;
        Ok(users.iter().map(to_user_summary).collect())
    }

    pub async fn create_user(
        &self,
        input: CreateUserRequestDto,
        created_by_id: &str,
    ) -> laravel::Result<CreateUserResultDto> {
        if self.fetch_user_by_username(&input.username).await?.is_some() {
            return Err(ApiFailure::conflict("That username is taken").into());
        }
        let id = uuid_v4();
        let username = input.username;
        let display_name = input.display_name;
        let role = role_str(input.role);
        let created_at = dt(clock::now_ms());
        let inserted = db::query!(
            "INSERT INTO users (id, username, display_name, role, created_at)
             VALUES ({id}, {username}, {display_name}, {role}::\"Role\", {created_at})"
        )
        .insert()
        .await;
        match inserted {
            Ok(_) => {}
            Err(error) if db::is_unique_violation(&error) => {
                return Err(ApiFailure::conflict("That username is taken").into());
            }
            Err(error) => return Err(error),
        }
        let user = self.fetch_user_by_id_or_fail(&id).await?;
        tracing::info!(
            "Admin {created_by_id} created user \"{}\" ({})",
            user.username,
            role_str(user.role_dto())
        );
        let invite = self.create_invite(&user.id, created_by_id).await?;
        Ok(CreateUserResultDto {
            user: to_user_summary(&user),
            invite,
        })
    }

    pub async fn create_invite(&self, user_id: &str, created_by_id: &str) -> laravel::Result<InviteResultDto> {
        self.fetch_user_by_id_or_fail(user_id).await?;
        let token = generate_token(32);
        let token_hash = hash_token(&token);
        let id = uuid_v4();
        let expires_at_ms = clock::now_ms() + self.config.invite_ttl_ms;
        let expires_at = dt(expires_at_ms);
        let created_at = dt(clock::now_ms());
        let created_by = Some(created_by_id.to_owned());
        db::transaction(async |_tx| {
            db::query!("DELETE FROM invites WHERE user_id = {user_id} AND used_at IS NULL")
                .delete()
                .await?;
            db::query!(
                "INSERT INTO invites (id, token_hash, user_id, created_by_id, expires_at, created_at)
                 VALUES ({id}, {token_hash}, {user_id}, {created_by}, {expires_at}, {created_at})"
            )
            .insert()
            .await?;
            Ok(())
        })
        .await?;
        Ok(InviteResultDto {
            invite_token: token,
            expires_at_ms: expires_at_ms as f64,
        })
    }

    pub async fn redeem_invite(
        &self,
        token: &str,
        meta: &RequestMeta,
    ) -> laravel::Result<(PrincipalUser, IssuedSession)> {
        let token_hash = hash_token(token);
        let invite = db::query!(
            "SELECT i.id AS invite_id, i.used_at, i.expires_at,
                    u.id AS user_id, u.username, u.display_name, u.role::text AS role, u.password_hash,
                    u.totp_enabled_at, u.disabled_at, u.created_at AS user_created_at,
                    EXISTS (SELECT 1 FROM credentials c WHERE c.user_id = u.id) AS has_passkey
             FROM invites i JOIN users u ON u.id = i.user_id
             WHERE i.token_hash = {token_hash}"
        )
        .select_one_as::<InviteAuthRow>()
        .await?;
        let now = clock::now_ms();
        let invalid = "This link is invalid, expired or already used; ask an admin for a new one";
        let Some(invite) = invite.filter(|invite| {
            invite.used_at.is_none() && ms(invite.expires_at) > now && invite.disabled_at.is_none()
        }) else {
            return Err(ApiFailure::unauthorized(invalid).into());
        };
        let used_at = dt(now);
        let invite_id = invite.invite_id.clone();
        let affected = db::query!(
            "UPDATE invites SET used_at = {used_at} WHERE id = {invite_id} AND used_at IS NULL"
        )
        .update()
        .await?;
        if affected != 1 {
            return Err(ApiFailure::unauthorized(invalid).into());
        }
        tracing::info!("\"{}\" opened an enrollment link", invite.username);
        let user = invite.to_user();
        let session = self.create_session(&user.id, meta).await?;
        Ok((user.to_principal_user(), session))
    }

    pub async fn update_user(
        &self,
        user_id: &str,
        patch: UpdateUserRequestDto,
        actor_id: &str,
    ) -> laravel::Result<UserSummaryDto> {
        let target = self.fetch_user_by_id_or_fail(user_id).await?;
        let loses_admin = target.role.eq_ignore_ascii_case("ADMIN")
            && target.disabled_at.is_none()
            && (patch.role == Some(RoleDto::User) || patch.disabled == Some(true));
        let display_name = patch.display_name.clone();
        let role = patch.role.map(role_str);
        let disabled = patch.disabled;
        let user_id_owned = user_id.to_owned();
        let updated = db::transaction(async |_tx| {
            db::query!("SELECT pg_advisory_xact_lock(hashtext('beatseam:admin-roster'))")
                .statement()
                .await?;
            if loses_admin {
                let others: i64 = db::query!(
                    "SELECT count(*) FROM users WHERE id <> {user_id_owned} AND role = 'ADMIN' AND disabled_at IS NULL"
                )
                .scalar::<i64>()
                .await?
                .unwrap_or(0);
                if others == 0 {
                    return Err(ApiFailure::conflict("There must always be at least one active admin").into());
                }
            }
            if let Some(display_name) = &display_name {
                db::query!("UPDATE users SET display_name = {display_name} WHERE id = {user_id_owned}")
                    .update()
                    .await?;
            }
            if let Some(role) = role {
                db::query!("UPDATE users SET role = {role}::\"Role\" WHERE id = {user_id_owned}")
                    .update()
                    .await?;
            }
            match disabled {
                Some(true) => {
                    let disabled_at = dt(clock::now_ms());
                    db::query!("UPDATE users SET disabled_at = {disabled_at} WHERE id = {user_id_owned}")
                        .update()
                        .await?;
                }
                Some(false) => {
                    db::query!("UPDATE users SET disabled_at = NULL WHERE id = {user_id_owned}")
                        .update()
                        .await?;
                }
                None => {}
            }
            let row = db::query!(
                "SELECT u.id, u.username, u.display_name, u.role::text AS role, u.password_hash, u.totp_secret_enc,
                        u.totp_enabled_at, u.totp_last_step, u.disabled_at, u.created_at,
                        EXISTS (SELECT 1 FROM credentials c WHERE c.user_id = u.id) AS has_passkey
                 FROM users u WHERE u.id = {user_id_owned}"
            )
            .select_one_as::<UserRow>()
            .await?
            .ok_or_else(|| ApiFailure::not_found("No such user"))?;
            Ok(row)
        })
        .await?;
        if disabled == Some(true) {
            db::query!("DELETE FROM sessions WHERE user_id = {user_id}").delete().await?;
            tracing::info!("Admin {actor_id} disabled \"{}\"", updated.username);
        }
        Ok(to_user_summary(&updated))
    }
}

#[derive(db::FromRow)]
struct ChallengeRow {
    purpose: String,
    user_id: Option<String>,
    data: Option<Value>,
    expires_at: Timestamp,
}

#[derive(db::FromRow)]
struct TotpUserRow {
    totp_secret_enc: Option<String>,
    totp_enabled_at: Option<Timestamp>,
    totp_last_step: Option<i32>,
}

fn to_user_summary(user: &UserRow) -> UserSummaryDto {
    UserSummaryDto {
        id: user.id.clone(),
        username: user.username.clone(),
        display_name: user.display_name.clone(),
        role: parse_role(&user.role),
        disabled: user.disabled_at.is_some(),
        enrolled: user.is_enrolled(),
        created_at_ms: ms(user.created_at) as f64,
    }
}

fn log_safe(value: &str) -> String {
    let truncated: String = value.chars().take(64).collect();
    serde_json::to_string(&truncated).unwrap_or_else(|_| "\"\"".to_owned())
}
