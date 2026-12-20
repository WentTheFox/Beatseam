use laravel::db;
use laravel::prelude::*;
use serde_json::{Value, json};

/// Checks that the database answers, as the TS health controller does with `SELECT 1`.
pub async fn show() -> laravel::Result<Json<Value>> {
    db::query!("SELECT 1::bigint").scalar::<i64>().await?;

    Ok(Json(json!({ "status": "ok", "database": "up" })))
}
