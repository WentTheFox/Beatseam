use laravel::testing::prelude::*;

#[laravel::test]
async fn the_api_reports_health(app: Application) {
    app.get("/api/v1/health")
        .await
        .assert_ok()
        .assert_json(json!({ "status": "ok", "database": "up" }));
}
