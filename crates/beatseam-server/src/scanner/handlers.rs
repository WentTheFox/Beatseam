use beatseam_api::{Page, ScanFailureDto, ScanJobDto, ScanStatusDto};
use laravel::container::Inject;
use laravel::http::{Created, IntoResponse, Json, Request, Response, StatusCode};
use laravel::http::sse::{Event, EventStream};
use serde_json::{Value, json};
use tokio::sync::broadcast;

use crate::api_error::ApiFailure;
use crate::http::validate;
use crate::library::handlers::file_id_from_key;
use crate::scanner::service::ScannerService;

fn parse_job_state(request: &Request) -> Result<String, ApiFailure> {
    let state = validate::query_param(request, "state").unwrap_or_else(|| "SKIPPED".to_owned());
    if matches!(state.as_str(), "PENDING" | "RUNNING" | "DONE" | "SKIPPED") {
        Ok(state)
    } else {
        Err(ApiFailure::bad_request("state: Invalid enum value"))
    }
}

pub async fn status(scanner: Inject<ScannerService>) -> laravel::Result<Json<ScanStatusDto>> {
    Ok(Json(scanner.status().await?))
}

pub async fn start(scanner: Inject<ScannerService>) -> laravel::Result<Response> {
    let task_scanner = scanner.clone();
    laravel::task::background(async move {
        if let Err(error) = task_scanner.scan_all().await {
            tracing::error!("Scan failed: {error}");
        }
        Ok(())
    })?;
    let mut current = scanner.status().await?;
    current.running = true;
    Ok((StatusCode::ACCEPTED, Json(current)).into_response())
}

pub async fn events(scanner: Inject<ScannerService>) -> EventStream {
    let mut receiver = scanner.subscribe();
    EventStream::channel(async move |sse| {
        loop {
            match receiver.recv().await {
                Ok(()) => {
                    sse.send(Event::new("changed", "")).await?;
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    sse.send(Event::new("changed", "")).await?;
                }
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
        Ok(())
    })
}

pub async fn jobs(scanner: Inject<ScannerService>, request: Request) -> laravel::Result<Json<Page<ScanJobDto>>> {
    let state = parse_job_state(&request)?;
    let query = validate::query_map(&request);
    let limit = validate::parse_limit(&query, 100)?;
    let cursor = query.get("cursor").filter(|value| !value.is_empty()).cloned();
    let (items, next_cursor) = scanner.list_jobs(&state, limit, cursor).await?;
    Ok(Json(Page { items, next_cursor }))
}

pub async fn failures(scanner: Inject<ScannerService>, request: Request) -> laravel::Result<Json<Vec<ScanFailureDto>>> {
    let query = validate::query_map(&request);
    let limit = validate::parse_limit(&query, 100)?;
    let track_id = match validate::query_param(&request, "trackId") {
        Some(key) => Some(file_id_from_key(&key)?),
        None => None,
    };
    Ok(Json(scanner.list_failures(limit, track_id).await?))
}

pub async fn retry(scanner: Inject<ScannerService>, request: Request) -> laravel::Result<Created<Value>> {
    let track_id = match validate::query_param(&request, "trackId") {
        Some(key) => Some(file_id_from_key(&key)?),
        None => None,
    };
    let requeued = scanner.retry_skipped(track_id).await?;
    Ok(Created(json!({ "requeued": requeued })))
}
