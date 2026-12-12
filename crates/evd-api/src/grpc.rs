use evd_proto::v1::attendees_server::AttendeesServer;
use evd_proto::v1::bracelets_server::{Bracelets, BraceletsServer};
use evd_proto::v1::groups_server::{Groups, GroupsServer};
use evd_proto::v1::messaging_server::{Messaging, MessagingServer};
use evd_proto::v1::payments_server::{Payments, PaymentsServer};
use evd_proto::v1::places_server::{Places, PlacesServer};
use evd_proto::v1::{
    Bracelet, Event, ListBraceletsRequest, ListBraceletsResponse, ListPlacesRequest, ListPlacesResponse, Place,
    SubscribeRequest,
};
use evd_protocol::BasestationId;
use futures::StreamExt;
use tokio_stream::wrappers::BroadcastStream;
use tonic::codegen::BoxStream;
use tonic::{Request, Response, Status};

use crate::state::AppState;

#[derive(Clone)]
pub struct Api(pub(crate) AppState);

pub(crate) fn internal(error: sqlx::Error) -> Status {
    tracing::error!(%error, "database error");
    Status::internal("database error")
}

#[tonic::async_trait]
impl Places for Api {
    async fn list(&self, _: Request<ListPlacesRequest>) -> Result<Response<ListPlacesResponse>, Status> {
        let rows: Vec<(u32, String, i32, f64, f64)> = sqlx::query_as("SELECT id, name, kind, lat, lon FROM places")
            .fetch_all(&self.0.db)
            .await
            .map_err(internal)?;
        let places = rows
            .into_iter()
            .map(|(id, name, kind, lat, lon)| Place {
                id,
                name,
                kind,
                lat,
                lon,
                online: u16::try_from(id).is_ok_and(|id| self.0.is_online(BasestationId(id))),
            })
            .collect();
        Ok(Response::new(ListPlacesResponse { places }))
    }
}

#[tonic::async_trait]
impl Bracelets for Api {
    async fn list(&self, _: Request<ListBraceletsRequest>) -> Result<Response<ListBraceletsResponse>, Status> {
        let rows: Vec<(String, String, u32)> = sqlx::query_as("SELECT id, display_name, battery_pct FROM bracelets")
            .fetch_all(&self.0.db)
            .await
            .map_err(internal)?;
        let bracelets = rows
            .into_iter()
            .map(|(id, display_name, battery_pct)| Bracelet { id, display_name, battery_pct, ..Default::default() })
            .collect();
        Ok(Response::new(ListBraceletsResponse { bracelets }))
    }
}

#[tonic::async_trait]
impl Groups for Api {}

#[tonic::async_trait]
impl Payments for Api {}

#[tonic::async_trait]
impl Messaging for Api {
    async fn subscribe(&self, _: Request<SubscribeRequest>) -> Result<Response<BoxStream<Event>>, Status> {
        let stream = BroadcastStream::new(self.0.events.subscribe()).filter_map(|event| async { event.ok().map(Ok) });
        Ok(Response::new(Box::pin(stream)))
    }
}

pub fn routes(state: AppState) -> axum::Router {
    let api = Api(state);
    tonic::service::Routes::new(PlacesServer::new(api.clone()))
        .add_service(AttendeesServer::new(api.clone()))
        .add_service(BraceletsServer::new(api.clone()))
        .add_service(GroupsServer::new(api.clone()))
        .add_service(PaymentsServer::new(api.clone()))
        .add_service(MessagingServer::new(api))
        .into_axum_router()
        .layer(tonic_web::GrpcWebLayer::new())
}
