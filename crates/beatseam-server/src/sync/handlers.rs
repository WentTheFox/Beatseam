use beatseam_api::sync::{SyncChangesResponseDto, SyncSnapshotResponseDto};
use laravel::container::Inject;
use laravel::http::{Json, Request};

use crate::api_error::ApiFailure;
use crate::auth::middleware::principal;
use crate::http::validate;
use crate::library::service::LibraryState;

pub async fn changes(state: Inject<LibraryState>, request: Request) -> laravel::Result<Json<SyncChangesResponseDto>> {
    let actor = principal(&request)?;
    let query = validate::query_map(&request);
    let since_raw = query
        .get("since")
        .ok_or_else(|| ApiFailure::bad_request("since: Required"))?;
    if since_raw.is_empty() || !since_raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ApiFailure::bad_request("since: Invalid input").into());
    }
    let since: i64 = since_raw
        .parse()
        .map_err(|_| ApiFailure::bad_request("since: Invalid input"))?;
    let limit = validate::parse_limit(&query, 500)?;
    let response = crate::sync::service::changes_since(&state, since, limit, &actor.user.id).await?;
    Ok(Json(response))
}

pub async fn snapshot(state: Inject<LibraryState>, request: Request) -> laravel::Result<Json<SyncSnapshotResponseDto>> {
    let actor = principal(&request)?;
    let query = validate::query_map(&request);
    let after = query.get("after").cloned();
    let limit = validate::parse_limit(&query, 500)?;
    let response = crate::sync::service::snapshot(&state, after, limit, &actor.user.id).await?;
    Ok(Json(response))
}
