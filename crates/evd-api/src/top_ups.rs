use std::ops::RangeInclusive;
use std::time::Duration;

use evd_proto::v1::{TopUp, TopUpPayment, TopUpRequest, TopUpTerms};
use futures::future::try_join_all;
use prost_types::Timestamp;
use sqlx::SqlitePool;
use tonic::Status;

use crate::attendees::AttendeeId;
use crate::grpc::internal;
use crate::state::AppState;
use crate::stripe::{Payment, PaymentId, Progress, Stripe, StripeError};

const AMOUNT_CENTS: RangeInclusive<u32> = 500..=100_000;
const GIVE_UP_AFTER: Duration = Duration::from_secs(60 * 60);

pub(crate) fn terms(stripe: &Stripe) -> TopUpTerms {
    TopUpTerms {
        currency: stripe.currency.to_string(),
        min_cents: *AMOUNT_CENTS.start(),
        max_cents: *AMOUNT_CENTS.end(),
    }
}

fn not_started(error: StripeError) -> Status {
    tracing::error!(%error, source = ?std::error::Error::source(&error), "starting a top-up failed");
    Status::internal("Couldn't start the payment. Try again in a moment.")
}

pub(crate) async fn start(
    state: &AppState,
    attendee: AttendeeId,
    TopUpRequest { amount_cents }: TopUpRequest,
) -> Result<TopUpPayment, Status> {
    let stripe =
        state.stripe.as_ref().ok_or_else(|| Status::failed_precondition("Top-ups aren't available at this event"))?;
    AMOUNT_CENTS.contains(&amount_cents).ok_or_else(|| {
        let (min, max) = (AMOUNT_CENTS.start() / 100, AMOUNT_CENTS.end() / 100);
        Status::invalid_argument(format!("Top up with {min} to {max} {}", stripe.currency))
    })?;
    check_open(state, attendee, Duration::ZERO).await?;
    let Payment { id, client_secret } = stripe.start(attendee, amount_cents).await.map_err(not_started)?;
    sqlx::query("INSERT INTO top_ups (attendee_id, payment_id, amount_cents) VALUES (?, ?, ?)")
        .bind(attendee)
        .bind(&id)
        .bind(amount_cents)
        .execute(&state.db)
        .await
        .map_err(internal)?;
    Ok(TopUpPayment { client_secret, publishable_key: stripe.publishable_key.0.clone() })
}

pub(crate) async fn collect(state: &AppState, attendee: AttendeeId) -> Result<(), Status> {
    check_open(state, attendee, GIVE_UP_AFTER).await
}

async fn check_open(state: &AppState, attendee: AttendeeId, give_up_after: Duration) -> Result<(), Status> {
    let Some(stripe) = &state.stripe else { return Ok(()) };
    let open: Vec<(PaymentId, bool)> = sqlx::query_as(
        "SELECT payment_id, unixepoch() - unixepoch(created_at) >= ? FROM top_ups
         WHERE attendee_id = ? AND paid_at IS NULL",
    )
    .bind(give_up_after.as_secs_f64())
    .bind(attendee)
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    try_join_all(open.iter().map(|(payment, given_up)| update(&state.db, stripe, payment, *given_up)))
        .await
        .map_err(internal)?;
    Ok(())
}

async fn update(db: &SqlitePool, stripe: &Stripe, payment: &PaymentId, given_up: bool) -> sqlx::Result<()> {
    let progress = match stripe.progress(payment).await {
        Ok(Progress::Open) if given_up => stripe.cancel(payment).await,
        progress => progress,
    };
    let change = match progress {
        Ok(Progress::Open) => return Ok(()),
        Ok(Progress::Paid) => "UPDATE top_ups SET paid_at = CURRENT_TIMESTAMP WHERE payment_id = ? AND paid_at IS NULL",
        Ok(Progress::Canceled) => "DELETE FROM top_ups WHERE payment_id = ? AND paid_at IS NULL",
        Err(error) => {
            tracing::warn!(%error, source = ?std::error::Error::source(&error), "checking a top-up failed");
            return Ok(());
        }
    };
    sqlx::query(change).bind(payment).execute(db).await?;
    Ok(())
}

pub(crate) async fn paid(db: &SqlitePool, attendee: AttendeeId) -> Result<Vec<TopUp>, Status> {
    let rows: Vec<(u32, u32, i64)> = sqlx::query_as(
        "SELECT id, amount_cents, unixepoch(paid_at) FROM top_ups
         WHERE attendee_id = ? AND paid_at IS NOT NULL ORDER BY paid_at DESC, id DESC",
    )
    .bind(attendee)
    .fetch_all(db)
    .await
    .map_err(internal)?;
    Ok(rows
        .into_iter()
        .map(|(id, amount_cents, seconds)| TopUp { id, amount_cents, paid_at: Some(Timestamp { seconds, nanos: 0 }) })
        .collect())
}

#[cfg(test)]
mod tests {
    use evd_proto::v1::attendees_server::Attendees;
    use evd_proto::v1::create_charge_request::Amount;
    use evd_proto::v1::payments_server::Payments;
    use evd_proto::v1::terminal_server::Terminal;
    use evd_proto::v1::{
        AttendeeWallet, ChargeStatus, CreateChargeRequest, CreateMerchantRequest, LinkTerminalRequest,
        SettleChargeRequest, WalletRequest,
    };
    use tonic::{Code, Request};

    use super::*;
    use crate::analytics::Analytics;
    use crate::apple::Apple;
    use crate::attendees::SessionToken;
    use crate::config::Database;
    use crate::festivals::FestivalId;
    use crate::grpc::Api;
    use crate::history::SimulatedHistory;
    use crate::stripe::testing::FakeStripe;

    const ANA: &str = "E6:D0:AA:00:00:01";
    const MIHAI: &str = "E6:D0:AA:00:00:02";

    struct Festival {
        api: Api,
        till: String,
    }

    fn signed<T>(token: &str, message: T) -> Request<T> {
        let mut request = Request::new(message);
        request.metadata_mut().insert("authorization", format!("Bearer {token}").parse().unwrap());
        request
    }

    impl Festival {
        async fn open() -> Self {
            let analytics = Analytics::Simulated(SimulatedHistory::new(FestivalId(1)));
            let db = Database::Demo.open().await.unwrap();
            for (id, bracelet) in [(1, ANA), (2, MIHAI)] {
                sqlx::query("INSERT INTO attendees (id, festival_id, apple_id) VALUES (?1, 1, ?1)")
                    .bind(id)
                    .execute(&db)
                    .await
                    .unwrap();
                sqlx::query(
                    "INSERT INTO bracelets (festival_id, id, display_name, attendee_id) VALUES (1, ?1, ?1, ?2)",
                )
                .bind(bracelet)
                .bind(id)
                .execute(&db)
                .await
                .unwrap();
                sqlx::query("INSERT INTO sessions (token_hash, attendee_id) VALUES (?, ?)")
                    .bind(SessionToken(bracelet.to_owned()).hash())
                    .bind(id)
                    .execute(&db)
                    .await
                    .unwrap();
            }
            let api = Api(AppState::new(db, analytics, Apple::default(), Default::default()));
            let bar = CreateMerchantRequest { name: "Bar".into(), place_id: 0, festival_id: 1 };
            let bar = api.create_merchant(Request::new(bar)).await.unwrap().into_inner();
            let link = LinkTerminalRequest { link_code: bar.link_code };
            let till = api.link_terminal(Request::new(link)).await.unwrap().into_inner().token;
            Self { api, till }
        }

        async fn wallet(&self, who: &str) -> AttendeeWallet {
            self.api.wallet(signed(who, WalletRequest {})).await.unwrap().into_inner()
        }

        async fn top_up(&self, who: &str, amount_cents: u32) -> Result<String, Code> {
            let payment = self.api.top_up(signed(who, TopUpRequest { amount_cents })).await;
            payment.map(|payment| payment.into_inner().client_secret).map_err(|status| status.code())
        }

        async fn pay(&self, who: &str, cents: u32) -> ChargeStatus {
            let charge = CreateChargeRequest { amount: Some(Amount::FixedCents(cents)) };
            let charge_id = self.api.create_charge(signed(&self.till, charge)).await.unwrap().into_inner().id;
            let settle = SettleChargeRequest { charge_id, bracelet: who.into() };
            self.api.settle_charge(signed(&self.till, settle)).await.unwrap().into_inner().status()
        }
    }

    #[tokio::test]
    async fn without_stripe_bracelets_pay_without_a_balance() {
        let mut festival = Festival::open().await;
        assert_eq!(festival.top_up(ANA, 5_000).await, Err(Code::FailedPrecondition));
        assert_eq!(festival.pay(ANA, 1_500).await, ChargeStatus::Approved);
        let wallet = festival.wallet(ANA).await;
        assert_eq!((wallet.balance_cents, wallet.spent_cents, wallet.top_up_terms), (0, 1_500, None));

        let stripe = FakeStripe::default();
        festival.api.0.stripe = Some(stripe.client().await);
        festival.top_up(ANA, 5_000).await.unwrap();
        stripe.pay(0);
        assert_eq!(festival.wallet(ANA).await.balance_cents, 5_000, "payments from before take nothing from it");
    }

    #[tokio::test]
    async fn a_top_up_counts_once_stripe_has_the_money() {
        let mut festival = Festival::open().await;
        let stripe = FakeStripe::default();
        festival.api.0.stripe = Some(stripe.client().await);
        let terms = festival.wallet(ANA).await.top_up_terms.unwrap();
        assert_eq!(terms, TopUpTerms { currency: "RON".into(), min_cents: 500, max_cents: 100_000 });
        for amount in [0, 499, 100_001] {
            assert_eq!(festival.top_up(ANA, amount).await, Err(Code::InvalidArgument), "{amount}");
        }
        assert_eq!(festival.top_up("nobody", 5_000).await, Err(Code::Unauthenticated));
        assert!(stripe.started().is_empty());

        assert_eq!(festival.top_up(ANA, 5_000).await.unwrap(), "pi_0_secret");
        let sent = stripe.started().remove(0);
        assert_eq!((sent["amount"].as_str(), sent["currency"].as_str()), ("5000", "ron"));
        assert_eq!(festival.wallet(ANA).await.balance_cents, 0);

        stripe.pay(0);
        for _ in 0..2 {
            let wallet = festival.wallet(ANA).await;
            assert_eq!(wallet.balance_cents, 5_000);
            assert_eq!(wallet.top_ups.iter().map(|paid| paid.amount_cents).collect::<Vec<_>>(), [5_000]);
        }
        assert_eq!(festival.wallet(MIHAI).await.balance_cents, 0);

        assert_eq!(festival.pay(ANA, 1_200).await, ChargeStatus::Approved);
        let bracelet: evd_protocol::BraceletId = ANA.parse().unwrap();
        let told = festival.api.0.outbox.next_for(FestivalId(1), &[bracelet], std::time::Instant::now());
        let [evd_protocol::gateway::StationDown::Deliver { payload, .. }] = &told[..] else { panic!("{told:?}") };
        assert_eq!(*payload, evd_protocol::Payload::Balance { cents: 3_800 }, "the bracelet hears what is left");
    }

    #[tokio::test]
    async fn top_ups_nobody_pays_are_canceled() {
        let mut festival = Festival::open().await;
        let stripe = FakeStripe::default();
        festival.api.0.stripe = Some(stripe.client().await);
        for amount in [1_000, 2_000, 3_000] {
            festival.top_up(ANA, amount).await.unwrap();
        }
        assert!(stripe.is_canceled(0) && stripe.is_canceled(1) && !stripe.is_canceled(2));

        stripe.pay(2);
        festival.top_up(ANA, 4_000).await.unwrap();
        festival.top_up(MIHAI, 500).await.unwrap();
        assert_eq!(festival.wallet(ANA).await.balance_cents, 3_000, "paid right before they started another one");
        assert!(!stripe.is_canceled(3));

        sqlx::query("UPDATE top_ups SET created_at = datetime('now', '-61 minutes') WHERE attendee_id = 1")
            .execute(&festival.api.0.db)
            .await
            .unwrap();
        assert_eq!(festival.wallet(ANA).await.balance_cents, 3_000);
        assert!(stripe.is_canceled(3) && !stripe.is_canceled(4));
        let open: Vec<u32> = sqlx::query_scalar("SELECT attendee_id FROM top_ups WHERE paid_at IS NULL")
            .fetch_all(&festival.api.0.db)
            .await
            .unwrap();
        assert_eq!(open, [2]);
    }

    #[tokio::test]
    async fn nothing_is_lost_while_stripe_is_gone() {
        let mut festival = Festival::open().await;
        let stripe = FakeStripe::default();
        let client = stripe.client().await;
        festival.api.0.stripe = Some(client.clone());
        festival.top_up(ANA, 5_000).await.unwrap();
        stripe.pay(0);

        festival.api.0.stripe = Some(client.clone().with_key("sk_test_old"));
        assert_eq!(festival.top_up(ANA, 500).await, Err(Code::Internal));
        assert_eq!(festival.wallet(ANA).await.balance_cents, 0);
        festival.api.0.stripe = Some(client);
        assert_eq!(festival.wallet(ANA).await.balance_cents, 5_000);
    }

    #[tokio::test]
    async fn a_bracelet_pays_what_its_wearers_balance_covers() {
        let mut festival = Festival::open().await;
        let stripe = FakeStripe::default();
        festival.api.0.stripe = Some(stripe.client().await);
        assert_eq!(festival.pay(ANA, 1_000).await, ChargeStatus::BalanceTooLow);
        assert_eq!(festival.pay("E6:D0:AA:00:00:09", 1_000).await, ChargeStatus::Declined);

        festival.top_up(ANA, 2_500).await.unwrap();
        assert_eq!(festival.pay(ANA, 1_000).await, ChargeStatus::BalanceTooLow);
        stripe.pay(0);
        assert_eq!(festival.pay(ANA, 1_000).await, ChargeStatus::Approved, "before the app knows about the money");
        assert_eq!(festival.pay(ANA, 1_501).await, ChargeStatus::BalanceTooLow);
        assert_eq!(festival.pay(ANA, 1_500).await, ChargeStatus::Approved);
        assert_eq!(festival.pay(MIHAI, 500).await, ChargeStatus::BalanceTooLow);

        let wallet = festival.wallet(ANA).await;
        assert_eq!((wallet.balance_cents, wallet.spent_cents), (0, 2_500));
        assert_eq!(wallet.payments.iter().map(|paid| paid.amount_cents).collect::<Vec<_>>(), [1_500, 1_000]);
    }
}
