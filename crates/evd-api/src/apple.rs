use jsonwebtoken::errors::{Error, ErrorKind};
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde::Deserialize;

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
    client_ids: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, Deserialize, sqlx::Type)]
#[sqlx(transparent)]
pub struct AppleId(String);

#[derive(Deserialize)]
struct Claims {
    sub: AppleId,
}

impl Apple {
    pub fn new(client_ids: Vec<String>) -> Self {
        Self { http: reqwest::Client::new(), keys_url: KEYS_URL.to_owned(), client_ids }
    }

    pub async fn verify(&self, token: &str) -> Result<AppleId, AppleError> {
        let keys = self.keys().await?;
        Ok(self.subject(token, &keys)?)
    }

    async fn keys(&self) -> reqwest::Result<JwkSet> {
        self.http.get(&self.keys_url).send().await?.error_for_status()?.json().await
    }

    fn subject(&self, token: &str, keys: &JwkSet) -> Result<AppleId, Error> {
        let kid = jsonwebtoken::decode_header(token)?.kid;
        let jwk = kid.and_then(|kid| keys.find(&kid)).ok_or(ErrorKind::InvalidSignature)?;
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        validation.set_issuer(&[ISSUER]);
        validation.set_audience(&self.client_ids);
        Ok(jsonwebtoken::decode::<Claims>(token, &DecodingKey::from_jwk(jwk)?, &validation)?.claims.sub)
    }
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

    pub const CLIENT_ID: &str = "com.example.app";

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
            Self { iss: ISSUER, aud: CLIENT_ID, sub: sub.to_owned(), exp: now() + 600 }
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
            Apple { keys_url, ..Apple::new(vec![CLIENT_ID.to_owned()]) }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use super::testing::{FakeApple, TestClaims, now};
    use super::*;

    #[tokio::test]
    async fn only_fresh_tokens_for_our_app_are_accepted() {
        let fake = FakeApple::new();
        let apple = fake.verifier().await;
        assert_eq!(apple.verify(&fake.token("ana")).await.unwrap(), AppleId("ana".into()));

        let valid = || TestClaims::valid("ana");
        for (why, claims) in [
            ("other app", TestClaims { aud: "com.example.other", ..valid() }),
            ("other issuer", TestClaims { iss: "https://example.com", ..valid() }),
            ("expired", TestClaims { exp: now() - 600, ..valid() }),
        ] {
            assert_matches!(apple.verify(&fake.sign(&claims)).await, Err(AppleError::Token(_)), "{why}");
        }
        assert_matches!(apple.verify(&FakeApple::new().token("ana")).await, Err(AppleError::Token(_)));
        assert_matches!(apple.verify("not a token").await, Err(AppleError::Token(_)));
    }
}
