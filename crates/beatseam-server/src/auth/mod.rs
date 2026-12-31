pub mod config;
pub mod crypto;
pub mod device;
pub mod failure_limiter;
pub mod handlers;
pub mod middleware;
pub mod passkey;
pub mod principal;
pub mod service;

pub use config::AuthConfig;
pub use device::DeviceService;
pub use middleware::{AuthGuard, AuthThrottle};
pub use principal::Principal;
pub use service::AuthService;

/// Install the API error renderer and register the auth services.
pub fn configure(builder: laravel::foundation::ApplicationBuilder) -> laravel::foundation::ApplicationBuilder {
    use crate::api_error::ApiFailure;

    builder
        .with_errors(|errors, _| {
            errors.render(ApiFailure::renderer);
        })
        .with_services(|app| {
            app.singleton(async |app| {
                let config = app.config();
                let beatseam = config.section::<crate::config::BeatseamConfig>();
                let auth = AuthConfig::from_beatseam(beatseam);
                Ok(AuthService::new(auth))
            });
            app.singleton(async |app| {
                let auth = app.resolve::<AuthService>().await?;
                Ok(DeviceService::new(auth))
            });
        })
}
