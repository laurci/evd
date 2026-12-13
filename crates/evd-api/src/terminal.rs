use std::collections::{BTreeMap, HashMap, HashSet};
use std::slice;

use evd_proto::v1::create_charge_request::Amount;
use evd_proto::v1::terminal_server::Terminal;
use evd_proto::v1::{
    AnnounceRequest, AnnounceResponse, Basket, BraceletOwner, Charge, ChargeLine, ChargeStatus, CreateChargeRequest,
    Item, LineItem, LinkTerminalRequest, LookUpBraceletsRequest, LookUpBraceletsResponse, Merchant,
    SettleChargeRequest, Subject, TerminalHistoryRequest, TerminalHistoryResponse, TerminalMeRequest, TerminalSession,
    event,
};
use evd_protocol::{BraceletId, Payload};
use prost_types::Timestamp;
use sqlx::{SqliteConnection, SqliteExecutor, SqlitePool};
use tonic::metadata::MetadataMap;
use tonic::{Request, Response, Status};

use crate::AppState;
use crate::attendees::{AttendeeId, SessionToken};
use crate::festivals::FestivalId;
use crate::grpc::{Api, internal, parse_bracelet};
use crate::payments::fill_lines;
use crate::top_ups;

const MAX_NAME: usize = 40;
const MAX_PRICE_CENTS: u32 = 100_000;
const HISTORY_LENGTH: u32 = 200;
const MAX_LOOKUP: usize = 20;
const MAX_CREW_NOTE: usize = 24;
const MAX_ANNOUNCEMENT: usize = 96;
const ANNOUNCE_EVERY: i64 = 24 * 60 * 60;
const USUAL_ITEMS: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
pub(crate) struct MerchantId(pub(crate) u32);

#[derive(sqlx::FromRow)]
struct Stand {
    merchant: MerchantId,
    festival: FestivalId,
}

async fn authenticate(db: &SqlitePool, metadata: &MetadataMap) -> Result<Stand, Status> {
    let unlinked = || Status::unauthenticated("Link this device to a merchant first");
    let token = SessionToken::from_metadata(metadata).ok_or_else(unlinked)?;
    sqlx::query_as(
        "SELECT merchant_id AS merchant, festival_id AS festival
         FROM terminals JOIN merchants ON merchants.id = merchant_id WHERE token_hash = ?",
    )
    .bind(token.hash())
    .fetch_optional(db)
    .await
    .map_err(internal)?
    .ok_or_else(unlinked)
}

pub(crate) async fn wearer(db: &SqlitePool, festival: FestivalId, bracelet: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT display_name FROM bracelets WHERE festival_id = ? AND id = ? AND display_name != ''")
        .bind(festival)
        .bind(bracelet)
        .fetch_optional(db)
        .await
}

pub(crate) fn name(raw: &str, invalid: &'static str) -> Result<String, Status> {
    let name = raw.trim();
    (1..=MAX_NAME).contains(&name.chars().count()).ok_or_else(|| Status::invalid_argument(invalid))?;
    Ok(name.to_owned())
}

pub(crate) async fn fill_link_codes(db: &SqlitePool) -> Result<(), Status> {
    sqlx::query("UPDATE merchants SET link_code = upper(hex(randomblob(4))) WHERE link_code IS NULL")
        .execute(db)
        .await
        .map_err(internal)?;
    Ok(())
}

pub(crate) async fn load(db: &SqlitePool, MerchantId(id): MerchantId) -> Result<Merchant, Status> {
    let (name, place_id, link_code): (String, Option<u32>, Option<String>) =
        sqlx::query_as("SELECT name, place_id, link_code FROM merchants WHERE id = ?")
            .bind(id)
            .fetch_optional(db)
            .await
            .map_err(internal)?
            .ok_or_else(|| Status::not_found("That merchant no longer exists"))?;
    let items: Vec<(u32, String, u32, Option<String>)> =
        sqlx::query_as("SELECT id, name, price_cents, crew_note FROM items WHERE merchant_id = ? ORDER BY id")
            .bind(id)
            .fetch_all(db)
            .await
            .map_err(internal)?;
    Ok(Merchant {
        id,
        name,
        place_id: place_id.unwrap_or_default(),
        items: items
            .into_iter()
            .map(|(id, name, price_cents, crew_note)| Item { id, name, price_cents, crew_note })
            .collect(),
        link_code: link_code.unwrap_or_default(),
    })
}

fn validate_item(item: Item) -> Result<Item, Status> {
    let name = name(&item.name, "Give every item a name of up to 40 characters")?;
    (1..=MAX_PRICE_CENTS)
        .contains(&item.price_cents)
        .ok_or_else(|| Status::invalid_argument(format!("Give {name} a price between 0.01 and 1000")))?;
    let crew_note = item.crew_note.as_deref().map(str::trim).filter(|note| !note.is_empty());
    if let Some(note) = crew_note {
        (note.chars().count() <= MAX_CREW_NOTE).ok_or_else(|| {
            Status::invalid_argument(format!("Keep what {name} tells friends to {MAX_CREW_NOTE} characters"))
        })?;
    }
    let crew_note = crew_note.map(str::to_owned);
    Ok(Item { name, crew_note, ..item })
}

fn too_large() -> Status {
    Status::invalid_argument("That basket is too large")
}

async fn price_basket(db: &SqlitePool, merchant: MerchantId, basket: Basket) -> Result<Vec<ChargeLine>, Status> {
    let mut items: HashMap<u32, (String, u32)> =
        sqlx::query_as::<_, (u32, String, u32)>("SELECT id, name, price_cents FROM items WHERE merchant_id = ?")
            .bind(merchant)
            .fetch_all(db)
            .await
            .map_err(internal)?
            .into_iter()
            .map(|(id, name, price_cents)| (id, (name, price_cents)))
            .collect();
    let mut quantities: BTreeMap<u32, u32> = BTreeMap::new();
    for line in basket.lines.iter().filter(|line| line.quantity > 0) {
        let quantity = quantities.entry(line.item_id).or_default();
        *quantity = quantity.checked_add(line.quantity).ok_or_else(too_large)?;
    }
    quantities
        .into_iter()
        .map(|(item_id, quantity)| {
            let (name, price_cents) = items
                .remove(&item_id)
                .ok_or_else(|| Status::invalid_argument("An item in the basket is no longer sold here"))?;
            Ok(ChargeLine { item_id, name, price_cents, quantity })
        })
        .collect()
}

fn total(lines: &[ChargeLine]) -> Result<u32, Status> {
    lines
        .iter()
        .try_fold(0u32, |total, line| total.checked_add(line.price_cents.checked_mul(line.quantity)?))
        .ok_or_else(too_large)
}

pub(crate) async fn save_lines(db: &mut SqliteConnection, charge: u32, lines: &[ChargeLine]) -> sqlx::Result<()> {
    for line in lines {
        sqlx::query(
            "INSERT INTO charge_lines (charge_id, item_id, name, price_cents, quantity) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(charge)
        .bind(line.item_id)
        .bind(&line.name)
        .bind(line.price_cents)
        .bind(line.quantity)
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Funds {
    Unlimited,
    Balance,
}

#[derive(sqlx::FromRow)]
struct Payer {
    attendee: Option<AttendeeId>,
    balance_cents: i64,
}

async fn find_payer(
    db: impl SqliteExecutor<'_>,
    festival: FestivalId,
    bracelet: BraceletId,
) -> sqlx::Result<Option<Payer>> {
    sqlx::query_as(
        "SELECT attendee_id AS attendee,
             COALESCE((SELECT cents FROM balances WHERE balances.attendee_id = bracelets.attendee_id), 0) AS balance_cents
         FROM bracelets WHERE festival_id = ? AND id = ?",
    )
    .bind(festival)
    .bind(bracelet.to_string())
    .fetch_optional(db)
    .await
}

fn judge(payer: Option<&Payer>, funds: Funds, amount_cents: u32) -> ChargeStatus {
    match (payer, funds) {
        (None, _) => ChargeStatus::Declined,
        (Some(payer), Funds::Balance) if payer.balance_cents < i64::from(amount_cents) => ChargeStatus::BalanceTooLow,
        (Some(_), _) => ChargeStatus::Approved,
    }
}

async fn tell_balance(
    state: &AppState,
    festival: FestivalId,
    bracelet: BraceletId,
    attendee: AttendeeId,
) -> Result<(), Status> {
    let cents: i64 = sqlx::query_scalar("SELECT cents FROM balances WHERE attendee_id = ?")
        .bind(attendee)
        .fetch_one(&state.db)
        .await
        .map_err(internal)?;
    let cents = i32::try_from(cents).unwrap_or(i32::MAX);
    state.outbox.push(festival, bracelet, state.next_message_id(), Payload::Balance { cents });
    Ok(())
}

async fn usual(
    db: &SqlitePool,
    festival: FestivalId,
    merchant: MerchantId,
    bracelet: &str,
) -> sqlx::Result<Vec<LineItem>> {
    let rows: Vec<(u32, u32)> = sqlx::query_as(
        "SELECT item_id, SUM(quantity) AS bought FROM charge_lines
         JOIN charges ON charges.id = charge_id
         WHERE charges.merchant_id = ?1 AND charges.status = ?2
             AND charges.attendee_id = (SELECT attendee_id FROM bracelets WHERE festival_id = ?3 AND id = ?4)
             AND item_id IN (SELECT id FROM items WHERE merchant_id = ?1)
         GROUP BY item_id ORDER BY bought DESC, item_id LIMIT ?5",
    )
    .bind(merchant)
    .bind(i32::from(ChargeStatus::Approved))
    .bind(festival)
    .bind(bracelet)
    .bind(USUAL_ITEMS)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|(item_id, quantity)| LineItem { item_id, quantity }).collect())
}

async fn tell_crew(
    state: &AppState,
    festival: FestivalId,
    merchant: MerchantId,
    buyer: AttendeeId,
    charge: u32,
) -> sqlx::Result<()> {
    let note: Option<String> = sqlx::query_scalar(
        "SELECT items.crew_note FROM charge_lines JOIN items ON items.id = item_id
         WHERE charge_id = ? AND items.crew_note IS NOT NULL ORDER BY charge_lines.rowid LIMIT 1",
    )
    .bind(charge)
    .fetch_optional(&state.db)
    .await?;
    let Some(note) = note else { return Ok(()) };
    if !state.may_tell_crew(buyer) {
        return Ok(());
    }
    let (name, place_id, place): (String, u16, String) = sqlx::query_as(
        "SELECT profiles.display_name, places.id, places.name FROM profiles, merchants
         JOIN places ON places.id = merchants.place_id
         WHERE profiles.attendee_id = ? AND merchants.id = ?",
    )
    .bind(buyer)
    .bind(merchant)
    .fetch_optional(&state.db)
    .await?
    .unwrap_or_default();
    let crew: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT bracelets.id FROM group_members AS mine
         JOIN group_members AS theirs ON theirs.group_id = mine.group_id AND theirs.attendee_id != mine.attendee_id
         JOIN bracelets ON bracelets.attendee_id = theirs.attendee_id AND bracelets.festival_id = ?
         WHERE mine.attendee_id = ?",
    )
    .bind(festival)
    .bind(buyer)
    .fetch_all(&state.db)
    .await?;
    let live = state.live(festival);
    let first = name.split_whitespace().next().unwrap_or("A friend");
    let title = format!("{first} got {note}");
    let body = format!("Want to join? Go to {place}");
    for bracelet in crew.iter().filter_map(|id| id.parse::<BraceletId>().ok()) {
        if live.nearest(bracelet).is_some_and(|nearest| nearest.0 != place_id) {
            state.outbox.notify(festival, bracelet, &title, &body, || state.next_message_id());
        }
    }
    Ok(())
}

fn settled() -> Status {
    Status::failed_precondition("That charge is already settled")
}

#[tonic::async_trait]
impl Terminal for Api {
    async fn link_terminal(&self, request: Request<LinkTerminalRequest>) -> Result<Response<TerminalSession>, Status> {
        let code = request.into_inner().link_code.trim().to_uppercase();
        let merchant: MerchantId = sqlx::query_scalar("SELECT id FROM merchants WHERE link_code = ?")
            .bind(&code)
            .fetch_optional(&self.0.db)
            .await
            .map_err(internal)?
            .ok_or_else(|| Status::not_found("No merchant has that code. Check it in the dashboard."))?;
        let token = SessionToken::new()?;
        sqlx::query("INSERT INTO terminals (token_hash, merchant_id) VALUES (?, ?)")
            .bind(token.hash())
            .bind(merchant)
            .execute(&self.0.db)
            .await
            .map_err(internal)?;
        tracing::info!(merchant = merchant.0, "terminal linked");
        Ok(Response::new(TerminalSession { token: token.0, merchant: Some(load(&self.0.db, merchant).await?) }))
    }

    async fn me(&self, request: Request<TerminalMeRequest>) -> Result<Response<Merchant>, Status> {
        let Stand { merchant, .. } = authenticate(&self.0.db, request.metadata()).await?;
        Ok(Response::new(load(&self.0.db, merchant).await?))
    }

    async fn save_merchant(&self, request: Request<Merchant>) -> Result<Response<Merchant>, Status> {
        let Stand { merchant, festival } = authenticate(&self.0.db, request.metadata()).await?;
        let sent = request.into_inner();
        let name = name(&sent.name, "Give your stand a name of up to 40 characters")?;
        let items = sent.items.into_iter().map(validate_item).collect::<Result<Vec<_>, _>>()?;
        let mut tx = self.0.db.begin().await.map_err(internal)?;
        sqlx::query("UPDATE merchants SET name = ? WHERE id = ?")
            .bind(&name)
            .bind(merchant)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        let existing: HashSet<u32> = sqlx::query_scalar("SELECT id FROM items WHERE merchant_id = ?")
            .bind(merchant)
            .fetch_all(&mut *tx)
            .await
            .map_err(internal)?
            .into_iter()
            .collect();
        let kept: HashSet<u32> = items.iter().map(|item| item.id).filter(|id| existing.contains(id)).collect();
        for gone in existing.difference(&kept) {
            sqlx::query("DELETE FROM items WHERE id = ?").bind(gone).execute(&mut *tx).await.map_err(internal)?;
        }
        for item in items {
            let query = match kept.contains(&item.id) {
                true => sqlx::query(
                    "UPDATE items SET name = ?, price_cents = ?, crew_note = ? WHERE id = ? AND merchant_id = ?",
                )
                .bind(item.name)
                .bind(item.price_cents)
                .bind(item.crew_note)
                .bind(item.id),
                false => {
                    sqlx::query("INSERT INTO items (name, price_cents, crew_note, merchant_id) VALUES (?, ?, ?, ?)")
                        .bind(item.name)
                        .bind(item.price_cents)
                        .bind(item.crew_note)
                }
            };
            query.bind(merchant).execute(&mut *tx).await.map_err(internal)?;
        }
        tx.commit().await.map_err(internal)?;
        self.0.changed(festival, &[Subject::Merchants]);
        Ok(Response::new(load(&self.0.db, merchant).await?))
    }

    async fn create_charge(&self, request: Request<CreateChargeRequest>) -> Result<Response<Charge>, Status> {
        let Stand { merchant, .. } = authenticate(&self.0.db, request.metadata()).await?;
        let (amount_cents, lines) = match request.into_inner().amount {
            Some(Amount::FixedCents(cents)) => (cents, Vec::new()),
            Some(Amount::Basket(basket)) => {
                let lines = price_basket(&self.0.db, merchant, basket).await?;
                (total(&lines)?, lines)
            }
            None => (0, Vec::new()),
        };
        (amount_cents > 0).ok_or_else(|| Status::invalid_argument("Add something to charge"))?;
        let mut tx = self.0.db.begin().await.map_err(internal)?;
        let (id, seconds): (u32, i64) = sqlx::query_as(
            "INSERT INTO charges (merchant_id, amount_cents, status) VALUES (?, ?, ?)
             RETURNING id, unixepoch(created_at)",
        )
        .bind(merchant)
        .bind(amount_cents)
        .bind(i32::from(ChargeStatus::Pending))
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
        save_lines(&mut tx, id, &lines).await.map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        Ok(Response::new(Charge {
            id,
            merchant_id: merchant.0,
            amount_cents,
            status: ChargeStatus::Pending.into(),
            bracelet: None,
            created_at: Some(Timestamp { seconds, nanos: 0 }),
            lines,
            attendee_id: None,
        }))
    }

    async fn history(
        &self,
        request: Request<TerminalHistoryRequest>,
    ) -> Result<Response<TerminalHistoryResponse>, Status> {
        let Stand { merchant, festival } = authenticate(&self.0.db, request.metadata()).await?;
        let rows: Vec<(u32, u32, i32, Option<String>, i64, Option<String>)> = sqlx::query_as(
            "SELECT charges.id, amount_cents, status, bracelet_id, unixepoch(created_at), bracelets.display_name
             FROM charges LEFT JOIN bracelets ON bracelets.id = bracelet_id AND bracelets.festival_id = ?
             WHERE merchant_id = ? AND status != ? ORDER BY created_at DESC, charges.id DESC LIMIT ?",
        )
        .bind(festival)
        .bind(merchant)
        .bind(i32::from(ChargeStatus::Pending))
        .bind(HISTORY_LENGTH)
        .fetch_all(&self.0.db)
        .await
        .map_err(internal)?;
        let mut wearers = HashMap::new();
        let mut charges: Vec<Charge> = rows
            .into_iter()
            .map(|(id, amount_cents, status, bracelet, seconds, wearer)| {
                if let (Some(bracelet), Some(wearer)) = (&bracelet, wearer)
                    && !wearer.is_empty()
                {
                    wearers.insert(bracelet.clone(), wearer);
                }
                Charge {
                    id,
                    merchant_id: merchant.0,
                    amount_cents,
                    status,
                    bracelet,
                    created_at: Some(Timestamp { seconds, nanos: 0 }),
                    lines: Vec::new(),
                    attendee_id: None,
                }
            })
            .collect();
        fill_lines(&self.0.db, &mut charges).await?;
        Ok(Response::new(TerminalHistoryResponse { charges, wearers }))
    }

    async fn announce(&self, request: Request<AnnounceRequest>) -> Result<Response<AnnounceResponse>, Status> {
        let Stand { merchant, festival } = authenticate(&self.0.db, request.metadata()).await?;
        let text = request.into_inner().text;
        let text = text.trim();
        (1..=MAX_ANNOUNCEMENT).contains(&text.chars().count()).ok_or_else(|| {
            Status::invalid_argument(format!("Write an announcement of up to {MAX_ANNOUNCEMENT} characters"))
        })?;
        let mut tx = self.0.db.begin_with("BEGIN IMMEDIATE").await.map_err(internal)?;
        let last: Option<i64> = sqlx::query_scalar(
            "SELECT unixepoch() - MAX(sent_at) FROM announcements WHERE merchant_id = ? HAVING COUNT(*) > 0",
        )
        .bind(merchant)
        .fetch_optional(&mut *tx)
        .await
        .map_err(internal)?;
        if let Some(ago) = last.filter(|ago| *ago < ANNOUNCE_EVERY) {
            let hours = (ANNOUNCE_EVERY - ago + 3599) / 3600;
            return Err(Status::resource_exhausted(format!(
                "You can announce once a day. Try again in {hours} hour{}",
                if hours == 1 { "" } else { "s" }
            )));
        }
        sqlx::query("INSERT INTO announcements (merchant_id, text) VALUES (?, ?)")
            .bind(merchant)
            .bind(text)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        let name: String = sqlx::query_scalar("SELECT name FROM merchants WHERE id = ?")
            .bind(merchant)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        let bracelets = crate::grpc::everyone(&self.0.db, festival).await.map_err(internal)?;
        for bracelet in &bracelets {
            self.0.outbox.notify(festival, *bracelet, &name, text, || self.0.next_message_id());
        }
        tracing::info!(merchant = merchant.0, bracelets = bracelets.len(), "announcement sent");
        Ok(Response::new(AnnounceResponse { bracelets: u32::try_from(bracelets.len()).unwrap_or(u32::MAX) }))
    }

    async fn look_up_bracelets(
        &self,
        request: Request<LookUpBraceletsRequest>,
    ) -> Result<Response<LookUpBraceletsResponse>, Status> {
        let Stand { festival, merchant } = authenticate(&self.0.db, request.metadata()).await?;
        let bracelets = request.into_inner().bracelets;
        (bracelets.len() <= MAX_LOOKUP)
            .ok_or_else(|| Status::invalid_argument(format!("Look up at most {MAX_LOOKUP} bracelets at once")))?;
        let mut owners = Vec::with_capacity(bracelets.len());
        for bracelet in bracelets {
            let bracelet = parse_bracelet(&bracelet)?.to_string();
            let display_name = wearer(&self.0.db, festival, &bracelet).await.map_err(internal)?;
            let usual = usual(&self.0.db, festival, merchant, &bracelet).await.map_err(internal)?;
            owners.push(BraceletOwner { bracelet, display_name, usual });
        }
        Ok(Response::new(LookUpBraceletsResponse { owners }))
    }

    async fn settle_charge(&self, request: Request<SettleChargeRequest>) -> Result<Response<Charge>, Status> {
        let Stand { merchant, festival } = authenticate(&self.0.db, request.metadata()).await?;
        let SettleChargeRequest { charge_id, bracelet } = request.into_inner();
        let bracelet = parse_bracelet(&bracelet)?;
        let (amount_cents, seconds): (u32, i64) = sqlx::query_as(
            "SELECT amount_cents, unixepoch(created_at) FROM charges WHERE id = ? AND merchant_id = ? AND status = ?",
        )
        .bind(charge_id)
        .bind(merchant)
        .bind(i32::from(ChargeStatus::Pending))
        .fetch_optional(&self.0.db)
        .await
        .map_err(internal)?
        .ok_or_else(settled)?;
        let funds = self.0.stripe.as_ref().map_or(Funds::Unlimited, |_| Funds::Balance);
        let payer = find_payer(&self.0.db, festival, bracelet).await.map_err(internal)?;
        if let Some(Payer { attendee: Some(attendee), .. }) = payer
            && judge(payer.as_ref(), funds, amount_cents) == ChargeStatus::BalanceTooLow
        {
            top_ups::collect(&self.0, attendee).await?;
        }
        // Takes the write lock first, so that two merchants can't both spend the same balance.
        let mut tx = self.0.db.begin_with("BEGIN IMMEDIATE").await.map_err(internal)?;
        let payer = find_payer(&mut *tx, festival, bracelet).await.map_err(internal)?;
        let status = judge(payer.as_ref(), funds, amount_cents);
        let paid_by = payer.as_ref().and_then(|payer| payer.attendee).filter(|_| status == ChargeStatus::Approved);
        let updated = sqlx::query(
            "UPDATE charges SET status = ?, bracelet_id = ?, attendee_id = ?, from_balance = ? WHERE id = ? AND status = ?",
        )
        .bind(i32::from(status))
        .bind(payer.as_ref().map(|_| bracelet.to_string()))
        .bind(payer.and_then(|payer| payer.attendee))
        .bind(funds == Funds::Balance)
        .bind(charge_id)
        .bind(i32::from(ChargeStatus::Pending))
        .execute(&mut *tx)
        .await
        .map_err(internal)?
        .rows_affected();
        (updated == 1).ok_or_else(settled)?;
        tx.commit().await.map_err(internal)?;
        tracing::info!(merchant = merchant.0, charge = charge_id, %bracelet, ?status, "charge settled");
        if let Some(attendee) = paid_by {
            tell_balance(&self.0, festival, bracelet, attendee).await?;
            tell_crew(&self.0, festival, merchant, attendee, charge_id).await.map_err(internal)?;
        }
        let mut charge = Charge {
            id: charge_id,
            merchant_id: merchant.0,
            amount_cents,
            status: status.into(),
            bracelet: Some(bracelet.to_string()),
            created_at: Some(Timestamp { seconds, nanos: 0 }),
            lines: Vec::new(),
            attendee_id: None,
        };
        fill_lines(&self.0.db, slice::from_mut(&mut charge)).await?;
        self.0.live(festival).publish(event::Kind::Charge(charge.clone()));
        Ok(Response::new(charge))
    }
}

#[cfg(test)]
mod tests {
    use evd_proto::v1::payments_server::Payments;
    use evd_proto::v1::{CreateMerchantRequest, LineItem, ListChargesRequest};
    use tonic::Code;

    use super::*;
    use crate::analytics::Analytics;
    use crate::apple::Apple;
    use crate::config::{Config, Database};
    use crate::state::AppState;

    async fn api() -> Api {
        let config = Config::from_env().unwrap();
        let db = Database::Demo.open().await.unwrap();
        Api(AppState::new(db, Analytics::spawn(&config.clickhouse), Apple::default(), Default::default()))
    }

    fn signed<T>(token: &str, message: T) -> Request<T> {
        let mut request = Request::new(message);
        request.metadata_mut().insert("authorization", format!("Bearer {token}").parse().unwrap());
        request
    }

    fn item(id: u32, name: &str, price_cents: u32) -> Item {
        Item { id, name: name.into(), price_cents, crew_note: None }
    }

    #[tokio::test]
    async fn a_linked_terminal_sells_its_basket_to_paired_bracelets_only() {
        let api = api().await;
        let created = CreateMerchantRequest { name: " Burgers ".into(), place_id: 0, festival_id: 1 };
        let merchant = api.create_merchant(Request::new(created)).await.unwrap().into_inner();
        assert_eq!(merchant.name, "Burgers");

        let wrong = LinkTerminalRequest { link_code: "nope".into() };
        assert_eq!(api.link_terminal(Request::new(wrong)).await.unwrap_err().code(), Code::NotFound);
        let link = LinkTerminalRequest { link_code: merchant.link_code.to_lowercase() };
        let token = api.link_terminal(Request::new(link)).await.unwrap().into_inner().token;
        assert_eq!(api.me(signed(&token, TerminalMeRequest {})).await.unwrap().into_inner().id, merchant.id);

        let menu = Merchant {
            name: "Burger Hut".into(),
            items: vec![item(0, "Burger", 1200), item(0, "Beer", 600)],
            ..merchant
        };
        let saved = api.save_merchant(signed(&token, menu)).await.unwrap().into_inner();
        let [burger, beer] = &saved.items[..] else { panic!("{saved:?}") };
        let renamed = Merchant { items: vec![item(beer.id, "Pint", 650)], ..saved.clone() };
        let saved = api.save_merchant(signed(&token, renamed)).await.unwrap().into_inner();
        assert_eq!(saved.items, vec![item(beer.id, "Pint", 650)]);

        let basket = |item_id| CreateChargeRequest {
            amount: Some(Amount::Basket(Basket { lines: vec![LineItem { item_id, quantity: 3 }] })),
        };
        let gone = api.create_charge(signed(&token, basket(burger.id))).await.unwrap_err();
        assert_eq!(gone.code(), Code::InvalidArgument);
        let charge = api.create_charge(signed(&token, basket(beer.id))).await.unwrap().into_inner();
        assert_eq!(charge.amount_cents, 1950);
        assert_eq!(charge.lines, [ChargeLine { item_id: beer.id, name: "Pint".into(), price_cents: 650, quantity: 3 }]);

        let settle = |id, bracelet: &str| SettleChargeRequest { charge_id: id, bracelet: bracelet.into() };
        let stranger = api.settle_charge(signed(&token, settle(charge.id, "E6:D0:AA:00:00:09"))).await.unwrap();
        assert_eq!(stranger.into_inner().status(), ChargeStatus::Declined);
        let again = api.settle_charge(signed(&token, settle(charge.id, "E6:D0:AA:00:00:09"))).await.unwrap_err();
        assert_eq!(again.code(), Code::FailedPrecondition);

        sqlx::query("INSERT INTO festivals (id, name) VALUES (2, 'Lakeside')").execute(&api.0.db).await.unwrap();
        sqlx::query(
            "INSERT INTO bracelets (festival_id, id, display_name)
             VALUES (1, 'E6:D0:AA:00:00:01', 'Ana'), (2, 'E6:D0:AA:00:00:01', 'Mihai'), (2, 'E6:D0:AA:00:00:09', 'Vlad')",
        )
        .execute(&api.0.db)
        .await
        .unwrap();
        let crowd = LookUpBraceletsRequest { bracelets: vec!["E6:D0:AA:00:00:09".into(), "E6:D0:AA:00:00:01".into()] };
        let owners = api.look_up_bracelets(signed(&token, crowd)).await.unwrap().into_inner().owners;
        let names: Vec<_> = owners.iter().map(|owner| owner.display_name.as_deref()).collect();
        assert_eq!(names, [None, Some("Ana")]);
        let charge = api.create_charge(signed(&token, basket(beer.id))).await.unwrap().into_inner();
        let elsewhere = api.settle_charge(signed(&token, settle(charge.id, "E6:D0:AA:00:00:09"))).await.unwrap();
        assert_eq!(elsewhere.into_inner().status(), ChargeStatus::Declined);
        let charge = api.create_charge(signed(&token, basket(beer.id))).await.unwrap().into_inner();
        let paid = api.settle_charge(signed(&token, settle(charge.id, "E6:D0:AA:00:00:01"))).await.unwrap();
        assert_eq!(paid.into_inner().status(), ChargeStatus::Approved);

        api.create_charge(signed(&token, basket(beer.id))).await.unwrap();
        let history = api.history(signed(&token, TerminalHistoryRequest {})).await.unwrap().into_inner();
        let statuses: Vec<_> = history.charges.iter().map(Charge::status).collect();
        assert_eq!(statuses, [ChargeStatus::Approved, ChargeStatus::Declined, ChargeStatus::Declined]);
        assert_eq!(history.wearers.get("E6:D0:AA:00:00:01").map(String::as_str), Some("Ana"));

        let everything = Merchant { items: vec![], ..saved };
        api.save_merchant(signed(&token, everything)).await.unwrap();
        let sales = ListChargesRequest { bracelet: None, festival_id: 1, attendee_id: None };
        let sales = api.list_charges(Request::new(sales)).await.unwrap().into_inner().charges;
        assert_eq!(sales.len(), 3);
        assert!(sales.iter().all(|sale| sale.lines == charge.lines));

        let forged = api.create_charge(signed("forged", basket(beer.id))).await.unwrap_err();
        assert_eq!(forged.code(), Code::Unauthenticated);
    }

    #[tokio::test]
    async fn a_cold_one_tells_friends_elsewhere_once_and_becomes_the_usual() {
        let api = api().await;
        for statement in [
            "INSERT INTO places (id, name, kind, festival_id) VALUES (1, 'Bar', 2, 1), (2, 'Main Stage', 1, 1)",
            "INSERT INTO attendees (id, festival_id, apple_id) VALUES (1, 1, 'ana'), (2, 1, 'vlad')",
            "INSERT INTO profiles (attendee_id, display_name, gender, country) VALUES (1, 'Ana Pop', 0, 'RO'), (2, 'Vlad', 0, 'RO')",
            "INSERT INTO bracelets (festival_id, id, display_name, attendee_id)
             VALUES (1, 'E6:D0:AA:00:00:01', 'Ana', 1), (1, 'E6:D0:AA:00:00:02', 'Vlad', 2)",
            "INSERT INTO groups (id, festival_id, name) VALUES (1, 1, 'Crew')",
            "INSERT INTO group_members (group_id, attendee_id, role) VALUES (1, 1, 2), (1, 2, 1)",
        ] {
            sqlx::query(statement).execute(&api.0.db).await.unwrap();
        }
        let vlad = BraceletId::from_serial(0xAA00_0002);
        api.0.live(FestivalId(1)).bracelet_heard(vlad, evd_protocol::BasestationId(2), -50);

        let created = CreateMerchantRequest { name: "Bar".into(), place_id: 1, festival_id: 1 };
        let merchant = api.create_merchant(Request::new(created)).await.unwrap().into_inner();
        let link = LinkTerminalRequest { link_code: merchant.link_code.clone() };
        let token = api.link_terminal(Request::new(link)).await.unwrap().into_inner().token;
        let beer = Item { crew_note: Some(" a cold one ".into()), ..item(0, "Beer", 600) };
        let long = Item { crew_note: Some("a very very very long cold one".into()), ..item(0, "Beer", 600) };
        let too_long = Merchant { items: vec![long], ..merchant.clone() };
        let refused = api.save_merchant(signed(&token, too_long)).await.unwrap_err();
        assert_eq!(refused.code(), Code::InvalidArgument);
        let menu = Merchant { items: vec![beer, item(0, "Water", 300)], ..merchant };
        let saved = api.save_merchant(signed(&token, menu)).await.unwrap().into_inner();
        let [beer, water] = &saved.items[..] else { panic!("{saved:?}") };
        assert_eq!(beer.crew_note.as_deref(), Some("a cold one"));
        assert_eq!(water.crew_note, None);

        for _ in 0..2 {
            let lines = vec![LineItem { item_id: beer.id, quantity: 1 }];
            let basket = CreateChargeRequest { amount: Some(Amount::Basket(Basket { lines })) };
            let charge = api.create_charge(signed(&token, basket)).await.unwrap().into_inner();
            let settle = SettleChargeRequest { charge_id: charge.id, bracelet: "E6:D0:AA:00:00:01".into() };
            let paid = api.settle_charge(signed(&token, settle)).await.unwrap().into_inner();
            assert_eq!(paid.status(), ChargeStatus::Approved);
        }
        let mut text = String::new();
        let now = std::time::Instant::now();
        for _ in 0..8 {
            for down in api.0.outbox.next_for(FestivalId(1), &[vlad], now) {
                let evd_protocol::gateway::StationDown::Deliver { msg, payload, .. } = down else { panic!() };
                if let Payload::Part { text: part, .. } = payload {
                    text.push_str(&part);
                }
                api.0.outbox.confirmed(msg);
            }
        }
        assert_eq!(text, "Ana got a cold one\nWant to join? Go to Bar");

        let lookup = LookUpBraceletsRequest { bracelets: vec!["E6:D0:AA:00:00:01".into()] };
        let owners = api.look_up_bracelets(signed(&token, lookup)).await.unwrap().into_inner().owners;
        assert_eq!(owners[0].usual, [LineItem { item_id: beer.id, quantity: 2 }]);

        let deal = || AnnounceRequest { text: "Two beers for 10 until 9".into() };
        let sent = api.announce(signed(&token, deal())).await.unwrap().into_inner();
        assert_eq!(sent.bracelets, 2);
        let again = api.announce(signed(&token, deal())).await.unwrap_err();
        assert_eq!(again.code(), Code::ResourceExhausted);
    }
}
