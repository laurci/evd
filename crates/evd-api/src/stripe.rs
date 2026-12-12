use std::fmt;
use std::str::FromStr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::{RequestBuilder, Url};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::attendees::AttendeeId;

pub const RETURN_PATH: &str = "/top-up/done";
// What the app waits for while Stripe's page is open.
pub const APP_LINK: &str = "evd://top-up";

const API: &str = "https://api.stripe.com";
const API_VERSION: &str = "2026-11-18.endive";
const TIMEOUT: Duration = Duration::from_secs(10);
// Stripe takes anything from 30 minutes to 24 hours.
const PAGE_LASTS: Duration = Duration::from_secs(60 * 60);

#[derive(Clone)]
pub struct SecretKey(String);

#[derive(Debug, thiserror::Error)]
#[error("Stripe's secret keys start with sk_ or rk_")]
pub struct NotASecretKey;

impl FromStr for SecretKey {
    type Err = NotASecretKey;

    fn from_str(raw: &str) -> Result<Self, NotASecretKey> {
        ["sk_", "rk_"].iter().any(|kind| raw.starts_with(kind)).ok_or(NotASecretKey)?;
        Ok(Self(raw.to_owned()))
    }
}

#[derive(Clone, Debug)]
pub struct Currency(String);

#[derive(Debug, thiserror::Error)]
#[error("a currency is three letters, such as RON")]
pub struct NotACurrency;

impl FromStr for Currency {
    type Err = NotACurrency;

    fn from_str(raw: &str) -> Result<Self, NotACurrency> {
        (raw.len() == 3 && raw.bytes().all(|byte| byte.is_ascii_alphabetic())).ok_or(NotACurrency)?;
        Ok(Self(raw.to_ascii_uppercase()))
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub struct StripeConfig {
    pub secret_key: SecretKey,
    pub currency: Currency,
    pub public_url: Url,
}

#[derive(Clone, Debug, Deserialize, sqlx::Type)]
#[sqlx(transparent)]
pub struct CheckoutId(String);

#[derive(Debug, Deserialize)]
pub struct Page {
    pub id: CheckoutId,
    pub url: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Progress {
    Open,
    Paid,
    Expired,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Open,
    Complete,
    Expired,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum PaymentStatus {
    Paid,
    Unpaid,
    NoPaymentRequired,
}

#[derive(Deserialize)]
struct Checkout {
    status: Status,
    payment_status: PaymentStatus,
}

impl From<Checkout> for Progress {
    fn from(Checkout { status, payment_status }: Checkout) -> Self {
        match (payment_status, status) {
            (PaymentStatus::Paid, _) => Self::Paid,
            (PaymentStatus::Unpaid | PaymentStatus::NoPaymentRequired, Status::Expired) => Self::Expired,
            (PaymentStatus::Unpaid | PaymentStatus::NoPaymentRequired, Status::Open | Status::Complete) => Self::Open,
        }
    }
}

#[derive(Debug, Deserialize)]
struct Refusal {
    error: Reason,
}

#[derive(Debug, Deserialize)]
struct Reason {
    message: String,
}

#[derive(Debug, thiserror::Error)]
pub enum StripeError {
    #[error("Stripe can't be reached")]
    Http(#[from] reqwest::Error),
    #[error("Stripe refused: {0}")]
    Refused(String),
}

#[derive(Clone)]
pub struct Stripe {
    http: reqwest::Client,
    api: String,
    secret_key: SecretKey,
    return_url: String,
    pub currency: Currency,
}

impl Stripe {
    pub fn new(StripeConfig { secret_key, currency, public_url }: StripeConfig) -> Self {
        let return_url = format!("{}{RETURN_PATH}", public_url.as_str().trim_end_matches('/'));
        Self { http: reqwest::Client::new(), api: API.to_owned(), secret_key, return_url, currency }
    }

    pub async fn open(&self, attendee: AttendeeId, amount_cents: u32) -> Result<Page, StripeError> {
        let expires_at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default() + PAGE_LASTS;
        let request = self.http.post(format!("{}/v1/checkout/sessions", self.api)).form(&[
            ("mode", "payment"),
            ("allowed_payment_method_types[0]", "card"),
            ("adaptive_pricing[enabled]", "false"),
            ("line_items[0][quantity]", "1"),
            ("line_items[0][price_data][currency]", &self.currency.0.to_ascii_lowercase()),
            ("line_items[0][price_data][unit_amount]", &amount_cents.to_string()),
            ("line_items[0][price_data][product_data][name]", "Festival balance"),
            ("client_reference_id", &attendee.public().to_string()),
            ("success_url", &self.return_url),
            ("cancel_url", &self.return_url),
            ("expires_at", &expires_at.as_secs().to_string()),
        ]);
        self.call(request).await
    }

    pub async fn progress(&self, CheckoutId(id): &CheckoutId) -> Result<Progress, StripeError> {
        let request = self.http.get(format!("{}/v1/checkout/sessions/{id}", self.api));
        Ok(self.call::<Checkout>(request).await?.into())
    }

    async fn call<T: DeserializeOwned>(&self, request: RequestBuilder) -> Result<T, StripeError> {
        let request = request.timeout(TIMEOUT).bearer_auth(&self.secret_key.0).header("Stripe-Version", API_VERSION);
        let response = request.send().await?;
        match response.status().is_client_error() {
            true => Err(StripeError::Refused(response.json::<Refusal>().await?.error.message)),
            false => Ok(response.error_for_status()?.json().await?),
        }
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use axum::extract::{Path, Request, State};
    use axum::http::StatusCode;
    use axum::middleware::{self, Next};
    use axum::response::{IntoResponse, Response};
    use axum::routing::{get, post};
    use axum::{Form, Json, Router};
    use serde_json::{Value, json};

    use super::*;
    use crate::jwt::testing::serve;

    type Pages = Arc<Mutex<Vec<(HashMap<String, String>, Progress)>>>;

    #[derive(Clone, Default)]
    pub struct FakeStripe(Pages);

    impl FakeStripe {
        pub async fn client(&self) -> Stripe {
            let router = Router::new()
                .route("/v1/checkout/sessions", post(create))
                .route("/v1/checkout/sessions/{id}", get(show))
                .layer(middleware::from_fn(check_key))
                .with_state(self.0.clone());
            let config = StripeConfig {
                secret_key: "sk_test_fake".parse().unwrap(),
                currency: "ron".parse().unwrap(),
                public_url: "https://evd.example.com/".parse().unwrap(),
            };
            Stripe { api: serve(router).await, ..Stripe::new(config) }
        }

        pub fn opened(&self) -> Vec<HashMap<String, String>> {
            self.0.lock().unwrap().iter().map(|(sent, _)| sent.clone()).collect()
        }

        pub fn settle(&self, page: usize, progress: Progress) {
            self.0.lock().unwrap()[page].1 = progress;
        }
    }

    impl Stripe {
        pub fn with_key(self, key: &str) -> Self {
            Self { secret_key: key.parse().unwrap(), ..self }
        }
    }

    async fn check_key(request: Request, next: Next) -> Response {
        match request.headers()["authorization"] == "Bearer sk_test_fake" {
            true => next.run(request).await,
            false => {
                (StatusCode::UNAUTHORIZED, Json(json!({ "error": { "message": "Invalid API Key" } }))).into_response()
            }
        }
    }

    async fn create(State(pages): State<Pages>, Form(sent): Form<HashMap<String, String>>) -> Json<Value> {
        let mut pages = pages.lock().unwrap();
        let id = format!("cs_test_{}", pages.len());
        let url = format!("https://checkout.stripe.com/c/pay/{id}");
        pages.push((sent, Progress::Open));
        Json(json!({ "id": id, "url": url, "status": "open", "payment_status": "unpaid" }))
    }

    async fn show(State(pages): State<Pages>, Path(id): Path<String>) -> Json<Value> {
        let page: usize = id.strip_prefix("cs_test_").unwrap().parse().unwrap();
        let (status, payment_status) = match pages.lock().unwrap()[page].1 {
            Progress::Open => ("open", "unpaid"),
            Progress::Paid => ("complete", "paid"),
            Progress::Expired => ("expired", "unpaid"),
        };
        Json(json!({ "id": id, "url": null, "status": status, "payment_status": payment_status }))
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use super::testing::FakeStripe;
    use super::*;

    #[test]
    fn only_secret_keys_and_currencies_are_taken() {
        assert!("sk_test_1".parse::<SecretKey>().is_ok());
        assert!("rk_live_1".parse::<SecretKey>().is_ok());
        assert!("pk_test_1".parse::<SecretKey>().is_err());
        assert!("".parse::<SecretKey>().is_err());
        assert_eq!("eur".parse::<Currency>().unwrap().to_string(), "EUR");
        assert!("lei ".parse::<Currency>().is_err());
    }

    #[tokio::test]
    async fn stripes_own_reason_is_kept() {
        let stripe = FakeStripe::default().client().await.with_key("sk_test_old");
        let refused = stripe.progress(&CheckoutId("cs_test_0".into())).await;
        assert_matches!(refused, Err(StripeError::Refused(reason)) if reason == "Invalid API Key");
    }
}
