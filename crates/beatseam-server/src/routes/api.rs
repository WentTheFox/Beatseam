use laravel::prelude::*;

use crate::auth::handlers as auth_handlers;
use crate::auth::{AuthGuard, AuthThrottle};
use crate::http::handlers::health;

pub fn routes(route: &mut Router) {
    route.get("/health", health::show);

    route
        .get("/auth/status", auth_handlers::status)
        .middleware(AuthGuard::public());
    route
        .post("/auth/setup", auth_handlers::setup)
        .middleware((AuthGuard::public(), AuthThrottle::new("setup")));
    route
        .post("/auth/invites/redeem", auth_handlers::redeem_invite)
        .middleware((AuthGuard::public(), AuthThrottle::new("invite-redeem")));
    route
        .post("/auth/login/password", auth_handlers::login_password)
        .middleware((AuthGuard::public(), AuthThrottle::new("login-password")));
    route
        .post("/auth/login/totp", auth_handlers::login_totp)
        .middleware((AuthGuard::public(), AuthThrottle::new("login-totp")));
    route
        .post("/auth/login/passkey/options", auth_handlers::passkey_login_options)
        .middleware((AuthGuard::public(), AuthThrottle::new("passkey-login-options")));
    route
        .post("/auth/login/passkey/verify", auth_handlers::passkey_login_verify)
        .middleware((AuthGuard::public(), AuthThrottle::new("passkey-login-verify")));
    route
        .post("/auth/passkeys/register/options", auth_handlers::passkey_register_options)
        .middleware(AuthGuard::allow_unenrolled());
    route
        .post("/auth/passkeys/register/verify", auth_handlers::passkey_register_verify)
        .middleware(AuthGuard::allow_unenrolled());
    route
        .patch("/auth/passkeys/{id}", auth_handlers::passkey_rename)
        .middleware(AuthGuard::session());
    route
        .delete("/auth/passkeys/{id}", auth_handlers::passkey_remove)
        .middleware(AuthGuard::session());
    route
        .post("/auth/device/code", auth_handlers::device_code)
        .middleware((AuthGuard::public(), AuthThrottle::new("device-code")));
    route
        .post("/auth/device/wait", auth_handlers::device_wait)
        .middleware((AuthGuard::public(), AuthThrottle::with_multiplier("device-wait", 12)));
    route
        .get("/auth/device/lookup", auth_handlers::device_lookup)
        .middleware((AuthGuard::session(), AuthThrottle::new("device-lookup")));
    route
        .post("/auth/device/approve", auth_handlers::device_approve)
        .middleware((AuthGuard::session(), AuthThrottle::new("device-approve")));
    route
        .get("/auth/devices", auth_handlers::devices_list)
        .middleware(AuthGuard::session());
    route
        .delete("/auth/devices/{id}", auth_handlers::device_revoke)
        .middleware(AuthGuard::session());
    route
        .post("/auth/logout", auth_handlers::logout)
        .middleware(AuthGuard::allow_unenrolled());
    route
        .get("/auth/me", auth_handlers::me)
        .middleware(AuthGuard::device_allow_unenrolled());
    route
        .delete("/auth/me/token", auth_handlers::revoke_own_token)
        .middleware(AuthGuard::device());
    route
        .post("/auth/password", auth_handlers::set_password)
        .middleware(AuthGuard::allow_unenrolled());
    route
        .post("/auth/totp/begin", auth_handlers::begin_totp)
        .middleware(AuthGuard::allow_unenrolled());
    route
        .post("/auth/totp/enable", auth_handlers::enable_totp)
        .middleware(AuthGuard::allow_unenrolled());
    route
        .post("/auth/totp/disable", auth_handlers::disable_totp)
        .middleware(AuthGuard::session());
    route
        .post("/auth/recovery-codes", auth_handlers::regenerate_recovery_codes)
        .middleware(AuthGuard::allow_unenrolled());
    route
        .get("/auth/sessions", auth_handlers::sessions)
        .middleware(AuthGuard::session());
    route
        .delete("/auth/sessions/{id}", auth_handlers::revoke_session)
        .middleware(AuthGuard::session());

    route
        .prefix("/users")
        .middleware(AuthGuard::admin())
        .group(|route| {
            route.get("", auth_handlers::users_list);
            route.post("", auth_handlers::users_create);
            route.patch("/{id}", auth_handlers::users_update);
            route.post("/{id}/invite", auth_handlers::users_invite);
        });

    use crate::library::handlers as library_handlers;
    use crate::library::service::{admin_device_guard, device_guard};

    route
        .get("/roots", library_handlers::roots)
        .middleware(device_guard());
    route
        .get("/tracks", library_handlers::tracks)
        .middleware(device_guard());
    route
        .get("/tracks/{key}", library_handlers::track)
        .middleware(device_guard());
    route
        .get("/tracks/{key}/stream", library_handlers::stream)
        .middleware(device_guard());
    route
        .get("/tracks/{key}/lyrics", library_handlers::lyrics)
        .middleware(device_guard());
    route
        .get("/tracks/{key}/cover", library_handlers::cover)
        .middleware(device_guard());
    route
        .get("/playlists", library_handlers::playlists)
        .middleware(device_guard());
    route
        .get("/playlists/{key}", library_handlers::playlist)
        .middleware(device_guard());
    route
        .get("/tracks/{key}/lyrics/source", library_handlers::lyrics_source)
        .middleware(admin_device_guard());
    route
        .put("/tracks/{key}/lyrics/assignment", library_handlers::assign_lyrics)
        .middleware(admin_device_guard());
    route
        .put("/tracks/{key}/lyrics", library_handlers::save_lyrics)
        .middleware(admin_device_guard());
    route
        .post("/tracks/{key}/lyrics/report", library_handlers::report_lyrics)
        .middleware(device_guard());
    route
        .get("/lyrics/reports", library_handlers::lyrics_reports)
        .middleware(admin_device_guard());
    route
        .delete("/lyrics/reports/{id}", library_handlers::resolve_lyrics_report)
        .middleware(admin_device_guard());

    use crate::scanner::handlers as scanner_handlers;
    route
        .get("/scan", scanner_handlers::status)
        .middleware(AuthGuard::admin());
    route
        .post("/scan", scanner_handlers::start)
        .middleware(AuthGuard::admin());
    route
        .get("/scan/events", scanner_handlers::events)
        .middleware(AuthGuard::admin());
    route
        .get("/scan/jobs", scanner_handlers::jobs)
        .middleware(AuthGuard::admin());
    route
        .get("/scan/failures", scanner_handlers::failures)
        .middleware(AuthGuard::admin());
    route
        .post("/scan/retry", scanner_handlers::retry)
        .middleware(AuthGuard::admin());

    route
        .post("/mutations", crate::userdata::handlers::apply)
        .middleware(device_guard());
    route
        .get("/sync/changes", crate::sync::handlers::changes)
        .middleware(device_guard());
    route
        .get("/sync/snapshot", crate::sync::handlers::snapshot)
        .middleware(device_guard());
}
