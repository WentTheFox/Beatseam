use std::collections::BTreeMap;

use laravel::container::Inject;
use laravel::db;
use laravel::http::{Json, NoContent, Request};
use laravel::time::Timestamp;
use serde_json::{Map, Value, json};

use super::client::{Failure, LastFm};
use crate::api_error::ApiFailure;
use crate::auth::AuthService;
use crate::auth::middleware::principal;
use crate::clock;
use crate::http::validate;

/// Last.fm's code for "this token hasn't been approved yet".
const UNAUTHORIZED_TOKEN: i64 = 14;
/// Last.fm's "invalid session key": the user revoked Beatseam on their side, or the key is otherwise dead.
const INVALID_SESSION: i64 = 9;
const PENDING_TOKEN_TTL_MS: i64 = 10 * 60_000;
/// Last.fm takes at most this many scrobbles in one call.
const MAX_SCROBBLES: usize = 50;

/// What Last.fm itself refused is final; anything else is worth retrying later.
fn rethrow(failure: Failure) -> laravel::Error {
    match failure {
        Failure::Rejected { code, message } => ApiFailure::LastFmRejected { message, lastfm_code: code }.into(),
        Failure::Unreachable(why) => {
            tracing::warn!("Could not reach Last.fm: {why}");
            ApiFailure::LastFmUnreachable { message: "Could not reach Last.fm".into() }.into()
        }
    }
}

async fn current_status(user_id: &str) -> laravel::Result<Value> {
    let username = db::query!("SELECT username FROM lastfm_connections WHERE user_id = {user_id} AND session_key_enc IS NOT NULL AND username IS NOT NULL")
        .scalar::<String>()
        .await?;
    Ok(json!({ "connected": username.is_some(), "username": username }))
}

pub async fn status(request: Request) -> laravel::Result<Json<Value>> {
    let user_id = principal(&request)?.user.id;
    Ok(Json(current_status(&user_id).await?))
}

/// Asks Last.fm for a token and returns the page the user approves it on.
pub async fn connect(lastfm: Inject<LastFm>, request: Request) -> laravel::Result<Json<Value>> {
    let user_id = principal(&request)?.user.id;
    let token = lastfm.auth_token().await.map_err(rethrow)?;
    let now = Timestamp::from_millisecond(clock::totp_now_ms())?;
    db::query!(
        "INSERT INTO lastfm_connections (user_id, pending_token, pending_at) VALUES ({user_id}, {token}, {now})
         ON CONFLICT (user_id) DO UPDATE SET pending_token = EXCLUDED.pending_token, pending_at = EXCLUDED.pending_at"
    )
    .insert()
    .await?;
    Ok(Json(json!({ "authUrl": lastfm.auth_url(&token) })))
}

/// Exchanges the approved token for a session. 409 (`not_authorized`) until the user has approved it.
pub async fn complete(lastfm: Inject<LastFm>, auth: Inject<AuthService>, request: Request) -> laravel::Result<Json<Value>> {
    let user_id = principal(&request)?.user.id;
    let cutoff = Timestamp::from_millisecond(clock::totp_now_ms() - PENDING_TOKEN_TTL_MS)?;
    let token = db::query!("SELECT pending_token FROM lastfm_connections WHERE user_id = {user_id} AND pending_token IS NOT NULL AND pending_at >= {cutoff}")
        .scalar::<String>()
        .await?
        .ok_or_else(|| ApiFailure::NoPendingConnect { message: "Start connecting to Last.fm first".into() })?;
    let (username, session_key) = match lastfm.session(&token).await {
        Ok(session) => session,
        Err(Failure::Rejected { code: UNAUTHORIZED_TOKEN, .. }) => {
            return Err(ApiFailure::conflict_code("not_authorized", "Not approved yet - approve Beatseam on the Last.fm page, then try again").into());
        }
        Err(failure) => return Err(rethrow(failure)),
    };
    let sealed = auth.secret_box().seal(&session_key);
    let now = Timestamp::from_millisecond(clock::totp_now_ms())?;
    db::query!(
        "UPDATE lastfm_connections SET username = {username}, session_key_enc = {sealed}, connected_at = {now}, pending_token = NULL, pending_at = NULL
         WHERE user_id = {user_id}"
    )
    .statement()
    .await?;
    tracing::info!("User {user_id} connected Last.fm as {username:?}");
    Ok(Json(json!({ "connected": true, "username": username })))
}

async fn forget(user_id: &str) -> laravel::Result<()> {
    db::query!("DELETE FROM lastfm_connections WHERE user_id = {user_id}").statement().await?;
    Ok(())
}

pub async fn disconnect(request: Request) -> laravel::Result<Json<Value>> {
    forget(&principal(&request)?.user.id).await?;
    Ok(Json(json!({ "connected": false, "username": null })))
}

/// Sends a call made with the user's session. A dead session is cleared, so the next status asks to connect again.
async fn send_as(lastfm: &LastFm, auth: &AuthService, user_id: &str, mut params: BTreeMap<String, String>) -> laravel::Result<()> {
    let sealed = db::query!("SELECT session_key_enc FROM lastfm_connections WHERE user_id = {user_id} AND session_key_enc IS NOT NULL")
        .scalar::<String>()
        .await?
        .ok_or_else(|| ApiFailure::conflict_code("not_connected", "Last.fm is not connected"))?;
    let session_key = auth.secret_box().open(&sealed).map_err(std::io::Error::other)?;
    params.insert("sk".to_owned(), session_key);
    match lastfm.post(params).await {
        Ok(()) => Ok(()),
        Err(failure) => {
            if matches!(failure, Failure::Rejected { code: INVALID_SESSION, .. }) {
                forget(user_id).await?;
                tracing::warn!("Last.fm rejected the session of user {user_id}; disconnected");
            }
            Err(rethrow(failure))
        }
    }
}

fn invalid(field: &str, expected: &str) -> ApiFailure {
    ApiFailure::bad_request(format!("{field}: {expected}"))
}

/// A string of up to 500 UTF-16 units, as the schema in `packages/api` counts them.
fn text(value: &Value, field: &str, min: usize) -> Result<String, ApiFailure> {
    value.as_str().filter(|s| (min..=500).contains(&s.encode_utf16().count())).map(str::to_owned).ok_or_else(|| invalid(field, "Invalid string"))
}

struct Track {
    artist: String,
    track: String,
    album: Option<String>,
    duration_seconds: Option<f64>,
}

impl Track {
    /// `nullable_required`: a scrobble entry names `album` and `durationSeconds` even when they're null.
    fn parse(map: &Map<String, Value>, nullable_required: bool) -> Result<Self, ApiFailure> {
        let field = |name: &str| match map.get(name) {
            None if nullable_required => Err(invalid(name, "Required")),
            None | Some(Value::Null) => Ok(None),
            Some(value) => Ok(Some(value)),
        };
        let duration = |value: &Value| value.as_f64().filter(|d| (0.0..=86_400.0).contains(d)).ok_or_else(|| invalid("durationSeconds", "Invalid number"));
        Ok(Self {
            artist: text(map.get("artist").unwrap_or(&Value::Null), "artist", 1)?,
            track: text(map.get("track").unwrap_or(&Value::Null), "track", 1)?,
            album: field("album")?.map(|v| text(v, "album", 0)).transpose()?,
            duration_seconds: field("durationSeconds")?.map(duration).transpose()?,
        })
    }

    /// Adds this track's parameters, each name followed by `suffix` (a batch numbers them).
    fn add_to(self, params: &mut BTreeMap<String, String>, suffix: &str) {
        params.insert(format!("artist{suffix}"), self.artist);
        params.insert(format!("track{suffix}"), self.track);
        if let Some(album) = self.album.filter(|a| !a.is_empty()) {
            params.insert(format!("album{suffix}"), album);
        }
        if let Some(seconds) = self.duration_seconds.filter(|d| *d != 0.0) {
            params.insert(format!("duration{suffix}"), (seconds.round() as i64).to_string());
        }
    }
}

pub async fn now_playing(lastfm: Inject<LastFm>, auth: Inject<AuthService>, request: Request) -> laravel::Result<NoContent> {
    let user_id = principal(&request)?.user.id;
    let track = Track::parse(&validate::body_map(&request)?, false)?;
    let mut params = BTreeMap::from([("method".to_owned(), "track.updateNowPlaying".to_owned())]);
    track.add_to(&mut params, "");
    send_as(&lastfm, &auth, &user_id, params).await?;
    Ok(NoContent)
}

pub async fn scrobbles(lastfm: Inject<LastFm>, auth: Inject<AuthService>, request: Request) -> laravel::Result<NoContent> {
    let user_id = principal(&request)?.user.id;
    let body = validate::body_map(&request)?;
    let entries = body
        .get("entries")
        .and_then(Value::as_array)
        .filter(|entries| (1..=MAX_SCROBBLES).contains(&entries.len()))
        .ok_or_else(|| invalid("entries", "Expected 1 to 50 entries"))?;
    let mut params = BTreeMap::from([("method".to_owned(), "track.scrobble".to_owned())]);
    for (index, entry) in entries.iter().enumerate() {
        let map = entry.as_object().ok_or_else(|| invalid("entries", "Expected an object"))?;
        // When the track started playing, in Unix seconds.
        let timestamp = map
            .get("timestamp")
            .and_then(Value::as_f64)
            .filter(|t| *t > 0.0 && t.fract() == 0.0)
            .ok_or_else(|| invalid("timestamp", "Expected a positive integer"))?;
        params.insert(format!("timestamp[{index}]"), (timestamp as i64).to_string());
        Track::parse(map, true)?.add_to(&mut params, &format!("[{index}]"));
    }
    send_as(&lastfm, &auth, &user_id, params).await?;
    Ok(NoContent)
}
