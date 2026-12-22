//! Test-only control endpoints, compiled in with the `test-hooks` feature. The conformance adapter
//! drives the running server through these.

use laravel::container::Inject;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::auth::AuthService;

pub fn routes(route: &mut Router) {
    route.get("/__test/clock", clock_now);
    route.post("/__test/clock", set_clock);
    route.get("/__test/setup-token", setup_token);
    route.post("/__test/purge-expired", purge_expired);
    route.post("/__test/scan", scan);
    route.post("/__test/wait-for-scan", wait_for_scan);
    route.post("/__test/compact-sync", compact_sync);
}

async fn clock_now() -> Json<Value> {
    Json(json!({ "nowMs": crate::clock::totp_now_ms() }))
}

async fn set_clock(request: Request) -> laravel::Result<Json<Value>> {
    let body: Value = request.json()?;
    let now_ms = body
        .get("nowMs")
        .and_then(Value::as_i64)
        .or_abort(400)?;
    crate::clock::set_test_now_ms(now_ms);

    Ok(Json(json!({ "nowMs": now_ms })))
}

async fn setup_token(auth: Inject<AuthService>) -> Json<Value> {
    Json(json!({ "token": auth.generated_setup_token() }))
}

async fn purge_expired(auth: Inject<AuthService>) -> laravel::Result<Json<Value>> {
    auth.purge_expired().await?;
    Ok(Json(json!({ "ok": true })))
}

async fn scan(scanner: Inject<crate::scanner::service::ScannerService>) -> laravel::Result<Json<Value>> {
    let summary = scanner.scan_all().await?;
    Ok(Json(serde_json::to_value(summary).unwrap_or_else(|_| json!({}))))
}

async fn wait_for_scan(scanner: Inject<crate::scanner::service::ScannerService>) -> laravel::Result<Json<Value>> {
    scanner.wait_until_settled().await?;
    Ok(Json(json!({ "ok": true })))
}

async fn compact_sync(state: Inject<crate::library::service::LibraryState>) -> laravel::Result<Json<Value>> {
    let removed = crate::sync::service::compact(&state).await?;
    Ok(Json(json!({ "removed": removed })))
}
