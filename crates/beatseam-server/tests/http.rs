use beatseam_api::SUPPORTED_API_VERSIONS;
use laravel::testing::prelude::*;

#[laravel::test]
async fn api_responses_advertise_supported_versions_and_security_headers(app: Application) {
    let response = app.get("/api/v1/health").await;
    response
        .assert_ok()
        .assert_header("x-beatseam-api-versions", &SUPPORTED_API_VERSIONS.iter().map(u32::to_string).collect::<Vec<_>>().join(","))
        .assert_header("x-content-type-options", "nosniff")
        .assert_header("referrer-policy", "no-referrer")
        .assert_header("x-frame-options", "DENY")
        .assert_header_missing("x-powered-by")
        .assert_header_missing("strict-transport-security");
}

#[laravel::test]
async fn unsupported_api_versions_are_refused_with_426(app: Application) {
    let newer = app
        .get("/api/v1/health")
        .header("x-beatseam-api", "99")
        .await;
    newer
        .assert_status(426)
        .assert_json(json!({
            "code": "api_version_unsupported",
            "supportedVersions": SUPPORTED_API_VERSIONS,
        }))
        .assert_json_path_where("message", |message: String| message.contains("Update the server"))
        .assert_header_present("x-beatseam-api-versions");

    let older = app
        .get("/api/v1/health")
        .header("x-beatseam-api", "0")
        .await;
    older
        .assert_status(426)
        .assert_json_path_where("message", |message: String| message.contains("newer version of the app"));

    app.get("/api/v1/health")
        .header("x-beatseam-api", "banana")
        .await
        .assert_status(426);
}

#[laravel::test]
async fn requests_with_nul_characters_are_refused_with_400(app: Application) {
    app.get("/api/v1/tracks?q=%00")
        .await
        .assert_status(400)
        .assert_json(json!({ "statusCode": 400, "message": "Null characters are not allowed" }));

    app.post("/api/v1/mutations")
        .header("content-type", "application/json")
        .body(r#"{"mutations":[{"type":"playlist.create","name":"bad\u0000name"}]}"#)
        .await
        .assert_status(400);
}
