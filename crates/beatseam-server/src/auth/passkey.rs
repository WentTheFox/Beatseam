use std::collections::BTreeMap;

use beatseam_api::auth::PasskeySummaryDto;
use beatseam_api::encoding::base64_url_encode;
use laravel::db;
use laravel::http::Request;
use laravel::time::Timestamp;
use ring::signature::{ECDSA_P256_SHA256_ASN1, ECDSA_P384_SHA384_ASN1, ED25519, UnparsedPublicKey};
use serde_json::{Map, Value, json};
use sha2::{Digest as _, Sha256};
use webauthn_rs::prelude::{
    COSEAlgorithm, COSEKey, COSEKeyType, Credential, PasskeyRegistration, PublicKeyCredential,
    RegisterPublicKeyCredential, Url, Uuid, Webauthn, WebauthnBuilder,
};

use crate::api_error::ApiFailure;
use crate::auth::crypto::tokens::{generate_token, hash_token};
use crate::auth::principal::{PrincipalUser, dt, ms};
use crate::auth::service::{AuthService, IssuedSession, RequestMeta};
use crate::clock;

const CHALLENGE_TTL_MS: i64 = 5 * 60_000;
const REGISTRATION: &str = "webauthn-registration";
const AUTHENTICATION: &str = "webauthn-authentication";
const INVALID_CREDENTIALS: &str = "Invalid credentials";

#[derive(db::FromRow)]
struct CredentialChallengeRow {
    purpose: String,
    challenge: Option<String>,
    data: Option<Value>,
    expires_at: Timestamp,
}

#[derive(db::FromRow)]
struct StoredCredentialRow {
    id: String,
    user_id: String,
    public_key: Vec<u8>,
    counter: i64,
    username: String,
    disabled_at: Option<Timestamp>,
}

fn webauthn_for(auth: &AuthService, request: &Request) -> Result<Webauthn, ApiFailure> {
    let origin_text = auth.config().request_origin(request);
    let rp_id = auth.config().rp_id(request);
    let origin = Url::parse(&origin_text).map_err(|_| ApiFailure::bad_request("Invalid request origin"))?;
    let builder = WebauthnBuilder::new(&rp_id, &origin)
        .map_err(|_| ApiFailure::bad_request("Invalid WebAuthn configuration"))?
        .rp_name(auth.config().rp_name);
    builder
        .build()
        .map_err(|_| ApiFailure::bad_request("Invalid WebAuthn configuration"))
}

/// Reads and deletes a challenge in one step; missing, wrong-purpose and expired challenges are all 400s.
async fn take_challenge(id: &str, purpose: &str) -> Result<(String, Option<Value>), ApiFailure> {
    let row = db::query!(
        "SELECT purpose, challenge, data, expires_at FROM auth_challenges WHERE id = {id}"
    )
    .select_one_as::<CredentialChallengeRow>()
    .await
    .map_err(|error| ApiFailure::bad_request(error.to_string()))?;
    let affected = db::query!("DELETE FROM auth_challenges WHERE id = {id}")
        .delete()
        .await
        .map_err(|error| ApiFailure::bad_request(error.to_string()))?;
    let expired = "That request expired; start again";
    let Some(row) = row else {
        return Err(ApiFailure::bad_request(expired));
    };
    if affected != 1 || row.purpose != purpose || ms(row.expires_at) <= clock::now_ms() {
        return Err(ApiFailure::bad_request(expired));
    }
    let Some(challenge) = row.challenge.filter(|value| !value.is_empty()) else {
        return Err(ApiFailure::bad_request(expired));
    };
    Ok((challenge, row.data))
}

// ---------------------------------------------------------------- registration

pub async fn registration_options(auth: &AuthService, user_id: &str, request: &Request) -> Result<Value, ApiFailure> {
    let user = auth
        .fetch_user_by_id(user_id)
        .await
        .map_err(|error| ApiFailure::bad_request(error.to_string()))?
        .ok_or_else(|| ApiFailure::bad_request("No such user"))?;
    let webauthn = webauthn_for(auth, request)?;
    let user_unique_id = Uuid::parse_str(&user.id).unwrap_or_else(|_| Uuid::new_v4());
    let (ccr, registration) = webauthn
        .start_passkey_registration(user_unique_id, &user.username, &user.display_name, None)
        .map_err(|_| ApiFailure::bad_request("Could not start passkey registration"))?;
    let challenge = base64_url_encode(&ccr.public_key.challenge);
    let mut options = serde_json::to_value(&ccr.public_key).map_err(|_| ApiFailure::bad_request("Could not build options"))?;
    if let Some(object) = options.as_object_mut() {
        if let Some(user_object) = object.get_mut("user").and_then(Value::as_object_mut) {
            // Same as the TS server: the user handle is the UTF-8 bytes of the account's UUID string.
            user_object.insert("id".to_owned(), Value::String(base64_url_encode(user.id.as_bytes())));
        }
        if let Some(selection) = object.get_mut("authenticatorSelection").and_then(Value::as_object_mut) {
            selection.insert("residentKey".to_owned(), Value::String("required".to_owned()));
            selection.insert("requireResidentKey".to_owned(), Value::Bool(true));
            selection.insert("userVerification".to_owned(), Value::String("required".to_owned()));
        }
    }
    let credentials = auth
        .fetch_credentials_for_user(user_id)
        .await
        .map_err(|error| ApiFailure::bad_request(error.to_string()))?;
    let exclude: Vec<Value> = credentials
        .into_iter()
        .map(|(id, transports)| json!({ "type": "public-key", "id": id, "transports": transports }))
        .collect();
    if let Some(object) = options.as_object_mut() {
        object.insert("excludeCredentials".to_owned(), Value::Array(exclude));
    }

    let id = format!("reg:{user_id}");
    let data = serde_json::to_value(&registration)
        .map_err(|_| ApiFailure::bad_request("Could not serialize registration state"))?;
    let expires_at = dt(clock::now_ms() + CHALLENGE_TTL_MS);
    let challenge_column = challenge.clone();
    let user_id_owned = user_id.to_owned();
    db::query!(
        "INSERT INTO auth_challenges (id, purpose, challenge, user_id, data, expires_at)
         VALUES ({id}, 'webauthn-registration', {challenge_column}, {user_id_owned}, {data}, {expires_at})
         ON CONFLICT (id) DO UPDATE SET purpose = EXCLUDED.purpose, challenge = EXCLUDED.challenge,
           data = EXCLUDED.data, user_id = EXCLUDED.user_id, expires_at = EXCLUDED.expires_at"
    )
    .insert()
    .await
    .map_err(|error| ApiFailure::bad_request(error.to_string()))?;
    Ok(options)
}

pub async fn verify_registration(
    auth: &AuthService,
    user_id: &str,
    response: Map<String, Value>,
    name: Option<String>,
    request: &Request,
) -> Result<PasskeySummaryDto, ApiFailure> {
    let id = format!("reg:{user_id}");
    let (_challenge_base64, data) = take_challenge(&id, REGISTRATION).await?;
    let Some(state_value) = data else {
        return Err(ApiFailure::bad_request("That request expired; start again"));
    };
    let state: PasskeyRegistration = serde_json::from_value(state_value)
        .map_err(|_| ApiFailure::bad_request("That request expired; start again"))?;
    let credential_response: RegisterPublicKeyCredential = serde_json::from_value(Value::Object(response))
        .map_err(|_| ApiFailure::bad_request("That passkey could not be verified"))?;
    let webauthn = webauthn_for(auth, request)?;
    let passkey = webauthn
        .finish_passkey_registration(&credential_response, &state)
        .map_err(|error| {
            tracing::warn!("Passkey registration failed for {user_id}: {error}");
            ApiFailure::bad_request("That passkey could not be verified")
        })?;
    let credential: Credential = passkey.into();
    let credential_id = base64_url_encode(&credential.cred_id);
    let existing: Option<String> = db::query!("SELECT id FROM credentials WHERE id = {credential_id}")
        .select_one_as::<ExistingCredentialRow>()
        .await
        .map_err(|error| ApiFailure::bad_request(error.to_string()))?
        .map(|row| row.id);
    if existing.is_some() {
        return Err(ApiFailure::conflict("That passkey is already registered"));
    }
    let count: i64 = db::query!("SELECT count(*) FROM credentials WHERE user_id = {user_id}")
        .scalar::<i64>()
        .await
        .map_err(|error| ApiFailure::bad_request(error.to_string()))?
        .unwrap_or(0);
    let passkey_name = name.unwrap_or_else(|| format!("Passkey {}", count + 1));
    let public_key = encode_cose_key(&credential.cred);
    let counter = i64::from(credential.counter);
    let transports = credential
        .transports
        .as_ref()
        .map(|list| {
            list.iter()
                .map(|transport| serde_json::to_value(transport).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default())
                .filter(|value| !value.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let transports_json = serde_json::to_string(&transports).unwrap_or_else(|_| "[]".to_owned());
    let device_type = if credential.backup_eligible { "multiDevice" } else { "singleDevice" };
    let backed_up = credential.backup_state;
    let created_at = dt(clock::now_ms());
    let inserted = db::query!(
        "INSERT INTO credentials (id, user_id, public_key, counter, transports, device_type, backed_up, name, created_at)
         VALUES ({credential_id}, {user_id}, {public_key}, {counter},
                 ARRAY(SELECT jsonb_array_elements_text({transports_json}::jsonb)),
                 {device_type}, {backed_up}, {passkey_name}, {created_at})"
    )
    .insert()
    .await;
    match inserted {
        Ok(_) => {}
        Err(error) if db::is_unique_violation(&error) => {
            return Err(ApiFailure::conflict("That passkey is already registered"));
        }
        Err(error) => return Err(ApiFailure::bad_request(error.to_string())),
    }
    tracing::info!("User {user_id} registered a passkey ({device_type}{})", if backed_up { ", synced" } else { "" });
    Ok(PasskeySummaryDto {
        id: credential_id,
        name: passkey_name,
        device_type: device_type.to_owned(),
        backed_up,
        created_at_ms: clock::now_ms() as f64,
        last_used_at_ms: None,
    })
}

#[derive(db::FromRow)]
struct ExistingCredentialRow {
    id: String,
}

fn encode_cose_key(key: &COSEKey) -> Vec<u8> {
    let alg = key.type_ as i128;
    let mut map: BTreeMap<serde_cbor_2::Value, serde_cbor_2::Value> = BTreeMap::new();
    let mut insert = |k: i128, v: serde_cbor_2::Value| {
        map.insert(serde_cbor_2::Value::Integer(k), v);
    };
    match &key.key {
        COSEKeyType::EC_EC2(ec) => {
            let curve: i128 = match ec.curve {
                webauthn_rs::prelude::ECDSACurve::SECP256R1 => 1,
                webauthn_rs::prelude::ECDSACurve::SECP384R1 => 2,
                webauthn_rs::prelude::ECDSACurve::SECP521R1 => 3,
            };
            insert(1, serde_cbor_2::Value::Integer(2));
            insert(3, serde_cbor_2::Value::Integer(alg));
            insert(-1, serde_cbor_2::Value::Integer(curve));
            insert(-2, serde_cbor_2::Value::Bytes(ec.x.clone()));
            insert(-3, serde_cbor_2::Value::Bytes(ec.y.clone()));
        }
        COSEKeyType::RSA(rsa) => {
            insert(1, serde_cbor_2::Value::Integer(3));
            insert(3, serde_cbor_2::Value::Integer(alg));
            insert(-1, serde_cbor_2::Value::Bytes(rsa.n.clone()));
            insert(-2, serde_cbor_2::Value::Bytes(rsa.e.to_vec()));
        }
        COSEKeyType::EC_OKP(okp) => {
            let curve: i128 = match okp.curve {
                webauthn_rs::prelude::EDDSACurve::ED25519 => 6,
                webauthn_rs::prelude::EDDSACurve::ED448 => 7,
            };
            insert(1, serde_cbor_2::Value::Integer(1));
            insert(3, serde_cbor_2::Value::Integer(alg));
            insert(-1, serde_cbor_2::Value::Integer(curve));
            insert(-2, serde_cbor_2::Value::Bytes(okp.x.clone()));
        }
    }
    serde_cbor_2::to_vec(&serde_cbor_2::Value::Map(map)).unwrap_or_default()
}

// ---------------------------------------------------------------- sign-in

pub async fn authentication_options(auth: &AuthService, request: &Request) -> Result<Value, ApiFailure> {
    let webauthn = webauthn_for(auth, request)?;
    let (rcr, _authentication) = webauthn
        .start_passkey_authentication(&[])
        .map_err(|_| ApiFailure::bad_request("Could not start passkey sign-in"))?;
    let options = serde_json::to_value(&rcr.public_key).map_err(|_| ApiFailure::bad_request("Could not build options"))?;
    let challenge = options
        .get("challenge")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiFailure::bad_request("Could not build options"))?
        .to_owned();
    let challenge_id = generate_token(32);
    let id = hash_token(&challenge_id);
    let expires_at = dt(clock::now_ms() + CHALLENGE_TTL_MS);
    db::query!(
        "INSERT INTO auth_challenges (id, purpose, challenge, expires_at)
         VALUES ({id}, 'webauthn-authentication', {challenge}, {expires_at})"
    )
    .insert()
    .await
    .map_err(|error| ApiFailure::bad_request(error.to_string()))?;
    Ok(json!({ "challengeId": challenge_id, "options": options }))
}

pub async fn verify_authentication(
    auth: &AuthService,
    challenge_id: &str,
    response: Map<String, Value>,
    request: &Request,
    meta: RequestMeta,
) -> Result<(PrincipalUser, IssuedSession), ApiFailure> {
    let id = hash_token(challenge_id);
    let (challenge, _data) = take_challenge(&id, AUTHENTICATION).await?;
    let response_value = Value::Object(response);
    let credential_id = response_value
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let reject = |why: &str| -> ApiFailure {
        tracing::warn!("Failed passkey sign-in from {}: {why}", meta.ip);
        ApiFailure::unauthorized(INVALID_CREDENTIALS)
    };
    let stored = db::query!(
        "SELECT c.id, c.user_id, c.public_key, c.counter, u.username, u.disabled_at
         FROM credentials c JOIN users u ON u.id = c.user_id WHERE c.id = {credential_id}"
    )
    .select_one_as::<StoredCredentialRow>()
    .await
    .map_err(|_| reject("credential lookup failed"))?;
    let Some(stored) = stored.filter(|row| row.disabled_at.is_none()) else {
        return Err(reject("unknown credential or disabled user"));
    };
    let parsed: PublicKeyCredential = serde_json::from_value(response_value).map_err(|_| reject("unparseable response"))?;
    if base64_url_encode(&parsed.raw_id) != stored.id || parsed.type_ != "public-key" {
        return Err(reject("credential id or type mismatch"));
    }
    let client_data: Value = serde_json::from_slice(&parsed.response.client_data_json).map_err(|_| reject("bad client data"))?;
    if client_data.get("type").and_then(Value::as_str) != Some("webauthn.get") {
        return Err(reject("wrong client data type"));
    }
    let signed_challenge = client_data.get("challenge").and_then(Value::as_str).unwrap_or_default();
    if signed_challenge != challenge {
        return Err(reject("challenge mismatch"));
    }
    let origin = client_data.get("origin").and_then(Value::as_str).unwrap_or_default();
    let allowed = auth.config().allowed_origins(request);
    if !allowed.iter().any(|candidate| candidate == origin) {
        return Err(reject("origin mismatch"));
    }
    let auth_data = &parsed.response.authenticator_data;
    if auth_data.len() < 37 {
        return Err(reject("authenticator data too short"));
    }
    let rp_id = auth.config().rp_id(request);
    let rp_hash = Sha256::digest(rp_id.as_bytes());
    if auth_data[..32] != rp_hash[..] {
        return Err(reject("rp id hash mismatch"));
    }
    let flags = auth_data[32];
    if flags & 0x01 == 0 {
        return Err(reject("user not present"));
    }
    if flags & 0x04 == 0 {
        return Err(reject("user not verified"));
    }
    let counter = u32::from_be_bytes([auth_data[33], auth_data[34], auth_data[35], auth_data[36]]) as i64;
    if (counter > 0 || stored.counter > 0) && counter <= stored.counter {
        return Err(reject("signature counter did not increase"));
    }
    let client_hash = Sha256::digest(&parsed.response.client_data_json);
    let mut verification_data = Vec::with_capacity(auth_data.len() + client_hash.len());
    verification_data.extend_from_slice(auth_data);
    verification_data.extend_from_slice(&client_hash);
    verify_assertion_signature(&stored.public_key, &verification_data, &parsed.response.signature)
        .map_err(|_| reject("signature not verified"))?;
    let backed_up = flags & 0x10 != 0;
    let last_used_at = dt(clock::now_ms());
    let stored_counter = counter;
    db::query!(
        "UPDATE credentials SET counter = {stored_counter}, backed_up = {backed_up}, last_used_at = {last_used_at} WHERE id = {credential_id}"
    )
    .update()
    .await
    .map_err(|_| reject("could not update credential"))?;
    tracing::info!("\"{}\" signed in with a passkey", stored.username);
    let session = auth
        .create_session(&stored.user_id, &meta)
        .await
        .map_err(|_| reject("could not create session"))?;
    let user = auth
        .principal_user(&stored.user_id)
        .await
        .map_err(|_| reject("could not load user"))?;
    Ok((user, session))
}

fn verify_assertion_signature(public_key: &[u8], data: &[u8], signature: &[u8]) -> Result<(), ()> {
    let value: serde_cbor_2::Value = serde_cbor_2::from_slice(public_key).map_err(|_| ())?;
    let key = COSEKey::try_from(&value).map_err(|_| ())?;
    match (&key.type_, &key.key) {
        (COSEAlgorithm::ES256, COSEKeyType::EC_EC2(ec)) => verify_ec(&ECDSA_P256_SHA256_ASN1, &ec.x, &ec.y, data, signature),
        (COSEAlgorithm::ES384, COSEKeyType::EC_EC2(ec)) => verify_ec(&ECDSA_P384_SHA384_ASN1, &ec.x, &ec.y, data, signature),
        (COSEAlgorithm::EDDSA, COSEKeyType::EC_OKP(okp)) => {
            UnparsedPublicKey::new(&ED25519, &okp.x).verify(data, signature).map_err(|_| ())
        }
        _ => Err(()),
    }
}

fn verify_ec(
    algorithm: &'static ring::signature::EcdsaVerificationAlgorithm,
    x: &[u8],
    y: &[u8],
    data: &[u8],
    signature: &[u8],
) -> Result<(), ()> {
    let mut point = Vec::with_capacity(1 + x.len() + y.len());
    point.push(0x04);
    point.extend_from_slice(x);
    point.extend_from_slice(y);
    UnparsedPublicKey::new(algorithm, point).verify(data, signature).map_err(|_| ())
}

// ---------------------------------------------------------------- management

pub async fn rename(user_id: &str, credential_id: &str, name: &str) -> Result<PasskeySummaryDto, ApiFailure> {
    let affected = db::query!("UPDATE credentials SET name = {name} WHERE id = {credential_id} AND user_id = {user_id}")
        .update()
        .await
        .map_err(|error| ApiFailure::bad_request(error.to_string()))?;
    if affected == 0 {
        return Err(ApiFailure::not_found("No such passkey"));
    }
    let row = db::query!(
        "SELECT id, name, device_type, backed_up, created_at, last_used_at FROM credentials
         WHERE id = {credential_id} AND user_id = {user_id}"
    )
    .select_one_as::<SummaryRow>()
    .await
    .map_err(|error| ApiFailure::bad_request(error.to_string()))?
    .ok_or_else(|| ApiFailure::not_found("No such passkey"))?;
    Ok(row.into_summary())
}

#[derive(db::FromRow)]
struct SummaryRow {
    id: String,
    name: String,
    device_type: String,
    backed_up: bool,
    created_at: Timestamp,
    last_used_at: Option<Timestamp>,
}

impl SummaryRow {
    fn into_summary(self) -> PasskeySummaryDto {
        PasskeySummaryDto {
            id: self.id,
            name: self.name,
            device_type: self.device_type,
            backed_up: self.backed_up,
            created_at_ms: ms(self.created_at) as f64,
            last_used_at_ms: self.last_used_at.map(|at| ms(at) as f64),
        }
    }
}

pub async fn remove(user_id: &str, credential_id: &str) -> laravel::Result<()> {
    let user_id_owned = user_id.to_owned();
    let credential_id_owned = credential_id.to_owned();
    db::transaction(async |_tx| {
        db::query!("SELECT pg_advisory_xact_lock(hashtext({user_id_owned}))")
            .statement()
            .await?;
        let owned: Option<String> = db::query!(
            "SELECT id FROM credentials WHERE id = {credential_id_owned} AND user_id = {user_id_owned}"
        )
        .select_one_as::<ExistingCredentialRow>()
        .await?
        .map(|row| row.id);
        if owned.is_none() {
            return Err(ApiFailure::not_found("No such passkey").into());
        }
        #[derive(db::FromRow)]
        struct UserCredentialState {
            password_hash: Option<String>,
            totp_enabled_at: Option<Timestamp>,
        }
        let user = db::query!(
            "SELECT password_hash, totp_enabled_at FROM users WHERE id = {user_id_owned}"
        )
        .select_one_as::<UserCredentialState>()
        .await?
        .ok_or_else(|| ApiFailure::not_found("No such passkey"))?;
        let count: i64 = db::query!("SELECT count(*) FROM credentials WHERE user_id = {user_id_owned}")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        let password_and_totp = user.password_hash.is_some() && user.totp_enabled_at.is_some();
        if count <= 1 && !password_and_totp {
            return Err(ApiFailure::conflict("This is your only way to sign in; add another before removing it").into());
        }
        db::query!("DELETE FROM credentials WHERE id = {credential_id_owned}").delete().await?;
        Ok(())
    })
    .await?;
    Ok(())
}
