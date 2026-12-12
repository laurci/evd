use jsonwebtoken::errors::{Error, ErrorKind};
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde::Deserialize;

use crate::festivals::AppId;

const ISSUER: &str = "https://appleid.apple.com";
const KEYS_URL: &str = "https://appleid.apple.com/auth/keys";

#[derive(Debug, thiserror::Error)]
pub enum AppleError {
    #[error("failed to fetch apple's signing keys")]
    Keys(#[from] reqwest::Error),
    #[error("invalid identity token")]
    Token(#[from] Error),
}

#[derive(Clone)]
pub struct Apple {
    http: reqwest::Client,
    keys_url: String,
}

impl Default for Apple {
    fn default() -> Self {
        Self { http: reqwest::Client::new(), keys_url: KEYS_URL.to_owned() }
    }
}

#[derive(Debug, PartialEq, Eq, Deserialize, sqlx::Type)]
#[sqlx(transparent)]
pub struct AppleId(String);

#[derive(Debug, PartialEq, Eq, Deserialize)]
pub struct SignIn {
    #[serde(rename = "sub")]
    pub person: AppleId,
    #[serde(rename = "aud")]
    pub app: AppId,
}

impl Apple {
    pub async fn verify(&self, token: &str) -> Result<SignIn, AppleError> {
        let keys = self.keys().await?;
        Ok(decode(token, &keys)?)
    }

    async fn keys(&self) -> reqwest::Result<JwkSet> {
        self.http.get(&self.keys_url).send().await?.error_for_status()?.json().await
    }
}

fn decode(token: &str, keys: &JwkSet) -> Result<SignIn, Error> {
    let kid = jsonwebtoken::decode_header(token)?.kid;
    let jwk = kid.and_then(|kid| keys.find(&kid)).ok_or(ErrorKind::InvalidSignature)?;
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    validation.set_issuer(&[ISSUER]);
    validation.validate_aud = false;
    Ok(jsonwebtoken::decode(token, &DecodingKey::from_jwk(jwk)?, &validation)?.claims)
}

#[cfg(test)]
pub(crate) mod testing {
    use std::time::{SystemTime, UNIX_EPOCH};

    use aws_lc_rs::encoding::{AsDer, Pkcs8V1Der};
    use aws_lc_rs::rsa::{KeyPair, KeySize};
    use jsonwebtoken::jwk::Jwk;
    use jsonwebtoken::{EncodingKey, Header};
    use serde::Serialize;

    use super::*;

    pub const APP: &str = "com.example.app";

    // RFC 5208 PrivateKeyInfo fields before the PKCS#1 key that from_rsa_der expects.
    const RSA_2048_PKCS8_HEADER_LEN: usize = 26;

    #[derive(Serialize)]
    pub struct TestClaims {
        pub iss: &'static str,
        pub aud: &'static str,
        pub sub: String,
        pub exp: u64,
    }

    impl TestClaims {
        pub fn valid(sub: &str) -> Self {
            Self { iss: ISSUER, aud: APP, sub: sub.to_owned(), exp: now() + 600 }
        }
    }

    pub fn now() -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
    }

    pub struct FakeApple {
        key: EncodingKey,
    }

    impl FakeApple {
        pub fn new() -> Self {
            let pkcs8: Pkcs8V1Der = KeyPair::generate(KeySize::Rsa2048).unwrap().as_der().unwrap();
            let (_, pkcs1) = pkcs8.as_ref().split_at(RSA_2048_PKCS8_HEADER_LEN);
            Self { key: EncodingKey::from_rsa_der(pkcs1) }
        }

        pub fn token(&self, sub: &str) -> String {
            self.sign(&TestClaims::valid(sub))
        }

        pub fn token_from(&self, app: &'static str, sub: &str) -> String {
            self.sign(&TestClaims { aud: app, ..TestClaims::valid(sub) })
        }

        pub fn sign(&self, claims: &TestClaims) -> String {
            let header = Header { kid: Some("test".into()), ..Header::new(Algorithm::RS256) };
            jsonwebtoken::encode(&header, claims, &self.key).unwrap()
        }

        pub async fn verifier(&self) -> Apple {
            let mut jwk = Jwk::from_encoding_key(&self.key, Algorithm::RS256).unwrap();
            jwk.common.key_id = Some("test".into());
            let keys = JwkSet { keys: vec![jwk] };
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let keys_url = format!("http://{}/keys", listener.local_addr().unwrap());
            let router = axum::Router::new().route("/keys", axum::routing::get(async || axum::Json(keys)));
            tokio::spawn(async { axum::serve(listener, router).await });
            Apple { keys_url, ..Apple::default() }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use super::testing::{APP, FakeApple, TestClaims, now};
    use super::*;

    #[tokio::test]
    async fn only_fresh_tokens_are_accepted_and_tell_who_signed_in_with_which_app() {
        let fake = FakeApple::new();
        let apple = fake.verifier().await;
        let signed_in = apple.verify(&fake.token("ana")).await.unwrap();
        assert_eq!(signed_in, SignIn { person: AppleId("ana".into()), app: AppId(APP.into()) });

        let valid = || TestClaims::valid("ana");
        for (why, claims) in [
            ("other issuer", TestClaims { iss: "https://example.com", ..valid() }),
            ("expired", TestClaims { exp: now() - 600, ..valid() }),
        ] {
            assert_matches!(apple.verify(&fake.sign(&claims)).await, Err(AppleError::Token(_)), "{why}");
        }
        assert_matches!(apple.verify(&FakeApple::new().token("ana")).await, Err(AppleError::Token(_)));
        assert_matches!(apple.verify("not a token").await, Err(AppleError::Token(_)));
    }
}
