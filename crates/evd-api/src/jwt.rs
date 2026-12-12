use jsonwebtoken::errors::{Error, ErrorKind};
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde::de::DeserializeOwned;

#[derive(Debug, thiserror::Error)]
pub enum TokenError {
    #[error("failed to fetch the signing keys")]
    Keys(#[from] reqwest::Error),
    #[error("invalid identity token")]
    Token(#[from] Error),
}

pub fn issued_by(issuer: &str) -> Validation {
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    validation.set_issuer(&[issuer]);
    validation
}

pub async fn verify<Claims: DeserializeOwned>(
    http: &reqwest::Client,
    keys_url: &str,
    token: &str,
    validation: &Validation,
) -> Result<Claims, TokenError> {
    let keys: JwkSet = http.get(keys_url).send().await?.error_for_status()?.json().await?;
    let kid = jsonwebtoken::decode_header(token)?.kid;
    let jwk = kid.and_then(|kid| keys.find(&kid)).ok_or_else(|| Error::from(ErrorKind::InvalidSignature))?;
    let key = DecodingKey::from_jwk(jwk)?;
    Ok(jsonwebtoken::decode(token, &key, validation)?.claims)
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

    const KEY_ID: &str = "test";
    // RFC 5208 PrivateKeyInfo fields before the PKCS#1 key that from_rsa_der expects.
    const RSA_2048_PKCS8_HEADER_LEN: usize = 26;

    pub fn now() -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
    }

    #[derive(Clone)]
    pub struct Signer(EncodingKey);

    impl Signer {
        pub fn new() -> Self {
            let pkcs8: Pkcs8V1Der = KeyPair::generate(KeySize::Rsa2048).unwrap().as_der().unwrap();
            let (_, pkcs1) = pkcs8.as_ref().split_at(RSA_2048_PKCS8_HEADER_LEN);
            Self(EncodingKey::from_rsa_der(pkcs1))
        }

        pub fn sign(&self, claims: &impl Serialize) -> String {
            let header = Header { kid: Some(KEY_ID.into()), ..Header::new(Algorithm::RS256) };
            jsonwebtoken::encode(&header, claims, &self.0).unwrap()
        }

        pub fn keys(&self) -> JwkSet {
            let mut jwk = Jwk::from_encoding_key(&self.0, Algorithm::RS256).unwrap();
            jwk.common.key_id = Some(KEY_ID.into());
            JwkSet { keys: vec![jwk] }
        }
    }

    pub async fn serve(router: axum::Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async { axum::serve(listener, router).await });
        url
    }
}
