use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::{Error, analytics::endpoint};

const SCOPE: &str = "https://www.googleapis.com/auth/analytics.readonly";

pub(crate) struct ServiceAccount {
    email: String,
    key_id: Option<String>,
    key: EncodingKey,
    token_uri: reqwest::Url,
    token: Mutex<Option<Token>>,
}

struct Token {
    value: String,
    renew_at: Instant,
}

impl ServiceAccount {
    pub fn from_json(json: &str) -> Result<Self, Error> {
        #[derive(Deserialize)]
        struct Credentials {
            r#type: String,
            client_email: String,
            private_key: String,
            private_key_id: Option<String>,
            token_uri: String,
        }
        let credentials: Credentials =
            serde_json::from_str(json).map_err(Error::CredentialsJson)?;
        if credentials.r#type != "service_account" || credentials.client_email.is_empty() {
            return Err(Error::Configuration(
                "service_account credentials with client_email required".into(),
            ));
        }
        let token_uri = reqwest::Url::parse(&credentials.token_uri)
            .map_err(|_| Error::Configuration("invalid token URI".into()))?;
        let mut origin = token_uri.clone();
        origin.set_path("/");
        endpoint(origin.as_str())?;
        let key = EncodingKey::from_rsa_pem(credentials.private_key.as_bytes())
            .map_err(Error::Credentials)?;
        Ok(Self {
            email: credentials.client_email,
            key_id: credentials.private_key_id,
            key,
            token_uri,
            token: Mutex::new(None),
        })
    }

    pub fn cache_identity(&self) -> String {
        format!("{}:{}", self.email, self.token_uri)
    }

    pub async fn token(&self, http: &reqwest::Client) -> Result<String, Error> {
        let mut cached = self.token.lock().await;
        if let Some(token) = cached.as_ref().filter(|t| Instant::now() < t.renew_at) {
            return Ok(token.value.clone());
        }
        #[derive(Serialize)]
        struct Claims<'a> {
            iss: &'a str,
            aud: &'a str,
            scope: &'a str,
            iat: u64,
            exp: u64,
        }
        let iat = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::Configuration("system clock is before Unix epoch".into()))?
            .as_secs();
        let mut header = Header::new(Algorithm::RS256);
        header.kid.clone_from(&self.key_id);
        let assertion = encode(
            &header,
            &Claims {
                iss: &self.email,
                aud: self.token_uri.as_str(),
                scope: SCOPE,
                iat,
                exp: iat + 3600,
            },
            &self.key,
        )
        .map_err(Error::Credentials)?;
        let started = Instant::now();
        let response = http
            .post(self.token_uri.clone())
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
                ("assertion", assertion.as_str()),
            ])
            .send()
            .await
            .map_err(authentication_transport)?;
        let status = response.status();
        let body = response.bytes().await.map_err(authentication_transport)?;
        if !status.is_success() {
            let body: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
            return Err(Error::Authentication {
                status: status.as_u16(),
                code: body["error"].as_str().unwrap_or_default().into(),
                message: body["error_description"]
                    .as_str()
                    .unwrap_or("unrecognized OAuth error")
                    .into(),
            });
        }
        #[derive(Deserialize)]
        struct TokenResponse {
            access_token: String,
            expires_in: u64,
            token_type: String,
        }
        let token: TokenResponse =
            serde_json::from_slice(&body).map_err(|_| Error::InvalidTokenResponse)?;
        if token.access_token.is_empty()
            || token.expires_in == 0
            || !token.token_type.eq_ignore_ascii_case("Bearer")
        {
            return Err(Error::InvalidTokenResponse);
        }
        let renew_at = started
            .checked_add(Duration::from_secs(token.expires_in.saturating_sub(20)))
            .ok_or(Error::InvalidTokenResponse)?;
        *cached = Some(Token {
            value: token.access_token.clone(),
            renew_at,
        });
        Ok(token.access_token)
    }
}

fn authentication_transport(error: reqwest::Error) -> Error {
    if error.is_timeout() {
        Error::AuthenticationTimeout
    } else {
        Error::AuthenticationTransport(error)
    }
}
