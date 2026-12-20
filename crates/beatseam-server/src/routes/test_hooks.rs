//! Test-only control endpoints, compiled in with the `test-hooks` feature. The conformance adapter
//! drives the running server through these.

use laravel::prelude::*;
use serde_json::{Value, json};

pub fn routes(route: &mut Router) {
    route.get("/__test/clock", clock_now);
    route.post("/__test/clock", set_clock);
}

async fn clock_now() -> Json<Value> {
    Json(json!({ "nowMs": crate::clock::now_ms() }))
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
