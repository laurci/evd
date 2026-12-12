use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use reqwest::RequestBuilder;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::attendees::AttendeeId;

const API: &str = "https://api.stripe.com";
const API_VERSION: &str = "2026-11-18.endive";
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, thiserror::Error)]
#[error("a secret key starts with sk_ or rk_, and a publishable key with pk_")]
pub struct WrongKey;

#[derive(Clone)]
pub struct SecretKey(String);

impl FromStr for SecretKey {
    type Err = WrongKey;

    fn from_str(raw: &str) -> Result<Self, WrongKey> {
        ["sk_", "rk_"].iter().any(|kind| raw.starts_with(kind)).ok_or(WrongKey)?;
        Ok(Self(raw.to_owned()))
    }
}

#[derive(Clone)]
pub struct PublishableKey(pub String);

impl FromStr for PublishableKey {
    type Err = WrongKey;

    fn from_str(raw: &str) -> Result<Self, WrongKey> {
        raw.starts_with("pk_").ok_or(WrongKey)?;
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
    pub publishable_key: PublishableKey,
    pub currency: Currency,
}

#[derive(Clone, Debug, Deserialize, sqlx::Type)]
#[sqlx(transparent)]
pub struct PaymentId(String);

#[derive(Deserialize)]
pub struct Payment {
    pub id: PaymentId,
    pub client_secret: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Progress {
    Open,
    Paid,
    Canceled,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    RequiresPaymentMethod,
    RequiresConfirmation,
    RequiresAction,
    RequiresCapture,
    Processing,
    Canceled,
    Succeeded,
}

#[derive(Deserialize)]
struct PaymentIntent {
    status: Status,
}

impl From<PaymentIntent> for Progress {
    fn from(PaymentIntent { status }: PaymentIntent) -> Self {
        match status {
            Status::Succeeded => Self::Paid,
            Status::Canceled => Self::Canceled,
            Status::RequiresPaymentMethod
            | Status::RequiresConfirmation
            | Status::RequiresAction
            | Status::RequiresCapture
            | Status::Processing => Self::Open,
        }
    }
}

#[derive(Deserialize)]
struct Refusal {
    error: Reason,
}

#[derive(Deserialize)]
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
    payments: String,
    secret_key: SecretKey,
    pub publishable_key: PublishableKey,
    pub currency: Currency,
}

impl Stripe {
    pub fn new(StripeConfig { secret_key, publishable_key, currency }: StripeConfig) -> Self {
        let payments = format!("{API}/v1/payment_intents");
        Self { http: reqwest::Client::new(), payments, secret_key, publishable_key, currency }
    }

    pub async fn start(&self, attendee: AttendeeId, amount_cents: u32) -> Result<Payment, StripeError> {
        let request = self.http.post(&self.payments).form(&[
            ("amount", amount_cents.to_string()),
            ("currency", self.currency.0.to_ascii_lowercase()),
            ("allowed_payment_method_types[0]", "card".to_owned()),
            ("description", "Festival balance".to_owned()),
            ("metadata[attendee]", attendee.public().to_string()),
        ]);
        self.call(request).await
    }

    pub async fn progress(&self, PaymentId(id): &PaymentId) -> Result<Progress, StripeError> {
        let request = self.http.get(format!("{}/{id}", self.payments));
        Ok(self.call::<PaymentIntent>(request).await?.into())
    }

    pub async fn cancel(&self, PaymentId(id): &PaymentId) -> Result<Progress, StripeError> {
        let request = self.http.post(format!("{}/{id}/cancel", self.payments));
        Ok(self.call::<PaymentIntent>(request).await?.into())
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

    type Payments = Arc<Mutex<Vec<(HashMap<String, String>, Progress)>>>;

    #[derive(Clone, Default)]
    pub struct FakeStripe(Payments);

    impl FakeStripe {
        pub async fn client(&self) -> Stripe {
            let router = Router::new()
                .route("/", post(create))
                .route("/{id}", get(show))
                .route("/{id}/cancel", post(cancel))
                .layer(middleware::from_fn(check_key))
                .with_state(self.0.clone());
            let config = StripeConfig {
                secret_key: "sk_test_fake".parse().unwrap(),
                publishable_key: "pk_test_fake".parse().unwrap(),
                currency: "ron".parse().unwrap(),
            };
            Stripe { payments: serve(router).await, ..Stripe::new(config) }
        }

        pub fn started(&self) -> Vec<HashMap<String, String>> {
            self.0.lock().unwrap().iter().map(|(sent, _)| sent.clone()).collect()
        }

        pub fn pay(&self, payment: usize) {
            self.0.lock().unwrap()[payment].1 = Progress::Paid;
        }

        pub fn is_canceled(&self, payment: usize) -> bool {
            self.0.lock().unwrap()[payment].1 == Progress::Canceled
        }
    }

    impl Stripe {
        pub fn with_key(self, key: &str) -> Self {
            Self { secret_key: key.parse().unwrap(), ..self }
        }
    }

    fn refused(status: StatusCode, message: &str) -> Response {
        (status, Json(json!({ "error": { "message": message } }))).into_response()
    }

    async fn check_key(request: Request, next: Next) -> Response {
        match request.headers()["authorization"] == "Bearer sk_test_fake" {
            true => next.run(request).await,
            false => refused(StatusCode::UNAUTHORIZED, "Invalid API Key"),
        }
    }

    fn position(id: &str) -> usize {
        id.strip_prefix("pi_").unwrap().parse().unwrap()
    }

    fn view(position: usize, progress: &Progress) -> Json<Value> {
        let status = match progress {
            Progress::Open => "requires_payment_method",
            Progress::Paid => "succeeded",
            Progress::Canceled => "canceled",
        };
        let id = format!("pi_{position}");
        Json(json!({ "client_secret": format!("{id}_secret"), "id": id, "status": status }))
    }

    async fn create(State(payments): State<Payments>, Form(sent): Form<HashMap<String, String>>) -> Json<Value> {
        let mut payments = payments.lock().unwrap();
        payments.push((sent, Progress::Open));
        view(payments.len() - 1, &Progress::Open)
    }

    async fn show(State(payments): State<Payments>, Path(id): Path<String>) -> Json<Value> {
        view(position(&id), &payments.lock().unwrap()[position(&id)].1)
    }

    async fn cancel(State(payments): State<Payments>, Path(id): Path<String>) -> Response {
        let progress = &mut payments.lock().unwrap()[position(&id)].1;
        match progress {
            Progress::Open => {
                *progress = Progress::Canceled;
                view(position(&id), progress).into_response()
            }
            Progress::Paid | Progress::Canceled => refused(StatusCode::BAD_REQUEST, "You cannot cancel this"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use super::testing::FakeStripe;
    use super::*;

    #[test]
    fn keys_and_currencies_are_told_apart() {
        assert!("sk_test_1".parse::<SecretKey>().is_ok());
        assert!("rk_live_1".parse::<SecretKey>().is_ok());
        assert!("pk_test_1".parse::<SecretKey>().is_err());
        assert!("".parse::<SecretKey>().is_err());
        assert!("pk_test_1".parse::<PublishableKey>().is_ok());
        assert!("sk_test_1".parse::<PublishableKey>().is_err());
        assert_eq!("eur".parse::<Currency>().unwrap().to_string(), "EUR");
        assert!("lei ".parse::<Currency>().is_err());
    }

    #[tokio::test]
    async fn stripes_own_reason_is_kept() {
        let stripe = FakeStripe::default().client().await.with_key("sk_test_old");
        let refused = stripe.progress(&PaymentId("pi_0".into())).await;
        assert_matches!(refused, Err(StripeError::Refused(reason)) if reason == "Invalid API Key");
    }
}
