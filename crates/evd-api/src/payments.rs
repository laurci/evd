use std::collections::HashMap;

use evd_proto::v1::payments_server::Payments;
use evd_proto::v1::{
    Charge, CreateMerchantRequest, Item, ListChargesRequest, ListChargesResponse, ListMerchantsRequest,
    ListMerchantsResponse, Merchant, Subject,
};
use prost_types::Timestamp;
use tonic::{Request, Response, Status};

use crate::festivals::{FestivalId, check_festival};
use crate::grpc::{Api, internal, parse_bracelet};
use crate::terminal::{self, MerchantId};

#[tonic::async_trait]
impl Payments for Api {
    async fn list_merchants(
        &self,
        request: Request<ListMerchantsRequest>,
    ) -> Result<Response<ListMerchantsResponse>, Status> {
        let festival = FestivalId(request.into_inner().festival_id);
        terminal::fill_link_codes(&self.0.db).await?;
        let rows: Vec<(u32, u32, String, u32)> =
            sqlx::query_as("SELECT merchant_id, id, name, price_cents FROM items ORDER BY id")
                .fetch_all(&self.0.db)
                .await
                .map_err(internal)?;
        let mut items: HashMap<u32, Vec<Item>> = HashMap::new();
        for (merchant, id, name, price_cents) in rows {
            items.entry(merchant).or_default().push(Item { id, name, price_cents });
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
        let ListChargesRequest { bracelet, festival_id } = request.into_inner();
        let bracelet = parse_bracelet(&bracelet)?.to_string();
        let rows: Vec<(u32, u32, u32, i32, i64)> = sqlx::query_as(
            "SELECT id, merchant_id, amount_cents, status, unixepoch(created_at) FROM charges
             WHERE bracelet_id = ? AND merchant_id IN (SELECT id FROM merchants WHERE festival_id = ?)
             ORDER BY created_at DESC, id DESC",
        )
        .bind(&bracelet)
        .bind(festival_id)
        .fetch_all(&self.0.db)
        .await
        .map_err(internal)?;
        let charges = rows
            .into_iter()
            .map(|(id, merchant_id, amount_cents, status, seconds)| Charge {
                id,
                merchant_id,
                amount_cents,
                status,
                bracelet: Some(bracelet.clone()),
                created_at: Some(Timestamp { seconds, nanos: 0 }),
            })
            .collect();
        Ok(Response::new(ListChargesResponse { charges }))
    }
}
