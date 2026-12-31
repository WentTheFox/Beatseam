use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::{ConvertEmptyStringsToNull, HandleCors, SecurityHeaders, SpoofMethods, TrimStrings};
use laravel::{Application, db};

use crate::auth::AuthService;
use crate::http::middleware::Hardening;
use crate::routes;

db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    let builder = Application::configure()
        .with_migrations(migrations())
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .api_prefix("/api/v1")
                .routes(routes::pages::routes)
                .routes(routes::webapp::routes)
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
            if let Ok(setting) = std::env::var("BEATSEAM_TRUST_PROXY")
                && let Err(error) = middleware.try_trust_proxies(crate::proxies::trusted(&setting))
            {
                tracing::warn!("BEATSEAM_TRUST_PROXY: trusting no proxies: {error}");
            }
        });

    crate::auth::configure(builder)
        .with_services(|app| {
            app.singleton(async |app| Ok(crate::lastfm::client::LastFm::new(app.config().section::<crate::config::BeatseamConfig>())));
            app.singleton(async |app| {
                let config = app.config();
                let beatseam = config.section::<crate::config::BeatseamConfig>();
                let files = crate::library::files::ServerFileAccess::new(beatseam.library_root.clone(), beatseam.lyrics_roots.clone());
                Ok(crate::library::service::LibraryState::new(files, crate::library::store::ServerStore::new()))
            });
            app.singleton(async |app| {
                let config = app.config();
                let beatseam = config.section::<crate::config::BeatseamConfig>();
                let files = std::sync::Arc::new(crate::library::files::ServerFileAccess::new(beatseam.library_root.clone(), beatseam.lyrics_roots.clone()));
                let store = std::sync::Arc::new(crate::library::store::ServerStore::new());
                Ok(crate::scanner::service::ScannerService::new(
                    files,
                    store,
                    beatseam.scan_workers,
                    beatseam.scan_max_attempts,
                    beatseam.scan_backoff_ms,
                    beatseam.test_fail_analysis.clone(),
                    beatseam.scan_on_start,
                ))
            });
        })
        .booted(async |app| {
            // A migration runs before the tables the rest of this needs exist, and exits as soon as it is done.
            if std::env::args().nth(1).is_some_and(|command| command.starts_with("migrate")) {
                return Ok(());
            }
            let auth = app.resolve::<AuthService>().await?;
            auth.bootstrap().await;
            let scanner = app.resolve::<crate::scanner::service::ScannerService>().await?;
            if scanner.scan_on_start {
                let scanner = scanner.clone();
                laravel::task::background(async move {
                    if let Err(error) = scanner.scan_all().await {
                        tracing::error!("Startup scan failed: {error}");
                    }
                    Ok(())
                })?;
            }
            Ok(())
        })
}

pub fn create() -> Application {
    configure().create()
}
