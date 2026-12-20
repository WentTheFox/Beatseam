use std::collections::BTreeMap;

use beatseam_api::auth::{
    CreateUserRequestDto, DeviceApproveRequestDto, DeviceCodeRequestDto, DeviceWaitRequestDto, PasskeyRenameRequestDto,
    RedeemInviteRequestDto, RoleDto, SetPasswordRequestDto, SetupRequestDto, TotpCodeRequestDto, TotpLoginRequestDto,
    UpdateUserRequestDto,
};
use laravel::http::Request;
use serde_json::{Map, Value};

use crate::api_error::ApiFailure;

pub type BodyMap = Map<String, Value>;

/// Reads the JSON request body as an object (`{}` when there is no body).
pub fn body_map(request: &Request) -> Result<BodyMap, ApiFailure> {
    let Some(bytes) = request.content() else {
        return Ok(Map::new());
    };
    if bytes.is_empty() {
        return Ok(Map::new());
    }
    let value: Value = serde_json::from_slice(bytes).map_err(|_| ApiFailure::bad_request("Invalid JSON body"))?;
    match value {
        Value::Object(map) => Ok(map),
        Value::Null => Ok(Map::new()),
        _ => Err(ApiFailure::bad_request("Expected a JSON object")),
    }
}

pub fn query_param(request: &Request, name: &str) -> Option<String> {
    let query = request.uri().query()?;
    url::form_urlencoded::parse(query.as_bytes())
        .filter(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
        .last()
}

fn required<'a>(map: &'a BodyMap, key: &str) -> Result<&'a Value, ApiFailure> {
    map.get(key)
        .ok_or_else(|| ApiFailure::bad_request(format!("{key}: Required")))
}

fn bad(key: &str, message: impl AsRef<str>) -> ApiFailure {
    ApiFailure::bad_request(format!("{key}: {}", message.as_ref()))
}

fn expect_string<'a>(value: &'a Value, key: &str) -> Result<&'a str, ApiFailure> {
    value
        .as_str()
        .ok_or_else(|| bad(key, "Invalid input: expected string"))
}

fn required_string(map: &BodyMap, key: &str) -> Result<String, ApiFailure> {
    let value = required(map, key)?;
    Ok(expect_string(value, key)?.to_owned())
}

fn optional_string(map: &BodyMap, key: &str) -> Result<Option<String>, ApiFailure> {
    match map.get(key) {
        None => Ok(None),
        Some(value) => Ok(Some(expect_string(value, key)?.to_owned())),
    }
}

fn required_bool(map: &BodyMap, key: &str) -> Result<bool, ApiFailure> {
    required(map, key)?
        .as_bool()
        .ok_or_else(|| bad(key, "Invalid input: expected boolean"))
}

fn optional_bool(map: &BodyMap, key: &str) -> Result<Option<bool>, ApiFailure> {
    match map.get(key) {
        None => Ok(None),
        Some(value) => Ok(Some(
            value
                .as_bool()
                .ok_or_else(|| bad(key, "Invalid input: expected boolean"))?,
        )),
    }
}

pub fn validate_username(raw: &str) -> Result<String, ApiFailure> {
    let username = raw.trim().to_lowercase();
    let bytes = username.as_bytes();
    let valid = (3..=32).contains(&bytes.len())
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'_' | b'-'));
    if !valid {
        return Err(bad(
            "username",
            "3-32 characters: letters, digits, dot, dash or underscore",
        ));
    }
    Ok(username)
}

pub fn validate_display_name(raw: &str, key: &str) -> Result<String, ApiFailure> {
    let display_name = raw.trim();
    let length = display_name.chars().count();
    if !(1..=64).contains(&length) {
        return Err(bad(key, "Must be between 1 and 64 characters"));
    }
    Ok(display_name.to_owned())
}

pub fn validate_password(raw: &str) -> Result<String, ApiFailure> {
    let length = raw.chars().count();
    if length < beatseam_api::auth::MIN_PASSWORD_LENGTH {
        return Err(bad("password", "At least 12 characters"));
    }
    if length > beatseam_api::auth::MAX_PASSWORD_LENGTH {
        return Err(bad("password", "Too long"));
    }
    Ok(raw.to_owned())
}

pub fn validate_totp_code(raw: &str) -> Result<String, ApiFailure> {
    let code = raw.trim();
    if code.len() != 6 || !code.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(bad("code", "A 6-digit code"));
    }
    Ok(code.to_owned())
}

pub fn validate_role(value: &Value, key: &str) -> Result<RoleDto, ApiFailure> {
    match expect_string(value, key)? {
        "ADMIN" => Ok(RoleDto::Admin),
        "USER" => Ok(RoleDto::User),
        _ => Err(bad(key, "Invalid enum value")),
    }
}

// ---- Auth request parsing

pub fn parse_setup_request(request: &Request) -> Result<SetupRequestDto, ApiFailure> {
    let map = body_map(request)?;
    let username = validate_username(&required_string(&map, "username")?)?;
    let display_name = validate_display_name(&required_string(&map, "displayName")?, "displayName")?;
    let setup_token = optional_string(&map, "setupToken")?;
    Ok(SetupRequestDto {
        username,
        display_name,
        setup_token,
    })
}

pub fn parse_redeem_invite_request(request: &Request) -> Result<RedeemInviteRequestDto, ApiFailure> {
    let map = body_map(request)?;
    let invite_token = required_string(&map, "inviteToken")?;
    if invite_token.is_empty() {
        return Err(bad("inviteToken", "Too small: expected at least 1 character"));
    }
    Ok(RedeemInviteRequestDto { invite_token })
}

pub fn parse_password_login_request(request: &Request) -> Result<(String, String), ApiFailure> {
    let map = body_map(request)?;
    let username = required_string(&map, "username")?.trim().to_lowercase();
    if username.is_empty() {
        return Err(bad("username", "Too small: expected at least 1 character"));
    }
    let password = required_string(&map, "password")?;
    if password.is_empty() {
        return Err(bad("password", "Too small: expected at least 1 character"));
    }
    if password.chars().count() > beatseam_api::auth::MAX_PASSWORD_LENGTH {
        return Err(bad("password", "Too big: expected at most 256 characters"));
    }
    Ok((username, password))
}

pub fn parse_totp_login_request(request: &Request) -> Result<TotpLoginRequestDto, ApiFailure> {
    let map = body_map(request)?;
    let mfa_token = required_string(&map, "mfaToken")?;
    if mfa_token.is_empty() {
        return Err(bad("mfaToken", "Too small: expected at least 1 character"));
    }
    let code: Option<String> = match optional_string(&map, "code")? {
        Some(code) => Some(validate_totp_code(code.as_str())?),
        None => None,
    };
    let recovery_code = match optional_string(&map, "recoveryCode")? {
        Some(raw) => {
            let value = raw.trim();
            if value.is_empty() || value.chars().count() > 32 {
                return Err(bad("recoveryCode", "Between 1 and 32 characters"));
            }
            Some(value.to_owned())
        }
        None => None,
    };
    if code.is_some() == recovery_code.is_some() {
        return Err(ApiFailure::bad_request("Send either code or recoveryCode"));
    }
    Ok(TotpLoginRequestDto {
        mfa_token,
        code,
        recovery_code,
    })
}

pub fn parse_set_password_request(request: &Request) -> Result<SetPasswordRequestDto, ApiFailure> {
    let map = body_map(request)?;
    let password = validate_password(&required_string(&map, "password")?)?;
    Ok(SetPasswordRequestDto { password })
}

pub fn parse_totp_code_request(request: &Request) -> Result<TotpCodeRequestDto, ApiFailure> {
    let map = body_map(request)?;
    let code = validate_totp_code(&required_string(&map, "code")?)?;
    Ok(TotpCodeRequestDto { code })
}

pub fn parse_create_user_request(request: &Request) -> Result<CreateUserRequestDto, ApiFailure> {
    let map = body_map(request)?;
    let username = validate_username(&required_string(&map, "username")?)?;
    let display_name = validate_display_name(&required_string(&map, "displayName")?, "displayName")?;
    let role = match map.get("role") {
        Some(value) => validate_role(value, "role")?,
        None => RoleDto::User,
    };
    Ok(CreateUserRequestDto {
        username,
        display_name,
        role,
    })
}

pub fn parse_update_user_request(request: &Request) -> Result<UpdateUserRequestDto, ApiFailure> {
    let map = body_map(request)?;
    let display_name: Option<String> = match optional_string(&map, "displayName")? {
        Some(raw) => Some(validate_display_name(raw.as_str(), "displayName")?),
        None => None,
    };
    let role = match map.get("role") {
        Some(value) => Some(validate_role(value, "role")?),
        None => None,
    };
    let disabled = optional_bool(&map, "disabled")?;
    Ok(UpdateUserRequestDto {
        display_name,
        role,
        disabled,
    })
}

pub fn parse_passkey_rename_request(request: &Request) -> Result<PasskeyRenameRequestDto, ApiFailure> {
    let map = body_map(request)?;
    let name = required_string(&map, "name")?;
    let name = name.trim();
    if !(1..=64).contains(&name.chars().count()) {
        return Err(bad("name", "Between 1 and 64 characters"));
    }
    Ok(PasskeyRenameRequestDto {
        name: name.to_owned(),
    })
}

pub fn parse_passkey_register_verify_request(request: &Request) -> Result<(Map<String, Value>, Option<String>), ApiFailure> {
    let map = body_map(request)?;
    let response = required(&map, "response")?;
    let Value::Object(response) = response else {
        return Err(bad("response", "Invalid input: expected record"));
    };
    let name = match optional_string(&map, "name")? {
        Some(raw) => {
            let trimmed = raw.trim();
            if !(1..=64).contains(&trimmed.chars().count()) {
                return Err(bad("name", "Between 1 and 64 characters"));
            }
            Some(trimmed.to_owned())
        }
        None => None,
    };
    Ok((response.clone(), name))
}

pub fn parse_passkey_login_verify_request(request: &Request) -> Result<(String, Map<String, Value>), ApiFailure> {
    let map = body_map(request)?;
    let challenge_id = required_string(&map, "challengeId")?;
    if challenge_id.is_empty() {
        return Err(bad("challengeId", "Too small: expected at least 1 character"));
    }
    let response = required(&map, "response")?;
    let Value::Object(response) = response else {
        return Err(bad("response", "Invalid input: expected record"));
    };
    Ok((challenge_id, response.clone()))
}

pub fn parse_device_code_request(request: &Request) -> Result<DeviceCodeRequestDto, ApiFailure> {
    let map = body_map(request)?;
    let device_name = required_string(&map, "deviceName")?;
    let device_name = device_name.trim();
    if !(1..=64).contains(&device_name.chars().count()) {
        return Err(bad("deviceName", "Between 1 and 64 characters"));
    }
    Ok(DeviceCodeRequestDto {
        device_name: device_name.to_owned(),
    })
}

pub fn parse_device_wait_request(request: &Request) -> Result<DeviceWaitRequestDto, ApiFailure> {
    let map = body_map(request)?;
    let device_code = required_string(&map, "deviceCode")?;
    if device_code.is_empty() {
        return Err(bad("deviceCode", "Too small: expected at least 1 character"));
    }
    Ok(DeviceWaitRequestDto { device_code })
}

pub fn parse_device_approve_request(request: &Request) -> Result<DeviceApproveRequestDto, ApiFailure> {
    let map = body_map(request)?;
    let user_code = required_string(&map, "userCode")?;
    let user_code = user_code.trim();
    if !(1..=32).contains(&user_code.chars().count()) {
        return Err(bad("userCode", "Between 1 and 32 characters"));
    }
    let approve = required_bool(&map, "approve")?;
    Ok(DeviceApproveRequestDto {
        user_code: user_code.to_owned(),
        approve,
    })
}

// ---- Library request parsing

pub fn parse_list_tracks_query(request: &Request) -> Result<beatseam_api::ListTracksQuery, ApiFailure> {
    let query = query_map(request);
    let root_id = query.get("rootId").filter(|value| !value.is_empty()).cloned();
    let cursor = query.get("cursor").filter(|value| !value.is_empty()).cloned();
    let q = match query.get("q") {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Err(bad("q", "Too small: expected string to have >=1 characters"));
            }
            Some(trimmed.to_owned())
        }
        None => None,
    };
    let limit = parse_limit(&query, 100)?;
    Ok(beatseam_api::ListTracksQuery {
        root_id,
        q,
        cursor,
        limit: Some(limit),
    })
}

pub fn parse_limit(query: &QueryMap, default: u32) -> Result<u32, ApiFailure> {
    let Some(raw) = query.get("limit") else {
        return Ok(default);
    };
    let value: f64 = raw.parse().map_err(|_| bad("limit", "Invalid input: expected number"))?;
    if !value.is_finite() || value.fract() != 0.0 || value < 1.0 || value > f64::from(beatseam_api::MAX_PAGE_SIZE) {
        return Err(bad("limit", "Must be an integer between 1 and 500"));
    }
    Ok(value as u32)
}

pub fn parse_lyrics_assign_request(request: &Request) -> Result<beatseam_api::LyricsAssignRequestDto, ApiFailure> {
    let map = body_map(request)?;
    let value = required(&map, "lrcFileId")?;
    let lrc_file_id = match value {
        Value::Null => None,
        Value::String(text) => {
            if text.is_empty() || text.chars().count() > 2048 {
                return Err(bad("lrcFileId", "Between 1 and 2048 characters"));
            }
            Some(text.clone())
        }
        _ => return Err(bad("lrcFileId", "Invalid input: expected string or null")),
    };
    Ok(beatseam_api::LyricsAssignRequestDto { lrc_file_id })
}

pub fn parse_lyrics_save_request(request: &Request) -> Result<beatseam_api::LyricsSaveRequestDto, ApiFailure> {
    let map = body_map(request)?;
    let lines_value = required(&map, "lines")?;
    let Value::Array(items) = lines_value else {
        return Err(bad("lines", "Invalid input: expected array"));
    };
    if items.len() > beatseam_api::MAX_LYRICS_LINES {
        return Err(bad("lines", "Too big: expected at most 5000 items"));
    }
    let mut lines = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let Value::Object(object) = item else {
            return Err(bad(&format!("lines.{index}"), "Invalid input: expected object"));
        };
        let time_value = object
            .get("timeSeconds")
            .ok_or_else(|| bad(&format!("lines.{index}.timeSeconds"), "Required"))?;
        let time_seconds = match time_value {
            Value::Null => None,
            Value::Number(number) => {
                let value = number.as_f64().unwrap_or(f64::NAN);
                if !value.is_finite() || !(0.0..=86_400.0).contains(&value) {
                    return Err(bad(&format!("lines.{index}.timeSeconds"), "Must be between 0 and 86400"));
                }
                Some(value)
            }
            _ => return Err(bad(&format!("lines.{index}.timeSeconds"), "Invalid input: expected number or null")),
        };
        let text = object
            .get("text")
            .ok_or_else(|| bad(&format!("lines.{index}.text"), "Required"))?
            .as_str()
            .ok_or_else(|| bad(&format!("lines.{index}.text"), "Invalid input: expected string"))?;
        if text.chars().count() > 2000 {
            return Err(bad(&format!("lines.{index}.text"), "Too big: expected at most 2000 characters"));
        }
        lines.push(beatseam_api::LyricsSaveLineDto {
            time_seconds,
            text: text.to_owned(),
        });
    }
    Ok(beatseam_api::LyricsSaveRequestDto { lines })
}

pub fn parse_lyrics_report_request(request: &Request) -> Result<Option<String>, ApiFailure> {
    let map = body_map(request)?;
    match map.get("reason") {
        None => Ok(None),
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed.chars().count() > 500 {
                return Err(bad("reason", "Too big: expected at most 500 characters"));
            }
            Ok(Some(trimmed.to_owned()))
        }
        Some(_) => Err(bad("reason", "Invalid input: expected string")),
    }
}

// ---- Library/mutations helpers reused later

pub fn parse_json_value(bytes: &[u8]) -> Result<Value, ApiFailure> {
    serde_json::from_slice(bytes).map_err(|_| ApiFailure::bad_request("Invalid JSON body"))
}

pub type QueryMap = BTreeMap<String, String>;

// ---- Mutation request parsing

fn validate_op_id(value: &Value, path: &str) -> Result<String, ApiFailure> {
    let op_id = expect_string(value, path)?;
    let length = op_id.chars().count();
    if !(8..=64).contains(&length) {
        return Err(bad(path, "Invalid string length"));
    }
    Ok(op_id.to_owned())
}

fn validate_playlist_id(value: &Value, path: &str) -> Result<String, ApiFailure> {
    let id = expect_string(value, path)?;
    let length = id.chars().count();
    if !(8..=64).contains(&length)
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return Err(bad(path, "Invalid playlist id"));
    }
    Ok(id.to_owned())
}

fn validate_playlist_name(value: &Value, path: &str) -> Result<String, ApiFailure> {
    let name = expect_string(value, path)?.trim();
    let length = name.chars().count();
    if !(1..=200).contains(&length) {
        return Err(bad(path, "Invalid string length"));
    }
    Ok(name.to_owned())
}

fn validate_setting_key(value: &Value, path: &str) -> Result<String, ApiFailure> {
    let key = expect_string(value, path)?;
    let valid = (1..=100).contains(&key.len())
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-'));
    if !valid {
        return Err(bad(path, "Invalid setting key"));
    }
    Ok(key.to_owned())
}

fn validate_track_ids(value: &Value, path: &str) -> Result<Vec<String>, ApiFailure> {
    let Value::Array(items) = value else {
        return Err(bad(path, "Invalid input: expected array"));
    };
    if items.len() > 10_000 {
        return Err(bad(path, "Too big: expected array to have <=10000 items"));
    }
    let mut ids = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let key = expect_string(item, &format!("{path}.{index}"))?;
        let length = key.chars().count();
        if !(1..=2048).contains(&length) {
            return Err(bad(&format!("{path}.{index}"), "Invalid string length"));
        }
        ids.push(key.to_owned());
    }
    Ok(ids)
}

pub fn parse_mutations_request(request: &Request) -> Result<Vec<beatseam_api::mutations::MutationDto>, ApiFailure> {
    use beatseam_api::mutations::{MAX_MUTATIONS_PER_REQUEST, MutationDto};
    let map = body_map(request)?;
    let mutations = required(&map, "mutations")?;
    let Value::Array(items) = mutations else {
        return Err(bad("mutations", "Invalid input: expected array"));
    };
    if items.is_empty() {
        return Err(bad("mutations", "Too small: expected array to have >=1 items"));
    }
    if items.len() > MAX_MUTATIONS_PER_REQUEST {
        return Err(bad("mutations", "Too big: expected array to have <=100 items"));
    }
    let mut parsed = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let Value::Object(object) = item else {
            return Err(bad(&format!("mutations.{index}"), "Invalid input: expected object"));
        };
        let path = |field: &str| format!("mutations.{index}.{field}");
        let kind = expect_string(
            object
                .get("type")
                .ok_or_else(|| bad(&path("type"), "Required"))?,
            &path("type"),
        )?;
        let field = |name: &str| -> Result<&Value, ApiFailure> {
            object
                .get(name)
                .ok_or_else(|| bad(&path(name), "Required"))
        };
        let op_id = validate_op_id(field("opId")?, &path("opId"))?;
        let mutation = match kind {
            "playlist.create" => {
                let id = validate_playlist_id(field("id")?, &path("id"))?;
                let name = validate_playlist_name(field("name")?, &path("name"))?;
                let track_ids = match object.get("trackIds") {
                    Some(value) => validate_track_ids(value, &path("trackIds"))?,
                    None => Vec::new(),
                };
                MutationDto::PlaylistCreate { op_id, id, name, track_ids }
            }
            "playlist.rename" => {
                let id = validate_playlist_id(field("id")?, &path("id"))?;
                let name = validate_playlist_name(field("name")?, &path("name"))?;
                MutationDto::PlaylistRename { op_id, id, name }
            }
            "playlist.delete" => {
                let id = validate_playlist_id(field("id")?, &path("id"))?;
                MutationDto::PlaylistDelete { op_id, id }
            }
            "playlist.addTracks" | "playlist.removeTracks" | "playlist.setTracks" => {
                let id = validate_playlist_id(field("id")?, &path("id"))?;
                let track_ids = validate_track_ids(field("trackIds")?, &path("trackIds"))?;
                match kind {
                    "playlist.addTracks" => MutationDto::PlaylistAddTracks { op_id, id, track_ids },
                    "playlist.removeTracks" => MutationDto::PlaylistRemoveTracks { op_id, id, track_ids },
                    _ => MutationDto::PlaylistSetTracks { op_id, id, track_ids },
                }
            }
            "playbackState.set" => {
                let device_id = expect_string(field("deviceId")?, &path("deviceId"))?;
                let length = device_id.chars().count();
                if !(1..=64).contains(&length) {
                    return Err(bad(&path("deviceId"), "Invalid string length"));
                }
                let Some(Value::Object(state)) = object.get("state") else {
                    return Err(bad(&path("state"), "Invalid input: expected record"));
                };
                MutationDto::PlaybackStateSet {
                    op_id,
                    device_id: device_id.to_owned(),
                    state: state.clone(),
                }
            }
            "setting.set" => {
                let key = validate_setting_key(field("key")?, &path("key"))?;
                let value = expect_string(field("value")?, &path("value"))?.to_owned();
                MutationDto::SettingSet { op_id, key, value }
            }
            "setting.delete" => {
                let key = validate_setting_key(field("key")?, &path("key"))?;
                MutationDto::SettingDelete { op_id, key }
            }
            _ => return Err(bad(&path("type"), "Invalid discriminator value")),
        };
        parsed.push(mutation);
    }
    Ok(parsed)
}

pub fn query_map(request: &Request) -> QueryMap {
    let mut map = BTreeMap::new();
    if let Some(query) = request.uri().query() {
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            map.insert(key.into_owned(), value.into_owned());
        }
    }
    map
}
