use std::collections::HashMap;

use evd_proto::v1::payments_server::Payments;
use evd_proto::v1::{
    AttendeeWallet, Charge, ChargeLine, ChargeStatus, CreateMerchantRequest, Item, ListChargesRequest,
    ListChargesResponse, ListMerchantsRequest, ListMerchantsResponse, Merchant, Subject,
};
use prost_types::Timestamp;
use sqlx::SqlitePool;
use tonic::{Request, Response, Status};

use crate::attendees::AttendeeId;
use crate::festivals::{FestivalId, check_festival};
use crate::grpc::{Api, internal, parse_bracelet};
use crate::state::AppState;
use crate::terminal::{self, MerchantId};
use crate::top_ups;

pub(crate) async fn fill_lines(db: &SqlitePool, charges: &mut [Charge]) -> Result<(), Status> {
    let ids: Vec<u32> = charges.iter().map(|charge| charge.id).collect();
    let rows: Vec<(u32, u32, String, u32, u32)> = sqlx::query_as(
        "SELECT charge_id, item_id, name, price_cents, quantity FROM charge_lines
         WHERE charge_id IN (SELECT value FROM json_each(?)) ORDER BY charge_id, item_id",
    )
    .bind(format!("{ids:?}"))
    .fetch_all(db)
    .await
    .map_err(internal)?;
    let mut lines: HashMap<u32, Vec<ChargeLine>> = HashMap::new();
    for (charge, item_id, name, price_cents, quantity) in rows {
        lines.entry(charge).or_default().push(ChargeLine { item_id, name, price_cents, quantity });
    }
    for charge in charges {
        charge.lines = lines.remove(&charge.id).unwrap_or_default();
    }
    Ok(())
}

pub(crate) async fn wallet(state: &AppState, attendee: AttendeeId) -> Result<AttendeeWallet, Status> {
    top_ups::collect(state, attendee).await?;
    let db = &state.db;
    let balance_cents = sqlx::query_scalar("SELECT cents FROM balances WHERE attendee_id = ?")
        .bind(attendee)
        .fetch_one(db)
        .await
        .map_err(internal)?;
    let rows: Vec<(u32, u32, String, u32, Option<String>, i64)> = sqlx::query_as(
        "SELECT charges.id, merchant_id, merchants.name, amount_cents, bracelet_id, unixepoch(created_at)
         FROM charges JOIN merchants ON merchants.id = merchant_id
         WHERE attendee_id = ? AND status = ? ORDER BY created_at DESC, charges.id DESC",
    )
    .bind(attendee)
    .bind(i32::from(ChargeStatus::Approved))
    .fetch_all(db)
    .await
    .map_err(internal)?;
    let mut merchants = HashMap::new();
    let mut payments = Vec::with_capacity(rows.len());
    for (id, merchant_id, merchant, amount_cents, bracelet, seconds) in rows {
        merchants.insert(merchant_id, merchant);
        payments.push(Charge {
            id,
            merchant_id,
            amount_cents,
            status: ChargeStatus::Approved.into(),
            bracelet,
            created_at: Some(Timestamp { seconds, nanos: 0 }),
            lines: Vec::new(),
            attendee_id: None,
        });
    }
    fill_lines(db, &mut payments).await?;
    Ok(AttendeeWallet {
        balance_cents,
        spent_cents: payments.iter().map(|payment| i64::from(payment.amount_cents)).sum(),
        payments,
        merchants,
        top_ups: top_ups::paid(db, attendee).await?,
        top_up_terms: state.stripe.as_ref().map(top_ups::terms),
    })
}

#[tonic::async_trait]
impl Payments for Api {
    async fn list_merchants(
        &self,
        request: Request<ListMerchantsRequest>,
    ) -> Result<Response<ListMerchantsResponse>, Status> {
        let festival = FestivalId(request.into_inner().festival_id);
        terminal::fill_link_codes(&self.0.db).await?;
        let rows: Vec<(u32, u32, String, u32, Option<String>)> =
            sqlx::query_as("SELECT merchant_id, id, name, price_cents, crew_note FROM items ORDER BY id")
                .fetch_all(&self.0.db)
                .await
                .map_err(internal)?;
        let mut items: HashMap<u32, Vec<Item>> = HashMap::new();
        for (merchant, id, name, price_cents, crew_note) in rows {
            items.entry(merchant).or_default().push(Item { id, name, price_cents, crew_note });
        }
        let rows: Vec<(u32, String, Option<u32>, String)> =
            sqlx::query_as("SELECT id, name, place_id, link_code FROM merchants WHERE festival_id = ? ORDER BY id")
                .bind(festival)
                .fetch_all(&self.0.db)
                .await
                .map_err(internal)?;
        let merchants = rows
            .into_iter()
            .map(|(id, name, place_id, link_code)| Merchant {
                id,
                name,
                place_id: place_id.unwrap_or_default(),
                items: items.remove(&id).unwrap_or_default(),
                link_code,
            })
            .collect();
        Ok(Response::new(ListMerchantsResponse { merchants }))
    }

    async fn create_merchant(&self, request: Request<CreateMerchantRequest>) -> Result<Response<Merchant>, Status> {
        let CreateMerchantRequest { name, place_id, festival_id } = request.into_inner();
        let name = terminal::name(&name, "Give the merchant a name of up to 40 characters")?;
        let id: MerchantId = sqlx::query_scalar(
            "INSERT INTO merchants (festival_id, name, place_id, link_code)
             VALUES (?1, ?2, (SELECT id FROM places WHERE id = ?3 AND festival_id = ?1), upper(hex(randomblob(4))))
             RETURNING id",
        )
        .bind(festival_id)
        .bind(name)
        .bind(place_id)
        .fetch_one(&self.0.db)
        .await
        .map_err(check_festival)?;
        self.0.changed(FestivalId(festival_id), &[Subject::Merchants]);
        Ok(Response::new(terminal::load(&self.0.db, id).await?))
    }

    async fn list_charges(
        &self,
        request: Request<ListChargesRequest>,
    ) -> Result<Response<ListChargesResponse>, Status> {
        let ListChargesRequest { bracelet, festival_id, attendee_id } = request.into_inner();
        let bracelet = bracelet.map(|id| parse_bracelet(&id)).transpose()?.map(|id| id.to_string());
        let rows: Vec<(u32, u32, u32, i32, Option<String>, i64, Option<u32>)> = sqlx::query_as(
            "SELECT id, merchant_id, amount_cents, status, bracelet_id, unixepoch(created_at), attendee_id FROM charges
             WHERE merchant_id IN (SELECT id FROM merchants WHERE festival_id = ?1) AND status != ?2
               AND (?3 IS NULL OR bracelet_id = ?3) AND (?4 IS NULL OR attendee_id = ?4)
             ORDER BY created_at DESC, id DESC",
        )
        .bind(festival_id)
        .bind(i32::from(ChargeStatus::Pending))
        .bind(bracelet)
        .bind(attendee_id)
        .fetch_all(&self.0.db)
        .await
        .map_err(internal)?;
        let mut charges: Vec<Charge> = rows
            .into_iter()
            .map(|(id, merchant_id, amount_cents, status, bracelet, seconds, attendee_id)| Charge {
                id,
                merchant_id,
                amount_cents,
                status,
                bracelet,
                created_at: Some(Timestamp { seconds, nanos: 0 }),
                lines: Vec::new(),
                attendee_id,
            })
            .collect();
        fill_lines(&self.0.db, &mut charges).await?;
        Ok(Response::new(ListChargesResponse { charges }))
    }
}
