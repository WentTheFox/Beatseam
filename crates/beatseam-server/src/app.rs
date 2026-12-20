use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::{
    ConvertEmptyStringsToNull, HandleCors, SecurityHeaders, SpoofMethods, TrimStrings,
};
use laravel::{Application, db};

use crate::http::middleware::Hardening;
use crate::routes;

db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .api_prefix("/api/v1")
                .health("/up");
            #[cfg(feature = "test-hooks")]
            routing.routes(routes::test_hooks::routes);
        })
        .with_middleware(|middleware, _| {
            // Match the TS server's Express pipeline rather than Laravel's browser-form defaults:
            // no input trimming/empty-to-null, no method spoofing, no CORS headers, no host check.
            middleware
                .remove::<SecurityHeaders>()
                .remove::<HandleCors>()
                .remove::<SpoofMethods>()
                .remove::<TrimStrings>()
                .remove::<ConvertEmptyStringsToNull>()
                .trust_hosts(["*"])
                .append(Hardening);
        })
}

pub fn create() -> Application {
    configure().create()
}
