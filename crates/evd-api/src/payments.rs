use std::collections::HashMap;

use evd_proto::v1::payments_server::Payments;
use evd_proto::v1::{
    Charge, Item, ListChargesRequest, ListChargesResponse, ListMerchantsRequest, ListMerchantsResponse, Merchant,
};
use prost_types::Timestamp;
use tonic::{Request, Response, Status};

use crate::grpc::{Api, internal, parse_bracelet};

#[tonic::async_trait]
impl Payments for Api {
    async fn list_merchants(
        &self,
        _: Request<ListMerchantsRequest>,
    ) -> Result<Response<ListMerchantsResponse>, Status> {
        let rows: Vec<(u32, u32, String, u32)> =
            sqlx::query_as("SELECT merchant_id, id, name, price_cents FROM items ORDER BY id")
                .fetch_all(&self.0.db)
                .await
                .map_err(internal)?;
        let mut items: HashMap<u32, Vec<Item>> = HashMap::new();
        for (merchant, id, name, price_cents) in rows {
            items.entry(merchant).or_default().push(Item { id, name, price_cents });
        }
        let rows: Vec<(u32, String, Option<u32>)> =
            sqlx::query_as("SELECT id, name, place_id FROM merchants ORDER BY id")
                .fetch_all(&self.0.db)
                .await
                .map_err(internal)?;
        let merchants = rows
            .into_iter()
            .map(|(id, name, place_id)| Merchant {
                id,
                name,
                place_id: place_id.unwrap_or_default(),
                items: items.remove(&id).unwrap_or_default(),
            })
            .collect();
        Ok(Response::new(ListMerchantsResponse { merchants }))
    }

    async fn list_charges(
        &self,
        request: Request<ListChargesRequest>,
    ) -> Result<Response<ListChargesResponse>, Status> {
        let bracelet = parse_bracelet(&request.into_inner().bracelet)?.to_string();
        let rows: Vec<(u32, u32, u32, i32, i64)> = sqlx::query_as(
            "SELECT id, merchant_id, amount_cents, status, unixepoch(created_at) FROM charges
             WHERE bracelet_id = ? ORDER BY created_at DESC, id DESC",
        )
        .bind(&bracelet)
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
