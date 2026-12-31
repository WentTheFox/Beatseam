//! The parts of Last.fm's API the server calls (`packages/core/src/scrobble/lastfm.ts`).

use std::collections::BTreeMap;

use laravel::http::client;
use md5::{Digest, Md5};
use serde_json::Value;

use crate::config::BeatseamConfig;

const API_ROOT: &str = "https://ws.audioscrobbler.com/2.0/";

/// Beatseam's own registered Last.fm application, shared by every install. It only identifies the app for signing;
/// reaching anyone's account takes that person's approval.
const DEFAULT_API_KEY: &str = "f56d82f8fe857197c4c2d1bd4d3fba49";
const DEFAULT_API_SECRET: &str = "cc0e42388b8a8232cab10e13e828c982";

pub enum Failure {
    /// Last.fm itself refused, with its own error code.
    Rejected { code: i64, message: String },
    /// It's down, there's no route to it, or it answered nonsense.
    Unreachable(String),
}

pub struct LastFm {
    url: String,
    key: String,
    secret: String,
}

impl LastFm {
    pub fn new(config: &BeatseamConfig) -> Self {
        let set = |value: &Option<String>, fallback: &str| value.clone().filter(|v| !v.is_empty()).unwrap_or_else(|| fallback.to_owned());
        #[cfg(feature = "test-hooks")]
        let url = set(&config.test_lastfm_url, API_ROOT);
        #[cfg(not(feature = "test-hooks"))]
        let url = API_ROOT.to_owned();
        Self { url, key: set(&config.lastfm_api_key, DEFAULT_API_KEY), secret: set(&config.lastfm_api_secret, DEFAULT_API_SECRET) }
    }

    /// The page the user approves `token` on.
    pub fn auth_url(&self, token: &str) -> String {
        let encode = |value: &str| url::form_urlencoded::byte_serialize(value.as_bytes()).collect::<String>();
        format!("https://www.last.fm/api/auth/?api_key={}&token={}", encode(&self.key), encode(token))
    }

    pub async fn auth_token(&self) -> Result<String, Failure> {
        let json = self.call(false, BTreeMap::from([("method".to_owned(), "auth.getToken".to_owned())])).await?;
        json["token"].as_str().filter(|t| !t.is_empty()).map(str::to_owned).ok_or_else(|| Failure::Unreachable("no auth token".into()))
    }

    /// The `(username, session key)` for an approved token.
    pub async fn session(&self, token: &str) -> Result<(String, String), Failure> {
        let params = BTreeMap::from([("method".to_owned(), "auth.getSession".to_owned()), ("token".to_owned(), token.to_owned())]);
        let json = self.call(false, params).await?;
        match (json["session"]["name"].as_str(), json["session"]["key"].as_str()) {
            (Some(name), Some(key)) if !name.is_empty() && !key.is_empty() => Ok((name.to_owned(), key.to_owned())),
            _ => Err(Failure::Unreachable("no session".into())),
        }
    }

    /// A call that changes something on a user's account.
    pub async fn post(&self, params: BTreeMap<String, String>) -> Result<(), Failure> {
        self.call(true, params).await.map(drop)
    }

    async fn call(&self, post: bool, mut params: BTreeMap<String, String>) -> Result<Value, Failure> {
        params.insert("api_key".to_owned(), self.key.clone());
        let signature = sign(&params, &self.secret);
        params.insert("api_sig".to_owned(), signature);
        params.insert("format".to_owned(), "json".to_owned());
        let pairs: Vec<(String, String)> = params.into_iter().collect();
        let sent = if post { client::post(&self.url).form(pairs).await } else { client::get(&self.url).query(pairs).await };
        let response = sent.map_err(|error| Failure::Unreachable(error.to_string()))?;
        let json: Value = response.json().unwrap_or_default();
        if let Some(code) = json["error"].as_i64() {
            return Err(Failure::Rejected { code, message: json["message"].as_str().unwrap_or("Last.fm API error").to_owned() });
        }
        if !response.successful() {
            return Err(Failure::Unreachable(format!("HTTP {}", response.status())));
        }
        Ok(json)
    }
}

/// Last.fm's request signature: every parameter but `format`, sorted by name and concatenated, then the secret, MD5'd.
fn sign(params: &BTreeMap<String, String>, secret: &str) -> String {
    let mut hash = Md5::new();
    for (name, value) in params {
        hash.update(name.as_bytes());
        hash.update(value.as_bytes());
    }
    hash.update(secret.as_bytes());
    hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    #[test]
    fn signs_the_sorted_parameters_with_the_secret() {
        let params = BTreeMap::from([("method".to_owned(), "auth.getToken".to_owned()), ("api_key".to_owned(), "key".to_owned())]);
        // md5("api_keykeymethodauth.getTokensecret")
        assert_eq!(super::sign(&params, "secret"), "b4705499705a550b07ca058a15bde9b0");
    }
}
