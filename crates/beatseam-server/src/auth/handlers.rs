use beatseam_api::auth::{
    AuthStatusDto, CreateUserResultDto, DeviceApproveRequestDto, DeviceCodeResultDto, DeviceLookupDto,
    DeviceTokenSummaryDto, DeviceWaitResultDto, InviteResultDto, LoginResultDto, MeDto, PasskeySummaryDto,
    RecoveryCodesDto, SessionSummaryDto, TotpSetupDto, UserSummaryDto,
};
use laravel::container::Inject;
use laravel::cookie::{Cookie, SameSite};
use laravel::http::{Created, IntoResponse, Json, NoContent, Request, Response, StatusCode};
use laravel::prelude::*;
use serde_json::Value;

use crate::api_error::ApiFailure;
use crate::auth::AuthConfig;
use crate::auth::config::SESSION_COOKIE;
use crate::auth::device::DeviceService;
use crate::auth::middleware::{principal, request_meta};
use crate::auth::principal::{Principal, PrincipalKind, PrincipalUser, ts};
use crate::auth::service::{AuthService, IssuedSession};
use crate::clock;
use crate::http::validate;

fn start_session(config: &AuthConfig, request: &Request, response: Response, session: &IssuedSession) -> Response {
    let cookie = Cookie::new(SESSION_COOKIE, session.token.clone())
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(config.secure_cookies(request))
        .path("/")
        .expires(ts(session.expires_at_ms));
    response.with_cookie(cookie)
}

fn clear_session(response: Response) -> Response {
    response.without_cookie(Cookie::new(SESSION_COOKIE, "").path("/"))
}

async fn signed_in(
    auth: &AuthService,
    request: &Request,
    user: PrincipalUser,
    session: IssuedSession,
    status: StatusCode,
) -> laravel::Result<Response> {
    let me = auth
        .me(&Principal {
            kind: PrincipalKind::Session,
            user,
            session_id: None,
            authenticated_at_ms: Some(clock::now_ms()),
            device_token_id: None,
        })
        .await?;
    let response = (status, Json(me)).into_response();
    Ok(start_session(auth.config(), request, response, &session))
}

pub async fn status(auth: Inject<AuthService>) -> laravel::Result<Json<AuthStatusDto>> {
    Ok(Json(auth.status().await?))
}

pub async fn setup(auth: Inject<AuthService>, request: Request) -> laravel::Result<Response> {
    let input = validate::parse_setup_request(&request)?;
    let (user, session) = auth.setup_first_admin(input, request_meta(&request)).await?;
    signed_in(&auth, &request, user, session, StatusCode::CREATED).await
}

pub async fn redeem_invite(auth: Inject<AuthService>, request: Request) -> laravel::Result<Response> {
    let input = validate::parse_redeem_invite_request(&request)?;
    let (user, session) = auth.redeem_invite(&input.invite_token, &request_meta(&request)).await?;
    signed_in(&auth, &request, user, session, StatusCode::OK).await
}

pub async fn login_password(auth: Inject<AuthService>, request: Request) -> laravel::Result<Json<LoginResultDto>> {
    let (username, password) = validate::parse_password_login_request(&request)?;
    let result = auth
        .login_with_password(&username, &password, &request_meta(&request))
        .await?;
    Ok(Json(result))
}

pub async fn login_totp(auth: Inject<AuthService>, request: Request) -> laravel::Result<Response> {
    let input = validate::parse_totp_login_request(&request)?;
    let (user, session) = auth
        .complete_mfa(
            &input.mfa_token,
            input.code.as_deref(),
            input.recovery_code.as_deref(),
            &request_meta(&request),
        )
        .await?;
    let me = auth
        .me(&Principal {
            kind: PrincipalKind::Session,
            user,
            session_id: None,
            authenticated_at_ms: Some(clock::now_ms()),
            device_token_id: None,
        })
        .await?;
    let response = (StatusCode::OK, Json(LoginResultDto::Ok { me })).into_response();
    Ok(start_session(auth.config(), &request, response, &session))
}

pub async fn device_code(
    devices: Inject<DeviceService>,
    request: Request,
) -> laravel::Result<Created<DeviceCodeResultDto>> {
    let input = validate::parse_device_code_request(&request)?;
    let result = devices.request_code(&input.device_name, &request).await?;
    Ok(Created(result))
}

pub async fn device_wait(
    devices: Inject<DeviceService>,
    request: Request,
) -> laravel::Result<Json<DeviceWaitResultDto>> {
    let input = validate::parse_device_wait_request(&request)?;
    Ok(Json(devices.wait(&input.device_code).await?))
}

pub async fn device_lookup(devices: Inject<DeviceService>, request: Request) -> laravel::Result<Json<DeviceLookupDto>> {
    let user_code = validate::query_param(&request, "userCode").unwrap_or_default();
    Ok(Json(devices.lookup(&user_code).await?))
}

pub async fn device_approve(
    devices: Inject<DeviceService>,
    auth: Inject<AuthService>,
    request: Request,
) -> laravel::Result<NoContent> {
    let actor = principal(&request)?;
    auth.require_fresh_auth(&actor)?;
    let input: DeviceApproveRequestDto = validate::parse_device_approve_request(&request)?;
    devices.decide(&input.user_code, input.approve, &actor.user.id).await?;
    Ok(NoContent)
}

pub async fn devices_list(
    devices: Inject<DeviceService>,
    request: Request,
) -> laravel::Result<Json<Vec<DeviceTokenSummaryDto>>> {
    let actor = principal(&request)?;
    Ok(Json(devices.list_tokens(&actor.user.id).await?))
}

pub async fn device_revoke(
    Params(id): Params<String>,
    devices: Inject<DeviceService>,
    request: Request,
) -> laravel::Result<NoContent> {
    let actor = principal(&request)?;
    devices.revoke_token(&actor.user.id, &id).await?;
    Ok(NoContent)
}

pub async fn logout(auth: Inject<AuthService>, request: Request) -> laravel::Result<Response> {
    let actor = principal(&request)?;
    if let Some(session_id) = &actor.session_id {
        let _ = auth.revoke_session(&actor.user.id, session_id).await;
    }
    Ok(clear_session(NoContent.into_response()))
}

pub async fn me(auth: Inject<AuthService>, request: Request) -> laravel::Result<Json<MeDto>> {
    let actor = principal(&request)?;
    Ok(Json(auth.me(&actor).await?))
}

pub async fn revoke_own_token(
    devices: Inject<DeviceService>,
    request: Request,
) -> laravel::Result<NoContent> {
    let actor = principal(&request)?;
    let Some(token_id) = actor.device_token_id.as_deref().filter(|_| actor.kind == PrincipalKind::Device) else {
        return Err(ApiFailure::bad_request(
            "Only an app signed in with a device token can sign itself out this way",
        )
        .into());
    };
    devices.revoke_token(&actor.user.id, token_id).await?;
    Ok(NoContent)
}

pub async fn set_password(auth: Inject<AuthService>, request: Request) -> laravel::Result<NoContent> {
    let actor = principal(&request)?;
    auth.require_fresh_auth(&actor)?;
    let input = validate::parse_set_password_request(&request)?;
    auth.set_password(&actor.user.id, &input.password).await?;
    auth.revoke_other_sessions(&actor.user.id, actor.session_id.as_deref())
        .await?;
    Ok(NoContent)
}

pub async fn begin_totp(auth: Inject<AuthService>, request: Request) -> laravel::Result<Created<TotpSetupDto>> {
    let actor = principal(&request)?;
    auth.require_fresh_auth(&actor)?;
    Ok(Created(auth.begin_totp(&actor.user.id).await?))
}

pub async fn enable_totp(
    auth: Inject<AuthService>,
    request: Request,
) -> laravel::Result<Created<RecoveryCodesDto>> {
    let actor = principal(&request)?;
    auth.require_fresh_auth(&actor)?;
    let input = validate::parse_totp_code_request(&request)?;
    Ok(Created(auth.enable_totp(&actor.user.id, &input.code).await?))
}

pub async fn disable_totp(auth: Inject<AuthService>, request: Request) -> laravel::Result<NoContent> {
    let actor = principal(&request)?;
    auth.require_fresh_auth(&actor)?;
    let input = validate::parse_totp_code_request(&request)?;
    auth.disable_totp(&actor.user.id, &input.code).await?;
    auth.revoke_other_sessions(&actor.user.id, actor.session_id.as_deref())
        .await?;
    Ok(NoContent)
}

pub async fn regenerate_recovery_codes(
    auth: Inject<AuthService>,
    request: Request,
) -> laravel::Result<Created<RecoveryCodesDto>> {
    let actor = principal(&request)?;
    auth.require_fresh_auth(&actor)?;
    let recovery_codes = auth.replace_recovery_codes(&actor.user.id).await?;
    auth.revoke_other_sessions(&actor.user.id, actor.session_id.as_deref())
        .await?;
    Ok(Created(RecoveryCodesDto { recovery_codes }))
}

pub async fn sessions(
    auth: Inject<AuthService>,
    request: Request,
) -> laravel::Result<Json<Vec<SessionSummaryDto>>> {
    let actor = principal(&request)?;
    Ok(Json(
        auth.list_sessions(&actor.user.id, actor.session_id.as_deref()).await?,
    ))
}

pub async fn revoke_session(
    Params(id): Params<String>,
    auth: Inject<AuthService>,
    request: Request,
) -> laravel::Result<NoContent> {
    let actor = principal(&request)?;
    auth.revoke_session(&actor.user.id, &id).await?;
    Ok(NoContent)
}

pub async fn passkey_register_options(
    auth: Inject<AuthService>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let actor = principal(&request)?;
    auth.require_fresh_auth(&actor)?;
    let options = crate::auth::passkey::registration_options(&auth, &actor.user.id, &request)
        .await
        ?;
    Ok(Json(options))
}

pub async fn passkey_register_verify(
    auth: Inject<AuthService>,
    request: Request,
) -> laravel::Result<Created<PasskeySummaryDto>> {
    let actor = principal(&request)?;
    auth.require_fresh_auth(&actor)?;
    let (response, name) = validate::parse_passkey_register_verify_request(&request)?;
    let summary = crate::auth::passkey::verify_registration(&auth, &actor.user.id, response, name, &request)
        .await
        ?;
    Ok(Created(summary))
}

pub async fn passkey_rename(
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Json<PasskeySummaryDto>> {
    let actor = principal(&request)?;
    let input = validate::parse_passkey_rename_request(&request)?;
    let summary = crate::auth::passkey::rename(&actor.user.id, &id, &input.name)
        .await
        ?;
    Ok(Json(summary))
}

pub async fn passkey_remove(
    Params(id): Params<String>,
    auth: Inject<AuthService>,
    request: Request,
) -> laravel::Result<NoContent> {
    let actor = principal(&request)?;
    auth.require_fresh_auth(&actor)?;
    crate::auth::passkey::remove(&actor.user.id, &id)
        .await
        ?;
    auth.revoke_other_sessions(&actor.user.id, actor.session_id.as_deref())
        .await?;
    Ok(NoContent)
}

pub async fn passkey_login_options(
    auth: Inject<AuthService>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let value = crate::auth::passkey::authentication_options(&auth, &request)
        .await
        ?;
    Ok(Json(value))
}

pub async fn passkey_login_verify(
    auth: Inject<AuthService>,
    request: Request,
) -> laravel::Result<Response> {
    let (challenge_id, response) = validate::parse_passkey_login_verify_request(&request)?;
    let (user, session) = crate::auth::passkey::verify_authentication(
        &auth,
        &challenge_id,
        response,
        &request,
        request_meta(&request),
    )
    .await
    ?;
    signed_in(&auth, &request, user, session, StatusCode::OK).await
}

// ---- Admin user management

pub async fn users_list(auth: Inject<AuthService>) -> laravel::Result<Json<Vec<UserSummaryDto>>> {
    Ok(Json(auth.list_users().await?))
}

pub async fn users_create(auth: Inject<AuthService>, request: Request) -> laravel::Result<Created<CreateUserResultDto>> {
    let actor = principal(&request)?;
    auth.require_fresh_auth(&actor)?;
    let input = validate::parse_create_user_request(&request)?;
    Ok(Created(auth.create_user(input, &actor.user.id).await?))
}

pub async fn users_update(
    Params(id): Params<String>,
    auth: Inject<AuthService>,
    request: Request,
) -> laravel::Result<Json<UserSummaryDto>> {
    let actor = principal(&request)?;
    auth.require_fresh_auth(&actor)?;
    let input = validate::parse_update_user_request(&request)?;
    Ok(Json(auth.update_user(&id, input, &actor.user.id).await?))
}

pub async fn users_invite(
    Params(id): Params<String>,
    auth: Inject<AuthService>,
    request: Request,
) -> laravel::Result<Created<InviteResultDto>> {
    let actor = principal(&request)?;
    auth.require_fresh_auth(&actor)?;
    Ok(Created(auth.create_invite(&id, &actor.user.id).await?))
}
