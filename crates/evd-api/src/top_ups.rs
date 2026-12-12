use std::ops::RangeInclusive;

use evd_proto::v1::{TopUp, TopUpPage, TopUpRequest, TopUpTerms};
use futures::future::try_join_all;
use prost_types::Timestamp;
use sqlx::SqlitePool;
use tonic::Status;

use crate::attendees::AttendeeId;
use crate::grpc::internal;
use crate::state::AppState;
use crate::stripe::{CheckoutId, Page, Progress, Stripe, StripeError};

const AMOUNT_CENTS: RangeInclusive<u32> = 500..=100_000;
const MAX_UNPAID: u32 = 10;

pub(crate) fn terms(stripe: &Stripe) -> TopUpTerms {
    TopUpTerms {
        currency: stripe.currency.to_string(),
        min_cents: *AMOUNT_CENTS.start(),
        max_cents: *AMOUNT_CENTS.end(),
    }
}

fn no_page(error: StripeError) -> Status {
    tracing::error!(%error, source = ?std::error::Error::source(&error), "opening a top-up failed");
    Status::internal("Couldn't open the payment page. Try again in a moment.")
}

pub(crate) async fn start(
    state: &AppState,
    attendee: AttendeeId,
    TopUpRequest { amount_cents }: TopUpRequest,
) -> Result<TopUpPage, Status> {
    let stripe =
        state.stripe.as_ref().ok_or_else(|| Status::failed_precondition("Top-ups aren't available at this event"))?;
    AMOUNT_CENTS.contains(&amount_cents).ok_or_else(|| {
        let (min, max) = (AMOUNT_CENTS.start() / 100, AMOUNT_CENTS.end() / 100);
        Status::invalid_argument(format!("Top up with {min} to {max} {}", stripe.currency))
    })?;
    let unpaid: u32 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM top_ups
         WHERE attendee_id = ? AND paid_at IS NULL AND created_at > datetime('now', '-1 hour')",
    )
    .bind(attendee)
    .fetch_one(&state.db)
    .await
    .map_err(internal)?;
    (unpaid < MAX_UNPAID)
        .ok_or_else(|| Status::resource_exhausted("You started many top-ups. Try again in an hour."))?;
    let Page { id, url } = stripe.open(attendee, amount_cents).await.map_err(no_page)?;
    sqlx::query("INSERT INTO top_ups (attendee_id, checkout_id, amount_cents) VALUES (?, ?, ?)")
        .bind(attendee)
        .bind(&id)
        .bind(amount_cents)
        .execute(&state.db)
        .await
        .map_err(internal)?;
    Ok(TopUpPage { url })
}

pub(crate) async fn collect(state: &AppState, attendee: AttendeeId) -> Result<(), Status> {
    let Some(stripe) = &state.stripe else { return Ok(()) };
    let unpaid: Vec<CheckoutId> =
        sqlx::query_scalar("SELECT checkout_id FROM top_ups WHERE attendee_id = ? AND paid_at IS NULL")
            .bind(attendee)
            .fetch_all(&state.db)
            .await
            .map_err(internal)?;
    try_join_all(unpaid.iter().map(|checkout| update(&state.db, stripe, checkout))).await.map_err(internal)?;
    Ok(())
}

async fn update(db: &SqlitePool, stripe: &Stripe, checkout: &CheckoutId) -> sqlx::Result<()> {
    let change = match stripe.progress(checkout).await {
        Ok(Progress::Open) => return Ok(()),
        Ok(Progress::Paid) => {
            "UPDATE top_ups SET paid_at = CURRENT_TIMESTAMP WHERE checkout_id = ? AND paid_at IS NULL"
        }
        Ok(Progress::Expired) => "DELETE FROM top_ups WHERE checkout_id = ? AND paid_at IS NULL",
        Err(error) => {
            tracing::warn!(%error, source = ?std::error::Error::source(&error), "checking a top-up failed");
            return Ok(());
        }
    };
    sqlx::query(change).bind(checkout).execute(db).await?;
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
            let page = self.api.top_up(signed(who, TopUpRequest { amount_cents })).await;
            page.map(|page| page.into_inner().url).map_err(|status| status.code())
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
        stripe.settle(0, Progress::Paid);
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
        assert!(stripe.opened().is_empty());

        let url = festival.top_up(ANA, 5_000).await.unwrap();
        assert_eq!(url, "https://checkout.stripe.com/c/pay/cs_test_0");
        let sent = stripe.opened().remove(0);
        assert_eq!(sent["line_items[0][price_data][currency]"], "ron");
        assert_eq!(sent["line_items[0][price_data][unit_amount]"], "5000");
        assert_eq!(sent["success_url"], "https://evd.example.com/top-up/done");
        festival.top_up(ANA, 2_000).await.unwrap();
        assert_eq!(festival.wallet(ANA).await.balance_cents, 0);

        stripe.settle(0, Progress::Paid);
        stripe.settle(1, Progress::Expired);
        for _ in 0..2 {
            let wallet = festival.wallet(ANA).await;
            assert_eq!(wallet.balance_cents, 5_000);
            assert_eq!(wallet.top_ups.iter().map(|paid| paid.amount_cents).collect::<Vec<_>>(), [5_000]);
        }
        assert_eq!(festival.wallet(MIHAI).await.balance_cents, 0);
        let unpaid: u32 = sqlx::query_scalar("SELECT COUNT(*) FROM top_ups WHERE paid_at IS NULL")
            .fetch_one(&festival.api.0.db)
            .await
            .unwrap();
        assert_eq!(unpaid, 0);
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
        stripe.settle(0, Progress::Paid);
        assert_eq!(festival.pay(ANA, 1_000).await, ChargeStatus::Approved, "before the app knows about the money");
        assert_eq!(festival.pay(ANA, 1_501).await, ChargeStatus::BalanceTooLow);
        assert_eq!(festival.pay(ANA, 1_500).await, ChargeStatus::Approved);
        assert_eq!(festival.pay(MIHAI, 500).await, ChargeStatus::BalanceTooLow);

        let wallet = festival.wallet(ANA).await;
        assert_eq!((wallet.balance_cents, wallet.spent_cents), (0, 2_500));
        assert_eq!(wallet.payments.iter().map(|paid| paid.amount_cents).collect::<Vec<_>>(), [1_500, 1_000]);
    }

    #[tokio::test]
    async fn nobody_starts_top_ups_without_end_or_with_stripe_gone() {
        let mut festival = Festival::open().await;
        let stripe = FakeStripe::default();
        festival.api.0.stripe = Some(stripe.client().await);
        for _ in 0..MAX_UNPAID {
            festival.top_up(ANA, 500).await.unwrap();
        }
        assert_eq!(festival.top_up(ANA, 500).await, Err(Code::ResourceExhausted));
        assert!(festival.top_up(MIHAI, 500).await.is_ok());

        let expired_key = FakeStripe::default().client().await.with_key("sk_test_old");
        festival.api.0.stripe = Some(expired_key);
        assert_eq!(festival.top_up(MIHAI, 500).await, Err(Code::Internal));
        assert_eq!(festival.wallet(MIHAI).await.balance_cents, 0);
    }
}
