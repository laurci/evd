use serde::Deserialize;

use crate::festivals::AppId;
use crate::jwt::{self, TokenError};

const ISSUER: &str = "https://appleid.apple.com";
const KEYS_URL: &str = "https://appleid.apple.com/auth/keys";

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
    pub async fn verify(&self, token: &str) -> Result<SignIn, TokenError> {
        let mut validation = jwt::issued_by(ISSUER);
        validation.validate_aud = false;
        jwt::verify(&self.http, &self.keys_url, token, &validation).await
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use serde::Serialize;

    use super::*;
    use crate::jwt::testing::{Signer, now, serve};

    pub const APP: &str = "com.example.app";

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

    pub struct FakeApple(Signer);

    impl FakeApple {
        pub fn new() -> Self {
            Self(Signer::new())
        }

        pub fn token(&self, sub: &str) -> String {
            self.sign(&TestClaims::valid(sub))
        }

        pub fn token_from(&self, app: &'static str, sub: &str) -> String {
            self.sign(&TestClaims { aud: app, ..TestClaims::valid(sub) })
        }

        pub fn sign(&self, claims: &TestClaims) -> String {
            self.0.sign(claims)
        }

        pub async fn verifier(&self) -> Apple {
            let keys = self.0.keys();
            let url = serve(axum::Router::new().route("/keys", axum::routing::get(async || axum::Json(keys)))).await;
            Apple { keys_url: format!("{url}/keys"), ..Apple::default() }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use super::testing::{APP, FakeApple, TestClaims};
    use super::*;
    use crate::jwt::testing::now;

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
            assert_matches!(apple.verify(&fake.sign(&claims)).await, Err(TokenError::Token(_)), "{why}");
        }
        assert_matches!(apple.verify(&FakeApple::new().token("ana")).await, Err(TokenError::Token(_)));
        assert_matches!(apple.verify("not a token").await, Err(TokenError::Token(_)));
    }
}
